//! Moteur partagé par le pilote audio et le rendu de diagnostic.
//! Un seul propriétaire appelle les méthodes entre les frontières d'événements.
#![forbid(unsafe_code)]
mod beat_map;
mod deck;
mod dsp;
mod key;
mod mix;
mod sampler;
#[cfg(test)]
mod tests;
mod types;
pub use beat_map::{BeatAnchor, BeatMap};
pub use deck::{Boundary, valid_source};
pub use key::{KEY_RESERVE, KeyStream, SourceReader};
pub use sampler::ready_at;
pub use types::*;

use deck::Deck;
use mix::Mix;
use sampler::Sampler;

/// Première frontière arrondie admissible, y compris si elle est égale à frame.
/// Le calcul absolu évite de cumuler les arrondis des temps précédents.
pub fn next_beat(frame: u64, origin: u64, rate: u32, milli_bpm: u32) -> Option<u64> {
    if rate == 0 || milli_bpm == 0 {
        return None;
    }
    if frame <= origin {
        return Some(origin);
    }
    let numerator = u128::from(rate) * 60_000;
    let bpm = u128::from(milli_bpm);
    let k = u128::from(frame - origin - 1) * bpm / numerator + 1;
    let offset = (k * numerator).div_ceil(bpm);
    origin.checked_add(u64::try_from(offset).ok()?)
}

pub struct Engine {
    decks: [Deck; 2],
    preview: Deck,
    mixer: Mix,
    frame: u64,
    fade: u32,
    sampler: Sampler,
}

impl Engine {
    /// Construit les tables et lignes de retard hors rappel. Le mode
    /// diagnostic retire les rampes et emploie des niveaux de bus unitaires.
    pub fn new(rate: u32, live: bool) -> Self {
        let rate = if (1..=768_000).contains(&rate) {
            rate
        } else {
            48_000
        };
        let fade = if live { (rate / 200).max(1) } else { 0 };
        let mut preview = Deck::new(rate, fade);
        preview.initial_gain(0.5);
        Self {
            decks: std::array::from_fn(|_| Deck::new(rate, fade)),
            preview,
            mixer: Mix::new(rate, live),
            frame: 0,
            fade,
            sampler: Sampler::new(),
        }
    }

    /// Restitue le lecteur retiré ou le candidat refusé pour destruction
    /// hors rappel. Le contrôleur valide la source et la protection avant appel.
    #[must_use]
    pub fn load(&mut self, deck: usize, source: Source) -> Option<Source> {
        if deck > 2 || !deck::valid_source(&source) {
            return Some(source);
        }
        if deck == 2 {
            self.mixer.preview.set(0., self.fade);
            return self.preview.load(source);
        }
        let previous = self.decks[deck].load(source);
        self.decks[1 - deck].state.lock = false;
        self.update_cue(self.fade);
        previous
    }

    pub fn contributes(&self, deck: usize) -> bool {
        self.decks
            .get(deck)
            .is_some_and(|d| d.active() && self.mixer.routes(deck))
    }

    /// La préécoute garde sa propre tête, y compris si elle joue pendant
    /// l'ouverture du lecteur indépendant de la platine.
    pub fn preview_len(&self) -> usize {
        self.preview.source().map_or(0, |source| source.len)
    }

    pub fn transfer_blocker(&self, deck: usize) -> Option<&'static str> {
        let Some(target) = self.decks.get(deck) else {
            return Some("Platine cible inconnue");
        };
        if self.preview.source().is_none() {
            Some("Chargez un titre en préparation")
        } else if target.cue_held {
            Some("Relâchez CUE sur la platine cible")
        } else if self.contributes(deck) {
            Some("Platine cible en diffusion")
        } else if target.state.playing {
            Some("Arrêtez la platine cible avant le transfert")
        } else if self.decks.iter().any(Deck::following) {
            Some("Désactivez le suivi entre les platines")
        } else if target.state.loop_in.is_some() || target.state.loop_range.is_some() {
            Some("Désactivez la boucle sur la platine cible")
        } else if !target.idle() || target.state.peak != [0.; 2] {
            Some("Terminez le geste ou attendez la fin de l’effet sur la platine cible")
        } else {
            None
        }
    }

    /// Renvoie au contrôleur le lecteur retiré ou le candidat refusé avec
    /// son motif. Aucune opération faillible après l'échange. Contrairement
    /// au chargement ordinaire, les PFL et leurs rampes ne sont pas modifiés.
    #[must_use]
    pub fn transfer_if(
        &mut self,
        deck: usize,
        source: Source,
        frame: f64,
        claim: impl FnOnce() -> Result<(), &'static str>,
    ) -> (Option<Source>, Option<&'static str>) {
        let refused = if let Some(reason) = self.transfer_blocker(deck) {
            Some(reason)
        } else if !valid_source(&source) || !(0.0..source.len as f64).contains(&frame) {
            Some("Source ou position de transfert invalide")
        } else if self
            .preview
            .source()
            .is_none_or(|s| s.rate != source.rate || s.len != source.len)
        {
            Some("Durée ou fréquence de la préparation modifiée")
        } else if self.decks.iter().chain([&self.preview]).any(|d| {
            d.source()
                .is_some_and(|s| std::sync::Arc::ptr_eq(&s.pcm, &source.pcm))
        }) {
            Some("Le transfert exige un lecteur indépendant")
        } else if !ready_at(&source, frame) {
            Some("Données audio non disponibles au point choisi")
        } else {
            claim().err()
        };
        if refused.is_some() {
            return (Some(source), refused);
        }
        let target = &mut self.decks[deck];
        (target.load_at(source, frame, target.state.pfl), None)
    }

    /// Install before the engine enters the callback. Ownership of an old
    /// adapter, if any, ends on this setup thread.
    pub fn install_key_stream(&mut self, deck: usize, stream: Box<dyn KeyStream>) {
        if let Some(deck) = self.decks.get_mut(deck) {
            deck.key.install(stream, &mut deck.state);
        }
    }

    pub fn cue_held(&self, deck: usize) -> bool {
        self.decks.get(deck).is_some_and(|d| d.cue_held)
    }

    /// Opaque cursor revision. Continuous travel and tempo changes preserve
    /// it. Discrete transport edits revoke pending commands on this deck.
    pub fn motion(&self, deck: usize) -> Option<u64> {
        self.decks.get(deck).map(Deck::motion)
    }

    pub fn idle(&self) -> bool {
        self.decks.iter().all(Deck::idle) && self.preview.idle() && self.mixer.preview.now == 0.
    }

    /// Strict guard for applying a preparation to a stopped deck. A closed
    /// fader does not make an ongoing cue, scratch or insert tail disposable.
    pub fn deck_idle(&self, deck: usize) -> bool {
        self.decks.get(deck).is_some_and(Deck::idle)
    }

    pub fn hot_position(&self, deck: usize, slot: u8) -> Option<f64> {
        self.decks
            .get(deck)?
            .state
            .cues
            .get(slot as usize)
            .copied()
            .flatten()
    }

    pub fn next_boundary(&self, deck: usize) -> Result<Boundary, &'static str> {
        self.decks
            .get(deck)
            .ok_or("Référence inconnue")?
            .boundary(false)
    }

    /// The launch target is stationary. Look up the beat on the other
    /// transport and check its projected tempo, including changes of segment.
    pub fn next_launch(&self, deck: usize, bar: bool) -> Result<Boundary, &'static str> {
        let target = self.decks.get(deck).ok_or("Platine inconnue")?;
        let reference = &self.decks[1 - deck];
        if reference.cue_held {
            return Err("Relâcher CUE sur la référence");
        }
        let boundary = reference.boundary(bar)?;
        target.launch_ratio(reference.projected_clock(boundary))?;
        Ok(boundary)
    }

    /// Use the admitted crossing. One source step can cross the beat and
    /// wrap past OUT, so looking up the *next* beat here can lose a launch.
    pub fn launch_at(&mut self, deck: usize, boundary: Boundary) -> Result<(), &'static str> {
        if deck >= self.decks.len() {
            return Err("Platine inconnue");
        }
        let reference = &self.decks[1 - deck];
        if reference.cue_held || !reference.due(boundary)? {
            return Err("Frontière de départ non atteinte");
        }
        let clock = reference.projected_clock(boundary);
        self.decks[deck].launch(clock)
    }

    pub fn due(&self, deck: usize, target: Boundary) -> Result<bool, &'static str> {
        self.decks
            .get(deck)
            .ok_or("Référence inconnue")?
            .due(target)
    }

    pub fn estimate(&self, deck: usize, target: Boundary) -> Option<u64> {
        self.frame
            .checked_add(self.decks.get(deck)?.estimate(target))
    }

    fn preview_action(&mut self, action: Action) -> Result<(), &'static str> {
        use Action::*;
        match action {
            PreviewStop => self.preview.stop(),
            Play(true) | Hot(_) if !self.mixer.independent => {
                return Err("Paire casque indisponible");
            }
            Play(_)
            | Seek(_)
            | Loop(_)
            | LoopIn
            | LoopOut
            | Gain(_)
            | Hot(_)
            | Range { .. }
            | SetHot(_)
            | ClearHot(_) => {
                self.preview.apply(action, deck::Clock::default(), false)?;
            }
            _ => return Err("Commande indisponible en préparation"),
        }
        self.mixer
            .preview
            .set(if self.preview.state.playing { 1. } else { 0. }, self.fade);
        Ok(())
    }

    fn update_cue(&mut self, fade: u32) {
        self.mixer
            .select(self.decks.each_ref().map(|d| d.state.pfl), fade);
    }

    pub fn apply(&mut self, deck: usize, action: Action) -> Result<(), &'static str> {
        use Action::*;
        if deck == 2 {
            return self.preview_action(action);
        }
        if deck >= 2 {
            return Err("Platine inconnue");
        }
        match action {
            Cross(v) if (0.0..=1.0).contains(&v) => {
                self.mixer
                    .crossfade(v, self.mixer.sharp, self.mixer.cut_in, self.fade)
            }
            Curve(sharp) => {
                self.mixer
                    .crossfade(self.mixer.cross.target, sharp, self.mixer.cut_in, self.fade)
            }
            CutIn(v) if (0.0..=0.25).contains(&v) => {
                self.mixer
                    .crossfade(self.mixer.cross.target, self.mixer.sharp, v, self.fade)
            }
            Master(v) if (0.0..=1.0).contains(&v) => self.mixer.master.set(v, self.fade),
            Headphones(v) if (0.0..=1.0).contains(&v) => self.mixer.phones.set(v, self.fade),
            Blend(v) if (0.0..=1.0).contains(&v) => self.mixer.blend.set(v, self.fade),
            CutIn(_) | Cross(_) | Master(_) | Headphones(_) | Blend(_) => {
                return Err("Valeur hors plage");
            }
            Independent(on) => {
                self.mixer.independent = on;
                if !on {
                    self.preview.disconnect();
                    self.mixer.preview.set(0., 0);
                    for d in &mut self.decks {
                        d.state.pfl = false;
                    }
                    self.update_cue(0);
                }
            }
            Pfl(_) | TogglePfl => {
                let on = match action {
                    Pfl(on) => on,
                    _ => !self.decks[deck].state.pfl,
                };
                if on && !self.mixer.independent {
                    return Err("Paire casque indisponible");
                }
                self.decks[deck].state.pfl = on;
                self.update_cue(self.fade);
            }
            Stop => {
                for d in &mut self.decks {
                    d.stop();
                }
                self.preview.stop();
                self.mixer.preview.set(0., self.fade);
            }
            // Cancellation is owned by the scheduler. There is no deferred
            // playback in a bare Engine, so a late cancellation is a no-op.
            CancelLaunch => (),
            Launch { bar } => {
                let boundary = self.decks[1 - deck].boundary(bar)?;
                self.launch_at(deck, boundary)?;
            }
            Sync if self.decks.iter().any(|d| d.cue_held) => return Err("Relâcher CUE"),
            _ => {
                let reference = self.decks[1 - deck].clock();
                let audible = self.contributes(deck);
                self.decks[deck].apply(action, reference, audible)?;
            }
        }
        Ok(())
    }

    pub fn state(&self) -> State {
        State {
            decks: self.decks.each_ref().map(|d| d.state),
            preview: self.preview.state,
            frame: self.frame,
            cross: self.mixer.cross.target,
            sharp: self.mixer.sharp,
            cut_in: self.mixer.cut_in,
            blend: self.mixer.blend.target,
            master: self.mixer.master.target,
            headphones: self.mixer.phones.target,
            independent: self.mixer.independent,
            reduction: self.mixer.reduction(),
        }
    }

    /// Le pilote peut découper le quantum en plusieurs appels. Une copie
    /// des deux horloges est prise avant de calculer la première des deux
    /// voix, afin que le choix du maître ne crée pas une trame de décalage.
    pub fn process_block(&mut self, out: &mut [Frame]) {
        self.process_until(out, [None; 2]);
    }

    /// Écrit le préfixe précédant la première frontière demandée. La trame
    /// de franchissement est laissée au pilote pour appliquer les événements
    /// avant son calcul. Deux comparaisons au maximum par trame, quel que
    /// soit le nombre de commandes qui partagent le même temps.
    pub fn process_until(&mut self, out: &mut [Frame], targets: [Option<Boundary>; 2]) -> usize {
        let [a, b] = &mut self.decks;
        a.begin_block();
        b.begin_block();
        self.preview.begin_block();
        for (i, frame) in out.iter_mut().enumerate() {
            if targets[0].is_some_and(|t| a.due(t) != Ok(false))
                || targets[1].is_some_and(|t| b.due(t) != Ok(false))
            {
                return i;
            }
            let clock_a = a.clock();
            let clock_b = b.clock();
            let stereo = [
                a.render(&self.sampler, clock_b),
                b.render(&self.sampler, clock_a),
            ];
            let prep = if self.preview.state.playing || !self.preview.idle() {
                self.preview.render_preview(&self.sampler)
            } else {
                [0.; 2]
            };
            *frame = self
                .mixer
                .process(stereo, [a.fader.next(), b.fader.next()], prep);
            if !self.preview.state.playing && self.mixer.preview.target != 0. {
                self.mixer.preview.set(0., self.fade);
            }
            self.frame = self.frame.saturating_add(1);
        }
        out.len()
    }
}
