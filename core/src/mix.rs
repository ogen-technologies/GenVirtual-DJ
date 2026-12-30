use crate::{Frame, Stereo, dsp::Ramp};

/// Limiteur de crête échantillonnée stéréo, sans anticipation ni retard.
/// L'attaque est immédiate, le retour à l'unité est progressif.
struct Limiter {
    gain: f32,
    release: f32,
}

impl Limiter {
    fn new(rate: u32) -> Self {
        Self {
            gain: 1.,
            release: 1. - (-1. / (rate as f32 * 0.08)).exp(),
        }
    }

    fn process(&mut self, x: Stereo) -> Stereo {
        let peak = x[0].abs().max(x[1].abs());
        let ceiling = if peak <= 1. { 1. } else { peak.recip() };
        let recovering = self.gain + self.release * (1. - self.gain);
        self.gain = ceiling.min(if recovering > 0.999_9 { 1. } else { recovering });
        x.map(|v| (v * self.gain).clamp(-1., 1.))
    }
}

fn weights(x: f32, sharp: bool, cut_in: f64) -> Stereo {
    if x <= 0. {
        [1., 0.]
    } else if x >= 1. {
        [0., 1.]
    } else if sharp {
        // Même course de transition (6 %) quelle que soit la zone morte.
        // Comparer dans l'espace du curseur pour conserver un zéro exact
        // à la borne droite même quand 1 - (1 - seuil) arrondit vers le haut.
        let edge = cut_in as f32;
        [(1. - edge) - x, x - edge].map(|distance| {
            let t = (distance / 0.06).clamp(0., 1.);
            t * t * (3. - 2. * t)
        })
    } else {
        let (b, a) = (x * std::f32::consts::FRAC_PI_2).sin_cos();
        [a, b]
    }
}

pub(crate) struct Mix {
    pub(crate) cross: Ramp,
    pub(crate) sharp: bool,
    pub(crate) cut_in: f64,
    pub(crate) master: Ramp,
    pub(crate) phones: Ramp,
    pub(crate) blend: Ramp,
    pub(crate) independent: bool,
    pub(crate) preview: Ramp,
    cue: [Ramp; 2],
    gains: [Ramp; 2],
    master_limit: Limiter,
    phones_limit: Limiter,
}

impl Mix {
    pub(crate) fn new(rate: u32, live: bool) -> Self {
        Self {
            cross: Ramp::new(0.),
            sharp: false,
            cut_in: 0.02,
            master: Ramp::new(if live { 0.5 } else { 1. }),
            phones: Ramp::new(if live { 0.25 } else { 1. }),
            blend: Ramp::new(0.),
            independent: false,
            preview: Ramp::new(0.),
            cue: [Ramp::new(0.); 2],
            gains: [Ramp::new(1.), Ramp::new(0.)],
            master_limit: Limiter::new(rate),
            phones_limit: Limiter::new(rate),
        }
    }

    pub(crate) fn reduction(&self) -> f32 {
        if self.master_limit.gain == 1. {
            0.
        } else {
            -20. * self.master_limit.gain.log10()
        }
    }

    pub(crate) fn select(&mut self, pfl: [bool; 2], frames: u32) {
        let gain = if pfl[0] && pfl[1] { 0.5 } else { 1. };
        for (ramp, on) in self.cue.iter_mut().zip(pfl) {
            ramp.set(if on { gain } else { 0. }, frames);
        }
    }

    pub(crate) fn routes(&self, index: usize) -> bool {
        (self.master.now > 0. || self.master.target > 0.)
            && (self.gains[index].now > 0.
                || weights(self.cross.target, self.sharp, self.cut_in)[index] > 0.)
    }

    pub(crate) fn crossfade(&mut self, x: f32, sharp: bool, cut_in: f64, frames: u32) {
        let edges_changed = sharp && self.cut_in != cut_in;
        self.cut_in = cut_in;
        if self.cross.target == x && self.sharp == sharp && !edges_changed {
            return;
        }
        // En puissance constante, ramper la position angulaire. En coupe ou
        // pendant un changement de loi, partir des gains effectivement émis.
        // Une voie muette aux deux bouts reste ainsi exactement silencieuse.
        if sharp || self.sharp || frames == 0 || self.gains.iter().any(|g| g.now != g.target) {
            self.cross.set(x, 0);
            for (ramp, gain) in self.gains.iter_mut().zip(weights(x, sharp, cut_in)) {
                ramp.set(gain, frames);
            }
        } else {
            self.cross.set(x, frames);
        }
        self.sharp = sharp;
    }

    pub(crate) fn process(
        &mut self,
        stereo: [Stereo; 2],
        faders: Stereo,
        preview: Stereo,
    ) -> Frame {
        let last = self.cross.now;
        if self.cross.next() != last {
            self.gains = weights(self.cross.now, self.sharp, self.cut_in).map(Ramp::new);
        }
        let a = self.gains[0].next() * faders[0];
        let b = self.gains[1].next() * faders[1];
        let level = self.master.next();
        let bus = std::array::from_fn(|i| (stereo[0][i] * a + stereo[1][i] * b) * level);
        let master = self.master_limit.process(bus);
        let blend = self.blend.next();
        let volume = self.phones.next();
        let phones = if self.independent {
            let [a, b] = self.cue.each_mut().map(Ramp::next);
            let p = self.preview.next();
            self.phones_limit.process(std::array::from_fn(|i| {
                let pfl = stereo[0][i] * a + stereo[1][i] * b;
                let cue = pfl * (1. - p) + preview[i] * p;
                volume * ((1. - blend) * cue + blend * master[i])
            }))
        } else {
            [0.; 2]
        };
        Frame { master, phones }
    }
}
