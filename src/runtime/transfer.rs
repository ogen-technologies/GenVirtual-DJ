//! An editor ticket binds the displayed source frame to a particular pair
//! of readers. Media identity and immutable preparation versions stay with
//! the controller. No references to a decoder are kept in the ticket itself.
use super::{Action, Event, Plan, Priority, Processor, Remote, Snapshot, Stamp};
use std::sync::atomic::{
    AtomicU64,
    Ordering::{AcqRel, Acquire},
};

#[derive(Clone, Copy, Debug, Default)]
pub struct TransferState {
    len: usize,
    motion: [u64; 2],
    revisions: [u64; 2],
    blocked: [Option<&'static str>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransferGuard {
    pub deck: usize,
    pub frame: f64,
    pub target: Stamp,
    pub preview: Stamp,
    motion: u64,
    revision: u64,
}

const CHANGED: &str = "Transfert annulé · la préparation ou la platine a changé";
const BUSY: &str = "Action en attente sur la platine cible ou sa référence";
const REVOKED: &str = "Transfert révoqué · vérifiez la version et le point choisi";

impl TransferGuard {
    pub fn new(snapshot: &Snapshot, deck: usize, frame: f64) -> Result<Self, &'static str> {
        let target = *snapshot.stamps.get(deck).ok_or("Platine cible inconnue")?;
        let preview = snapshot.preview_stamp;
        if preview.generation.0 == 0 || preview.epoch != target.epoch {
            return Err("Chargez un titre en préparation");
        }
        let status = &snapshot.transfer;
        if !(0.0..status.len as f64).contains(&frame) {
            return Err("Point de préparation hors du titre");
        }
        if let Some(reason) = status.blocked[deck] {
            return Err(reason);
        }
        if snapshot
            .waiting
            .iter()
            .flatten()
            .any(|q| q.deck == deck || q.reference == deck)
            || status.revisions[deck] & PENDING != 0
        {
            return Err(BUSY);
        }
        Ok(Self {
            deck,
            frame,
            target,
            preview,
            motion: status.motion[deck],
            revision: status.revisions[deck],
        })
    }

    /// The displayed point is fixed. Free travel of the preview transport
    /// does not change it, but a new seek or a new saved version revokes it.
    pub fn validate(&self, snapshot: &Snapshot) -> Result<(), &'static str> {
        let current = Self::new(snapshot, self.deck, self.frame)?;
        if *self == current {
            Ok(())
        } else {
            Err(CHANGED)
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Admission {
    Ordinary,
    Stopped,
    Transfer(TransferGuard),
}

// Low bits count accepted actions still awaiting a terminal decision. High
// bits invalidate stale views even if the deck moved out and back while the
// decoder was running. One CAS tests both at the actual exchange boundary.
const REVISION: u64 = 1 << 10;
const PENDING: u64 = REVISION - 1;
const _: () = assert!(super::CAP + super::CANCEL_CAP + super::edges::CAPACITY < REVISION as usize);

#[derive(Default)]
pub(super) struct Gates([AtomicU64; 2]);

fn affected(e: Event) -> [bool; 2] {
    use Action::*;
    if e.stamp.deck == 2 {
        return [!matches!(e.action, Gain(_)); 2];
    }
    if matches!(
        e.action,
        Stop | Independent(_) | Lock(_) | Sync | Phase | Tempo | Launch { .. }
    ) {
        return [true; 2];
    }
    std::array::from_fn(|i| e.stamp.deck == i || e.reference.is_some_and(|s| s.deck == i))
}

impl Gates {
    pub fn revoke(&self, deck: usize) {
        if let Some(gate) = self.0.get(deck) {
            gate.fetch_add(REVISION, AcqRel);
        }
    }

    pub fn revoke_both(&self) {
        self.revoke(0);
        self.revoke(1);
    }

    pub fn submitted(&self, event: Event) {
        use Action::*;
        // A mixer adjustment already applied to the old deck survives the
        // swap. If still queued it must not be stranded on the old stamp.
        let mixer = matches!(
            event.action,
            Gain(_)
                | Fader(_)
                | Pfl(_)
                | TogglePfl
                | Eq(..)
                | Filter(_)
                | Fx(..)
                | SelectFx(_)
                | Wet(_)
                | Curve(_)
                | CutIn(_)
                | Cross(_)
                | Headphones(_)
                | Master(_)
                | Blend(_)
        );
        let increment = if mixer { 1 } else { REVISION + 1 };
        for (gate, hit) in self.0.iter().zip(affected(event)) {
            if hit {
                gate.fetch_add(increment, AcqRel);
            }
        }
    }

    pub fn finished(&self, event: Event) {
        for (gate, hit) in self.0.iter().zip(affected(event)) {
            if hit {
                gate.fetch_sub(1, AcqRel);
            }
        }
    }
}

impl Priority {
    pub(super) fn claim(&self, guard: TransferGuard, generation: u64) -> Result<(), &'static str> {
        let deck = guard.deck;
        self.gates.0[deck]
            .compare_exchange(
                guard.revision,
                guard.revision.wrapping_add(REVISION),
                AcqRel,
                Acquire,
            )
            .map_err(|actual| if actual & PENDING != 0 { BUSY } else { REVOKED })?;
        // A newer target load has its own generation barrier. Read it after
        // the CAS to cover a ticket superseded while checking the PCM edges.
        if self.latest[deck].load(Acquire) != generation {
            return Err("Chargement périmé");
        }
        Ok(())
    }
}

impl Remote {
    pub fn transfer(&mut self, plan: Plan, guard: TransferGuard) -> Result<(), &'static str> {
        if plan.deck >= 2
            || plan.deck != guard.deck
            || guard.target.deck != plan.deck
            || guard.preview.deck != 2
            || plan.epoch != self.epoch
            || guard.target.epoch != self.epoch
            || guard.preview.epoch != self.epoch
            || plan.generation.0 <= guard.target.generation.0
            || plan.replace.is_some()
        {
            return Err("Session ou cible de transfert invalide");
        }
        self.offer(plan, Admission::Transfer(guard))
    }

    /// Revoke a displayed or queued request on a set/version/routing change.
    /// No waiting for a worker or for a free slot in the ordinary queue.
    pub fn revoke_transfer(&self, deck: usize) {
        self.priority.gates.revoke(deck);
    }
}

impl Processor {
    pub(super) fn transfer_state(&self) -> TransferState {
        TransferState {
            len: self.engine.preview_len(),
            motion: std::array::from_fn(|i| self.engine.motion(i).unwrap_or_default()),
            revisions: self
                .priority
                .gates
                .0
                .each_ref()
                .map(|gate| gate.load(Acquire)),
            blocked: std::array::from_fn(|i| self.engine.transfer_blocker(i)),
        }
    }

    pub(super) fn validate_transfer(&self, guard: TransferGuard) -> Result<(), &'static str> {
        let deck = guard.deck;
        if self.stamps[deck] != guard.target
            || self.stamps[2] != guard.preview
            || self.engine.motion(deck) != Some(guard.motion)
        {
            return Err(CHANGED);
        }
        if self.pending.iter().flatten().any(|p| {
            p.event.stamp.deck == deck || p.event.reference.is_some_and(|s| s.deck == deck)
        }) {
            return Err(BUSY);
        }
        Ok(())
    }
}
