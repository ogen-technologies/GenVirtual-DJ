use crate::{
    Action, BeatMap, DeckState, Source, Stereo,
    beat_map::Segment,
    dsp::{Channel, Ramp, Transition},
    sampler::{Sampler, ready},
};

pub(crate) type Result = std::result::Result<(), &'static str>;
const INVALID: &str = "Valeur hors plage";
const NOT_READY: &str = "Données audio non disponibles à cette position";
const NO_GRID: &str = "Grille ou platine de référence indisponible";

fn valid_speed(speed: f64) -> bool {
    (0.25..=4.0).contains(&speed)
}

fn valid_grid(bpm: f64, first: f64, len: usize) -> bool {
    (20.0..=400.0).contains(&bpm) && (0.0..len as f64).contains(&first)
}

/// Validation sans accès aux échantillons, utilisable juste avant l'adoption
/// d'un plan pour ne pas avancer sa génération en cas d'erreur.
pub fn valid_source(source: &Source) -> bool {
    (1..=768_000).contains(&source.rate)
        && (source.len as u64) < (1_u64 << 52)
        && valid_grid(source.bpm, source.first, source.len)
        && source
            .map
            .as_ref()
            .is_none_or(|m| m.fits(source.len, source.rate))
        && source
            .cues
            .iter()
            .flatten()
            .all(|f| (0.0..source.len as f64).contains(f))
}

#[derive(Clone, Copy)]
struct Cycle {
    start: f64,
    length: f64,
}

impl Cycle {
    fn pages(self) -> (usize, usize) {
        (
            self.start.floor() as usize,
            (self.start + self.length).ceil() as usize,
        )
    }

    fn wrap(self, pos: f64) -> f64 {
        let wrapped = self.start + (pos - self.start).rem_euclid(self.length);
        // Le dernier arrondi peut donner exactement la borne exclue.
        if wrapped >= self.start + self.length {
            self.start
        } else {
            wrapped
        }
    }
}

#[derive(Clone, Copy)]
struct Scratch {
    target: f64,
    step: f64,
    remaining: u32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Clock {
    beat: f64,
    bpm: f64,
    playing: bool,
    locked: bool,
}

/// Frontière ancrée à la trajectoire source, indépendante du quantum et du
/// tempo de lecture. Un saut, une pause ou un changement de boucle l'annule.
#[derive(Clone, Copy, Debug)]
pub struct Boundary {
    motion: u64,
    turn: u64,
    frame: f64,
}

impl Boundary {
    /// Position on the reference waveform, in fractional source frames.
    pub fn source_frame(self) -> f64 {
        self.frame
    }

    /// Compare only valid targets on the same reference trajectory.
    pub fn earlier(self, other: Self) -> Self {
        if (self.turn, self.frame) <= (other.turn, other.frame) {
            self
        } else {
            other
        }
    }
}

pub(crate) struct Deck {
    pub(crate) state: DeckState,
    pub(crate) key: crate::key::Key,
    pub(crate) fader: Ramp,
    pub(crate) cue_held: bool,
    source: Option<Source>,
    output_rate: u32,
    source_ratio: f64,
    period: f64,
    segment: Option<Segment>,
    previous: Option<f64>,
    motion: u64,
    turn: u64,
    fade: u32,
    channel: Channel,
    input: Transition,
    output: Transition,
    cycle: Option<Cycle>,
    nudge: Ramp,
    scratch: Option<Scratch>,
    ghost: f64,
    phase: bool,
    /// Source frames to compensate for a single Sync, never a feedback lock.
    sync_remaining: f64,
    broken: bool,
    compensation: f64,
}

impl Deck {
    pub(crate) fn initial_gain(&mut self, value: f32) {
        self.state.gain = value;
        self.channel.gain = Ramp::new(value);
    }

    pub(crate) fn new(rate: u32, fade: u32) -> Self {
        Self {
            state: DeckState {
                speed: 1.,
                gain: 1.,
                fader: 1.,
                eq: [1.; 3],
                key_status: "Verrou tonal non installé",
                ..DeckState::default()
            },
            key: crate::key::Key::new(fade),
            fader: Ramp::new(1.),
            cue_held: false,
            source: None,
            output_rate: rate,
            source_ratio: 1.,
            period: 1.,
            segment: None,
            previous: None,
            motion: 0,
            turn: 0,
            fade,
            channel: Channel::new(rate),
            input: Transition::new(),
            output: Transition::new(),
            cycle: None,
            nudge: Ramp::new(0.),
            scratch: None,
            ghost: 0.,
            phase: false,
            sync_remaining: 0.,
            broken: false,
            compensation: 0.,
        }
    }

    pub(crate) fn load(&mut self, source: Source) -> Option<Source> {
        self.load_at(source, 0., false)
    }

    pub(crate) fn load_at(&mut self, source: Source, frame: f64, pfl: bool) -> Option<Source> {
        self.stop();
        self.source_ratio = source.rate as f64 / self.output_rate as f64;
        self.state.pos = frame;
        self.state.speed = 1.;
        self.state.cue = frame;
        self.state.cues = source.cues;
        self.state.peak = [0.; 2];
        self.state.underruns = 0;
        self.state.key_fallbacks = 0;
        self.state.pfl = pfl;
        self.compensation = 0.;
        self.segment = None;
        self.turn = 0;
        self.grid(source.bpm, source.first, source.rate);
        let old = self.source.replace(source);
        self.refresh_grid();
        old
    }

    pub(crate) fn source(&self) -> Option<&Source> {
        self.source.as_ref()
    }

    pub(crate) fn following(&self) -> bool {
        self.state.lock || self.phase
    }

    fn map(&self) -> Option<&BeatMap> {
        self.source.as_ref()?.map.as_deref()
    }

    fn beat_at(&self, pos: f64) -> Option<f64> {
        match self.map() {
            Some(map) => map.beat_at(pos),
            None => Some((pos - self.state.first) / self.period),
        }
    }

    fn frame_at(&self, beat: f64) -> Option<f64> {
        match self.map() {
            Some(map) => map.frame_at(beat),
            None => Some(self.state.first + beat * self.period),
        }
    }

    /// Conserver le segment courant. Une recherche binaire est nécessaire
    /// au changement de segment, jamais de balayage des ancres dans le DSP.
    fn refresh_grid(&mut self) {
        let pos = self.state.pos;
        if let Some(map) = self.map() {
            if self.segment.is_none_or(|s| !s.contains(pos)) {
                self.segment = map.segment(pos);
                if let Some(s) = self.segment {
                    self.period = s.period;
                    self.state.bpm = s.bpm;
                    self.channel.fx.tempo(s.bpm * self.state.speed, self.fade);
                } else {
                    self.phase = false;
                    self.sync_remaining = 0.;
                    self.state.lock = false;
                }
            }
            self.state.beat = self.segment.map(|s| s.beat(pos));
        } else {
            self.state.beat = Some((pos - self.state.first) / self.period);
        }
    }

    fn interrupt(&mut self) {
        self.previous = None;
        self.sync_remaining = 0.;
        self.motion = self.motion.wrapping_add(1);
    }

    pub(crate) fn motion(&self) -> u64 {
        self.motion
    }

    pub(crate) fn boundary(&self, bar: bool) -> std::result::Result<Boundary, &'static str> {
        if !self.state.playing || self.scratch.is_some() {
            return Err("Référence arrêtée ou manipulée");
        }
        let beat = self.state.beat.ok_or(NO_GRID)?;
        let pos = self.state.pos;
        let mut turn = self.turn;
        let stride = if bar { 4. } else { 1. };
        let current = ((beat + 1e-10) / stride).floor() * stride;
        // Une frontière dans ]position précédente, position courante] est
        // encore admissible. L'ancienne vitesse reste celle du vrai parcours.
        let just_crossed = self.frame_at(current).is_some_and(|at| {
            (at - pos).abs() <= 1e-8 || (at < pos && self.previous.is_some_and(|p| p + 1e-8 < at))
        });
        let candidate = if just_crossed {
            Some(pos)
        } else {
            self.frame_at(current + stride)
        };
        let frame = if let Some(region) = self.cycle
            && candidate.is_none_or(|f| f >= region.start + region.length)
        {
            // OUT is exclusive. A bounded map may end exactly at OUT, so
            // the next eligible beat can exist only on the following turn.
            self.beat_at(region.start + region.length).ok_or(NO_GRID)?;
            let start = self.beat_at(region.start).ok_or(NO_GRID)?;
            let first = ((start - 1e-10) / stride).ceil() * stride;
            turn = turn.saturating_add(1);
            self.frame_at(first)
                .filter(|f| *f < region.start + region.length && *f >= region.start - 1e-8)
                .ok_or(if bar {
                    "Aucun début de mesure dans cette boucle"
                } else {
                    "Aucun temps dans cette boucle"
                })?
        } else {
            candidate.ok_or(NO_GRID)?
        };
        if self.source.as_ref().is_none_or(|s| frame >= s.len as f64) && self.cycle.is_none() {
            return Err(if bar {
                "Aucun début de mesure avant la fin du titre"
            } else {
                "Aucun temps avant la fin du titre"
            });
        }
        Ok(Boundary {
            motion: self.motion,
            turn,
            frame,
        })
    }

    pub(crate) fn due(&self, b: Boundary) -> std::result::Result<bool, &'static str> {
        if self.motion != b.motion || !self.state.playing || self.scratch.is_some() {
            return Err("Trajectoire de référence modifiée");
        }
        if self.turn > b.turn || (self.turn == b.turn && self.state.pos + 1e-8 >= b.frame) {
            return Ok(true);
        }
        if self.state.beat.is_none() {
            return Err(NO_GRID);
        }
        Ok(false)
    }

    /// Indication de l'interface uniquement. L'exécution suit le passage
    /// réel de la tête, y compris si un nudge change à chaque échantillon.
    pub(crate) fn estimate(&self, b: Boundary) -> u64 {
        let wrap = if b.turn > self.turn {
            self.cycle.map_or(0., |c| c.length)
        } else {
            0.
        };
        let distance = b.frame + wrap - self.state.pos;
        let step = self.source_ratio * self.state.speed * (1. + self.nudge.now as f64);
        (distance / step - 1e-8).ceil().max(0.) as u64
    }

    fn grid(&mut self, bpm: f64, first: f64, rate: u32) {
        self.state.bpm = (bpm * 1000.).round() / 1000.;
        self.state.first = first;
        self.period = rate as f64 * 60. / self.state.bpm;
        self.channel
            .fx
            .tempo(self.state.bpm * self.state.speed, self.fade);
    }

    fn speed(&mut self, ratio: f64) {
        self.sync_remaining = 0.;
        self.state.speed = ratio;
        self.channel.fx.tempo(self.state.bpm * ratio, self.fade);
    }

    fn revise_grid(&mut self, bpm: f64, first: f64, rate: u32, len: usize) {
        if self.state.bpm == (bpm * 1000.).round() / 1000. && self.state.first == first {
            return;
        }
        self.grid(bpm, first, rate);
        self.refresh_grid();
        self.interrupt();
        self.phase = false;
        self.state.lock = false;
        if let Some(region) = &mut self.cycle {
            if self.state.loop_in.is_some() {
                // IN et OUT sont des trames choisies à la main. Seul leur
                // affichage en temps change quand l'analyse est corrigée.
                self.state.loop_beats = region.length / self.period;
                return;
            }
            let length = self.period * self.state.loop_beats;
            let end = region.start + length;
            let candidate = Cycle {
                start: region.start,
                length,
            };
            if length >= 1.
                && end <= len as f64
                && self.state.pos < end
                && self
                    .source
                    .as_ref()
                    .is_some_and(|s| s.pcm.reserve_loop(Some(candidate.pages())))
            {
                region.length = length;
                self.state.loop_range = Some((region.start, end));
            } else {
                self.exit_loop();
            }
        }
    }

    pub(crate) fn clock(&self) -> Clock {
        Clock {
            beat: self.state.beat.unwrap_or(0.),
            bpm: if self.state.beat.is_some() && self.scratch.is_none() {
                self.state.bpm * self.state.speed
            } else {
                0.
            },
            playing: self.state.playing && self.scratch.is_none(),
            locked: self.state.lock,
        }
    }

    pub(crate) fn projected_clock(&self, boundary: Boundary) -> Clock {
        let mut clock = self.clock();
        if let Some(map) = self.map() {
            clock.bpm = map.bpm_at(boundary.frame).unwrap_or_default() * self.state.speed;
        }
        clock
    }

    pub(crate) fn idle(&self) -> bool {
        !(self.state.playing
            || self.cue_held
            || self.scratch.is_some()
            || self.nudge.target != 0.
            || self.nudge.now != 0.
            || self.channel.fx.audible()
            || self.input.active()
            || self.output.active())
    }

    pub(crate) fn render_preview(&mut self, sampler: &Sampler) -> Stereo {
        let output = self.render(sampler, Clock::default());
        if self.broken {
            // La perte d'une page de préparation rend immédiatement la
            // sélection à la branche PFL. Aucune reprise en arrière-plan.
            self.stop();
        }
        output
    }

    pub(crate) fn disconnect(&mut self) {
        self.stop();
        self.output = Transition::new();
    }

    pub(crate) fn active(&self) -> bool {
        (self.fader.now > 0. || self.fader.target > 0.)
            && (self.channel.fx.audible()
                || self.input.active()
                || self.output.active()
                || ((self.state.playing || self.scratch.is_some())
                    && (self.channel.gain.now > 0. || self.channel.gain.target > 0.)))
    }

    pub(crate) fn stop(&mut self) {
        self.key.cancel(&mut self.state, &mut self.input);
        self.state.key_lock = false;
        self.interrupt();
        self.state.playing = false;
        self.state.slip = false;
        self.state.lock = false;
        self.cue_held = false;
        self.phase = false;
        self.broken = false;
        self.nudge = Ramp::new(0.);
        self.scratch = None;
        self.exit_loop();
        self.channel.reset();
        self.input = Transition::new();
        self.output.begin(self.fade);
    }

    fn exit_loop(&mut self) {
        if self.cycle.is_some() || self.state.loop_in.is_some() {
            self.interrupt();
        }
        if self.cycle.is_some()
            && let Some(s) = &self.source
        {
            s.pcm.reserve_loop(None);
        }
        self.cycle = None;
        self.state.loop_beats = 0.;
        self.state.loop_in = None;
        self.state.loop_range = None;
    }

    fn relocate(&mut self, pos: f64) {
        self.interrupt();
        self.state.pos = pos;
        self.refresh_grid();
        self.compensation = 0.;
        self.input.begin(self.fade);
    }

    /// Les commandes rejetées ne changent jamais la tête. Le lecteur peut
    /// néanmoins amorcer les pages manquantes grâce au hint de ready().
    fn seek(&mut self, pos: f64, len: usize) -> Result {
        if !(0.0..=len as f64).contains(&pos) {
            return Err(INVALID);
        }
        if pos < len as f64 && !self.source.as_ref().is_some_and(|s| ready(s, pos)) {
            return Err(NOT_READY);
        }
        self.scratch = None;
        self.exit_loop();
        self.phase = false;
        self.relocate(pos);
        if pos == len as f64 {
            self.state.playing = false;
        }
        Ok(())
    }

    fn set_loop(&mut self, beats: f64, len: usize) -> Result {
        if beats == 0. {
            self.exit_loop();
            return Ok(());
        }
        if !(1. / 64. ..=256.).contains(&beats) {
            return Err(INVALID);
        }
        let start = self.cycle.map_or(self.state.pos, |region| region.start);
        let length = if self.map().is_some() {
            self.frame_at(self.beat_at(start).ok_or(NO_GRID)? + beats)
                .ok_or(NO_GRID)?
                - start
        } else {
            beats * self.period
        };
        let manual = self.cycle.is_some() && self.state.loop_in.is_some();
        self.adopt_loop(Cycle { start, length }, beats, manual, false, len)
    }

    fn loop_in(&mut self, len: usize) -> Result {
        let start = self.state.pos;
        if start + 1. > len as f64 {
            return Err("Point IN en fin de titre");
        }
        if !self.source.as_ref().is_some_and(|s| ready(s, start)) {
            return Err(NOT_READY);
        }
        self.exit_loop();
        self.interrupt();
        self.state.loop_in = Some(start);
        Ok(())
    }

    fn loop_out(&mut self, len: usize) -> Result {
        let start = self
            .state
            .loop_in
            .filter(|_| self.cycle.is_none())
            .ok_or("Placer un point IN avant OUT")?;
        self.range(start, self.state.pos, len, true)
    }

    fn range(&mut self, start: f64, end: f64, len: usize, recall: bool) -> Result {
        if !(0.0..len as f64).contains(&start) || !(0.0..=len as f64).contains(&end) {
            return Err(INVALID);
        }
        let length = end - start;
        if length < 1. {
            return Err("OUT doit suivre IN d’au moins une trame");
        }
        let beats = self
            .map()
            .and_then(|m| Some(m.beat_at(end)? - m.beat_at(start)?))
            .unwrap_or(length / self.period);
        if beats > 256. {
            return Err("Boucle manuelle limitée à 256 temps");
        }
        self.adopt_loop(Cycle { start, length }, beats, true, recall, len)
    }

    fn adopt_loop(
        &mut self,
        region: Cycle,
        beats: f64,
        manual: bool,
        recall: bool,
        len: usize,
    ) -> Result {
        let Cycle { start, length } = region;
        let end = start + length;
        if length < 1. || end > len as f64 || end <= start {
            return Err("Boucle hors du titre");
        }
        let pos = if recall {
            start
        } else if self.state.pos >= end {
            region.wrap(self.state.pos)
        } else {
            self.state.pos
        };
        let Some(s) = &self.source else {
            return Err(NOT_READY);
        };
        if !s.pcm.reserve_loop(Some(region.pages())) {
            return Err(NOT_READY);
        }
        if !ready(s, (end - 1.).max(start)) || !ready(s, start) || !ready(s, pos) {
            s.pcm.reserve_loop(self.cycle.map(Cycle::pages));
            s.pcm.hint((self.state.pos as usize).min(s.len - 1));
            return Err(NOT_READY);
        }
        self.interrupt();
        if pos != self.state.pos {
            self.relocate(pos);
        }
        self.state.loop_beats = beats;
        self.state.loop_in = manual.then_some(start);
        self.state.loop_range = Some((start, end));
        self.cycle = Some(region);
        Ok(())
    }

    fn cue(&mut self, pressed: bool) {
        if pressed {
            if self.cue_held {
                return;
            }
            self.interrupt();
            if self.state.playing {
                self.state.playing = false;
                self.exit_loop();
                self.relocate(self.state.cue);
            } else if (self.state.pos - self.state.cue).abs() > 1e-8 {
                self.state.cue = self.state.pos;
            } else {
                self.cue_held = true;
                self.state.playing = true;
                self.input.begin(self.fade);
            }
        } else if self.cue_held {
            self.cue_held = false;
            self.state.playing = false;
            self.relocate(self.state.cue);
        }
    }

    fn scratch(&mut self, target: f64, len: usize) -> Result {
        if target == -1. {
            if self.scratch.take().is_some() {
                self.interrupt();
                self.input.begin(self.fade);
            }
            return Ok(());
        }
        if !(0.0..len as f64).contains(&target) {
            return Err(INVALID);
        }
        if !self.source.as_ref().is_some_and(|s| ready(s, target)) {
            return Err(NOT_READY);
        }
        self.exit_loop();
        self.state.lock = false;
        self.phase = false;
        // À la prise du disque, une grande distance est une recherche.
        // Les mouvements suivants traversent les trames dans le sens du geste.
        let delta = target - self.state.pos;
        if self.state.pos >= len as f64
            || delta.abs() > self.source_ratio * self.output_rate as f64 * 0.25
        {
            self.relocate(target);
        }
        let travel = (self.output_rate / 60).max(1) as f64;
        let limit = self.source_ratio * 6.;
        let step = ((target - self.state.pos) / travel).clamp(-limit, limit);
        if self.scratch.is_none() || self.scratch.is_some_and(|s| s.step == 0.) {
            self.input.begin(self.fade);
        }
        self.scratch = Some(Scratch {
            target,
            step,
            remaining: (self.output_rate / 10).max(1),
        });
        Ok(())
    }

    fn align(&mut self, reference: Clock, audible: bool, len: usize) -> Result {
        if reference.bpm == 0. || self.state.beat.is_none() {
            return Err(NO_GRID);
        }
        if self.state.playing && audible {
            self.sync_remaining = 0.;
            self.phase = true;
            return Ok(());
        }
        let target = self.phase_position(reference, len)?;
        self.relocate(target);
        self.phase = false;
        Ok(())
    }

    fn phase_position(
        &self,
        reference: Clock,
        len: usize,
    ) -> std::result::Result<f64, &'static str> {
        let current = self.clock().beat;
        let delta = reference.beat - current;
        let beat = current + (delta - delta.round());
        let mut target = self.frame_at(beat).ok_or(NO_GRID)?;
        if let Some(region) = self.cycle {
            target = region.wrap(target);
        } else if target < 0. {
            target = self.frame_at(beat + 1.).ok_or(NO_GRID)?;
        } else if target >= len as f64 {
            target = self.frame_at(beat - 1.).ok_or(NO_GRID)?;
        }
        if !(0.0..len as f64).contains(&target) {
            return Err(NO_GRID);
        }
        if !self.source.as_ref().is_some_and(|s| ready(s, target)) {
            return Err(NOT_READY);
        }
        Ok(target)
    }

    fn sync_ratio(
        &self,
        reference: Clock,
        position: f64,
    ) -> std::result::Result<f64, &'static str> {
        if self.scratch.is_some() || self.nudge.target != 0. || self.nudge.now != 0. {
            return Err("Relâcher le geste sur la platine cible");
        }
        if reference.bpm == 0. || reference.locked || self.state.beat.is_none() {
            return Err(NO_GRID);
        }
        let bpm = match self.map() {
            Some(map) => map.bpm_at(position).ok_or(NO_GRID)?,
            None => self.state.bpm,
        };
        let ratio = reference.bpm / bpm;
        valid_speed(ratio)
            .then_some(ratio)
            .ok_or("Tempo hors plage, essayer ×2 ou ÷2")
    }

    fn sync(&mut self, reference: Clock, audible: bool, len: usize) -> Result {
        let align = self.state.playing && reference.playing;
        let target = if align && !audible {
            Some(self.phase_position(reference, len)?)
        } else {
            None
        };
        // A muted phase jump can cross a tempo anchor. Validate the tempo
        // at the destination before altering either the cursor or the lock.
        let ratio = self.sync_ratio(reference, target.unwrap_or(self.state.pos))?;
        if let Some(pos) = target {
            self.relocate(pos);
        }
        self.speed(ratio);
        self.state.lock = false;
        self.phase = false;
        if align && audible {
            let delta = reference.beat - self.clock().beat;
            self.sync_remaining = (delta - delta.round()) * self.period;
        }
        Ok(())
    }

    /// Validate both on admission and at the actual crossing. The cursor,
    /// current loop, speed, and lock all survive a refusal unchanged.
    pub(crate) fn launch_ratio(&self, reference: Clock) -> std::result::Result<f64, &'static str> {
        if !reference.playing {
            return Err("Référence arrêtée ou manipulée");
        }
        if self.state.playing || self.cue_held {
            return Err("Arrêter la platine cible avant le départ");
        }
        let source = self.source.as_ref().ok_or("Aucun titre chargé")?;
        if self.state.pos >= source.len as f64 {
            return Err("Départ impossible en fin de titre");
        }
        let ratio = self.sync_ratio(reference, self.state.pos)?;
        if !ready(source, self.state.pos) {
            return Err(NOT_READY);
        }
        Ok(ratio)
    }

    pub(crate) fn launch(&mut self, reference: Clock) -> Result {
        let ratio = self.launch_ratio(reference)?;
        self.interrupt();
        self.speed(ratio);
        self.phase = false;
        self.state.lock = false;
        self.state.playing = true;
        self.input.begin(self.fade);
        Ok(())
    }

    fn mixer(&mut self, action: Action) -> Result {
        let action = match action {
            Action::SelectFx(mode) => Action::Fx(
                mode,
                if self.state.wet == 0. {
                    0.25
                } else {
                    self.state.wet
                },
            ),
            Action::Wet(wet) => Action::Fx(self.state.fx, wet),
            other => other,
        };
        match action {
            Action::Gain(v) if (0.0..=2.0).contains(&v) => {
                self.state.gain = v;
                self.channel.gain.set(v, self.fade);
            }
            Action::Fader(v) if (0.0..=1.0).contains(&v) => {
                self.state.fader = v;
                self.fader.set(v, self.fade);
            }
            Action::Eq(band, v) if band < 3 && (0.0..=2.0).contains(&v) => {
                self.state.eq[band as usize] = v;
                self.channel.eq[band as usize].set(v, self.fade);
            }
            Action::Filter(v) if (-1.0..=1.0).contains(&v) => {
                self.state.filter = v;
                self.channel.filter(v, self.fade);
            }
            Action::Fx(mode, wet) if mode < 5 && (0.0..=1.0).contains(&wet) => {
                if mode != self.state.fx {
                    self.channel.fx.clear();
                    self.output.begin(self.fade);
                }
                self.state.fx = mode;
                self.state.wet = wet;
                self.channel.wet.set(wet, self.fade);
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }

    pub(crate) fn apply(&mut self, action: Action, reference: Clock, audible: bool) -> Result {
        use Action::*;
        if matches!(
            action,
            Gain(_) | Fader(_) | Eq(..) | Filter(_) | Fx(..) | SelectFx(_) | Wet(_)
        ) {
            return self.mixer(action);
        }
        let Some(source) = &self.source else {
            return Err("Aucun titre chargé");
        };
        let len = source.len;
        match action {
            KeyLock(on) => self.key.request(&mut self.state, on, &mut self.input)?,
            Play(on) => {
                if on {
                    let pos = if self.state.pos >= len as f64 {
                        0.
                    } else {
                        self.state.pos
                    };
                    if !ready(source, pos) {
                        return Err(NOT_READY);
                    }
                    if pos == 0. {
                        self.relocate(0.);
                    }
                }
                if on != self.state.playing {
                    self.interrupt();
                    self.input.begin(self.fade);
                } else if !on || self.cue_held || self.scratch.is_some() {
                    // A second pause also revokes a pending launch.
                    self.interrupt();
                }
                self.state.playing = on;
                self.cue_held = false;
                self.scratch = None;
            }
            Cue(pressed) => {
                if pressed
                    && !self.state.playing
                    && !self.cue_held
                    && (!ready(source, self.state.pos) || self.state.pos >= len as f64)
                {
                    return Err(NOT_READY);
                }
                self.cue(pressed);
            }
            Seek(pos) => {
                // À l'arrêt, permettre le placement précis de OUT par recherche.
                let pending = self.state.loop_in.filter(|_| self.cycle.is_none());
                self.seek(pos, len)?;
                self.state.loop_in = pending;
            }
            LoopIn | LoopOut | Loop(_) | Range { .. }
                if action != Loop(0.) && (self.scratch.is_some() || self.cue_held) =>
            {
                return Err("Relâcher le geste avant de boucler");
            }
            LoopIn => self.loop_in(len)?,
            LoopOut => self.loop_out(len)?,
            Loop(beats) => self.set_loop(beats, len)?,
            Range { start, end } => self.range(start, end, len, true)?,
            RestoreRange { start, end, manual } if !self.state.playing => {
                self.range(start, end, len, false)?;
                self.state.loop_in = manual.then_some(start);
            }
            Hot(i) if i < 8 => {
                let pos = self.state.cues[i as usize].ok_or("Repère vide")?;
                self.seek(pos, len)?;
                self.cue_held = false;
                self.state.playing = true;
            }
            SetHot(i) if i < 8 && self.state.pos < len as f64 => {
                self.state.cues[i as usize] = Some(self.state.pos);
            }
            ClearHot(i) if i < 8 => self.state.cues[i as usize] = None,
            Jump(beats) if (-4096.0..=4096.0).contains(&beats) => {
                let target = if self.map().is_some() {
                    self.frame_at(self.state.beat.ok_or(NO_GRID)? + beats)
                        .ok_or(NO_GRID)?
                } else {
                    self.state.pos + self.period * beats
                };
                self.seek(target.clamp(0., len as f64), len)?;
            }
            Slip(on) if on != self.state.slip => {
                if on {
                    self.ghost = self.state.pos;
                    self.interrupt();
                } else {
                    self.seek(self.ghost, len)?;
                }
                self.state.slip = on;
            }
            Slip(_) => (),
            Speed(ratio) if valid_speed(ratio) => {
                self.state.lock = false;
                self.phase = false;
                self.speed(ratio);
            }
            Nudge(value) if (-0.5..=0.5).contains(&value) => {
                self.sync_remaining = 0.;
                self.nudge.set(
                    value as f32,
                    if value == 0. {
                        self.fade * 8
                    } else {
                        self.fade
                    },
                );
            }
            Scratch(pos) => {
                self.scratch(pos, len)?;
                if pos >= 0. {
                    self.interrupt();
                }
            }
            Grid { .. } | Recall { .. } if source.map.is_some() => {
                return Err("Recharger la version de grille ancrée");
            }
            Grid { bpm, first } if valid_grid(bpm, first, len) => {
                self.revise_grid(bpm, first, source.rate, len);
            }
            Recall { bpm, first, cues }
                if valid_grid(bpm, first, len)
                    && cues.iter().flatten().all(|f| (0.0..len as f64).contains(f)) =>
            {
                self.revise_grid(bpm, first, source.rate, len);
                self.state.cues = cues;
            }
            Sync => self.sync(reference, audible, len)?,
            Tempo | Lock(true) => {
                let ratio = reference.bpm / self.state.bpm;
                if reference.bpm == 0. || reference.locked || self.state.beat.is_none() {
                    return Err(NO_GRID);
                }
                if !valid_speed(ratio) {
                    return Err("Tempo hors plage, essayer ×2 ou ÷2");
                }
                if matches!(action, Lock(true)) {
                    if self.scratch.is_some() {
                        return Err("Relâcher le disque avant le verrouillage");
                    }
                    self.align(reference, audible, len)?;
                    self.state.lock = true;
                }
                self.speed(ratio);
            }
            Lock(false) => {
                self.state.lock = false;
                self.phase = false;
                self.sync_remaining = 0.;
            }
            Phase => self.align(reference, audible, len)?,
            _ => return Err(INVALID),
        }
        Ok(())
    }

    fn step(&mut self, reference: Clock) -> f64 {
        let nudge = self.nudge.next() as f64;
        if self.state.lock {
            let ratio = reference.bpm / self.state.bpm;
            if !valid_speed(ratio) {
                self.state.lock = false;
                self.phase = false;
            } else if self.state.speed != ratio {
                self.speed(ratio);
            }
        }
        let step = self.source_ratio * self.state.speed;
        if self.sync_remaining != 0. && self.state.playing {
            // A finite, one-shot correction, bounded like the phase lock.
            // Subsequent changes to the other deck do not pull this deck.
            let limit = step * 0.06;
            let offset = self.sync_remaining;
            let correction = if offset.abs() <= limit {
                offset
            } else {
                (offset / (self.output_rate as f64 * 0.08)).clamp(-limit, limit)
            };
            self.sync_remaining -= correction;
            return step + correction;
        }
        if (self.state.lock || self.phase)
            && self.state.playing
            && reference.playing
            && reference.bpm > 0.
            && self.state.beat.is_some()
            && nudge == 0.
        {
            let delta = reference.beat - self.clock().beat;
            let error = (delta - delta.round()) * self.period;
            if error.abs() <= 0.5 * step {
                self.phase = false;
            } else {
                // Rattrapage en douceur sur la voie audible, ±6 % au maximum.
                let correction = error / (self.output_rate as f64 * 0.08);
                return step + correction.clamp(-step * 0.06, step * 0.06);
            }
        }
        step * (1. + nudge)
    }

    pub(crate) fn begin_block(&mut self) {
        self.state.peak = [0.; 2];
        self.key.begin(
            &mut self.state,
            &mut self.input,
            self.source.as_ref(),
            self.scratch.is_some() || self.nudge.now != 0. || self.nudge.target != 0.,
        );
        if let Some(source) = &self.source
            && (self.state.playing || self.scratch.is_some())
        {
            source
                .pcm
                .hint((self.state.pos as usize).min(source.len - 1));
        }
    }

    fn advance(&mut self, step: f64, len: f64) {
        if self.state.slip && self.state.playing {
            self.ghost = (self.ghost + self.state.speed * self.source_ratio).min(len);
        }
        if let Some(scratch) = &mut self.scratch {
            let distance = scratch.target - self.state.pos;
            if distance.abs() <= scratch.step.abs() {
                self.state.pos = scratch.target;
                if scratch.step != 0. {
                    self.input.begin(self.fade);
                }
                scratch.step = 0.;
            } else {
                self.state.pos += scratch.step;
            }
            scratch.remaining -= 1;
            if scratch.remaining == 0 {
                self.scratch = None;
                self.interrupt();
                self.input.begin(self.fade);
            }
            self.compensation = 0.;
        } else if self.state.playing {
            self.previous = Some(self.state.pos);
            // Somme compensée, y compris au-delà de plusieurs milliers de tours.
            let delta = step - self.compensation;
            let next = self.state.pos + delta;
            self.compensation = (next - self.state.pos) - delta;
            self.state.pos = next;
            if let Some(cycle) = self.cycle {
                if next >= cycle.start + cycle.length {
                    self.turn = self.turn.saturating_add(1);
                    self.previous = Some(cycle.start - 1e-7);
                    self.state.pos = cycle.wrap(next);
                    // Une boucle très courte doit atteindre le signal courant
                    // avant de commencer le fondu du tour suivant.
                    let quarter = (cycle.length / (4. * step)) as u32;
                    self.input.begin(self.fade.min(quarter));
                }
            } else if next >= len {
                self.state.pos = len;
                self.state.playing = false;
                self.interrupt();
                self.input.begin(self.fade);
            }
        }
        self.refresh_grid();
    }

    pub(crate) fn render(&mut self, sampler: &Sampler, reference: Clock) -> Stereo {
        let step = self.step(reference);
        let reading = self.scratch.map_or(self.state.playing, |s| s.step != 0.);
        let Some(source) = &self.source else {
            return self.output.next([0.; 2]);
        };
        let len = source.len as f64;
        // A fully pre-rendered frame needs no second 16-tap source read.
        // Keep the live cursor and block hint current for immediate fallback.
        let pos = self.state.pos;
        let read_step = self.scratch.map_or(step, |s| s.step);
        let direct = || sampler.sample(source, pos, read_step);
        let input = if !reading {
            Some([0.; 2])
        } else if self.state.key_lock {
            let stable = self.scratch.is_none() && step == self.source_ratio * self.state.speed;
            self.key
                .render(&mut self.state, &mut self.input, direct, stable)
        } else {
            direct()
        };
        if input.is_none() != self.broken {
            self.broken = input.is_none();
            if self.broken {
                self.state.underruns = self.state.underruns.saturating_add(1);
            }
            self.input.begin(self.fade);
        }
        let x = self.input.next(input.unwrap_or([0.; 2]));
        let stereo = self.output.next(self.channel.next(x, self.state.fx));
        for (peak, sample) in self.state.peak.iter_mut().zip(stereo) {
            *peak = peak.max(sample.abs());
        }
        self.advance(step, len);
        if self.state.key_lock {
            self.key.track(&self.state);
        }
        stereo
    }
}
