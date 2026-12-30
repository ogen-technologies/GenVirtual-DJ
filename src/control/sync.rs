//! A single decision for the console, keyboard and controller. The audio
//! thread checks both stamps again and owns the actual beat crossing.
use super::*;

pub(super) struct SyncIssues {
    pub sync: Option<&'static str>,
    pub beat: Option<&'static str>,
    pub bar: Option<&'static str>,
}

impl Control {
    pub(super) fn select_reference(&mut self, deck: usize) {
        if self.reference != deck {
            self.session.remote.reference_changed();
            self.reference = deck;
        }
    }

    fn sync_issue(&self, i: usize) -> Option<&'static str> {
        let s = &self.session.snapshot;
        if self.audio.opening() || self.disarmed || !self.session.ready() {
            return Some("Vérifiez les sorties ou revenez en simulation");
        }
        for (index, slot) in self.slots[..2].iter().enumerate() {
            if slot.loading || slot.active != s.stamps[index].generation {
                return Some("Attendez la fin du chargement");
            }
            if slot.media.is_none() {
                return Some("Chargez les deux platines");
            }
        }
        if s.state.decks[1 - i].lock {
            return Some("Libérez le verrou rythmique de l’autre platine");
        }
        if s.held.contains(&true) {
            return Some("Relâchez CUE");
        }
        if s.waiting
            .iter()
            .flatten()
            .any(|w| w.deck == i || self.reference == i)
        {
            return Some("Une commande est déjà en attente");
        }
        if s.state.decks.iter().any(|d| d.beat.is_none()) {
            return Some("Placez les deux têtes dans leur grille rythmique");
        }
        None
    }

    pub(super) fn sync_issues(&self, i: usize) -> SyncIssues {
        let decks = &self.session.snapshot.state.decks;
        let sync = self.sync_issue(i);
        let beat = sync.or_else(|| {
            if decks[i].playing {
                Some("Suspendez la platine pour choisir son départ")
            } else if !decks[1 - i].playing {
                Some("Lancez d’abord l’autre platine")
            } else if decks[i].pos >= self.slots[i].media.as_ref()?.source.len as f64 {
                Some("Choisissez un point avant la fin du titre")
            } else {
                None
            }
        });
        let bar = beat.or((!self.slots[1 - i].bar_approved).then_some(
            "Fixez « Premier temps ici » sur l’autre platine ou validez sa grille dans Préparation",
        ));
        SyncIssues { sync, beat, bar }
    }

    pub(super) fn sync_command(&mut self, i: usize, action: Action) -> Result<()> {
        let issues = self.sync_issues(i);
        let rejected = match action {
            Action::Sync => issues.sync,
            Action::Launch { bar: false } => issues.beat,
            Action::Launch { bar: true } => issues.bar,
            _ => bail!("Action de synchronisation inconnue"),
        };
        if let Some(reason) = rejected {
            bail!(reason);
        }
        self.select_reference(1 - i);
        self.post(i, action, false)
    }
}
