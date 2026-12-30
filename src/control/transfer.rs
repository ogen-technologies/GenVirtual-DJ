//! A row identifies one occurrence, not merely a file. Keep its provenance
//! through decoding and audio admission. Only a successful retirement replaces
//! the audible selection. No position or decoder is shared between readers.
use super::*;
use crate::runtime::TransferGuard;

const CHANGED: &str = "Version modifiée · réécouter";
const EXPIRED: &str = "Sélection périmée · choisissez à nouveau le titre";

#[derive(Clone, PartialEq, Eq)]
struct Selection {
    id: String,
    version: Option<u64>,
    concert: bool,
    key: String,
    set: u64,
    queue: Option<u64>,
}

impl Selection {
    fn input(&self, frame: f64) -> Input {
        match self.version {
            Some(version) if !demo::IDS.contains(&self.id.as_str()) => Input::Exact {
                id: self.id.clone(),
                version,
                concert: self.concert,
                frame,
            },
            _ => Input::Id(self.id.clone()),
        }
    }

    fn accepts(&self, m: &Prepared) -> bool {
        self.id == m.track.id && self.version.is_none_or(|v| v == m.preparation.version)
    }
}

#[derive(Clone, Copy)]
struct Transfer {
    generation: Generation,
    guard: TransferGuard,
    route: u64,
    stop: u64,
}

#[derive(Default)]
pub(super) struct Transfers {
    revision: u64,
    set_id: Option<(String, u64)>,
    set_revision: u64,
    queue_revision: u64,
    materializing: Option<u64>,
    // At most one ticket per deck can still become the current selection.
    loading: [Option<(Generation, Selection)>; 3],
    heard: Option<Selection>,
    heard_generation: Generation,
    stale: bool,
    pending: [Option<Transfer>; 2],
}

fn label(id: &str, version: u64, concert: bool) -> String {
    if id.is_empty() {
        String::new()
    } else if demo::IDS.contains(&id) {
        "Exercice".into()
    } else if concert {
        format!("Concert v{version}")
    } else {
        format!("Commune v{version}")
    }
}

impl Control {
    pub(super) fn transfer_revision(&self) -> u64 {
        self.transfers.revision
    }

    fn pin(&self, id: &str) -> Option<u64> {
        self.set.as_ref()?.pins.get(id).copied()
    }

    pub(super) fn track_origin(&self, id: &str) -> &'static str {
        if self.pin(id).is_some() {
            "concert"
        } else {
            "common"
        }
    }

    pub(super) fn version_label(&self, id: &str, version: u64) -> String {
        label(id, version, self.pin(id).is_some())
    }

    // Exercises are generated in memory. Their edits belong to this session,
    // so the SQL reader cannot project their latest revision.
    pub(super) fn project_exercises(&self) -> Option<Box<[Track; 2]>> {
        if self.demo_prep.iter().all(Option::is_none) {
            return None;
        }
        Some(Box::new(std::array::from_fn(|i| {
            let mut row = demo::track(i);
            if let Some(p) = &self.demo_prep[i] {
                row.version = p.version;
                row.bpm = p.bpm;
                row.key.clone_from(&p.key);
                row.tags.clone_from(&p.tags);
            }
            row
        })))
    }

    pub(super) fn row_key(&self, t: &Track) -> String {
        let queue = if self.mode == "queue" {
            self.transfers.queue_revision
        } else {
            0
        };
        format!(
            "row/{}/{}/{}/{}/{}/{}/{}",
            self.transfers.set_revision,
            queue,
            self.mode,
            t.entry.unwrap_or(0),
            self.track_origin(&t.id),
            t.version,
            t.id
        )
    }

    fn resolve_row(&self, key: &str) -> Result<Selection> {
        ensure!(!key.is_empty(), "Sélectionnez un titre");
        // Bare IDs are accepted for non-visual commands and older clients.
        // An expired row key must never be treated as an ID.
        let row = if key.starts_with("row/") {
            Some(
                self.tracks
                    .iter()
                    .find(|t| self.row_key(t) == key)
                    .context(EXPIRED)?,
            )
        } else {
            None
        };
        let id = row.map_or(key, |t| &t.id);
        let pin = self.pin(id);
        if let Some(t) = row {
            ensure!(
                !t.missing,
                "Média absent · retrouvez le fichier avant de charger"
            );
            ensure!(pin.is_none_or(|v| v == t.version), CHANGED);
        }
        let exercise = demo::IDS
            .iter()
            .position(|v| *v == id)
            .map(|j| self.demo_prep[j].as_ref().map_or(0, |p| p.version));
        if let (Some(t), Some(version)) = (row, exercise) {
            ensure!(t.version == version, CHANGED);
        }
        Ok(Selection {
            id: id.into(),
            version: pin.or(exercise).or_else(|| row.map(|t| t.version)),
            concert: pin.is_some(),
            key: key.to_owned(),
            set: self.transfers.set_revision,
            queue: (row.is_some() && self.mode == "queue").then_some(self.transfers.queue_revision),
        })
    }

    fn load_selection(
        &mut self,
        deck: usize,
        selection: Selection,
        confirm: bool,
        frame: f64,
    ) -> Result<()> {
        self.request(deck, selection.input(frame), confirm)?;
        self.transfers.loading[deck] = Some((self.slots[deck].requested, selection));
        Ok(())
    }

    pub(super) fn request_row(&mut self, deck: usize, key: &str, confirm: bool) -> Result<()> {
        self.load_selection(deck, self.resolve_row(key)?, confirm, 0.)
    }

    pub(super) fn audition_row(&mut self, key: &str, play: bool) -> Result<()> {
        let selection = self.resolve_row(key)?;
        let slot = &self.slots[PREVIEW];
        if play
            && !slot.loading
            && self.preview_current()
            && self
                .transfers
                .heard
                .as_ref()
                .is_some_and(|s| s.key == selection.key)
        {
            return self.post(PREVIEW, Action::Play(true), false);
        }
        self.editor.autoplay = None;
        self.load_selection(PREVIEW, selection, false, 0.)?;
        if play {
            self.editor.autoplay = Some(self.slots[PREVIEW].requested);
        }
        Ok(())
    }

    /// Comparison always means the shared head, even in a frozen concert.
    pub(super) fn inspect_common(&mut self, id: String) -> Result<()> {
        self.editor.autoplay = None;
        let selection = Selection {
            id,
            version: None,
            concert: false,
            key: String::new(),
            set: self.transfers.set_revision,
            queue: None,
        };
        self.load_selection(PREVIEW, selection, false, 0.)
    }

    fn in_scope(&self, s: &Selection) -> bool {
        s.set == self.transfers.set_revision
            && s.queue.is_none_or(|q| q == self.transfers.queue_revision)
            && (!s.concert || self.pin(&s.id) == s.version)
    }

    pub(super) fn preview_current(&self) -> bool {
        let slot = &self.slots[PREVIEW];
        !slot.loading
            && !self.transfers.stale
            && slot.active == self.transfers.heard_generation
            && slot.active == self.session.snapshot.preview_stamp.generation
            && self.transfers.heard.as_ref().is_some_and(|s| {
                self.in_scope(s) && slot.media.as_ref().is_some_and(|m| s.accepts(m))
            })
    }

    pub(super) fn preview_common(&self) -> bool {
        self.preview_current() && self.transfers.heard.as_ref().is_some_and(|s| !s.concert)
    }

    pub(super) fn preview_identity(&self) -> (&str, &'static str, String) {
        let s = self.transfers.heard.as_ref();
        let concert = s.is_some_and(|s| s.concert);
        let id = self.slots[PREVIEW].id();
        (
            s.map_or("", |s| s.key.as_str()),
            if concert { "concert" } else { "common" },
            label(id, self.editor.draft.version, concert),
        )
    }

    pub(super) fn materializing(&mut self) {
        self.transfers.materializing = Some(self.transfers.queue_revision);
    }

    pub(super) fn accept_queue(&mut self) -> Result<()> {
        ensure!(
            self.transfers.materializing.take() == Some(self.transfers.queue_revision),
            "File modifiée · nouvelle sélection conservée"
        );
        Ok(())
    }

    pub(super) fn queue_changed(&mut self) {
        self.transfers.queue_revision += 1;
        self.transfers.revision += 1;
        let current = self.set.as_ref().map(|s| (s.id.clone(), s.revision));
        if self.transfers.set_id != current {
            self.transfers.set_id = current;
            self.transfers.set_revision += 1;
        }
        for i in 0..3 {
            if self.transfers.loading[i]
                .as_ref()
                .is_some_and(|(_, s)| !self.in_scope(s))
            {
                self.abort_selection(i);
            }
        }
        if self.slots[PREVIEW].media.is_none() {
            self.transfers.heard = None;
        }
    }

    pub(super) fn preparation_changed(&mut self, id: &str, version: u64) {
        let obsolete = |s: &Selection| !s.concert && s.id == id && s.version != Some(version);
        for i in 0..3 {
            if self.transfers.loading[i]
                .as_ref()
                .is_some_and(|(_, s)| obsolete(s))
            {
                self.abort_selection(i);
            }
        }
        if let Some(s) = &mut self.transfers.heard
            && obsolete(s)
        {
            // Keep the old label and point visible but require a new audition.
            s.key.clear();
            self.transfers.stale = true;
            self.transfers.revision += 1;
        }
    }

    // Called for both buttons on every view. Return static reasons here,
    // creating a diagnostic error only if a command actually fails.
    fn transfer_check(
        &self,
        i: usize,
        guard: &TransferGuard,
        submitted: bool,
    ) -> Result<(), &'static str> {
        if i >= PREVIEW || i != guard.deck {
            return Err("Platine invalide");
        }
        if self.audio.opening() || self.was_lost {
            return Err("Sorties en cours de modification");
        }
        let preview = &self.slots[PREVIEW];
        let target = &self.slots[i];
        let m = preview
            .media
            .as_deref()
            .ok_or("Choisissez un titre à écouter")?;
        if preview.loading || preview.active != guard.preview.generation {
            return Err("Préécoute en cours de chargement");
        }
        if self.dirty() {
            return Err("Enregistrez ou annulez le brouillon de la fiche");
        }
        if !self.preview_current() {
            return Err(CHANGED);
        }
        if self.pin(preview.id()).is_some() && self.preview_common() {
            return Err("Fiche commune · réécoutez la version concert");
        }
        if self.writes.contains_key(preview.id()) || self.writes.contains_key(target.id()) {
            return Err("Enregistrement de la fiche en cours");
        }
        if !submitted && target.loading {
            return Err("Chargement en cours");
        }
        if target.active != guard.target.generation {
            return Err("Platine remplacée");
        }
        if self
            .safety
            .stage_receipts
            .iter()
            .any(|e| e.deck == i || (!e.staged && self.slots[e.deck].id() == preview.id()))
        {
            return Err("Repère en attente");
        }
        if target
            .media
            .as_ref()
            .is_some_and(|m| self.safety.previous_edit(i, m).is_some())
        {
            return Err("Brouillon de scène · comparez ou écartez les corrections");
        }
        if !(0.0..m.source.len as f64).contains(&guard.frame) {
            return Err("Point écouté hors titre");
        }
        guard.validate(&self.session.snapshot)
    }

    pub(super) fn transfer_issues(&self) -> [&'static str; 2] {
        let s = &self.session.snapshot;
        std::array::from_fn(|i| {
            TransferGuard::new(s, i, s.state.preview.pos)
                .and_then(|g| self.transfer_check(i, &g, false))
                .err()
                .unwrap_or_default()
        })
    }

    pub(super) fn reposition(&self) -> [bool; 2] {
        let slot = &self.slots[PREVIEW];
        std::array::from_fn(|i| {
            self.slots[i].media.as_ref().is_some_and(|m| {
                slot.id() == m.track.id && self.editor.draft.version == m.preparation.version
            })
        })
    }

    pub(super) fn preview_transfer(&mut self, i: usize, guard: TransferGuard) -> Result<()> {
        self.transfer_check(i, &guard, false)
            .map_err(anyhow::Error::msg)?;
        let selection = self.transfers.heard.clone().context(CHANGED)?;
        self.load_selection(i, selection, false, guard.frame)?;
        self.transfers.pending[i] = Some(Transfer {
            generation: self.slots[i].requested,
            guard,
            route: self.audio.revision,
            stop: self.stop_barrier,
        });
        self.info(format!("Préparation de {} au point écouté…", ["A", "B"][i]));
        Ok(())
    }

    fn check_pending(&self, i: usize, p: Transfer) -> Result<()> {
        ensure!(
            self.slots[i].requested == p.generation && self.slots[i].loading,
            "Chargement remplacé"
        );
        ensure!(
            p.route == self.audio.revision && p.stop == self.stop_barrier,
            "Arrêt ou sorties modifiées · transfert annulé"
        );
        self.transfer_check(i, &p.guard, true)
            .map_err(anyhow::Error::msg)
    }

    pub(super) fn transfer_offer(
        &self,
        t: Ticket,
        media: &Prepared,
    ) -> Result<Option<TransferGuard>> {
        if let Some((g, s)) = &self.transfers.loading[t.deck]
            && *g == t.generation
        {
            ensure!(self.in_scope(s) && s.accepts(media), CHANGED);
        }
        let Some(p) = self.transfers.pending.get(t.deck).copied().flatten() else {
            return Ok(None);
        };
        ensure!(p.generation == t.generation, EXPIRED);
        self.check_pending(t.deck, p)?;
        let preview = self.slots[PREVIEW].media.as_ref().context(CHANGED)?;
        ensure!(
            media.track.id == preview.track.id
                && media.preparation == preview.preparation
                && media.source.rate == preview.source.rate
                && media.source.len == preview.source.len,
            CHANGED
        );
        ensure!(
            !Arc::ptr_eq(&media.source.pcm, &preview.source.pcm),
            "Lecteur de préécoute partagé · transfert refusé"
        );
        ensure!(
            gv_core::ready_at(&media.source, p.guard.frame),
            "Point écouté indisponible · transfert annulé"
        );
        Ok(Some(p.guard))
    }

    pub(super) fn transfer_retired(&mut self, i: usize, generation: Generation, accepted: bool) {
        // A superseded preview can have crossed the audio boundary before
        // cancellation. Never give it another occurrence's provenance.
        if i == PREVIEW && accepted && generation != self.transfers.heard_generation {
            self.transfers.heard = None;
            self.transfers.heard_generation = generation;
            self.transfers.revision += 1;
        }
        if self.transfers.loading[i]
            .as_ref()
            .is_some_and(|(g, _)| *g == generation)
        {
            let selected = self.transfers.loading[i].take();
            if i == PREVIEW
                && accepted
                && let Some((_, mut s)) = selected
            {
                s.version = self.slots[i].media.as_ref().map(|m| m.preparation.version);
                self.transfers.heard = Some(s);
                self.transfers.stale = false;
            }
        }
        if i < PREVIEW
            && let Some(p) = self.transfers.pending[i]
            && p.generation == generation
        {
            self.transfers.pending[i] = None;
            if accepted
                && self.slots[i].requested == generation
                && let Some(m) = &self.slots[i].media
            {
                let ms = (p.guard.frame * 1000. / f64::from(m.source.rate)).round() as u64;
                self.info(format!(
                    "{} prête · {:02}:{:02},{:03}",
                    ["A", "B"][i],
                    ms / 60000,
                    ms / 1000 % 60,
                    ms % 1000
                ));
            }
        }
    }

    // Once offered to audio, the reader may already have been adopted.
    // Keep its candidate until the receipt resolves the cancellation.
    fn abort_selection(&mut self, i: usize) -> bool {
        let ticket = self.transfers.loading[i].take();
        let mut offered = false;
        if i < PREVIEW
            && let Some(p) = self.transfers.pending[i].take()
        {
            self.session.remote.revoke_transfer(i);
            offered = self.slots[i]
                .candidates
                .iter()
                .any(|c| c.generation == p.generation);
            let target = ["A", "B"][i];
            self.info(if offered {
                format!("Annulation du transfert vers {target} demandée")
            } else {
                format!("Transfert vers {target} annulé")
            });
        }
        let slot = &mut self.slots[i];
        if slot.loading && ticket.is_some_and(|(g, _)| g == slot.requested) {
            self.db.invalidate(i);
            slot.requested.0 += 1;
            self.session.remote.invalidate(i, slot.requested);
            slot.loading = false;
            if i == PREVIEW {
                self.editor.autoplay = None;
            }
        }
        offered
    }

    pub(super) fn supersede_transfer(&mut self, i: usize) {
        if i == PREVIEW {
            self.transfers.revision += 1;
        }
        for deck in 0..2 {
            if (i == PREVIEW || i == deck) && self.transfers.pending[deck].is_some() {
                self.abort_selection(deck);
            }
        }
        self.transfers.loading[i] = None;
    }

    pub(super) fn revalidate_transfers(&mut self) {
        for i in 0..2 {
            if let Some(p) = self.transfers.pending[i]
                && let Err(e) = self.check_pending(i, p)
                && !self.abort_selection(i)
            {
                self.problem(format!("Transfert annulé · {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn wait(c: &mut Control, condition: impl Fn(&Control) -> bool) {
        let start = Instant::now();
        loop {
            c.poll();
            if condition(c) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "Attente du transfert · {} · {:?}",
                c.notice,
                c.transfer_issues()
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn exercises(root: &std::path::Path) -> Result<Control> {
        let mut c = Control::new(root.into(), true, false)?;
        wait(&mut c, |c| {
            c.exercise_load.is_none() && !c.query_pending && c.tracks.len() == 2
        });
        Ok(c)
    }

    #[test]
    fn cancellation_after_adoption_waits_for_the_actual_receipt() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut c = exercises(d.path())?;
        let key = c.row_key(&c.tracks[0]);
        c.command("previewLoad", 0, 0., &key)?;
        wait(&mut c, |c| {
            c.preview_current() && c.transfer_issues()[1].is_empty()
        });
        c.command("previewTransfer", 1, 0., "")?;
        let target = c.slots[1].requested;
        while c.slots[1].candidates.is_empty() {
            c.handle_reply(c.db.replies.recv_timeout(Duration::from_secs(3))?)?;
        }
        // The driver publishes the new generation before control takes its receipt.
        let start = Instant::now();
        loop {
            if let Some(s) = c.session.remote.latest()
                && s.stamps[1].generation == target
            {
                c.session.snapshot = s;
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(2));
        }
        c.command("previewStop", 0, 0., "")?;
        assert!(c.notice.contains("demandée"), "{}", c.notice);
        wait(&mut c, |c| c.slots[1].active == target);
        assert_eq!(c.slots[1].id(), demo::IDS[0]);
        assert!(c.notice.contains("déjà chargée"), "{}", c.notice);
        Ok(())
    }

    #[test]
    fn transfer_uses_displayed_fraction_after_delay_and_preserves_both_pfl() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut c = exercises(d.path())?;
        let key = c.row_key(&c.tracks[0]);
        c.command("play", 0, 0., "")?;
        c.command("pfl", 0, 0., "")?;
        c.command("pfl", 1, 0., "")?;
        c.command("previewLoad", 0, 1., &key)?;
        wait(&mut c, |c| {
            c.session.snapshot.state.preview.playing
                && c.session.snapshot.state.decks.iter().all(|d| d.pfl)
                && c.transfer_issues()[1].is_empty()
        });
        assert_eq!(c.preview_identity().0, key);
        assert!(c.command("previewTransfer", 0, 0., "").is_err());
        let shown = c.observation().transfer(1)?;
        c.preview_transfer(1, shown)?;
        // Let natural preview travel continue while the successful decoder
        // reply is deliberately held away from the admission boundary.
        thread::sleep(Duration::from_millis(500));
        wait(&mut c, |c| !c.slots[1].loading);
        let state = c.session.snapshot.state;
        assert_eq!(c.slots[1].id(), demo::IDS[0], "{}", c.notice);
        assert!(state.preview.playing && state.preview.pos > shown.frame);
        assert!(state.decks[0].playing && state.decks[0].pfl);
        assert!(!state.decks[1].playing && state.decks[1].pfl);
        assert_eq!(state.decks[1].pos, shown.frame);
        assert_eq!(state.decks[1].cue, shown.frame);
        assert!(c.reposition()[1]);
        assert!(c.queue.is_empty() && c.writes.is_empty());
        c.command("previewPlay", 0, 0., "")?;
        wait(&mut c, |c| !c.session.snapshot.state.preview.playing);
        c.command("previewSeek", 0, 720_000.375, "")?;
        wait(&mut c, |c| {
            c.session.snapshot.state.preview.pos == 720_000.375 && c.transfer_issues()[1].is_empty()
        });
        c.command("previewTransfer", 1, 0., "")?;
        wait(&mut c, |c| !c.slots[1].loading);
        let b = c.session.snapshot.state.decks[1];
        assert_eq!((b.pos, b.cue), (720_000.375, 720_000.375), "{}", c.notice);
        assert!(b.pfl && !b.playing);
        assert!(c.notice.contains("B prête · 00:15,000"), "{}", c.notice);
        Ok(())
    }

    #[test]
    fn occurrence_and_revision_cannot_follow_a_stale_queued_answer() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut c = exercises(d.path())?;
        c.queue = vec![demo::IDS[0].to_owned(); 51];
        c.queue_changed();
        c.command("library", 0, 0., "queue")?;
        wait(&mut c, |c| !c.query_pending && c.tracks.len() == 50);
        let first = c.row_key(&c.tracks[49]);
        c.command("previewLoad", 0, 0., &first)?;
        wait(&mut c, Control::preview_current);
        c.offset = 50;
        c.browse()?;
        wait(&mut c, |c| !c.query_pending && c.tracks.len() == 1);
        let second = c.row_key(&c.tracks[0]);
        assert_ne!(first, second);
        assert!(c.resolve_row(&first).is_err());
        assert_eq!(c.preview_identity().0, first);
        c.command("previewLoad", 0, 0., &second)?;
        wait(&mut c, Control::preview_current);
        assert_eq!(c.preview_identity().0, second);
        let old = c.slots[1].active;
        c.command("previewTransfer", 1, 0., "")?;
        c.materializing();
        c.command("queue", 0, 50., demo::IDS[0])?;
        assert!(c.accept_queue().is_err());
        assert!(!c.slots[1].loading);
        wait(&mut c, |c| !c.query_pending);
        assert_eq!(c.slots[1].active, old);
        assert_eq!(c.slots[1].id(), demo::IDS[1]);
        assert!(c.resolve_row(&second).is_err());
        assert!(!c.preview_current());
        assert_eq!(c.transfer_issues()[1], CHANGED);
        let stale = Reply::Page(c.query_seq - 1, Ok((vec![], 0)));
        c.handle_reply(stale)?;
        assert_eq!(c.total, 50);
        Ok(())
    }

    #[test]
    fn dirty_and_revised_preparation_require_a_new_audition() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut c = exercises(d.path())?;
        let key = c.row_key(&c.tracks[0]);
        c.command("previewLoad", 0, 0., &key)?;
        wait(&mut c, Control::preview_current);
        let target = c.slots[1].active;
        c.command("previewTransfer", 1, 0., "")?;
        c.command("previewTags", 0, 0., "entrée")?;
        assert!(c.dirty() && !c.slots[1].loading);
        assert!(c.command("previewTransfer", 1, 0., "").is_err());
        c.command("previewSave", 0, 0., "")?;
        wait(&mut c, |c| {
            !c.query_pending && c.tracks[0].version == 1 && c.session.remote.idle()
        });
        assert!(!c.dirty() && !c.preview_current());
        assert_eq!(c.transfer_issues()[1], CHANGED);
        assert_eq!(c.slots[1].active, target);
        assert!(c.command("previewLoad", 0, 0., &key).is_err());
        c.command("search", 0, 0., "tag:entrée")?;
        wait(&mut c, |c| !c.query_pending);
        assert_eq!(c.total, 1);
        assert_eq!(c.tracks[0].id, demo::IDS[0]);
        let fresh = c.row_key(&c.tracks[0]);
        assert_ne!(fresh, key);
        c.command("previewLoad", 0, 0., &fresh)?;
        wait(&mut c, Control::preview_current);
        assert_eq!(c.preview_identity().0, fresh);
        assert_eq!(c.editor.draft.version, 1);
        c.command("previewTransfer", 1, 0., "")?;
        c.command("stop", 0, 0., "")?;
        assert!(!c.slots[1].loading);
        wait(&mut c, |c| c.session.remote.idle());
        assert_eq!(c.slots[1].active, target);
        Ok(())
    }

    #[test]
    fn concert_comparison_and_moved_file_never_replace_a_ready_deck() -> Result<()> {
        let d = tempfile::tempdir()?;
        let file = d.path().join("première.wav");
        let root = d.path().join("library");
        let mut wav = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 2,
                sample_rate: 44_100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for i in 0..44_100 {
            wav.write_sample((i % 1024) as i16)?;
            wav.write_sample(0_i16)?;
        }
        wav.finalize()?;
        let mut c = Control::new(root.clone(), false, false)?;
        c.command("open", 0, 0., file.to_str().unwrap())?;
        wait(&mut c, |c| !c.slots[0].loading && c.tracks.len() == 1);
        let old_key = c.row_key(&c.tracks[0]);
        c.command("freeze", 0, 0., "Concert")?;
        wait(&mut c, |c| c.frozen() && !c.query_pending);
        assert!(c.resolve_row(&old_key).is_err());
        let key = c.row_key(&c.tracks[0]);
        let id = c.tracks[0].id.clone();
        let v = c.tracks[0].version;
        // A shared edit made since freezing is deliberately a different
        // selection, even though its bytes and source rate are identical.
        let mut second = gv_media::Library::open(&root.join("v2/library.sqlite"))?;
        let mut p = second.preparation(&id, None)?;
        p.tags = vec!["studio".into()];
        let shared = second.revise(&id, p)?;
        c.inspect_common(id.clone())?;
        wait(&mut c, Control::preview_common);
        assert_eq!(
            c.preview_identity().2,
            format!("Commune v{}", shared.version)
        );
        assert!(c.command("previewTransfer", 1, 0., "").is_err());
        c.command("previewLoad", 0, 0., &key)?;
        wait(&mut c, Control::preview_current);
        assert_eq!(c.preview_identity().2, format!("Concert v{v}"));
        c.command("previewSeek", 0, 4095.625, "")?;
        wait(&mut c, |c| {
            c.session.snapshot.state.preview.pos == 4095.625 && c.transfer_issues()[1].is_empty()
        });
        c.command("previewTransfer", 1, 0., "")?;
        wait(&mut c, |c| !c.slots[1].loading);
        let b = &c.slots[1];
        assert_eq!(b.id(), id, "{}", c.notice);
        assert_eq!(b.media.as_ref().unwrap().preparation.version, v);
        let generation = b.active;
        assert_eq!(c.session.snapshot.state.decks[1].cue, 4095.625);
        std::fs::rename(&file, d.path().join("déplacé.wav"))?;
        c.command("previewSeek", 0, 1024., "")?;
        wait(&mut c, |c| {
            c.session.snapshot.state.preview.pos == 1024. && c.transfer_issues()[1].is_empty()
        });
        c.command("previewTransfer", 1, 0., "")?;
        wait(&mut c, |c| !c.slots[1].loading);
        assert!(c.error);
        assert_eq!(c.slots[1].active, generation);
        assert_eq!(c.session.snapshot.state.decks[1].pos, 4095.625);
        assert_eq!(c.session.snapshot.state.preview.pos, 1024.);
        Ok(())
    }
}
