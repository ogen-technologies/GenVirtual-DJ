//! Verrou tonal. L'API Rubber Band reste confinée aux workers de mesure et de
//! lecture. Une voie directe reste disponible quelle que soit sa santé.
mod live;
mod qualification;
mod renderer;
use anyhow::{Context, Result, ensure};
use libloading::Library;
pub(crate) use live::{KeyWorker, install};
pub use qualification::{Qualification, qualification};
use serde::Serialize;
use std::{
    ffi::{c_int, c_uint, c_void},
    thread,
};

const RATE: usize = 48_000;
const BLOCK: usize = 128;
const LENGTH: usize = 3 * RATE;
const MARKER: usize = RATE / 4;
const TONES: [f64; 2] = [440., 660.];
type Planar = [[f32; BLOCK]; 2];

#[derive(Debug, Serialize)]
pub struct Probe {
    pub speed: f64,
    pub duration_ratio: f64,
    pub pad_input: usize,
    pub discard_output: usize,
    pub input_to_first_usable: usize,
    pub max_input_gap: usize,
    pub max_output_deficit: usize,
    pub max_available: usize,
    pub final_batch: usize,
    pub calls_without_output: usize,
    pub max_required: usize,
    pub raw_output: usize,
    pub retained: usize,
    pub marker_error: i64,
    pub hz: [f64; 2],
}

/// Une invocation attend la fin de son worker. À appeler exclusivement à
/// partir d'un test ou d'une commande de diagnostic, jamais dans JACK ou Qt.
pub fn probe(speed: f64) -> Result<Probe> {
    ensure!((0.5..=2.).contains(&speed), "Vitesse de mesure invalide");
    thread::Builder::new()
        .name("mesure-rubberband".into())
        .spawn(move || {
            let mut stretch = Native::new(speed)?;
            measure(&mut stretch, speed)
        })?
        .join()
        .map_err(|_| anyhow::anyhow!("Arrêt du worker de mesure"))?
}

trait Stretch {
    fn setup(&self) -> (usize, usize);
    fn required(&self) -> usize;
    fn process(&mut self, data: &Planar, n: usize, end: bool);
    fn available(&self) -> i32;
    fn retrieve(&mut self, out: &mut Planar, n: usize) -> usize;
}

type Handle = *mut c_void;
type Create = unsafe extern "C" fn(c_uint, c_uint, c_int, f64, f64) -> Handle;
type Query = unsafe extern "C" fn(Handle) -> c_uint;

struct Native {
    state: Handle,
    delete: unsafe extern "C" fn(Handle),
    pad: Query,
    delay: Query,
    required: Query,
    process: unsafe extern "C" fn(Handle, *const *const f32, c_uint, c_int),
    available: unsafe extern "C" fn(Handle) -> c_int,
    retrieve: unsafe extern "C" fn(Handle, *const *mut f32, c_uint) -> c_uint,
    _library: Library,
}

impl Native {
    fn new(speed: f64) -> Result<Self> {
        Self::at_rate(RATE as u32, speed)
    }

    fn at_rate(rate: u32, speed: f64) -> Result<Self> {
        ensure!(
            matches!(rate, 44_100 | 48_000) && (0.5..=2.).contains(&speed),
            "Paramètres Rubber Band invalides"
        );
        const REALTIME: i32 = 0x1;
        const NO_THREADS: i32 = 0x0001_0000;
        const WINDOW_SHORT: i32 = 0x0010_0000;
        const TOGETHER: i32 = 0x1000_0000;
        const FINER: i32 = 0x2000_0000;
        let flags = REALTIME | NO_THREADS | WINDOW_SHORT | TOGETHER | FINER;
        // SAFETY: ABI C v3 de rubberband-c.h 4.0, signatures et constantes
        // vérifiées. Résoudre toutes les fonctions avant la création et garder
        // la bibliothèque chargée pendant toute la durée de vie de l'état.
        unsafe {
            let lib = Library::new("librubberband.so.3").context("Rubber Band 4 indisponible")?;
            let create = *lib.get::<Create>(b"rubberband_new\0")?;
            let version = *lib
                .get::<unsafe extern "C" fn(Handle) -> c_int>(b"rubberband_get_engine_version\0")?;
            let limit = *lib.get::<Query>(b"rubberband_get_process_size_limit\0")?;
            let set_max = *lib.get::<unsafe extern "C" fn(Handle, c_uint)>(
                b"rubberband_set_max_process_size\0",
            )?;
            let native = Self {
                delete: *lib.get(b"rubberband_delete\0")?,
                pad: *lib.get(b"rubberband_get_preferred_start_pad\0")?,
                delay: *lib.get(b"rubberband_get_start_delay\0")?,
                required: *lib.get(b"rubberband_get_samples_required\0")?,
                process: *lib.get(b"rubberband_process\0")?,
                available: *lib.get(b"rubberband_available\0")?,
                retrieve: *lib.get(b"rubberband_retrieve\0")?,
                state: create(rate, 2, flags, speed.recip(), 1.),
                _library: lib,
            };
            ensure!(
                !native.state.is_null(),
                "Création de Rubber Band impossible"
            );
            ensure!(version(native.state) == 3, "Moteur R3 indisponible");
            ensure!(
                limit(native.state) >= BLOCK as u32,
                "Capacité native insuffisante"
            );
            set_max(native.state, BLOCK as u32);
            Ok(native)
        }
    }
}

impl Stretch for Native {
    fn setup(&self) -> (usize, usize) {
        // SAFETY: état initialisé, non partagé, lu dans son worker propriétaire.
        unsafe {
            (
                (self.pad)(self.state) as usize,
                (self.delay)(self.state) as usize,
            )
        }
    }

    fn required(&self) -> usize {
        // SAFETY: interrogation synchrone avant process sur le même thread.
        unsafe { (self.required)(self.state) as usize }
    }

    fn process(&mut self, data: &Planar, n: usize, end: bool) {
        let ptrs = data.each_ref().map(|channel| channel.as_ptr());
        // SAFETY: deux plans de BLOCK trames lisibles sans mutation, prêtés
        // au moteur propriétaire jusqu'au retour de l'appel synchrone.
        unsafe {
            (self.process)(
                self.state,
                ptrs.as_ptr(),
                n.min(BLOCK) as u32,
                i32::from(end),
            );
        }
    }

    fn available(&self) -> i32 {
        // SAFETY: interrogation entre deux appels sur le worker propriétaire.
        unsafe { (self.available)(self.state) }
    }

    fn retrieve(&mut self, out: &mut Planar, n: usize) -> usize {
        let ptrs = out.each_mut().map(|channel| channel.as_mut_ptr());
        // SAFETY: deux plans disjoints et exclusifs de BLOCK trames. La
        // bibliothèque ne conserve pas ces pointeurs après le retour.
        unsafe { (self.retrieve)(self.state, ptrs.as_ptr(), n.min(BLOCK) as u32) as usize }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        if !self.state.is_null() {
            // SAFETY: dernier usage dans le thread de création, avant de
            // décharger la bibliothèque. Aucun autre propriétaire.
            unsafe {
                (self.delete)(self.state);
            }
        }
    }
}

/// Estime la période entre les premiers et derniers passages ascendants par
/// zéro de la fenêtre stationnaire, avec interpolation de chaque passage.
#[derive(Default)]
struct Tone {
    last: f32,
    count: usize,
    first: f64,
    end: f64,
}

impl Tone {
    fn observe(&mut self, frame: usize, x: f32) {
        if x >= 0. && self.last < 0. {
            let crossing = frame as f64 - f64::from(x) / (f64::from(x) - f64::from(self.last));
            if self.count == 0 {
                self.first = crossing;
            }
            self.end = crossing;
            self.count += 1;
        }
        self.last = x;
    }

    fn frequency(&self) -> Result<f64> {
        self.frequency_at(RATE as u32)
    }

    fn frequency_at(&self, rate: u32) -> Result<f64> {
        ensure!(
            self.count >= 2 && self.end > self.first,
            "Signal périodique absent"
        );
        Ok((self.count - 1) as f64 * rate as f64 / (self.end - self.first))
    }
}

fn signal(at: usize, hz: f64) -> f32 {
    if at == MARKER {
        0.25
    } else if at < RATE / 2 {
        0.
    } else {
        0.125 * (std::f64::consts::TAU * hz * at as f64 / RATE as f64).sin() as f32
    }
}

fn measure(stretch: &mut impl Stretch, speed: f64) -> Result<Probe> {
    let (pad, delay) = stretch.setup();
    ensure!(pad <= RATE && delay <= RATE, "Amorce ou retard excessif");
    let target = (LENGTH as f64 / speed).round() as usize;
    let limit = 2 * LENGTH + 2 * RATE;
    let mut raw = 0usize;
    let mut retained = 0usize;
    let mut max_available = 0;
    let mut final_batch = 0;
    let mut max_required = 0;
    let mut max_deficit = 0;
    let mut max_gap = 0;
    let mut empty = 0;
    let mut first = None;
    let mut previous = 0;
    let mut marker = (0_f32, 0);
    let mut tones = [Tone::default(), Tone::default()];
    let mut out = [[0.; BLOCK]; 2];
    let mut finished = false;
    let mut consumed = 0;
    while consumed < pad + LENGTH {
        let mut input = [[0.; BLOCK]; 2];
        let n = BLOCK.min(pad + LENGTH - consumed);
        for (c, channel) in input.iter_mut().enumerate() {
            for (i, sample) in channel[..n].iter_mut().enumerate() {
                if let Some(at) = (consumed + i).checked_sub(pad) {
                    *sample = signal(at, TONES[c]);
                }
            }
        }
        consumed += n;
        let end = consumed == pad + LENGTH;
        let source = consumed.saturating_sub(pad);
        max_required = max_required.max(stretch.required());
        stretch.process(&input, n, end);
        let before = raw;
        loop {
            let available = stretch.available();
            if available == -1 {
                ensure!(end, "Fin native prématurée");
                finished = true;
                break;
            }
            ensure!(
                available >= 0 && available as usize <= limit - raw,
                "Disponibilité native invalide"
            );
            if available == 0 {
                break;
            }
            if !end {
                max_available = max_available.max(available as usize);
            }
            let wanted = BLOCK.min(available as usize);
            let got = stretch.retrieve(&mut out, wanted);
            ensure!(
                (1..=wanted).contains(&got),
                "Lecture native sans progrès ou hors limites"
            );
            for (&left, &right) in out[0][..got].iter().zip(&out[1][..got]) {
                let at = raw;
                raw += 1;
                ensure!(left.is_finite() && right.is_finite(), "Sortie non finie");
                if at < delay || retained == target {
                    continue;
                }
                first.get_or_insert(source);
                let x = left.abs();
                if retained < target / 8 && x > marker.0 {
                    marker = (x, retained);
                }
                if (target / 4..3 * target / 4).contains(&retained) {
                    tones[0].observe(retained, left);
                    tones[1].observe(retained, right);
                }
                retained += 1;
            }
        }
        if before == raw {
            empty += 1;
        }
        if end {
            final_batch = raw - before;
        }
        if raw > before && retained > 0 && !end {
            if previous > 0 {
                max_gap = max_gap.max(source - previous);
            }
            previous = source;
        }
        let due = (source as f64 / speed).ceil() as usize;
        max_deficit = max_deficit.max(due.saturating_sub(retained));
    }
    ensure!(finished, "Vidage du moteur incomplet");
    ensure!(
        retained == target,
        "Sortie trop courte après compensation ({retained}/{target})"
    );
    ensure!(marker.0 > 0.001, "Impulsion de calage absente");
    Ok(Probe {
        speed,
        duration_ratio: speed.recip(),
        pad_input: pad,
        discard_output: delay,
        input_to_first_usable: first.context("Aucune sortie disponible")?,
        max_input_gap: max_gap,
        max_output_deficit: max_deficit,
        max_available,
        final_batch,
        calls_without_output: empty,
        max_required,
        raw_output: raw,
        retained,
        marker_error: marker.1 as i64 - (MARKER as f64 / speed).round() as i64,
        hz: [tones[0].frequency()?, tones[1].frequency()?],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bypass {
        block: Planar,
        offset: usize,
        len: usize,
        end: bool,
        chunk: usize,
    }

    impl Bypass {
        fn new(chunk: usize) -> Self {
            Self {
                block: [[0.; BLOCK]; 2],
                offset: 0,
                len: 0,
                end: false,
                chunk,
            }
        }
    }

    impl Stretch for Bypass {
        fn setup(&self) -> (usize, usize) {
            (15, 15)
        }
        fn required(&self) -> usize {
            BLOCK
        }
        fn process(&mut self, data: &Planar, n: usize, end: bool) {
            self.block = *data;
            self.offset = 0;
            self.len = if end { BLOCK } else { n };
            self.end = end;
        }
        fn available(&self) -> i32 {
            if self.offset == self.len && self.end {
                -1
            } else {
                (self.len - self.offset) as i32
            }
        }
        fn retrieve(&mut self, out: &mut Planar, n: usize) -> usize {
            let n = n.min(self.chunk);
            for (dest, src) in out.iter_mut().zip(&self.block) {
                dest[..n].copy_from_slice(&src[self.offset..self.offset + n]);
            }
            self.offset += n;
            n
        }
    }

    #[test]
    fn simulates_partial_retrieval_and_crops_padded_tail() {
        let report = measure(&mut Bypass::new(29), 1.).unwrap();
        assert_eq!(report.marker_error, 0);
        assert_eq!(report.retained, LENGTH);
        assert_eq!(report.raw_output, LENGTH + BLOCK);
        assert_eq!(report.max_available, BLOCK);
        assert_eq!(report.input_to_first_usable, BLOCK - 15);
        assert_eq!(report.max_output_deficit, 0);
        for (detected, hz) in report.hz.into_iter().zip(TONES) {
            assert!((detected - hz).abs() < 0.001);
        }
    }

    #[test]
    fn rejects_no_progress_and_invalid_speed_before_opening_library() {
        assert!(measure(&mut Bypass::new(0), 1.).is_err());
        for speed in [0., f64::INFINITY, f64::NAN, -1.] {
            assert!(probe(speed).is_err());
        }
    }

    #[test]
    #[ignore = "Nécessite librubberband.so.3, aucun périphérique audio"]
    fn native_stereo_pitch_stays_stable() {
        for run in 0..5 {
            let mut speeds = [0.9375, 1.0, 1.0625];
            if run % 2 == 1 {
                speeds.reverse();
            }
            for speed in speeds {
                let report = probe(speed).unwrap();
                println!(
                    "passage {} {}",
                    run + 1,
                    serde_json::to_string(&report).unwrap()
                );
                for (observed, expected) in report.hz.into_iter().zip(TONES) {
                    assert!(
                        (observed - expected).abs() < 1.0,
                        "Fréquence {observed} au lieu de {expected}"
                    );
                }
                assert!(report.marker_error.unsigned_abs() <= BLOCK as u64);
            }
        }
    }
}
