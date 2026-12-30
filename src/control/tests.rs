use super::*;
use std::fs;

mod persistence;

#[track_caller]
fn tick(c: &mut Control, condition: impl Fn(&Control) -> bool) {
    let start = Instant::now();
    loop {
        c.poll();
        if condition(c) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "Session en attente · {}",
            c.notice
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn wav(root: &std::path::Path) -> Result<PathBuf> {
    let p = root.join("Été & reflet #1.wav");
    let mut wav = hound::WavWriter::create(
        &p,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for _ in 0..192_000 {
        wav.write_sample(8192_i16)?;
        wav.write_sample(0_i16)?;
    }
    wav.finalize()?;
    Ok(p)
}
fn ready(c: &Control, i: usize) -> bool {
    let slot = &c.slots[i];
    !slot.loading && slot.media.is_some() && slot.active == c.session.snapshot.stamps[i].generation
}

#[test]
fn edits_survive_reopening_and_the_set_never_rearms() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = wav(dir.path())?;
    let original = fs::read(&p)?;
    let data = dir.path().join("données");
    let mut c = Control::new(data.clone(), false, false)?;
    let url = format!(
        "file://{}/%C3%89t%C3%A9%20%26%20reflet%20%231.wav",
        dir.path().display()
    );
    assert_eq!(local(&url)?, p);
    assert!(local("file://remote.invalid/audio.wav").is_err());
    c.command("open", 0, 0., &url)?;
    tick(&mut c, |c| ready(c, 0) && c.tracks.len() == 1);
    let id = c.slots[0].id().to_owned();
    c.command("queue", 0, 0., &id)?;
    c.command("favorite", 0, 0., &id)?;
    c.command("bpm", 0, 123., "")?;
    tick(&mut c, |c| {
        c.slots[0].media.as_ref().unwrap().source.bpm == 123.
    });
    assert!(!c.slots[0].bar_approved);
    c.command("first", 0, 1200., "")?;
    tick(&mut c, |c| c.slots[0].bar_approved);
    c.command("seek", 0, 24000., "")?;
    tick(&mut c, |c| c.session.snapshot.state.decks[0].pos == 24000.);
    c.command("setHot", 0, 5., "")?;
    tick(&mut c, |c| {
        c.slots[0].media.as_ref().unwrap().source.cues[5] == Some(24000.)
    });
    c.command("clearHot", 0, 5., "")?;
    tick(&mut c, |c| {
        c.slots[0].media.as_ref().unwrap().source.cues[5].is_none()
    });
    c.command("undo", 0, 0., "")?;
    tick(&mut c, |c| {
        c.slots[0].media.as_ref().unwrap().source.cues[5] == Some(24000.)
    });
    assert!(
        ready(&c, 0),
        "Une révision publiée doit être immédiatement utilisable"
    );
    c.command("play", 0, 0., "")?;
    tick(&mut c, |c| {
        c.session.snapshot.live[0] && c.history.len() == 1
    });
    assert!(c.command("open", 0, 1., &url).is_err());
    c.command("save", 0, 0., "")?;
    tick(&mut c, |c| c.notice.contains("révision 1"));
    assert!(c.command("restore", 0, 0., "").is_err());
    drop(c);
    let mut c = Control::new(data, false, false)?;
    // A replacement session only becomes idle after the first audio cycle.
    // The test can otherwise issue restore before the clock thread starts.
    tick(&mut c, |c| c.session.remote.idle());
    c.command("restore", 0, 0., "")?;
    tick(&mut c, |c| ready(c, 0));
    assert!(c.disarmed && c.session.jack().is_none());
    assert!(c.command("play", 0, 0., "").is_err());
    assert_eq!(c.history, c.queue);
    assert_eq!(c.queue, vec![id.clone()]);
    let d = c.session.snapshot.state.decks[0];
    assert_eq!(
        (d.bpm, d.first, d.cues[5], d.playing),
        (123., 1200., Some(24000.), false)
    );
    assert!(c.slots[0].media.as_ref().unwrap().track.favorite);
    assert_eq!(fs::read(&p)?, original);
    // A missing file must not discard the audio already loaded into memory.
    fs::rename(&p, p.with_extension("déplacé"))?;
    // A visible deck and an idle driver are separate acknowledgements.
    tick(&mut c, |c| c.session.remote.idle());
    c.command("disconnect", 0, 0., "")?;
    tick(&mut c, |c| ready(c, 0));
    c.command("play", 0, 0., "")?;
    tick(&mut c, |c| c.session.snapshot.live[0]);
    c.command("load", 1, 0., &id)?;
    tick(&mut c, |c| !c.slots[1].loading && c.error);
    assert!(c.session.snapshot.live[0]);
    assert!(c.slots[1].media.is_none());
    Ok(())
}

#[test]
fn local_folder_and_manual_loop_during_master_capture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = wav(dir.path())?;
    let mut c = Control::new(dir.path().join("state"), false, false)?;
    c.command("open", 0, 0., p.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    c.command("curve", 0, 1., "")?;
    c.command("loopIn", 0, 0., "")?;
    tick(&mut c, |c| {
        c.session.snapshot.state.decks[0].loop_in.is_some()
    });
    c.command("seek", 0, 24000., "")?;
    c.command("loopOut", 0, 0., "")?;
    tick(&mut c, |c| {
        c.session.snapshot.state.decks[0].loop_beats > 0.
    });
    assert!(c.session.snapshot.state.sharp);
    c.command("play", 0, 0., "")?;
    tick(&mut c, |c| c.session.snapshot.state.decks[0].pos > 2000.);
    let recording = dir.path().join("prise.wav");
    c.command("record", 0, 0., recording.to_str().unwrap())?;
    let scan = dir.path().join("playlist");
    fs::create_dir(&scan)?;
    fs::copy(&p, scan.join("moved.wav"))?;
    fs::write(scan.join("cassé.wav"), b"RIFF")?;
    let frame = c.session.snapshot.state.frame;
    c.command("import", 0, 0., scan.to_str().unwrap())?;
    tick(&mut c, |c| {
        c.notice.contains("Erreurs 1") && c.session.snapshot.state.frame > frame + 9600
    });
    assert!(c.session.snapshot.live[0]);
    assert_eq!(c.session.snapshot.state.decks[0].underruns, 0);
    c.command("record", 0, 0., "")?;
    tick(&mut c, |c| !c.session.recorder.active());
    let mut reader = hound::WavReader::open(recording)?;
    assert!(reader.duration() > 0);
    let mut seen = false;
    for (n, v) in reader.samples::<f32>().enumerate() {
        let value = v?;
        if n % 2 == 1 {
            assert_eq!(value, 0.);
        } else if value > 0. {
            seen = true;
        }
    }
    assert!(seen);
    Ok(())
}

#[test]
#[ignore = "Local performance experiment using five pre-indexed WAV files"]
fn indexed_wav_to_first_master_sample() -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let dir = tempfile::tempdir()?;
    let mut ids = Vec::new();
    {
        std::fs::create_dir_all(dir.path().join("v2/sets"))?;
        let mut library = gv_media::Library::open(&dir.path().join("v2/library.sqlite"))?;
        for i in 0..5 {
            let folder = dir.path().join(format!("Source {i}"));
            fs::create_dir(&folder)?;
            let path = wav(&folder)?;
            let mut file = fs::OpenOptions::new().write(true).open(&path)?;
            file.seek(SeekFrom::End(-2))?;
            file.write_all(&(i as i16).to_le_bytes())?;
            file.sync_all()?;
            let media = gv_media::prepare(&path)?;
            library.index(&media)?;
            ids.push(media.track.id);
        }
    }
    let mut c = Control::new(dir.path().to_owned(), false, false)?;
    tick(&mut c, |c| c.total == 5);
    for pass in 0..6 {
        let mut times = vec![];
        for j in 0..5 {
            let index = if pass % 2 == 0 { j } else { 4 - j };
            let before = Instant::now();
            c.command("load", 0, 0., &ids[index])?;
            tick(&mut c, |c| ready(c, 0));
            assert_eq!(c.slots[0].id(), ids[index]);
            c.command("play", 0, 0., "")?;
            tick(&mut c, |c| {
                c.session.snapshot.live[0] && c.session.snapshot.master[0] > 0.
            });
            times.push(before.elapsed().as_micros());
            c.command("stop", 0, 0., "")?;
            tick(&mut c, |c| {
                !c.session.snapshot.live[0] && c.session.snapshot.master[0] == 0.
            });
        }
        println!("WAV_US {times:?}");
    }
    Ok(())
}

fn preview_ready(c: &Control) -> bool {
    let slot = &c.slots[2];
    !slot.loading
        && slot.media.is_some()
        && slot.active == c.session.snapshot.preview_stamp.generation
}

#[test]
fn edit_same_title_while_both_decks_play_without_publishing_to_either() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = wav(dir.path())?;
    let mut c = Control::new(dir.path().join("data"), false, false)?;
    c.command("open", 0, 0., path.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("load", 1, 0., &id)?;
    tick(&mut c, |c| ready(c, 1));
    for i in 0..2 {
        c.command("play", i, 0., "")?;
    }
    c.command("pfl", 1, 0., "")?;
    c.command("previewLoad", 0, 1., &id)?;
    tick(&mut c, |c| {
        preview_ready(c) && c.session.snapshot.state.preview.playing
    });
    let s = c.session.snapshot.state;
    assert!(s.decks.iter().all(|d| d.playing));
    assert!(s.decks[1].pfl);
    assert_eq!(s.preview.gain, 0.5);
    c.command("previewGain", 0, 0.3, "")?;
    c.command("previewPlay", 0, 0., "")?;
    tick(&mut c, |c| !c.session.snapshot.state.preview.playing);
    c.command("previewSeek", 0, 48_000., "")?;
    tick(&mut c, |c| c.session.snapshot.state.preview.pos == 48_000.);
    // A flat signal in the middle of a title must not be interpreted as
    // an onset on the left border of the analysis window.
    assert!(c.command("previewSuggest", 0, 48_000., "").is_err());
    c.command("previewGrid", 0, 120., "0")?;
    c.command("previewAnchor", 0, 0., "0")?;
    assert!(c.command("previewSave", 0, 0., "").is_err());
    c.command("previewAnchor", 0, 96_000., "4")?;
    c.command("previewAnchor", 0, 188_000., "8")?;
    c.command("previewLoop", 0, 4., "")?;
    tick(&mut c, |c| {
        c.session.snapshot.state.preview.loop_range.is_some()
    });
    c.command("previewRange", 0, 1., "Break")?;
    c.command("previewSetHot", 0, 6., "")?;
    c.command("previewKey", 0, 0., "Am")?;
    c.command("previewTags", 0, 0., "début, jazz, jazz")?;
    c.command("previewUndo", 0, 0., "")?;
    assert!(c.editor.draft.tags.is_empty());
    c.command("previewRedo", 0, 0., "")?;
    c.command("previewSave", 0, 0., "")?;
    tick(&mut c, |c| !c.dirty() && c.writes.is_empty());
    let saved = &c.editor.draft;
    assert_eq!(saved.loops[1].as_ref().unwrap().end, 142_000.);
    assert_eq!(saved.tags, ["début", "jazz"]);
    assert_eq!(saved.cues[6], Some(48_000.));
    assert!(
        c.slots[..2]
            .iter()
            .all(|slot| slot.media.as_ref().unwrap().preparation.version != saved.version)
    );
    assert!(
        c.session
            .snapshot
            .state
            .decks
            .iter()
            .all(|d| d.playing && d.cues[6].is_none())
    );
    assert!(c.command("previewApply", 0, 0., "").is_err());
    assert_eq!(c.history.len(), 1);
    c.command("stop", 0, 0., "")?;
    tick(&mut c, |c| c.session.remote.idle());
    c.command("previewApply", 1, 0., "")?;
    tick(&mut c, |c| {
        ready(c, 1) && c.session.snapshot.state.decks[1].cues[6].is_some()
    });
    c.command("recallRange", 1, 1., "")?;
    tick(&mut c, |c| {
        c.session.snapshot.state.decks[1].loop_range == Some((48_000., 142_000.))
    });
    assert!(c.session.snapshot.state.decks[0].cues[6].is_none());
    assert_eq!(c.session.snapshot.state.decks[1].underruns, 0);
    Ok(())
}

#[test]
fn freeze_order_duplicate_entries_and_immutable_preparation_after_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = wav(dir.path())?;
    let state = dir.path().join("data");
    let mut c = Control::new(state.clone(), false, false)?;
    c.command("open", 0, 0., path.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("listCreate", 0, 0., "Concert")?;
    tick(&mut c, |c| c.playlists.len() == 1);
    let list = c.playlists[0].id as f64;
    c.command("listAppend", 0, list, &id)?;
    c.command("listAppend", 0, list, &id)?;
    c.command("listQueue", 0, list, "")?;
    assert!(c.command("freeze", 0, 0., "Trop tôt").is_err());
    tick(&mut c, |c| c.queue.len() == 2);
    c.command("freeze", 0, 0., "Scène")?;
    tick(&mut c, Control::frozen);
    let concert = c.set.as_ref().unwrap().clone();
    assert!(c.command("save", 0, 0., "").is_err());
    assert!(c.command("queue", 0, 0., &id).is_err());
    assert!(c.command("setHot", 0, 0., "").is_err());
    c.command("saveAs", 0, 0., "Travail")?;
    tick(&mut c, |c| !c.frozen());
    c.command("bpm", 0, 136., "")?;
    tick(&mut c, |c| {
        c.slots[0].media.as_ref().unwrap().source.bpm == 136.
    });
    drop(c);
    let mut c = Control::new(state, false, false)?;
    tick(&mut c, |c| c.sets.len() == 2 && c.session.remote.idle());
    c.command("openSet", 0, 0., &concert.id)?;
    tick(&mut c, |c| ready(c, 0) && c.tracks.len() == 2);
    let p = &c.slots[0].media.as_ref().unwrap().preparation;
    assert_ne!(p.bpm, 136.);
    assert_eq!(p.version, concert.pins[&id]);
    assert!(c.disarmed && c.frozen());
    assert_eq!(c.queue, [id.clone(), id.clone()]);
    assert_ne!(c.tracks[0].entry, c.tracks[1].entry);
    c.command("open", 1, 0., path.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 1));
    assert_eq!(
        c.slots[1].media.as_ref().unwrap().preparation.version,
        concert.pins[&id]
    );
    Ok(())
}

#[test]
fn mixer_edges_are_ordered_even_without_an_intermediate_snapshot() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut c = Control::new(dir.path().into(), true, false)?;
    tick(&mut c, |c| ready(c, 0) && ready(c, 1));
    let pfl = c.session.snapshot.state.decks[1].pfl;
    for (name, value) in [("pfl", 0.), ("wet", 0.63), ("fx", 2.), ("pfl", 0.)] {
        c.command(name, 1, value, "")?;
    }
    let start = c.session.snapshot.state.frame;
    tick(&mut c, |c| c.session.snapshot.state.frame > start + 1024);
    let d = c.session.snapshot.state.decks[1];
    assert_eq!(d.pfl, pfl);
    assert_eq!((d.fx, d.wet), (2, 0.63));
    c.command("fx", 1, 4., "")?;
    c.command("wet", 1, 0.37, "")?;
    tick(&mut c, |c| c.session.snapshot.state.decks[1].wet == 0.37);
    assert_eq!(c.session.snapshot.state.decks[1].fx, 4);
    Ok(())
}

#[test]
fn launch_checks_the_reference_bar_and_preserves_a_live_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut c = Control::new(dir.path().join("data"), true, false)?;
    tick(&mut c, |c| ready(c, 0) && ready(c, 1));
    assert!(c.command("launchBeat", 0, 0., "").is_err());
    assert_eq!(c.reference, 0);
    c.command("stage", 0, 1., "")?;
    c.command("bpm", 1, 125., "")?;
    tick(&mut c, |c| !c.slots[1].bar_approved);
    c.command("play", 1, 0., "")?;
    tick(&mut c, |c| c.session.snapshot.state.decks[1].playing);
    let issues = c.sync_issues(0);
    assert!(issues.sync.is_none() && issues.beat.is_none());
    assert!(issues.bar.is_some_and(|s| s.contains("Premier temps")));
    assert!(c.command("launchBar", 0, 0., "").is_err());
    assert_eq!(c.reference, 0);
    c.command("first", 1, 0., "")?;
    tick(&mut c, |c| c.slots[1].bar_approved);
    assert_eq!(c.slots[1].media.as_ref().unwrap().preparation.bpm, 128.);
    c.command("launchBar", 0, 0., "")?;
    tick(&mut c, |c| c.session.snapshot.pending[0].is_some());
    assert_eq!(c.reference, 1);
    assert!(!c.quantize);
    let snapshot: Value = serde_json::from_str(&c.view().json)?;
    let launch = &snapshot["decks"][0]["pendingActions"][0];
    assert_eq!(launch["launch"], "bar");
    assert_eq!(launch["referenceFrame"], 92_160.);
    let seen = c.view().seen;
    let cancellation = || Intent {
        seen,
        serial: admission::sequence(),
        name: "cancelLaunch".into(),
        deck: 0,
        value: 0.,
        text: String::new(),
    };
    c.dispatch(cancellation());
    tick(&mut c, |c| {
        c.session.snapshot.pending[0].is_none() && c.notice.contains("annulé")
    });
    assert!(!c.error && !c.session.snapshot.state.decks[0].playing);
    c.command("launchBar", 0, 0., "")?;
    tick(&mut c, |c| c.session.snapshot.pending[0].is_some());
    let fresh = c.observation().launch(0)?.1;
    assert_ne!(fresh, seen.launch(0)?.1);
    assert!(c.admit(&cancellation()).is_err());
    assert_eq!(fresh, c.observation().launch(0)?.1);
    c.command("stop", 0, 0., "")?;
    Ok(())
}

#[test]
fn preview_cancel_blocks_late_autoplay_and_reports_without_private_paths() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut c = Control::new(dir.path().join("data"), true, false)?;
    tick(&mut c, |c| ready(c, 0) && ready(c, 1));
    c.command("previewLoad", 0, 1., demo::IDS[0])?;
    c.command("stop", 0, 0., "")?;
    let initial = c.session.snapshot.state.frame;
    tick(&mut c, |c| c.session.snapshot.state.frame > initial + 4800);
    assert!(!c.session.snapshot.state.preview.playing && !c.slots[2].loading);
    assert!(c.editor.autoplay.is_none());
    c.previous_jack = Some(json!({"mode":"jack","epoch":0,"jack":{"failed":true,"xruns":7}}));
    c.replace_session(None, false)?;
    let output = dir.path().join("mesures.json");
    c.command("report", 0, 0., output.to_str().unwrap())?;
    tick(&mut c, |c| c.reporting.is_none());
    let data = fs::read_to_string(&output)?;
    let report: Value = serde_json::from_str(&data)?;
    assert_eq!(report["mode"], "simulation");
    assert_eq!(report["previousJack"]["jack"]["xruns"], 7);
    assert!(report["previousJack"].get("previousJack").is_none());
    assert!(report["jack"].is_null() && !data.contains(dir.path().to_str().unwrap()));
    c.command("report", 0, 0., output.to_str().unwrap())?;
    tick(&mut c, |c| c.reporting.is_none());
    assert!(c.error);
    assert_eq!(fs::read_to_string(output)?, data);
    Ok(())
}

#[test]
fn remove_one_occurrence_and_unlock_after_a_missing_list() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut c = Control::new(dir.path().to_owned(), true, false)?;
    let [a, b] = demo::IDS;
    c.mode = "queue".into();
    c.queue = [a, b, a].map(String::from).to_vec();
    assert!(c.command("queue", 0, 2., a).is_err());
    c.command("queue", 0, 3., a)?;
    assert_eq!(c.queue, [a, b]);
    c.command("listQueue", 0, 999., "")?;
    tick(&mut c, |c| !c.queue_pending);
    assert_eq!(c.queue, [a, b]);
    Ok(())
}

#[test]
fn distant_preview_seek_on_paged_pcm_keeps_both_performing_readers_warm() -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let dir = tempfile::tempdir()?;
    // Extend the small PCM file sparsely beyond the 32 MiB decoded limit.
    let path = wav(dir.path())?;
    let data = 4_300_000u32 * 4;
    let mut file = fs::OpenOptions::new().write(true).open(&path)?;
    file.set_len(u64::from(data + 44))?;
    for (offset, bytes) in [(4, data + 36), (40, data)] {
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(&bytes.to_le_bytes())?;
    }
    drop(file);
    let mut c = Control::new(dir.path().join("data"), false, false)?;
    c.command("open", 0, 0., path.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("load", 1, 0., &id)?;
    c.command("previewLoad", 0, 0., &id)?;
    tick(&mut c, |c| ready(c, 1) && preview_ready(c));
    for i in 0..2 {
        c.command("play", i, 0., "")?;
    }
    tick(&mut c, |c| {
        c.session.snapshot.state.decks.iter().all(|d| d.playing)
    });
    let target = 4_200_000.;
    c.command("previewSeek", 0, target, "")?;
    tick(&mut c, |c| {
        c.slots[2]
            .media
            .as_ref()
            .unwrap()
            .source
            .pcm
            .get(target as usize)
            .is_some()
    });
    c.command("previewSeek", 0, target, "")?;
    tick(&mut c, |c| c.session.snapshot.state.preview.pos == target);
    let pos = c.session.snapshot.state.decks[0].pos;
    tick(&mut c, |c| {
        c.session.snapshot.state.decks[0].pos > pos + 4800.
    });
    for d in c.session.snapshot.state.decks {
        assert!(d.playing && d.pos < target && d.underruns == 0);
    }
    Ok(())
}

#[test]
fn live_edits_survive_crash_and_never_mutate_a_frozen_set() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = wav(dir.path())?;
    let profile = dir.path().join("live");
    let mut c = Control::new(profile.clone(), false, false)?;
    c.command("open", 0, 0., file.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("freeze", 0, 0., "Scène")?;
    tick(&mut c, Control::frozen);
    let version = c.set.as_ref().unwrap().pins[&id];
    c.command("stage", 0, 1., "")?;
    c.command("setHot", 0, 3., "")?;
    tick(&mut c, |c| c.safety.drafts.len() == 1);
    assert_eq!(c.slots[0].media.as_ref().unwrap().preparation.cues[3], None);
    assert_eq!(c.session.snapshot.state.decks[0].cues[3], Some(0.));
    c.checkpoint_now(false)?;
    c.safety.collect_journal()?;
    assert!(profile.join("v2/session.json").is_file());
    drop(c);
    let mut c = Control::new(profile.clone(), false, false)?;
    tick(&mut c, |c| {
        c.disarmed && ready(c, 0) && c.session.remote.idle()
    });
    assert!(c.frozen() && !c.session.snapshot.state.decks[0].playing);
    c.command("safetySetup", 0, 1., "")?;
    let token = c.safety_view()["drafts"][0]["token"].as_f64().unwrap();
    c.command("draftInspect", 0, token, "")?;
    tick(&mut c, |c| {
        !c.slots[PREVIEW].loading && c.session.remote.idle()
    });
    c.command("draftAdopt", 0, token, &version.to_string())?;
    tick(&mut c, |c| c.safety.drafts.is_empty());
    assert_eq!(c.editor.draft.cues[3], Some(0.));
    assert_eq!(c.set.as_ref().unwrap().pins[&id], version);
    assert_eq!(c.slots[0].media.as_ref().unwrap().preparation.cues[3], None);
    c.finish_safety();
    drop(c);
    let current = profile.join("v2/session.json");
    fs::write(current, b"{truncated")?;
    let mut c = Control::new(profile, false, false)?;
    c.safety.inspecting = true;
    assert!(
        c.safety_view()["warning"]
            .as_str()
            .unwrap()
            .contains("endommagé")
    );
    assert_eq!(c.safety_view()["resume"], true);
    Ok(())
}

#[test]
fn restored_preview_draft_is_compared_to_the_current_version() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = wav(dir.path())?;
    let profile = dir.path().join("preview");
    let mut c = Control::new(profile.clone(), false, false)?;
    c.command("open", 0, 0., file.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("previewLoad", 0, 0., &id)?;
    tick(&mut c, |c| c.slots[PREVIEW].id() == id);
    c.command("previewTags", 0, 0., "test, scène")?;
    c.finish_safety();
    drop(c);
    let mut c = Control::new(profile, false, false)?;
    c.safety.inspecting = true;
    let token = c.safety_view()["drafts"][0]["token"].as_f64().unwrap();
    tick(&mut c, |c| c.session.remote.idle());
    c.command("draftInspect", 0, token, "")?;
    tick(&mut c, |c| {
        c.slots[PREVIEW].id() == id && c.session.remote.idle()
    });
    let version = c.editor.draft.version.to_string();
    assert!(c.command("draftAdopt", 0, token, "0").is_err());
    c.command("draftAdopt", 0, token, &version)?;
    tick(&mut c, |c| c.safety.drafts.is_empty());
    assert_eq!(c.editor.draft.tags, ["test", "scène"]);
    c.command("previewAnalyse", 0, 0., "")?;
    tick(&mut c, |c| c.safety.analysis.is_some());
    assert!(!c.dirty());
    Ok(())
}

#[test]
fn closing_recorder_preserves_failure_across_a_driver_change() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut c = Control::new(dir.path().into(), false, false)?;
    let bad = dir.path().join("missing/prise.wav");
    c.safety.take = Some(bad.clone());
    assert!(c.start_take(bad.clone()).is_err());
    c.safety.take = None;
    c.command("record", 0, 0., bad.to_str().unwrap())?;
    c.replace_session(None, false)?;
    assert!(!c.safety.capture_error.is_empty());
    let good = dir.path().join("prise.wav");
    assert!(c.command("record", 0, 0., good.to_str().unwrap()).is_err());
    c.command("captureAck", 0, 0., "")?;
    c.command("record", 0, 0., good.to_str().unwrap())?;
    tick(&mut c, |c| {
        c.session.recorder.report()["accepted"].as_u64().unwrap() >= 128
    });
    c.replace_session(None, false)?;
    assert!(c.safety.capture_error.is_empty());
    assert!(hound::WavReader::open(good)?.duration() >= 128);
    Ok(())
}

#[test]
fn discarded_scene_changes_cannot_leak_into_the_next_common_cue() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = wav(dir.path())?;
    let mut c = Control::new(dir.path().join("concert"), false, false)?;
    c.command("open", 0, 0., file.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    c.command("safetySetup", 0, 1., "")?;
    c.command("stage", 0, 1., "")?;
    c.command("setHot", 0, 2., "")?;
    tick(&mut c, |c| c.safety.drafts.len() == 1);
    c.command("stage", 0, 0., "")?;
    let token = c.safety_view()["drafts"][0]["token"].as_f64().unwrap();
    c.command("draftDiscard", 0, token, "")?;
    c.command("setHot", 0, 3., "")?;
    tick(&mut c, |c| {
        c.slots[0].media.as_ref().unwrap().preparation.cues[3].is_some()
    });
    assert_eq!(c.slots[0].media.as_ref().unwrap().preparation.cues[2], None);
    Ok(())
}

#[test]
fn cancelling_a_deck_does_not_cancel_the_library_scan() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let music = dir.path().join("dossier");
    fs::create_dir(&music)?;
    let track = wav(&music)?;
    let mut c = Control::new(dir.path().join("profil"), false, false)?;
    c.command("open", 0, 0., track.to_str().unwrap())?;
    c.command("import", 0, 0., music.to_str().unwrap())?;
    assert!(c.slots[0].loading);
    c.command("cancel", 0, 0., "")?;
    assert!(!c.slots[0].loading);
    tick(&mut c, |c| {
        c.db.import_id().is_none() && c.tracks.len() == 1
    });
    assert!(!ready(&c, 0));
    assert!(track.is_file());
    Ok(())
}
