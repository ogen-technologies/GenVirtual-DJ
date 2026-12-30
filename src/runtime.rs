//! Single-producer admission and bounded RT block scheduler shared by both drivers.
mod edges;
mod transfer;
use crate::record::Tap;
use edges::{Credits, Edge};
use gv_core::{Action, Boundary, Engine, Frame, Source, State, Stereo};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{
        AtomicU64,
        Ordering::{Acquire, Release},
    },
};
use transfer::{Admission, Gates};
pub use transfer::{TransferGuard, TransferState};

#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct Epoch(pub u64);
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct Generation(pub u64);
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct Revision(pub u64);
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct Sequence(pub u64);
/// Independent sources for held gestures. 0 = desktop, 1 = MIDI.
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct GestureId(pub u8);
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub struct Stamp {
    pub epoch: Epoch,
    pub deck: usize,
    pub generation: Generation,
    pub grid: Revision,
}
pub struct Plan {
    pub deck: usize,
    pub epoch: Epoch,
    pub generation: Generation,
    pub source: Source,
    pub replace: Option<Generation>,
}
pub struct Retired {
    pub deck: usize,
    pub generation: Generation,
    pub rejected: Option<&'static str>,
    pub old: Option<Source>,
}

#[derive(Copy, Clone)]
pub struct Event {
    pub stamp: Stamp,
    pub action: Action,
    pub reference: Option<Stamp>,
    pub protect: bool,
}
#[derive(Copy, Clone)]
struct Queued {
    event: Event,
    seq: Sequence,
    origin: GestureId,
    requested: u64,
    admitted: u64,
    boundary: Option<Boundary>,
    target_motion: Option<u64>,
    hot_position: Option<f64>,
    cancel_target: Option<Sequence>,
}
/// One confirmed in-flight intent. The target is an estimate on the same
/// engine clock as the receipt and changes with continuous speed gestures.
#[derive(Copy, Clone, Debug)]
pub struct Pending {
    pub seq: Sequence,
    pub deck: usize,
    pub reference: usize,
    pub action: Action,
    pub origin: GestureId,
    pub requested: u64,
    pub admitted: u64,
    pub target: Option<u64>,
    /// Immutable source position for drawing, unlike the output deadline.
    pub reference_frame: f64,
}
#[derive(Copy, Clone, Debug)]
pub struct Receipt {
    pub seq: Sequence,
    pub deck: usize,
    /// Last completed audio frame boundary observed by the producer.
    pub requested: u64,
    /// First mutable frame when dequeued by the audio thread.
    pub admitted: u64,
    /// Actual execution or rejection, in the same epoch.
    pub frame: u64,
    pub status: Result<(), &'static str>,
    pub action: Action,
    pub generation: Generation,
    pub origin: GestureId,
    pub grid: Revision,
    pub state: gv_core::DeckState,
}
#[derive(Copy, Clone, Default)]
pub struct Snapshot {
    pub state: State,
    pub stamps: [Stamp; 2],
    pub preview_stamp: Stamp,
    pub held: [bool; 2],
    pub live: [bool; 2],
    pub pending: [Option<u64>; 2],
    pub waiting: [Option<Pending>; MAX_PENDING],
    pub master: Stereo,
    pub phones: Stereo,
    pub quantum: usize,
    pub channels: [Stereo; 2],
    pub transfer: TransferState,
}
const CAP: usize = 256;
const BUDGET: usize = 32;
// Separate admission and receipt credits so cancellation can still revoke
// a launch on the next block edge under a full stream of fader automation.
const CANCEL_CAP: usize = 8;
pub const LAUNCH_CANCELLED: &str = "Départ annulé";
pub const MAX_PENDING: usize = 16;
const ORIGINS: usize = 8;
pub const MAX_QUANTUM: usize = 4096;

#[derive(Default)]
struct Priority {
    stop: AtomicU64,
    reference: AtomicU64,
    quantize_off: AtomicU64,
    latest: [AtomicU64; 3],
    active: [AtomicU64; 3],
    gates: Gates,
    clock: AtomicU64,
    work: AtomicU64,
    idle_ack: AtomicU64,
}
pub struct Remote {
    keys: [crate::pitch::KeyWorker; 2],
    actions: Producer<Queued>,
    cancels: Producer<Queued>,
    edges: Producer<Queued>,
    credits: Credits,
    plans: Producer<(Plan, Admission)>,
    retired: Consumer<Retired>,
    results: Consumer<Receipt>,
    updates: Consumer<Snapshot>,
    priority: Arc<Priority>,
    epoch: Epoch,
    sequence: u64,
    outstanding: usize,
    ordinary: usize,
    cancellations: usize,
    loads: usize,
}

#[derive(Default)]
struct Gestures {
    // A held CUE may be shared. A continuous control is taken over by its
    // most recent owner, so another device cannot release a live gesture.
    cue: [u64; ORIGINS],
    nudge: Option<(GestureId, u64)>,
    scratch: Option<(GestureId, u64)>,
}

pub struct Processor {
    engine: Engine,
    epoch: Epoch,
    actions: Consumer<Queued>,
    cancels: Consumer<Queued>,
    edges: Consumer<Queued>,
    plans: Consumer<(Plan, Admission)>,
    retired: Producer<Retired>,
    results: Producer<Receipt>,
    updates: Producer<Snapshot>,
    priority: Arc<Priority>,
    stamps: [Stamp; 3],
    stop: u64,
    preview_stop: u64,
    reference: u64,
    quantize_off: u64,
    cancelled: [u64; 2],
    releases: [[[u64; ORIGINS]; 3]; 2],
    held: [Gestures; 2],
    manual_nudge: [u64; 2],
    manual_tempo: [u64; 2],
    pending: [Option<Queued>; MAX_PENDING],
    tap: Tap,
}
pub fn pair(rate: u32, epoch: Epoch, independent: bool, tap: Tap) -> (Remote, Processor) {
    let (a, b) = RingBuffer::new(CAP);
    let (c, d) = RingBuffer::new(8);
    let (e, f) = RingBuffer::new(8);
    let (g, h) = RingBuffer::new(CAP + CANCEL_CAP + edges::CAPACITY);
    let (i, j) = RingBuffer::new(32);
    let (cancel_tx, cancel_rx) = RingBuffer::new(CANCEL_CAP);
    let (edge_tx, edge_rx) = RingBuffer::new(edges::CAPACITY);
    let priority = Arc::<Priority>::default();
    // A new session is unconfirmed until the first completed callback.
    priority.work.store(1, Release);
    let mut engine = Engine::new(rate, true);
    let keys = crate::pitch::install(&mut engine, rate);
    let _ = engine.apply(0, Action::Independent(independent));
    (
        Remote {
            keys,
            actions: a,
            cancels: cancel_tx,
            edges: edge_tx,
            credits: Credits::new(),
            plans: c,
            retired: f,
            results: h,
            updates: j,
            priority: priority.clone(),
            epoch,
            sequence: 0,
            outstanding: 0,
            ordinary: 0,
            cancellations: 0,
            loads: 0,
        },
        Processor {
            engine,
            epoch,
            actions: b,
            cancels: cancel_rx,
            edges: edge_rx,
            plans: d,
            retired: e,
            results: g,
            updates: i,
            priority,
            stamps: std::array::from_fn(|deck| Stamp {
                deck,
                epoch,
                ..Default::default()
            }),
            stop: 0,
            preview_stop: 0,
            reference: 0,
            quantize_off: 0,
            cancelled: [0; 2],
            releases: [[[0; ORIGINS]; 3]; 2],
            held: Default::default(),
            manual_nudge: [0; 2],
            manual_tempo: [0; 2],
            pending: [None; MAX_PENDING],
            tap,
        },
    )
}
fn gesture(a: Action) -> Option<(usize, bool)> {
    match a {
        Action::Cue(v) => Some((0, !v)),
        Action::Nudge(v) => Some((1, v == 0.)),
        Action::Scratch(v) => Some((2, v == -1.)),
        _ => None,
    }
}
impl Remote {
    fn submitted(&self) {
        self.priority.work.fetch_add(1, Release);
    }

    /// Valid only on the sole control producer. The audio thread may
    /// acknowledge a ticket only after rendering all work visible at entry.
    /// A producer submission immediately makes an older acknowledgement stale.
    pub fn idle(&self) -> bool {
        self.loads == 0
            && self.outstanding == 0
            && self.priority.idle_ack.load(Acquire) == self.priority.work.load(Acquire)
    }

    pub fn invalidate(&self, deck: usize, generation: Generation) {
        if let Some(latest) = self.priority.latest.get(deck) {
            let old = latest.fetch_max(generation.0, Release);
            if deck == 2 && generation.0 > old {
                self.priority.gates.revoke_both();
            }
        }
    }
    pub fn load(&mut self, plan: Plan) -> Result<(), &'static str> {
        self.load_checked(plan, false)
    }
    /// Revalidate the editor's stricter guard even if the deck is behind
    /// a closed fader and the decode completed many blocks after the click.
    pub fn load_checked(&mut self, plan: Plan, stopped: bool) -> Result<(), &'static str> {
        self.offer(
            plan,
            if stopped {
                Admission::Stopped
            } else {
                Admission::Ordinary
            },
        )
    }

    fn offer(&mut self, plan: Plan, admission: Admission) -> Result<(), &'static str> {
        if plan.deck > 2 {
            return Err("Platine inconnue");
        }
        if plan.epoch == self.epoch {
            self.invalidate(plan.deck, plan.generation);
        }
        self.plans
            .push((plan, admission))
            .map_err(|_| "File de chargement saturée")?;
        self.loads += 1;
        self.submitted();
        Ok(())
    }
    pub fn stop(&mut self) {
        self.sequence = self.sequence.saturating_add(1);
        self.priority.stop.store(self.sequence, Release);
        self.priority.gates.revoke_both();
        self.submitted();
    }

    pub fn reference_changed(&mut self) {
        self.sequence = self.sequence.saturating_add(1);
        self.priority.reference.store(self.sequence, Release);
        self.submitted();
    }
    /// Dedicated launches always have a musical boundary. Turning off
    /// optional quantization only revokes the conventional queued commands.
    pub fn quantize_off(&mut self) {
        self.sequence = self.sequence.saturating_add(1);
        self.priority.quantize_off.store(self.sequence, Release);
        self.submitted();
    }
    pub fn send(&mut self, event: Event) -> Result<Sequence, &'static str> {
        self.send_from(event, GestureId::default())
    }
    pub fn send_from(&mut self, event: Event, origin: GestureId) -> Result<Sequence, &'static str> {
        self.send_at(event, origin, None)
    }
    /// Cancel only the launch actually shown on screen. Unlike the legacy
    /// deck-wide command this cannot overtake and cancel a replacement.
    pub fn cancel_launch(&mut self, stamp: Stamp, seq: Sequence) -> Result<Sequence, &'static str> {
        self.submit(
            Event {
                stamp,
                action: Action::CancelLaunch,
                reference: None,
                protect: true,
            },
            GestureId::default(),
            None,
            Some(seq),
        )
    }
    pub(crate) fn send_at(
        &mut self,
        event: Event,
        origin: GestureId,
        estimated_frame: Option<u64>,
    ) -> Result<Sequence, &'static str> {
        self.submit(event, origin, estimated_frame, None)
    }
    fn submit(
        &mut self,
        event: Event,
        origin: GestureId,
        estimated_frame: Option<u64>,
        cancel_target: Option<Sequence>,
    ) -> Result<Sequence, &'static str> {
        let deck = event.stamp.deck;
        if deck > 2 || event.reference.is_some_and(|r| r.deck >= 2) {
            return Err("Platine inconnue");
        }
        if origin.0 as usize >= ORIGINS {
            return Err("Origine inconnue");
        }
        if deck == 2
            && (event.reference.is_some()
                || gesture(event.action).is_some()
                || matches!(
                    event.action,
                    Action::Stop | Action::Sync | Action::Launch { .. } | Action::CancelLaunch
                ))
        {
            return Err("Geste ou quantification indisponible en préparation");
        }
        self.sequence = self.sequence.checked_add(1).ok_or("Séquence épuisée")?;
        let seq = Sequence(self.sequence);
        let edge = Edge::classify(deck, origin, event.action);
        let release = edge.is_some_and(|e| e.end);
        if edge.is_some_and(|e| !self.credits.accepts(e)) {
            return Err("Trop de gestes sans confirmation sur cette commande");
        }
        let cancel = event.action == Action::CancelLaunch;
        if cancel {
            if self.cancellations >= CANCEL_CAP || self.cancels.is_full() {
                return Err("Trop d’annulations en attente");
            }
        } else if release {
            if event.reference.is_some() {
                return Err("Un arrêt ou un relâchement doit être immédiat");
            }
            if event.stamp.epoch != self.epoch
                || (event.action != Action::Stop
                    && event.stamp.generation.0 != self.priority.active[deck].load(Acquire)
                    && event.stamp.generation.0 != self.priority.latest[deck].load(Acquire))
            {
                return Err("Commande d’une autre session ou piste");
            }
        } else if self.ordinary >= CAP || self.actions.is_full() {
            return Err("Trop de commandes en attente");
        }
        if event.action == Action::KeyLock(true) {
            if event.stamp.epoch != self.epoch {
                return Err("Commande d’une autre session ou piste");
            }
            self.keys
                .get_mut(deck)
                .ok_or("Verrou indisponible en préparation")?
                .start()?;
        }
        let queue = if cancel {
            &mut self.cancels
        } else if release {
            &mut self.edges
        } else {
            &mut self.actions
        };
        self.priority.gates.submitted(event);
        queue
            .push(Queued {
                event,
                seq,
                origin,
                requested: {
                    let horizon = self.priority.clock.load(Acquire);
                    estimated_frame.map_or(horizon, |frame| frame.min(horizon))
                },
                admitted: 0,
                boundary: None,
                target_motion: None,
                hot_position: None,
                cancel_target,
            })
            .map_err(|_| {
                self.priority.gates.finished(event);
                "File de commandes pleine"
            })?;
        self.outstanding += 1;
        if let Some(e) = edge {
            self.credits.sent(e);
        }
        self.cancellations += usize::from(cancel);
        self.ordinary += usize::from(!cancel && !release);
        self.submitted();
        Ok(seq)
    }
    /// Adoption occurs at block entry, before the next snapshot is published.
    /// Keep the acknowledgement queued until its generation is visible to the
    /// control thread. A refused plan never produces a matching snapshot.
    pub fn retire_visible(&mut self, snapshot: &Snapshot) -> Option<Retired> {
        let next = self.retired.peek().ok()?;
        let visible = snapshot
            .stamps
            .get(next.deck)
            .unwrap_or(&snapshot.preview_stamp);
        if next.rejected.is_none()
            && (visible.epoch != self.epoch || visible.generation.0 < next.generation.0)
        {
            return None;
        }
        self.retire()
    }
    pub fn retire(&mut self) -> Option<Retired> {
        let r = self.retired.pop().ok()?;
        self.loads -= 1;
        Some(r)
    }
    pub fn receipt(&mut self) -> Option<Receipt> {
        let r = self.results.pop().ok()?;
        self.outstanding -= 1;
        if r.action == Action::CancelLaunch {
            self.cancellations -= 1;
        } else if let Some(e) = Edge::classify(r.deck, r.origin, r.action).filter(|e| e.end) {
            self.credits.received(e);
        } else {
            self.ordinary -= 1;
        }
        Some(r)
    }
    pub fn latest(&mut self) -> Option<Snapshot> {
        let mut last = self.updates.pop().ok()?;
        for _ in 1..32 {
            let Ok(mut next) = self.updates.pop() else {
                break;
            };
            for c in 0..2 {
                next.master[c] = next.master[c].max(last.master[c]);
                next.phones[c] = next.phones[c].max(last.phones[c]);
                for d in 0..2 {
                    next.channels[d][c] = next.channels[d][c].max(last.channels[d][c]);
                }
            }
            last = next;
        }
        Some(last)
    }
}
impl Processor {
    pub(crate) fn frame(&self) -> u64 {
        self.priority.clock.load(Acquire)
    }
    pub fn lose_phones(&mut self) {
        if self.engine.state().independent {
            self.priority.gates.revoke_both();
        }
        let _ = self.engine.apply(0, Action::Independent(false));
    }
    fn adopt(&mut self) {
        // A, B and preview must all be ready before restored controls are
        // admitted on the first callback of the replacement device.
        for _ in 0..3 {
            if self.retired.is_full() {
                break;
            }
            let Ok((plan, admission)) = self.plans.pop() else {
                break;
            };
            let Plan {
                deck,
                epoch,
                generation,
                source,
                replace,
            } = plan;
            let mut rejected = if epoch != self.epoch
                || generation.0 != self.priority.latest[deck].load(Acquire)
                || generation.0 <= self.stamps[deck].generation.0
            {
                Some("Chargement périmé")
            } else if let Admission::Transfer(guard) = admission {
                self.validate_transfer(guard).err()
            } else if matches!(admission, Admission::Stopped)
                && deck < 2
                && (!self.engine.deck_idle(deck)
                    || self
                        .pending
                        .iter()
                        .flatten()
                        .any(|q| q.event.stamp.deck == deck))
            {
                Some("Adoption annulée · la platine a repris")
            } else if self.engine.contributes(deck) && replace != Some(self.stamps[deck].generation)
            {
                Some("Remplacement refusé pendant la diffusion")
            } else if !gv_core::valid_source(&source) {
                Some("Source vide ou invalide")
            } else {
                None
            };
            let old = if rejected.is_some() {
                Some(source)
            } else if let Admission::Transfer(guard) = admission {
                let (old, reason) = self.engine.transfer_if(deck, source, guard.frame, || {
                    self.priority.claim(guard, generation.0)
                });
                rejected = reason;
                old
            } else {
                self.engine.load(deck, source)
            };
            if rejected.is_none() {
                self.stamps[deck] = Stamp {
                    deck,
                    epoch,
                    generation,
                    grid: Revision(1),
                };
                if let Some(held) = self.held.get_mut(deck) {
                    *held = Gestures::default();
                }
                self.priority.active[deck].store(generation.0, Release);
            }
            // Only this producer can consume the retirement slot reserved above.
            let result = self.retired.push(Retired {
                deck,
                generation,
                rejected,
                old,
            });
            debug_assert!(result.is_ok());
        }
    }
    fn finish(&mut self, q: Queued, status: Result<(), &'static str>) {
        let e = q.event;
        self.priority.gates.finished(e);
        let s = self.engine.state();
        let reply = Receipt {
            seq: q.seq,
            deck: e.stamp.deck,
            requested: q.requested,
            admitted: q.admitted,
            frame: s.frame,
            origin: q.origin,
            status,
            action: e.action,
            generation: e.stamp.generation,
            grid: self.stamps[e.stamp.deck].grid,
            state: s.decks.get(e.stamp.deck).copied().unwrap_or(s.preview),
        };
        // Producer admission holds a receipt credit until the controller reads it.
        let result = self.results.push(reply);
        debug_assert!(result.is_ok());
    }
    fn validate(&self, q: Queued) -> Result<(), &'static str> {
        let e = q.event;
        let deck = e.stamp.deck;
        if q.seq.0 < self.stop {
            return Err("Annulé par l’arrêt général");
        }
        // The global stop belongs to a session, regardless of which deck
        // has been replaced between admission and the block boundary.
        if e.action == Action::Stop && e.stamp.epoch == self.epoch {
            return Ok(());
        }
        if deck == 2 && q.seq.0 < self.preview_stop {
            return Err("Préparation arrêtée");
        }
        if e.reference.is_some() && q.seq.0 <= self.reference {
            return Err("Référence modifiée");
        }
        match e.action {
            Action::Launch { .. } | Action::Sync => {
                if deck > 1 || e.reference.is_none_or(|r| r.deck == deck) {
                    return Err("L’autre platine doit être la référence");
                }
            }
            Action::CancelLaunch if deck > 1 || e.reference.is_some() => {
                return Err("Annulation de départ invalide");
            }
            _ if e.reference.is_some() && q.seq.0 <= self.quantize_off => {
                return Err("Quantification désactivée");
            }
            _ => {}
        }
        if e.stamp.epoch != self.epoch || self.stamps[deck].generation != e.stamp.generation {
            return Err("Commande d’une autre session ou piste");
        }
        if matches!(e.action, Action::Independent(true)) && !self.engine.state().independent {
            return Err("Paire casque indisponible pour cette session");
        }
        if let Some((kind, false)) = gesture(e.action)
            && q.seq.0 <= self.releases[deck][kind][q.origin.0 as usize]
        {
            return Err("Geste déjà relâché");
        }
        if (e.reference.is_some()
            || matches!(
                e.action,
                Action::Grid { .. } | Action::Recall { .. } | Action::CancelLaunch
            ))
            && (self.stamps[deck].grid != e.stamp.grid
                || e.reference.is_some_and(|r| r != self.stamps[r.deck]))
        {
            return Err("Grille modifiée, commande annulée");
        }
        if matches!(e.action, Action::Launch { .. }) && q.seq.0 <= self.cancelled[deck] {
            return Err(LAUNCH_CANCELLED);
        }
        if e.protect
            && (matches!(e.action, Action::Seek(_) | Action::Range { .. })
                || matches!(e.action, Action::Scratch(pos) if pos >= 0.))
            && self.engine.contributes(deck)
        {
            return Err("Recherche protégée en diffusion");
        }
        if q.target_motion.is_some() && self.engine.motion(deck) != q.target_motion {
            return Err("Trajectoire de la platine cible modifiée");
        }
        if q.boundary.is_some() {
            if matches!(e.action, Action::Launch { .. }) && self.manual_tempo[deck] > q.seq.0 {
                return Err("Tempo de la platine cible modifié");
            }
            if e.reference.is_some_and(|r| r.deck != deck) && self.manual_nudge[deck] > q.seq.0 {
                return Err("Geste sur la platine cible");
            }
            if let Action::Hot(slot) = e.action
                && self.engine.hot_position(deck, slot) != q.hot_position
            {
                return Err("Repère de la platine cible modifié");
            }
        }
        Ok(())
    }
    fn release(&mut self, deck: usize, kind: usize, origin: GestureId, seq: u64) {
        let index = origin.0 as usize;
        let held = &mut self.held[deck];
        let action = match kind {
            0 => {
                if held.cue[index] == 0 || held.cue[index] >= seq {
                    return;
                }
                held.cue[index] = 0;
                if held.cue != [0; ORIGINS] {
                    return;
                }
                Action::Cue(false)
            }
            1 if held.nudge.is_some_and(|(id, n)| id == origin && n < seq) => {
                held.nudge = None;
                Action::Nudge(0.)
            }
            2 if held.scratch.is_some_and(|(id, n)| id == origin && n < seq) => {
                held.scratch = None;
                Action::Scratch(-1.)
            }
            _ => return,
        };
        let _ = self.engine.apply(deck, action);
    }

    fn execute(&mut self, q: Queued) -> Result<(), &'static str> {
        let i = q.event.stamp.deck;
        self.validate(q)?;
        let action = q.event.action;
        if action == Action::Stop {
            self.stop = q.seq.0;
            self.held = Default::default();
            return self.engine.apply(0, Action::Stop);
        }
        if action == Action::PreviewStop && i == 2 {
            self.preview_stop = q.seq.0;
            return self.engine.apply(2, Action::PreviewStop);
        }
        if action == Action::CancelLaunch {
            if let Some(target) = q.cancel_target {
                let slot = self.pending.iter().position(|p| {
                    p.is_some_and(|p| {
                        p.seq == target
                            && p.event.stamp == q.event.stamp
                            && matches!(p.event.action, Action::Launch { .. })
                            && self.ready(p).is_ok()
                    })
                });
                if let Some(old) = slot.and_then(|k| self.pending[k].take()) {
                    self.finish(old, Err(LAUNCH_CANCELLED));
                    return Ok(());
                }
                return Err(if self.engine.state().decks[i].playing {
                    "La platine joue déjà"
                } else {
                    "Ce départ n’est plus en attente"
                });
            }
            // Sequence order matters even if a newer launch is still in the
            // ordinary queue. No transport command is emitted on cancellation.
            self.cancelled[i] = q.seq.0;
            return Ok(());
        }
        if let Some((kind, true)) = gesture(action) {
            self.release(i, kind, q.origin, q.seq.0);
            return Ok(());
        }
        let grid_change = match action {
            Action::Grid { bpm, first } | Action::Recall { bpm, first, .. } if i < 2 => {
                let d = self.engine.state().decks[i];
                d.first != first || d.bpm != (bpm * 1000.).round() / 1000.
            }
            _ => false,
        };
        if matches!(action, Action::Launch { .. }) {
            self.engine
                .launch_at(i, q.boundary.ok_or("Frontière de départ absente")?)?;
        } else {
            self.engine.apply(i, action)?;
        }
        if grid_change {
            self.stamps[i].grid.0 = self.stamps[i].grid.0.saturating_add(1);
        }
        if let Some(held) = self.held.get_mut(i) {
            if !self.engine.cue_held(i) {
                held.cue = [0; ORIGINS];
            } else if action == Action::Cue(true) {
                held.cue[q.origin.0 as usize] = q.seq.0;
            }
            match action {
                Action::Speed(_)
                | Action::Tempo
                | Action::Phase
                | Action::Sync
                | Action::Lock(_) => {
                    self.manual_tempo[i] = q.seq.0;
                }
                Action::Nudge(_) => {
                    // Continuous changes on the reference retime a beat.
                    // Touching its follower instead takes it over manually.
                    held.nudge = Some((q.origin, q.seq.0));
                    self.manual_nudge[i] = q.seq.0;
                }
                Action::Scratch(_) => held.scratch = Some((q.origin, q.seq.0)),
                Action::Play(_) | Action::Seek(_) | Action::Hot(_) | Action::Jump(_) => {
                    held.scratch = None;
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn apply(&mut self, q: Queued) {
        let result = self.execute(q);
        self.finish(q, result);
    }
    fn enqueue(&mut self, mut q: Queued) {
        q.admitted = self.engine.state().frame;
        if let Err(e) = self.validate(q) {
            self.finish(q, Err(e));
            return;
        }
        let Some(reference) = q.event.reference else {
            self.apply(q);
            return;
        };
        let launch = matches!(q.event.action, Action::Launch { .. });
        if q.event.action == Action::Sync
            || !launch && !self.engine.state().decks[reference.deck].playing
        {
            self.apply(q);
            return;
        }
        let motion = self.engine.motion(q.event.stamp.deck);
        if launch {
            if self.pending.iter().flatten().any(|p| {
                p.event.stamp.deck == q.event.stamp.deck
                    && matches!(p.event.action, Action::Launch { .. })
                    && self.ready(*p).is_ok()
            }) {
                self.finish(q, Err("Un départ est déjà prévu sur cette platine"));
                return;
            }
        } else if let Some(slot) = self.pending.iter().position(|p| {
            p.is_some_and(|p| {
                p.target_motion == motion
                    && p.origin == q.origin
                    && p.event.stamp == q.event.stamp
                    && p.event.reference == q.event.reference
                    && p.event.action == q.event.action
                    && self.ready(p).is_ok()
            })
        }) {
            if let Some(old) = self.pending[slot].take() {
                self.finish(old, Err("Demande quantifiée annulée"));
            }
            self.finish(q, Err("Demande quantifiée annulée"));
            return;
        }
        let boundary = match q.event.action {
            Action::Launch { bar } => self.engine.next_launch(q.event.stamp.deck, bar),
            _ => self.engine.next_boundary(reference.deck),
        };
        let target = match boundary {
            Ok(boundary) => boundary,
            Err(error) => {
                self.finish(q, Err(error));
                return;
            }
        };
        q.boundary = Some(target);
        q.target_motion = motion;
        if let Action::Hot(slot) = q.event.action {
            q.hot_position = self.engine.hot_position(q.event.stamp.deck, slot);
            if q.hot_position.is_none() {
                self.finish(q, Err("Repère vide"));
                return;
            }
        }
        if !launch && self.engine.due(reference.deck, target) == Ok(true) {
            self.apply(q);
        } else if let Some(slot) = self.pending.iter_mut().find(|p| p.is_none()) {
            *slot = Some(q);
        } else {
            self.finish(q, Err("Trop de commandes quantifiées"));
        }
    }
    fn priority(&mut self) {
        let stop = self.priority.stop.load(Acquire);
        if stop > self.stop {
            self.stop = stop;
            self.held = Default::default();
            let _ = self.engine.apply(0, Action::Stop);
        }
        self.reference = self.priority.reference.load(Acquire);
        self.quantize_off = self.priority.quantize_off.load(Acquire);
    }

    /// Peek without consuming. Mark obsolete begins even beyond this block's
    /// ordinary budget. A stale release from another generation cannot mark
    /// a gesture on the newly adopted deck.
    fn barriers(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        let Ok(batch) = self.edges.read_chunk(count) else {
            return;
        };
        let (first, last) = batch.as_slices();
        for q in first.iter().chain(last) {
            let e = q.event;
            let i = e.stamp.deck;
            if e.action == Action::Stop {
                self.stop = self.stop.max(q.seq.0);
            } else if e.stamp.generation == self.stamps[i].generation {
                if e.action == Action::PreviewStop {
                    self.preview_stop = self.preview_stop.max(q.seq.0);
                } else if let Some((kind, true)) = gesture(e.action) {
                    self.releases[i][kind][usize::from(q.origin.0)] = q.seq.0;
                }
            }
        }
    }

    /// Preserve chronology within the admitted prefix. In particular, if
    /// a second owner grabs an already held CUE before the first releases
    /// it, there must be no intermediate return to the cue point.
    fn admit_controls(&mut self, mut ordinary: usize, cancels: usize, edges: usize) {
        self.barriers(edges);
        for _ in 0..cancels {
            let Ok(q) = self.cancels.pop() else { break };
            self.enqueue(q);
        }
        for _ in 0..edges {
            let Ok(edge) = self.edges.pop() else { break };
            while ordinary > 0 && self.actions.peek().is_ok_and(|q| q.seq.0 < edge.seq.0) {
                let Ok(q) = self.actions.pop() else { break };
                ordinary -= 1;
                self.enqueue(q);
            }
            self.enqueue(edge);
        }
        for _ in 0..ordinary {
            let Ok(q) = self.actions.pop() else { break };
            self.enqueue(q);
        }
    }

    fn ready(&self, q: Queued) -> Result<bool, &'static str> {
        self.validate(q)?;
        match (q.event.reference, q.boundary) {
            (Some(reference), Some(target)) => self.engine.due(reference.deck, target),
            _ => Err("Frontière de commande absente"),
        }
    }

    /// Resolve invalid and due events in sequence order. After every
    /// application reference motion and stamps must be checked afresh.
    fn resolve(&mut self) -> [Option<Boundary>; 2] {
        loop {
            let mut next: Option<(usize, Queued, Result<bool, &'static str>)> = None;
            let mut targets: [Option<Boundary>; 2] = [None; 2];
            for (i, pending) in self.pending.iter().enumerate() {
                let Some(q) = *pending else { continue };
                let status = self.ready(q);
                if status == Ok(false) {
                    // A queued bar must never hide an earlier beat, even
                    // across a loop wrap or a variable-tempo segment.
                    if let (Some(r), Some(boundary)) = (q.event.reference, q.boundary) {
                        targets[r.deck] =
                            Some(targets[r.deck].map_or(boundary, |b| b.earlier(boundary)));
                    }
                } else if next.is_none_or(|(_, old, _)| old.seq.0 > q.seq.0) {
                    next = Some((i, q, status));
                }
            }
            let Some((i, q, status)) = next else {
                return targets;
            };
            self.pending[i] = None;
            if let Err(e) = status {
                self.finish(q, Err(e));
            } else {
                self.apply(q);
            }
        }
    }

    pub fn process(&mut self, output: &mut [Frame]) {
        let work = self.priority.work.load(Acquire);
        // Sample ordinary work before the priority queues, then the global
        // stop. A fresh press cannot overtake the stop that precedes it.
        let ordinary = self.actions.slots().min(BUDGET);
        let cancels = self.cancels.slots();
        let edges = self.edges.slots();
        self.priority();
        self.adopt();
        // A gesture admitted exactly on a pending beat can still prevent it
        // from firing. Resolve only after admitting this quantum's controls.
        self.admit_controls(ordinary, cancels, edges);
        let mut offset = 0;
        let mut peaks = [[0f32; 2]; 2];
        while offset < output.len() {
            let targets = self.resolve();
            offset += self.engine.process_until(&mut output[offset..], targets);
            if offset < output.len() {
                for (peak, d) in peaks.iter_mut().zip(self.engine.state().decks) {
                    *peak = std::array::from_fn(|i| peak[i].max(d.peak[i]));
                }
            }
        }
        self.tap.submit(output);
        let mut state = self.engine.state();
        for (d, peak) in state.decks.iter_mut().zip(peaks) {
            d.peak = std::array::from_fn(|i| peak[i].max(d.peak[i]));
        }
        self.priority.clock.store(state.frame, Release);
        if self.engine.idle()
            && self.pending.iter().all(Option::is_none)
            && self.plans.is_empty()
            && self.actions.is_empty()
            && self.cancels.is_empty()
            && self.edges.is_empty()
        {
            self.priority.idle_ack.store(work, Release);
        }
        if !self.updates.is_full() {
            let mut s = Snapshot {
                state,
                stamps: [self.stamps[0], self.stamps[1]],
                preview_stamp: self.stamps[2],
                held: std::array::from_fn(|i| self.engine.cue_held(i)),
                live: std::array::from_fn(|i| self.engine.contributes(i)),
                channels: state.decks.map(|d| d.peak),
                quantum: output.len(),
                transfer: self.transfer_state(),
                ..Default::default()
            };
            for (slot, q) in self.pending.iter().flatten().enumerate() {
                if let (Some(reference), Some(boundary)) = (q.event.reference, q.boundary) {
                    let deck = q.event.stamp.deck;
                    let target = self.engine.estimate(reference.deck, boundary);
                    s.waiting[slot] = Some(Pending {
                        seq: q.seq,
                        deck,
                        reference: reference.deck,
                        action: q.event.action,
                        origin: q.origin,
                        requested: q.requested,
                        admitted: q.admitted,
                        target,
                        reference_frame: boundary.source_frame(),
                    });
                    if let Some(frame) = target {
                        s.pending[deck] = Some(s.pending[deck].unwrap_or(u64::MAX).min(frame));
                    }
                }
            }
            for f in output.iter() {
                for c in 0..2 {
                    s.master[c] = s.master[c].max(f.master[c].abs());
                    s.phones[c] = s.phones[c].max(f.phones[c].abs());
                }
            }
            let _ = self.updates.push(s);
        }
    }
}
