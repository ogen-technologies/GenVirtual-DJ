//! Audio session lifetime and physical output wizard, exclusively on the
//! control thread. File publication runs on a separate short-lived worker.
use super::*;
mod listening;
pub(super) use listening::OutputState;
use listening::Pending;
impl Control {
    pub(super) fn replace_session(&mut self, target: Option<Client>, clear: bool) -> Result<()> {
        self.switch_session(target, clear, 0.5)
    }
    fn switch_session(
        &mut self,
        target: Option<Client>,
        clear: bool,
        master_limit: f32,
    ) -> Result<()> {
        let epoch = Epoch(self.session.epoch.0 + 1);
        self.supersede_transfer(PREVIEW);
        let new = Session::new(epoch, target.map(|c| (c, self.selection.as_slice())))?;
        let previous = self.session.snapshot;
        self.close_recorder();
        if let Some(midi) = self.midi.as_mut() {
            midi.stop_pending();
        }
        // Preserve the most recent physical session across driver loss.
        // Never nest older epochs or retain media paths and port names.
        if self.session.jack().is_some() {
            self.previous_jack = Some(self.session_metrics());
        }
        self.session = new;
        self.audio.changed();
        self.exercise_load = None;
        self.timings.clear();
        self.safety.stage_receipts.clear();
        self.editor.reset_transport();
        self.was_lost = false;
        self.probe = None;
        for i in 0..3 {
            let slot = &mut self.slots[i];
            self.db.invalidate(i);
            slot.candidates.clear();
            slot.loading = false;
            slot.logged = false;
            if clear {
                *slot = Slot::default();
                continue;
            }
            if let Some(media) = slot.media.as_ref() {
                self.session
                    .remote
                    .load(Plan {
                        deck: i,
                        epoch,
                        generation: slot.active,
                        source: media.source.clone(),
                        replace: None,
                    })
                    .map_err(anyhow::Error::msg)?;
            }
        }
        if clear {
            self.editor = Editor::new();
        } else {
            // A new epoch starts paused. Never restore held gestures, PFL,
            // pending launches or an active recording. Cap both output levels.
            self.resume_controls(previous, master_limit)?;
        }
        Ok(())
    }
    fn configure(&mut self) -> Result<()> {
        if self.probe.is_some() {
            self.require_idle()?;
            crate::jack::check_ports(&self.selection, self.profile)?;
            let target = self.probe.take();
            self.replace_session(target, false)?;
            self.disarmed = true;
        }
        Ok(())
    }
    pub(super) fn session_metrics(&self) -> Value {
        let s = &self.session.snapshot;
        let mode = if self.session.jack().is_some() {
            "jack"
        } else {
            "simulation"
        };
        json!({
            "driver": self.probe.as_ref().or(self.session.jack()).map(Client::backend),
            "outputState":if self.disarmed {"disarmed"}else if self.audio.quick() {"listening"} else {mode},
            "routeError":self.audio.problem, "pendingTest":matches!(self.audio.pending,Some((_,Pending::Test(_)))),
            "schema":1,"version":env!("CARGO_PKG_VERSION"),"engineFrames":s.state.frame,
            "epoch":self.session.epoch.0,"rate":self.session.rate,"mode":mode,
            "unixSeconds":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),
            "recording":self.session.recorder.report(),"pitchQualification":crate::pitch::qualification(self.session.rate),
            "pitch":s.state.decks.map(|d|json!({"requested":d.key_lock,"active":d.key_active,"ready":d.key_ready,"buffer":d.key_buffer,"fallbacks":d.key_fallbacks,"status":d.key_status})),"underruns":s.state.decks.map(|d|d.underruns),
            "previewUnderruns":s.state.preview.underruns,
            "jack":self.session.jack().map(|driver| driver.report(s.quantum)),
            "commandColumns":["requestedFrame","admittedFrame","executedOrRefusedFrame"],
            "recentCommands":self.timings})
    }
    fn report(&mut self, text: &str) -> Result<()> {
        ensure!(self.reporting.is_none(), "Un rapport est déjà en cours");
        let mut path = local(text)?;
        if path.extension().is_none() {
            path.set_extension("json");
        }
        ensure!(
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json")),
            "Choisissez une sortie .json"
        );
        let mut report = self.session_metrics();
        if let Some(previous) = &self.previous_jack {
            report["previousJack"] = previous.clone();
        }
        self.reporting = Some(thread::Builder::new().name("rapport-audio".into()).spawn(
            move || {
                let parent = path.parent().context("Répertoire de rapport absent")?;
                let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
                serde_json::to_writer(&mut tmp, &report)?;
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(&path)
                    .context("Fichier de rapport déjà utilisé ou inaccessible")?;
                std::fs::File::open(parent)?.sync_all()?;
                Ok(())
            },
        )?);
        Ok(())
    }
    pub(super) fn require_idle(&self) -> Result<()> {
        ensure!(
            self.slots.iter().all(|s| !s.loading),
            "Attendez la fin du chargement ou annulez-le"
        );
        self.session.require_idle()
    }
    pub(super) fn emergency_stop(&mut self) {
        self.stop_barrier = admission::sequence();
        self.audio.requested = None;
        self.audio.pending = None;
        if let Some(midi) = &mut self.midi {
            midi.stop_pending();
        }
        self.cancel_preview();
        if let Some(c) = self.session.jack() {
            c.cancel_test();
        }
        self.session.remote.stop();
        self.info("Arrêt général · reprise manuelle");
    }
    fn resume_controls(
        &mut self,
        previous: crate::runtime::Snapshot,
        master_limit: f32,
    ) -> Result<()> {
        let state = previous.state;
        let send = |this: &mut Self, i: usize, action| -> Result<()> {
            let stamp = crate::runtime::Stamp {
                deck: i,
                epoch: this.session.epoch,
                generation: this.slots[i].active,
                grid: crate::runtime::Revision(u64::from(this.slots[i].media.is_some())),
            };
            this.session
                .remote
                .send(Event {
                    stamp,
                    action,
                    reference: None,
                    protect: true,
                })
                .map_err(anyhow::Error::msg)?;
            Ok(())
        };
        for a in [
            Action::Cross(state.cross),
            Action::Curve(state.sharp),
            Action::CutIn(state.cut_in),
            Action::Blend(state.blend),
            Action::Master(state.master.min(master_limit)),
            Action::Headphones(state.headphones.min(0.25)),
        ] {
            send(self, 0, a)?;
        }
        for (i, d) in state.decks.iter().enumerate() {
            if self.slots[i].media.is_none()
                || previous.stamps[i].generation != self.slots[i].active
            {
                continue;
            }
            for a in [
                Action::Seek(d.pos),
                Action::Gain(d.gain),
                Action::Fader(d.fader),
                Action::Speed(d.speed),
                Action::Eq(0, d.eq[0]),
                Action::Eq(1, d.eq[1]),
                Action::Eq(2, d.eq[2]),
                Action::Filter(d.filter),
                Action::Fx(d.fx, d.wet),
            ] {
                send(self, i, a)?;
            }
            if let Some((start, end)) = d.loop_range {
                send(
                    self,
                    i,
                    Action::RestoreRange {
                        start,
                        end,
                        manual: d.loop_in.is_some(),
                    },
                )?;
            }
            if d.key_lock {
                send(self, i, Action::KeyLock(true))?;
            }
        }
        if self.slots[PREVIEW].media.is_some() {
            send(self, PREVIEW, Action::Gain(self.editor.gain))?;
            send(self, PREVIEW, Action::Seek(state.preview.pos))?;
        }
        Ok(())
    }
    pub(super) fn audio_command(&mut self, name: &str, v: f64, text: &str) -> Result<()> {
        match name {
            "scanAudio" => self.scan_audio(None)?,
            "listen" => self.scan_audio(Some(text))?,
            "disconnect" => {
                self.require_idle()?;
                self.replace_session(None, false)?;
                self.selection.clear();
                self.audio.problem.clear();
                self.disarmed = false;
                self.info("Sorties physiques désactivées · simulation silencieuse");
            }
            "connect" => {
                self.require_idle()?;
                ensure!(
                    self.session.jack().is_none(),
                    "Déconnectez le périphérique actuel"
                );
                let profile = Profile::from_name(text)?;
                self.audio.changed();
                self.audio.problem.clear();
                self.probe = None;
                self.selection.clear();
                let client = Client::open(profile)?;
                self.selection = self.audio.inventory.selection(&client);
                self.profile = profile;
                self.probe = Some(client);
                self.disarmed = true;
                self.info("Vérifiez les destinations et baissez les volumes avant de tester");
            }
            "ports" => {
                let names: Vec<String> = serde_json::from_str(text)?;
                ensure!(
                    names.len() == self.profile.channels(),
                    "Sélection incomplète"
                );
                if self.probe.is_none() && self.session.jack().is_some_and(|c| !c.armed()) {
                    self.replace_session(None, false)?;
                    self.probe = Some(Client::open(self.profile)?);
                }
                let c = self.probe.as_ref().context("Reconnectez le périphérique")?;
                ensure!(
                    names
                        .iter()
                        .all(|n| n.is_empty() || c.available.contains(n)),
                    "Port inconnu"
                );
                self.audio.pending = None;
                self.audio.revision += 1;
                self.selection = names;
            }
            "cancelTest" => {
                if matches!(self.audio.pending, Some((_, Pending::Test(_)))) {
                    self.audio.pending = None;
                }
                if let Some(c) = self.session.jack() {
                    c.cancel_test();
                }
            }
            "heard" => {
                ensure!((0.0..4.).contains(&v) && v.fract() == 0., "Canal invalide");
                self.session
                    .jack()
                    .context("Testez d’abord ce canal")?
                    .hear(v as usize)?;
            }
            "loopback" => {
                ensure!(self.audio.pending.is_none(), "Un test est déjà en attente");
                ensure!(v == 0. || v == 1., "Paire de sorties inconnue");
                let ports: [String; 2] = serde_json::from_str(text)?;
                self.configure()?;
                self.session
                    .jack_mut()
                    .context("Configurez les sorties")?
                    .loopback(ports, v as usize)?;
                self.info("Mesure des sorties · retours ligne sans écoute");
            }
            "report" => self.report(text)?,
            "test" => {
                ensure!(
                    v.fract() == 0. && v >= 0. && v < self.profile.channels() as f64,
                    "Canal inconnu"
                );
                ensure!(self.audio.pending.is_none(), "Un test est déjà en attente");
                self.require_idle()?;
                self.configure()?;
                let c = self.session.jack().context("Choisissez vos sorties")?;
                ensure!(
                    !c.armed() && !c.measuring() && c.testing() < 0,
                    "Test indisponible"
                );
                self.audio.problem.clear();
                self.audio.pending = Some((Instant::now(), Pending::Test(v as usize)));
                self.info("Vérification des connexions…");
            }
            "arm" => {
                ensure!(self.audio.pending.is_none(), "Un test est en attente");
                self.require_idle()?;
                self.session.arm()?;
                self.disarmed = false;
                self.info("Sorties confirmées · lancez la platine");
            }
            _ => bail!("Commande de routage inconnue"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
