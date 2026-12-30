//! Separate bounded transport for end gestures. Even if a broken controller
//! floods one button, each other origin retains one release and receipt.
//! Accounting lives exclusively on the control producer.
use super::{Action, GestureId, ORIGINS, gesture};

const PREVIEW: usize = 2 * 3 * ORIGINS;
const STOP: usize = PREVIEW + 1;
const LANES: usize = STOP + 1;
const BURST: usize = 16;
pub(super) const CAPACITY: usize = LANES + BURST;

#[derive(Clone, Copy)]
pub(super) struct Edge {
    lane: usize,
    pub end: bool,
}

impl Edge {
    pub fn classify(deck: usize, origin: GestureId, action: Action) -> Option<Self> {
        let (lane, end) = match action {
            Action::Stop => (STOP, true),
            Action::PreviewStop if deck == 2 => (PREVIEW, true),
            Action::Play(true) | Action::Hot(_) if deck == 2 => (PREVIEW, false),
            _ if deck < 2 => {
                let (kind, end) = gesture(action)?;
                ((deck * 3 + kind) * ORIGINS + usize::from(origin.0), end)
            }
            _ => return None,
        };
        Some(Self { lane, end })
    }
}

/// A new press after an unacknowledged release must reserve another release
/// before it can enter the ordinary ring. Repeated movement holds one credit.
pub(super) struct Credits {
    pending: [usize; LANES],
    reserved: [bool; LANES],
}

impl Credits {
    pub fn new() -> Self {
        Self {
            pending: [0; LANES],
            reserved: [false; LANES],
        }
    }

    pub fn accepts(&self, edge: Edge) -> bool {
        self.reserved[edge.lane]
            || self.pending[edge.lane] == 0
            || self
                .pending
                .iter()
                .zip(self.reserved)
                .map(|(&n, reserved)| (n + usize::from(reserved)).saturating_sub(1))
                .sum::<usize>()
                < BURST
    }

    pub fn sent(&mut self, edge: Edge) {
        self.reserved[edge.lane] = !edge.end;
        self.pending[edge.lane] += usize::from(edge.end);
    }

    pub fn received(&mut self, edge: Edge) {
        self.pending[edge.lane] -= 1;
    }
}
