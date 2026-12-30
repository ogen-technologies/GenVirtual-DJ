//! Non-blocking view hand-off and command admission from Qt.
use super::*;
use rtrb::{Producer, RingBuffer};
use std::cell::RefCell;

const ORDINARY: usize = 256;
const RESERVED: usize = 64;
const CAPACITY: usize = ORDINARY + RESERVED;

#[derive(Debug, PartialEq)]
enum Full {
    Ordinary,
    Critical,
}

// One producer (Qt) and one consumer (control). Reserve space for releases
// without allowing them to overtake a press across two drain cycles.
fn enqueue(ring: &mut Producer<Intent>, intent: Intent) -> Result<(), Full> {
    let urgent = intent.urgent();
    if !urgent && ring.slots() <= RESERVED {
        return Err(Full::Ordinary);
    }
    ring.push(intent).map_err(|_| Full::Critical)
}

pub struct Front {
    displayed: std::cell::RefCell<Arc<View>>,
    view: Arc<RwLock<Arc<View>>>,
    send: RefCell<Producer<Intent>>,
    emergency: Arc<AtomicBool>,
    overflow: Arc<AtomicBool>,
    end: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}
pub(super) fn directory() -> Result<PathBuf> {
    let d = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .context("Répertoire de données introuvable")?;
    Ok(d.join("genvirtual-dj"))
}
impl Front {
    pub fn start(demo: bool, proof: bool, midi: Option<MidiOptions>) -> Result<Self> {
        Self::launch(demo, proof, midi, false)
    }
    pub fn launch(
        demo: bool,
        proof: bool,
        midi: Option<MidiOptions>,
        diagnostic: bool,
    ) -> Result<Self> {
        let (send, mut events) = RingBuffer::<Intent>::new(CAPACITY);
        let emergency = Arc::<AtomicBool>::default();
        let stop = emergency.clone();
        let end = Arc::new(AtomicBool::new(false));
        let done = end.clone();
        let overflow = Arc::new(AtomicBool::new(false));
        let saturated = overflow.clone();
        let (init, ready) = mpsc::sync_channel(1);
        let join = thread::Builder::new()
            .name("contrôle".into())
            .spawn(move || {
                let temporary = if proof {
                    tempfile::tempdir().ok()
                } else {
                    None
                };
                let dir = if proof {
                    temporary
                        .as_ref()
                        .map(|t| t.path().to_owned())
                        .context("Impossible d’isoler la capture")
                } else {
                    directory()
                };
                #[cfg(feature = "ui-test")]
                let dir = dir.and_then(|path| {
                    if proof && env::var_os("GVDJ_UI_50K").is_some() {
                        let root = path.join("v2");
                        std::fs::create_dir(&root)?;
                        std::fs::create_dir(root.join("sets"))?;
                        gv_media::Library::reference_catalogue(&root.join("library.sqlite"))?;
                    }
                    Ok(path)
                });
                let mut ctl = match dir.and_then(|path| Control::new(path, demo, proof)) {
                    Ok(ctl) => ctl,
                    Err(e) => {
                        let _ = init.send(Err(e));
                        return;
                    }
                };
                if !proof {
                    let _ = ctl.scan_audio(None);
                }
                ctl.diagnostic = diagnostic;
                ctl.disarmed = diagnostic;
                if let Some((port, mapping)) = midi {
                    match ctl.connect_midi(&port, mapping.as_deref()) {
                        Ok(()) => {}
                        Err(e) => ctl.problem(format!("MIDI indisponible · {e:#}")),
                    }
                }
                let view = Arc::new(RwLock::new(Arc::new(ctl.view())));
                if init.send(Ok(view.clone())).is_err() {
                    return;
                }
                let mut last = Instant::now();
                while !done.load(Ordering::Acquire) {
                    let mut stopping = stop.swap(false, Ordering::AcqRel);
                    if stopping {
                        ctl.emergency_stop();
                    }
                    ctl.poll();
                    if saturated.swap(false, Ordering::AcqRel) {
                        ctl.problem("File d’interface pleine, mouvement ignoré");
                    }
                    // A fixed limit also applies if Qt replenishes the ring while we drain it.
                    for _ in 0..events.slots() {
                        let Ok(intent) = events.pop() else { break };
                        if stop.swap(false, Ordering::AcqRel) {
                            stopping = true;
                            ctl.emergency_stop();
                        }
                        // A queued launch or diagnostic must not survive the
                        // priority stop. Keep independent durable edits.
                        if !stopping
                            || !matches!(
                                intent.name.as_str(),
                                "listen"
                                    | "arm"
                                    | "test"
                                    | "loopback"
                                    | "previewLoad"
                                    | "previewPlay"
                                    | "previewTransfer"
                                    | "play"
                                    | "launchBeat"
                                    | "launchBar"
                                    | "sync"
                                    | "seek"
                                    | "cue"
                                    | "scratch"
                                    | "hot"
                                    | "nudge"
                                    | "record"
                            )
                        {
                            ctl.dispatch(intent)
                        }
                    }
                    if stop.swap(false, Ordering::AcqRel) || stopping {
                        ctl.emergency_stop();
                    }
                    if last.elapsed()
                        >= Duration::from_millis(if ctl.fast_refresh() { 14 } else { 28 })
                    {
                        let next = Arc::new(ctl.view());
                        if let Ok(mut frame) = view.write() {
                            *frame = next;
                        }
                        last = Instant::now();
                    }
                    thread::sleep(Duration::from_millis(2));
                }
                ctl.emergency_stop();
                if let Some(h) = ctl.reporting.take() {
                    let _ = h.join();
                }
                ctl.close_recorder();
                ctl.finish_safety();
                // Allow the callback to finish the anti-click ramp before closing.
                if ctl.session.ready() {
                    let block = ctl.session.snapshot.quantum.clamp(128, 4096);
                    thread::sleep(Duration::from_secs_f64(
                        (block * 2 + 512) as f64 / ctl.session.rate as f64,
                    ));
                }
            })?;
        let view = ready
            .recv()
            .context("Démarrage du contrôleur interrompu")??;
        let frame = view.read().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(Self {
            displayed: std::cell::RefCell::new(frame),
            view,
            send: RefCell::new(send),
            emergency,
            overflow,
            end,
            join: Some(join),
        })
    }
    pub fn read(&self) -> Arc<View> {
        let frame = self.view.read().unwrap_or_else(|e| e.into_inner()).clone();
        self.displayed.replace(frame.clone());
        frame
    }
    pub fn presented(&self) -> Arc<View> {
        self.displayed.borrow().clone()
    }
    pub fn send(&self, name: String, deck: usize, value: f64, text: String) {
        if name.len() > 64 || text.len() > 32_768 || deck >= 2 || !value.is_finite() {
            return;
        }
        if name == "stop" {
            self.emergency.store(true, Ordering::Release);
            return;
        }
        let intent = Intent {
            seen: self.displayed.borrow().seen,
            serial: admission::sequence(),
            name,
            deck,
            value,
            text,
        };
        match enqueue(&mut self.send.borrow_mut(), intent) {
            Ok(()) => (),
            Err(Full::Critical) => self.emergency.store(true, Ordering::Release),
            Err(Full::Ordinary) => self.overflow.store(true, Ordering::Release),
        }
    }
}
impl Drop for Front {
    fn drop(&mut self) {
        self.end.store(true, Ordering::Release);
        if let Some(worker) = self.join.take() {
            let _ = worker.join();
        }
    }
}

#[test]
fn refill_during_drain_does_not_invert_the_press_and_release() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let c = Control::new(dir.path().into(), false, true)?;
    let (mut tx, mut rx) = RingBuffer::new(CAPACITY);
    let intent = |name: &str, value| Intent {
        serial: admission::sequence(),
        seen: c.observation(),
        name: name.into(),
        deck: 1,
        value,
        text: String::new(),
    };
    for _ in 0..ORDINARY {
        enqueue(&mut tx, intent("fader", 0.5)).unwrap();
    }
    let batch = rx.slots();
    for _ in 0..250 {
        assert!(rx.pop().is_ok());
    }
    enqueue(&mut tx, intent("cue", 1.)).unwrap();
    for _ in 1..250 {
        enqueue(&mut tx, intent("fader", 0.5)).unwrap();
    }
    assert_eq!(enqueue(&mut tx, intent("cue", 1.)), Err(Full::Ordinary));
    enqueue(&mut tx, intent("cue", 0.)).unwrap();
    for _ in 1..RESERVED {
        enqueue(&mut tx, intent("previewStop", 0.)).unwrap();
    }
    assert_eq!(enqueue(&mut tx, intent("cue", 0.)), Err(Full::Critical));
    for _ in 250..batch {
        assert_eq!(rx.pop().unwrap().name, "fader");
    }
    let cues: Vec<_> = (0..rx.slots())
        .map(|_| rx.pop().unwrap())
        .filter(|i| i.name == "cue")
        .map(|i| i.value)
        .collect();
    assert_eq!(cues, [1., 0.]);
    Ok(())
}
