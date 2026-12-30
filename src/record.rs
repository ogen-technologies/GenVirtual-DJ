//! The only samples accepted by the recording worker are final master frames.
use anyhow::{Context, Result, bail, ensure};
use gv_core::{Frame, Stereo};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    fs::File,
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::SeqCst},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const IDLE: u8 = 0;
const START: u8 = 1;
const RUN: u8 = 2;
const STOP: u8 = 3;
const FULL: u8 = 4;

#[derive(Default)]
struct Gate {
    mode: AtomicU8,
    take: AtomicU64,
    writing: AtomicBool,
    accepted: AtomicU64,
    written: AtomicU64,
    synced: AtomicU64,
    available: AtomicU64,
    high_water: AtomicU64,
    dropped: AtomicU64,
}
pub struct Tap {
    tx: Producer<Stereo>,
    gate: Arc<Gate>,
}
impl Tap {
    pub fn submit(&mut self, frames: &[Frame]) {
        let take = self.gate.take.load(SeqCst);
        if self.gate.mode.load(SeqCst) == RUN {
            self.submit_for(take, frames);
        }
    }
    fn submit_for(&mut self, take: u64, frames: &[Frame]) {
        // A preempted callback may wake up after a second recording started.
        // Match both the state and the monotonically increasing take number.
        self.gate.writing.store(true, SeqCst);
        if self.gate.mode.load(SeqCst) == RUN && self.gate.take.load(SeqCst) == take {
            if let Ok(chunk) = self.tx.write_chunk_uninit(frames.len()) {
                chunk.fill_from_iter(frames.iter().map(|f| f.master));
                self.gate.accepted.fetch_add(frames.len() as u64, SeqCst);
                self.gate.high_water.fetch_max(
                    (self.tx.buffer().capacity() - self.tx.slots()) as u64,
                    SeqCst,
                );
            } else {
                self.gate.dropped.fetch_add(frames.len() as u64, SeqCst);
                self.gate.mode.store(FULL, SeqCst);
            }
        }
        self.gate.writing.store(false, SeqCst);
    }
}

pub struct Recorder {
    gate: Arc<Gate>,
    requests: Option<SyncSender<PathBuf>>,
    worker: Option<JoinHandle<()>>,
    pub results: Receiver<Result<u64>>,
}
impl Recorder {
    pub fn new(rate: u32) -> Result<(Self, Tap)> {
        Self::with_writer(rate, write_recording)
    }

    fn with_writer(
        rate: u32,
        mut writer: impl FnMut(&Path, u32, &Gate, &mut Consumer<Stereo>) -> Result<u64> + Send + 'static,
    ) -> Result<(Self, Tap)> {
        ensure!(
            (8_000..=192_000).contains(&rate),
            "Fréquence de capture invalide"
        );
        let gate = Arc::new(Gate::default());
        let (tx, mut rx) = RingBuffer::new(rate as usize * 4);
        let (requests, starts) = mpsc::sync_channel::<PathBuf>(1);
        let (reports, results) = mpsc::channel();
        let other = gate.clone();
        let worker = thread::Builder::new()
            .name("prise-master".into())
            .spawn(move || {
                while let Ok(path) = starts.recv() {
                    let result = writer(&path, rate, &other, &mut rx);
                    let full = other.mode.swap(STOP, SeqCst) == FULL;
                    while other.writing.load(SeqCst) {
                        thread::yield_now();
                    }
                    if let Ok(c) = rx.read_chunk(rx.slots()) {
                        c.commit_all();
                    }
                    let result = if full {
                        Err(anyhow::anyhow!(
                            "Tampon d’enregistrement saturé, prise interrompue"
                        ))
                    } else {
                        result.and_then(|total| {
                            ensure!(
                                total == other.accepted.load(SeqCst),
                                "Prise incomplète · trames acceptées absentes"
                            );
                            Ok(total)
                        })
                    };
                    other.mode.store(IDLE, SeqCst);
                    let _ = reports.send(result);
                }
            })?;
        Ok((
            Self {
                gate: gate.clone(),
                requests: Some(requests),
                worker: Some(worker),
                results,
            },
            Tap { gate, tx },
        ))
    }
    pub fn running(&self) -> bool {
        self.gate.mode.load(SeqCst) == RUN
    }
    pub fn accepted(&self) -> u64 {
        self.gate.accepted.load(SeqCst)
    }
    pub fn active(&self) -> bool {
        self.gate.mode.load(SeqCst) != IDLE
    }
    pub fn available(&self) -> Option<u64> {
        let n = self.gate.available.load(SeqCst);
        (n > 0).then(|| n - 1)
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"take":self.gate.take.load(SeqCst),"written":self.gate.written.load(SeqCst),
            "synced":self.gate.synced.load(SeqCst),"accepted":self.gate.accepted.load(SeqCst),"lost":self.gate.dropped.load(SeqCst),
            "peakQueued":self.gate.high_water.load(SeqCst),"active":self.active(),"running":self.running()})
    }
    pub fn start(&self, path: PathBuf) -> Result<()> {
        ensure!(
            self.gate
                .mode
                .compare_exchange(IDLE, START, SeqCst, SeqCst)
                .is_ok(),
            "Prise déjà en cours"
        );
        self.gate.take.fetch_add(1, SeqCst);
        self.gate.accepted.store(0, SeqCst);
        self.gate.written.store(0, SeqCst);
        self.gate.synced.store(0, SeqCst);
        self.gate.available.store(0, SeqCst);
        self.gate.high_water.store(0, SeqCst);
        self.gate.dropped.store(0, SeqCst);
        if self
            .requests
            .as_ref()
            .is_none_or(|s| s.try_send(path).is_err())
        {
            self.gate.mode.store(IDLE, SeqCst);
            bail!("Enregistreur indisponible");
        }
        Ok(())
    }
    pub fn stop(&self) {
        let _ = self
            .gate
            .mode
            .try_update(SeqCst, SeqCst, |s| matches!(s, START | RUN).then_some(STOP));
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.finish();
    }
}
impl Recorder {
    /// Called only on the controller, after stop, while the result channel
    /// and counters are still alive. No finalization is done by the callback.
    pub(crate) fn finish(&mut self) {
        self.stop();
        self.requests.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn spec(rate: u32) -> hound::WavSpec {
    hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    }
}
// Only the disk writer probes free space on the actual recording volume.
fn disk_space(file: &File, gate: &Gate) {
    use std::{mem::MaybeUninit, os::fd::AsRawFd};
    let mut stats = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: this writer owns the open descriptor throughout fstatvfs. The
    // kernel writes one statvfs, read only on success. No pointer is retained.
    let available = unsafe {
        if libc::fstatvfs(file.as_raw_fd(), stats.as_mut_ptr()) == 0 {
            let stats = stats.assume_init();
            stats
                .f_bavail
                .saturating_mul(stats.f_frsize)
                .saturating_add(1)
        } else {
            0
        }
    };
    gate.available.store(available, SeqCst);
}
fn write_recording(path: &Path, rate: u32, gate: &Gate, rx: &mut Consumer<Stereo>) -> Result<u64> {
    write_segments(path, rate, gate, rx, rate as u64 * 1800)
}
fn write_segments(
    path: &Path,
    rate: u32,
    gate: &Gate,
    rx: &mut Consumer<Stereo>,
    limit: u64,
) -> Result<u64> {
    ensure!(!path.try_exists()?, "Le fichier WAV existe déjà");
    let mut journal = File::create_new(path.with_added_extension("segments"))
        .context("Journal existant ou inaccessible")?;
    let mut total = 0u64;

    for number in 1.. {
        let target = if number == 1 {
            path.to_owned()
        } else {
            path.with_extension(format!("{number:03}.wav"))
        };
        let file = File::create_new(target)
            .context("Impossible de réserver le fichier WAV sans écraser un fichier existant")?;
        disk_space(&file, gate);
        let mut writer = hound::WavWriter::new(BufWriter::new(&file), spec(rate))?;
        writer.flush()?;
        writeln!(journal, "open {number} {rate} {total}")?;
        journal.sync_data()?;
        let _ = gate.mode.compare_exchange(START, RUN, SeqCst, SeqCst);
        let mut last = Instant::now();
        let mut count = 0;
        while count < limit {
            let finishing = gate.mode.load(SeqCst) != RUN && !gate.writing.load(SeqCst);
            let take = rx.slots().min((limit - count) as usize).min(8192);
            if take == 0 {
                if finishing {
                    break;
                }
                thread::sleep(Duration::from_millis(4));
                continue;
            }
            if let Ok(chunk) = rx.read_chunk(take) {
                for stereo in chunk {
                    writer.write_sample(stereo[0])?;
                    writer.write_sample(stereo[1])?;
                }
                count += take as u64;
                gate.written.store(total + count, SeqCst);
            }
            if last.elapsed() >= Duration::from_secs(2) {
                writer.flush()?;
                disk_space(&file, gate);
                file.sync_data()?;
                gate.synced.store(total + count, SeqCst);
                writeln!(journal, "frames {number} {count}")?;
                journal.sync_data()?;
                last = Instant::now();
            }
        }
        writer.finalize()?;
        file.sync_all()?;
        total += count;
        gate.synced.store(total, SeqCst);
        writeln!(journal, "done {number} {total}")?;
        journal.sync_all()?;
        // Stop may coincide with a producer already inside a block. Do not
        // discard its tail or create an empty segment at the exact boundary.
        if count < limit {
            return Ok(total);
        }
        while rx.slots() == 0 {
            if gate.mode.load(SeqCst) != RUN && !gate.writing.load(SeqCst) && rx.slots() == 0 {
                return Ok(total);
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
    unreachable!()
}

/// Recover only this application's float WAVE_FORMAT_EXTENSIBLE files, to a new file.
pub fn recover(src: &Path, out: &Path) -> Result<u64> {
    let mut input = File::open(src)?;
    let size = input.metadata()?.len();
    ensure!(
        input.metadata()?.is_file() && (76..=u32::MAX as u64).contains(&size),
        "Taille de prise invalide"
    );
    let mut header = [0; 68];
    input.read_exact(&mut header)?;
    let rate = u32::from_le_bytes(header[24..28].try_into()?);
    ensure!((8_000..=192_000).contains(&rate), "Fréquence invalide");
    let mut reference = std::io::Cursor::new(Vec::new());
    hound::WavWriter::new(&mut reference, spec(rate))?.finalize()?;
    let pattern = reference.into_inner();
    ensure!(
        header[..4] == pattern[..4] && header[8..64] == pattern[8..64],
        "Format différent d’une prise GenVirtual DJ"
    );
    let count = (size - 68) / 8;
    let data = (count * 8) as u32;
    header[4..8].copy_from_slice(&(data + 60).to_le_bytes());
    header[64..68].copy_from_slice(&data.to_le_bytes());
    let mut output = File::create_new(out)?;
    output.write_all(&header)?;
    ensure!(
        std::io::copy(&mut input.take(count * 8), &mut output)? == count * 8,
        "Prise modifiée durant la récupération"
    );
    output.sync_all()?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tap_is_bit_exact_and_recovery_keeps_original() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Été clip.wav");
        let (r, mut tap) = Recorder::new(48000)?;
        r.start(path.clone())?;
        let begin = Instant::now();
        while r.gate.mode.load(SeqCst) == START {
            assert!(begin.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(1));
        }
        let block = [Frame {
            master: [-0.125, f32::from_bits(0x3eaa1234)],
            phones: [0.5, -0.75],
        }; 128];
        tap.submit(&block);
        r.stop();
        assert_eq!(r.results.recv_timeout(Duration::from_secs(3))??, 128);
        for key in ["accepted", "written", "synced"] {
            assert_eq!(r.report()[key], 128);
        }
        let bytes = std::fs::read(&path)?;
        assert_eq!(&bytes[68..76], &[0, 0, 0, 190, 52, 18, 170, 62]);
        let cut = dir.path().join("cut.wav");
        std::fs::write(&cut, &bytes[..bytes.len() - 5])?;
        let journal = cut.with_added_extension("segments");
        let truncated = b"open 1 48000 0\nframes 1 12";
        std::fs::write(&journal, truncated)?;
        let fixed = dir.path().join("new.wav");
        assert_eq!(recover(&cut, &fixed)?, 127);
        assert!(recover(&cut, &fixed).is_err());
        assert_eq!(hound::WavReader::open(fixed)?.duration(), 127);
        assert_eq!(std::fs::read(journal)?, truncated);
        assert_eq!(std::fs::read(cut)?, bytes[..bytes.len() - 5]);
        Ok(())
    }
    #[test]
    fn writer_error_does_not_contaminate_the_next_take() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.wav");
        let mut first = true;
        let (r, mut tap) = Recorder::with_writer(48_000, move |path, rate, gate, rx| {
            if !first {
                return write_recording(path, rate, gate, rx);
            }
            first = false;
            gate.mode.store(RUN, SeqCst);
            while rx.is_empty() && gate.mode.load(SeqCst) == RUN {
                thread::sleep(Duration::from_millis(1));
            }
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull).into())
        })?;
        let start = || -> Result<()> {
            r.start(path.clone())?;
            let before = Instant::now();
            while r.gate.mode.load(SeqCst) == START {
                assert!(before.elapsed() < Duration::from_secs(3));
                thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        };
        start()?;
        tap.submit(&[Frame::default(); 512]);
        let error = r.results.recv_timeout(Duration::from_secs(3))?.unwrap_err();
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::StorageFull
        );
        assert!(!r.active());
        start()?;
        tap.submit(
            &[Frame {
                master: [0.5, -0.5],
                phones: [0.; 2],
            }; 128],
        );
        r.stop();
        assert_eq!(r.results.recv_timeout(Duration::from_secs(3))??, 128);
        let original = std::fs::read(&path)?;
        r.start(path.clone())?;
        assert!(r.results.recv_timeout(Duration::from_secs(3))?.is_err());
        assert_eq!(std::fs::read(path)?, original);
        Ok(())
    }
    #[test]
    fn exact_segment_boundaries_write_all_accepted_frames() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for len in [127, 128, 129, 257] {
            let path = dir.path().join(format!("{len}.wav"));
            let (r, mut tap) =
                Recorder::with_writer(48_000, |p, r, g, q| write_segments(p, r, g, q, 128))?;
            r.start(path.clone())?;
            let start = Instant::now();
            while r.gate.mode.load(SeqCst) == START {
                assert!(start.elapsed() < Duration::from_secs(3));
                thread::sleep(Duration::from_millis(1));
            }
            let frames: Vec<_> = (0..len)
                .map(|i| Frame {
                    master: [i as f32, -0.5],
                    phones: [1.; 2],
                })
                .collect();
            tap.submit(&frames);
            r.stop();
            assert_eq!(r.results.recv_timeout(Duration::from_secs(3))??, len);
            let mut n = 0;
            for k in 1..=4 {
                let file = if k == 1 {
                    path.clone()
                } else {
                    path.with_extension(format!("{k:03}.wav"))
                };
                if n == len {
                    assert!(!file.exists());
                    break;
                }
                let mut reader = hound::WavReader::open(file)?;
                for sample in reader.samples::<f32>().step_by(2) {
                    assert_eq!(sample?, n as f32);
                    n += 1;
                }
            }
            assert_eq!(n, len);
        }
        Ok(())
    }
    #[test]
    fn delayed_submission_cannot_enter_the_next_take() {
        let (tx, mut rx) = RingBuffer::new(8);
        let mut tap = Tap {
            tx,
            gate: Arc::default(),
        };
        tap.gate.mode.store(RUN, SeqCst);
        let ticket = tap.gate.take.load(SeqCst);
        tap.gate.mode.store(STOP, SeqCst);
        tap.gate.take.fetch_add(1, SeqCst);
        tap.gate.mode.store(RUN, SeqCst);
        tap.submit_for(
            ticket,
            &[Frame {
                master: [1., 1.],
                ..Frame::default()
            }],
        );
        tap.submit(&[Frame {
            master: [0.5, -0.5],
            ..Frame::default()
        }]);
        assert_eq!(rx.pop(), Ok([0.5, -0.5]));
        assert!(rx.is_empty());
    }
    #[test]
    fn saturation_stops_recording_only() {
        let (tx, _rx) = RingBuffer::new(1);
        let mut tap = Tap {
            tx,
            gate: Arc::default(),
        };
        tap.gate.mode.store(RUN, SeqCst);
        tap.submit(&[Frame::default(); 2]);
        assert_eq!(tap.gate.mode.load(SeqCst), FULL);
    }
}
