//! A single worker owns each long track's decoder. Only complete pages become
//! visible. Neither the audio thread nor a concurrent seek can observe a torn
//! stereo pair or block on a file.
use crate::decode::{Input, PAGE};
use anyhow::Result;
use gv_core::{Memory, Pcm, Stereo};
use std::{
    ops::RangeInclusive,
    sync::{
        Arc, OnceLock,
        atomic::{
            AtomicBool, AtomicU64, AtomicUsize,
            Ordering::{Acquire, Relaxed, Release, SeqCst},
        },
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const MEMORY_FRAMES: usize = (32 << 20) / size_of::<Stereo>();
const SLOTS: usize = MEMORY_FRAMES / PAGE;
const NONE: usize = usize::MAX;
const NO_LOOP: u64 = u64::MAX;

// Each address names one page of at least 4096 frames. The decoded length
// is bounded by the RIFF size or the decoder quota. Both indices fit in u32.
fn loop_edges(range: u64) -> [usize; 2] {
    [(range >> 32) as usize, (range as u32) as usize]
}

pub fn reader_at(
    mut input: Input,
    cues: [Option<f64>; 8],
    frame: f64,
    cancelled: &dyn Fn() -> bool,
) -> Result<Arc<dyn Pcm>> {
    anyhow::ensure!(
        (0.0..input.frames as f64).contains(&frame),
        "Point de départ hors titre"
    );
    let start = frame.floor() as usize;
    if input.frames <= MEMORY_FRAMES {
        let mut samples = vec![[0.; 2]; input.frames];
        for (page, data) in samples.chunks_mut(PAGE).enumerate() {
            crate::check_cancel(cancelled)?;
            input.read_cancellable(page * PAGE, data, cancelled)?;
        }
        return Ok(Arc::new(Memory(samples)));
    }

    let len = input.frames;
    let mut cues: Vec<_> = cues
        .into_iter()
        .flatten()
        .map(|f| f as usize / PAGE)
        .filter(|&p| p < len.div_ceil(PAGE))
        .collect();
    cues.sort_unstable();
    cues.dedup();
    let pages = Arc::new(Pages {
        warm: (input.rate as usize).div_ceil(PAGE),
        cues,
        failed: AtomicBool::new(false),
        slots: (0..SLOTS).map(|_| OnceLock::new()).collect(),
        map: (0..len.div_ceil(PAGE))
            .map(|_| AtomicUsize::new(NONE))
            .collect(),
        center: AtomicUsize::new(start / PAGE),
        miss: AtomicUsize::new(NONE),
        active: AtomicU64::new(NO_LOOP),
        candidate: AtomicU64::new(NO_LOOP),
        evicting: AtomicUsize::new(NONE),
        prefetch: AtomicBool::new(false),
        stop: AtomicBool::new(false),
    });
    let mut worker = Worker {
        pages: Arc::clone(&pages),
        input,
        next: 0,
        residents: vec![NONE; SLOTS],
    };
    // Prime the displayed point, including both wings of the interpolator,
    // and half a second ahead. The decoder remains independent of preview.
    let last = start
        .saturating_add(worker.input.rate as usize / 2 + 8)
        .min(len - 1);
    for page in start.saturating_sub(8) / PAGE..=last / PAGE {
        crate::check_cancel(cancelled)?;
        worker.fill(page, start / PAGE, cancelled)?;
    }
    let join = thread::Builder::new()
        .name("gv-pcm".into())
        .spawn(move || {
            // Existing pages remain available after a terminal decoder error.
            // A failed reader is distinct from an ordinary cold seek.
            if worker.run().is_err() && !worker.pages.stop.load(Acquire) {
                worker.pages.failed.store(true, Release);
            }
        })?;
    Ok(Arc::new(Paged {
        len,
        pages,
        join: Some(join),
    }))
}

struct Pages {
    warm: usize,
    cues: Vec<usize>,
    failed: AtomicBool,
    slots: Box<[OnceLock<Box<[AtomicU64]>>]>,
    map: Box<[AtomicUsize]>,
    center: AtomicUsize,
    miss: AtomicUsize,
    active: AtomicU64,
    candidate: AtomicU64,
    evicting: AtomicUsize,
    prefetch: AtomicBool,
    stop: AtomicBool,
}

impl Pages {
    // At 192 kHz these regions require at most 49 pages per endpoint.
    // Warm OUT first so a compressed decoder finishes at IN, ready to
    // continue after wrap. Protect at least one full second in each direction
    // or the complete loop if shorter, plus the interpolation neighbours.
    fn windows(&self, key: u64) -> [RangeInclusive<usize>; 2] {
        let [first, last] = loop_edges(key);
        let begin = first.saturating_sub(1);
        let end = (last + 1).min(self.map.len() - 1);
        [
            last.saturating_sub(self.warm).max(begin)..=end,
            begin..=(first + self.warm).min(end),
        ]
    }
    fn protected(&self, page: usize, key: u64) -> bool {
        key != NO_LOOP && self.windows(key).iter().any(|range| range.contains(&page))
    }
    fn cue(&self, page: usize) -> RangeInclusive<usize> {
        page.saturating_sub(1)..=(page + self.warm).min(self.map.len() - 1)
    }
}

struct Paged {
    len: usize,
    pages: Arc<Pages>,
    join: Option<JoinHandle<()>>,
}

impl Drop for Paged {
    fn drop(&mut self) {
        // Final Source drops are routed to the control thread by the engine.
        self.pages.stop.store(true, Release);
        if let Some(worker) = self.join.take() {
            let _ = worker.join();
        }
    }
}

impl Pcm for Paged {
    #[inline]
    fn get(&self, frame: usize) -> Option<Stereo> {
        if frame >= self.len {
            return None;
        }
        let page = frame / PAGE;
        let index = &self.pages.map[page];
        let ticket = index.load(Acquire);
        if ticket != NONE {
            let slot = self.pages.slots[ticket % SLOTS].get()?;
            let pair = slot[frame % PAGE].load(Acquire);
            // A new sample from a reused slot synchronizes with its prior
            // invalidation. An unchanged ticket therefore belongs to this page.
            if index.load(Acquire) == ticket {
                return Some([
                    f32::from_bits(pair as u32),
                    f32::from_bits((pair >> 32) as u32),
                ]);
            }
        }
        self.pages.miss.store(page, Relaxed);
        None
    }

    fn hint(&self, frame: usize) {
        if frame < self.len {
            self.pages.center.store(frame / PAGE, Relaxed);
        }
    }

    fn read_error(&self) -> Option<&'static str> {
        self.pages
            .failed
            .load(Acquire)
            .then_some("Lecture interrompue. Vérifier le média puis recharger le titre.")
    }

    fn reserve_loop(&self, range: Option<(usize, usize)>) -> bool {
        let Some((start, end)) = range else {
            self.pages.candidate.store(NO_LOOP, SeqCst);
            self.pages.active.store(NO_LOOP, SeqCst);
            return true;
        };
        if start >= end || end > self.len {
            return false;
        }
        let key = ((start / PAGE) as u64) << 32 | ((end - 1) / PAGE) as u64;
        // Publish the candidate before checking the eviction hazard. Either
        // the worker sees this reservation or we detect its pending eviction.
        // Failed attempts leave the old loop intact and request a prefetch.
        self.pages.candidate.store(key, SeqCst);
        self.pages.prefetch.store(true, Release);
        if self.pages.protected(self.pages.evicting.load(SeqCst), key) {
            return false;
        }
        for window in self.pages.windows(key) {
            for page in window {
                if self.pages.map[page].load(SeqCst) == NONE {
                    return false;
                }
            }
        }
        self.pages.active.store(key, SeqCst);
        self.pages.candidate.store(NO_LOOP, SeqCst);
        true
    }
}

struct Worker {
    pages: Arc<Pages>,
    input: Input,
    next: usize,
    residents: Vec<usize>,
}

impl Worker {
    fn run(&mut self) -> Result<()> {
        let ahead = (self.input.rate as usize * 4).div_ceil(PAGE);
        let mut previous = NONE;
        let mut next_cue = 0;
        let mut idle = Instant::now();
        let pages = Arc::clone(&self.pages);
        while !pages.stop.load(Acquire) {
            let miss = pages.miss.swap(NONE, Relaxed);
            let cursor = pages.center.load(Relaxed);
            if miss != NONE {
                // A new distant miss can interrupt a pending FFmpeg restart
                // without poisoning the reader. A repeated request for the
                // same interpolation window must not cancel its own fill.
                let superseded = || {
                    let next = pages.miss.load(Relaxed);
                    next != NONE && next.abs_diff(miss) > 1
                };
                for p in std::iter::once(miss).chain(pages.cue(miss)) {
                    if !self.fetch(p, cursor, &superseded)? {
                        break;
                    }
                }
                previous = NONE;
                continue;
            }

            if pages.prefetch.swap(false, Acquire) {
                let key = pages.candidate.load(SeqCst);
                if key != NO_LOOP {
                    let obsolete =
                        || pages.candidate.load(SeqCst) != key || pages.miss.load(Relaxed) != NONE;
                    for p in pages.windows(key).into_iter().flatten() {
                        if !self.fetch(p, cursor, &obsolete)? {
                            pages.prefetch.store(true, Release);
                            break;
                        }
                    }
                }
            }

            let replaced = || {
                pages.miss.load(Relaxed) != NONE
                    || pages.center.load(Relaxed).abs_diff(cursor) > ahead
            };
            if previous != cursor {
                idle = Instant::now();
                previous = cursor;
                for delta in 0..=ahead {
                    if pages.stop.load(Acquire)
                        || pages.miss.load(Relaxed) != NONE
                        || pages.center.load(Relaxed) != cursor
                        || !self.fetch(cursor + delta, cursor, &replaced)?
                        || (delta <= ahead / 2
                            && !self.fetch(cursor.saturating_sub(delta), cursor, &replaced)?)
                    {
                        previous = NONE;
                        break;
                    }
                }
                continue;
            }

            // Defer distant hot cues until the playback window is warm.
            // Seek in increasing order and yield immediately to a new miss.
            if let Some(&cue) = pages.cues.get(next_cue)
                && idle.elapsed() >= Duration::from_millis(125)
            {
                let busy = || {
                    pages.center.load(Relaxed) != cursor
                        || pages.miss.load(Relaxed) != NONE
                        || pages.prefetch.load(Acquire)
                };
                let mut ready = true;
                for p in pages.cue(cue) {
                    if !self.fetch(p, cursor, &busy)? {
                        ready = false;
                        break;
                    }
                }
                if ready {
                    next_cue += 1;
                }
            } else {
                thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(())
    }

    /// The cancelled predicate runs between bounded decoder chunks. Remember
    /// the cause even if the cursor has moved again when the pipe is reaped.
    fn fetch(&mut self, page: usize, cursor: usize, superseded: &dyn Fn() -> bool) -> Result<bool> {
        let interrupted = std::cell::Cell::new(false);
        let pages = Arc::clone(&self.pages);
        let cancelled = || {
            interrupted.set(interrupted.get() || pages.stop.load(Acquire) || superseded());
            interrupted.get()
        };
        if cancelled() {
            return Ok(false);
        }
        if self.fill(page, cursor, &cancelled).is_err() && !interrupted.get() {
            thread::sleep(Duration::from_millis(5));
            if let Err(e) = self.fill(page, cursor, &cancelled)
                && !interrupted.get()
            {
                return Err(e);
            }
        }
        Ok(!interrupted.get())
    }

    fn fill(&mut self, page: usize, cursor: usize, cancelled: &dyn Fn() -> bool) -> Result<()> {
        if page >= self.pages.map.len() || self.pages.map[page].load(Relaxed) != NONE {
            return Ok(());
        }
        let mut data = [[0.; 2]; PAGE];
        let valid = PAGE.min(self.input.frames - page * PAGE);
        self.input
            .read_cancellable(page * PAGE, &mut data[..valid], cancelled)?;

        // At the maximum sample rate even two reservations (196 pages),
        // eight hot cues (392) and the playback window (283) fit in 1024
        // slots. A distant seek cannot evict this protected working set.
        loop {
            let victim = self.residents[self.next % SLOTS];
            self.pages.evicting.store(victim, SeqCst);
            if victim == NONE
                || (!(cursor.saturating_sub(2 * self.pages.warm)..=cursor + 4 * self.pages.warm)
                    .contains(&victim)
                    && !self
                        .pages
                        .protected(victim, self.pages.candidate.load(SeqCst))
                    && !self.pages.protected(victim, self.pages.active.load(SeqCst))
                    && !self
                        .pages
                        .cues
                        .iter()
                        .any(|&cue| self.pages.cue(cue).contains(&victim)))
            {
                break;
            }
            self.next = self.next.wrapping_add(1);
        }
        let slot_index = self.next % SLOTS;
        let old_page = self.residents[slot_index];
        if old_page != NONE {
            self.pages.map[old_page].store(NONE, SeqCst);
        }
        self.pages.evicting.store(NONE, SeqCst);
        let samples = self.pages.slots[slot_index]
            .get_or_init(|| (0..PAGE).map(|_| AtomicU64::new(0)).collect());
        for (target, [l, r]) in samples.iter().zip(&data[..valid]) {
            target.store(
                u64::from(l.to_bits()) | (u64::from(r.to_bits()) << 32),
                Release,
            );
        }
        self.residents[slot_index] = page;
        self.pages.map[page].store(self.next, Release);
        self.next = self.next.wrapping_add(1);
        Ok(())
    }
}
