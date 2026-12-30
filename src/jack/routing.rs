//! All transitions compare the same revision, including the completion of a
//! tone racing a cancellation. A fresh client binds a fresh revision to its
//! immutable profile and ordered destination names.
use super::{ARMED, COMPLETE, LISTEN, LOOPBACK, SILENT, TEST};
use anyhow::{Result, bail, ensure};
use std::sync::atomic::{
    AtomicU64,
    Ordering::{AcqRel, Acquire},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RoutingRevision(u64);
impl RoutingRevision {
    pub fn mode(self) -> u8 {
        self.0 as u8
    }
    pub fn armed(self) -> bool {
        matches!(self.mode(), ARMED | LISTEN)
    }
    pub fn emitted(self) -> u8 {
        (self.0 >> 8) as u8 & 15
    }
    pub fn heard(self) -> u8 {
        (self.0 >> 12) as u8 & 15
    }
    pub fn dirty(self) -> u8 {
        (self.0 >> 16) as u8
    }
    pub fn revision(self) -> u64 {
        self.0 >> 24
    }
    fn update(self, mode: u8, emitted: u8, heard: u8, dirty: u8) -> Self {
        Self(
            ((self.revision() + 1) << 24)
                | u64::from(mode)
                | (u64::from(emitted) << 8)
                | (u64::from(heard) << 12)
                | (u64::from(dirty) << 16),
        )
    }
}
#[derive(Default)]
pub(super) struct Routing(AtomicU64);
impl Routing {
    pub fn get(&self) -> RoutingRevision {
        RoutingRevision(self.0.load(Acquire))
    }
    fn replace(&self, from: RoutingRevision, to: RoutingRevision) -> bool {
        self.0
            .compare_exchange(from.0, to.0, AcqRel, Acquire)
            .is_ok()
    }
    // Called on the JACK notification thread or on the control thread.
    pub fn invalidate(&self, mask: u8) {
        let _ = self.0.try_update(AcqRel, Acquire, |v| {
            let from = RoutingRevision(v);
            let mode = if from.armed() { from.mode() } else { SILENT };
            Some(from.update(mode, 0, 0, from.dirty() | mask).0)
        });
    }
    pub fn acknowledge(&self, from: RoutingRevision) -> bool {
        from.dirty() == 0 || self.replace(from, from.update(from.mode(), 0, 0, 0))
    }
    pub fn cancel(&self) {
        let _ = self.0.try_update(AcqRel, Acquire, |v| {
            let from = RoutingRevision(v);
            (!from.armed()).then(|| from.update(SILENT, 0, 0, from.dirty()).0)
        });
    }
    pub fn begin(&self, mode: u8, channels: usize) -> Result<()> {
        let from = self.get();
        ensure!(
            from.mode() == SILENT && from.dirty() == 0,
            "Test en cours ou routage modifié"
        );
        let (emitted, heard) = match mode {
            ARMED => {
                let all = (1 << channels) - 1;
                ensure!(
                    from.heard() == all && from.emitted() == all,
                    "Confirmez chaque canal entendu"
                );
                (all, all)
            }
            // Explicit listening is a different state. It cannot grant an
            // approval, nor can a multichannel client enter it.
            LISTEN if channels == 2 => (from.emitted(), from.heard()),
            LOOPBACK if channels == 4 => (0, 0),
            m if (TEST..TEST + channels as u8).contains(&m) => {
                let mask = !(1 << (m - TEST));
                (from.emitted() & mask, from.heard() & mask)
            }
            _ => bail!("Canal invalide"),
        };
        ensure!(
            self.replace(from, from.update(mode, emitted, heard, 0)),
            "Le routage vient de changer"
        );
        Ok(())
    }
    pub fn hear(&self, n: usize, channels: usize) -> Result<()> {
        let from = self.get();
        ensure!(
            n < channels
                && from.mode() == SILENT
                && from.dirty() == 0
                && from.emitted() & (1 << n) != 0,
            "Attendez la fin du test de ce canal"
        );
        ensure!(
            self.replace(
                from,
                from.update(SILENT, from.emitted(), from.heard() | (1 << n), 0)
            ),
            "Test devenu périmé"
        );
        Ok(())
    }
    // A single CAS in the audio callback. A concurrent invalidation always wins.
    pub fn finish(&self, from: RoutingRevision) {
        let next = if from.mode() == LOOPBACK {
            from.update(COMPLETE, 0, 0, 0)
        } else {
            from.update(
                SILENT,
                from.emitted() | (1 << (from.mode() - TEST)),
                from.heard(),
                0,
            )
        };
        self.replace(from, next);
    }
    pub fn collect(&self, from: RoutingRevision) -> bool {
        from.mode() == COMPLETE && self.replace(from, from.update(SILENT, 0, 0, 0))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_and_ack_cannot_revalidate_after_repatch_or_stop() -> Result<()> {
        let r = Routing::default();
        r.begin(TEST, 4)?;
        let previous = r.get();
        r.cancel();
        for n in 0..4 {
            r.begin(TEST + n, 4)?;
            r.finish(previous);
            assert!(r.hear(n as usize, 4).is_err());
            r.finish(r.get());
            assert!(r.begin(ARMED, 4).is_err());
            r.hear(n as usize, 4)?;
        }
        let tested = r.get();
        assert_eq!(tested.heard(), 15);
        r.invalidate(1);
        let change = r.get();
        r.invalidate(1);
        assert!(!r.acknowledge(change));
        assert!(r.acknowledge(r.get()));
        assert!(r.begin(ARMED, 4).is_err());
        assert_eq!(r.get().emitted(), 0);
        Ok(())
    }
}
