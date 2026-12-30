//! Interpolation polyphasée. Les coefficients sont préparés avant activation.
use crate::{Source, Stereo};

const TAPS: usize = 16;
const HALF: usize = TAPS / 2;
const PHASES: usize = 128;
const BANDS: usize = 16;

pub(crate) struct Sampler {
    coefficients: Vec<[f32; TAPS]>,
}

/// Vérifie les deux bords du noyau en plus du centre avant un saut.
pub(crate) fn ready(source: &Source, at: f64) -> bool {
    if source.len == 0 || !(0.0..source.len as f64).contains(&at) {
        return false;
    }
    let i = at as usize;
    source.pcm.hint(i);
    [
        i,
        i.saturating_sub(HALF),
        i.saturating_add(HALF).min(source.len - 1),
    ]
    .into_iter()
    .all(|p| source.pcm.get(p).is_some())
}

/// Avant un transfert irréversible, vérifier toute la fenêtre du noyau
/// sur le lecteur candidat. Les deux bords seuls suffisent à demander les
/// pages, mais une donnée non finie au milieu de l'attaque reste possible.
pub fn ready_at(source: &Source, at: f64) -> bool {
    if source.len == 0 || !(0.0..source.len as f64).contains(&at) {
        return false;
    }
    let i = at as usize;
    source.pcm.hint(i);
    let last = i.saturating_add(HALF).min(source.len - 1);
    (i.saturating_sub(HALF)..=last).all(|p| source.pcm.get(p).and_then(check).is_some())
}

impl Sampler {
    pub(crate) fn new() -> Self {
        let mut coefficients = Vec::with_capacity((PHASES + 1) * BANDS);
        for band in 1..=BANDS {
            let cutoff = band as f64 / BANDS as f64;
            for phase in 0..=PHASES {
                let frac = phase as f64 / PHASES as f64;
                let kernel: [f64; TAPS] = std::array::from_fn(|tap| {
                    let t = tap as f64 - (HALF - 1) as f64 - frac;
                    let r = t * std::f64::consts::PI;
                    let window = 0.5 + 0.5 * (r / HALF as f64).cos();
                    window
                        * if r == 0.0 {
                            cutoff
                        } else {
                            (r * cutoff).sin() / r
                        }
                });
                let dc: f64 = kernel.iter().sum();
                coefficients.push(kernel.map(|k| (k / dc) as f32));
            }
        }
        Self { coefficients }
    }

    pub(crate) fn sample(&self, source: &Source, pos: f64, step: f64) -> Option<Stereo> {
        let index = pos as usize;
        if index >= source.len {
            return None;
        }
        let frac = pos - index as f64;
        let ratio = step.abs().max(1.0);
        // Les impulsions placées sur une trame entière restent exactes à 1×.
        if ratio == 1.0 && frac == 0.0 {
            return source.pcm.get(index).and_then(check);
        }
        let phase = (frac * PHASES as f64).round() as usize;
        let band = (BANDS as f64 / ratio) as usize;
        let kernel = &self.coefficients[band.saturating_sub(1) * (PHASES + 1) + phase];
        let mut out = [0.0; 2];
        for (tap, &coefficient) in kernel.iter().enumerate() {
            let i = index
                .saturating_add(tap)
                .saturating_sub(HALF - 1)
                .min(source.len - 1);
            let pair = check(source.pcm.get(i)?)?;
            out[0] += coefficient * pair[0];
            out[1] += coefficient * pair[1];
        }
        Some(out)
    }
}

/// Une trame corrompue est traitée comme une rupture PCM. La borne garde
/// aussi les états récursifs finis même si un décodeur livre f32::MAX.
#[inline]
fn check(pair: Stereo) -> Option<Stereo> {
    if pair[0].is_finite() && pair[1].is_finite() {
        Some(pair.map(|x| x.clamp(-16.0, 16.0)))
    } else {
        None
    }
}
