//! Decoder-side admission. Three active plans plus one replacement, at
//! 32 MiB of decoded pages each. SQL, GUI and audio never wait for admission.
use super::{Arc, Duration, Prepared, Result, ensure, thread};
use gv_core::Pcm;
use std::sync::{Mutex, Weak};

const READERS: usize = 4;
#[derive(Default)]
pub(super) struct Budget {
    state: Mutex<State>,
}
#[derive(Default)]
struct State {
    pending: usize,
    live: Vec<Weak<dyn Pcm>>,
}
struct Admission<'a>(&'a Mutex<State>);
impl Drop for Admission<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.pending -= 1;
    }
}
impl Budget {
    pub(super) fn run(
        &self,
        cancelled: impl Fn() -> bool,
        decode: impl FnOnce() -> Result<Prepared>,
    ) -> Result<Prepared> {
        let admission = loop {
            ensure!(!cancelled(), "Chargement annulé");
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.live.retain(|pcm| pcm.strong_count() > 0);
            if state.live.len() + state.pending < READERS {
                state.pending += 1;
                break Admission(&self.state);
            }
            drop(state);
            thread::sleep(Duration::from_millis(2));
        };
        let media = decode()?;
        ensure!(!cancelled(), "Chargement annulé");
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .live
            .push(Arc::downgrade(&media.source.pcm));
        drop(admission);
        Ok(media)
    }
}
