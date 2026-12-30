//! Bind GUI gestures to the frame actually consumed by the GUI. A newer
//! callback or a new selection must never silently retarget a gesture.
use super::*;
use crate::runtime::{Sequence, Stamp, TransferGuard};
use std::sync::atomic::AtomicU64;

pub(super) fn sequence() -> u64 {
    static ORDER: AtomicU64 = AtomicU64::new(1);
    ORDER.fetch_add(1, Ordering::SeqCst)
}

#[derive(Clone, Copy)]
pub(super) struct Observation {
    epoch: Epoch,
    stamps: [Stamp; 3],
    search: u64,
    page_ready: bool,
    barrier: u64,
    audio_revision: u64,
    reference: usize,
    launches: [Option<Sequence>; 2],
    transfers: [Result<TransferGuard, &'static str>; 2],
    transfer_revision: u64,
}

impl Observation {
    pub(super) fn launch(&self, deck: usize) -> Result<(Stamp, Sequence)> {
        let seq = self.launches[deck].context("Aucun départ affiché à annuler")?;
        Ok((self.stamps[deck], seq))
    }

    pub(super) fn transfer(&self, deck: usize) -> Result<TransferGuard> {
        self.transfers[deck].map_err(anyhow::Error::msg)
    }
}

impl Control {
    pub(super) fn observation(&self) -> Observation {
        let s = &self.session.snapshot;
        Observation {
            epoch: self.session.epoch,
            stamps: [s.stamps[0], s.stamps[1], s.preview_stamp],
            search: self.query_seq,
            page_ready: !self.query_pending && !self.query_error,
            barrier: self.stop_barrier,
            audio_revision: self.audio.revision,
            reference: self.reference,
            launches: std::array::from_fn(|deck| {
                s.waiting
                    .iter()
                    .flatten()
                    .find(|w| w.deck == deck && matches!(w.action, Action::Launch { .. }))
                    .map(|w| w.seq)
            }),
            transfers: std::array::from_fn(|i| TransferGuard::new(s, i, s.state.preview.pos)),
            transfer_revision: self.transfer_revision(),
        }
    }

    pub(super) fn admit(&self, intent: &Intent) -> Result<()> {
        let name = intent.name.as_str();
        ensure!(intent.deck < 2, "Platine invalide");
        let now = self.observation();
        let seen = intent.seen;
        if matches!(name, "stop" | "cancelTest" | "previewStop") {
            return Ok(());
        }
        let row = matches!(
            name,
            "load"
                | "relocate"
                | "favorite"
                | "queue"
                | "listAppend"
                | "listMove"
                | "listRemove"
                | "previewLoad"
        );
        if row {
            ensure!(
                seen.page_ready && now.page_ready && seen.search == now.search,
                "Sélection périmée · attendez la nouvelle page"
            );
        }
        if matches!(
            name,
            "search"
                | "library"
                | "page"
                | "import"
                | "cancelImport"
                | "stage"
                | "report"
                | "save"
                | "saveAs"
                | "freeze"
        ) {
            return Ok(());
        }
        ensure!(
            seen.epoch == now.epoch,
            "Session audio remplacée · commande ignorée"
        );
        let release = gesture_end(name, intent.value);
        let deck = if name.starts_with("preview") {
            PREVIEW
        } else {
            intent.deck
        };
        if release {
            ensure!(
                seen.stamps[deck].generation == now.stamps[deck].generation,
                "Relâchement d’une ancienne piste ignoré"
            );
            return Ok(());
        }
        if matches!(
            name,
            "listen"
                | "arm"
                | "test"
                | "loopback"
                | "play"
                | "sync"
                | "launchBeat"
                | "launchBar"
                | "seek"
                | "cue"
                | "previewLoad"
                | "previewPlay"
                | "previewTransfer"
                | "previewHot"
                | "previewRecall"
                | "scratch"
                | "nudge"
                | "hot"
                | "jump"
                | "loop"
                | "record"
                | "recallRange"
        ) {
            ensure!(
                intent.serial > now.barrier && seen.barrier == now.barrier,
                "Commande annulée par l’arrêt général"
            );
        }
        if matches!(name, "tempo" | "phase" | "lock")
            || self.quantize && matches!(name, "hot" | "jump" | "loop" | "play")
        {
            ensure!(
                seen.reference == now.reference
                    && seen.stamps[now.reference] == now.stamps[now.reference],
                "Référence de synchronisation modifiée"
            );
        }
        if matches!(
            name,
            "listen" | "ports" | "test" | "arm" | "heard" | "loopback" | "demo"
        ) {
            ensure!(
                seen.audio_revision == now.audio_revision,
                "Routage modifié · vérifiez les sorties"
            );
        }
        if matches!(name, "listen" | "sync" | "launchBeat" | "launchBar") {
            ensure!(
                seen.stamps[..2] == now.stamps[..2],
                "Mix modifié · vérifiez les deux platines"
            );
        }
        if name == "cancelLaunch" {
            let (_, seq) = seen.launch(intent.deck)?;
            ensure!(
                now.launches[intent.deck] == Some(seq),
                "Départ déjà exécuté ou annulé · platine inchangée"
            );
        }
        if name == "previewTransfer" {
            ensure!(
                !self.audio.opening()
                    && seen.audio_revision == now.audio_revision
                    && seen.transfer_revision == now.transfer_revision,
                "Préparation ou sorties modifiées · vérifiez le point"
            );
        }
        if matches!(name, "previewApply" | "previewTransfer") {
            ensure!(
                seen.stamps[intent.deck] == now.stamps[intent.deck],
                "Platine cible remplacée"
            );
        }
        if !matches!(
            name,
            "cross"
                | "curve"
                | "cutIn"
                | "master"
                | "headphones"
                | "blend"
                | "protect"
                | "scanAudio"
                | "listen"
                | "disconnect"
                | "quantize"
                | "connect"
                | "ports"
                | "heard"
                | "arm"
                | "test"
                | "loopback"
                | "record"
        ) && !name.starts_with("list")
            && !name.starts_with("m3u")
        {
            ensure!(
                seen.stamps[deck] == now.stamps[deck],
                "Le titre ou sa grille a changé · commande ignorée"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_view_cannot_restart_replace_or_load_a_stale_row() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = Control::new(dir.path().into(), false, false)?;
        c.query_pending = false;
        let make = |name: &str, c: &Control| Intent {
            seen: c.observation(),
            serial: sequence(),
            name: name.into(),
            deck: 0,
            value: 1.,
            text: String::new(),
        };
        let play = make("play", &c);
        let launch = make("launchBar", &c);
        c.origin = GestureId(1);
        c.command("stop", 0, 0., "")?;
        assert!(c.admit(&play).is_err());
        assert!(c.admit(&launch).is_err());
        let next = make("play", &c);
        assert!(c.admit(&next).is_ok());
        for action in ["sync", "launchBar", "launchBeat"] {
            let observed = make(action, &c);
            assert!(c.admit(&observed).is_ok());
            c.session.snapshot.stamps[1].grid.0 += 1;
            assert!(c.admit(&observed).is_err());
        }
        c.session.snapshot.stamps[0].generation.0 += 1;
        assert!(c.admit(&next).is_err());
        let row = make("previewLoad", &c);
        c.browse()?;
        assert!(c.admit(&row).is_err());
        assert!(c.admit(&make("previewStop", &c)).is_ok());
        Ok(())
    }
}
