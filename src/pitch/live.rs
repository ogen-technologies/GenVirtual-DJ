//! Two SPSC queues for each deck. No thread creation, foreign calls, waits
//! or destruction of a PCM owner occur on the audio thread.
use super::{
    BLOCK, qualification,
    renderer::{Renderer, source_at},
};
use gv_core::{Engine, KeyStream, Source, SourceReader, Stereo};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU64,
            Ordering::{Acquire, Release},
        },
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const PACKETS: usize = 96;
const FAILED: &str = "Verrou interrompu · erreur du processeur tonal";

struct Request {
    token: u64,
    source: Source,
    start: f64,
    speed: f64,
    range: Option<(f64, f64)>,
}

struct Packet {
    token: u64,
    first: u64,
    data: [Stereo; BLOCK],
}

struct Shared {
    rate: u32,
    token: AtomicU64,
    failed: AtomicBool,
    stop: AtomicBool,
}
impl Shared {
    fn current(&self, token: u64) -> bool {
        !self.stop.load(Acquire) && self.token.load(Acquire) == token
    }
    fn ready(&self) -> Result<(), &'static str> {
        if self.failed.load(Acquire) || self.stop.load(Acquire) {
            Err(FAILED)
        } else {
            qualification::ready(self.rate)
        }
    }
}

struct Realtime {
    shared: Arc<Shared>,
    token: u64,
    requests: Producer<Request>,
    frames: Consumer<Packet>,
}
impl KeyStream for Realtime {
    fn readiness(&self) -> Result<(), &'static str> {
        self.shared.ready()
    }
    fn prepare(
        &mut self,
        source: &Source,
        start: f64,
        speed: f64,
        range: Option<(f64, f64)>,
    ) -> bool {
        if self.requests.is_full() {
            return false;
        }
        self.token = self.token.wrapping_add(1);
        self.shared.token.store(self.token, Release);
        // Only clone immutable Arc handles after reserving a free slot.
        // This is the sole producer and the deck still retains the source.
        self.requests
            .push(Request {
                token: self.token,
                source: source.clone(),
                start,
                speed,
                range,
            })
            .is_ok()
    }
    fn cancel(&mut self) {
        self.token = self.token.wrapping_add(1);
        self.shared.token.store(self.token, Release);
        let buffered = self.frames.slots();
        if let Ok(chunk) = self.frames.read_chunk(buffered) {
            chunk.commit_all();
        }
    }
    fn sample(&mut self, offset: u64) -> (Option<Stereo>, u32) {
        // At most one packet can race a cancellation. A late worker catches
        // up by discarding at most two old blocks per requested frame.
        for _ in 0..3 {
            let Ok(packet) = self.frames.peek() else {
                break;
            };
            if packet.token != self.token || offset >= packet.first + BLOCK as u64 {
                if let Ok(chunk) = self.frames.read_chunk(1) {
                    chunk.commit_all();
                }
                continue;
            }
            if packet.first > offset {
                break;
            }
            let at = (offset - packet.first) as usize;
            let sample = packet.data[at];
            let reserve = self.frames.slots() * BLOCK - at;
            return (Some(sample), reserve as u32);
        }
        (None, 0)
    }
}

struct Background {
    requests: Consumer<Request>,
    frames: Producer<Packet>,
}
impl Background {
    fn run(&mut self, state: &Shared) -> anyhow::Result<()> {
        let reader = SourceReader::default();
        while !state.stop.load(Acquire) {
            let Ok(req) = self.requests.pop() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            let current = || state.current(req.token);
            if !current() {
                continue;
            }
            let mut stream = Renderer::new(state.rate, req.speed)?;
            while current() {
                if self.frames.is_full() {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
                let mut packet = Packet {
                    token: req.token,
                    first: stream.produced,
                    data: [[0.; 2]; BLOCK],
                };
                let read = |i| {
                    while current() {
                        if let Some(frame) =
                            source_at(&reader, &req.source, req.start, req.range, state.rate, i)
                        {
                            return Some(frame);
                        }
                        // A paged source can miss while direct playback is
                        // still healthy. Never publish invented PCM or modify
                        // its current playback hint to expedite lookahead.
                        thread::sleep(Duration::from_millis(1));
                    }
                    None
                };
                if !stream.block(read, &mut packet.data)? || !current() {
                    break;
                }
                anyhow::ensure!(
                    self.frames.push(packet).is_ok(),
                    "File tonale désynchronisée"
                );
            }
        }
        Ok(())
    }
}

/// Owned by Remote on the control thread. Start lazily at the first valid
/// request. Joining the worker is exclusively a control-thread operation.
pub(crate) struct KeyWorker {
    shared: Arc<Shared>,
    background: Option<Background>,
    join: Option<JoinHandle<()>>,
}
impl KeyWorker {
    pub(crate) fn start(&mut self) -> Result<(), &'static str> {
        self.shared.ready()?;
        let Some(mut bg) = self.background.take() else {
            return Ok(());
        };
        let state = self.shared.clone();
        let join = thread::Builder::new()
            .name("verrou-tonal".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bg.run(&state)));
                if !matches!(result, Ok(Ok(()))) {
                    state.failed.store(true, Release);
                }
            })
            .map_err(|_| {
                self.shared.failed.store(true, Release);
                FAILED
            })?;
        self.join = Some(join);
        Ok(())
    }
}
impl Drop for KeyWorker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Release);
        if let Some(worker) = self.join.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) fn install(engine: &mut Engine, rate: u32) -> [KeyWorker; 2] {
    qualification::warm(rate);
    std::array::from_fn(|deck| {
        let shared = Arc::new(Shared {
            rate,
            token: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        });
        let (tx, requests) = RingBuffer::new(4);
        let (frames, rx) = RingBuffer::new(PACKETS);
        engine.install_key_stream(
            deck,
            Box::new(Realtime {
                shared: shared.clone(),
                token: 0,
                requests: tx,
                frames: rx,
            }),
        );
        KeyWorker {
            shared,
            background: Some(Background { requests, frames }),
            join: None,
        }
    })
}
