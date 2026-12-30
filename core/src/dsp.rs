use crate::Stereo;

#[derive(Clone, Copy)]
pub(crate) struct Ramp {
    pub(crate) now: f32,
    pub(crate) target: f32,
    step: f32,
    left: u32,
}

impl Ramp {
    pub(crate) const fn new(value: f32) -> Self {
        Self {
            now: value,
            target: value,
            step: 0.0,
            left: 0,
        }
    }

    pub(crate) fn set(&mut self, value: f32, frames: u32) {
        if frames == 0 {
            *self = Self::new(value);
        } else if self.target != value {
            self.step = (value - self.now) / frames as f32;
            self.left = frames;
            self.target = value;
        }
    }

    pub(crate) fn next(&mut self) -> f32 {
        if self.left != 0 {
            self.left -= 1;
            self.now = if self.left == 0 {
                self.target
            } else {
                self.now + self.step
            };
        }
        self.now
    }
}

/// Fondu court depuis la dernière valeur émise. La position reste figée
/// pendant une pause, même quand les échantillons de sortie décroissent.
pub(crate) struct Transition {
    last: Stereo,
    from: Stereo,
    amount: Ramp,
}

impl Transition {
    pub(crate) const fn new() -> Self {
        Self {
            last: [0.; 2],
            from: [0.; 2],
            amount: Ramp::new(1.),
        }
    }

    pub(crate) fn begin(&mut self, frames: u32) {
        self.from = self.last;
        self.amount = Ramp::new(0.);
        self.amount.set(1., frames);
    }

    pub(crate) fn active(&self) -> bool {
        self.amount.left != 0 && self.from != [0.; 2]
    }

    pub(crate) fn next(&mut self, input: Stereo) -> Stereo {
        let w = self.amount.next();
        self.last = if w == 1. {
            input
        } else {
            std::array::from_fn(|i| self.from[i] * (1. - w) + input[i] * w)
        };
        self.last
    }
}

/// Deux sections en cascade. La séparation complémentaire est faite
/// par différence, donc les trois bandes à l'unité donnent exactement x.
#[derive(Default)]
struct LowPass {
    a: Stereo,
    b: Stereo,
}

impl LowPass {
    fn next(&mut self, x: Stereo, k: f32) -> Stereo {
        for (i, v) in x.into_iter().enumerate() {
            self.a[i] = flush(self.a[i] + k * (v - self.a[i]));
            self.b[i] = flush(self.b[i] + k * (self.a[i] - self.b[i]));
        }
        self.b
    }
}

fn flush(value: f32) -> f32 {
    if value.abs() < 1e-20 { 0.0 } else { value }
}

fn coefficient(rate: f32, hz: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz / rate).exp()
}

pub(crate) struct Channel {
    rate: f32,
    pub(crate) gain: Ramp,
    pub(crate) eq: [Ramp; 3],
    bands: [LowPass; 2],
    split: [f32; 2],
    filter: LowPass,
    cutoff: Ramp,
    low: Ramp,
    high: Ramp,
    pub(crate) wet: Ramp,
    pub(crate) fx: Effect,
}

impl Channel {
    pub(crate) fn new(rate: u32) -> Self {
        let rate = rate as f32;
        Self {
            rate,
            gain: Ramp::new(1.),
            eq: [Ramp::new(1.); 3],
            bands: Default::default(),
            split: [coefficient(rate, 180.), coefficient(rate, 2600.)],
            filter: LowPass::default(),
            cutoff: Ramp::new(1.),
            low: Ramp::new(0.),
            high: Ramp::new(0.),
            wet: Ramp::new(0.),
            fx: Effect::new(rate),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.bands = Default::default();
        self.filter = LowPass::default();
        self.fx.clear();
    }

    pub(crate) fn filter(&mut self, position: f32, frames: u32) {
        let hz = if position < 0. {
            20_000.0 * 1000.0_f32.powf(position)
        } else {
            20.0 * 1000.0_f32.powf(position)
        };
        self.cutoff.set(coefficient(self.rate, hz), frames);
        self.low.set((-position * 8.).clamp(0., 1.), frames);
        self.high.set((position * 8.).clamp(0., 1.), frames);
    }

    pub(crate) fn next(&mut self, source: Stereo, mode: u8) -> Stereo {
        let gain = self.gain.next();
        let x = source.map(|v| v * gain);
        let low = self.bands[0].next(x, self.split[0]);
        let below_high = self.bands[1].next(x, self.split[1]);
        let [l, m, h] = self.eq.each_mut().map(Ramp::next);
        let equalized: Stereo =
            std::array::from_fn(|i| x[i] * h + below_high[i] * (m - h) + low[i] * (l - m));
        let filtered = self.filter.next(equalized, self.cutoff.next());
        let lp = self.low.next();
        let hp = self.high.next();
        let dry = std::array::from_fn(|i| equalized[i] * (1. - lp) + filtered[i] * (lp - hp));
        let wet = self.wet.next();
        if mode == 0 || wet == 0. {
            self.fx.clear();
            return dry;
        }
        let effect = self.fx.next(dry, mode);
        std::array::from_fn(|i| dry[i] * (1. - wet) + effect[i] * wet)
    }
}

/// Une ligne stéréo par platine. Aucun envoi partagé entre les deux
/// voies, y compris au moment de la préécoute. L'invalidation du contenu
/// est O(1), sans remise à zéro du grand tampon dans le rappel.
pub(crate) struct Effect {
    line: Vec<Stereo>,
    index: usize,
    valid: usize,
    rate: f32,
    delay: Ramp,
    phase: f32,
    tail: u32,
}

impl Effect {
    fn new(rate: f32) -> Self {
        Self {
            line: vec![[0.; 2]; 2 * rate as usize + 2],
            index: 0,
            valid: 0,
            rate,
            delay: Ramp::new(rate * 0.5),
            phase: 0.,
            tail: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.valid = 0;
        self.tail = 0;
        self.phase = 0.;
    }

    pub(crate) fn audible(&self) -> bool {
        self.tail != 0
    }

    pub(crate) fn tempo(&mut self, bpm: f64, frames: u32) {
        // À tempo très lent, choisir une subdivision qui tient en deux secondes.
        let mut period = self.rate * 60. / bpm.max(5.) as f32;
        for _ in 0..3 {
            if period > 2. * self.rate {
                period *= 0.5;
            }
        }
        self.delay
            .set(period.max(1.), if self.valid == 0 { 0 } else { frames });
    }

    fn tap(&self, delay: usize) -> Stereo {
        if delay > self.valid {
            return [0.; 2];
        }
        let i = if self.index >= delay {
            self.index - delay
        } else {
            self.line.len() + self.index - delay
        };
        self.line[i]
    }

    fn fractional(&self, delay: f32) -> Stereo {
        let delay = delay.max(1.);
        let left = delay.floor() as usize;
        let frac = delay - left as f32;
        let a = self.tap(left);
        let b = self.tap(left + 1);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * frac)
    }

    fn next(&mut self, input: Stereo, mode: u8) -> Stereo {
        let beat = self.delay.next();
        let (output, feedback, tail) = match mode {
            1 => (self.fractional(beat), 0.44, 14. * beat),
            2 => (self.fractional(self.rate * 0.275), 0.33, self.rate * 3.3),
            3 => {
                // Diffusion stéréo à quatre retards non harmoniques et
                // réinjection croisée bornée (somme des poids égale à 1).
                let [a, b, c, d] = [0.0297, 0.0371, 0.0411, 0.0533]
                    .map(|t| self.tap(((self.rate * t) as usize).max(1)));
                let field = [
                    0.25 * (a[0] + b[1] + c[0] - d[1]),
                    0.25 * (a[1] - b[0] + c[1] + d[0]),
                ];
                (field, 0.81, self.rate * 3.0)
            }
            _ => {
                self.phase += 0.23 / self.rate;
                if self.phase >= 1. {
                    self.phase -= 1.;
                }
                let dt = 0.003 + 0.0025 * (self.phase * std::f32::consts::TAU).sin();
                (self.fractional(self.rate * dt), 0.42, self.rate * 0.085)
            }
        };
        self.line[self.index] = std::array::from_fn(|i| flush(input[i] + output[i] * feedback));
        self.index += 1;
        if self.index == self.line.len() {
            self.index = 0;
        }
        self.valid = (self.valid + 1).min(self.line.len());
        self.tail = if input[0].abs().max(input[1].abs()) > 1e-6 {
            tail.ceil() as u32
        } else {
            self.tail.saturating_sub(1)
        };
        output
    }
}
