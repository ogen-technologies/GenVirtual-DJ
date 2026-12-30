//! Voice selection at the source cursor. The transport remains authoritative
//! during pre-roll, underflow and temporary direct-mode gestures.
use crate::{
    DeckState, Source, Stereo,
    dsp::{Ramp, Transition},
    sampler::Sampler,
};

/// Unit-speed source conversion for non-RT pitch workers. The deck's
/// varispeed path and the worker share the same polyphase kernel.
pub struct SourceReader(Sampler);

impl Default for SourceReader {
    fn default() -> Self {
        Self(Sampler::new())
    }
}

impl SourceReader {
    pub fn sample(&self, source: &Source, at: f64, step: f64) -> Option<Stereo> {
        if at.is_finite() && at >= 0. && step.is_finite() && step > 0. {
            self.0.sample(source, at, step)
        } else {
            None
        }
    }
}

/// One adapter per physical deck. Calls in the callback are bounded. The
/// adapter never waits for the worker and never releases the last PCM owner.
pub trait KeyStream: Send {
    fn readiness(&self) -> Result<(), &'static str>;
    fn prepare(
        &mut self,
        source: &Source,
        start: f64,
        speed: f64,
        range: Option<(f64, f64)>,
    ) -> bool;
    fn cancel(&mut self);
    /// Return the exact requested output offset and the contiguous reserve
    /// including that frame. During pause repeated offsets are legitimate.
    fn sample(&mut self, offset: u64) -> (Option<Stereo>, u32);
}

pub const KEY_RESERVE: u32 = 4096;
const UNAVAILABLE: &str = "Verrou tonal non installé";
const GESTURE: &str = "Direct · geste ou calage";
const OUTSIDE: &str = "Direct · vitesse hors ±25 %";
const WARMING: &str = "Préparation du verrou tonal";
const SHORT: &str = "Direct · réserve insuffisante";

pub(crate) struct Key {
    stream: Option<Box<dyn KeyStream>>,
    fade: u32,
    mix: Ramp,
    pos: f64,
    speed: f64,
    range: Option<(f64, f64)>,
    offset: u64,
    misses: u32,
    settling: u32,
    prepared: bool,
}

impl Key {
    pub(crate) fn new(fade: u32) -> Self {
        Self {
            stream: None,
            fade,
            mix: Ramp::new(0.),
            pos: 0.,
            speed: 0.,
            range: None,
            offset: 0,
            misses: 0,
            settling: 0,
            prepared: false,
        }
    }
    pub(crate) fn install(&mut self, stream: Box<dyn KeyStream>, state: &mut DeckState) {
        self.stream = Some(stream);
        self.health(state);
    }
    fn health(&self, state: &mut DeckState) {
        let ready = self
            .stream
            .as_ref()
            .map_or(Err(UNAVAILABLE), |s| s.readiness());
        state.key_ready = ready.is_ok();
        if let Err(reason) = ready {
            state.key_status = reason;
        } else if !state.key_lock {
            state.key_status = "Désactivé";
        }
    }
    pub(crate) fn request(
        &mut self,
        state: &mut DeckState,
        on: bool,
        input: &mut Transition,
    ) -> Result<(), &'static str> {
        self.health(state);
        if on && !state.key_ready {
            return Err(state.key_status);
        }
        if on && !(0.75..=1.25).contains(&state.speed) {
            return Err(OUTSIDE);
        }
        state.key_lock = on;
        if !on {
            self.cancel(state, input);
            self.health(state);
        } else if !self.prepared {
            state.key_status = WARMING;
        }
        Ok(())
    }
    pub(crate) fn cancel(&mut self, state: &mut DeckState, input: &mut Transition) {
        if self.prepared
            && let Some(s) = &mut self.stream
        {
            s.cancel();
        }
        if self.mix.now != 0. {
            input.begin(self.fade);
        }
        self.mix = Ramp::new(0.);
        self.prepared = false;
        self.offset = 0;
        self.misses = 0;
        self.settling = 0;
        state.key_active = false;
        state.key_buffer = 0;
    }
    pub(crate) fn begin(
        &mut self,
        state: &mut DeckState,
        input: &mut Transition,
        source: Option<&Source>,
        gesture: bool,
    ) {
        if self.stream.is_none() {
            return;
        }
        self.health(state);
        if !state.key_ready {
            self.cancel(state, input);
            state.key_lock = false;
            return;
        }
        if !state.key_lock {
            return;
        }
        let Some(source) = source else { return };
        let direct = if gesture {
            Some(GESTURE)
        } else if !(0.75..=1.25).contains(&state.speed) {
            Some(OUTSIDE)
        } else if state.pos >= source.len as f64 {
            Some("Fin du titre")
        } else if state.speed == 1. {
            Some("Actif · vitesse native")
        } else {
            None
        };
        if let Some(reason) = direct {
            self.cancel(state, input);
            state.key_status = reason;
            state.key_active = state.playing && !gesture && state.speed == 1.;
            return;
        }
        if self.settling > 0 && state.playing {
            // A phase correction may continuously vary the instantaneous
            // step. Require a short stable interval before creating a new
            // job instead of constructing a doomed R3 instance every block.
            state.key_status = GESTURE;
            return;
        }
        if self.prepared
            && (self.speed != state.speed
                || self.range != state.loop_range
                || self.pos != state.pos)
        {
            self.cancel(state, input);
        }
        let Some(stream) = &mut self.stream else {
            return;
        };
        if !self.prepared {
            self.pos = state.pos;
            self.speed = state.speed;
            self.range = state.loop_range;
            self.offset = 0;
            self.prepared = stream.prepare(source, self.pos, self.speed, self.range);
            state.key_status = WARMING;
        }
        if !state.playing && self.prepared {
            let (_, available) = stream.sample(self.offset);
            state.key_buffer = available;
            state.key_active = false;
            if available >= KEY_RESERVE {
                // There is no direct programme to crossfade from while
                // paused. Use the complete aligned attack at the first PLAY
                // sample, with the usual transport envelope applied later.
                self.mix = Ramp::new(1.);
                state.key_status = "Prêt · en pause";
            }
        } else if self.mix.target == 1. {
            state.key_status = "Actif";
        }
    }
    pub(crate) fn track(&mut self, state: &DeckState) {
        self.pos = state.pos;
    }
    pub(crate) fn render(
        &mut self,
        state: &mut DeckState,
        input: &mut Transition,
        direct: impl FnOnce() -> Option<Stereo>,
        stable: bool,
    ) -> Option<Stereo> {
        if !stable || (self.prepared && state.speed != self.speed) {
            if self.prepared {
                self.cancel(state, input);
                self.settling = self.fade;
            } else if self.settling > 0 {
                self.settling = self.fade;
            }
            state.key_active = false;
            state.key_status = if (0.75..=1.25).contains(&state.speed) {
                GESTURE
            } else {
                OUTSIDE
            };
            return direct();
        }
        self.settling = self.settling.saturating_sub(1);
        if !self.prepared {
            if state.speed != 1. {
                state.key_active = false;
            }
            return direct();
        }
        let Some(stream) = &mut self.stream else {
            return direct();
        };
        let (wet, available) = stream.sample(self.offset);
        self.offset = self.offset.saturating_add(1);
        state.key_buffer = available;
        let Some(wet) = wet.filter(|x| x.iter().all(|v| v.is_finite() && v.abs() <= 16.)) else {
            if self.mix.now != 0. {
                state.key_fallbacks = state.key_fallbacks.saturating_add(1);
                input.begin(self.fade);
                self.mix = Ramp::new(0.);
                state.key_status = SHORT;
            }
            state.key_active = false;
            self.misses += 1;
            if self.misses >= 4 * KEY_RESERVE {
                // A slow reader may never catch an old cursor. Relinquish
                // that request before retrying from the current position.
                self.cancel(state, input);
                state.key_status = SHORT;
            }
            return direct();
        };
        self.misses = 0;
        if self.mix.target == 0. && available >= KEY_RESERVE {
            self.mix.set(1., self.fade);
            state.key_status = "Actif";
        } else if self.mix.target != 0. && available <= self.fade + 1 {
            self.mix.set(0., self.fade);
            state.key_fallbacks = state.key_fallbacks.saturating_add(1);
            state.key_status = SHORT;
        }
        let mix = self.mix.next();
        state.key_active = mix != 0.;
        if mix == 0. {
            direct()
        } else if mix == 1. {
            Some(wet)
        } else {
            direct().map(|dry| std::array::from_fn(|i| dry[i] + mix * (wet[i] - dry[i])))
        }
    }
}
