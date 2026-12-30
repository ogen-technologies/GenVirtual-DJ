use super::*;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn cancel_before_open_keeps_native_paths_local() {
    assert!(Input::open(Path::new("-test.mp3"), &|| true).is_err());
}

fn signal(path: &Path, rate: u32, frames: usize) -> Result<()> {
    let mut wav = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    // An aperiodic deterministic signal exposes a single displaced sample,
    // even at either side of an MP3 frame boundary.
    let mut state = 1234567_u32;
    for i in 0..frames {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        wav.write_sample((state >> 17) as i16)?;
        wav.write_sample(if i % 1777 == 0 {
            14_000_i16
        } else {
            (state as i16) / 4
        })?;
    }
    wav.finalize()?;
    Ok(())
}

fn decoder(input: &Input) -> &stream::Decoder {
    match &input.reader {
        Reader::Stream(decoder) => decoder,
        _ => panic!("Expected compressed media"),
    }
}

fn same_samples(input: &mut Input, reference: &[u8], start: usize, count: usize) -> Result<()> {
    let mut page = [[0.; 2]; PAGE];
    input.read_cancellable(start, &mut page[..count], &|| false)?;
    for (i, frame) in page[..count].iter().enumerate() {
        let at = (start + i) * 8;
        assert_eq!(
            frame[0].to_le_bytes(),
            reference[at..at + 4],
            "L at {}",
            start + i
        );
        assert_eq!(
            frame[1].to_le_bytes(),
            reference[at + 4..at + 8],
            "R at {}",
            start + i
        );
    }
    Ok(())
}

#[test]
#[ignore = "Requires ffmpeg and ffprobe with MP3 and FLAC encoders"]
fn ffmpeg_window_seeks_match_linear_reference_and_reap_children() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let wav = dir.path().join("étalon.wav");
    let rate = 44_100;
    let frames = 19 * rate as usize + 179;
    signal(&wav, rate, frames)?;
    for ext in ["mp3", "flac"] {
        let path = dir.path().join(format!("- essai #1.{ext}"));
        let mut encode = Command::new("ffmpeg");
        encode.args(["-nostdin", "-v", "error", "-i"]).arg(&wav);
        if ext == "mp3" {
            encode.args(["-q:a", "4", "-write_xing", "1"]);
        }
        assert!(encode.arg(&path).status()?.success());
        // Independent, linear decode of the small test fixture, through the
        // original path with automatic demuxing, including MP3 end padding.
        let reference = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(&path)
            .args(["-ac", "2", "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"])
            .output()?;
        assert!(reference.status.success());
        let reference = reference.stdout;
        assert_eq!(reference.len(), frames * 8);
        let mut input = Input::open(&path, &|| false)?;
        assert_eq!(input.frames, frames);
        for start in (0..frames).step_by(PAGE) {
            same_samples(&mut input, &reference, start, (frames - start).min(PAGE))?;
        }
        assert_eq!(
            decoder(&input).starts,
            1,
            "Sequential analysis reopened the process"
        );
        assert!(decoder(&input).child_id().is_none());
        let mut indexed = Input::open_indexed(&path, frames, rate, &|| false)?;
        assert_eq!(decoder(&indexed).starts, 0);
        let before = Instant::now();
        same_samples(&mut indexed, &reference, frames - PAGE - 7, PAGE)?;
        eprintln!("{ext} cold end seek {:?}", before.elapsed());
        // The input must remain the same even if the user's folder changes.
        let moved = path.with_added_extension("moved");
        fs::rename(&path, &moved)?;
        for start in [
            frames - PAGE,
            4 * PAGE - 1,
            0,
            1151,
            1152,
            623_119,
            189_003,
            702_313,
            24_001,
        ] {
            same_samples(&mut indexed, &reference, start, PAGE)?;
        }
        same_samples(&mut indexed, &reference, frames - 1, 1)?;
        assert!(decoder(&indexed).starts >= 3);
        fs::rename(&moved, &path)?;
        // A cancelled read must stop its producer even when its pipe is full
        // and this Input instance remains alive on the caller's stack.
        same_samples(&mut indexed, &reference, 0, PAGE)?;
        let pid = decoder(&indexed).child_id().unwrap();
        let calls = Cell::new(0);
        let cancelled = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        let start = Instant::now();
        let rejected = indexed.read_cancellable(frames - 1, &mut [[0.; 2]], &cancelled);
        assert!(rejected.unwrap_err().to_string().contains("annulée"));
        assert!(start.elapsed() < Duration::from_secs(3));
        assert!(decoder(&indexed).child_id().is_none());
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        let mut indexed = Input::open_indexed(&path, frames, rate, &|| false)?;
        same_samples(&mut indexed, &reference, 0, PAGE)?;
        let pid = decoder(&indexed).child_id().unwrap();
        drop(indexed);
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        for count in [PAGE, frames - 1, frames + 1] {
            let mut wrong = Input::open_indexed(&path, count, rate, &|| false)?;
            assert!(
                wrong
                    .read_cancellable(count - 1, &mut [[0.; 2]], &|| false)
                    .is_err()
            );
            assert!(decoder(&wrong).child_id().is_none());
        }
        fs::remove_file(path)?;
    }
    Ok(())
}

#[test]
#[ignore = "Local long FLAC streaming proof with ffmpeg and ffprobe"]
fn ffmpeg_flac_over_one_gib_of_pcm_stays_bounded() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("silence.flac");
    // Generate a highly compressible test *directly* into FLAC. No source
    // WAV and no giant PCM artifact are needed even in this stress test.
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=96000:cl=stereo",
            "-t",
            "1410",
            "-c:a",
            "flac",
            "-compression_level",
            "0",
            "-threads",
            "1",
        ])
        .arg(&path)
        .status()?;
    assert!(status.success());
    let disk = fs::metadata(&path)?.len();
    assert!(disk < 16 << 20);
    let written = || -> Result<u64> {
        Ok(fs::read_to_string("/proc/self/io")?
            .lines()
            .find_map(|s| s.strip_prefix("write_bytes: "))
            .context("Linux I/O statistics missing")?
            .parse()?)
    };
    let writes = written()?;
    let then = Instant::now();
    let mut input = Input::open(&path, &|| false)?;
    let pass = then.elapsed();
    assert_eq!(input.frames, 96_000 * 1410);
    assert!(input.frames * 8 > 1 << 30);
    let mut page = [[1.; 2]; PAGE];
    input.read_cancellable(0, &mut page, &|| false)?;
    let then = Instant::now();
    input.read_cancellable(input.frames - PAGE, &mut page, &|| false)?;
    assert_eq!(page, [[0.; 2]; PAGE]);
    eprintln!(
        "FLAC {disk} bytes, PCM {} bytes, first pass {:?}, end seek {:?}, bytes written {}",
        input.frames * 8,
        pass,
        then.elapsed(),
        written()?.saturating_sub(writes)
    );
    assert_eq!(decoder(&input).starts, 2);
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    Ok(())
}

// Decode linearly through FFmpeg's normal demuxer. Retain only the exact
// positions needed for comparison, never a copy of the full PCM stream.
fn reference_frames(
    path: &Path,
    frames: usize,
    points: impl IntoIterator<Item = usize>,
) -> Result<BTreeMap<usize, Stereo>> {
    let mut desired: BTreeMap<_, _> = points.into_iter().map(|n| (n, [0.; 2])).collect();
    let mut child = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(["-ac", "2", "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdout.take().context("Missing reference pipe")?;
    let read = (|| -> Result<()> {
        let mut bytes = [0; PAGE * 8];
        for offset in (0..frames).step_by(PAGE) {
            let end = (offset + PAGE).min(frames);
            pipe.read_exact(&mut bytes[..(end - offset) * 8])?;
            for (&n, sample) in desired.range_mut(offset..end) {
                let i = (n - offset) * 8;
                sample[0] = f32::from_le_bytes(bytes[i..i + 4].try_into()?);
                sample[1] = f32::from_le_bytes(bytes[i + 4..i + 8].try_into()?);
            }
        }
        ensure!(pipe.read(&mut bytes)? == 0, "Unexpected end padding");
        Ok(())
    })();
    drop(pipe);
    let status = child.wait()?;
    read?;
    ensure!(status.success(), "Linear reference decode failed");
    for channel in 0..2 {
        ensure!(
            desired.values().any(|pair| pair[channel].abs() > 0.1),
            "The reference channel is silent"
        );
    }
    Ok(desired)
}

fn verify_variable_bitrate(path: &Path) -> Result<()> {
    // At 48 kHz a fixed-rate MPEG-1 Layer III frame has a constant size.
    // Skip the initial and final packets which can include side data.
    let packets = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "packet=size",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()?;
    ensure!(packets.status.success(), "Cannot inspect MP3 packet sizes");
    let sizes: BTreeSet<_> = std::str::from_utf8(&packets.stdout)?
        .lines()
        .filter_map(|line| line.parse::<usize>().ok())
        .skip(1)
        .take(8000)
        .collect();
    ensure!(
        sizes.len() > 1,
        "The MP3 test fixture must have variable bitrate"
    );
    Ok(())
}

#[test]
#[ignore = "Local long MP3 and FLAC paged loop proof using ffmpeg"]
fn ffmpeg_paged_loops_warm_both_directions_and_survive_seeks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rate = 48_000usize;
    let frames = 196 * rate;
    for ext in ["mp3", "flac"] {
        let path = dir.path().join(format!("loop.{ext}"));
        let mut encode = Command::new("ffmpeg");
        encode.args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            // Independent, swept test tones expose a one-frame shift and a
            // channel swap. No intermediate WAV is written.
            "aevalsrc=0.24*sin(2*PI*(317*t+t*t/3))|0.28*cos(2*PI*(1100*t+t*t/7))*sin(PI*t/5):s=48000",
            "-t",
            "196",
            "-threads",
            "1",
        ]);
        if ext == "mp3" {
            encode.args(["-q:a", "4", "-write_xing", "1"]);
        } else {
            encode.args(["-compression_level", "0"]);
        }
        assert!(encode.arg(&path).status()?.success());
        if ext == "mp3" {
            verify_variable_bitrate(&path)?;
        }
        let first = 70 * rate + PAGE - 1;
        let last = 175 * rate + 1;
        let jumps = [190, 4, 50, 82, 18, 125, 1, 152, 90, 35].map(|s| s * rate);
        let reference = reference_frames(
            &path,
            frames,
            [0, frames - 1]
                .into_iter()
                .chain(jumps)
                .chain(first - 8..=first + 8)
                .chain(last - 8..=last + 8),
        )?;
        let input = Input::open_indexed(&path, frames, rate as u32, &|| false)?;
        let mut cues = [None; 8];
        cues[1] = Some((150 * rate) as f64);
        let start = Instant::now();
        let pcm = crate::pages::reader_at(input, cues, 0., &|| false)?;
        let load = start.elapsed();
        assert_eq!(pcm.get(0), Some(reference[&0]));
        let before = Instant::now();
        let range = Some((first, last));
        assert!(!pcm.reserve_loop(range));
        while !pcm.reserve_loop(range) {
            assert!(pcm.read_error().is_none());
            assert!(
                before.elapsed() < Duration::from_secs(8),
                "Reserve timed out on {ext}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        let warm = before.elapsed();
        let verify = || {
            for i in (0..rate).step_by(PAGE).chain([rate]) {
                assert!(pcm.get(first + i).is_some(), "cold entry after {i} frames");
                assert!(pcm.get(last - i).is_some(), "cold exit before {i} frames");
            }
            for n in (first - 8..=first + 8).chain(last - 8..=last + 8) {
                assert_eq!(pcm.get(n), Some(reference[&n]), "{ext} at loop frame {n}");
            }
        };
        verify();
        assert!(!pcm.reserve_loop(Some((frames - 1, frames + 1))));
        let before = Instant::now();
        let seek = |frame| {
            pcm.hint(frame);
            let deadline = Instant::now() + Duration::from_secs(5);
            while pcm.get(frame).is_none() {
                assert!(pcm.read_error().is_none());
                assert!(
                    Instant::now() < deadline,
                    "Cold seek timed out on {ext} at frame {frame}"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(
                pcm.get(frame),
                Some(reference[&frame]),
                "{ext} at frame {frame}"
            );
            verify();
        };
        for frame in jumps {
            seek(frame);
        }
        eprintln!(
            "paged {ext} load={load:?}, loop={warm:?}, 10 jumps={:?}",
            before.elapsed()
        );
        seek(frames - 1);
        assert!(pcm.get(frames).is_none());
        assert!(pcm.reserve_loop(None));
    }
    Ok(())
}

#[test]
#[ignore = "Local long MP3 and FLAC source-position proof using ffmpeg"]
fn ffmpeg_reader_at_warms_exact_source_samples_before_handoff() -> Result<()> {
    for rate in [44_100, 48_000] {
        let dir = tempfile::tempdir()?;
        let wav = dir.path().join("signal.wav");
        let frames = rate * 98;
        assert!(frames > crate::pages::MEMORY_FRAMES);
        signal(&wav, rate as u32, frames)?;
        for ext in ["mp3", "flac"] {
            let path = dir.path().join(format!("point.{ext}"));
            let mut encode = Command::new("ffmpeg");
            encode
                .args(["-nostdin", "-v", "error", "-i"])
                .arg(&wav)
                .args(["-threads", "1"]);
            if ext == "mp3" {
                encode.args(["-q:a", "4", "-write_xing", "1"]);
            }
            assert!(encode.arg(&path).status()?.success());
            let centers = [15 * rate, crate::pages::MEMORY_FRAMES - 1, frames - 1];
            let window = |n: usize| n - 8..=(n + 8).min(frames - 1);
            let reference = reference_frames(&path, frames, centers.into_iter().flat_map(window))?;
            for center in centers {
                let input = Input::open_indexed(&path, frames, rate as u32, &|| false)?;
                let frame = center as f64 + 0.375;
                let start = Instant::now();
                let source = crate::source_at(input, (120., 0., [None; 8]), frame, &|| false)?;
                assert!(gv_core::ready_at(&source, frame));
                for n in window(center) {
                    assert_eq!(
                        source.pcm.get(n),
                        Some(reference[&n]),
                        "{ext} {rate} Hz frame {n}"
                    );
                }
                eprintln!(
                    "reader_at {ext} {rate} Hz at {frame} · {:?}",
                    start.elapsed()
                );
            }
        }
    }
    Ok(())
}
