//! Drafts are scoped to one explicitly loaded preview. Audio continues to use
//! immutable A/B sources, even when their content identity matches this draft.
use super::*;
use gv_media::{Anchor, Preparation, SavedLoop};
pub(super) const PREVIEW: usize = 2;
const HISTORY: usize = 32;
#[derive(Default)]
pub(super) struct Editor {
    pub draft: Preparation,
    undo: Vec<Preparation>,
    redo: Vec<Preparation>,
    suggestion: Option<Anchor>,
    pub autoplay: Option<Generation>,
    pub gain: f32,
    musical: Option<f64>,
    pending: VecDeque<(crate::runtime::Sequence, Option<f64>)>,
}
impl Editor {
    pub fn new() -> Self {
        Self {
            gain: 0.5,
            ..Self::default()
        }
    }
    fn remember(stack: &mut Vec<Preparation>, old: Preparation) {
        if stack.len() == HISTORY {
            stack.remove(0);
        }
        stack.push(old);
    }
    pub fn reset_transport(&mut self) {
        self.autoplay = None;
        self.musical = None;
        self.pending.clear();
    }
    pub fn reset(&mut self, preparation: &Preparation) {
        self.draft = preparation.clone();
        self.undo.clear();
        self.redo.clear();
        self.suggestion = None;
        self.musical = None;
        self.pending.clear();
    }
    pub fn acknowledge(&mut self, r: Receipt) {
        if self.pending.front().is_some_and(|(seq, _)| *seq == r.seq)
            && let Some((_, length)) = self.pending.pop_front()
            && r.status.is_ok()
        {
            self.musical = length;
        }
    }
    pub fn change(&mut self, new: Preparation) {
        if self.draft == new {
            return;
        }
        self.redo.clear();
        Self::remember(&mut self.undo, std::mem::replace(&mut self.draft, new));
        self.suggestion = None;
    }
    fn undo(&mut self, redo: bool) -> Result<()> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let prev = from.pop().context("Aucune modification dans la fiche")?;
        Self::remember(to, std::mem::replace(&mut self.draft, prev));
        self.suggestion = None;
        Ok(())
    }
}
pub(super) struct PendingEdit {
    pub deck: usize,
    pub generation: Generation,
    pub revert: bool,
    pub next: Option<Preparation>,
    pub submitted: Option<Box<Preparation>>,
}
fn index(v: f64) -> Result<usize> {
    ensure!(
        v.fract() == 0. && (0.0..8.).contains(&v),
        "Emplacement invalide"
    );
    Ok(v as usize)
}
pub(super) fn musical_end(p: &Preparation, start: f64, beats: f64, rate: u32) -> Result<f64> {
    ensure!(
        beats.is_finite() && beats > 0. && beats <= 256.,
        "Longueur de boucle invalide"
    );
    if let Some(map) = p.map(rate)? {
        let beat = map
            .beat_at(start)
            .context("Départ hors de la grille validée")?;
        map.frame_at(beat + beats)
            .context("Fin hors de la grille validée")
    } else {
        Ok(start + beats * 60. * rate as f64 / p.bpm)
    }
}
fn range(p: &Preparation, n: usize, rate: u32) -> Result<Action> {
    let saved = p.loops[n].as_ref().context("Emplacement de boucle vide")?;
    let end = if let Some(b) = saved.beats {
        musical_end(p, saved.start, b, rate)?
    } else {
        saved.end
    };
    Ok(Action::Range {
        start: saved.start,
        end,
    })
}
fn suggest(m: &Prepared, p: &Preparation, pos: f64) -> Result<Anchor> {
    let rate = m.source.rate;
    let step = 60. * rate as f64 / p.bpm;
    let beat = p
        .map(rate)
        .ok()
        .flatten()
        .and_then(|map| map.beat_at(pos))
        .unwrap_or((pos - p.first) / step)
        .round() as i64;
    let radius = (step * 0.42).min(rate as f64 * 0.25) as usize;
    let start = (pos as usize).saturating_sub(radius);
    let end = ((pos as usize) + radius).min(m.source.len);
    let width = (rate / 400).max(1) as usize;
    let (mut best, mut attack, mut previous) = (0., start, 0.);
    // Scan at most half a second of already cached samples. A miss cannot
    // cause a seek or displace pages belonging to either performing deck.
    for i in (start..end).step_by(width) {
        let mut energy = 0.;
        for j in i..(i + width).min(end) {
            let [l, r] = m
                .source
                .pcm
                .get(j)
                .context("Attendez la mise en mémoire de cette zone")?;
            energy += f64::from(l * l + r * r);
        }
        let score = (energy - previous) * (1. - 0.5 * ((i as f64 - pos) / (radius as f64)).abs());
        if (i > start || start == 0) && score > best {
            best = score;
            attack = i;
        }
        previous = energy;
    }
    ensure!(
        best > 0.00001,
        "Aucune attaque suffisamment nette dans cette zone"
    );
    Ok(Anchor {
        frame: attack as f64,
        beat,
    })
}
impl Control {
    pub(super) fn dirty(&self) -> bool {
        self.slots[PREVIEW]
            .media
            .as_ref()
            .is_some_and(|m| m.preparation != self.editor.draft)
    }
    pub(super) fn current_analysis(&self) -> Option<&gv_media::AnalysisSuggestion> {
        let slot = &self.slots[PREVIEW];
        let (id, version, proposal) = self.safety.analysis.as_ref()?;
        (!slot.loading && slot.id() == id && self.editor.draft.version == *version)
            .then_some(proposal.as_ref())
    }
    pub(super) fn preview_view(&self) -> Value {
        let slot = &self.slots[PREVIEW];
        let media = slot.media.as_deref();
        let d = self.session.snapshot.state.preview;
        let p = &self.editor.draft;
        let (key, origin, version) = self.preview_identity();
        json!({"title":media.map_or("",|m|&m.track.title),"id":slot.id(),
            "rowKey":key,"origin":origin,"versionLabel":version,
            "transferIssues":self.transfer_issues(),"reposition":self.reposition(),
            "rate":media.map_or(self.session.rate,|m|m.source.rate),"len":media.map_or(0,|m|m.source.len),
            "loaded":media.is_some() && self.session.snapshot.preview_stamp.generation==slot.active,
            "pos":d.pos,"playing":d.playing,"loading":slot.loading,"wave":format!("{}-{}-{}",self.session.epoch.0,slot.active.0,slot.wave_rev),
            "gain":self.editor.gain,"loop":d.loop_beats,"loopIn":d.loop_in,"loopStart":d.loop_range.map(|r|r.0),
            "loopEnd":d.loop_range.map(|r|r.1),"bpm":p.bpm,"first":p.first,"cues":p.cues,"key":p.key,"beat":d.beat,
            "tags":p.tags.join(", "),"anchors":p.anchors,"loops":p.loops,"extrapolate":p.extrapolate,
            "analyzing":self.safety.analysis_pending.is_some(),"analyzed":self.current_analysis().is_some(),
            "revision":p.version.to_string(),"dirty":self.dirty(),"canUndo":!self.editor.undo.is_empty(),"canRedo":!self.editor.redo.is_empty(),
            "suggestion":self.editor.suggestion,"saving":self.writes.contains_key(slot.id()),"underruns":d.underruns})
    }
    pub(super) fn cancel_preview(&mut self) {
        self.supersede_transfer(PREVIEW);
        self.editor.autoplay = None;
        let slot = &mut self.slots[PREVIEW];
        if slot.loading {
            self.db.invalidate(PREVIEW);
            slot.requested.0 += 1;
            self.session.remote.invalidate(PREVIEW, slot.requested);
            slot.loading = false;
        }
    }
    fn preview_loop(&mut self, action: Action, length: Option<f64>) -> Result<()> {
        let seq = self.submit_action(PREVIEW, action, false)?;
        self.editor.pending.push_back((seq, length));
        Ok(())
    }
    pub(super) fn preview_command(
        &mut self,
        name: &str,
        i: usize,
        v: f64,
        text: &str,
    ) -> Result<()> {
        let audible = self.session.ready()
            && !self.disarmed
            && self.session.snapshot.state.independent
            && !self.was_lost;
        match name {
            "previewStop" => {
                self.cancel_preview();
                self.post(PREVIEW, Action::PreviewStop, false)?;
                return Ok(());
            }
            "previewLoad" => {
                ensure!(
                    !self.writes.contains_key(self.slots[PREVIEW].id()),
                    "Enregistrement de la fiche en cours"
                );
                ensure!(
                    !self.dirty(),
                    "Enregistrez ou annulez les modifications de la fiche"
                );
                ensure!(!text.is_empty(), "Sélectionnez un titre");
                ensure!(v == 0. || audible, "Paire casque indépendante indisponible");
                return self.audition_row(text, v != 0.);
            }
            "previewGain" => {
                ensure!((0.0..=1.).contains(&v), "Volume de préparation invalide");
                self.post(PREVIEW, Action::Gain(v as f32), false)?;
                self.editor.gain = v as f32;
                return Ok(());
            }
            _ => {}
        }
        let slot = &self.slots[PREVIEW];
        let m = slot
            .media
            .as_ref()
            .context("Choisissez un titre à préparer")?;
        let id = m.track.id.clone();
        ensure!(
            !slot.loading && self.session.snapshot.preview_stamp.generation == slot.active,
            "Fiche en cours de chargement"
        );
        let d = self.session.snapshot.state.preview;
        let (rate, len) = (m.source.rate, m.source.len);
        let mut p = self.editor.draft.clone();
        match name {
            "previewPlay" => {
                ensure!(
                    audible || d.playing,
                    "Paire casque indépendante indisponible"
                );
                return self.post(PREVIEW, Action::Play(!d.playing), false);
            }
            "previewSeek" => return self.post(PREVIEW, Action::Seek(v), false),
            "previewHot" => {
                return self.post(
                    PREVIEW,
                    Action::Seek(p.cues[index(v)?].context("Repère vide")?),
                    false,
                );
            }
            "previewIn" | "previewOut" => {
                return self.preview_loop(
                    if name == "previewIn" {
                        Action::LoopIn
                    } else {
                        Action::LoopOut
                    },
                    None,
                );
            }
            "previewLoop" => {
                if v == 0. || self.editor.musical == Some(v) && d.loop_range.is_some() {
                    return self.preview_loop(Action::Loop(0.), None);
                }
                let start = d.loop_range.map_or(d.pos, |r| r.0);
                let end = musical_end(&p, start, v, rate)?;
                ensure!(end <= len as f64, "Boucle au-delà du titre");
                return self.preview_loop(Action::Range { start, end }, Some(v));
            }
            "previewRecall" => {
                let n = index(v)?;
                return self.preview_loop(
                    range(&p, n, rate)?,
                    p.loops[n].as_ref().and_then(|s| s.beats),
                );
            }
            "previewSuggest" => {
                ensure!((0.0..len as f64).contains(&v), "Position hors de la piste");
                self.editor.suggestion = Some(suggest(m, &p, v)?);
                return Ok(());
            }
            "previewApply" => {
                ensure!(
                    !self.dirty() && !self.writes.contains_key(&id),
                    "Enregistrez la fiche avant son adoption"
                );
                ensure!(
                    !self.frozen(),
                    "Dupliquez le set figé pour adopter une autre version"
                );
                ensure!(
                    !self.session.snapshot.state.decks[i].playing
                        && !self.session.snapshot.live[i]
                        && self.session.snapshot.pending[i].is_none(),
                    "Arrêtez la platine avant d’appliquer la fiche"
                );
                let input = if demo::IDS.contains(&id.as_str()) {
                    Input::Id(id)
                } else {
                    Input::Pinned(id, p.version)
                };
                self.request(i, input, false)?;
                self.slots[i].require_stopped = true;
                return Ok(());
            }
            _ => {}
        }
        ensure!(!self.frozen(), "Set figé · dupliquez-le avant modification");
        ensure!(
            !self.writes.contains_key(&id),
            "Enregistrement de la version en cours"
        );
        match name {
            "previewUndo" | "previewRedo" => {
                self.editor.undo(name == "previewRedo")?;
                self.revalidate_transfers();
                return Ok(());
            }
            "previewDiscard" => {
                self.editor.reset(&m.preparation);
                return Ok(());
            }
            "previewSave" => {
                p.validate(len, rate)?;
                return self.prepare_write(PREVIEW, p, None);
            }
            "previewRevert" => {
                ensure!(!self.dirty(), "Annulez d’abord le brouillon en cours");
                return self.prepare_write(PREVIEW, p, Some(v != 0.));
            }
            "previewTags" => {
                p.tags = text
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            }
            "previewKey" => p.key = text.trim().to_owned(),
            "previewGrid" => {
                p.anchors.clear();
                p.extrapolate = false;
                p.bpm = v;
                p.first = text.parse().context("Position de grille invalide")?;
                p.approved = true;
            }
            "previewAnchor" => {
                let beat = text
                    .parse::<i64>()
                    .context("Indice de pulsation entier requis")?;
                p.anchors.retain(|a| a.beat != beat);
                p.anchors.push(Anchor { frame: v, beat });
                p.anchors.sort_by_key(|a| a.beat);
                p.approved = true;
            }
            "previewRemove" => {
                ensure!(
                    v.fract() == 0. && v >= 0. && (v as usize) < p.anchors.len(),
                    "Ancre absente"
                );
                p.anchors.remove(v as usize);
            }
            "previewExtrapolate" => p.extrapolate = v != 0.,
            "previewSetHot" => p.cues[index(v)?] = Some(d.pos),
            "previewClearHot" => p.cues[index(v)?] = None,
            "previewRange" => {
                ensure!(
                    self.editor.pending.is_empty(),
                    "Attendez la confirmation de la boucle"
                );
                let n = index(v)?;
                let (start, end) = d.loop_range.context("Activez une boucle à mémoriser")?;
                p.loops[n] = Some(SavedLoop {
                    name: if text.trim().is_empty() {
                        format!("Boucle {}", n + 1)
                    } else {
                        text.trim().into()
                    },
                    start,
                    end,
                    beats: self.editor.musical,
                });
            }
            "previewDelete" => p.loops[index(v)?] = None,
            _ => bail!("Commande de préparation inconnue"),
        }
        // A single anchor is a permitted intermediate draft only.
        if p.anchors.len() == 1 {
            ensure!(
                (0.0..len as f64).contains(&p.anchors[0].frame),
                "Ancre hors du titre"
            );
            let mut basic = p.clone();
            basic.anchors.clear();
            basic.validate(len, rate)?;
        } else {
            for n in 0..8 {
                if let Some(saved) = &p.loops[n]
                    && let Some(beats) = saved.beats
                {
                    let end = musical_end(&p, saved.start, beats, rate)?;
                    if let Some(item) = &mut p.loops[n] {
                        item.end = end;
                    }
                }
            }
            p.validate(len, rate)?;
        }
        ensure!(
            self.safety.has_editor_space(),
            "Brouillons pleins · examinez les corrections"
        );
        self.editor.change(p);
        self.revalidate_transfers();
        Ok(())
    }
    pub(super) fn deck_range(&mut self, i: usize, v: f64) -> Result<()> {
        let item = self.slots[i].media.as_ref().context("Platine vide")?;
        ensure!(
            !self.session.snapshot.live[i] || !self.protected,
            "Rappel protégé en diffusion"
        );
        self.post(
            i,
            range(&item.preparation, index(v)?, item.source.rate)?,
            true,
        )
    }
}
