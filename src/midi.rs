//! ALSA RawMIDI facultatif. Le thread du port ne touche jamais au moteur.
//! Les commandes rejoignent le contrôleur, les LED suivent les acquittements.
use crate::runtime::Sequence;
use crate::runtime::Snapshot;
use anyhow::{Context, Result, ensure};
use libloading::Library;
use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{CString, c_char, c_int, c_void},
    fs::{self, File},
    io::Read,
    path::Path,
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU8, AtomicU64,
            Ordering::{Acquire, Relaxed, Release},
        },
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const CAPACITY: usize = 128;
const MAX_FILE: u64 = 65_536;
const TICK: Duration = Duration::from_millis(2);
const JOG_RELEASE: Duration = Duration::from_millis(80);
const UNKNOWN: u8 = 255;

#[derive(Debug)]
pub struct MidiCommand {
    pub name: String,
    pub deck: usize,
    pub value: f64,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Note,
    CcButton,
    Cc,
    Jog,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    #[serde(rename = "type")]
    kind: Kind,
    channel: u8,
    number: u8,
    deck: usize,
    command: String,
    value: Option<f64>,
    #[serde(default)]
    led: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mapping {
    version: u8,
    controls: Vec<Binding>,
}

impl Mapping {
    pub(crate) fn read(path: Option<&Path>) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self::standard());
        };
        let meta = fs::metadata(path).context("Impossible de lire le mapping MIDI")?;
        ensure!(
            meta.is_file() && meta.len() <= MAX_FILE,
            "Mapping MIDI trop grand ou non régulier"
        );
        let file = File::open(path).context("Impossible d’ouvrir le mapping MIDI")?;
        let mut bytes = Vec::new();
        file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        Self::parse(&bytes)
    }

    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() as u64 <= MAX_FILE, "Mapping MIDI trop grand");
        let mapping: Self = serde_json::from_slice(bytes).context("Mapping MIDI invalide")?;
        ensure!(
            mapping.version == 1 && (1..=CAPACITY).contains(&mapping.controls.len()),
            "Version inconnue ou nombre de commandes MIDI invalide"
        );
        for (i, b) in mapping.controls.iter().enumerate() {
            ensure!(
                (1..=16).contains(&b.channel) && b.number <= 127 && b.deck < 2 && b.valid(),
                "Commande MIDI invalide à la ligne de contrôle {}",
                i + 1
            );
            ensure!(
                b.kind != Kind::Cc
                    || !mapping.controls[..i]
                        .iter()
                        .any(|other| other.kind == Kind::Cc
                            && other.deck == b.deck
                            && other.command == b.command),
                "Deux curseurs sont affectés à {} · choisissez une seule source",
                b.command
            );
            ensure!(
                !mapping.controls[..i]
                    .iter()
                    .any(|other| other.status() == b.status() && other.number == b.number),
                "Source MIDI en double, canal {}, numéro {}",
                b.channel,
                b.number
            );
        }
        Ok(mapping)
    }

    pub(crate) fn standard() -> Self {
        let mut controls = Vec::new();
        for deck in 0..2 {
            let mut add = |kind, number, cmd: &str, value, led| {
                controls.push(Binding {
                    kind,
                    channel: deck as u8 + 1,
                    number,
                    deck,
                    command: cmd.to_owned(),
                    value,
                    led,
                });
            };
            for (i, cmd) in [
                "play", "cue", "pfl", "tempo", "phase", "lock", "loop", "slip",
            ]
            .into_iter()
            .enumerate()
            {
                add(
                    Kind::Note,
                    36 + i as u8,
                    cmd,
                    None,
                    !matches!(cmd, "tempo" | "phase"),
                );
            }
            for i in 0..8 {
                add(Kind::Note, 48 + i, "hot", Some(i as f64), true);
            }
            for (i, cmd) in [
                "fader", "gain", "low", "mid", "high", "filter", "speed", "wet",
            ]
            .into_iter()
            .enumerate()
            {
                add(Kind::Cc, i as u8 + 1, cmd, None, false);
            }
            add(Kind::Note, 44, "keyLock", None, true);
            add(Kind::Jog, 9, "nudge", Some(0.005), false);
            if deck == 0 {
                add(Kind::Note, 45, "previewPlay", None, true);
                add(Kind::Note, 46, "previewStop", None, false);
                add(Kind::Cc, 20, "previewGain", None, false);
                for (i, cmd) in ["cross", "blend", "headphones", "master"]
                    .into_iter()
                    .enumerate()
                {
                    add(Kind::Cc, 16 + i as u8, cmd, None, false);
                }
            }
        }
        Self {
            version: 1,
            controls,
        }
    }
}

impl Binding {
    fn reader(&self) -> usize {
        if self.command.starts_with("preview") {
            2
        } else {
            self.deck
        }
    }
    fn status(&self) -> u8 {
        (if self.kind == Kind::Note { 0x90 } else { 0xb0 }) | (self.channel - 1)
    }

    fn valid(&self) -> bool {
        let name = self.command.as_str();
        if self.led
            && !matches!(
                name,
                "play"
                    | "cue"
                    | "pfl"
                    | "lock"
                    | "keyLock"
                    | "previewPlay"
                    | "loop"
                    | "slip"
                    | "hot"
                    | "fx"
            )
        {
            return false;
        }
        match self.kind {
            Kind::Cc => {
                !self.led
                    && self.value.is_none()
                    && self.range().is_some()
                    && (self.deck == 0
                        || !matches!(
                            name,
                            "previewGain" | "cross" | "blend" | "headphones" | "master"
                        ))
            }
            Kind::Jog => {
                !self.led
                    && self.value.is_some_and(|v| match name {
                        "nudge" => (0.0001..=0.5).contains(&v),
                        "scratch" => (1.0..=4096.0).contains(&v),
                        _ => false,
                    })
            }
            Kind::Note | Kind::CcButton => match name {
                "play" | "cue" | "pfl" | "tempo" | "phase" | "lock" | "slip" | "reference" => {
                    self.value.is_none()
                }
                "keyLock" => self.value.is_none(),
                "stop" | "previewPlay" | "previewStop" => self.deck == 0 && self.value.is_none(),
                "hot" => self
                    .value
                    .is_some_and(|x| (0.0..=7.).contains(&x) && x.fract() == 0.),
                "fx" => self
                    .value
                    .is_some_and(|x| (0.0..=4.).contains(&x) && x.fract() == 0.),
                "loop" => (1. / 64. ..=256.).contains(&self.value.unwrap_or(4.)),
                "jump" => self.value.is_some_and(|x| x != 0. && x.abs() <= 4096.),
                "nudge" => self.value.is_some_and(|x| x != 0. && x.abs() <= 0.5),
                _ => false,
            },
        }
    }

    fn range(&self) -> Option<(f64, f64)> {
        Some(match self.command.as_str() {
            "fader" | "wet" | "previewGain" | "cross" | "blend" | "headphones" | "master" => {
                (0., 1.)
            }
            "gain" | "low" | "mid" | "high" => (0., 2.),
            "filter" => (-1., 1.),
            "speed" => (0.75, 1.25),
            _ => return None,
        })
    }

    fn target(&self, s: &Snapshot) -> f64 {
        let d = &s.state.decks[self.deck];
        f64::from(match self.command.as_str() {
            "previewGain" => s.state.preview.gain,
            "gain" => d.gain,
            "fader" => d.fader,
            "low" => d.eq[0],
            "mid" => d.eq[1],
            "high" => d.eq[2],
            "wet" => d.wet,
            "filter" => d.filter,
            "cross" => s.state.cross,
            "blend" => s.state.blend,
            "master" => s.state.master,
            "headphones" => s.state.headphones,
            "speed" => return d.speed,
            _ => return 0.,
        })
    }

    fn move_fader(&self, s: &Snapshot, raw: u8, pickup: &mut Pickup) -> Option<f64> {
        let (lo, hi) = self.range()?;
        let goal = (self.target(s) - lo) / (hi - lo);
        let x = f64::from(raw);
        // Le cran central (64) doit vraiment rendre l'EQ et le tempo neutres.
        let (wanted, normal) = match self.command.as_str() {
            "fader" | "wet" | "previewGain" | "master" | "headphones" => (goal * 127., x / 127.),
            _ => (
                if goal <= 0.5 {
                    goal * 128.
                } else {
                    64. + (goal - 0.5) * 126.
                },
                if raw <= 64 {
                    x / 128.
                } else {
                    0.5 + (x - 64.) / 126.
                },
            ),
        };
        pickup
            .accept(raw, wanted)
            .then_some(lo + (hi - lo) * normal)
    }

    fn lit(&self, s: &Snapshot) -> bool {
        let d = &s.state.decks[self.deck];
        match self.command.as_str() {
            "play" => d.playing,
            "cue" => s.held[self.deck],
            "pfl" => d.pfl && s.state.independent,
            "loop" => d.loop_beats > 0.,
            "slip" => d.slip,
            "lock" => d.lock,
            "keyLock" => d.key_active,
            "previewPlay" => s.state.preview.playing,
            "hot" => d.cues[self.value.unwrap_or(0.) as usize].is_some(),
            "fx" => self.value == Some(f64::from(d.fx)),
            _ => false,
        }
    }
}

/// Conserve le statut courant entre les lectures ALSA. L'horloge MIDI et les
/// autres messages temps réel peuvent être intercalés entre deux octets.
#[derive(Default)]
struct Decoder {
    status: u8,
    first: Option<u8>,
}

impl Decoder {
    fn feed(&mut self, byte: u8) -> Option<[u8; 3]> {
        match byte {
            0xf8..=0xff => None,
            0x80..=0xf7 => {
                self.status = match byte & 0xf0 {
                    0x80 | 0x90 | 0xb0 => byte,
                    _ => 0,
                };
                self.first = None;
                None
            }
            _ if self.status == 0 => None,
            _ => {
                if let Some(number) = self.first.take() {
                    Some(if self.status & 0xf0 == 0x80 {
                        [self.status | 0x10, number, 0]
                    } else {
                        [self.status, number, byte]
                    })
                } else {
                    self.first = Some(byte);
                    None
                }
            }
        }
    }
}

#[derive(Default)]
struct Shared {
    quit: AtomicBool,
    learning: AtomicBool,
    learned: AtomicU64,
    connected: AtomicBool,
    output: AtomicBool,
    overflow: AtomicU64,
    // Marqueurs monotones, indépendants de la disponibilité de la file.
    stop: AtomicU64,
    reset: AtomicU64,
    generation: [AtomicU64; 3],
    lights: Vec<AtomicU8>,
}

struct Event {
    seq: u64,
    index: usize,
    value: u8,
    generation: u64,
}

struct Input {
    bindings: Arc<[Binding]>,
    shared: Arc<Shared>,
    tx: Producer<Event>,
    decoder: Decoder,
    pressed: Vec<bool>,
    seq: u64,
}

impl Input {
    fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            let Some([status, number, value]) = self.decoder.feed(byte) else {
                continue;
            };
            if self.shared.learning.load(Acquire)
                && !self
                    .bindings
                    .iter()
                    .any(|b| b.status() == status && b.number == number && b.command == "stop")
            {
                if status & 0xf0 != 0x90 || value != 0 {
                    self.shared
                        .learned
                        .store(u64::from(status) << 8 | u64::from(number), Release);
                }
                continue;
            }
            let Some(index) = self
                .bindings
                .iter()
                .position(|b| b.status() == status && b.number == number)
            else {
                continue;
            };
            let b = &self.bindings[index];
            if matches!(b.kind, Kind::Note | Kind::CcButton) {
                let down = if b.kind == Kind::Note {
                    value != 0
                } else {
                    value >= 64
                };
                if self.pressed[index] == down {
                    continue;
                }
                self.pressed[index] = down;
                if !down && !matches!(b.command.as_str(), "cue" | "nudge") {
                    continue;
                }
            }
            self.seq = self.seq.saturating_add(1);
            if b.command == "stop" {
                self.shared.stop.store(self.seq, Release);
                continue;
            }
            let generation = self.shared.generation[b.reader()].load(Acquire);
            if self
                .tx
                .push(Event {
                    seq: self.seq,
                    index,
                    value,
                    generation,
                })
                .is_err()
            {
                // Même si le relâchement est l'événement perdu, le prochain
                // sondage le synthétise et refuse tout appui antérieur.
                self.shared.overflow.fetch_add(1, Relaxed);
                self.shared.reset.store(self.seq, Release);
            }
        }
    }

    fn disconnect(&mut self) {
        self.decoder = Decoder::default();
        self.pressed.fill(false);
        self.seq = self.seq.saturating_add(1);
        self.shared.reset.store(self.seq, Release);
        self.shared.connected.store(false, Release);
        self.shared.learning.store(false, Release);
        self.shared.learned.store(0, Release);
    }
}

#[derive(Clone, Copy, Default)]
struct Pickup {
    last: Option<f64>,
    attached: bool,
    waiting: Option<Sequence>,
    after: Option<u64>,
}

impl Pickup {
    fn accept(&mut self, raw: u8, goal: f64) -> bool {
        let x = f64::from(raw);
        let last = self.last.replace(x);
        if !self.attached {
            self.attached = (0.0..=127.).contains(&goal)
                && ((goal - x).abs() <= 0.6
                    || last.is_some_and(|last| (x - goal) * (last - goal) <= 0.));
        }
        self.attached
    }
}

#[derive(Clone, Copy, Default)]
struct Held {
    cue: bool,
    nudge: bool,
    scratch: bool,
    jog_deadline: Option<Instant>,
}

fn emit(out: &mut Vec<MidiCommand>, deck: usize, name: &str, value: f64) {
    out.push(MidiCommand {
        name: name.to_owned(),
        deck,
        value,
    });
}

impl Held {
    fn release(&mut self, deck: usize, all: bool, out: &mut Vec<MidiCommand>) {
        if all && std::mem::take(&mut self.cue) {
            emit(out, deck, "cue", 0.);
        }
        if std::mem::take(&mut self.nudge) {
            emit(out, deck, "nudge", 0.);
        }
        if std::mem::take(&mut self.scratch) {
            emit(out, deck, "scratch", -1.);
        }
        self.jog_deadline = None;
    }
}

pub struct Midi {
    bindings: Arc<[Binding]>,
    shared: Arc<Shared>,
    rx: Consumer<Event>,
    worker: Option<JoinHandle<()>>,
    pickup: Vec<Pickup>,
    held: [Held; 2],
    stamps: [Option<(u64, u64)>; 2],
    preview_generation: (u64, u64),
    stop: u64,
    reset: u64,
    port: String,
}

impl Midi {
    fn pair(port: &str, mapping: Mapping) -> (Self, Input) {
        let bindings: Arc<[Binding]> = mapping.controls.into();
        let shared = Arc::new(Shared {
            lights: (0..bindings.len())
                .map(|_| AtomicU8::new(UNKNOWN))
                .collect(),
            ..Default::default()
        });
        let (tx, rx) = RingBuffer::new(CAPACITY);
        (
            Self {
                bindings: bindings.clone(),
                shared: shared.clone(),
                rx,
                worker: None,
                pickup: vec![Pickup::default(); bindings.len()],
                held: Default::default(),
                stamps: [None; 2],
                preview_generation: (0, 0),
                stop: 0,
                reset: 0,
                port: port.to_owned(),
            },
            Input {
                pressed: vec![false; bindings.len()],
                bindings,
                shared,
                tx,
                decoder: Decoder::default(),
                seq: 0,
            },
        )
    }

    pub fn open(port: &str, mapping: Option<&Path>) -> Result<Self> {
        Self::open_profile(port, Mapping::read(mapping)?)
    }
    pub(crate) fn open_profile(port: &str, mapping: Mapping) -> Result<Self> {
        let card = hardware_card(port)?;
        let (mut client, input) = Self::pair(port, mapping);
        let name = CString::new(port)?;
        let (tx, rx) = mpsc::sync_channel(1);
        client.worker = Some(
            thread::Builder::new()
                .name("midi-alsa".into())
                .spawn(move || {
                    drive(name, card, input, tx);
                })?,
        );
        rx.recv().context("Échec du thread MIDI")??;
        Ok(client)
    }

    pub(crate) fn stop_pending(&mut self) {
        for generation in &self.shared.generation {
            generation.fetch_add(1, Release);
        }
        self.held = Default::default();
        for p in &mut self.pickup {
            p.attached = false;
            p.last = None;
        }
    }
    pub(crate) fn external(&mut self, deck: usize, name: &str, seq: Sequence) {
        for (binding, pickup) in self.bindings.iter().zip(&mut self.pickup) {
            if binding.kind == Kind::Cc
                && binding.command == name
                && (binding.deck == deck
                    || matches!(
                        name,
                        "master" | "headphones" | "blend" | "cross" | "previewGain"
                    ))
            {
                *pickup = Pickup {
                    waiting: Some(seq),
                    ..Default::default()
                };
            }
        }
    }
    pub(crate) fn acknowledged(&mut self, seq: Sequence, frame: u64) {
        for p in &mut self.pickup {
            if p.waiting == Some(seq) {
                p.waiting = None;
                p.after = Some(frame);
            }
        }
    }
    pub(crate) fn neutralize(&mut self) -> Vec<MidiCommand> {
        let mut commands = Vec::new();
        for (deck, held) in self.held.iter_mut().enumerate() {
            held.release(deck, true, &mut commands);
        }
        self.stop_pending();
        commands
    }
    pub(crate) fn learn(&mut self, enabled: bool) {
        self.stop_pending();
        self.shared.learned.store(0, Release);
        self.shared.learning.store(enabled, Release);
    }
    pub(crate) fn connected(&self) -> bool {
        self.shared.connected.load(Acquire)
    }
    pub(crate) fn learning(&self) -> bool {
        self.shared.learning.load(Acquire)
    }
    pub(crate) fn learned(&self) -> Option<(u8, u8)> {
        if !self.connected() || !self.learning() {
            return None;
        }
        let id = self.shared.learned.load(Acquire);
        (id != 0).then_some(((id >> 8) as u8, id as u8))
    }
    pub fn status(&self) -> String {
        let state = if !self.shared.connected.load(Acquire) {
            "déconnecté"
        } else if self.shared.output.load(Acquire) {
            "entrée et LED"
        } else {
            "entrée seule"
        };
        let mut text = format!("MIDI {} · {state}", self.port);
        let overflows = self.shared.overflow.load(Relaxed);
        if overflows != 0 {
            text.push_str(&format!(" · saturations {overflows}"));
        }
        if let Some(i) = self
            .pickup
            .iter()
            .position(|p| p.last.is_some() && !p.attached)
        {
            let b = &self.bindings[i];
            text.push_str(&format!(" · rattraper CC {} canal {}", b.number, b.channel));
        }
        text
    }

    pub fn poll(&mut self, s: &Snapshot) -> Vec<MidiCommand> {
        let now = Instant::now();
        let mut out = Vec::new();
        let reset = self.shared.reset.load(Acquire);
        let stop = self.shared.stop.load(Acquire);
        let stopping = stop > self.stop;
        let interrupted = reset > self.reset || stopping;
        if stopping {
            emit(&mut out, 0, "stop", 0.);
        }
        self.stop = stop;
        self.reset = reset;
        for (deck, held) in self.held.iter_mut().enumerate() {
            let stamp = (s.stamps[deck].epoch.0, s.stamps[deck].generation.0);
            let changed = self.stamps[deck]
                .replace(stamp)
                .is_some_and(|old| old != stamp);
            if changed {
                self.shared.generation[deck].fetch_add(1, Release);
            }
            if interrupted || changed {
                held.release(deck, true, &mut out);
                for (i, b) in self.bindings.iter().enumerate() {
                    if b.deck == deck {
                        self.pickup[i] = Pickup::default();
                    }
                }
            } else if held.jog_deadline.is_some_and(|deadline| now >= deadline) {
                held.release(deck, false, &mut out);
            }
        }
        for (i, b) in self.bindings.iter().enumerate() {
            if b.led {
                self.shared.lights[i].store(if b.lit(s) { 127 } else { 0 }, Release);
            }
        }
        let stamp = (s.preview_stamp.epoch.0, s.preview_stamp.generation.0);
        if self.preview_generation != stamp {
            self.preview_generation = stamp;
            for (i, b) in self.bindings.iter().enumerate() {
                if b.command.starts_with("preview") {
                    self.pickup[i] = Pickup::default();
                }
            }
            self.shared.generation[2].fetch_add(1, Release);
        }
        let mut scratch = s.state.decks.map(|d| d.pos);
        for _ in 0..CAPACITY {
            let Ok(event) = self.rx.pop() else { break };
            let b = &self.bindings[event.index];
            // STOP owns this poll, including newer presses already in the
            // ring. A held key must physically rise before it can fire again.
            if stopping
                || event.seq <= stop.max(reset)
                || event.generation != self.shared.generation[b.reader()].load(Acquire)
            {
                continue;
            }
            let name = b.command.as_str();
            let held = &mut self.held[b.deck];
            let value = match b.kind {
                Kind::Cc => {
                    let p = &mut self.pickup[event.index];
                    if p.waiting.is_some() || p.after.is_some_and(|frame| s.state.frame <= frame) {
                        continue;
                    }
                    p.after = None;
                    let Some(x) = b.move_fader(s, event.value, &mut self.pickup[event.index])
                    else {
                        continue;
                    };
                    x
                }
                Kind::Jog => {
                    let direction = match event.value {
                        0 | 64 => {
                            held.release(b.deck, false, &mut out);
                            continue;
                        }
                        1..=63 => f64::from(event.value),
                        _ => f64::from(event.value) - 128.,
                    };
                    let delta = direction * b.value.unwrap_or(0.);
                    held.jog_deadline = Some(now + JOG_RELEASE);
                    if name == "scratch" {
                        held.scratch = true;
                        scratch[b.deck] = (scratch[b.deck] + delta).max(0.);
                        scratch[b.deck]
                    } else {
                        held.nudge = true;
                        delta.clamp(-0.5, 0.5)
                    }
                }
                Kind::Note | Kind::CcButton => {
                    let down = if b.kind == Kind::Note {
                        event.value != 0
                    } else {
                        event.value >= 64
                    };
                    match name {
                        "cue" => {
                            if !down && !held.cue {
                                continue;
                            }
                            held.cue = down;
                            if down { 1. } else { 0. }
                        }
                        "nudge" => {
                            if !down && !held.nudge {
                                continue;
                            }
                            held.nudge = down;
                            if down { b.value.unwrap_or(0.) } else { 0. }
                        }
                        "loop" if s.state.decks[b.deck].loop_beats > 0. => 0.,
                        "loop" => b.value.unwrap_or(4.),
                        _ => b.value.unwrap_or(1.),
                    }
                }
            };
            // Fusionner les mouvements consécutifs sans dépasser un relâchement.
            if matches!(b.kind, Kind::Cc | Kind::Jog)
                && let Some(previous) = out.last_mut()
                && previous.deck == b.deck
                && previous.name == name
                && !(name == "nudge" && previous.value == 0.
                    || name == "scratch" && previous.value < 0.)
            {
                previous.value = value;
            } else {
                emit(&mut out, b.deck, name, value);
            }
        }
        // A producer can publish STOP while we drain the ring. Never hand
        // out a CUE from that batch before stop_pending clears its release.
        let latest_stop = self.shared.stop.load(Acquire);
        if latest_stop > self.stop {
            self.stop = latest_stop;
            out.clear();
            emit(&mut out, 0, "stop", 0.);
            self.stop_pending();
        }
        out
    }
}

impl Drop for Midi {
    fn drop(&mut self) {
        self.shared.quit.store(true, Release);
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}

/// Interdit les noms ALSA libres (greffons, alias). Seul hw:C,D[,S]
/// avec indices numériques est admis pour cet adaptateur Linux.
fn hardware_card(port: &str) -> Result<u8> {
    let message = "Port MIDI attendu sous la forme hw:carte,périphérique[,sous-périphérique]";
    ensure!(port.len() <= 16, "{message}");
    let mut ids = port
        .strip_prefix("hw:")
        .context(message)?
        .split(',')
        .map(|s| {
            ensure!(s.as_bytes().iter().all(u8::is_ascii_digit), "{message}");
            s.parse::<u8>().context(message)
        });
    let card = ids.next().context(message)??;
    ids.next().context(message)??;
    if let Some(subdevice) = ids.next() {
        subdevice?;
    }
    ensure!(ids.next().is_none(), "{message}");
    Ok(card)
}

/// Le numéro ALSA seul peut être réattribué. N'autoriser une reconnexion
/// qu'avec les mêmes identifiants USB et le même numéro de série non vide.
/// Aucun identifiant ne sort du worker ni n'est enregistré.
fn identity(card: u8) -> Option<[String; 3]> {
    let dir = format!("/sys/class/sound/card{card}/device/..");
    let read = |field: &str| {
        fs::read_to_string(Path::new(&dir).join(field))
            .ok()
            .filter(|v| !v.trim().is_empty())
    };
    Some([read("idVendor")?, read("idProduct")?, read("serial")?])
}

type Handle = *mut c_void;
type Open = unsafe extern "C" fn(*mut Handle, *mut Handle, *const c_char, c_int) -> c_int;
type Close = unsafe extern "C" fn(Handle) -> c_int;
type RawRead = unsafe extern "C" fn(Handle, *mut c_void, usize) -> isize;
type RawWrite = unsafe extern "C" fn(Handle, *const c_void, usize) -> isize;

struct Alsa {
    input: Handle,
    output: Handle,
    read: RawRead,
    write: RawWrite,
    close: Close,
    discard: Close,
    _library: Library,
}

impl Alsa {
    fn open(name: &CString, leds: bool) -> Result<Self> {
        const NONBLOCK: c_int = 2;
        // SAFETY: signatures issues de alsa/rawmidi.h. Le worker est seul à
        // créer et utiliser ces handles. La bibliothèque reste chargée
        // jusqu'après leur fermeture. Les pointeurs de sortie sont locaux.
        unsafe {
            let lib = Library::new("libasound.so.2").context("Bibliothèque ALSA absente")?;
            let open = *lib.get::<Open>(b"snd_rawmidi_open\0")?;
            let mut device = Self {
                read: *lib.get(b"snd_rawmidi_read\0")?,
                write: *lib.get(b"snd_rawmidi_write\0")?,
                close: *lib.get(b"snd_rawmidi_close\0")?,
                discard: *lib.get(b"snd_rawmidi_drop\0")?,
                _library: lib,
                input: null_mut(),
                output: null_mut(),
            };
            let mut input = null_mut();
            let mut output = null_mut();
            if leds && open(&mut input, &mut output, name.as_ptr(), NONBLOCK) >= 0 {
                device.input = input;
                device.output = output;
            } else {
                let result = open(&mut input, null_mut(), name.as_ptr(), NONBLOCK);
                if result < 0 {
                    return Err(std::io::Error::from_raw_os_error(result.saturating_neg()))
                        .context("Ouverture du port MIDI impossible");
                }
                device.input = input;
            }
            ensure!(!device.input.is_null(), "Entrée MIDI absente");
            Ok(device)
        }
    }

    fn read_into(&mut self, buffer: &mut [u8]) -> Option<usize> {
        // SAFETY: entrée ouverte dans ce thread. Le tampon exclusif reste
        // vivant le temps de l'appel synchrone et n'est jamais conservé par ALSA.
        let n = unsafe { (self.read)(self.input, buffer.as_mut_ptr().cast(), buffer.len()) };
        match n {
            -11 | -4 => Some(0), // EAGAIN ou EINTR sous Linux
            n if n > 0 && n as usize <= buffer.len() => Some(n as usize),
            _ => None,
        }
    }

    fn send(&mut self, data: &[u8]) -> Option<usize> {
        if self.output.is_null() {
            return None;
        }
        // SAFETY: sortie ouverte et non partagée. Les octets sont empruntés
        // seulement pendant l'appel non bloquant sur le thread propriétaire.
        let n = unsafe { (self.write)(self.output, data.as_ptr().cast(), data.len()) };
        match n {
            -11 | -4 => Some(0),
            n if n >= 0 && n as usize <= data.len() => Some(n as usize),
            _ => None,
        }
    }
}

impl Drop for Alsa {
    fn drop(&mut self) {
        // SAFETY: après la dernière itération du worker, annuler les octets
        // restants puis fermer une fois chaque handle avant de libérer libasound.
        unsafe {
            for h in [self.output, self.input] {
                if !h.is_null() {
                    (self.discard)(h);
                    (self.close)(h);
                }
            }
        }
    }
}

/// Une écriture partielle doit se terminer avant d'émettre le statut suivant.
struct Lights {
    sent: Vec<u8>,
    index: usize,
    bytes: [u8; 3],
    offset: usize,
}

impl Lights {
    fn new(count: usize) -> Self {
        Self {
            sent: vec![UNKNOWN; count],
            index: 0,
            bytes: [0; 3],
            offset: 0,
        }
    }

    fn update(
        &mut self,
        input: &Input,
        mut send: impl FnMut(&[u8]) -> Option<usize>,
    ) -> Option<()> {
        let n = self.sent.len();
        let mut budget = 8;
        for _ in 0..n {
            let i = self.index;
            if self.offset == 0 {
                let desired = input.shared.lights[i].load(Acquire);
                if desired == UNKNOWN || desired == self.sent[i] {
                    self.index = (i + 1) % n;
                    continue;
                }
                let b = &input.bindings[i];
                self.bytes = [b.status(), b.number, desired];
            }
            self.offset += send(&self.bytes[self.offset..])?;
            if self.offset < 3 {
                break;
            }
            self.sent[i] = self.bytes[2];
            self.offset = 0;
            self.index = (i + 1) % n;
            budget -= 1;
            if budget == 0 {
                break;
            }
        }
        Some(())
    }
}

fn drive(name: CString, card: u8, mut input: Input, initial: mpsc::SyncSender<Result<()>>) {
    let leds = input.bindings.iter().any(|b| b.led);
    let original = identity(card);
    let mut port = match Alsa::open(&name, leds) {
        Ok(port) => port,
        Err(e) => {
            let _ = initial.send(Err(e));
            return;
        }
    };
    let mut initial = Some(initial);
    let mut bytes = [0u8; 256];
    loop {
        let mut lights = Lights::new(input.bindings.len());
        let mut output = !port.output.is_null();
        input.shared.output.store(output, Release);
        input.shared.connected.store(true, Release);
        if let Some(tx) = initial.take() {
            let _ = tx.send(Ok(()));
        }
        while !input.shared.quit.load(Acquire) {
            let Some(n) = port.read_into(&mut bytes) else {
                break;
            };
            input.feed(&bytes[..n]);
            if output && lights.update(&input, |data| port.send(data)).is_none() {
                output = false;
                input.shared.output.store(false, Release);
            }
            thread::sleep(TICK);
        }
        input.disconnect();
        drop(port);
        if original.is_none() {
            return;
        }
        loop {
            for _ in 0..50 {
                if input.shared.quit.load(Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(20));
            }
            if identity(card) == original
                && let Ok(next) = Alsa::open(&name, leds)
                && identity(card) == original
            {
                port = next;
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(controls: &str) -> (Midi, Input) {
        let json = format!(r#"{{"version":1,"controls":[{controls}]}}"#);
        Midi::pair("test", Mapping::parse(json.as_bytes()).unwrap())
    }

    #[test]
    fn raw_midi_stream_preserves_running_status_and_skips_unmapped_data() {
        let (mut midi, mut input) = Midi::pair("test", Mapping::standard());
        let s = Snapshot::default();
        input.feed(&[0x91, 36, 0xf8]);
        assert!(midi.poll(&s).is_empty());
        input.feed(&[5, 36, 5, 36, 0, 37, 120, 0xf8, 0x81, 37, 78]);
        let commands = midi.poll(&s);
        assert_eq!(commands.len(), 3);
        assert_eq!((&*commands[0].name, commands[0].deck), ("play", 1));
        assert_eq!((&*commands[1].name, commands[1].value), ("cue", 1.));
        assert_eq!((&*commands[2].name, commands[2].value), ("cue", 0.));
        input.feed(&[0xf0, 36, 120, 0xf7, 36, 120, 0xc0, 36, 36, 0xe1, 36, 120]);
        assert!(midi.poll(&s).is_empty());
    }

    #[test]
    fn catches_the_fader_again_after_port_loss_and_rejects_old_commands() {
        let (mut midi, mut input) = Midi::pair("test", Mapping::standard());
        let mut s = Snapshot::default();
        s.state.decks[0].fader = 0.5;
        input.feed(&[0xb0, 1, 1, 1, 12, 1, 40]);
        assert!(midi.poll(&s).is_empty());
        input.feed(&[1, 65]);
        let cmd = midi.poll(&s);
        assert_eq!((&*cmd[0].name, cmd[0].value), ("fader", 65. / 127.));
        input.feed(&[0x90, 37, 127, 0xb0, 9, 127]);
        let cmd = midi.poll(&s);
        assert_eq!((&*cmd[1].name, cmd[1].value), ("nudge", -0.005));
        input.feed(&[0x90, 36, 127]);
        input.disconnect();
        let releases = midi.poll(&s);
        assert_eq!(releases.len(), 2);
        assert_eq!((&*releases[0].name, releases[0].value), ("cue", 0.));
        assert_eq!((&*releases[1].name, releases[1].value), ("nudge", 0.));
        input.feed(&[0xb0, 1, 8]);
        assert!(midi.poll(&s).is_empty());
        input.feed(&[1, 64]);
        assert_eq!(midi.poll(&s).len(), 1);
    }

    #[test]
    fn stop_is_a_barrier_for_both_orders_of_the_same_poll() {
        let s = Snapshot::default();
        for (first, second) in [(20, 21), (21, 20)] {
            let (mut midi, mut input) = setup(
                r#"
                {"type":"note","channel":1,"number":20,"command":"stop","deck":0},
                {"type":"note","channel":1,"number":21,"command":"cue","deck":1}"#,
            );
            input.feed(&[0x90, first, 127, second, 127]);
            let commands = midi.poll(&s);
            assert_eq!(commands.len(), 1);
            assert_eq!(commands[0].name, "stop");
            midi.stop_pending();
            input.feed(&[0x90, 21, 127, 21, 0, 20, 0]);
            assert!(midi.poll(&s).is_empty());
            input.feed(&[0x90, 21, 127]);
            let fresh = midi.poll(&s);
            assert_eq!((&*fresh[0].name, fresh[0].value), ("cue", 1.));
            input.feed(&[0x80, 21, 42]);
            let release = midi.poll(&s);
            assert_eq!((&*release[0].name, release[0].value), ("cue", 0.));
        }
    }

    #[test]
    fn pressure_cancels_stale_gestures_and_stop_has_an_independent_path() {
        let (mut midi, mut input) = setup(
            r#"
          {"type":"note","channel":1,"number":20,"command":"stop","deck":0},
          {"type":"note","channel":1,"number":21,"command":"cue","deck":1},
          {"type":"cc","channel":1,"number":5,"command":"cross","deck":0}"#,
        );
        let s = Snapshot::default();
        input.feed(&[0x90, 21, 127]);
        assert_eq!(midi.poll(&s)[0].value, 1.);
        for i in 0..CAPACITY {
            input.feed(&[0xb0, 5, i as u8]);
        }
        input.feed(&[0x80, 21, 8, 0x90, 20, 127]);
        let cmds = midi.poll(&s);
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0].name, "stop");
        assert_eq!(
            (&*cmds[1].name, cmds[1].deck, cmds[1].value),
            ("cue", 1, 0.)
        );
        assert!(midi.poll(&s).is_empty());
        assert!(midi.status().contains("saturations 1"));
    }

    #[test]
    fn center_detents_are_neutral_and_motion_bursts_leave_room_for_edges() {
        let (mut midi, mut input) = Midi::pair("test", Mapping::standard());
        let mut s = Snapshot::default();
        s.state.decks[0].speed = 1.;
        s.state.decks[0].eq = [1.; 3];
        input.feed(&[
            0xb0, 7, 64, 3, 64, 6, 64, 1, 0, 1, 40, 1, 90, 1, 127, 0x90, 37, 90, 37, 0,
        ]);
        let cmds = midi.poll(&s);
        assert_eq!(cmds.len(), 6);
        assert_eq!((&*cmds[0].name, cmds[0].value), ("speed", 1.));
        assert_eq!((&*cmds[1].name, cmds[1].value), ("low", 1.));
        assert_eq!((&*cmds[2].name, cmds[2].value), ("filter", 0.));
        assert_eq!((&*cmds[3].name, cmds[3].value), ("fader", 1.));
        assert_eq!((&*cmds[4].name, cmds[4].value), ("cue", 1.));
        assert_eq!((&*cmds[5].name, cmds[5].value), ("cue", 0.));
    }

    #[test]
    fn generation_change_discards_old_press_and_scratch_expires() {
        let (mut midi, mut input) = setup(
            r#"
          {"type":"jog","channel":2,"number":9,"command":"scratch","deck":1,"value":128},
          {"type":"ccButton","channel":2,"number":20,"command":"play","deck":1}"#,
        );
        let mut s = Snapshot::default();
        s.state.decks[1].pos = 2_000.;
        midi.poll(&s);
        input.feed(&[0xb1, 20, 100]);
        s.stamps[1].generation.0 += 1;
        assert!(midi.poll(&s).is_empty());
        input.feed(&[0xb1, 9, 126, 9, 1]);
        let cmds = midi.poll(&s);
        assert_eq!(cmds.last().unwrap().value, 1872.);
        midi.held[1].jog_deadline = Some(Instant::now());
        let cmds = midi.poll(&s);
        assert_eq!((&*cmds[0].name, cmds[0].value), ("scratch", -1.));
        assert!(midi.poll(&s).is_empty());
    }

    #[test]
    fn lights_follow_confirmed_state_and_finish_partial_messages() {
        let (mut midi, mut input) = setup(
            r#"
          {"type":"note","channel":3,"number":20,"command":"play","deck":0,"led":true}"#,
        );
        let mut s = Snapshot::default();
        let mut led = Lights::new(1);
        let mut bytes = Vec::new();
        input.feed(&[0x92, 20, 127]);
        assert_eq!(midi.poll(&s)[0].name, "play");
        led.update(&input, |data| {
            bytes.push(data[0]);
            Some(1)
        })
        .unwrap();
        assert_eq!(bytes, [0x92]);
        s.state.decks[0].playing = true;
        midi.poll(&s);
        for _ in 0..3 {
            led.update(&input, |data| {
                bytes.extend_from_slice(data);
                Some(data.len())
            })
            .unwrap();
        }
        assert_eq!(bytes, [0x92, 20, 0, 0x92, 20, 127]);
    }

    #[test]
    fn accepts_only_explicit_hardware_and_well_formed_maps() {
        for port in [
            "default",
            "hw:1",
            "hw:1,2,3,4",
            "hw:+1,1",
            "hw:1,256",
            "hw:1,-1",
            "hw:1,1\0",
            "hw:1,1;",
        ] {
            assert!(hardware_card(port).is_err());
        }
        assert_eq!(hardware_card("hw:3,2,1").unwrap(), 3);
        assert_eq!(hardware_card("hw:1,0").unwrap(), 1);
        for invalid in [
            r#"{"type":"cc","channel":1,"number":1,"command":"master","deck":0},
               {"type":"cc","channel":1,"number":2,"command":"master","deck":0}"#,
            r#"{"type":"note","channel":0,"number":20,"command":"play","deck":0}"#,
            r#"{"type":"note","channel":1,"number":20,"command":"arm","deck":0}"#,
            r#"{"type":"cc","channel":1,"number":20,"command":"master","deck":1}"#,
            r#"{"type":"note","channel":1,"number":20,"command":"hot","deck":1,"value":8}"#,
            r#"{"type":"jog","channel":1,"number":20,"command":"scratch","deck":1,"value":-2}"#,
            r#"{"type":"cc","channel":1,"number":1,"command":"gain","deck":0},
               {"type":"jog","channel":1,"number":1,"command":"nudge","deck":1,"value":0.012}"#,
        ] {
            let json = format!(r#"{{"version":1,"controls":[{invalid}]}}"#);
            assert!(Mapping::parse(json.as_bytes()).is_err());
        }
        assert!(Mapping::parse(&vec![0; MAX_FILE as usize + 1]).is_err());
        assert!(Mapping::standard().controls.iter().all(Binding::valid));
    }
}

impl Mapping {
    pub(crate) fn edit(&self, source: (u8, u8), data: &str) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Target {
            kind: String,
            command: String,
            deck: usize,
            value: Option<f64>,
            led: bool,
            replace: bool,
            status: u8,
            number: u8,
        }
        let target: Target = serde_json::from_str(data)?;
        let (status, number) = source;
        ensure!(
            (target.status, target.number) == source,
            "La commande captée a changé · refaites le geste"
        );
        let kind = match (status & 0xf0, target.kind.as_str()) {
            (0x90, "button") => Kind::Note,
            (0xb0, "button") => Kind::CcButton,
            (0xb0, "cc") => Kind::Cc,
            (0xb0, "jog") => Kind::Jog,
            _ => anyhow::bail!("Source MIDI incompatible · bouton, potentiomètre ou jog attendu"),
        };
        let mut next = self.clone();
        let b = Binding {
            kind,
            number,
            channel: (status & 15) + 1,
            command: target.command,
            deck: target.deck,
            value: target.value,
            led: target.led,
        };
        if b.kind == Kind::Cc && target.replace {
            next.controls.retain(|old| {
                !(old.kind == Kind::Cc && old.command == b.command && old.deck == b.deck)
            });
        }
        if let Some(old) = next
            .controls
            .iter_mut()
            .find(|old| old.status() == status && old.number == number)
        {
            ensure!(
                target.replace,
                "Source déjà associée à {} · confirmez son remplacement",
                old.command
            );
            *old = b;
        } else {
            next.controls.push(b);
        }
        Self::parse(&serde_json::to_vec(&next)?)
    }
    pub(crate) fn remove(&mut self, index: usize) -> Result<()> {
        ensure!(
            self.controls.len() > 1 && index < self.controls.len(),
            "Conservez au moins une commande"
        );
        self.controls.remove(index);
        Ok(())
    }
}
pub(crate) fn devices() -> Vec<String> {
    let mut ports = Vec::new();
    if let Ok(nodes) = fs::read_dir("/dev/snd") {
        for node in nodes.flatten() {
            if let Some((card, device)) = node
                .file_name()
                .to_str()
                .and_then(|n| n.strip_prefix("midiC"))
                .and_then(|n| n.split_once('D'))
            {
                let port = format!("hw:{card},{device}");
                if hardware_card(&port).is_ok() {
                    ports.push(port);
                }
            }
        }
    }
    ports.sort();
    ports
}

#[cfg(test)]
mod takeover {
    use super::*;
    #[test]
    fn lowering_master_with_mouse_prevents_stale_cc_reopening_it() {
        let (mut client, mut wire) = Midi::pair("test", Mapping::standard());
        let mut s = Snapshot::default();
        s.state.master = 1.;
        wire.feed(&[0xb0, 19, 127]);
        assert_eq!(client.poll(&s).len(), 1);
        client.external(0, "master", Sequence(17));
        client.acknowledged(Sequence(16), 1);
        wire.feed(&[19, 127]);
        assert!(client.poll(&s).is_empty());
        client.acknowledged(Sequence(17), 3);
        wire.feed(&[19, 127]);
        assert!(client.poll(&s).is_empty());
        s.state.frame = 4;
        s.state.master = 0.;
        wire.feed(&[19, 126]);
        assert!(client.poll(&s).is_empty());
        wire.feed(&[19, 0]);
        assert_eq!(client.poll(&s)[0].value, 0.);
        wire.feed(&[19, 45]);
        assert!(client.poll(&s)[0].value > 0.);
    }
    #[test]
    fn learn_is_silent_and_conflicts_are_explicit() -> Result<()> {
        let map = Mapping::standard();
        let (mut client, mut wire) = Midi::pair("test", map.clone());
        client.shared.connected.store(true, Release);
        client.learn(true);
        wire.feed(&[0x90, 36, 127, 36, 0]);
        assert!(client.poll(&Snapshot::default()).is_empty());
        let source = client.learned().unwrap();
        assert_eq!(source, (0x90, 36));
        wire.disconnect();
        assert!(!client.learning() && client.learned().is_none());
        let target = r#"{"kind":"button","command":"keyLock","deck":1,"led":true,"replace":false,"status":144,"number":36}"#;
        assert!(map.edit(source, target).is_err());
        let changed = map.edit(source, &target.replace("false", "true"))?;
        let (mut client, mut wire) = Midi::pair("test", changed);
        wire.feed(&[0x90, 36, 127]);
        let result = client.poll(&Snapshot::default());
        assert_eq!((result[0].name.as_str(), result[0].deck), ("keyLock", 1));
        wire.feed(&[36, 0, 36, 127]);
        client.stop_pending();
        assert!(client.poll(&Snapshot::default()).is_empty());
        Ok(())
    }
}
