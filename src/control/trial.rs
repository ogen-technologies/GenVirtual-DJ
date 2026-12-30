//! Physical endurance runs are opt-in. The companion verifier owns a fresh
//! directory. The control thread never removes recordings or arms hardware.
use super::*;

pub(super) struct Trial {
    dir: PathBuf,
    seconds: u64,
    running: bool,
    started: Option<Instant>,
    before: Value,
    sampled: u64,
    loaded: u64,
    profile: Profile,
    import_id: Option<u64>,
    indexed: usize,
}
impl Trial {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(env::var_os("GVDJ_TEST_RUN")?);
        let seconds = match env::var("GVDJ_TEST_MINUTES").ok()?.as_str() {
            "60" => 3600,
            "240" => 14400,
            _ => return None,
        };
        let profile = match env::var("GVDJ_TEST_PROFILE").as_deref() {
            Ok("desktop") if seconds == 3600 => Profile::Desktop,
            Ok("komplete") | Err(_) => Profile::Komplete,
            _ => return None,
        };
        if !dir.is_absolute() || !dir.is_dir() {
            return None;
        }
        Some(Self {
            dir,
            seconds,
            running: false,
            started: None,
            before: Value::Null,
            sampled: 0,
            loaded: 0,
            profile,
            import_id: None,
            indexed: 0,
        })
    }
    pub fn view(&self) -> Value {
        json!({"profile":self.profile.label(), "indexed":self.indexed, "seconds":self.seconds,"started":self.started.is_some(),"running":self.running,
            "elapsed":self.started.map(|s|s.elapsed().as_secs())})
    }
    pub fn imported(&mut self, id: u64) {
        if self.running {
            self.import_id = Some(id);
        }
    }
    pub fn indexed(&mut self, id: u64, count: usize) {
        if self.running && self.import_id == Some(id) {
            self.indexed += count;
            self.import_id = None;
        }
    }
}
fn under_load(state: &gv_core::State) -> bool {
    state.preview.playing
        && state.decks.iter().all(|d| {
            d.playing
                && d.key_active
                && d.fx != 0
                && d.wet > 0.
                && d.eq.iter().any(|g| (g - 1.).abs() > 0.001)
        })
}
impl Control {
    pub(super) fn begin_trial(&mut self) -> Result<()> {
        let trial = self
            .trial
            .as_ref()
            .context("Démarrez le banc depuis son outil de qualification")?;
        ensure!(
            trial.started.is_none()
                && !self.session.recorder.active()
                && self.safety.take.is_none(),
            "Prise déjà engagée"
        );
        let s = &self.session.snapshot;
        ensure!(
            self.session.jack().is_some_and(|c| c.armed()
                && !c.failed()
                && !c.lost()
                && c.profile == trial.profile)
                && !self.disarmed
                && self.session.rate == 48000
                && s.quantum == 128,
            "Profil {} à 48 kHz / 128 trames requis · vérifiez les quatre sorties",
            trial.profile.label()
        );
        ensure!(
            under_load(&s.state),
            "Activez A, B, les deux verrous tonals, les EQ, les inserts et la préécoute"
        );
        let path = trial.dir.join("essai.wav");
        let before = self.session_metrics();
        self.start_take(path)?;
        if let Some(client) = self.session.jack() {
            client.begin_trial();
        }
        if let Some(t) = &mut self.trial {
            t.before = before;
            t.running = true;
            t.started = Some(Instant::now());
        }
        self.info("Endurance en cours · importez un dossier pendant le test");
        Ok(())
    }
    pub(super) fn monitor_trial(&mut self) {
        if let Some(t) = self.trial.as_mut().filter(|t| t.running) {
            t.sampled += 1;
            t.loaded += u64::from(under_load(&self.session.snapshot.state));
            if self.session.recorder.accepted() >= t.seconds * u64::from(self.session.rate) {
                self.session.recorder.stop();
            }
        }
    }
    pub(super) fn end_trial(&mut self, complete: bool) {
        if self.trial.as_ref().is_none_or(|t| !t.running) {
            return;
        }
        let after = self.session_metrics();
        if let Some(t) = &mut self.trial {
            t.running = false;
            let evidence = json!({"initial":t.before,"final":after,"durationSeconds":t.seconds,
                "elapsedSeconds":t.started.map(|s|s.elapsed().as_secs_f64()),
                "polls":t.sampled,"pollsUnderLoad":t.loaded,"profile":t.profile.label(),"indexedTracks":t.indexed,
                "recordingFinalized":complete});
            let write = || -> Result<()> {
                let mut file = std::fs::File::create_new(t.dir.join("session.json"))?;
                serde_json::to_writer(&mut file, &evidence)?;
                file.sync_all()?;
                Ok(())
            };
            if let Err(e) = write() {
                self.safety.capture_error =
                    format!("Rapport de qualification indisponible · {e:#}");
            }
        }
    }
}
