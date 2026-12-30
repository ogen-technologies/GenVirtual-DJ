//! Automatic session checkpoints contain references and human edits only.
//! Filesystem and database operations never run on the audio thread.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::ffi::OsStrExt,
    path::Path,
};

const JOURNAL_LIMIT: u64 = 16 << 20;
const MAX_DRAFTS: usize = 256;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    token: u64,
    id: String,
    title: String,
    deck: usize,
    base: Preparation,
    edit: Preparation,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    schema: u8,
    clean: bool,
    set: Option<Set>,
    decks: [Option<String>; 2],
    reference: usize,
    quantize: bool,
    queue: Vec<String>,
    history: Vec<String>,
    drafts: Vec<Draft>,
    editor: Option<Draft>,
}

pub(super) fn read_small(path: &Path, max: u64) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= max,
        "Fichier local hors limites"
    );
    let mut bytes = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= max,
        "Fichier modifié pendant la lecture"
    );
    Ok(bytes)
}
fn parse(bytes: &[u8]) -> Result<Checkpoint> {
    let state: Checkpoint = serde_json::from_slice(bytes)?;
    ensure!(
        state.schema == 1
            && state.reference < 2
            && state.queue.len() <= 1024
            && state.history.len() <= 1024
            && state.drafts.len() + usize::from(state.editor.is_some()) <= MAX_DRAFTS + 1,
        "Journal incompatible"
    );
    if let Some(set) = &state.set {
        set.validate()?;
    }
    for id in state
        .decks
        .iter()
        .flatten()
        .chain(&state.queue)
        .chain(&state.history)
        .chain(state.drafts.iter().chain(&state.editor).map(|d| &d.id))
    {
        ensure!(
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "Identifiant invalide"
        );
    }
    let mut tokens = std::collections::BTreeSet::new();
    for d in state.drafts.iter().chain(&state.editor) {
        ensure!(
            d.deck <= PREVIEW
                && tokens.insert(d.token)
                && d.token < 9_007_199_254_740_991
                && d.title.len() <= 4096
                && d.edit.anchors.len() <= 4096
                && d.base.anchors.len() <= 4096,
            "Brouillon invalide"
        );
    }
    Ok(state)
}
pub(super) fn atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(name))?;
    File::open(dir)?.sync_all()?;
    Ok(())
}
// Bound the encoded buffer while it is being built. A collection of otherwise
// valid variable grids can exceed the journal limit well before MAX_DRAFTS.
#[derive(Default)]
struct JournalBytes(Vec<u8>);
impl Write for JournalBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > JOURNAL_LIMIT as usize - self.0.len() {
            return Err(std::io::Error::other(
                "Journal de plus de 16 Mio · appliquez ou écartez des brouillons",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn checkpoint(dir: &Path, bytes: Vec<u8>) -> Result<Vec<u8>> {
    parse(&bytes)?;
    let dir_lock = File::open(dir)?;
    dir_lock.lock()?;
    if let Ok(old) = read_small(&dir.join("session.json"), JOURNAL_LIMIT)
        && parse(&old).is_ok()
    {
        if old == bytes {
            // A forced verification before export should not rotate away the
            // previous revision when the current snapshot is already fresh.
            return Ok(bytes);
        }
        atomic(dir, "session.previous", &old)?;
    }
    atomic(dir, "session.json", &bytes)?;
    Ok(bytes)
}
type JournalJob = JoinHandle<Result<Vec<u8>>>;
pub(super) struct EditReceipt {
    pub seq: crate::runtime::Sequence,
    pub deck: usize,
    pub staged: bool,
    pub first_only: bool,
}
pub(super) struct Safety {
    pub dir: PathBuf,
    lock: Option<File>,
    last: Instant,
    saving: Option<JournalJob>,
    last_saved: Vec<u8>,
    journal_failure: Option<String>,
    available: Option<Checkpoint>,
    auto_resume: bool,
    pub drafts: Vec<Draft>,
    serial: u64,
    pub capture_error: String,
    pub take: Option<PathBuf>,
    job: Option<JoinHandle<Result<String>>>,
    pub analysis: Option<(String, u64, Box<gv_media::AnalysisSuggestion>)>,
    pub analysis_pending: Option<(String, u64)>,
    pub stage_receipts: Vec<EditReceipt>,
    pub applying: Option<(String, u64)>,
    pub inspecting: bool,
    warning: String,
}
impl Safety {
    pub fn open(dir: PathBuf, disabled: bool) -> Self {
        let lock = if disabled {
            None
        } else {
            File::options()
                .create(true)
                .append(true)
                .open(dir.join("session.lock"))
                .ok()
                .filter(|f| f.try_lock().is_ok())
        };
        let mut warning = String::new();
        let mut available = None;
        let mut take = None;
        if lock.is_some() {
            for name in ["session.json", "session.previous"] {
                let path = dir.join(name);
                if path.exists() {
                    match read_small(&path, JOURNAL_LIMIT).and_then(|b| parse(&b)) {
                        Ok(saved) => {
                            available = Some(saved);
                            break;
                        }
                        Err(_) => {
                            warning = "Journal endommagé · vérifiez la révision de secours".into()
                        }
                    }
                }
            }
            if let Ok(bytes) = read_small(&dir.join("pending-take"), 32768)
                && !bytes.is_empty()
            {
                let path = PathBuf::from(OsString::from_vec(bytes));
                if path.is_absolute() {
                    take = Some(last_segment(&path));
                }
            }
        } else if !disabled {
            warning = "Journal indisponible · profil occupé ou non inscriptible".into();
        }
        let mut drafts = available
            .as_ref()
            .map(|s| s.drafts.clone())
            .unwrap_or_default();
        if let Some(saved) = &available
            && let Some(draft) = &saved.editor
            && drafts.len() <= MAX_DRAFTS
        {
            drafts.push(draft.clone());
        }
        let serial = drafts.iter().map(|d| d.token).max().unwrap_or(0);
        let auto_resume = available.as_ref().is_some_and(|s| !s.clean);
        let capture_error = if take.is_some() {
            "Prise interrompue · récupération disponible".into()
        } else {
            String::new()
        };
        Self {
            dir,
            lock,
            warning,
            inspecting: false,
            last: Instant::now(),
            saving: None,
            last_saved: vec![],
            journal_failure: None,
            available,
            auto_resume,
            drafts,
            serial,
            capture_error,
            take,
            job: None,
            analysis: None,
            analysis_pending: None,
            stage_receipts: vec![],
            applying: None,
        }
    }
    pub fn previous_edit(&self, deck: usize, item: &Prepared) -> Option<&Preparation> {
        self.drafts
            .iter()
            .find(|d| {
                d.deck == deck
                    && d.id == item.track.id
                    && d.base.version == item.preparation.version
            })
            .map(|d| &d.edit)
    }
    pub fn retain(&mut self, deck: usize, media: &Prepared, edit: Preparation) -> Result<()> {
        let base = &media.preparation;
        let id = &media.track.id;
        self.serial += 1;
        if let Some(d) = self
            .drafts
            .iter_mut()
            .find(|d| d.id == *id && d.deck == deck && d.base.version == base.version)
        {
            d.edit = edit;
            d.token = self.serial;
        } else {
            ensure!(
                self.drafts.len() < MAX_DRAFTS,
                "Brouillons pleins · examinez les corrections"
            );
            self.drafts.push(Draft {
                token: self.serial,
                id: id.clone(),
                title: media.track.title.chars().take(256).collect(),
                deck,
                base: base.clone(),
                edit,
            });
        }
        Ok(())
    }
    pub fn has_editor_space(&self) -> bool {
        self.drafts.len() <= MAX_DRAFTS
    }
    pub fn capacity(&self, deck: usize, id: &str) -> bool {
        self.drafts.len() + self.stage_receipts.len() < MAX_DRAFTS
            || self.drafts.iter().any(|d| d.id == id && d.deck == deck)
    }
    pub fn committed(&mut self, id: &str, success: bool) {
        if let Some((track, token)) = &self.applying
            && track == id
        {
            if success {
                self.drafts.retain(|d| d.token != *token);
            }
            self.applying = None;
        }
    }
    pub(super) fn collect_journal(&mut self) -> Result<()> {
        if let Some(worker) = self.saving.take() {
            match worker
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Journal interrompu")))
            {
                Ok(bytes) => {
                    self.last_saved = bytes;
                    self.journal_failure = None;
                }
                Err(e) => {
                    let message = format!("Journal non enregistré · {e:#}");
                    self.journal_failure = Some(message.clone());
                    bail!(message);
                }
            }
        }
        Ok(())
    }
}

fn last_segment(path: &Path) -> PathBuf {
    if let Ok(bytes) = read_small(&path.with_added_extension("segments"), 2 << 20)
        && let Some(n) = String::from_utf8_lossy(&bytes).lines().rev().find_map(|s| {
            s.strip_prefix("open ")?
                .split_whitespace()
                .next()?
                .parse::<u32>()
                .ok()
        })
        && n > 1
    {
        return path.with_extension(format!("{n:03}.wav"));
    }
    path.to_owned()
}

impl Control {
    fn checkpoint_state(&self, clean: bool) -> Checkpoint {
        let editor = self.slots[PREVIEW]
            .media
            .as_ref()
            .filter(|_| self.dirty())
            .map(|m| Draft {
                token: self.safety.serial + 1,
                id: m.track.id.clone(),
                title: m.track.title.chars().take(256).collect(),
                deck: PREVIEW,
                base: m.preparation.clone(),
                edit: self.editor.draft.clone(),
            });
        Checkpoint {
            schema: 1,
            clean,
            set: self.set.clone(),
            decks: self.deck_refs(),
            reference: self.reference,
            quantize: self.quantize,
            queue: self.queue.clone(),
            history: self.history.clone(),
            drafts: self.safety.drafts.clone(),
            editor,
        }
    }
    pub(super) fn checkpoint_now(&mut self, clean: bool) -> Result<()> {
        self.queue_checkpoint(clean, false)
    }
    fn queue_checkpoint(&mut self, clean: bool, verify: bool) -> Result<()> {
        if self.safety.lock.is_none() {
            ensure!(
                !verify || (!self.dirty() && self.safety.drafts.is_empty()),
                "Journal indisponible · enregistrez vos corrections avant l’export"
            );
            return Ok(());
        }
        self.safety.collect_journal()?;
        let state = self.checkpoint_state(clean);
        if state.decks.iter().all(Option::is_none)
            && state.queue.is_empty()
            && state.editor.is_none()
            && state.drafts.is_empty()
            && self.safety.last_saved.is_empty()
            && state.set.is_none()
        {
            return Ok(());
        }
        let mut buffer = JournalBytes::default();
        serde_json::to_writer(&mut buffer, &state)?;
        let bytes = buffer.0;
        if !verify && self.safety.journal_failure.is_none() && bytes == self.safety.last_saved {
            return Ok(());
        }
        let dir = self.safety.dir.clone();
        let job = thread::Builder::new()
            .name("journal-session".into())
            .spawn(move || checkpoint(&dir, bytes))?;
        self.safety.saving = Some(job);
        Ok(())
    }
    pub(super) fn finish_safety(&mut self) {
        if let Some(worker) = self.safety.job.take() {
            let _ = worker.join();
        }
        // Even after a failed periodic write, try once to save the final state.
        if let Err(e) = self.safety.collect_journal() {
            eprintln!("{e:#}");
        }
        if let Err(e) = self
            .checkpoint_now(true)
            .and_then(|_| self.safety.collect_journal())
        {
            eprintln!("Journal de session · {e:#}");
        }
        if !self.safety.warning.is_empty() {
            eprintln!("{}", self.safety.warning);
        }
    }
    pub(super) fn safety_poll(&mut self) {
        if self.safety.saving.as_ref().is_some_and(|w| w.is_finished())
            && let Err(e) = self.safety.collect_journal()
        {
            self.problem(e.to_string());
        }
        if self.safety.job.as_ref().is_some_and(|w| w.is_finished())
            && let Some(job) = self.safety.job.take()
        {
            match job.join() {
                Ok(Ok(message)) => self.info(message),
                Ok(Err(e)) => self.problem(format!("Opération interrompue · {e:#}")),
                Err(_) => self.problem("Opération interrompue"),
            }
        }
        if self.safety.auto_resume && self.session.remote.idle() {
            self.safety.auto_resume = false;
            if let Err(e) = self.recover_session() {
                self.problem(e.to_string());
            }
        }
        if self.safety.last.elapsed() >= Duration::from_secs(1)
            && self.safety.saving.is_none()
            && !self.slots.iter().any(|s| s.loading)
            && self.writes.is_empty()
        {
            self.safety.last = Instant::now();
            if let Err(e) = self.checkpoint_now(false) {
                let message = format!("Journal non enregistré · {e:#}");
                if self.safety.journal_failure.as_ref() != Some(&message) {
                    self.safety.journal_failure = Some(message.clone());
                    self.problem(message);
                }
            }
        }
    }
    fn recover_session(&mut self) -> Result<()> {
        self.require_idle()?;
        ensure!(
            !self.dirty() && self.writes.is_empty(),
            "Terminez la préparation en cours"
        );
        let state = self
            .safety
            .available
            .clone()
            .context("Aucune session antérieure")?;
        self.replace_session(None, true)?;
        self.disarmed = true;
        self.set = state.set;
        self.queue = state.queue;
        self.queue_changed();
        self.history = state.history;
        self.reference = state.reference;
        self.quantize = state.quantize;
        self.restore_decks(state.decks)?;
        self.browse()?;
        self.info("Session récupérée · sorties désarmées · vérifiez les brouillons");
        Ok(())
    }
    pub(super) fn close_recorder(&mut self) {
        self.session.recorder.finish();
        self.receive_takes();
    }
    pub(super) fn receive_takes(&mut self) {
        while let Ok(result) = self.session.recorder.results.try_recv() {
            self.end_trial(result.is_ok());
            match result {
                Ok(n) => {
                    if self.safety.lock.is_some()
                        && self.safety.take.is_some()
                        && let Err(e) = atomic(&self.safety.dir, "pending-take", &[])
                    {
                        self.safety.warning = e.to_string();
                    }
                    self.safety.take = None;
                    self.info(format!(
                        "Prise finalisée · {:.1} s",
                        n as f64 / self.session.rate as f64
                    ));
                }
                Err(e) => {
                    self.safety.take = self.safety.take.as_deref().map(last_segment);
                    self.safety.capture_error = format!("Prise interrompue · {e:#}");
                    self.problem(self.safety.capture_error.clone());
                }
            }
        }
    }
    pub(super) fn start_take(&mut self, path: PathBuf) -> Result<()> {
        self.receive_takes();
        ensure!(
            self.safety.capture_error.is_empty(),
            "Vérifiez la prise interrompue dans Sauvegardes"
        );
        ensure!(
            self.safety.take.is_none(),
            "Attendez le bilan de clôture de la prise précédente"
        );
        ensure!(
            !path.try_exists()? && !path.with_added_extension("segments").try_exists()?,
            "Choisissez un nouveau fichier WAV"
        );
        if self.safety.lock.is_some() {
            atomic(
                &self.safety.dir,
                "pending-take",
                path.as_os_str().as_bytes(),
            )?;
        }
        if let Err(e) = self.session.recorder.start(path.clone()) {
            if self.safety.lock.is_some() {
                atomic(&self.safety.dir, "pending-take", &[])?;
            }
            return Err(e);
        }
        self.safety.take = Some(path);
        Ok(())
    }
}

mod review;

impl Control {
    pub(super) fn safety_view(&self) -> Value {
        let s = &self.safety;
        if !s.inspecting {
            return Value::Null;
        }
        let m = self.slots[PREVIEW]
            .media
            .as_ref()
            .filter(|_| self.preview_common());
        let drafts:Vec<_>=s.drafts.iter().map(|d|{
            let current=m.filter(|m|m.track.id==d.id).map(|m|&m.preparation);
            let cues=(0..8).filter(|&i|d.edit.cues[i]!=d.base.cues[i]).map(|i|(i+1).to_string()).collect::<Vec<_>>().join(", ");
            json!({"title":d.title,"deck":d.deck,"token":d.token,"base":d.base.version,
                "before":d.base.bpm,"bpm":d.edit.bpm,"first":d.edit.first,"key":d.edit.key,"cues":cues,
                "current":current.map(|p|p.version.to_string()),"currentBpm":current.map(|p|p.bpm),
                "changes":current.zip(m).map(|(p, media)| d.differences(p,media.source.rate))})
        }).collect();
        json!({"trial":self.trial.as_ref().map(trial::Trial::view),"drafts":drafts,"resume":s.available.is_some(),"journal":s.lock.is_some() && s.journal_failure.is_none(),"warning":s.journal_failure.as_ref().unwrap_or(&s.warning),
            "busy":s.job.is_some(),"record":self.session.recorder.report(),
            "take":s.take.as_ref().and_then(|p|p.file_name()).map(|p|p.to_string_lossy()),
            "analysis":self.current_analysis(),
            "analyzing":s.analysis_pending.is_some()})
    }
    pub(super) fn safety_command(&mut self, name: &str, v: f64, text: &str) -> Result<()> {
        let get = || {
            self.safety
                .drafts
                .iter()
                .find(|d| d.token as f64 == v)
                .cloned()
                .context("Brouillon périmé")
        };
        match name {
            "recoverSession" => self.recover_session()?,
            "draftDiscard" => {
                let d = get()?;
                ensure!(self.safety.applying.is_none(), "Écriture en cours");
                self.safety.drafts.retain(|entry| entry.token != d.token);
                self.info("Brouillon retiré · média et versions conservés");
            }
            "draftInspect" => {
                let d = get()?;
                self.require_idle()?;
                ensure!(
                    !self.dirty() && self.writes.is_empty(),
                    "Terminez la préparation en cours"
                );
                self.inspect_common(d.id)?;
            }
            "draftAdopt" => {
                let d = get()?;
                self.require_idle()?;
                ensure!(
                    !self.stage && !self.dirty() && self.writes.is_empty(),
                    "Quittez le mode Scène et terminez la préparation"
                );
                ensure!(
                    self.preview_common(),
                    "Comparez la version commune avant de valider"
                );
                let m = self.slots[PREVIEW]
                    .media
                    .as_ref()
                    .filter(|m| m.track.id == d.id)
                    .context("Comparez la version actuelle avant de valider")?;
                let merged =
                    d.merge_for_track(&m.preparation, text, m.source.rate, m.source.len)?;
                self.safety.applying = Some((d.id, d.token));
                if let Err(e) = self.prepare_write(PREVIEW, merged, None) {
                    self.safety.applying = None;
                    return Err(e);
                }
            }
            "exportData" => {
                ensure!(
                    self.safety.job.is_none() && !self.db.read_only && self.writes.is_empty(),
                    "Stockage occupé ou inaccessible"
                );
                let mut out = local(text)?;
                if out.extension().is_none() {
                    out.set_extension("gvdj");
                }
                let root = self
                    .safety
                    .dir
                    .parent()
                    .context("Profil absent")?
                    .to_owned();
                // Require a freshly verified checkpoint, even if its in-memory
                // contents are unchanged. Never silently export an older one.
                self.queue_checkpoint(false, true)?;
                self.safety.collect_journal()?;
                self.safety.job = Some(thread::Builder::new().name("export-local".into()).spawn(
                    move || {
                        crate::backup::export(&root, &out)?;
                        Ok("Sauvegarde des données terminée · originaux inchangés".to_owned())
                    },
                )?);
            }
            "recoverTake" => {
                ensure!(
                    self.safety.job.is_none()
                        && !self.session.recorder.active()
                        && !self.safety.capture_error.is_empty(),
                    "Indisponible pendant une prise"
                );
                let src = self.safety.take.clone().context("Prise absente")?;
                let out = local(text)?;
                self.safety.job = Some(thread::Builder::new().name("reprise-wav".into()).spawn(
                    move || {
                        let n = crate::record::recover(&src, &out)?;
                        Ok(format!(
                            "Copie récupérée · {n} trames · vérifiez puis acquittez l’alerte"
                        ))
                    },
                )?);
            }
            "captureAck" => {
                ensure!(
                    self.safety.job.is_none() && !self.session.recorder.active(),
                    "Opération en cours"
                );
                if self.safety.lock.is_some() {
                    atomic(&self.safety.dir, "pending-take", &[])?;
                }
                self.safety.take = None;
                self.safety.capture_error.clear();
                self.info("Alerte acquittée · prises conservées");
            }
            "previewAnalyse" => {
                ensure!(
                    self.safety.analysis_pending.is_none(),
                    "Analyse déjà en cours"
                );
                let slot = &self.slots[PREVIEW];
                let id = slot.id().to_owned();
                ensure!(
                    !id.is_empty() && !slot.loading && !demo::IDS.contains(&id.as_str()),
                    "Préparez un titre local"
                );
                let version = self.editor.draft.version;
                self.db.submit(Request::Analyze(id.clone(), version))?;
                self.safety.analysis = None;
                self.safety.analysis_pending = Some((id, version));
            }
            "acceptAnalysis" => {
                let m = self.slots[PREVIEW].media.as_ref().context("Titre absent")?;
                ensure!(
                    !self.frozen()
                        && !self.stage
                        && !self.slots[PREVIEW].loading
                        && self.writes.is_empty(),
                    "Fiche protégée ou occupée"
                );
                let mut p = self.editor.draft.clone();
                let a = self.current_analysis().context("Analyse périmée")?;
                if text == "key" {
                    ensure!(!a.key.is_empty(), "Tonalité inconnue");
                    p.key = a.key.clone();
                } else {
                    ensure!(
                        p.anchors.is_empty(),
                        "Grille variable conservée · ajustez ses ancres manuellement"
                    );
                    let (bpm, first, confidence) = if v < 0. {
                        (a.bpm, a.first, a.confidence)
                    } else {
                        let z = a.zones.get(v as usize).context("Zone absente")?;
                        (z.bpm, z.first, z.confidence)
                    };
                    ensure!(
                        confidence > 0.,
                        "Estimation incertaine · préférez le réglage manuel"
                    );
                    p.bpm = bpm;
                    p.first = first;
                    p.approved = false;
                }
                p.validate(m.source.len, m.source.rate)?;
                ensure!(
                    self.safety.has_editor_space(),
                    "Brouillons pleins · examinez les corrections"
                );
                self.editor.change(p);
                self.revalidate_transfers();
                self.info(
                    "Proposition dans le brouillon · contrôlez le résultat avant d’enregistrer",
                );
            }
            _ => bail!("Opération indisponible"),
        }
        Ok(())
    }
}
