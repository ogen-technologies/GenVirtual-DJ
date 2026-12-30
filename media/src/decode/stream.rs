//! Worker-side FFmpeg transport. No temporary file or whole-track output.
//! Seek coordinates count decoded samples after codec priming and padding.
use super::{Format, Input, MAX_PROBE, PAGE, Probe, Reader, check_rate};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

const STRIDE: usize = 8; // two little-endian float32 channels
const CHUNK: usize = PAGE * STRIDE;
const BUFFERS: usize = 3;
const POLL: Duration = Duration::from_millis(10);
const MAX_DECODE: Duration = Duration::from_secs(120);

struct Chunk {
    bytes: Box<[u8; CHUNK]>,
    len: usize,
}

/// Exactly three chunks circulate between the blocking pipe reader and the
/// media worker. Waiting for the child never prevents cancellation or timeout.
/// Closing both channels wakes the helper even if playback is paused.
struct Pipe {
    child: Child,
    reader: Option<JoinHandle<()>>,
    available: Option<Receiver<io::Result<Chunk>>>,
    recycled: Option<SyncSender<Chunk>>,
    reaped: bool,
}

impl Pipe {
    fn spawn(mut command: Command) -> Result<Self> {
        let (send, available) = mpsc::sync_channel(BUFFERS);
        let (recycled, free) = mpsc::sync_channel::<Chunk>(BUFFERS);
        for _ in 0..BUFFERS {
            recycled
                .send(Chunk {
                    bytes: Box::new([0; CHUNK]),
                    len: 0,
                })
                .map_err(|_| anyhow::anyhow!("Tampons de décodage indisponibles"))?;
        }
        let mut pipe = Self {
            child: command
                .stderr(Stdio::null())
                .stdout(Stdio::piped())
                .spawn()
                .context("Exécutable média absent ou inaccessible")?,
            reader: None,
            available: Some(available),
            recycled: Some(recycled),
            reaped: false,
        };
        let mut stdout = pipe
            .child
            .stdout
            .take()
            .context("Sortie du décodeur absente")?;
        pipe.reader = Some(
            thread::Builder::new()
                .name("gv-pipe".into())
                .spawn(move || {
                    while let Ok(mut chunk) = free.recv() {
                        chunk.len = 0;
                        while chunk.len < CHUNK {
                            match stdout.read(&mut chunk.bytes[chunk.len..]) {
                                Ok(0) => break,
                                Ok(n) => chunk.len += n,
                                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                                Err(e) => {
                                    let _ = send.send(Err(e));
                                    return;
                                }
                            }
                        }
                        let last = chunk.len < CHUNK;
                        if send.send(Ok(chunk)).is_err() || last {
                            return;
                        }
                    }
                })?,
        );
        Ok(pipe)
    }

    fn next(&mut self, deadline: Instant, cancelled: &dyn Fn() -> bool) -> Result<Chunk> {
        let rx = self.available.as_ref().context("Canal audio interrompu")?;
        loop {
            crate::check_cancel(cancelled)?;
            ensure!(Instant::now() < deadline, "Décodeur sans réponse");
            match rx.recv_timeout(POLL) {
                Ok(chunk) => return Ok(chunk?),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => bail!("Canal audio interrompu"),
            }
        }
    }

    fn recycle(&self, chunk: Chunk) {
        if let Some(tx) = &self.recycled {
            // There are only BUFFERS chunks in total. The receiver can also
            // have exited after publishing a final short chunk.
            let _ = tx.try_send(chunk);
        }
    }

    fn finish(&mut self, deadline: Instant, cancelled: &dyn Fn() -> bool) -> Result<()> {
        loop {
            crate::check_cancel(cancelled)?;
            if let Some(status) = self.child.try_wait()? {
                self.reaped = true;
                ensure!(status.success(), "Flux refusé par le décodeur ({status})");
                return Ok(());
            }
            ensure!(Instant::now() < deadline, "Décodeur sans réponse");
            thread::sleep(POLL);
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.available.take();
        self.recycled.take();
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

struct Origin {
    file: File,
    length: u64,
    changed: SystemTime,
    format: &'static str,
}

impl Origin {
    fn command(&self, program: &str) -> Result<Command> {
        let info = self.file.metadata()?;
        ensure!(
            info.len() == self.length && info.modified()? == self.changed,
            "Média modifié pendant la lecture"
        );
        let mut command = Command::new(program);
        // On the Ubuntu target /proc/self/fd/0 reopens our regular file with
        // its own seek position. A later rename cannot switch a playing title
        // to different bytes. A seekable input matters for MP3 end padding.
        command.stdin(Stdio::from(self.file.try_clone()?)).args([
            "-v",
            "error",
            "-max_alloc",
            "67108864",
            "-protocol_whitelist",
            "file",
            "-f",
            self.format,
        ]);
        Ok(command)
    }

    fn probe(&self, cancelled: &dyn Fn() -> bool) -> Result<Probe> {
        let mut command = self.command("ffprobe")?;
        command.args([
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=sample_rate,channels:format_tags=title,artist",
            "-of",
            "json",
            "-i",
            "/proc/self/fd/0",
        ]);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut pipe = Pipe::spawn(command)?;
        let mut data = Vec::new();
        loop {
            let chunk = pipe.next(deadline, cancelled)?;
            ensure!(
                data.len() + chunk.len <= MAX_PROBE as usize,
                "Métadonnées trop volumineuses"
            );
            data.extend_from_slice(&chunk.bytes[..chunk.len]);
            if chunk.len < CHUNK {
                break;
            }
            pipe.recycle(chunk);
        }
        pipe.finish(deadline, cancelled)?;
        serde_json::from_slice(&data).context("Métadonnées invalides")
    }

    fn stream(&self, start: usize, rate: u32, seek: bool) -> Result<Pipe> {
        let mut command = self.command("ffmpeg")?;
        command.args([
            "-nostdin",
            "-xerror",
            "-threads",
            "1",
            "-filter_threads",
            "1",
        ]);
        // FLAC packets are independently decodable, with exact sample
        // timestamps. Seek to an integral second, then trim the remainder
        // in source frames. Avoid both timestamp rounding and linear scans
        // of a multi-hour set. VBR MP3 still uses the exact original origin.
        let seconds = if seek && self.format == "flac" {
            (start / rate as usize).saturating_sub(2)
        } else {
            0
        };
        if seconds > 0 {
            command.arg("-ss").arg(seconds.to_string());
        }
        let start = start - seconds * rate as usize;
        command.args(["-i", "/proc/self/fd/0", "-map", "0:a:0", "-vn"]);
        if start != 0 {
            // Input timestamp seeking can be approximate for VBR MP3.
            // Decode from the same origin and discard complete source
            // samples in FFmpeg, before transmitting the requested window.
            command
                .arg("-af")
                .arg(format!("atrim=start_sample={start}"));
        }
        command.args([
            "-ac",
            "2",
            "-ar",
            &rate.to_string(),
            "-c:a",
            "pcm_f32le",
            "-f",
            "f32le",
            "pipe:1",
        ]);
        Pipe::spawn(command)
    }
}

struct Window {
    bytes: Box<[u8]>,
    first: usize,
    end: usize,
}

impl Window {
    fn new(rate: u32) -> Self {
        // Match the page worker's four seconds ahead and two behind.
        // Full chunks are aligned even after a backward restart.
        let pages = (rate as usize * 6).div_ceil(PAGE) + 8;
        Self {
            bytes: vec![0; pages * CHUNK].into_boxed_slice(),
            first: 0,
            end: 0,
        }
    }

    fn append(&mut self, bytes: &[u8]) {
        let capacity = self.bytes.len() / STRIDE;
        let at = self.end % capacity * STRIDE;
        self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
        self.end += bytes.len() / STRIDE;
        self.first = self.first.max(self.end.saturating_sub(capacity));
    }

    fn copy(&self, start: usize, out: &mut [u8]) {
        let at = start % (self.bytes.len() / STRIDE) * STRIDE;
        let len = out.len();
        let left = len.min(self.bytes.len() - at);
        out[..left].copy_from_slice(&self.bytes[at..at + left]);
        out[left..].copy_from_slice(&self.bytes[..len - left]);
    }
}

pub(super) struct Decoder {
    origin: Origin,
    rate: u32,
    frames: usize,
    window: Window,
    pipe: Option<Pipe>,
    seek_enabled: bool,
    seek_used: bool,
    #[cfg(test)]
    pub(super) starts: usize,
}

impl Decoder {
    pub(super) fn abort(&mut self) {
        self.pipe.take();
    }

    #[cfg(test)]
    pub(super) fn child_id(&self) -> Option<u32> {
        self.pipe.as_ref().map(|p| p.child.id())
    }

    /// Count *actual* emitted stereo frames, including priming removal.
    /// A short track already fits in the window and needs no second pass.
    fn measure(&mut self, cancelled: &dyn Fn() -> bool) -> Result<usize> {
        let mut pipe = self.origin.stream(0, self.rate, false)?;
        let deadline = Instant::now() + MAX_DECODE;
        let mut bytes = 0_u64;
        loop {
            let chunk = pipe.next(deadline, cancelled)?;
            let next = bytes + chunk.len as u64;
            ensure!(
                next <= u64::from(u32::MAX) * STRIDE as u64,
                "Durée du média hors plage"
            );
            if next <= self.window.bytes.len() as u64 {
                self.window.bytes[bytes as usize..next as usize]
                    .copy_from_slice(&chunk.bytes[..chunk.len]);
            }
            bytes = next;
            if chunk.len < CHUNK {
                break;
            }
            pipe.recycle(chunk);
        }
        pipe.finish(deadline, cancelled)?;
        ensure!(
            bytes != 0 && bytes.is_multiple_of(STRIDE as u64),
            "Flux PCM vide ou incomplet"
        );
        let frames = usize::try_from(bytes / STRIDE as u64)?;
        if bytes <= self.window.bytes.len() as u64 {
            self.window.end = frames;
        }
        Ok(frames)
    }

    pub(super) fn read(
        &mut self,
        start: usize,
        out: &mut [u8],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<()> {
        if out.is_empty() {
            return Ok(());
        }
        let end = start + out.len() / STRIDE;
        if (start < self.window.first || end > self.window.end)
            && let Err(error) = self.fill(start, end, cancelled)
        {
            if !self.seek_used || cancelled() {
                return Err(error);
            }
            // A malformed FLAC seek table must not turn a readable stream
            // into a failed deck. Retry at the original sample origin and
            // retain the conservative path for later jumps on this file.
            self.abort();
            self.seek_enabled = false;
            self.window.first = 0;
            self.window.end = 0;
            self.fill(start, end, cancelled)?;
        }
        self.window.copy(start, out);
        Ok(())
    }

    fn fill(&mut self, start: usize, end: usize, cancelled: &dyn Fn() -> bool) -> Result<()> {
        let deadline = Instant::now() + MAX_DECODE;
        // Avoid pushing minutes of skipped audio through the pipe on a
        // distant forward jump. Require geometric growth too, so increasing
        // sparse requests still cost at most a linear number of decoded frames.
        let far_forward = if self.seek_enabled {
            start.saturating_sub(self.window.end) > 12 * self.rate as usize
        } else {
            start > self.window.end.saturating_mul(2)
                && start.saturating_sub(self.window.end) > 30 * self.rate as usize
        };
        if start < self.window.first || self.pipe.is_none() || far_forward {
            self.abort();
            let back = self.rate as usize * 2 + PAGE * 2;
            let from = start.saturating_sub(back) / PAGE * PAGE;
            self.seek_used = self.seek_enabled && from / self.rate as usize > 2;
            self.pipe = Some(self.origin.stream(from, self.rate, self.seek_used)?);
            self.window.first = from;
            self.window.end = from;
            #[cfg(test)]
            {
                self.starts += 1;
            }
        }
        // Take ownership while reading so errors and cancellation always
        // stop and reap the child immediately, even if Input survives.
        let mut pipe = self.pipe.take().context("Flux de lecture absent")?;
        while self.window.end < end {
            let chunk = pipe.next(deadline, cancelled)?;
            let expected = (self.frames - self.window.end).min(PAGE) * STRIDE;
            ensure!(chunk.len == expected, "Durée décodée différente de l’index");
            let last = self.window.end + expected / STRIDE == self.frames;
            if last {
                if chunk.len == CHUNK {
                    ensure!(
                        pipe.next(deadline, cancelled)?.len == 0,
                        "Durée décodée supérieure à l’index"
                    );
                }
                pipe.finish(deadline, cancelled)?;
            }
            self.window.append(&chunk.bytes[..chunk.len]);
            if last {
                return Ok(());
            }
            pipe.recycle(chunk);
        }
        self.pipe = Some(pipe);
        Ok(())
    }
}

pub(super) fn open(
    path: &Path,
    format: &'static str,
    frames: Option<usize>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Input> {
    ensure!(path.is_file(), "Fichier audio introuvable");
    let file = File::open(path)?;
    let info = file.metadata()?;
    let origin = Origin {
        file,
        length: info.len(),
        changed: info.modified()?,
        format,
    };
    let info = origin
        .probe(cancelled)
        .context("Analyse FFprobe impossible")?;
    let stream = info.streams.first().context("Aucun flux audio")?;
    let rate = stream.sample_rate.parse()?;
    check_rate(rate)?;
    ensure!(
        (1..=2).contains(&stream.channels),
        "Audio mono ou stéréo requis"
    );
    let mut decoder = Box::new(Decoder {
        origin,
        rate,
        frames: 0,
        window: Window::new(rate),
        pipe: None,
        seek_enabled: format == "flac",
        seek_used: false,
        #[cfg(test)]
        starts: 0,
    });
    decoder.frames = match frames {
        Some(known) => known,
        None => decoder
            .measure(cancelled)
            .context("Décodage FFmpeg impossible")?,
    };
    let tags = info.format.tags;
    Ok(Input {
        frames: decoder.frames,
        reader: Reader::Stream(decoder),
        format: Format::Float32,
        width: 4,
        channels: 2,
        rate,
        title: tags.title.trim().chars().take(512).collect(),
        artist: tags.artist.trim().chars().take(512).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_copy_spans_end_and_preserves_a_partial_final_page() {
        let mut window = Window::new(8_000);
        let pages = window.bytes.len() / CHUNK;
        for i in 0..pages {
            window.append(&[i as u8; CHUNK]);
        }
        window.append(&[0x5a; 3 * STRIDE]);
        let mut out = [0; 5 * STRIDE];
        window.copy(pages * PAGE - 2, &mut out);
        assert_eq!(&out[..2 * STRIDE], &[(pages - 1) as u8; 2 * STRIDE]);
        assert_eq!(&out[2 * STRIDE..], &[0x5a; 3 * STRIDE]);
        assert_eq!(window.first, 3);
    }

    #[test]
    fn a_stalled_pipe_can_be_cancelled_before_the_decoder_deadline() -> Result<()> {
        let mut sleeper = Command::new("sleep");
        sleeper.arg("30").stdin(Stdio::null());
        let mut pipe = Pipe::spawn(sleeper)?;
        let pid = pipe.child.id();
        let start = Instant::now();
        let cancelled = || start.elapsed() >= 2 * POLL;
        let error = pipe
            .next(start + MAX_DECODE, &cancelled)
            .err()
            .context("Cancellation expected")?;
        assert!(error.to_string().contains("annulée"));
        drop(pipe);
        assert!(start.elapsed() < Duration::from_secs(3));
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        Ok(())
    }
}
