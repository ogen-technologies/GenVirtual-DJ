use super::*;
use editor::{PREVIEW, PendingEdit};
use gv_media::Preparation;

impl Control {
    pub(super) fn frozen(&self) -> bool {
        self.set.as_ref().is_some_and(|s| s.frozen)
    }
    pub(super) fn input_for(&self, id: &str) -> Input {
        match self.set.as_ref().and_then(|set| set.pins.get(id)) {
            Some(version) => Input::Pinned(id.to_owned(), *version),
            None => Input::Id(id.to_owned()),
        }
    }
    // The set can still refer to a track while its disk is disconnected.
    // Keep that reference distinct from the source actually owned by audio.
    pub(super) fn deck_refs(&self) -> [Option<String>; 2] {
        std::array::from_fn(|i| {
            let slot = &self.slots[i];
            slot.media
                .as_ref()
                .map(|m| m.track.id.clone())
                .or_else(|| slot.unresolved.clone())
        })
    }
    pub(super) fn restore_decks(&mut self, decks: [Option<String>; 2]) -> Result<()> {
        // Retain both IDs before either fallible submission. Only an adopted
        // plan (or an explicit clear) can supersede an unresolved reference.
        for (slot, id) in self.slots.iter_mut().zip(&decks) {
            slot.unresolved.clone_from(id);
        }
        for (i, id) in decks.into_iter().enumerate() {
            if let Some(id) = id {
                self.demo |= demo::IDS.contains(&id.as_str());
                self.request(i, self.input_for(&id), false)?;
            }
        }
        Ok(())
    }
    pub(super) fn save_set(&mut self, copy: bool, freeze: bool, name: &str) -> Result<()> {
        ensure!(
            !self.frozen() || copy,
            "Un set figé se modifie par duplication"
        );
        ensure!(
            self.writes.is_empty() && !self.dirty(),
            "Terminez la préparation avant d’enregistrer le set"
        );
        ensure!(
            self.slots[..2].iter().all(|s| !s.loading),
            "Chargement d’une platine en cours"
        );
        ensure!(!self.queue_pending, "Attendez la préparation de la file");
        let existing = self.set.as_ref().filter(|_| !copy);
        let mut pins = BTreeMap::new();
        if freeze {
            ensure!(
                self.slots[..2].iter().all(|slot| slot.unresolved.is_none()),
                "Retrouvez ou remplacez les titres absents avant de figer le set"
            );
            // Freezing an already frozen selection must not silently adopt
            // newer library revisions for the titles present in its queue.
            if let Some(set) = self.set.as_ref().filter(|s| s.frozen) {
                for id in &self.queue {
                    if let Some(&version) = set.pins.get(id) {
                        pins.insert(id.clone(), version);
                    }
                }
            }
            for item in self.slots[..2].iter().filter_map(|s| s.media.as_ref()) {
                let id = item.track.id.clone();
                let version = item.preparation.version;
                ensure!(
                    pins.insert(id, version).is_none_or(|old| old == version),
                    "Le set utilise des versions différentes du même titre"
                );
            }
        }
        let name = if name.trim().is_empty() {
            existing.map_or("Mon set", |s| s.name.as_str())
        } else {
            name.trim()
        };
        self.db.submit(Request::Save(Set {
            schema: 2,
            id: existing.map(|s| s.id.clone()).unwrap_or_default(),
            name: name.to_owned(),
            frozen: freeze,
            pins,
            revision: existing.map_or(0, |s| s.revision),
            decks: self.deck_refs(),
            queue: self.queue.clone(),
            history: self.history.clone(),
            reference: self.reference,
            quantize: self.quantize,
        }))
    }
    pub(super) fn lists_command(&mut self, name: &str, v: f64, text: &str) -> Result<()> {
        ensure!(
            v.fract() == 0. && (0.0..=9_007_199_254_740_991.).contains(&v),
            "Indice hors plage"
        );
        let id = v as u64;
        let current = || -> Result<u64> {
            Ok(self
                .mode
                .strip_prefix("list:")
                .context("Sélectionnez une liste")?
                .parse()?)
        };
        let command = match name {
            "listCreate" => Request::CreateList(
                text.trim().to_owned(),
                (v != 0.).then(|| self.query.clone()),
            ),
            "listDelete" => Request::DeleteList(id),
            "listAppend" => Request::Append(id, text.to_owned()),
            "listRemove" => Request::Remove(current()?, id),
            "listMove" => {
                ensure!(
                    self.query.trim().is_empty(),
                    "Effacez la recherche avant de déplacer le titre"
                );
                Request::Move(current()?, text.parse()?, id as usize)
            }
            "listQueue" => {
                ensure!(!self.frozen(), "Dupliquez le set avant de modifier sa file");
                ensure!(!self.queue_pending, "Préparation de la file en cours");
                Request::Materialize(id)
            }
            "m3uPreview" => {
                self.m3u = None;
                self.m3u_seq += 1;
                Request::PreviewM3u(self.m3u_seq, local(text)?)
            }
            "m3uImport" => {
                ensure!(self.m3u.is_some(), "Prévisualisez d’abord une liste M3U8");
                #[derive(serde::Deserialize)]
                struct Confirmation {
                    name: String,
                    token: String,
                }
                let confirmed: Confirmation = serde_json::from_str(text)?;
                ensure!(
                    confirmed.token == self.m3u_seq.to_string(),
                    "Aperçu M3U8 périmé"
                );
                Request::ImportM3u(self.m3u_seq, confirmed.name.trim().to_owned())
            }
            "m3uExport" => {
                let mut path = local(text)?;
                if path.extension().is_none() {
                    path.set_extension("m3u8");
                }
                ensure!(
                    path.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("m3u8")),
                    "Choisissez une sortie .m3u8"
                );
                Request::ExportM3u(id, path)
            }
            _ => bail!("Commande de liste inconnue"),
        };
        self.db.submit(command)?;
        if name == "listQueue" {
            self.queue_pending = true;
            self.materializing();
            self.info("Préparation de la file…");
        }
        if name == "m3uImport" {
            self.m3u = None;
        }
        Ok(())
    }
    pub(super) fn prepare_write(
        &mut self,
        i: usize,
        p: Preparation,
        revert: Option<bool>,
    ) -> Result<()> {
        ensure!(
            !self.frozen() || (i == PREVIEW && self.safety.applying.is_some()),
            "Set figé · dupliquez-le avant modification"
        );
        let slot = &self.slots[i];
        let id = slot.id().to_owned();
        let item = slot.media.as_ref().context("Titre absent")?;
        p.validate(item.source.len, item.source.rate)?;
        if let Some(pending) = self.writes.get_mut(&id) {
            ensure!(
                i != PREVIEW
                    && !pending.revert
                    && revert.is_none()
                    && pending.deck == i
                    && pending.generation == slot.active,
                "Une autre version est en cours d’enregistrement"
            );
            pending.next = Some(p);
            return Ok(());
        }
        let info = PendingEdit {
            deck: i,
            generation: slot.active,
            revert: revert.is_some(),
            next: None,
            submitted: (revert.is_none() && i < PREVIEW).then(|| Box::new(p.clone())),
        };
        if let Some(j) = demo::IDS.iter().position(|k| *k == id) {
            let old = item.preparation.clone();
            let history = &mut self.demo_undo[j];
            let mut next = if revert.is_some() {
                ensure!(
                    revert == Some(false),
                    "Rétablissement indisponible pour la démo"
                );
                history
                    .pop()
                    .context("Aucune modification de ce titre à annuler")?
            } else {
                if history.len() == 32 {
                    history.remove(0);
                }
                history.push(old.clone());
                p
            };
            if next.key.is_empty() {
                next.key.clone_from(&demo::track(j).key);
            }
            next.version = old.version + 1;
            self.demo_prep[j] = Some(next.clone());
            self.writes.insert(id.clone(), info);
            self.commit_preparation(id, Ok(Box::new(next)))
        } else {
            let request = match revert {
                Some(redo) => Request::Revert(id.clone(), p.version, redo),
                None => Request::Prepare(id.clone(), Box::new(p)),
            };
            self.db.submit(request)?;
            self.writes.insert(id, info);
            self.revalidate_transfers();
            Ok(())
        }
    }
    pub(super) fn commit_preparation(
        &mut self,
        id: String,
        result: Result<Box<Preparation>>,
    ) -> Result<()> {
        let Some(pending) = self.writes.remove(&id) else {
            return Ok(());
        };
        self.safety.committed(&id, result.is_ok());
        let p = match result {
            Ok(p) => *p,
            Err(e) => {
                let slot = &self.slots[pending.deck];
                if slot.id() == id
                    && slot.active == pending.generation
                    && let Some(media) = slot.media.as_ref()
                    && let Some(edit) = pending.next.or_else(|| pending.submitted.map(|p| *p))
                {
                    self.safety.retain(pending.deck, media, edit)?;
                    return Err(e.context("Correction conservée dans les brouillons"));
                }
                return Err(e);
            }
        };
        let i = pending.deck;
        self.preparation_changed(&id, p.version);
        self.refresh();
        let slot = &mut self.slots[i];
        if slot.active != pending.generation || slot.id() != id {
            return Ok(());
        }
        let item = slot
            .media
            .as_mut()
            .context("Titre retiré avant publication")?;
        if pending.revert && i < 2 {
            let state = &self.session.snapshot;
            ensure!(
                !slot.loading
                    && !state.live[i]
                    && !state.state.decks[i].playing
                    && state.pending[i].is_none()
                    && !state.held[i],
                "Version enregistrée · rechargez-la après arrêt de la platine"
            );
            // Always adopt a fresh immutable plan (including anchored -> fixed).
            // Preserve the old media until the engine accepts this ticket.
            let mut candidate = item.clone();
            install(&mut candidate, &p)?;
            let t = self.ticket(i, false)?;
            self.slots[i].require_stopped = true;
            return self.offer(t, candidate);
        }
        install(item, &p)?;
        if i == PREVIEW {
            self.editor.reset(&p);
        }
        if let Some(mut next) = pending.next {
            next.version = p.version;
            self.prepare_write(i, next, None)?;
        } else {
            self.info(format!("Préparation enregistrée · version {}", p.version));
        }
        Ok(())
    }
    pub(super) fn received(&mut self, r: Receipt) -> Result<()> {
        if let Some(midi) = &mut self.midi {
            midi.acknowledged(r.seq, r.frame);
        }
        if self.timings.len() == 256 {
            self.timings.pop_front();
        }
        self.timings.push_back([r.requested, r.admitted, r.frame]);
        let edit = self
            .safety
            .stage_receipts
            .iter()
            .position(|e| e.seq == r.seq)
            .map(|pos| self.safety.stage_receipts.swap_remove(pos));
        let staged = edit.as_ref().is_some_and(|e| e.staged);
        let slot = &mut self.slots[r.deck];
        if slot.active != r.generation {
            return Ok(());
        }
        if r.deck == PREVIEW {
            self.editor.acknowledge(r);
            return r.status.map_err(anyhow::Error::msg);
        }
        if matches!(r.action, Action::Launch { .. })
            && r.status == Err(crate::runtime::LAUNCH_CANCELLED)
        {
            self.info(format!("Départ de {} annulé", ["A", "B"][r.deck]));
            return Ok(());
        }
        if let Err(e) = r.status {
            bail!(e);
        }
        if matches!(r.action, Action::Sync | Action::Launch { .. }) {
            let deck = ["A", "B"][r.deck];
            let other = ["A", "B"][1 - r.deck];
            let bpm = r.state.speed * r.state.bpm;
            let status = match r.action {
                Action::Launch { bar: true } => "Départ à la mesure",
                Action::Launch { bar: false } => "Départ au temps",
                _ if r.state.playing => "Synchronisation",
                _ => "Tempo ajusté · position conservée",
            };
            self.info(format!("{deck} · {status} · {bpm:.2} BPM sur {other}"));
            return Ok(());
        }
        if matches!(
            r.action,
            Action::Grid { .. } | Action::SetHot(_) | Action::ClearHot(_) | Action::Recall { .. }
        ) {
            let snapshot = &mut self.session.snapshot;
            let stamp = &mut snapshot.stamps[r.deck];
            if stamp.generation == r.generation && r.grid.0 > stamp.grid.0 {
                stamp.grid = r.grid;
                let d = &mut snapshot.state.decks[r.deck];
                (d.bpm, d.first, d.cues) = (r.state.bpm, r.state.first, r.state.cues);
            }
            if matches!(r.action, Action::Recall { .. }) {
                return Ok(());
            }
            let item = slot.media.as_ref().context("Piste absente")?;
            // The audible state may contain private or discarded concert
            // edits. Only commit the field named by this specific gesture.
            let previous = if staged {
                self.safety.previous_edit(r.deck, item)
            } else {
                self.writes
                    .get(&item.track.id)
                    .and_then(|pending| pending.next.as_ref().or(pending.submitted.as_deref()))
            };
            let mut p = previous.unwrap_or(&item.preparation).clone();
            match r.action {
                Action::SetHot(index) | Action::ClearHot(index) => {
                    p.cues[index as usize] = r.state.cues[index as usize]
                }
                Action::Grid { .. } if p.anchors.is_empty() => {
                    if edit.is_some_and(|e| e.first_only) {
                        p.first = r.state.first;
                        p.approved = p.bpm == r.state.bpm;
                    } else {
                        p.bpm = r.state.bpm;
                        p.approved = false;
                    }
                    // The running grid can belong to a live draft. Its bar
                    // origin must follow this correction even before a save.
                    slot.bar_approved = p.approved;
                }
                _ => return Ok(()),
            }
            if staged {
                self.safety.retain(r.deck, item, p)?;
                self.info("Brouillon de scène · préparation commune préservée");
            } else {
                self.prepare_write(r.deck, p, None)?;
            }
        }
        Ok(())
    }
}
pub(super) fn install(item: &mut Prepared, p: &Preparation) -> Result<()> {
    let source = &mut item.source;
    source.map = p.map(source.rate)?;
    source.bpm = p.bpm;
    source.first = p.first;
    source.cues = p.cues;
    item.track.bpm = p.bpm;
    item.track.key = p.key.clone();
    item.track.tags = p.tags.clone();
    item.track.version = p.version;
    item.preparation = p.clone();
    Ok(())
}
