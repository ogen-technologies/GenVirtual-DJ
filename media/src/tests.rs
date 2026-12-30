use super::*;
use gv_core::Stereo;
use hound::{SampleFormat, WavSpec, WavWriter};
use std::{
    io::{Seek, SeekFrom, Write},
    process::Command,
    time::{Duration, Instant},
};

fn spec(rate: u32) -> WavSpec {
    WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    }
}

fn impulses(
    path: &Path,
    rate: u32,
    frames: usize,
    period: usize,
    offset: usize,
    right: bool,
) -> Result<()> {
    let mut wav = WavWriter::create(path, spec(rate))?;
    for i in 0..frames {
        let value: i16 = if i >= offset && (i - offset).is_multiple_of(period) {
            1024
        } else {
            0
        };
        let pair = if right { [0, -value] } else { [value, 0] };
        for sample in pair {
            wav.write_sample(sample)?;
        }
    }
    wav.finalize()?;
    Ok(())
}

#[test]
fn diagnostic_oracles_keep_channels_beats_and_anchors() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for (period, bpm, offset, right) in [
        (24000, 120., 0, false),
        (22500, 128., 0, true),
        (22500, 128., 137, true),
    ] {
        let path = tmp.path().join("signal de contrôle.wav");
        impulses(&path, 48000, 384000, period, offset, right)?;
        let data = prepare(&path)?;
        let raw = read_wav(&path)?;
        assert_eq!(raw.len, 384000);
        assert_eq!(raw.rate, 48000);
        assert_eq!(data.source.bpm, bpm);
        assert_eq!(data.source.first, offset as f64);
        assert!(data.track.confidence > 0.9);
        assert_eq!(data.track.duration, 8.);
        assert_eq!(data.track.key, "—");
        assert!(data.wave.len() <= analysis::WAVE_POINTS);
        assert_eq!(data.wave.iter().copied().fold(0., f32::max), 0.03125);
        let marker = if right { [0., -0.03125] } else { [0.03125, 0.] };
        for i in (offset..raw.len).step_by(period) {
            assert_eq!(raw.pcm.get(i), Some(marker));
            assert_eq!(data.source.pcm.get(i), Some(marker));
            assert_eq!(raw.pcm.get(i + 1), Some([0.; 2]));
        }
        assert_eq!(raw.pcm.get(raw.len), None);
    }
    Ok(())
}

#[test]
fn mono_silence_and_floating_point_validation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("mono.wav");
    let mono = WavSpec {
        channels: 1,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
        ..spec(44100)
    };
    for sample in [0_f32, -0.5, f32::NAN, f32::INFINITY] {
        let mut writer = WavWriter::create(&path, mono)?;
        for _ in 0..5000 {
            writer.write_sample(sample)?;
        }
        writer.finalize()?;
        if sample.is_finite() {
            let media = prepare(&path)?;
            assert_eq!(media.source.pcm.get(1), Some([sample; 2]));
            assert_eq!(media.track.confidence, 0.);
            assert!(media.track.energy.is_finite());
            if sample == 0. {
                assert_eq!(media.track.energy, 0.);
            }
        } else {
            assert!(read_wav(&path).is_err());
            assert!(prepare(&path).is_err());
        }
    }
    Ok(())
}

#[test]
fn broken_wave_header_is_rejected_before_length_is_trusted() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("broken.wav");
    impulses(&path, 44100, 2048, 1024, 0, false)?;
    let original = fs::read(&path)?;
    for (offset, bytes) in [
        (4, &[255, 255, 255, 255][..]),
        (16, &[0, 0, 0, 0]),
        (22, &[0, 0]),
        (24, &[0, 0, 0, 0]),
        (32, &[0, 0]),
        (34, &[0, 0]),
        (40, &[255, 255, 255, 255]),
    ] {
        let mut data = original.clone();
        data[offset..offset + bytes.len()].copy_from_slice(bytes);
        fs::write(&path, data)?;
        assert!(read_wav(&path).is_err(), "corruption at {offset}");
    }
    fs::write(&path, &original[..original.len() - 1])?;
    assert!(read_wav(&path).is_err());
    Ok(())
}

#[test]
fn little_endian_24_bit_and_trailing_wave_metadata() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("metadata.wav");
    let mut wav = WavWriter::create(
        &path,
        WavSpec {
            bits_per_sample: 24,
            ..spec(48000)
        },
    )?;
    wav.write_sample(-4194304_i32)?;
    wav.write_sample(2097152_i32)?;
    wav.finalize()?;
    let mut bytes = fs::read(&path)?;
    let tags = b"INFOINAM\x05\0\0\0Test\0\0IART\x04\0\0\0Lab\0";
    bytes.extend_from_slice(b"LIST");
    bytes.extend_from_slice(&(tags.len() as u32).to_le_bytes());
    bytes.extend_from_slice(tags);
    let length = bytes.len() as u32 - 8;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    fs::write(&path, bytes)?;
    let media = prepare(&path)?;
    assert_eq!(media.track.title, "Test");
    assert_eq!(media.track.artist, "Lab");
    assert_eq!(media.source.pcm.get(0), Some([-0.5, 0.25]));
    Ok(())
}

#[test]
fn large_file_warms_and_random_seeks_read_the_right_page() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("sparse.wav");
    let frames = pages::MEMORY_FRAMES * 3 + 157;
    impulses(&path, 48000, 1, 1, 0, false)?;
    let mut wav = fs::OpenOptions::new().write(true).open(&path)?;
    let bytes = frames as u32 * 4;
    wav.set_len(u64::from(bytes) + 44)?;
    wav.seek(SeekFrom::Start(4))?;
    wav.write_all(&(bytes + 36).to_le_bytes())?;
    wav.seek(SeekFrom::Start(40))?;
    wav.write_all(&bytes.to_le_bytes())?;
    for (index, marker) in [(pages::MEMORY_FRAMES, 8192_i16), (frames - 1, -4096)] {
        wav.seek(SeekFrom::Start(44 + index as u64 * 4))?;
        wav.write_all(&marker.to_le_bytes())?;
    }
    drop(wav);
    let source = read_wav(&path)?;
    assert_eq!(source.len, frames);
    assert_eq!(source.pcm.get(0), Some([0.03125, 0.]));
    assert_eq!(source.pcm.get(frames), None);
    let loop_end = pages::MEMORY_FRAMES;
    let range = Some((4096, loop_end));
    let before = Instant::now();
    while !source.pcm.reserve_loop(range) {
        assert!(
            before.elapsed() < Duration::from_secs(3),
            "loop prefetch expired"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!source.pcm.reserve_loop(Some((loop_end, frames + 1))));
    // Read more than a page pool, including data beyond the reserved range.
    for frame in (loop_end + 64 * 4096..frames - 4096).step_by(2 * 4096) {
        source.pcm.hint(frame);
        let before = Instant::now();
        while source.pcm.get(frame + 4096).is_none() {
            assert!(before.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(2));
        }
        for i in [4096 - 8, 4096 + 8, loop_end - 8, loop_end + 7] {
            assert!(source.pcm.get(i).is_some(), "reserved page evicted at {i}");
        }
    }
    assert!(source.pcm.reserve_loop(None));
    for (index, expected) in [
        (frames - 1, [-0.125, 0.]),
        (pages::MEMORY_FRAMES, [0.25, 0.]),
        (0, [0.03125, 0.]),
    ] {
        source.pcm.hint(index);
        let deadline = Instant::now() + Duration::from_secs(2);
        let actual: Stereo = loop {
            if let Some(frame) = source.pcm.get(index) {
                break frame;
            }
            assert!(Instant::now() < deadline, "page {index} did not arrive");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(actual, expected);
    }
    Ok(())
}

#[test]
fn edits_follow_track_identity_across_relocation_and_undo_after_reopen() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("Éclat 100% ; [test].wav");
    let db = tmp.path().join("library.db");
    impulses(&path, 48000, 96000, 24000, 0, false)?;
    let mut deck_a = prepare(&path)?;
    let original = deck_a.source.bpm;
    let id = deck_a.track.id.clone();
    let mut cues = [None; 8];
    cues[7] = Some(23415.75);
    let mut library = Library::open(&db)?;
    library.index(&deck_a)?;
    library.favorite(&id)?;
    library.edit(&id, 123., 137.5, cues)?;
    library.restore(&mut deck_a)?;
    assert_eq!(deck_a.source.cues, cues);
    assert_eq!(deck_a.source.first, 137.5);
    library.index(&deck_a)?;
    let deck_b = library.prepare(&id)?;
    assert_eq!(deck_b.source.bpm, 123.);
    assert_eq!(deck_b.source.cues, cues);
    assert!(deck_b.track.favorite);
    assert_eq!(library.search("éclat 100%", 0, 50)?.1, 1);
    assert_eq!(library.search("123", 0, 50)?.1, 1);
    assert_eq!(library.search("bpm:121-124", 0, 50)?.1, 1);
    assert_eq!(library.search("bpm:124-136", 0, 50)?.1, 0);
    assert_eq!(library.search("' OR 1=1 --", 0, 50)?.1, 0);
    assert_eq!(library.search("", usize::MAX, usize::MAX)?.1, 1);
    assert!(library.edit(&id, f64::NAN, 0., cues).is_err());
    assert!(library.edit(&id, 123., 96000., cues).is_err());
    assert!(library.edit(&id, 123., 0., [Some(-1.); 8]).is_err());
    let moved = tmp.path().join("Renommé.wav");
    fs::rename(&path, &moved)?;
    assert!(library.get(&id)?.missing);
    assert!(library.prepare(&id).is_err());
    let relocated = prepare(&moved)?;
    assert_eq!(relocated.track.id, id);
    library.index(&relocated)?;
    library.edit(&id, 128., 2., [None; 8])?;
    drop(library);
    let mut library = Library::open(&db)?;
    assert_eq!(library.get(&id)?.path, moved);
    assert_eq!(library.search("", 0, 10)?.1, 1);
    assert_eq!(library.edits(&id)?, (128., 2., [None; 8]));
    assert_eq!(library.undo()?, Some(id.clone()));
    assert_eq!(library.edits(&id)?, (123., 137.5, cues));
    assert_eq!(library.undo()?, Some(id.clone()));
    assert_eq!(library.edits(&id)?, (original, 0., [None; 8]));
    assert_eq!(library.undo()?, None);
    assert_eq!(fingerprint(&moved, &|| false)?, id);
    Ok(())
}

#[test]
fn history_and_favorites_are_independent_paginated_views() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut library = Library::open(&tmp.path().join("library.db"))?;
    let mut ids = Vec::new();
    for n in 0..3 {
        let path = tmp.path().join(format!("Source {n}.wav"));
        impulses(&path, 48000, 2048, 512, n, true)?;
        let media = prepare(&path)?;
        library.index(&media)?;
        ids.push(media.track.id);
    }
    library.favorite(&ids[2])?;
    library.history(&ids[2])?;
    library.history(&ids[0])?;
    library.history(&ids[2])?;
    let (page, total) = library.browse("history", "", 0, 1)?;
    assert_eq!((page.len(), total), (1, 2));
    assert_eq!(page[0].id, ids[2]);
    assert_eq!(library.browse("history", "", 1, 1)?.0[0].id, ids[0]);
    assert_eq!(library.browse("favorite", "", 0, 10)?.1, 1);
    assert_eq!(library.browse("all", "", 0, 10)?.1, 3);
    library.favorite(&ids[2])?;
    assert_eq!(library.browse("favorite", "", 0, 10)?.1, 0);
    assert!(library.browse("invalid", "", 0, 10).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn native_paths_are_not_round_tripped_through_display_text() -> Result<()> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join(OsStr::from_bytes(b"native-\xff.wav"));
    impulses(&path, 48000, 2048, 512, 0, false)?;
    let media = prepare(&path)?;
    let mut library = Library::open(&tmp.path().join("media.db"))?;
    library.index(&media)?;
    assert_eq!(library.get(&media.track.id)?.path, path);
    Ok(())
}

#[test]
fn reject_foreign_database_without_applying_schema() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("foreign.db");
    rusqlite::Connection::open(&path)?.execute("CREATE TABLE unrelated(a)", [])?;
    let before = fs::read(&path)?;
    assert!(Library::open(&path).is_err());
    assert_eq!(fs::read(path)?, before);
    Ok(())
}

#[test]
fn worker_cancellation_never_changes_a_track_or_its_edits() -> Result<()> {
    use std::cell::Cell;
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("open.wav");
    impulses(&path, 48000, 48000, 6000, 0, false)?;
    let mut library = Library::open(&tmp.path().join("media.db"))?;
    let media = prepare(&path)?;
    let id = media.track.id.clone();
    library.index(&media)?;
    library.edit(&id, 121., 3., [None; 8])?;
    let calls = Cell::new(0);
    let cancel = || {
        calls.set(calls.get() + 1);
        calls.get() > 5
    };
    assert!(prepare_cancellable(&path, &cancel).is_err());
    calls.set(0);
    assert!(library.prepare_cancellable(&id, &cancel).is_err());
    assert_eq!(library.prepare(&id)?.source.first, 3.);
    assert_eq!(fingerprint(&path, &|| false)?, id);
    Ok(())
}

#[test]
#[ignore = "Requires FFmpeg and ffprobe with MP3 and FLAC codecs"]
fn ffmpeg_round_trip_mp3_and_flac_and_reject_broken_input() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let original = tmp.path().join("diagnostic.wav");
    impulses(&original, 44100, 44100 * 4, 22050, 137, false)?;
    for ext in ["mp3", "flac"] {
        let path = tmp.path().join(format!("source étendue ; %s.{ext}"));
        let status = Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-i"])
            .arg(&original)
            .args(["-metadata", "title=Essai", "-metadata", "artist=Mesure"])
            .arg(&path)
            .status()?;
        assert!(status.success());
        let prepared = prepare(&path)?;
        assert_eq!(prepared.track.title, "Essai");
        assert_eq!(prepared.track.artist, "Mesure");
        assert_eq!(prepared.source.len, 44100 * 4);
        assert_eq!(prepared.source.rate, 44100);
        for i in [7, 0, 2, 6, 1] {
            let start = 137 + i * 22050;
            let peak = (start - 4..=start + 4)
                .max_by(|a, b| {
                    let f = |i| prepared.source.pcm.get(i).unwrap()[0].abs();
                    f(*a).total_cmp(&f(*b))
                })
                .unwrap();
            assert_eq!(peak, start);
        }
        fs::write(&path, b"broken input")?;
        assert!(prepare(&path).is_err());
    }
    Ok(())
}

#[test]
fn advanced_preparation_pins_survive_revert_reanalysis_and_reopen() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("Stable.wav");
    let db = tmp.path().join("v2.sqlite");
    impulses(&path, 48000, 144000, 24000, 0, false)?;
    let media = prepare(&path)?;
    let id = &media.track.id;
    let mut library = Library::open(&db)?;
    library.index(&media)?;
    let base = library.preparation(id, None)?;
    let mut draft = base.clone();
    draft.anchors = vec![
        Anchor { frame: 0., beat: 0 },
        Anchor {
            frame: 48000.5,
            beat: 2,
        },
        Anchor {
            frame: 96000.,
            beat: 4,
        },
    ];
    draft.approved = true;
    draft.extrapolate = true;
    draft.loops[3] = Some(SavedLoop {
        name: "Pont".into(),
        start: 48000.5,
        end: 96000.,
        beats: Some(2.),
    });
    draft.loops[7] = Some(SavedLoop {
        name: "Fin".into(),
        start: 475.25,
        end: 144000.,
        beats: None,
    });
    draft.cues[7] = Some(1100.25);
    draft.key = "F#m".into();
    draft.tags = vec!["Grave".into(), "grave".into(), " soirée ".into()];
    let first = library.revise(id, draft.clone())?;
    assert_eq!(first.tags, ["Grave", "soirée"]);
    assert!(library.revise(id, draft).is_err());
    let mut second = first.clone();
    second.tags.clear();
    second.key.clear();
    second.anchors.clear();
    let second = library.revise(id, second)?;
    assert_eq!(second.key, base.key);
    let undo = library.revert(id, second.version, false)?;
    assert!(undo.version > second.version);
    assert_eq!(undo.anchors, first.anchors);
    assert!(library.revert(id, first.version, false).is_err());
    let next = library.revert(id, undo.version, true)?;
    assert!(next.version > undo.version);
    assert!(next.anchors.is_empty());
    let rollback = library.revert(id, next.version, false)?;
    let mut alternate = rollback.clone();
    alternate.key = "Bm".into();
    let alt = library.revise(id, alternate)?;
    assert!(library.revert(id, alt.version, true).is_err());
    library.index(&prepare(&path)?)?;
    drop(library);
    let mut library = Library::open(&db)?;
    let live = library.prepare(id)?;
    assert_eq!(live.preparation, alt);
    let pinned = library
        .load_plan(id, Some(first.version))?
        .decode(&|| false)?;
    assert_eq!(pinned.preparation, first);
    assert_eq!(pinned.track.key, "F#m");
    assert_eq!(pinned.track.confidence, media.track.confidence);
    assert_eq!(pinned.source.cues[7], Some(1100.25));
    assert!(pinned.source.map.is_some());
    assert_eq!(library.preparation(id, Some(base.version))?, base);
    let mut bad = alt.clone();
    bad.anchors[0].frame = 100_000.;
    assert!(library.revise(id, bad).is_err());
    let mut bad = alt.clone();
    bad.loops[7].as_mut().unwrap().end = 144_000.1;
    assert!(library.revise(id, bad).is_err());
    assert_eq!(library.preparation(id, None)?, alt);
    Ok(())
}

#[test]
fn ordered_entries_and_dynamic_filters_remain_distinct() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut library = Library::open(&tmp.path().join("db"))?;
    let mut ids = Vec::new();
    for i in [3, 4, 5] {
        let path = tmp.path().join(format!("Am {i}.wav"));
        impulses(&path, 48000, 4096, 1000, i, false)?;
        let media = prepare(&path)?;
        library.index(&media)?;
        ids.push(media.track.id);
    }
    let a = &ids[0];
    let b = &ids[1];
    let c = &ids[2];
    let list = library.create_list("Set", None, &[a.clone(), b.clone(), a.clone()])?;
    let last = library.append(list, c)?;
    let before = library.materialize(list, 4)?;
    assert_ne!(before[0].entry, before[2].entry);
    library.move_entry(list, before[2].entry.unwrap(), 0)?;
    library.remove(list, last)?;
    let after = library.materialize(list, 3)?;
    assert_eq!(after[0].entry, before[2].entry);
    assert_eq!(after[1].entry, before[0].entry);
    assert_eq!(after[2].entry, before[1].entry);
    assert!(library.materialize(list, 2).is_err());
    let dynamic = library.create_list(
        "Filtre",
        Some("tag:soirée tag:fr key:Am disponible:oui favori:oui"),
        &[],
    )?;
    assert!(library.append(dynamic, a).is_err());
    assert_eq!(library.search("key:Am", 0, 50)?.1, 0);
    let mut p = library.preparation(a, None)?;
    p.tags = vec!["FR".into(), "Soirée".into()];
    p.key = "Am".into();
    library.revise(a, p)?;
    assert!(library.materialize(dynamic, 10)?.is_empty());
    library.favorite(a)?;
    assert_eq!(&library.materialize(dynamic, 10)?[0].id, a);
    assert_eq!(library.browse(&format!("list:{dynamic}"), "4", 0, 50)?.1, 0);
    fs::remove_file(tmp.path().join("Am 3.wav"))?;
    assert!(library.materialize(dynamic, 10)?.is_empty());
    assert_eq!(library.search("disponible:non", 0, 50)?.1, 1);
    library.delete_list(list)?;
    assert!(library.get(b).is_ok());
    Ok(())
}

#[test]
fn distributed_windows_detect_late_pulses_and_expose_disagreement() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("pulses.wav");
    let rate = 8000_u32;
    let zone = 20 * rate as usize;
    let mut wav = WavWriter::create(&path, spec(rate))?;
    for (n, p) in [0_usize, 3750, 3750, 3750, 4000].into_iter().enumerate() {
        for i in 0..zone {
            let click = p != 0 && (i + n.saturating_sub(1) * zone) % p == 143;
            wav.write_sample(if click { 1024_i16 } else { 0 })?;
            wav.write_sample(0_i16)?;
        }
    }
    wav.finalize()?;
    let mut input = Input::open(&path, &|| false)?;
    let measured = analysis::analyze(&mut input, &|| false)?;
    assert_eq!(analysis::peaks(&mut input, &|| false)?, measured.wave);
    let s = measured.suggestion;
    assert_eq!(s.zones.len(), 5);
    assert_eq!(s.zones[0].confidence, 0.);
    assert_eq!(s.zones[4].bpm, 120.);
    assert_eq!(s.bpm, 128.);
    assert_eq!(s.first, (zone + 143) as f64);
    assert!((0.58..0.61).contains(&s.confidence));
    for (n, z) in s.zones.iter().enumerate() {
        assert_eq!(z.start, (zone * n) as f64);
        assert_eq!(z.end, (zone * (n + 1)) as f64);
        assert!((z.start..z.end).contains(&z.first));
    }
    Ok(())
}

#[test]
fn terminal_paged_error_is_visible_and_resident_audio_is_preserved() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("interrupted.wav");
    let frames = 2 * pages::MEMORY_FRAMES;
    impulses(&path, 48000, 1, 1, 0, false)?;
    let mut wav = fs::OpenOptions::new().write(true).open(&path)?;
    let bytes = frames as u32 * 4;
    wav.set_len(u64::from(bytes) + 44)?;
    wav.seek(SeekFrom::Start(4))?;
    wav.write_all(&(bytes + 36).to_le_bytes())?;
    wav.seek(SeekFrom::Start(40))?;
    wav.write_all(&bytes.to_le_bytes())?;
    let source = read_wav(&path)?;
    assert!(source.pcm.read_error().is_none());
    wav.set_len(44)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    while source.pcm.read_error().is_none() {
        assert!(Instant::now() < deadline, "Page reader failed silently");
        assert!(source.pcm.get(frames - 1).is_none());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(source.pcm.get(0), Some([0.03125, 0.]));
    Ok(())
}

#[test]
fn verified_location_is_rechecked_before_writing_and_reuses_the_recorded_analysis() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let old = tmp.path().join("initial.wav");
    let next = tmp.path().join("nouveau.wav");
    impulses(&old, 8000, 16000, 4000, 66, false)?;
    let mut db = Library::open(&tmp.path().join("data.sqlite"))?;
    let original = scan_cancellable(&old, &|| false)?;
    db.index_scanned(&original)?;
    let id = &original.track.id;
    let version = db.get(id)?.version;
    let suggested = db.load_plan(id, None)?.compare(&|| false)?;
    let (from_cli, rate, len) = analyze_local(&old)?;
    assert_eq!((rate, len), (8000, 16000));
    assert_eq!(
        serde_json::to_value(suggested)?,
        serde_json::to_value(from_cli)?
    );
    fs::rename(&old, &next)?;
    let event = discover_cancellable(&next, Some(&db), &|| false)?;
    assert!(matches!(event, Discovery::Known(_)));
    assert!(db.get(id)?.missing);
    fs::remove_file(&next)?;
    assert!(db.index_discovery(event).is_err());
    assert!(db.get(id)?.missing);
    impulses(&next, 8000, 16000, 4000, 66, false)?;
    let record = discover_cancellable(&next, Some(&db), &|| false)?;
    db.index_discovery(record)?;
    assert_eq!(db.get(id)?.version, version);
    assert_eq!(db.get(id)?.path, next);
    fs::copy(&next, &old)?;
    db.index_discovery(discover_cancellable(&old, Some(&db), &|| false)?)?;
    assert_eq!(db.get(id)?.path, old);
    fs::remove_file(&old)?;
    assert_eq!(db.search("disponible:oui", 0, 50)?.0[0].path, next);
    Ok(())
}

#[test]
fn reader_at_is_ready_without_polling_on_both_sides_of_page_edges() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for rate in [44_100_u32, 48_000] {
        let path = dir.path().join(format!("pages-{rate}.wav"));
        let frames = pages::MEMORY_FRAMES + decode::PAGE + 1;
        impulses(&path, rate, 1, 1, 0, false)?;
        let mut wav = fs::OpenOptions::new().write(true).open(&path)?;
        let bytes = frames as u32 * 4;
        wav.set_len(u64::from(bytes) + 44)?;
        for (offset, n) in [(4, bytes + 36), (40, bytes)] {
            wav.seek(SeekFrom::Start(offset))?;
            wav.write_all(&n.to_le_bytes())?;
        }
        let centers = [
            0,
            15 * rate as usize,
            pages::MEMORY_FRAMES - 1,
            pages::MEMORY_FRAMES,
            frames - 1,
        ];
        for (i, &center) in centers.iter().enumerate() {
            wav.seek(SeekFrom::Start(44 + center as u64 * 4))?;
            wav.write_all(&((i as i16 + 1) * 2048).to_le_bytes())?;
        }
        drop(wav);
        let at = |point| source_at(Input::wav(&path)?, (120., 0., [None; 8]), point, &|| false);
        for bad in [-1., frames as f64, f64::INFINITY, f64::NAN] {
            assert!(at(bad).is_err());
        }
        for (i, &center) in centers.iter().enumerate() {
            let point = center as f64 + 0.875;
            let source = at(point)?;
            assert!(gv_core::ready_at(&source, point));
            for n in center.saturating_sub(8)..=(center + 8).min(frames - 1) {
                assert!(source.pcm.get(n).is_some(), "cold sample at {n}");
            }
            assert_eq!(source.pcm.get(center), Some([(i as f32 + 1.) / 16., 0.]));
        }
    }
    Ok(())
}
