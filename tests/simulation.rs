//! The installed CLI must keep its two diagnostic buses isolated at every speed.
use anyhow::Result;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

#[test]
fn license_is_available_offline_without_an_audio_session() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let output = Command::new(env!("CARGO_BIN_EXE_genvirtual-dj"))
        .current_dir(dir.path())
        .env("XDG_DATA_HOME", dir.path())
        .arg("--license")
        .output()?;
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout)?;
    assert!(text.contains(env!("CARGO_PKG_VERSION")));
    assert!(text.contains("GPL-3.0-or-later"));
    assert!(text.ends_with(include_str!("../LICENSE")));
    assert!(dir.path().read_dir()?.next().is_none());
    Ok(())
}

fn signal(file: &Path, right: bool, rate: u32, onset: usize) -> Result<()> {
    let mut wav = hound::WavWriter::create(
        file,
        hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for n in 0..rate as usize {
        let v: i16 = if n >= onset { 8192 } else { 0 };
        wav.write_sample(if right { 0 } else { v })?;
        wav.write_sample(if right { v } else { 0 })?;
    }
    wav.finalize()?;
    Ok(())
}
fn render(root: &Path, input: &Value, name: &str, success: bool) -> Result<()> {
    let path = root.join("cas.json");
    fs::write(&path, serde_json::to_vec(input)?)?;
    let result = Command::new(env!("CARGO_BIN_EXE_genvirtual-dj"))
        .args(["simulate", "--case"])
        .arg(&path)
        .arg("--out")
        .arg(root.join(name))
        .output()?;
    assert_eq!(
        result.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}
#[test]
fn same_master_with_b_on_phones_or_unavailable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = dir.path();
    signal(&p.join("Été A.wav"), false, 44100, 0)?;
    signal(&p.join("Platine B.wav"), true, 48000, 512)?;
    let mut case = json!({
        "schema":1,"sampleRate":48000,"quantum":128,"mode":"master_and_pfl",
        "master":[3,4],"headphones":[1,2],"reference":"A","crossfader":0,
        "decks":[
            {"id":"A","path":"Été A.wav","rate":44100,"bpm":120,"firstBeat":0,"v":1,"volume":1,"pfl":false},
            {"id":"B","path":"Platine B.wav","rate":48000,"bpm":128,"firstBeat":512,"v":1,"volume":1,"pfl":true}
        ],
        "request":{"action":"sync_and_launch","deck":"B","requestedFrame":23940,"blockStart":23936}
    });
    render(p, &case, "essai", true)?;
    let report: Value = serde_json::from_slice(&fs::read(p.join("essai/report.json"))?)?;
    assert_eq!(report["launchFrame"], 24000);
    assert_eq!(report["offsetInBlock"], 64);
    assert_eq!(report["firstSignal"], json!([0, null, null, 24000]));
    assert_eq!(report["speedB"], 0.9375);
    assert_eq!(report["underruns"], json!([0, 0]));
    let master = fs::read(p.join("essai/master.wav"))?;
    render(p, &case, "essai", false)?;
    assert_eq!(master, fs::read(p.join("essai/master.wav"))?);
    case["master"] = json!([1, 2]);
    render(p, &case, "overlap", false)?;
    assert!(!p.join("overlap").exists());
    case["headphones"] = json!([3, 4]);
    render(p, &case, "standard", true)?;
    for bus in ["master.wav", "headphones.wav"] {
        assert_eq!(
            fs::read(p.join("essai").join(bus))?,
            fs::read(p.join("standard").join(bus))?
        );
    }
    case["mode"] = json!("master_only");
    case["headphones"] = Value::Null;
    render(p, &case, "stéréo", true)?;
    assert_eq!(master, fs::read(p.join("stéréo/master.wav"))?);
    assert!(
        hound::WavReader::open(p.join("stéréo/headphones.wav"))?
            .samples::<f32>()
            .all(|v| v.unwrap() == 0.)
    );
    Ok(())
}
