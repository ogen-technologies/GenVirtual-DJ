//! Master-only listening is requested explicitly, independently of manual
//! four-channel commissioning. Opening or losing a route never starts a deck.
use super::*;
use crate::outputs::{Destination, Inventory};

pub(super) enum Pending {
    Test(usize),
    Listen {
        label: String,
        playing: [bool; 2],
        rejected: bool,
    },
}
#[derive(Default)]
pub(in crate::control) struct OutputState {
    pub(super) inventory: Inventory,
    scanning: Option<JoinHandle<Result<Inventory>>>,
    pub(super) requested: Option<Destination>,
    pub(super) pending: Option<(Instant, Pending)>,
    active_label: Option<String>,
    pub(in crate::control) problem: String,
    pub(super) graph: Option<u64>,
    pub(in crate::control) revision: u64,
}

impl OutputState {
    pub(in crate::control) fn quick(&self) -> bool {
        self.active_label.is_some()
    }
    pub(in crate::control) fn label(&self) -> &str {
        self.active_label.as_deref().unwrap_or_default()
    }
    pub(in crate::control) fn opening(&self) -> bool {
        self.requested.is_some() || matches!(self.pending, Some((_, Pending::Listen { .. })))
    }
    pub(in crate::control) fn reject_resume(&mut self) {
        if let Some((_, Pending::Listen { rejected, .. })) = &mut self.pending {
            *rejected = true;
        }
    }
    pub(super) fn changed(&mut self) {
        self.pending = None;
        self.graph = None;
        self.requested = None;
        self.active_label = None;
        self.revision += 1;
    }
    pub(in crate::control) fn fail(&mut self, reason: &str) {
        self.requested = None;
        self.pending = None;
        self.problem = reason.into();
    }
}

impl Control {
    pub(in crate::control) fn scan_audio(&mut self, request: Option<&str>) -> Result<()> {
        ensure!(
            self.audio.scanning.is_none() && self.audio.pending.is_none(),
            "Vérification des sorties en cours"
        );
        let target = if let Some(id) = request {
            self.allow_listening()?;
            let d = self.audio.inventory.by_id(id)?;
            ensure!(
                !d.muted,
                "Sortie en sourdine · réactivez le volume dans Ubuntu"
            );
            Some(d.clone())
        } else {
            None
        };
        let scan = thread::Builder::new()
            .name("sorties-ubuntu".into())
            .spawn(Inventory::scan)?;
        self.audio.problem.clear();
        self.audio.requested = target;
        self.audio.scanning = Some(scan);
        Ok(())
    }
    fn allow_listening(&self) -> Result<()> {
        ensure!(
            !self.disarmed && self.probe.is_none() && self.session.jack().is_none(),
            "Revenez en simulation avant l’écoute rapide"
        );
        ensure!(
            !self.session.recorder.active() && self.safety.take.is_none(),
            "Terminez la prise avant de changer de sortie"
        );
        let s = &self.session.snapshot;
        ensure!(
            self.slots.iter().all(|slot| !slot.loading)
                && self.safety.stage_receipts.is_empty()
                && self.writes.is_empty(),
            "Attendez la fin des chargements et des modifications"
        );
        ensure!(
            !s.held.contains(&true) && s.waiting.iter().all(Option::is_none),
            "Relâchez le geste et attendez la fin des commandes quantifiées"
        );
        Ok(())
    }
    fn start_listening(&mut self, previous: Destination) -> Result<()> {
        self.allow_listening()?;
        let target = self.audio.inventory.by_id(&previous.id)?;
        ensure!(
            target.same_target(&previous),
            "Destination audio modifiée · vérifiez le périphérique"
        );
        let c = Client::open(Profile::Stereo)?;
        let ports = target.resolve(&c)?;
        let playing = self.session.snapshot.state.decks.map(|d| d.playing);
        self.selection = Vec::from(ports);
        self.profile = Profile::Stereo;
        self.switch_session(Some(c), false, 0.25)?;
        self.disarmed = true;
        self.audio.pending = Some((
            Instant::now(),
            Pending::Listen {
                label: previous.label,
                playing,
                rejected: false,
            },
        ));
        self.info("Vérification de la paire stéréo…");
        Ok(())
    }
    fn poll_scan(&mut self) -> Result<()> {
        if self
            .audio
            .scanning
            .as_ref()
            .is_some_and(|job| job.is_finished())
            && let Some(job) = self.audio.scanning.take()
        {
            let target = self.audio.requested.take();
            self.audio.inventory = Inventory::default();
            self.audio.revision += 1;
            self.audio.inventory = job
                .join()
                .map_err(|_| anyhow::anyhow!("Détection interrompue"))??;
            if let Some(d) = target {
                self.start_listening(d)?;
            } else if self.audio.inventory.destinations.is_empty() {
                self.audio.problem="Aucune paire stéréo Ubuntu identifiée · vérifiez les sorties ou utilisez le routage manuel".into();
            } else if self.audio.inventory.default_id.is_empty() {
                self.audio.problem = "Choisissez la sortie à écouter".into();
            }
        }
        Ok(())
    }
    fn complete_routing(&mut self) -> Result<()> {
        let Some(c) = self.session.jack() else {
            return Ok(());
        };
        let gen_now = c.graph_generation();
        if self
            .audio
            .graph
            .replace(gen_now)
            .is_some_and(|last| last != gen_now)
            && !c.armed()
            && self.audio.pending.is_none()
            && !c.measuring()
        {
            self.audio.revision += 1;
            self.audio.problem = "Routage modifié · reprenez les essais de chaque côté".into();
        }
        let Some((since, pending)) = &self.audio.pending else {
            return Ok(());
        };
        ensure!(
            since.elapsed() < Duration::from_secs(4),
            "Sorties instables ou sans cycles audio · reconnectez le périphérique"
        );
        ensure!(
            !matches!(pending, Pending::Listen { rejected: true, .. }),
            "Reprise du mix refusée · vérifiez vos titres"
        );
        if !c.settled() || !self.session.remote.idle() {
            return Ok(());
        }
        let Some((_, action)) = self.audio.pending.take() else {
            return Ok(());
        };
        match action {
            Pending::Test(channel) => {
                c.test(channel)?;
                self.info(format!("Signal faible sur le canal {}", channel + 1));
            }
            Pending::Listen { label, playing, .. } => {
                c.listen()?;
                self.disarmed = false;
                self.audio.active_label = Some(label.clone());
                for (i, on) in playing.into_iter().enumerate() {
                    if on {
                        self.post(i, Action::Play(true), false)?;
                    }
                }
                self.info(format!("Écoute sur {label} · master stéréo"));
            }
        }
        self.audio.problem.clear();
        Ok(())
    }
    pub(in crate::control) fn poll_audio(&mut self) {
        let requested = self.audio.opening();
        if let Err(e) = self.poll_scan().and_then(|_| self.complete_routing()) {
            let reason = format!("{e:#}");
            if requested && self.session.jack().is_some() {
                self.session.remote.stop();
                self.disarmed = true;
                if self.replace_session(None, false).is_ok() {
                    self.disarmed = false;
                    self.selection.clear();
                }
            }
            self.audio.fail(&reason);
            if requested || self.session.jack().is_some() {
                self.problem(reason);
            }
        }
    }
    pub(in crate::control) fn audio_view(&self) -> Value {
        let a = &self.audio;
        let c = self.session.jack().or(self.probe.as_ref());
        let inventory = &a.inventory;
        let state = &self.session.snapshot.state;
        let [left, right] = state.decks;
        let hint = if self.was_lost {
            "Façade active · casque coupé"
        } else if self.disarmed {
            "Sorties désarmées · testez et confirmez les canaux"
        } else if state.master == 0. {
            "Volume master à zéro"
        } else if state.cross == 0. && right.playing && !left.playing {
            "B en lecture · crossfader sur A"
        } else if state.cross == 1. && left.playing && !right.playing {
            "A en lecture · crossfader sur B"
        } else if !left.playing && !right.playing {
            "Lancez une platine"
        } else if (!left.playing || left.fader == 0. || state.cross == 1.)
            && (!right.playing || right.fader == 0. || state.cross == 0.)
        {
            "Vérifiez les faders et le crossfader"
        } else if c.is_none() {
            "Simulation muette · choisissez une sortie pour écouter"
        } else if state.independent
            && !state.preview.playing
            && !left.pfl
            && !right.pfl
            && state.blend == 0.
        {
            "Casque silencieux · activez PFL ou tournez Cue/Master vers Master"
        } else {
            ""
        };
        json!({"destinations":inventory.choices(),"defaultId":inventory.default_id,
            "scanning":a.scanning.is_some(),"opening":a.opening(),"quick":a.quick(),"activeLabel":a.label(),
            "problem":a.problem,"busy":a.opening() || a.pending.is_some(),
            "backend":c.map_or("",Client::backend),"settled":c.is_some_and(Client::settled),
            "suggested":inventory.suggested.label(),"hint":hint,"revision":a.revision.to_string()})
    }
}
