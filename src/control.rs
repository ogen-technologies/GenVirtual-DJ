//! Single owner of the session. Qt consumes immutable snapshots and posts intentions.
//! The control loop continues while Qt is blocked in a native dialog or repaint.
mod admission;
mod audio;
mod editor;
mod front;
mod view;
pub use front::Front;
mod devices;
mod library;
mod safety;
mod sync;
mod transfer;
mod trial;
use crate::{
    catalog::{
        Catalog, Input, M3uPreview, PAGE, Playlist, Query, Reply, Request, Set, SetInfo, Ticket,
    },
    demo,
    driver::Session,
    jack::{Client, Profile},
    runtime::{Epoch, Event, Generation, GestureId, Plan, Receipt},
};
use anyhow::{Context, Result, bail, ensure};
use editor::{Editor, PREVIEW, PendingEdit};
use gv_core::Action;
use gv_media::{Preparation, Prepared, Track};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::{
    env,
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub fn data_root() -> Result<PathBuf> {
    front::directory()
}
pub type MidiOptions = (String, Option<PathBuf>);
struct Intent {
    seen: admission::Observation,
    serial: u64,
    name: String,
    deck: usize,
    value: f64,
    text: String,
}
fn gesture_end(name: &str, value: f64) -> bool {
    matches!(name, "cue" | "nudge") && value == 0. || name == "scratch" && value < 0.
}
impl Intent {
    fn urgent(&self) -> bool {
        gesture_end(&self.name, self.value)
            || matches!(
                self.name.as_str(),
                "previewStop" | "cancelTest" | "cancelLaunch" | "disconnect"
            )
    }
}
pub struct View {
    seen: admission::Observation,
    pub json: String,
    pub page: Arc<String>,
    pub waves: [Arc<String>; 3],
}
fn local(text: &str) -> Result<PathBuf> {
    if let Some(path) = text.strip_prefix("file://") {
        let path = path
            .strip_prefix("localhost/")
            .map_or(path, |rest| &path[path.len() - rest.len() - 1..]);
        ensure!(path.starts_with('/'), "Choisissez un fichier local");
        let mut bytes = Vec::with_capacity(path.len());
        let mut it = path.bytes();
        while let Some(c) = it.next() {
            let byte = if c == b'%' {
                let mut nibble = || {
                    it.next()
                        .and_then(|b| (b as char).to_digit(16))
                        .context("URL locale incorrecte")
                };
                (nibble()? * 16 + nibble()?) as u8
            } else {
                c
            };
            ensure!(byte != 0, "Chemin invalide");
            bytes.push(byte);
        }
        Ok(PathBuf::from(OsString::from_vec(bytes)))
    } else {
        let path = PathBuf::from(text);
        ensure!(path.is_absolute(), "Fichier local absolu requis");
        Ok(path)
    }
}

struct Candidate {
    generation: Generation,
    media: Box<Prepared>,
    transfer: bool,
}

#[derive(Default)]
struct Slot {
    requested: Generation,
    active: Generation,
    loading: bool,
    confirmed: Option<Generation>,
    require_stopped: bool,
    unresolved: Option<String>,
    media: Option<Box<Prepared>>,
    // Keep an offered plan until its own retirement. A newer request may
    // arrive after audio adopted the previous one but before we read its ACK.
    candidates: Vec<Candidate>,
    wave: Arc<String>,
    pcm_alert: bool,
    wave_rev: u64,
    logged: bool,
    preview: bool,
    bar_approved: bool,
}
impl Slot {
    fn id(&self) -> &str {
        self.media.as_ref().map_or("", |p| p.track.id.as_str())
    }
    fn update_wave(&mut self) {
        self.wave_rev += 1;
        self.wave = Arc::new(self.media.as_ref().map_or_else(
            || "[]".into(),
            |p| {
                let values = p
                    .wave
                    .iter()
                    .map(|v| ((v * 1000.).round() / 1000.).min(1.))
                    .collect::<Vec<_>>();
                serde_json::to_string(&values).unwrap_or_else(|_| "[]".into())
            },
        ));
    }
}
struct Control {
    safety: safety::Safety,
    trial: Option<trial::Trial>,
    session: Session,
    slots: [Slot; 3],
    transfers: transfer::Transfers,
    editor: Editor,
    origin: GestureId,
    writes: BTreeMap<String, PendingEdit>,
    diagnostic: bool,
    timings: VecDeque<[u64; 3]>,
    reporting: Option<JoinHandle<Result<()>>>,
    previous_jack: Option<Value>,
    set: Option<Set>,
    sets: Vec<SetInfo>,
    playlists: Vec<Playlist>,
    m3u: Option<M3uPreview>,
    db: Catalog,
    tracks: Vec<Track>,
    page: Arc<String>,
    mode: String,
    offset: usize,
    total: usize,
    query: String,
    query_seq: u64,
    query_pending: bool,
    query_error: bool,
    stop_barrier: u64,
    stage: bool,
    m3u_seq: u64,
    library_rev: u64,
    refresh: Option<Instant>,
    queue: Vec<String>,
    queue_pending: bool,
    favorites: [bool; 2],
    audio: audio::OutputState,
    exercise_load: Option<[Generation; 2]>,
    probe: Option<Client>,
    profile: Profile,
    selection: Vec<String>,
    disarmed: bool,
    was_lost: bool,
    protected: bool,
    quantize: bool,
    reference: usize,
    notice: String,
    error: bool,
    demo: bool,
    exercise_session: bool,
    midi: Option<crate::midi::Midi>,
    devices: devices::Devices,
    history: Vec<String>,
    demo_undo: [Vec<Preparation>; 2],
    demo_prep: [Option<Preparation>; 2],
}
impl Control {
    fn new(dir: PathBuf, demo: bool, proof: bool) -> Result<Self> {
        let catalog = Catalog::new(dir.clone())?;
        let safety = safety::Safety::open(dir.join("v2"), catalog.read_only || proof || demo);
        let mut this = Self {
            devices: devices::Devices::new(&safety.dir),
            safety,
            trial: if proof {
                None
            } else {
                trial::Trial::from_env()
            },
            session: Session::new(Epoch(1), None)?,
            slots: Default::default(),
            transfers: Default::default(),
            editor: Editor::new(),
            origin: GestureId(0),
            writes: BTreeMap::new(),
            diagnostic: false,
            timings: VecDeque::with_capacity(256),
            reporting: None,
            previous_jack: None,
            set: None,
            sets: vec![],
            playlists: vec![],
            m3u: None,
            db: catalog,
            tracks: vec![],
            page: Arc::new("[]".into()),
            mode: "all".into(),
            offset: 0,
            total: 0,
            query: String::new(),
            query_seq: 0,
            query_pending: false,
            query_error: false,
            stop_barrier: 0,
            stage: false,
            m3u_seq: 0,
            library_rev: 0,
            refresh: None,
            queue: vec![],
            queue_pending: false,
            favorites: [false; 2],
            audio: Default::default(),
            exercise_load: None,
            probe: None,
            profile: Profile::Komplete,
            selection: vec![],
            disarmed: false,
            was_lost: false,
            protected: true,
            quantize: false,
            reference: 0,
            notice: "Choisissez vos sorties audio, puis chargez un titre.".into(),
            error: false,
            demo,
            exercise_session: demo,
            midi: None,
            history: vec![],
            demo_undo: Default::default(),
            demo_prep: Default::default(),
        };
        if demo {
            for i in 0..2 {
                this.slots[i].preview = proof;
                let ticket = this.ticket(i, false)?;
                this.offer(ticket, Box::new(this.db.initial_demo(i)?))?;
            }
            this.exercise_load = Some(std::array::from_fn(|i| this.slots[i].requested));
            this.info("Chargement des exercices · Journal de session inactif");
        }
        if this.db.read_only {
            let reason = this
                .db
                .read_only_reason
                .as_deref()
                .unwrap_or("Bibliothèque inaccessible");
            this.problem(format!("Lecture seule · {reason}. Bibliothèque temporaire, les corrections resteront en mémoire."));
        }
        this.db.submit(Request::Lists)?;
        this.browse()?;
        Ok(this)
    }
    fn info(&mut self, message: impl Into<String>) {
        self.notice = message.into();
        self.error = false;
    }
    fn problem(&mut self, message: impl Into<String>) {
        self.notice = message.into();
        self.error = true;
    }
    fn browse(&mut self) -> Result<()> {
        self.query_seq += 1;
        let submitted = self.db.submit(Request::Browse(Query {
            seq: self.query_seq,
            mode: self.mode.clone(),
            text: self.query.clone(),
            offset: self.offset,
            queue: self.queue.clone(),
            pins: self
                .set
                .as_ref()
                .map(|s| s.pins.clone())
                .unwrap_or_default(),
            history: self.history.clone(),
            demo: self.demo,
            favorites: self.favorites,
            exercises: self.project_exercises(),
        }));
        self.query_pending = submitted.is_ok();
        self.query_error = submitted.is_err();
        submitted
    }
    fn refresh(&mut self) {
        self.refresh
            .get_or_insert(Instant::now() + Duration::from_millis(60));
    }
    fn ticket(&mut self, i: usize, confirm: bool) -> Result<Ticket> {
        ensure!(
            !self.safety.stage_receipts.iter().any(|e| e.deck == i),
            "Attendez la confirmation du repère ou de la grille"
        );
        let live = i < 2 && self.session.snapshot.live[i];
        ensure!(
            !live || (!self.protected && confirm),
            "Remplacement refusé · platine en façade"
        );
        self.supersede_transfer(i);
        let slot = &mut self.slots[i];
        slot.requested.0 += 1;
        slot.require_stopped = false;
        slot.confirmed = (confirm && live && !self.protected).then_some(slot.active);
        slot.loading = true;
        self.session.remote.invalidate(i, slot.requested);
        Ok(Ticket {
            work: self.db.invalidate(i),
            deck: i,
            generation: slot.requested,
            epoch: self.session.epoch,
        })
    }
    fn offer(&mut self, ticket: Ticket, mut media: Box<Prepared>) -> Result<()> {
        if let Some(j) = demo::IDS.iter().position(|k| *k == media.track.id)
            && let Some(p) = &self.demo_prep[j]
        {
            library::install(&mut media, p)?;
        }
        if self.slots[ticket.deck].requested != ticket.generation
            || self.session.epoch != ticket.epoch
        {
            return Ok(());
        }
        let transfer = self.transfer_offer(ticket, &media)?;
        let slot = &mut self.slots[ticket.deck];
        let plan = Plan {
            deck: ticket.deck,
            epoch: ticket.epoch,
            generation: ticket.generation,
            source: media.source.clone(),
            replace: if self.protected { None } else { slot.confirmed },
        };
        let admission = match transfer {
            Some(guard) => self.session.remote.transfer(plan, guard),
            None => self.session.remote.load_checked(plan, slot.require_stopped),
        };
        if let Err(e) = admission {
            slot.loading = false;
            bail!(e);
        }
        slot.candidates.push(Candidate {
            generation: ticket.generation,
            media,
            transfer: transfer.is_some(),
        });
        Ok(())
    }
    fn request(&mut self, i: usize, input: Input, confirm: bool) -> Result<()> {
        let t = self.ticket(i, confirm)?;
        if let Err(e) = self.db.submit(Request::Load(t, input)) {
            self.slots[i].loading = false;
            return Err(e);
        }
        self.info(format!(
            "Chargement · {}…",
            ["Platine A", "Platine B", "Préparation"][i]
        ));
        Ok(())
    }
    fn handle_reply(&mut self, reply: Reply) -> Result<()> {
        match reply {
            Reply::Load(t, result) => {
                let i = t.deck;
                if self.session.epoch != t.epoch || t.generation != self.slots[i].requested {
                    return Ok(());
                }
                match result {
                    Ok(item) => {
                        if let Err(e) = self.offer(t, item) {
                            self.slots[i].loading = false;
                            self.transfer_retired(i, t.generation, false);
                            return Err(e);
                        }
                        self.refresh();
                    }
                    Err(e) => {
                        self.slots[i].loading = false;
                        self.transfer_retired(i, t.generation, false);
                        return Err(e.context(
                            "Titre indisponible · réimportez le fichier déplacé ou ignorez-le",
                        ));
                    }
                }
            }
            Reply::Analysis(id, version, result) => {
                if self
                    .safety
                    .analysis_pending
                    .as_ref()
                    .is_some_and(|(t, v)| *t == id && *v == version)
                {
                    self.safety.analysis_pending = None;
                    if self.slots[PREVIEW].id() == id && self.editor.draft.version == version {
                        self.safety.analysis = Some((id, version, result?));
                        self.info("Nouvelle analyse disponible · vérifiez les propositions");
                    }
                }
            }
            Reply::Wave(ticket, id, wave) => {
                if ticket.epoch == self.session.epoch {
                    let slot = &mut self.slots[ticket.deck];
                    if slot.active == ticket.generation
                        && slot.id() == id
                        && let Some(media) = &mut slot.media
                    {
                        media.wave = wave;
                        slot.update_wave();
                    } else if let Some(candidate) = slot
                        .candidates
                        .iter_mut()
                        .find(|c| c.generation == ticket.generation && c.media.track.id == id)
                    {
                        candidate.media.wave = wave;
                    }
                }
            }
            Reply::Refresh => self.refresh(),
            Reply::Page(seq, result) if seq == self.query_seq => {
                self.query_pending = false;
                self.query_error = result.is_err();
                self.library_rev += 1;
                let error = match result {
                    Ok((rows, total)) => {
                        self.tracks = rows;
                        self.total = total;
                        None
                    }
                    Err(error) => {
                        self.tracks.clear();
                        self.total = 0;
                        Some(error)
                    }
                };
                self.page = Arc::new(self.page_rows().to_string());
                if let Some(error) = error {
                    return Err(error);
                }
                if self.total <= self.offset && self.offset > 0 {
                    self.offset = 0;
                    self.browse()?;
                }
            }
            Reply::Page(..) => {}
            Reply::Prepared(id, result) => self.commit_preparation(id, result)?,
            Reply::Saved(set) => {
                self.db
                    .submit(Request::ConfirmSet(set.id.clone(), set.revision))?;
                self.info(format!("Set enregistré · révision {}", set.revision));
                self.set = Some(set);
                self.queue_changed();
                self.db.submit(Request::Lists)?;
                self.browse()?;
            }
            Reply::Lists(sets, lists) => {
                self.playlists = lists;
                self.sets = sets;
                if self.mode.starts_with("list:")
                    && !self
                        .playlists
                        .iter()
                        .any(|p| self.mode == format!("list:{}", p.id))
                {
                    self.mode = "all".into();
                    self.offset = 0;
                }
                self.refresh();
            }
            Reply::PreviewM3u(preview) => {
                if self.m3u_seq == preview.token {
                    self.m3u = Some(preview);
                }
            }
            Reply::Queue(ids) => {
                self.queue_pending = false;
                self.accept_queue()?;
                ensure!(!self.frozen(), "Set figé · file conservée");
                self.queue = ids?;
                self.queue_changed();
                self.mode = "queue".into();
                self.query.clear();
                self.offset = 0;
                self.browse()?;
                self.info(format!("File préparée · {} titres", self.queue.len()));
            }
            Reply::Restore(set, backup) => {
                self.require_idle()?;
                ensure!(
                    !self.dirty() && self.writes.is_empty(),
                    "Terminez la préparation avant restauration"
                );
                self.replace_session(None, true)?;
                self.set = Some(set.clone());
                self.mode = "queue".into();
                self.query.clear();
                self.offset = 0;
                self.disarmed = true;
                self.reference = set.reference;
                self.quantize = set.quantize;
                self.queue = set.queue;
                self.queue_changed();
                self.history = set.history;
                self.restore_decks(set.decks)?;
                self.browse()?;
                self.db.submit(Request::ConfirmSet(set.id, set.revision))?;
                self.info(if backup {
                    "Révision précédente récupérée · sorties désarmées"
                } else {
                    "Set ouvert · sorties désarmées"
                });
            }
            Reply::Indexed(id, count, m) => {
                if let Some(t) = &mut self.trial {
                    t.indexed(id, count);
                }
                self.info(m);
            }
            Reply::Info(m) => self.info(m),
            Reply::Error(m) => self.problem(m),
        }
        Ok(())
    }
    fn poll(&mut self) {
        if self.reporting.as_ref().is_some_and(|h| h.is_finished())
            && let Some(h) = self.reporting.take()
        {
            match h.join() {
                Ok(Ok(())) => self.info("Rapport JSON enregistré"),
                Ok(Err(e)) => self.problem(format!("Rapport · {e:#}")),
                Err(_) => self.problem("Échec du rapport audio"),
            }
        }
        if let Err(e) = self.session.check() {
            self.session.recorder.stop();
            self.disarmed = true;
            if let Err(restart) = self.replace_session(None, false) {
                self.problem(restart.to_string());
            } else {
                self.audio.fail(&e.to_string());
                self.problem(format!("{e} · reprise manuelle"));
            }
        }
        self.poll_audio();
        if let Some(client) = self.session.jack_mut()
            && client.measuring()
        {
            match client.collect() {
                Ok(Some(m)) => self.info(m),
                Err(e) => {
                    client.cancel_test();
                    self.problem(e.to_string());
                }
                Ok(None) => (),
            }
        }
        if self.session.jack().is_some_and(Client::lost) && !self.was_lost {
            self.cancel_preview();
            self.was_lost = true;
            self.problem("Casque déconnecté · préécoute coupée, façade maintenue");
        }
        if let Some(mut next) = self.session.remote.latest() {
            let previous = &self.session.snapshot;
            for i in 0..2 {
                let stamp = previous.stamps[i];
                if stamp.generation == next.stamps[i].generation
                    && stamp.grid.0 > next.stamps[i].grid.0
                {
                    next.stamps[i].grid = stamp.grid;
                    let old = previous.state.decks[i];
                    let d = &mut next.state.decks[i];
                    (d.bpm, d.first, d.cues) = (old.bpm, old.first, old.cues);
                }
            }
            self.session.snapshot = next;
        }
        while let Some(retired) = self.session.remote.retire_visible(&self.session.snapshot) {
            let i = retired.deck;
            let slot = &mut self.slots[i];
            let latest = slot.requested == retired.generation;
            if latest {
                slot.loading = false;
            }
            let candidate = slot
                .candidates
                .iter()
                .position(|c| c.generation == retired.generation)
                .map(|n| slot.candidates.swap_remove(n));
            let cancelled_transfer = !latest
                && !slot.loading
                && !self.error
                && candidate.as_ref().is_some_and(|c| c.transfer);
            if let Some(reason) = retired.rejected {
                self.audio.reject_resume();
                if latest {
                    self.problem(reason);
                } else if cancelled_transfer {
                    self.info(format!("Transfert vers {} annulé", ["A", "B"][i]));
                }
            } else if let Some(Candidate { media, .. }) = candidate {
                slot.active = retired.generation;
                slot.logged = false;
                slot.pcm_alert = false;
                if i == PREVIEW {
                    self.editor.reset(&media.preparation);
                }
                slot.bar_approved =
                    media.preparation.approved || demo::IDS.contains(&media.track.id.as_str());
                slot.unresolved = None;
                slot.media = Some(media);
                slot.update_wave();
                if i == PREVIEW {
                    if latest {
                        self.info("Fiche de préparation prête");
                    }
                } else if cancelled_transfer {
                    self.info(format!("{} déjà chargée avant l’annulation", ["A", "B"][i]));
                } else if latest && !self.error && !self.demo {
                    self.info(format!("Platine {} prête", ["A", "B"][i]));
                }
            }
            self.transfer_retired(i, retired.generation, retired.rejected.is_none());
        }
        if let Some(targets) = self.exercise_load
            && self.slots[..2].iter().all(|slot| !slot.loading)
        {
            self.exercise_load = None;
            if (0..2)
                .all(|i| self.slots[i].active == targets[i] && self.slots[i].id() == demo::IDS[i])
                && !self.error
            {
                self.info(if self.exercise_session {
                    "Exercices prêts · 120 et 128 BPM · Journal de session inactif"
                } else {
                    "Exercices prêts · 120 et 128 BPM"
                });
            }
        }
        for i in 0..3 {
            let slot = &mut self.slots[i];
            if !slot.pcm_alert
                && let Some(err) = slot.media.as_ref().and_then(|m| m.source.pcm.read_error())
            {
                slot.pcm_alert = true;
                self.problem(format!("{} · {err}", ["A", "B", "Préparation"][i]));
            }
        }
        let stamp = self.session.snapshot.preview_stamp;
        let preview = &self.slots[PREVIEW];
        if preview.media.is_some()
            && preview.active == stamp.generation
            && self.editor.autoplay == Some(stamp.generation)
        {
            self.editor.autoplay = None;
            if self.session.ready()
                && !self.disarmed
                && !self.was_lost
                && self.session.snapshot.state.independent
                && let Err(e) = self
                    .post(PREVIEW, Action::Gain(self.editor.gain), false)
                    .and_then(|_| self.post(PREVIEW, Action::Play(true), false))
            {
                self.problem(e.to_string());
            }
        }
        for _ in 0..256 {
            let Some(r) = self.session.remote.receipt() else {
                break;
            };
            if let Err(e) = self.received(r) {
                self.audio.reject_resume();
                self.problem(e.to_string());
            }
        }
        for i in 0..2 {
            let slot = &mut self.slots[i];
            if slot.preview
                && slot.active == self.session.snapshot.stamps[i].generation
                && let Some(m) = &slot.media
            {
                let midpoint = m.source.len as f64 / 2.;
                slot.preview = false;
                let _ = self.post(i, Action::Seek(midpoint), false);
                continue;
            }
            if self.session.snapshot.live[i]
                && !slot.logged
                && slot.media.is_some()
                && self.session.snapshot.stamps[i].generation == slot.active
            {
                slot.logged = true;
                let id = slot.id().to_owned();
                if self.history.len() >= 1024 {
                    self.history.remove(0);
                }
                self.history.push(id.clone());
                if !demo::IDS.contains(&id.as_str()) {
                    let _ = self.db.submit(Request::History(id));
                }
                if self.mode == "history" {
                    self.refresh();
                }
            }
        }
        if let Some(midi) = self.midi.as_mut() {
            let commands = midi.poll(&self.session.snapshot);
            self.origin = GestureId(1);
            for command in commands {
                if let Err(e) = self.command(&command.name, command.deck, command.value, "") {
                    self.problem(e.to_string());
                }
            }
        }
        self.origin = GestureId(0);
        self.monitor_trial();
        self.receive_takes();
        self.safety_poll();
        self.revalidate_transfers();
        for _ in 0..16 {
            let Ok(reply) = self.db.replies.try_recv() else {
                break;
            };
            if let Err(e) = self.handle_reply(reply) {
                self.problem(format!("{e:#}"));
            }
        }
        if self.refresh.is_some_and(|t| Instant::now() >= t) {
            self.refresh = None;
            if let Err(e) = self.browse() {
                self.problem(e.to_string());
            }
        }
    }
    fn post(&mut self, i: usize, action: Action, quantized: bool) -> Result<()> {
        self.submit_action(i, action, quantized).map(|_| ())
    }
    fn submit_action(
        &mut self,
        i: usize,
        action: Action,
        quantized: bool,
    ) -> Result<crate::runtime::Sequence> {
        let s = &self.session.snapshot;
        let stamp = if i == PREVIEW {
            s.preview_stamp
        } else {
            s.stamps[i]
        };
        let reference = match action {
            Action::Sync | Action::Launch { .. } => Some(s.stamps[1 - i]),
            _ if quantized && self.quantize => Some(s.stamps[self.reference]),
            _ => None,
        };
        let requested = self.session.jack().and_then(Client::request_frame);
        let seq = self
            .session
            .remote
            .send_at(
                Event {
                    stamp,
                    action,
                    reference,
                    protect: self.protected,
                },
                self.origin,
                requested,
            )
            .map_err(anyhow::Error::msg)?;
        if self.origin != GestureId(1)
            && let Some(midi) = &mut self.midi
        {
            let axis = match action {
                Action::Fader(_) => "fader",
                Action::Gain(_) if i == PREVIEW => "previewGain",
                Action::Gain(_) => "gain",
                Action::Eq(0, _) => "low",
                Action::Eq(1, _) => "mid",
                Action::Eq(2, _) => "high",
                Action::Filter(_) => "filter",
                Action::Fx(..) | Action::SelectFx(_) | Action::Wet(_) => "wet",
                Action::Cross(_) => "cross",
                Action::Blend(_) => "blend",
                Action::Master(_) => "master",
                Action::Headphones(_) => "headphones",
                Action::Speed(_)
                | Action::Tempo
                | Action::Lock(_)
                | Action::Sync
                | Action::Launch { .. } => "speed",
                _ => return Ok(seq),
            };
            midi.external(i, axis, seq);
        }
        Ok(seq)
    }
    fn dispatch(&mut self, intent: Intent) {
        if let Err(e) = self.admit(&intent) {
            self.problem(e.to_string());
            return;
        }
        if intent.text == "pointer" && matches!(intent.name.as_str(), "cue" | "scratch" | "nudge") {
            self.origin = GestureId(2);
        }
        let result = match intent.name.as_str() {
            "previewTransfer" => intent
                .seen
                .transfer(intent.deck)
                .and_then(|guard| self.preview_transfer(intent.deck, guard)),
            "cancelLaunch" => intent.seen.launch(intent.deck).and_then(|(stamp, seq)| {
                self.session
                    .remote
                    .cancel_launch(stamp, seq)
                    .map(|_| ())
                    .map_err(anyhow::Error::msg)
            }),
            _ => self.command(&intent.name, intent.deck, intent.value, &intent.text),
        };
        self.origin = GestureId(0);
        if let Err(e) = result {
            if matches!(
                intent.name.as_str(),
                "connect" | "ports" | "test" | "arm" | "listen" | "loopback"
            ) {
                self.audio.problem = format!("{e:#}");
            }
            self.problem(format!("{e:#}"));
        }
    }

    fn command(&mut self, name: &str, i: usize, v: f64, text: &str) -> Result<()> {
        ensure!(i < 2 && v.is_finite(), "Paramètre ou platine invalide");
        ensure!(
            !self.audio.opening()
                || gesture_end(name, v)
                || matches!(
                    name,
                    "stop"
                        | "cancelTest"
                        | "report"
                        | "previewStop"
                        | "cancelImport"
                        | "stage"
                        | "safetySetup"
                ),
            "Ouverture audio en cours · Ctrl+Maj+Espace pour annuler"
        );
        let value = v as f32;
        let s = self.session.snapshot;
        let d = s.state.decks[i];
        match name {
            n if n.starts_with("midi") || n == "keyboardSave" => {
                self.midi_command(name, v, text)?
            }
            "beginTrial" => self.begin_trial()?,
            "safetySetup" => self.safety.inspecting = v != 0.,
            "draftInspect" | "draftAdopt" | "draftDiscard" | "recoverSession" | "exportData"
            | "recoverTake" | "captureAck" | "previewAnalyse" | "acceptAnalysis" => {
                self.safety_command(name, v, text)?
            }
            "stage" => self.stage = v > 0.,
            "protect" => {
                self.protected = !self.protected;
                self.info(if self.protected {
                    "Protection activée"
                } else {
                    "Protection désactivée"
                });
            }
            "quantize" => {
                self.quantize = !self.quantize;
                if !self.quantize {
                    self.session.remote.quantize_off();
                }
            }
            "sync" => self.sync_command(i, Action::Sync)?,
            "launchBeat" | "launchBar" => self.sync_command(
                i,
                Action::Launch {
                    bar: name == "launchBar",
                },
            )?,
            "cancelLaunch" => self.post(i, Action::CancelLaunch, false)?,
            "reference" => {
                if d.lock {
                    self.post(i, Action::Lock(false), false)?;
                }
                self.select_reference(i);
            }
            "stop" => self.emergency_stop(),
            "previewTransfer" => {
                let guard = crate::runtime::TransferGuard::new(&s, i, s.state.preview.pos)
                    .map_err(anyhow::Error::msg)?;
                self.preview_transfer(i, guard)?;
            }
            n if n.starts_with("preview") => self.preview_command(name, i, v, text)?,
            "disconnect" | "connect" | "ports" | "cancelTest" | "heard" | "loopback" | "report"
            | "test" | "arm" | "scanAudio" | "listen" => self.audio_command(name, v, text)?,
            n if n.starts_with("list") || n.starts_with("m3u") => {
                self.lists_command(name, v, text)?
            }
            "recallRange" => {
                ensure!(self.session.ready() && !self.disarmed, "Sorties désarmées");
                self.deck_range(i, v)?;
            }
            "saveAs" | "freeze" => self.save_set(true, name == "freeze", text)?,
            "openSet" => {
                self.require_idle()?;
                ensure!(!self.dirty(), "Terminez la fiche avant de changer de set");
                self.db.submit(Request::OpenSet(text.into()))?;
            }
            "demo" => {
                self.require_idle()?;
                ensure!(
                    !self.dirty() && !self.frozen(),
                    "Terminez la préparation ou dupliquez ce set avant la démo"
                );
                ensure!(
                    self.session.jack().is_none() && self.probe.is_none() || self.audio.quick(),
                    "Déconnectez les sorties de mixage avant de charger les exercices"
                );
                self.demo = true;
                self.disarmed = false;
                for (j, id) in demo::IDS.iter().enumerate() {
                    self.request(j, Input::Id(id.to_string()), false)?;
                }
                self.exercise_load = Some(std::array::from_fn(|j| self.slots[j].requested));
                self.info("Chargement des exercices…");
            }
            "record" => {
                if self.session.recorder.active() {
                    self.session.recorder.stop();
                    self.info("Finalisation de la prise…");
                } else {
                    ensure!(
                        self.session.ready() && !self.disarmed,
                        "Armez une sortie ou démarrez la simulation"
                    );
                    let mut path = local(text)?;
                    if path.extension().is_none() {
                        path.set_extension("wav");
                    }
                    ensure!(
                        path.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("wav")),
                        "Choisissez une sortie .wav"
                    );
                    self.start_take(path)?;
                    self.info("Enregistrement du master · WAV 32 bits");
                }
            }
            "import" => {
                let import_id = self.db.import(local(text)?)?;
                if let Some(t) = &mut self.trial {
                    t.imported(import_id);
                }
                self.info("Analyse du dossier en arrière-plan…");
            }
            "cancelImport" => {
                self.db
                    .cancel_import(text.parse().context("Import invalide")?)?;
                self.info("Import arrêté · titres déjà indexés conservés");
            }
            "cancel" => {
                self.supersede_transfer(i);
                let slot = &mut self.slots[i];
                if slot.loading {
                    self.db.invalidate(i);
                    slot.requested.0 += 1;
                    self.session.remote.invalidate(i, slot.requested);
                    slot.loading = false;
                    self.info(format!("Chargement annulé · platine {}", ["A", "B"][i]));
                }
            }
            "load" => self.request_row(i, text, v == 1.)?,
            "relocate" => {
                #[derive(serde::Deserialize)]
                struct Relocation {
                    id: String,
                    path: String,
                }
                let entry: Relocation = serde_json::from_str(text)?;
                ensure!(
                    self.tracks.iter().any(|t| t.id == entry.id && t.missing),
                    "Titre à retrouver absent de la sélection"
                );
                let pin = self
                    .set
                    .as_ref()
                    .and_then(|s| s.pins.get(&entry.id))
                    .copied();
                self.request(
                    i,
                    Input::Relocate(entry.id, local(&entry.path)?, pin),
                    false,
                )?;
            }
            "open" => self.request(
                i,
                Input::File(
                    local(text)?,
                    self.set
                        .as_ref()
                        .map(|s| s.pins.clone())
                        .unwrap_or_default(),
                ),
                v == 1.,
            )?,
            "favorite" => {
                if let Some(j) = demo::IDS.iter().position(|v| *v == text) {
                    self.favorites[j] = !self.favorites[j];
                    self.browse()?;
                } else {
                    self.db.submit(Request::Favorite(text.into()))?;
                }
            }
            "queue" => {
                ensure!(!self.frozen(), "Set figé · file protégée");
                ensure!(!self.queue_pending, "Préparation de la file en cours");
                if self.mode == "queue" {
                    ensure!(
                        v.fract() == 0. && (1.0..=1024.).contains(&v),
                        "Occurrence absente"
                    );
                    let j = v as usize - 1;
                    ensure!(
                        self.queue.get(j).is_some_and(|id| id == text),
                        "File modifiée · resélectionnez le titre"
                    );
                    self.queue.remove(j);
                } else if let Some(j) = self.queue.iter().position(|id| id == text) {
                    self.queue.remove(j);
                } else {
                    ensure!(
                        self.queue.len() < 1024 && self.tracks.iter().any(|t| t.id == text),
                        "Titre absent ou file pleine"
                    );
                    self.queue.push(text.into());
                }
                self.queue_changed();
                self.browse()?;
            }
            "library" => {
                ensure!(
                    matches!(text, "all" | "favorite" | "queue" | "history")
                        || self
                            .playlists
                            .iter()
                            .any(|p| text == format!("list:{}", p.id)),
                    "Vue inconnue"
                );
                self.mode = text.into();
                self.offset = 0;
                self.browse()?;
            }
            "search" => {
                self.query = text.into();
                self.offset = 0;
                self.browse()?;
            }
            "page" => {
                self.offset = (v as usize).min(self.total);
                self.browse()?;
            }
            "undo" | "redo" => {
                ensure!(
                    !s.live[i] && !d.playing,
                    "Arrêtez la platine avant d’annuler une version"
                );
                let p = self.slots[i]
                    .media
                    .as_ref()
                    .context("Platine vide")?
                    .preparation
                    .clone();
                self.prepare_write(i, p, Some(name == "redo"))?;
            }
            "save" => self.save_set(false, false, text)?,
            "restore" => {
                self.require_idle()?;
                self.db.submit(Request::Restore)?;
            }
            _ => {
                ensure!(
                    self.session.ready() && !self.disarmed,
                    "Sorties désarmées · validez le routage ou revenez en simulation"
                );
                if matches!(name, "setHot" | "clearHot" | "first" | "bpm") {
                    ensure!(
                        self.stage || !self.frozen(),
                        "Set figé · dupliquez-le avant modification"
                    );
                    ensure!(
                        self.safety.capacity(i, self.slots[i].id()),
                        "Brouillons pleins · examinez les corrections"
                    );
                    if let Some(w) = self.writes.get(self.slots[i].id()) {
                        ensure!(
                            w.deck == i && !w.revert,
                            "Une autre version est en cours d’enregistrement"
                        );
                    }
                }
                if matches!(name, "tempo" | "phase" | "lock") && !(name == "lock" && d.lock) {
                    ensure!(
                        i != self.reference,
                        "Choisissez l’autre platine comme référence"
                    );
                    ensure!(
                        self.slots[..2].iter().all(|x| x.media.is_some()),
                        "Chargez les deux platines"
                    );
                    if name == "lock" {
                        ensure!(
                            self.slots[..2].iter().all(|x| x
                                .media
                                .as_ref()
                                .is_some_and(
                                    |p| p.preparation.approved || p.track.confidence >= 0.45
                                )),
                            "Vérifiez la grille avant de verrouiller"
                        );
                    }
                }
                if matches!(name, "hot" | "setHot" | "clearHot" | "fx") {
                    let limit = if name == "fx" { 4. } else { 7. };
                    ensure!(
                        v.fract() == 0. && (0.0..=limit).contains(&v),
                        "Indice invalide"
                    );
                }
                let action = match name {
                    "play" => Action::Play(!d.playing || s.held[i]),
                    "cue" => Action::Cue(v > 0.),
                    "pfl" => Action::TogglePfl,
                    "gain" => Action::Gain(value),
                    "fader" => Action::Fader(value),
                    "speed" => Action::Speed(v),
                    "seek" => Action::Seek(v),
                    "loop" => Action::Loop(v),
                    "loopIn" => Action::LoopIn,
                    "loopOut" => Action::LoopOut,
                    "cutIn" => Action::CutIn(v),
                    "keyLock" => Action::KeyLock(!d.key_lock),
                    "curve" => Action::Curve(v > 0.),
                    "hot" => Action::Hot(v as u8),
                    "setHot" => Action::SetHot(v as u8),
                    "clearHot" => Action::ClearHot(v as u8),
                    "jump" => Action::Jump(v),
                    "slip" => Action::Slip(!d.slip),
                    "nudge" => Action::Nudge(v),
                    "scratch" => Action::Scratch(v),
                    "tempo" => Action::Tempo,
                    "phase" => Action::Phase,
                    "lock" => Action::Lock(!d.lock),
                    "bpm" => Action::Grid {
                        bpm: v,
                        first: d.first,
                    },
                    "first" => Action::Grid {
                        bpm: d.bpm,
                        first: v,
                    },
                    "low" => Action::Eq(0, value),
                    "mid" => Action::Eq(1, value),
                    "high" => Action::Eq(2, value),
                    "filter" => Action::Filter(value),
                    "fx" => Action::SelectFx(v as u8),
                    "wet" => Action::Wet(value),
                    "cross" => Action::Cross(value),
                    "blend" => Action::Blend(value),
                    "headphones" => Action::Headphones(value),
                    "master" => Action::Master(value),
                    _ => bail!("Commande inconnue"),
                };
                let timed = matches!(
                    action,
                    Action::Play(true) | Action::Loop(_) | Action::Hot(_) | Action::Jump(_)
                ) && !s.held[i];
                let seq = self.submit_action(i, action, timed)?;
                if matches!(
                    action,
                    Action::SetHot(_) | Action::ClearHot(_) | Action::Grid { .. }
                ) {
                    self.safety.stage_receipts.push(safety::EditReceipt {
                        seq,
                        deck: i,
                        staged: self.stage || self.session.jack().is_some(),
                        first_only: name == "first",
                    });
                    self.revalidate_transfers();
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
