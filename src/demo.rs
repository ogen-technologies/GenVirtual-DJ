//! Two self-contained eight-bar rhythm exercises. The grid comes from the
//! integer sample clock, so even the demonstration needs no media download.
use gv_core::Source;
use gv_media::{Prepared, Track};
use std::f32::consts::TAU;

pub const IDS: [&str; 2] = ["demo-a", "demo-b"];
pub fn track(i: usize) -> Track {
    Track {
        id: IDS[i].into(),
        tags: vec![],
        entry: None,
        version: 0,
        title: ["Ligne d’azur", "Orbite chaude"][i].into(),
        artist: "GenVirtual DJ".into(),
        bpm: [120., 128.][i],
        key: "La min".into(),
        energy: [0.69, 0.83][i],
        confidence: 1.,
        favorite: false,
        duration: [16., 15.][i],
        missing: false,
        path: Default::default(),
    }
}

pub fn prepare(i: usize) -> Prepared {
    let meta = track(i);
    let period = [24_000, 22_500][i];
    let mut samples = Vec::with_capacity(period * 32);
    let mut random = 0xf137_1127u32;
    let mut last = 0.;
    let mut wave = vec![0f32; 8192];
    let env = |t: f32, k: f32| (-t * k).exp() * (t * 600.).min(1.);
    for frame in 0..period * 32 {
        let beat = frame / period;
        let t = (frame % period) as f32 / 48_000.;
        let step = (frame * 4 / period) % 4;
        let u = ((frame * 4) % period) as f32 / 192_000.;
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        let noise = random as i32 as f32 / (i32::MAX as f32);
        let bright = noise - last;
        last = noise;
        let kick = if beat % 16 == 15 && i == 0 {
            0.
        } else {
            (TAU * ((48. + 6. * i as f32) * t + 2.65 * (1. - (-t * 52.).exp()))).sin()
                * env(t, 15.)
                * 0.68
        };
        let clap = if beat % 2 == 1 {
            noise * env(t, 19.) * 0.17 + bright * env(t, 65.) * 0.1
        } else {
            0.
        };
        let hat = bright
            * env(u, if step == 2 { 42. } else { 115. })
            * (if step == 2 {
                0.12
            } else if (beat + step + i).is_multiple_of(3) {
                0.066
            } else {
                0.025
            });
        let bass_hz = if (beat / 4 + i) % 4 == 3 { 82.407 } else { 55. };
        let phase = u * TAU * bass_hz;
        let bass = if beat % 8 == 7 || (step + i).is_multiple_of(3) {
            0.
        } else {
            (phase.sin() + 0.26 * (phase * 2.).sin()) * env(u, 19.) * 0.34
        };
        let bell = if (beat * 4 + step + 3 * i) % 7 < 2 {
            let freq = [220., 329.63, 440., 523.25][(beat / 2 + i) % 4];
            (u * TAU * freq).sin() * env(u, 24.) * 0.105
        } else {
            0.
        };
        let mono = kick + clap + bass;
        let fade = ((period * 32 - frame) as f32 / 250.).min(1.) * 0.76;
        let stereo = [
            (mono + hat * 0.72 + bell) * fade,
            (mono + hat + bell * 0.55) * fade,
        ];
        let k = frame * wave.len() / (period * 32);
        wave[k] = wave[k].max(stereo[0].abs()).max(stereo[1].abs());
        samples.push(stereo);
    }
    let mut source = Source::from_samples(samples, 48_000, meta.bpm);
    for j in 0..4 {
        source.cues[j] = Some((j * 8 * period) as f64);
    }
    Prepared {
        preparation: gv_media::Preparation::from_source(&source, meta.key.clone()),
        source,
        wave,
        track: meta,
    }
}
