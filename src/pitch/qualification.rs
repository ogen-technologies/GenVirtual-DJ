use super::{BLOCK, TONES, Tone, renderer::Renderer};
use anyhow::{Result, ensure};
use gv_core::KEY_RESERVE;
use serde::Serialize;
use std::{
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

#[derive(Debug, Serialize)]
pub struct Check {
    pub speed: f64,
    pub hz: [f64; 2],
    pub marker_errors: [i64; 3],
    pub mixed_errors: [i64; 3],
    pub max_deficit: u64,
    pub first_input: u64,
    pub attack_frames: u64,
    pub output_frames: u64,
}
#[derive(Debug, Serialize)]
pub struct Qualification {
    pub rate: u32,
    pub available: bool,
    pub reason: &'static str,
    pub detail: String,
    pub checks: Vec<Check>,
    pub elapsed_ms: u64,
}

fn check(rate: u32, speed: f64) -> Result<Check> {
    let markers = [
        u64::from(rate / 12) + 37,
        u64::from(rate / 5) + 9,
        u64::from(rate) + 333,
    ];
    let expected = markers.map(|i| (i as f64 / speed).round() as u64);
    let mut peaks = [(0_f32, 0_u64); 3];
    let tones_start = u64::from(rate / 3);
    let tones_end = u64::from(rate) * 9 / 10;
    let desired = (1.1 * f64::from(rate) / speed).ceil() as u64;
    let mut tones = [Tone::default(), Tone::default()];
    let mut stream = Renderer::new(rate, speed)?;
    let mut chunk = [[0.; 2]; BLOCK];
    let source = |at: u64| {
        Some(if let Some(k) = markers.iter().position(|&i| i == at) {
            [[0.35, -0.5], [0.09, 0.1], [-0.8, 0.6]][k]
        } else if (tones_start..tones_end).contains(&at) {
            TONES.map(|hz| {
                (0.1 * (std::f64::consts::TAU * hz * at as f64 / f64::from(rate)).sin()) as f32
            })
        } else {
            [0.; 2]
        })
    };
    while stream.produced < desired {
        let start = stream.produced;
        ensure!(stream.block(source, &mut chunk)?, "Sonde interrompue");
        for (i, sample) in chunk.iter().enumerate() {
            let frame = start + i as u64;
            for (p, target) in peaks.iter_mut().zip(expected) {
                let peak = sample[0].abs().max(sample[1].abs());
                if target.abs_diff(frame) < u64::from(rate) / 20 && peak > p.0 {
                    *p = (peak, frame);
                }
            }
            if (0.43..0.83).contains(&(frame as f64 * speed / f64::from(rate))) {
                for (tone, x) in tones.iter_mut().zip(sample) {
                    tone.observe(frame as usize, *x);
                }
            }
        }
    }
    ensure!(peaks.iter().all(|(p, _)| *p > 0.01), "Attaque non détectée");
    Ok(Check {
        speed,
        hz: [tones[0].frequency_at(rate)?, tones[1].frequency_at(rate)?],
        mixed_errors: attacks_in_mix(rate, speed)?,
        marker_errors: std::array::from_fn(|i| peaks[i].1 as i64 - expected[i] as i64),
        first_input: stream.first_input,
        max_deficit: stream.max_deficit,
        attack_frames: stream.attack_frames,
        output_frames: stream.produced,
    })
}

fn verdict(check: &Check) -> Result<(), &'static str> {
    if check
        .marker_errors
        .iter()
        .chain(&check.mixed_errors)
        .any(|e| e.unsigned_abs() > 1)
    {
        return Err("Verrou refusé · décalage supérieur à une trame");
    }
    if check
        .hz
        .iter()
        .zip(TONES)
        .any(|(x, hz)| !x.is_finite() || (x - hz).abs() >= 1.)
    {
        return Err("Verrou refusé · erreur de fréquence ≥ 1 Hz");
    }
    if check.max_deficit >= u64::from(KEY_RESERVE) || check.first_input == 0 {
        return Err("Verrou refusé · réserve de 4 096 trames insuffisante");
    }
    if check.attack_frames * 8 > check.output_frames {
        return Err("Verrou refusé · protection des attaques excessive");
    }
    Ok(())
}

impl Qualification {
    fn failed(rate: u32, reason: &'static str) -> Self {
        Self {
            rate,
            available: false,
            reason,
            detail: String::new(),
            checks: Vec::new(),
            elapsed_ms: 0,
        }
    }
    fn run(rate: u32) -> Self {
        let mut report = Self::failed(rate, "Rubber Band 4 indisponible ou banc interrompu");
        let start = Instant::now();
        for speed in [0.75, 0.8125, 0.875, 0.9375, 1., 1.0625, 1.125, 1.1875, 1.25] {
            match check(rate, speed) {
                Ok(c) => report.checks.push(c),
                Err(e) => {
                    report.detail = format!("{speed}× · {e:#}");
                    report.elapsed_ms = start.elapsed().as_millis() as u64;
                    return report;
                }
            }
        }
        report.elapsed_ms = start.elapsed().as_millis() as u64;
        if let Some(reason) = report.checks.iter().find_map(|c| verdict(c).err()) {
            report.reason = reason;
        } else {
            report.available = true;
            report.reason = "Banc numérique réussi";
        }
        report
    }
}

#[derive(Default)]
struct Bench {
    running: AtomicBool,
    report: OnceLock<Qualification>,
}
fn bench(rate: u32) -> Option<&'static Bench> {
    static CD: Bench = Bench {
        running: AtomicBool::new(false),
        report: OnceLock::new(),
    };
    static STUDIO: Bench = Bench {
        running: AtomicBool::new(false),
        report: OnceLock::new(),
    };
    match rate {
        44_100 => Some(&CD),
        48_000 => Some(&STUDIO),
        _ => None,
    }
}

/// Nonblocking view of the process-wide numerical check for this rate.
pub fn qualification(rate: u32) -> Option<&'static Qualification> {
    bench(rate)?.report.get()
}
pub(super) fn ready(rate: u32) -> Result<(), &'static str> {
    let b = bench(rate).ok_or("Verrou limité à 44,1 et 48 kHz")?;
    let result = b
        .report
        .get()
        .ok_or("Vérification du verrou tonal en cours")?;
    if result.available {
        Ok(())
    } else {
        Err(result.reason)
    }
}
pub(super) fn warm(rate: u32) {
    let Some(b) = bench(rate) else { return };
    if b.running.swap(true, Ordering::AcqRel) {
        return;
    }
    let failure = move || Qualification::failed(rate, "Banc tonal indisponible");
    if thread::Builder::new()
        .name("validation-tonale".into())
        .spawn(move || {
            let report =
                std::panic::catch_unwind(|| Qualification::run(rate)).unwrap_or_else(|_| failure());
            let _ = b.report.set(report);
        })
        .is_err()
    {
        let _ = b.report.set(failure());
    }
}

/// Three short percussive attacks including frame zero and two on top of a
/// continuous polyphonic bed. Independent from the silent-marker checks.
fn attacks_in_mix(rate: u32, speed: f64) -> Result<[i64; 3]> {
    let events = [
        0_i64,
        i64::from(rate) * 2 / 5 + 137,
        i64::from(rate) * 7 / 10 + 223,
    ];
    let expected = events.map(|i| (i as f64 / speed).round() as i64);
    let source = |i: u64| {
        let t = std::f64::consts::TAU * i as f64 / f64::from(rate);
        let mut mix = [
            0.09 * (173. * t).cos() + 0.055 * (880. * t).sin(),
            0.075 * (329.63 * t).sin() + 0.065 * (110. * t).cos(),
        ];
        for (start, velocity) in events.into_iter().zip([0.60, 0.31, -0.46]) {
            let age = i as i64 - start;
            if (0..4096).contains(&age) {
                let seconds = age as f64 / f64::from(rate);
                let body = if age == 0 {
                    1.
                } else {
                    0.25 * (-65. * seconds).exp()
                        * ((1880. - 8500. * seconds) * std::f64::consts::TAU * seconds).sin()
                };
                mix[0] += velocity * body;
                mix[1] -= velocity * body;
            }
        }
        Some(mix.map(|x| x as f32))
    };
    let mut peaks = [(0_f32, 0_i64); 3];
    let mut stream = Renderer::new(rate, speed)?;
    let mut chunk = [[0.; 2]; BLOCK];
    while (stream.produced as i64) < expected[2] + 2048 {
        let first = stream.produced;
        ensure!(
            stream.block(source, &mut chunk)?,
            "Sonde d’attaque interrompue"
        );
        for (i, frame) in chunk.iter().enumerate() {
            let at = (first + i as u64) as i64;
            let peak = frame[0].abs().max(frame[1].abs());
            for (p, target) in peaks.iter_mut().zip(expected) {
                if (target - at).abs() < 2048 && peak > p.0 {
                    *p = (peak, at);
                }
            }
        }
    }
    ensure!(
        peaks.iter().all(|(p, _)| *p > 0.15),
        "Attaque du mélange absente"
    );
    Ok(std::array::from_fn(|i| peaks[i].1 - expected[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qualification_rejects_offset_detuning_and_insufficient_reserve() {
        let mut c = Check {
            speed: 0.75,
            hz: TONES,
            marker_errors: [1, 0, -1],
            mixed_errors: [0; 3],
            max_deficit: 4095,
            first_input: 2304,
            attack_frames: 0,
            output_frames: 48000,
        };
        assert_eq!(verdict(&c), Ok(()));
        c.marker_errors[1] = -2;
        assert!(verdict(&c).unwrap_err().contains("trame"));
        c.marker_errors[1] = 0;
        c.mixed_errors[1] = 2;
        assert!(verdict(&c).unwrap_err().contains("trame"));
        c.mixed_errors[1] = 0;
        c.hz[0] += 1.;
        assert!(verdict(&c).unwrap_err().contains("Hz"));
        c.hz = TONES;
        c.max_deficit += 1;
        assert!(verdict(&c).unwrap_err().contains("réserve"));
        assert!(ready(96_000).is_err());
    }
    #[test]
    #[ignore = "Banc natif Rubber Band 4, aucun périphérique audio"]
    fn native_live_path_meets_tonal_and_transient_thresholds() {
        for rate in [44_100, 48_000] {
            let report = Qualification::run(rate);
            println!("{}", serde_json::to_string(&report).unwrap());
            assert!(report.available, "{} · {}", report.reason, report.detail);
            assert_eq!(report.checks.len(), 9);
        }
    }
}
