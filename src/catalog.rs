//! One writer for the catalogue and manifests. Three cancellable decoders,
//! one per deck and preview, are independent of SQL and the import worker.
mod budget;
mod m3u;
mod read;
mod sets;
#[cfg(test)]
mod tests;
mod walk;

use crate::{
    demo,
    runtime::{Epoch, Generation},
};
use anyhow::{Context, Result, ensure};
pub use gv_media::Playlist;
use gv_media::{Library, LoadPlan, Preparation, Prepared, Track};
pub use m3u::M3uPreview;
pub use sets::{Set, SetInfo};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
pub const PAGE: usize = 50;
const QUEUE_LIMIT: usize = 1024;
#[derive(Copy, Clone)]
pub struct Ticket {
    pub deck: usize,
    pub generation: Generation,
    pub epoch: Epoch,
    pub work: u64,
}
pub enum Input {
    File(PathBuf, BTreeMap<String, u64>),
    Id(String),
    Pinned(String, u64),
    /// A visible row or an audition. Common revisions must still be the
    /// head after decoding. Concert revisions are intentionally independent.
    Exact {
        id: String,
        version: u64,
        concert: bool,
        frame: f64,
    },
    Relocate(String, PathBuf, Option<u64>),
}
pub struct Query {
    pub seq: u64,
    pub mode: String,
    pub text: String,
    pub offset: usize,
    pub queue: Vec<String>,
    pub pins: BTreeMap<String, u64>,
    pub history: Vec<String>,
    pub demo: bool,
    pub favorites: [bool; 2],
    pub exercises: Option<Box<[Track; 2]>>,
}

impl Query {
    fn exercise(&self, i: usize) -> Track {
        let mut row = self
            .exercises
            .as_ref()
            .map_or_else(|| demo::track(i), |rows| rows[i].clone());
        row.favorite = self.favorites[i];
        row
    }
}

pub enum Request {
    Browse(Query),
    Load(Ticket, Input),
    Favorite(String),
    History(String),
    Prepare(String, Box<Preparation>),
    Analyze(String, u64),
    Revert(String, u64, bool),
    Save(Set),
    ConfirmSet(String, u64),
    Restore,
    OpenSet(String),
    Lists,
    CreateList(String, Option<String>),
    DeleteList(u64),
    Append(u64, String),
    Remove(u64, u64),
    Move(u64, u64, usize),
    Materialize(u64),
    PreviewM3u(u64, PathBuf),
    ImportM3u(u64, String),
    ExportM3u(u64, PathBuf),
}

pub enum Reply {
    Page(u64, Result<(Vec<Track>, usize)>),
    Load(Ticket, Result<Box<Prepared>>),
    Wave(Ticket, String, Vec<f32>),
    Analysis(String, u64, Result<Box<gv_media::AnalysisSuggestion>>),
    Refresh,
    Prepared(String, Result<Box<Preparation>>),
    Saved(Set),
    Restore(Set, bool),
    Lists(Vec<SetInfo>, Vec<Playlist>),
    PreviewM3u(M3uPreview),
    Queue(Result<Vec<String>>),
    Indexed(u64, usize, String),
    Info(String),
    Error(String),
}

enum Decode {
    File(PathBuf, BTreeMap<String, u64>),
    Existing(Box<LoadPlan>, Option<u64>, f64),
    Relocate(Box<gv_media::RelocationPlan>, PathBuf, Option<u64>),
    Demo(usize),
}
enum Scan {
    File(u64, gv_media::Discovery, bool),
    Done(u64, usize, Option<String>),
    Imported(u64, String, Vec<PathBuf>),
}
enum Job {
    Folder(u64, PathBuf),
    Import(u64, String, Vec<PathBuf>),
}
enum Background {
    Wave(Ticket, gv_media::WavePlan),
    Analyze(String, u64, u64, Box<LoadPlan>),
}

struct Decoded {
    ticket: Ticket,
    version: Option<u64>,
    indexed: bool,
    located: Option<gv_media::Located>,
    refill: Option<gv_media::WavePlan>,
    result: Result<Box<Prepared>>,
}
type Loader = SyncSender<(Ticket, Decode)>;
type Tokens = Arc<[AtomicU64; 3]>;

/// Only one folder or M3U scan can be current. The controller and the
/// playlist writer both submit jobs. Compare the ticket even when finishing
/// an old scan, so its reply cannot dismiss the new task in the console.
#[derive(Default)]
struct Imports {
    next: AtomicU64,
    active: AtomicU64,
}
impl Imports {
    fn begin(&self) -> Result<u64> {
        let id = self
            .next
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_add(1))
            .map_err(|_| anyhow::anyhow!("Trop de demandes d’import"))?
            + 1;
        self.active
            .compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| anyhow::anyhow!("Terminez ou arrêtez l’import en cours"))?;
        Ok(id)
    }
    fn current(&self) -> u64 {
        self.active.load(Ordering::Acquire)
    }
    fn finish(&self, id: u64) -> bool {
        id != 0
            && self
                .active
                .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
}

pub struct Catalog {
    pub read_only: bool,
    pub read_only_reason: Option<String>,
    budget: Arc<budget::Budget>,
    jobs: Option<SyncSender<Request>>,
    folders: Option<SyncSender<Job>>,
    imports: Arc<Imports>,
    jobs_by_deck: Tokens,
    closed: Arc<AtomicBool>,
    pub replies: Receiver<Reply>,
    workers: Vec<JoinHandle<()>>,
}

impl Catalog {
    pub fn new(dir: PathBuf) -> Result<Self> {
        let (db, dir, read_only_reason) = match sets::persistent(&dir) {
            Ok((db, dir)) => (db, dir, None),
            Err(e) => {
                // Keep user paths, SQLite details and document contents private.
                let reason = match e.downcast_ref::<std::io::Error>().map(|e| e.kind()) {
                    Some(std::io::ErrorKind::StorageFull) => {
                        "Espace insuffisant pour la bibliothèque"
                    }
                    Some(
                        std::io::ErrorKind::PermissionDenied
                        | std::io::ErrorKind::ReadOnlyFilesystem,
                    ) => "Dossier des données inaccessible en écriture",
                    Some(_) => "Données locales inaccessibles",
                    None if e.to_string().contains("Migration déjà") => {
                        "Une autre migration est en cours"
                    }
                    None if e.to_string().contains("lecture seule") => {
                        "Bibliothèque en lecture seule"
                    }
                    None => "Bibliothèque ou set incompatible ou endommagé",
                };
                (
                    Library::open(Path::new(":memory:"))?,
                    dir,
                    Some(reason.to_owned()),
                )
            }
        };
        let read_only = read_only_reason.is_some();
        let budget = Arc::new(budget::Budget::default());
        let (jobs, requests) = mpsc::sync_channel(64);
        let (tx, replies) = mpsc::sync_channel(48);
        let (folders, scan_jobs) = mpsc::sync_channel(2);
        let (ready, scans) = mpsc::sync_channel(1);
        let imports = Arc::new(Imports::default());
        let closed = Arc::new(AtomicBool::new(false));
        let jobs_by_deck = Tokens::default();
        let scanner = Scanner {
            db: (!read_only)
                .then(|| Library::open_reader(&dir.join("library.sqlite")))
                .transpose()?,
            imports: imports.clone(),
            closed: closed.clone(),
            tx: ready,
        };
        let mut workers = vec![
            thread::Builder::new()
                .name("analyse".into())
                .spawn(move || {
                    for job in scan_jobs {
                        if scanner.closed.load(Ordering::Acquire) || scanner.run(job).is_err() {
                            break;
                        }
                    }
                })?,
        ];
        let (done, decoded) = mpsc::sync_channel(3);
        let mut loaders = vec![];
        for i in 0..3 {
            let (send, loads) = mpsc::sync_channel::<(Ticket, Decode)>(2);
            let stop = closed.clone();
            let latest = jobs_by_deck.clone();
            let output = done.clone();
            let admission = Arc::clone(&budget);
            workers.push(
                thread::Builder::new()
                    .name(format!("lecture-{i}"))
                    .spawn(move || {
                        for (ticket, job) in loads {
                            let cancelled = || {
                                stop.load(Ordering::Acquire)
                                    || latest[i].load(Ordering::Acquire) != ticket.work
                            };
                            let indexed =
                                matches!(job, Decode::Existing(..) | Decode::Relocate(..));
                            let mut located = None;
                            let mut refill = match &job {
                                Decode::Existing(plan, ..) if plan.needs_wave() => {
                                    Some(plan.wave_plan())
                                }
                                _ => None,
                            };
                            let mut version = if let Decode::Existing(_, v, _) = &job {
                                *v
                            } else {
                                None
                            };
                            let result = admission
                                .run(cancelled, || match job {
                                    Decode::File(path, pins) => {
                                        let media =
                                            gv_media::prepare_cancellable(&path, &cancelled)?;
                                        // Identify the content before resolving a concert revision,
                                        // including when the file has been moved or renamed.
                                        version = pins.get(&media.track.id).copied();
                                        Ok(media)
                                    }
                                    Decode::Existing(plan, _, frame) => {
                                        plan.decode_at(frame, &cancelled)
                                    }
                                    Decode::Relocate(plan, path, pin) => {
                                        let (bound, verified) = plan.bind(&path, &cancelled)?;
                                        version = pin;
                                        refill = bound.needs_wave().then(|| bound.wave_plan());
                                        located = Some(verified);
                                        bound.decode(&cancelled)
                                    }
                                    Decode::Demo(i) => Ok(demo::prepare(i)),
                                })
                                .map(Box::new);
                            if output
                                .send(Decoded {
                                    ticket,
                                    version,
                                    indexed,
                                    located,
                                    refill,
                                    result,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })?,
            );
            loaders.push(send);
        }
        // Long, cache-only scans and comparisons are independent of deck
        // admission, SQL and the import queue. The writer emits Load before
        // accepting the matching Wave, even on a very short track.
        let (background, tasks) = mpsc::sync_channel(6);
        let (complete, completed) = mpsc::sync_channel(3);
        let stop = closed.clone();
        let latest = jobs_by_deck.clone();
        workers.push(
            thread::Builder::new()
                .name("comparaison".into())
                .spawn(move || {
                    for task in tasks {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        let reply = match task {
                            Background::Wave(ticket, plan) => {
                                let cancelled = || {
                                    stop.load(Ordering::Acquire)
                                        || latest[ticket.deck].load(Ordering::Acquire)
                                            != ticket.work
                                };
                                let result = plan.rebuild(&cancelled);
                                if cancelled() {
                                    continue;
                                }
                                let Ok((id, wave)) = result else { continue };
                                Reply::Wave(ticket, id, wave)
                            }
                            Background::Analyze(id, version, work, plan) => {
                                let result = plan
                                    .compare(&|| {
                                        stop.load(Ordering::Acquire)
                                            || latest[2].load(Ordering::Acquire) != work
                                    })
                                    .map(Box::new);
                                Reply::Analysis(id, version, result)
                            }
                        };
                        if complete.send(reply).is_err() {
                            break;
                        }
                    }
                })?,
        );
        let (views, results) = mpsc::sync_channel(3);
        let reader = if read_only {
            None
        } else {
            let db = Library::open_reader(&dir.join("library.sqlite"))?;
            let (reader, worker) = read::Reader::spawn(db, closed.clone(), views)?;
            workers.push(worker);
            Some(reader)
        };
        let mut writer = Writer {
            reader,
            pending_preview: None,
            pending_waves: Default::default(),
            background,
            db,
            dir,
            read_only,
            loaders,
            latest: jobs_by_deck.clone(),
            imports: imports.clone(),
            scan_jobs: folders.clone(),
            preview: None,
            import: Default::default(),
        };
        workers.push(
            thread::Builder::new()
                .name("catalogue".into())
                .spawn(move || {
                    let send = |result: Result<Option<Reply>>| -> bool {
                        match result.unwrap_or_else(|e| Some(Reply::Error(format!("{e:#}")))) {
                            Some(reply) => tx.send(reply).is_ok(),
                            None => true,
                        }
                    };
                    loop {
                        // One of each per turn prevents a full UI queue from starving a load or import.
                        let mut busy = false;
                        if let Ok(result) = decoded.try_recv() {
                            if !send(Ok(Some(writer.finish(result)))) {
                                break;
                            }
                            busy = true;
                        }
                        writer.schedule_waves();
                        if let Ok(reply) = completed.try_recv() {
                            if !send(writer.complete(reply)) {
                                break;
                            }
                            busy = true;
                        }
                        if let Ok(output) = results.try_recv() {
                            if !send(writer.receive_read(output)) {
                                break;
                            }
                            busy = true;
                        }
                        if writer.import.pending
                            && (writer
                                .import
                                .last_refresh
                                .is_some_and(|t| t.elapsed() >= Duration::from_millis(350))
                                || writer.import.id != writer.imports.current())
                            && !send(Ok(writer.import.publish()))
                        {
                            break;
                        }
                        if let Ok(item) = scans.try_recv() {
                            if matches!(item, Scan::Done(..))
                                && writer.import.pending
                                && !send(Ok(writer.import.publish()))
                            {
                                break;
                            }
                            if !send(writer.scan(item)) {
                                break;
                            }
                            busy = true;
                        }
                        let wait = if busy {
                            Duration::ZERO
                        } else {
                            Duration::from_millis(2)
                        };
                        match requests.recv_timeout(wait) {
                            Ok(req) => {
                                if !send(writer.execute(req)) {
                                    break;
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                        }
                    }
                })?,
        );
        Ok(Self {
            read_only,
            read_only_reason,
            budget,
            jobs: Some(jobs),
            folders: Some(folders),
            imports,
            jobs_by_deck,
            closed,
            replies,
            workers,
        })
    }
    pub fn initial_demo(&self, i: usize) -> Result<Prepared> {
        ensure!(i < demo::IDS.len(), "Démo inconnue");
        self.budget.run(
            || self.closed.load(Ordering::Acquire),
            || Ok(demo::prepare(i)),
        )
    }
    pub fn submit(&self, request: Request) -> Result<()> {
        ensure!(
            !self.read_only
                || !matches!(
                    request,
                    Request::Save(_)
                        | Request::Restore
                        | Request::OpenSet(_)
                        | Request::ConfirmSet(..)
                ),
            "Bibliothèque en lecture seule, sets indisponibles pour cette session temporaire"
        );
        self.jobs
            .as_ref()
            .context("Catalogue fermé")?
            .try_send(request)
            .map_err(|_| anyhow::anyhow!("Bibliothèque occupée, réessayez"))
    }
    /// Decode work can outlive a session or be replaced before admission.
    /// Keep a distinct monotonically increasing ticket across session resets.
    pub fn invalidate(&self, deck: usize) -> u64 {
        self.jobs_by_deck[deck].fetch_add(1, Ordering::AcqRel) + 1
    }
    pub fn import_id(&self) -> Option<u64> {
        let id = self.imports.current();
        (id != 0).then_some(id)
    }
    pub fn cancel_import(&self, id: u64) -> Result<()> {
        ensure!(self.imports.finish(id), "Import terminé ou remplacé");
        Ok(())
    }
    pub fn import(&self, root: PathBuf) -> Result<u64> {
        let folders = self.folders.as_ref().context("Catalogue fermé")?;
        let id = self.imports.begin()?;
        folders.try_send(Job::Folder(id, root)).map_err(|_| {
            self.imports.finish(id);
            anyhow::anyhow!("Une analyse est déjà en cours")
        })?;
        Ok(id)
    }
}
impl Drop for Catalog {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        self.folders.take();
        self.jobs.take();
        // Drain bounded mailboxes even if the GUI was stopped mid-load.
        while self.replies.recv().is_ok() {}
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}
#[cfg(test)]
fn page(db: &mut Library, q: &Query) -> Result<(Vec<Track>, usize)> {
    page_cancellable(db, q, &|| false)
}

fn page_cancellable(
    db: &mut Library,
    q: &Query,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<Track>, usize)> {
    ensure!(
        q.queue.len() <= QUEUE_LIMIT && q.history.len() <= QUEUE_LIMIT,
        "File ou historique trop long"
    );
    ensure!(q.text.len() <= 2048, "Recherche trop longue");
    let search = q.text.trim().to_lowercase();
    let filter = gv_media::TrackFilter::parse(&q.text)?;
    let load = |db: &mut Library, id: &str| -> Result<Track> {
        if let Some(i) = demo::IDS.iter().position(|v| *v == id) {
            return Ok(q.exercise(i));
        }
        db.get_at(id, q.pins.get(id).copied()).or_else(|_| {
            Ok(Track {
                id: id.to_owned(),
                title: if q.pins.contains_key(id) {
                    "Version concert introuvable"
                } else {
                    "Titre introuvable"
                }
                .into(),
                artist: String::new(),
                key: String::new(),
                bpm: 0.,
                energy: 0.,
                duration: 0.,
                confidence: 0.,
                missing: true,
                favorite: false,
                path: PathBuf::new(),
                version: q.pins.get(id).copied().unwrap_or(0),
                tags: vec![],
                entry: None,
            })
        })
    };
    if matches!(q.mode.as_str(), "queue" | "history") {
        let history = q.mode == "history";
        let ids = if history { &q.history } else { &q.queue };
        let mut tracks = Vec::with_capacity(PAGE);
        let mut resolved = HashMap::<&str, Track>::new();
        let mut total = 0;
        // A set's order is authoritative. History is displayed newest first,
        // without grouping repeated plays or leaking another set's entries.
        for i in 0..ids.len() {
            ensure!(!cancelled(), "Recherche remplacée");
            if search.is_empty() && (i < q.offset || tracks.len() == PAGE) {
                total += 1;
                continue;
            }
            let id = &ids[if history { ids.len() - 1 - i } else { i }];
            let mut track = if let Some(row) = resolved.get(id.as_str()) {
                row.clone()
            } else {
                let row = load(db, id)?;
                resolved.insert(id, row.clone());
                row
            };
            track.entry = Some(if history { ids.len() - i } else { i + 1 } as u64);
            if filter.matches(&track) {
                if total >= q.offset && tracks.len() < PAGE {
                    tracks.push(track);
                }
                total += 1;
            }
        }
        return Ok((tracks, total));
    }
    let mut prefix = vec![];
    if q.demo && matches!(q.mode.as_str(), "all" | "favorite") {
        for i in 0..2 {
            let t = q.exercise(i);
            if (q.mode == "all" || t.favorite) && filter.matches(&t) {
                prefix.push(t);
            }
        }
    }
    let n = prefix.len();
    let mut list = prefix.into_iter().skip(q.offset).collect::<Vec<_>>();
    let (page, total) = db.browse_concert(
        &q.mode,
        &q.text,
        q.offset.saturating_sub(n),
        PAGE - list.len(),
        &q.pins,
        cancelled,
    )?;
    list.extend(page);
    Ok((list, n + total))
}
struct Scanner {
    db: Option<Library>,
    imports: Arc<Imports>,
    closed: Arc<AtomicBool>,
    tx: SyncSender<Scan>,
}
impl Scanner {
    fn run(&self, job: Job) -> Result<()> {
        let id = match &job {
            Job::Folder(id, _) | Job::Import(id, ..) => *id,
        };
        let cancelled = || self.closed.load(Ordering::Acquire) || id != self.imports.current();
        let mut errors = 0;
        let mut last = None;
        let collect = matches!(&job, Job::Import(..));
        let mut visit = |path: &Path| -> Result<()> {
            ensure!(!cancelled(), "Import annulé");
            match gv_media::discover_cancellable(path, self.db.as_ref(), &cancelled) {
                Ok(media) => self
                    .tx
                    .send(Scan::File(id, media, collect))
                    .map_err(|_| anyhow::anyhow!("Catalogue fermé"))?,
                Err(e) => {
                    errors += 1;
                    last = Some(e.to_string());
                }
            }
            Ok(())
        };
        let mut playlist = None;
        match job {
            Job::Folder(_, root) => {
                if let Err(e) = walk::walk(&root, 0, &cancelled, &mut visit) {
                    errors += 1;
                    last = Some(e.to_string())
                }
            }
            Job::Import(_, name, paths) => {
                let mut seen = std::collections::HashSet::new();
                for path in &paths {
                    if seen.insert(path) && visit(path).is_err() {
                        break;
                    }
                }
                playlist = Some((name, paths));
            }
        }
        if !cancelled() {
            if let Some((name, paths)) = playlist {
                self.tx
                    .send(Scan::Imported(id, name, paths))
                    .map_err(|_| anyhow::anyhow!("Catalogue fermé"))?;
            }
            self.tx
                .send(Scan::Done(id, errors, last))
                .map_err(|_| anyhow::anyhow!("Catalogue fermé"))?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Progress {
    pending: bool,
    last_refresh: Option<Instant>,
    id: u64,
    count: usize,
    errors: usize,
    last: Option<String>,
    tracks: HashMap<PathBuf, String>,
}

impl Progress {
    fn publish(&mut self) -> Option<Reply> {
        self.pending = false;
        self.last_refresh = Some(Instant::now());
        Some(Reply::Refresh)
    }
}

struct Writer {
    reader: Option<read::Reader>,
    pending_preview: Option<u64>,
    pending_waves: [Option<Background>; 3],
    background: SyncSender<Background>,
    db: Library,
    dir: PathBuf,
    read_only: bool,
    loaders: Vec<Loader>,
    latest: Tokens,
    imports: Arc<Imports>,
    scan_jobs: SyncSender<Job>,
    preview: Option<(u64, Vec<PathBuf>)>,
    import: Progress,
}
impl Writer {
    fn lists(&self) -> Result<Reply> {
        let sets = if self.read_only {
            vec![]
        } else {
            sets::list(&self.dir)?
        };
        Ok(Reply::Lists(sets, self.db.playlists()?))
    }

    fn scan(&mut self, scan: Scan) -> Result<Option<Reply>> {
        let id = match &scan {
            Scan::File(id, ..) | Scan::Done(id, ..) | Scan::Imported(id, ..) => *id,
        };
        if id != self.imports.current() {
            return Ok(None);
        }
        if self.import.id != id {
            self.import = Progress {
                id,
                ..Default::default()
            }
        }
        let p = &mut self.import;
        match scan {
            Scan::File(_, media, collect) => {
                let (path, id) = match self.db.index_discovery(media) {
                    Ok(entry) => entry,
                    Err(e) => {
                        p.errors += 1;
                        p.last = Some(e.to_string());
                        return Ok(None);
                    }
                };
                p.count += 1;
                if collect {
                    p.tracks.insert(path, id);
                }
                // Keep a full availability scan from restarting on every
                // short file while still publishing the final import state.
                if p.last_refresh.is_none() {
                    Ok(p.publish())
                } else {
                    p.pending = true;
                    Ok(None)
                }
            }
            Scan::Imported(_, name, paths) => {
                let items = paths
                    .iter()
                    .filter_map(|path| p.tracks.get(path).cloned())
                    .collect::<Vec<_>>();
                ensure!(!items.is_empty(), "Aucun titre à importer");
                self.db.create_list(&name, None, &items)?;
                p.pending = false;
                Ok(Some(self.lists()?))
            }
            Scan::Done(_, errors, last) => {
                let message = format!(
                    "Titres indexés {} · Erreurs {} {}",
                    p.count,
                    p.errors + errors,
                    last.or_else(|| p.last.take()).unwrap_or_default()
                );
                let count = p.count;
                let failed = p.errors + errors != 0;
                self.import = Progress::default();
                if !self.imports.finish(id) {
                    return Ok(None);
                }
                Ok(Some(if failed {
                    Reply::Error(message)
                } else {
                    Reply::Indexed(id, count, message)
                }))
            }
        }
    }

    fn load(&mut self, t: Ticket, input: Input) -> Result<()> {
        let loader = self.loaders.get(t.deck).context("Lecteur invalide")?;
        ensure!(
            self.latest[t.deck].load(Ordering::Acquire) == t.work,
            "Chargement annulé"
        );
        let job = match input {
            Input::File(path, pins) => Decode::File(path, pins),
            Input::Id(id) => {
                if let Some(i) = demo::IDS.iter().position(|v| *v == id) {
                    Decode::Demo(i)
                } else {
                    Decode::Existing(Box::new(self.db.load_plan(&id, None)?), None, 0.)
                }
            }
            Input::Relocate(id, path, pin) => {
                Decode::Relocate(Box::new(self.db.relocation_plan(&id, pin)?), path, pin)
            }
            Input::Pinned(id, v) => {
                Decode::Existing(Box::new(self.db.load_plan(&id, Some(v))?), Some(v), 0.)
            }
            Input::Exact {
                id,
                version,
                concert,
                frame,
            } => {
                let pin = concert.then_some(version);
                let plan = self.db.load_plan(&id, pin)?;
                ensure!(plan.version() == version, "Version modifiée · réécouter");
                Decode::Existing(Box::new(plan), pin, frame)
            }
        };
        loader
            .try_send((t, job))
            .map_err(|_| anyhow::anyhow!("Lecteur déjà occupé"))
    }

    fn finish(&mut self, result: Decoded) -> Reply {
        let t = result.ticket;
        Reply::Load(
            t,
            result.result.and_then(|mut media| {
                ensure!(
                    self.latest[t.deck].load(Ordering::Acquire) == t.work,
                    "Chargement annulé"
                );
                if !demo::IDS.contains(&media.track.id.as_str()) {
                    if !result.indexed {
                        self.db.index(&media)?;
                    }
                    let decoded = media.preparation.version;
                    self.db.restore_version(&mut media, result.version)?;
                    ensure!(
                        !result.indexed || decoded == media.preparation.version,
                        "Version modifiée · réécouter"
                    );
                    if let Some(located) = result.located {
                        self.db.attach_location(located)?;
                    }
                    if let Some(plan) = result.refill {
                        self.pending_waves[t.deck] = Some(Background::Wave(t, plan));
                    }
                }
                Ok(media)
            }),
        )
    }

    // Keep at most one waiting refill per deck during a burst. Newer
    // replacements supersede older tickets, including when the queue is full.
    fn schedule_waves(&mut self) {
        for (i, pending) in self.pending_waves.iter_mut().enumerate() {
            if let Some(task @ Background::Wave(ticket, _)) = pending.take()
                && self.latest[i].load(Ordering::Acquire) == ticket.work
                && let Err(mpsc::TrySendError::Full(task)) = self.background.try_send(task)
            {
                *pending = Some(task);
            }
        }
    }

    fn complete(&self, reply: Reply) -> Result<Option<Reply>> {
        if let Reply::Wave(ticket, id, samples) = &reply {
            if self.latest[ticket.deck].load(Ordering::Acquire) != ticket.work {
                return Ok(None);
            }
            // Even a full disk must not prevent use of in-memory peaks.
            let _ = self.db.store_wave(id, samples);
        }
        Ok(Some(reply))
    }

    fn execute(&mut self, request: Request) -> Result<Option<Reply>> {
        let reply = match request {
            Request::Load(ticket, spec) => {
                return Ok(self
                    .load(ticket, spec)
                    .err()
                    .map(|e| Reply::Load(ticket, Err(e))));
            }
            Request::Browse(q) => return self.read(read::Task::Browse(q)),
            Request::Favorite(id) => {
                self.db.favorite(&id)?;
                Reply::Refresh
            }
            Request::History(id) => {
                self.db.history(&id)?;
                return Ok(None);
            }
            Request::Analyze(id, version) => {
                let dispatched = self.db.load_plan(&id, Some(version)).and_then(|plan| {
                    self.background
                        .try_send(Background::Analyze(
                            id.clone(),
                            version,
                            self.latest[2].load(Ordering::Acquire),
                            Box::new(plan),
                        ))
                        .map_err(|_| anyhow::anyhow!("Analyse déjà occupée"))
                });
                return Ok(dispatched
                    .err()
                    .map(|e| Reply::Analysis(id, version, Err(e))));
            }
            Request::Prepare(id, p) => {
                let result = self.db.revise(&id, *p).map(Box::new);
                Reply::Prepared(id, result)
            }
            Request::Revert(id, v, redo) => {
                let result = self.db.revert(&id, v, redo).map(Box::new);
                Reply::Prepared(id, result)
            }
            Request::Save(set) => Reply::Saved(sets::save(&self.dir, set, &self.db)?),
            Request::ConfirmSet(id, revision) => {
                sets::confirm(&self.dir, &id, revision)?;
                return Ok(None);
            }
            Request::Restore | Request::OpenSet(_) => {
                let key = if let Request::OpenSet(key) = request {
                    Some(key)
                } else {
                    None
                };
                let (s, backup) = sets::restore(&self.dir, key.as_deref())?;
                Reply::Restore(s, backup)
            }
            Request::Lists => self.lists()?,
            Request::CreateList(name, query) => {
                self.db.create_list(&name, query.as_deref(), &[])?;
                self.lists()?
            }
            Request::DeleteList(id) => {
                self.db.delete_list(id)?;
                self.lists()?
            }
            Request::Append(id, track) => {
                self.db.append(id, &track)?;
                self.lists()?
            }
            Request::Remove(id, entry) => {
                self.db.remove(id, entry)?;
                self.lists()?
            }
            Request::Move(id, entry, to) => {
                self.db.move_entry(id, entry, to)?;
                self.lists()?
            }
            Request::Materialize(id) => return self.read(read::Task::Materialize(id)),
            Request::PreviewM3u(token, path) => return self.read(read::Task::Preview(token, path)),
            Request::ImportM3u(token, name) => {
                ensure!(
                    self.preview.as_ref().is_some_and(|(v, _)| *v == token),
                    "Aperçu de liste périmé"
                );
                let (_, paths) = self
                    .preview
                    .as_mut()
                    .context("Prévisualiser la liste avant de confirmer")?;
                ensure!(!paths.is_empty(), "Aucun fichier disponible");
                let id = self.imports.begin()?;
                let paths = std::mem::take(paths);
                self.preview = None;
                if let Err(e) = self.scan_jobs.try_send(Job::Import(id, name, paths)) {
                    self.imports.finish(id);
                    let (mpsc::TrySendError::Full(job) | mpsc::TrySendError::Disconnected(job)) = e;
                    if let Job::Import(_, _, paths) = job {
                        self.preview = Some((token, paths));
                    }
                    anyhow::bail!("Import occupé");
                }
                return Ok(None);
            }
            Request::ExportM3u(id, path) => return self.read(read::Task::Export(id, path)),
        };
        Ok(Some(reply))
    }
}
