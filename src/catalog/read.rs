//! Native availability checks and playlist reads never hold up the writer
//! used for load admission, edits and the adoption of set revisions.
use super::{
    Library, M3uPreview, PathBuf, QUEUE_LIMIT, Query, Reply, Result, m3u, page_cancellable,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
};

pub(super) enum Task {
    Browse(Query),
    Materialize(u64),
    Preview(u64, PathBuf),
    Export(u64, PathBuf),
}
pub(super) enum Output {
    Reply(Reply),
    Preview(u64, Result<(M3uPreview, Vec<PathBuf>)>),
}

impl Task {
    fn run(self, db: &mut Library, cancelled: &dyn Fn() -> bool) -> Output {
        let reply = match self {
            Self::Browse(q) => Reply::Page(q.seq, page_cancellable(db, &q, cancelled)),
            Self::Materialize(id) => Reply::Queue(
                db.materialize_cancellable(id, QUEUE_LIMIT, cancelled)
                    .map(|rows| rows.into_iter().map(|t| t.id).collect()),
            ),
            Self::Preview(token, path) => {
                return Output::Preview(token, m3u::preview_cancellable(&path, cancelled));
            }
            Self::Export(id, path) => {
                let export = db
                    .materialize_cancellable(id, 16384, cancelled)
                    .and_then(|tracks| {
                        m3u::export(&path, &tracks)?;
                        Ok(Reply::Info(format!(
                            "Liste exportée · {} entrées",
                            tracks.len()
                        )))
                    });
                export.unwrap_or_else(|e| Reply::Error(format!("{e:#}")))
            }
        };
        Output::Reply(reply)
    }
    fn busy(self) -> Output {
        let error = anyhow::anyhow!("Lecture de la bibliothèque occupée, réessayez");
        Output::Reply(match self {
            Self::Browse(q) => Reply::Page(q.seq, Err(error)),
            Self::Materialize(_) => Reply::Queue(Err(error)),
            _ => Reply::Error(error.to_string()),
        })
    }
}

/// Only the newest page and preview can be displayed. Confirmed queue and
/// export operations instead run to completion in their original order.
#[derive(Default)]
struct Latest {
    page: AtomicU64,
    preview: AtomicU64,
}

pub(super) struct Reader {
    tx: SyncSender<Task>,
    latest: Arc<Latest>,
}

impl Reader {
    pub(super) fn spawn(
        mut db: Library,
        closed: Arc<AtomicBool>,
        result: SyncSender<Output>,
    ) -> Result<(Self, JoinHandle<()>)> {
        let (tx, rx): (_, Receiver<Task>) = mpsc::sync_channel(12);
        let latest = Arc::new(Latest::default());
        let seq = latest.clone();
        let join = thread::Builder::new()
            .name("recherche".into())
            .spawn(move || {
                for task in rx {
                    if closed.load(Ordering::Acquire) {
                        break;
                    }
                    let expected = match &task {
                        Task::Browse(q) => Some((&seq.page, q.seq)),
                        Task::Preview(token, _) => Some((&seq.preview, *token)),
                        _ => None,
                    };
                    let obsolete = || {
                        closed.load(Ordering::Acquire)
                            || expected.is_some_and(|(v, t)| v.load(Ordering::Acquire) != t)
                    };
                    if obsolete() {
                        continue;
                    }
                    let done = task.run(&mut db, &obsolete);
                    if !obsolete() && result.send(done).is_err() {
                        break;
                    }
                }
            })?;
        Ok((Self { tx, latest }, join))
    }

    fn send(&self, task: Task) -> Option<Output> {
        match &task {
            Task::Browse(q) => self.latest.page.store(q.seq, Ordering::Release),
            Task::Preview(token, _) => self.latest.preview.store(*token, Ordering::Release),
            _ => {}
        }
        match self.tx.try_send(task) {
            Ok(()) => None,
            Err(mpsc::TrySendError::Full(task) | mpsc::TrySendError::Disconnected(task)) => {
                Some(task.busy())
            }
        }
    }
}

impl super::Writer {
    pub(super) fn read(&mut self, task: Task) -> Result<Option<Reply>> {
        if let Task::Preview(token, _) = &task {
            self.preview = None;
            self.pending_preview = Some(*token);
        }
        if let Some(reader) = &self.reader {
            return match reader.send(task) {
                Some(output) => self.receive_read(output),
                None => Ok(None),
            };
        }
        // The volatile fallback uses a private :memory: connection.
        let result = task.run(&mut self.db, &|| false);
        self.receive_read(result)
    }

    pub(super) fn receive_read(&mut self, output: Output) -> Result<Option<Reply>> {
        match output {
            Output::Reply(reply) => Ok(Some(reply)),
            Output::Preview(token, result) if self.pending_preview == Some(token) => {
                self.pending_preview = None;
                let (mut view, paths) = result?;
                view.token = token;
                self.preview = Some((token, paths));
                Ok(Some(Reply::PreviewM3u(view)))
            }
            Output::Preview(..) => Ok(None),
        }
    }
}
