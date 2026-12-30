//! Single-owner R3 stream shared by qualification and playback.
//! All positions are relative to one immutable playback request.
use super::{BLOCK, Native, Planar, Stretch};
use anyhow::{Result, ensure};
use gv_core::{Source, SourceReader, Stereo};
use std::collections::VecDeque;

const HISTORY: usize = 16_384;
const MASK: usize = HISTORY - 1;

/// Absolute unit-speed input clock. Loop modulo keeps fractional overshoot.
pub(super) fn source_at(
    reader: &SourceReader,
    source: &Source,
    start: f64,
    range: Option<(f64, f64)>,
    rate: u32,
    index: u64,
) -> Option<Stereo> {
    let step = source.rate as f64 / rate as f64;
    let mut at = start + index as f64 * step;
    if let Some((a, b)) = range
        && at >= b
    {
        at = a + (at - a).rem_euclid(b - a);
        if at >= b {
            at = a;
        }
    }
    if at >= source.len as f64 {
        // The authoritative deck stops at EOF. Silence here drains the
        // overlap windows without ever publishing an extra audible frame.
        return Some([0.; 2]);
    }
    reader.sample(source, at, step)
}

/// Preserve sharp onsets by overlapping a short unit-speed slice centered on
/// the attack's actual time. Native R3 alone moves some transients by dozens
/// of frames. Both stereo channels share the detector and fade coefficients.
struct Onsets {
    history: Box<[Stereo]>,
    written: u64,
    attacks: VecDeque<u64>,
    radius: u64,
    envelope: f32,
    slope: f32,
    peak: f32,
    refractory: u64,
}

impl Onsets {
    fn new(rate: u32) -> Self {
        Self {
            history: vec![[0.; 2]; HISTORY].into_boxed_slice(),
            written: 0,
            attacks: VecDeque::with_capacity(32),
            radius: u64::from(rate / 100),
            envelope: 0.,
            slope: 0.,
            peak: 0.,
            refractory: 0,
        }
    }

    fn fill(&mut self, through: u64, read: &mut impl FnMut(u64) -> Option<Stereo>) -> bool {
        while self.written < through {
            let Some(frame) = read(self.written) else {
                return false;
            };
            let peak = frame[0].abs().max(frame[1].abs());
            let prev = self.history[self.written.wrapping_sub(1) as usize & MASK];
            // A drum hit on a sustained chord need not be the loudest
            // element. Detect a sudden rise in high-frequency energy too.
            let slope = (frame[0] - prev[0]).abs().max((frame[1] - prev[1]).abs());
            let attack = peak > 0.002_f32.max(3. * self.envelope)
                || slope > 0.01_f32.max(5. * self.slope).max(0.1 * self.envelope);
            if attack && self.written >= self.refractory {
                // Leave at least two radii between attacks even at +25%.
                self.refractory = self.written + 3 * self.radius;
                self.attacks.push_back(self.written);
                self.peak = peak;
            } else if self.written + 3 * self.radius < self.refractory + 8
                && peak > 1.25 * self.peak
                && let Some(at) = self.attacks.back_mut()
            {
                // Refinement within the 8-frame half-kernel prevents the
                // first side lobe of a sample-rate conversion from locking
                // the attack to an earlier instant than its true peak.
                *at = self.written;
                self.peak = peak;
            }
            // Exclude the current half-kernel from the reference level.
            // Otherwise a resampled attack's pre-ringing can raise its own
            // threshold and suppress detection at fractional positions.
            let baseline = self.history[self.written.wrapping_sub(8) as usize & MASK];
            let before = self.history[self.written.wrapping_sub(9) as usize & MASK];
            let reference = baseline[0].abs().max(baseline[1].abs());
            let change = (baseline[0] - before[0])
                .abs()
                .max((baseline[1] - before[1]).abs());
            self.slope = (self.slope * 0.999).max(change).max(1e-20);
            self.envelope = (self.envelope * 0.999).max(reference).max(1e-20);
            self.history[(self.written as usize) & MASK] = frame;
            self.written += 1;
        }
        true
    }

    fn mix(&mut self, out: u64, speed: f64, wet: &mut Stereo) -> bool {
        while let Some(&attack) = self.attacks.front() {
            let center = (attack as f64 / speed).round() as u64;
            if center + self.radius < out {
                self.attacks.pop_front();
                continue;
            }
            let distance = center.abs_diff(out);
            if distance >= self.radius {
                break;
            }
            let t = (2. - 2. * distance as f32 / self.radius as f32).min(1.);
            let weight = t * t * (3. - 2. * t);
            let dry = (attack + out)
                .checked_sub(center)
                .filter(|&i| i < self.written && self.written - i <= HISTORY as u64)
                .map_or([0.; 2], |i| self.history[i as usize & MASK]);
            for i in 0..2 {
                wet[i] += weight * (dry[i] - wet[i]);
            }
            return true;
        }
        false
    }
}

pub(super) struct Renderer {
    native: Native,
    onsets: Onsets,
    speed: f64,
    pad: usize,
    discard: usize,
    sent: u64,
    pub(super) produced: u64,
    pub(super) max_deficit: u64,
    pub(super) first_input: u64,
    pub(super) attack_frames: u64,
}

impl Renderer {
    pub(super) fn new(rate: u32, speed: f64) -> Result<Self> {
        ensure!((0.75..=1.25).contains(&speed), "Vitesse hors ±25 %");
        let native = Native::at_rate(rate, speed)?;
        let (pad, discard) = native.setup();
        ensure!(
            pad <= HISTORY / 2 && discard <= HISTORY / 2,
            "Amorce ou retard excessif"
        );
        Ok(Self {
            native,
            onsets: Onsets::new(rate),
            speed,
            pad,
            discard,
            sent: 0,
            produced: 0,
            max_deficit: 0,
            first_input: 0,
            attack_frames: 0,
        })
    }

    fn feed(&mut self, read: &mut impl FnMut(u64) -> Option<Stereo>) -> Result<bool> {
        let mut data: Planar = [[0.; BLOCK]; 2];
        let pad = self.pad.min(BLOCK);
        self.pad -= pad;
        let end = self.sent + (BLOCK - pad) as u64;
        let timeline = (self.produced as f64 * self.speed).floor() as u64;
        ensure!(
            end <= timeline + (HISTORY / 2) as u64,
            "Retard du processeur excessif"
        );
        if !self.onsets.fill(end, read) {
            return Ok(false);
        }
        let [left, right] = &mut data;
        for (l, r) in left[pad..].iter_mut().zip(&mut right[pad..]) {
            let pair = self.onsets.history[(self.sent as usize) & MASK];
            *l = pair[0];
            *r = pair[1];
            self.sent += 1;
        }
        self.native.process(&data, BLOCK, false);
        let due = (self.sent as f64 / self.speed).ceil() as u64;
        self.max_deficit = self.max_deficit.max(due.saturating_sub(self.produced));
        Ok(true)
    }

    /// False means the source was relinquished. A partial packet is never
    /// published and the old native state cannot enter the next request.
    pub(super) fn block(
        &mut self,
        mut read: impl FnMut(u64) -> Option<Stereo>,
        dest: &mut [Stereo; BLOCK],
    ) -> Result<bool> {
        let mut written = 0;
        let mut out: Planar = [[0.; BLOCK]; 2];
        while written < BLOCK {
            let available = self.native.available();
            ensure!(
                (0..=HISTORY as i32).contains(&available),
                "Disponibilité R3 invalide"
            );
            if available == 0 {
                if !self.feed(&mut read)? {
                    return Ok(false);
                }
                continue;
            }
            let n = (available as usize).min(BLOCK - written);
            let got = self.native.retrieve(&mut out, n);
            ensure!((1..=n).contains(&got), "Lecture R3 invalide");
            let discarded = self.discard.min(got);
            self.discard -= discarded;
            if discarded == got {
                continue;
            }
            let horizon = ((self.produced + got as u64) as f64 * self.speed).ceil() as u64
                + 2 * self.onsets.radius;
            ensure!(
                horizon <= self.sent + (HISTORY / 2) as u64,
                "Avance R3 excessive"
            );
            if !self.onsets.fill(horizon, &mut read) {
                return Ok(false);
            }
            if self.produced == 0 {
                self.first_input = self.onsets.written;
            }
            for (&left, &right) in out[0][discarded..got].iter().zip(&out[1][discarded..got]) {
                let mut pair = [left, right];
                ensure!(
                    pair.iter().all(|v| v.is_finite() && v.abs() <= 16.),
                    "Sortie R3 invalide"
                );
                if self.onsets.mix(self.produced, self.speed, &mut pair) {
                    self.attack_frames += 1;
                }
                dest[written] = pair;
                written += 1;
                self.produced += 1;
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pitch::{LENGTH, MARKER, RATE, TONES, signal};
    #[test]
    #[ignore = "R3 natif, signaux du banc d’origine"]
    fn original_signal_with_live_attack_compensation() {
        for speed in [0.75, 0.8125, 0.875, 0.9375, 1., 1.0625, 1.125, 1.1875, 1.25] {
            let mut r = Renderer::new(RATE as u32, speed).unwrap();
            let mut data = [[0.; 2]; BLOCK];
            let mut peak = (0., 0);
            let frames = (LENGTH as f64 / speed).round() as u64;
            while r.produced < frames {
                let start = r.produced;
                let input = |i| Some(TONES.map(|hz| signal(i as usize, hz)));
                assert!(r.block(input, &mut data).unwrap());
                for (i, sample) in data.iter().enumerate() {
                    let at = start + i as u64;
                    if at < frames / 8 && sample[0].abs() > peak.0 {
                        peak = (sample[0].abs(), at);
                    }
                }
            }
            let error = peak.1 as i64 - (MARKER as f64 / speed).round() as i64;
            println!(
                "signal initial, {speed}×, amplitude {}, écart {error}",
                peak.0
            );
            assert!(peak.0 > 0.01 && error.abs() <= 1);
        }
    }
}
