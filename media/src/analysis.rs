//! Streaming overview and level, bounded onset and chroma analysis. All
//! positions used by the transport stay in decoded source frames.
use crate::decode::{Input, PAGE};
use anyhow::Result;
use rustfft::{FftPlanner, num_complex::Complex32};
use serde::Serialize;
use std::f32::consts::TAU;

pub const WAVE_POINTS: usize = 32768;
pub const VERSION: i64 = 2;
const PULSE_SECONDS: usize = 180;
const KEY_SECONDS: usize = 60;

/// Source frames. The zone includes start and excludes end. The first
/// detected onset is an absolute position rather than a zone offset.
#[derive(Clone, Debug, Serialize)]
pub struct AnalysisZone {
    pub start: f64,
    pub end: f64,
    pub bpm: f64,
    pub first: f64,
    pub confidence: f64,
    pub key: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AnalysisSuggestion {
    pub bpm: f64,
    pub first: f64,
    pub confidence: f64,
    pub energy: f64,
    pub key: String,
    pub zones: Vec<AnalysisZone>,
}

pub struct Features {
    pub wave: Vec<f32>,
    pub suggestion: AnalysisSuggestion,
}

/// At most five independent windows, including the intro and outro. Keep
/// both the onset and chroma working sets bounded on multi-hour files.
fn windows(frames: usize, rate: usize) -> Vec<std::ops::Range<usize>> {
    let count = (frames / (20 * rate)).clamp(1, 5);
    let width = frames.min(PULSE_SECONDS * rate) / count;
    (0..count)
        .map(|i| {
            let start = i * (frames - width) / (count - 1).max(1);
            start..start + width
        })
        .collect()
}

fn consensus(zones: Vec<AnalysisZone>, energy: f64, rate: f64) -> AnalysisSuggestion {
    // Keep an actual measured (tempo, phase) pair. Averaging disjoint
    // clusters can suggest a beat that never existed on this recording.
    let mut best = (0., 120., 0.);
    let mut key = "—".to_string();
    let known = zones.iter().filter(|v| v.key != "—").count();
    for z in &zones {
        if z.confidence > 0. {
            let support: f64 = zones
                .iter()
                .filter(|other| (other.bpm - z.bpm).abs() <= 0.01 * z.bpm)
                .map(|other| {
                    // Equal BPM on either side of an edit need not mean
                    // one usable grid. Penalize off-beat phase changes while
                    // tolerating small differences in measured attack times.
                    let beats = (other.first - z.first) * z.bpm / (60. * rate);
                    let error = (beats - beats.round()).abs();
                    let alignment = (1. - (error - 0.08) / 0.32).clamp(0., 1.);
                    other.confidence * alignment
                })
                .sum();
            if support > best.0 + 1e-9 {
                best = (support, z.bpm, z.first);
            }
        }
        if z.key != "—" && zones.iter().filter(|v| v.key == z.key).count() * 2 > known {
            key.clone_from(&z.key);
        }
    }
    AnalysisSuggestion {
        bpm: best.1,
        first: best.2,
        confidence: (best.0 / zones.len() as f64).clamp(0., 1.),
        key,
        energy,
        zones,
    }
}

fn peak_bin(wave: &mut [f32], frames: usize, frame: usize, peak: f32) {
    let bin = (frame as u64 * wave.len() as u64 / frames as u64) as usize;
    wave[bin] = wave[bin].max(peak);
}

/// A cache refill must never re-estimate or replace user-approved metadata.
pub fn peaks(input: &mut Input, cancelled: &dyn Fn() -> bool) -> Result<Vec<f32>> {
    let mut wave = vec![0.0_f32; input.frames.min(WAVE_POINTS)];
    let mut block = [[0.; 2]; PAGE];
    for pos in (0..input.frames).step_by(PAGE) {
        crate::check_cancel(cancelled)?;
        let valid = (input.frames - pos).min(PAGE);
        input.read_cancellable(pos, &mut block[..valid], cancelled)?;
        for (i, [l, r]) in block[..valid].iter().enumerate() {
            peak_bin(
                &mut wave,
                input.frames,
                pos + i,
                l.abs().max(r.abs()).min(1.),
            );
        }
    }
    Ok(wave)
}

pub fn analyze(input: &mut Input, cancelled: &dyn Fn() -> bool) -> Result<Features> {
    let rate = input.rate as usize;
    let stride = (rate / 200).max(1);
    let decimation = (rate / 11_025).max(1);
    let spans = windows(input.frames, rate);
    let key_frames = spans[0].len().min(KEY_SECONDS * rate / spans.len());
    let mut mono = Vec::with_capacity(key_frames / decimation);
    let mut attacks = Vec::with_capacity(spans[0].len() / stride + 1);
    let mut zones = Vec::with_capacity(spans.len());
    let mut wave = vec![0.0_f32; input.frames.min(WAVE_POINTS)];
    let mut energy = 0_f64;
    let mut average = 0.;
    let mut onset = Attack::default();
    let mut low = 0_f32;
    let mut previous = [0.; 2];
    let smoothing = 1. - (-TAU * 220. / rate as f32).exp();
    let mut block = [[0.; 2]; PAGE];
    for pos in (0..input.frames).step_by(PAGE) {
        crate::check_cancel(cancelled)?;
        let valid = (input.frames - pos).min(PAGE);
        input.read_cancellable(pos, &mut block[..valid], cancelled)?;
        for (i, stereo) in block[..valid].iter().enumerate() {
            let frame = pos + i;
            let [l, r] = stereo.map(|s| s.clamp(-1., 1.));
            let peak = l.abs().max(r.abs());
            peak_bin(&mut wave, input.frames, frame, peak);
            energy += f64::from(l * l + r * r);
            let range = &spans[zones.len()];
            if frame < range.start {
                continue;
            }
            let local = frame - range.start;
            let sample = (l + r) * 0.5;
            let key_start = (range.len() - key_frames) / 2;
            if (key_start..key_start + key_frames).contains(&local) {
                average += sample;
                if (local - key_start + 1).is_multiple_of(decimation) {
                    mono.push(average / decimation as f32);
                    average = 0.;
                }
            }
            // Separate attack energy below/above 220 Hz to retain kick and
            // transient information, even when the previous band is decaying.
            low += (sample - low) * smoothing;
            onset.low += low * low;
            onset.high += (sample - low).powi(2);
            if peak > onset.peak {
                onset.peak = peak;
                onset.frame = local;
            }
            if (local + 1).is_multiple_of(stride) || frame + 1 == range.end {
                let bands = [onset.low.sqrt(), onset.high.sqrt()];
                onset.weight = (bands[0] - previous[0]).max(0.) + (bands[1] - previous[1]).max(0.);
                attacks.push(onset);
                previous = bands;
                onset = Attack::default();
            }
            if frame + 1 == range.end {
                crate::check_cancel(cancelled)?;
                let (bpm, first, confidence) = pulse(&attacks, rate as f64);
                let start = range.start as f64;
                let end = range.end as f64;
                zones.push(AnalysisZone {
                    start,
                    end,
                    bpm,
                    first: (start + first).min(end - 1.),
                    confidence,
                    key: tonal_key(&mono, rate as f32 / decimation as f32),
                });
                mono.clear();
                attacks.clear();
                average = 0.;
                low = 0.;
                previous = [0.; 2];
            }
        }
    }
    crate::check_cancel(cancelled)?;
    let rms = (energy / (2. * input.frames as f64)).sqrt();
    let energy = ((rms.max(0.001).log10() + 3.) / 3.).clamp(0., 1.);
    Ok(Features {
        wave,
        suggestion: consensus(zones, energy, rate as f64),
    })
}

#[derive(Default, Copy, Clone)]
struct Attack {
    frame: usize,
    peak: f32,
    low: f32,
    high: f32,
    weight: f32,
}

fn pulse(bins: &[Attack], rate: f64) -> (f64, f64, f64) {
    // A safe manual grid when evidence is insufficient. Confidence zero
    // explicitly distinguishes this default from a measured 120 BPM.
    let manual = (120., 0., 0.);
    let max = bins.iter().map(|b| b.weight).fold(0., f32::max);
    if max < 1e-5 {
        return manual;
    }
    let mut peaks = Vec::new();
    for (i, b) in bins.iter().enumerate() {
        if b.weight < max * 0.04 {
            continue;
        }
        let neighborhood = &bins[i.saturating_sub(8)..(i + 9).min(bins.len())];
        let sum: f32 = neighborhood.iter().map(|x| x.weight).sum();
        if b.weight * (neighborhood.len() as f32) < sum * 1.8
            || bins[i.saturating_sub(8)..i]
                .iter()
                .any(|a| a.weight >= b.weight)
            || bins[i + 1..(i + 9).min(bins.len())]
                .iter()
                .any(|a| a.weight > b.weight)
        {
            continue;
        }
        peaks.push((b.frame as f64, f64::from((b.weight / max).sqrt())));
    }
    if peaks.len() < 4 {
        return manual;
    }
    // Fold onsets onto candidate beat phases, rewarding regular coverage as
    // well as peak alignment. Missing every second beat penalizes double tempo.
    const BINS: usize = 48;
    let span = peaks[peaks.len() - 1].0 - peaks[0].0;
    let total: f64 = peaks.iter().map(|p| p.1).sum();
    let mut best = (0., 0., 0.);
    for tenth in 600..=2000 {
        let period = rate * 600. / tenth as f64;
        let mut phases = [0.; BINS];
        for &(frame, weight) in &peaks {
            let phase = ((frame / period).fract() * BINS as f64).round() as usize % BINS;
            phases[phase] += weight;
        }
        let count = 1. + span / period;
        for i in 0..BINS {
            let value = phases[i]
                + 0.85 * (phases[(i + BINS - 1) % BINS] + phases[(i + 1) % BINS])
                + 0.5 * (phases[(i + BINS - 2) % BINS] + phases[(i + 2) % BINS]);
            let score = value / (count * total).sqrt();
            if score > best.0 {
                best = (score, period, period * i as f64 / BINS as f64);
            }
        }
    }
    let (_, mut period, mut origin) = best;
    if period <= 0. || best.0 < 0.18 {
        return manual;
    }
    // Refine the period using actual source frames instead of rounded bin
    // lengths. The first matching onset need not be a bar downbeat.
    let mut first_index = 0.;
    let mut confidence = 0.;
    for _ in 0..2 {
        let (mut n, mut x, mut y, mut xx, mut xy) = (0., 0., 0., 0., 0.);
        let mut matched = 0;
        for &(frame, w) in &peaks {
            let index = ((frame - origin) / period).round();
            if (frame - (origin + index * period)).abs() > 0.08 * period {
                continue;
            }
            if matched == 0 {
                first_index = index;
            }
            matched += 1;
            n += w;
            x += index * w;
            y += frame * w;
            xx += index * index * w;
            xy += index * frame * w;
        }
        let denominator = n * xx - x * x;
        if matched < 4 || denominator < 1e-6 {
            return manual;
        }
        period = (n * xy - x * y) / denominator;
        origin = (y - period * x) / n;
        confidence = ((n / total) * (matched as f64 / (1. + span / period)).min(1.)).sqrt();
    }
    let bpm = (60_000. * rate / period).round() / 1000.;
    if !(20.0..=400.0).contains(&bpm) || !confidence.is_finite() {
        return manual;
    }
    (
        bpm,
        (origin + first_index * period).round().max(0.),
        confidence.clamp(0., 1.),
    )
}

fn tonal_key(mono: &[f32], rate: f32) -> String {
    const N: usize = 4096;
    const MAJOR: [f32; 12] = [
        6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
    ];
    const MINOR: [f32; 12] = [
        6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
    ];
    let unknown = "—";
    if mono.len() < N {
        return unknown.into();
    }
    let mut chroma = [0_f32; 12];
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    let mut spectrum = vec![Complex32::default(); N];
    let window: Vec<_> = (0..N)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
        .collect();
    for chunk in mono.windows(N).step_by(N / 2) {
        for ((bin, sample), weight) in spectrum.iter_mut().zip(chunk).zip(&window) {
            *bin = Complex32::new(sample * weight, 0.);
        }
        fft.process_with_scratch(&mut spectrum, &mut scratch);
        let peak = spectrum[1..N / 2]
            .iter()
            .map(|z| z.norm_sqr())
            .fold(0., f32::max);
        if peak < 0.01 {
            continue;
        }
        for i in 2..N / 2 - 1 {
            let mid = spectrum[i].norm_sqr();
            if mid < peak * 0.01 {
                continue;
            }
            let lo = spectrum[i - 1].norm_sqr();
            let hi = spectrum[i + 1].norm_sqr();
            if mid <= lo || mid <= hi {
                continue;
            }
            let correction = 0.5 * (hi - lo) / (2. * mid - lo - hi).max(1e-9);
            let hz = (i as f32 + correction) * rate / N as f32;
            if !(65.0..=2200.0).contains(&hz) {
                continue;
            }
            let note = (69. + 12. * (hz / 440.).log2()).round() as usize % 12;
            chroma[note] += mid.sqrt();
        }
    }
    let maximum = chroma.iter().copied().fold(0., f32::max);
    if chroma.iter().filter(|x| **x > maximum * 0.08).count() < 3 {
        return unknown.into();
    }
    let mut best = (0., 0, "");
    let mut second = 0.;
    for (profile, suffix) in [(MAJOR, ""), (MINOR, "m")] {
        let mean = profile.iter().sum::<f32>() / 12.;
        let center = chroma.iter().sum::<f32>() / 12.;
        for root in 0..12 {
            let (mut dot, mut a, mut b) = (0., 0., 0.);
            for i in 0..12 {
                let x = profile[i] - mean;
                let y = chroma[(i + root) % 12] - center;
                dot += x * y;
                a += x * x;
                b += y * y;
            }
            let similarity = dot / (a * b).sqrt().max(1e-9);
            if similarity > best.0 {
                second = best.0;
                best = (similarity, root, suffix);
            } else if similarity > second {
                second = similarity;
            }
        }
    }
    if best.0 < 0.48 || best.0 - second < 0.025 {
        return unknown.into();
    }
    let name = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][best.1];
    format!("{name}{}", best.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_tempos_across_a_phase_cut_are_not_a_high_confidence_grid() {
        let zone = |start: f64, phase: f64, key: &str| AnalysisZone {
            start,
            end: start + 960000.,
            bpm: 120.,
            first: start + phase,
            confidence: 1.,
            key: key.to_owned(),
        };
        let aligned = consensus(vec![zone(0., 0., "C"), zone(960000., 0., "C")], 0.5, 48000.);
        assert_eq!(aligned.confidence, 1.);
        assert_eq!(aligned.key, "C");
        let cut = consensus(
            vec![zone(0., 0., "C"), zone(960000., 12000., "Am")],
            0.5,
            48000.,
        );
        assert_eq!(cut.confidence, 0.5);
        assert_eq!(cut.key, "—");
        let spans = windows(48000 * 60 * 60 * 4, 48000);
        assert_eq!(spans.len(), 5);
        assert_eq!(spans[0].start, 0);
        assert_eq!(spans[4].end, 48000 * 60 * 60 * 4);
        assert_eq!(
            spans.iter().map(|z| z.len()).sum::<usize>(),
            PULSE_SECONDS * 48000
        );
    }

    #[test]
    fn chroma_recognizes_reference_triads_and_rejects_a_single_frequency() {
        // Isolated simultaneous diagnostic tones, never played on a device.
        let rate = 11_025.;
        for (frequencies, expected) in [
            ([261.6256, 329.6276, 391.9954], "C"),
            ([220., 261.6256, 329.6276], "Am"),
            ([440., 440., 440.], "—"),
        ] {
            let mono: Vec<_> = (0..22050)
                .map(|i| {
                    frequencies
                        .iter()
                        .map(|f| (TAU * i as f32 * f / rate).sin() * 0.1)
                        .sum()
                })
                .collect();
            assert_eq!(tonal_key(&mono, rate), expected);
        }
    }

    #[test]
    fn onset_fit_preserves_fractional_period_over_three_minutes() {
        let rate = 44100.;
        let bpm = 123.456;
        let first = 953.;
        let mut bins = vec![Attack::default(); 36000];
        for k in 0..360 {
            let frame = (first + k as f64 * rate * 60. / bpm).round() as usize;
            bins[frame / 220] = Attack {
                frame,
                weight: 1.,
                ..Default::default()
            };
        }
        let (measured, anchor, confidence) = pulse(&bins, rate);
        assert!((measured - bpm).abs() <= 0.001, "measured {measured}");
        assert!((anchor - first).abs() <= 1., "anchor {anchor}");
        assert!(confidence > 0.95);
    }
}
