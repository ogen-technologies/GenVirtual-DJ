//! Control-thread supervision. A graph change resets the stability window.
//! Only the callback counter and the graph generation cross the RT boundary.
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(12);
const CYCLES: u64 = 3;
const STALL: Duration = Duration::from_secs(2);
const SETUP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
pub(super) struct Watch {
    last: Instant,
    calls: u64,
    waiting: Option<Instant>,
    candidate: Option<(u64, u64, Instant)>,
    confirmed: Option<u64>,
}

impl Watch {
    pub fn new(now: Instant, calls: u64) -> Self {
        Self {
            last: now,
            calls,
            waiting: Some(now),
            candidate: None,
            confirmed: None,
        }
    }

    pub fn ready(self, generation: u64) -> bool {
        self.confirmed == Some(generation)
    }

    pub fn tick(&mut self, now: Instant, calls: u64) -> Result<(), &'static str> {
        if self.calls != calls {
            self.last = now;
            self.calls = calls;
        } else if now.duration_since(self.last) >= STALL {
            return Err(
                "Aucun cycle audio depuis deux secondes. Vérifiez le serveur et les périphériques",
            );
        }
        Ok(())
    }

    // The setup deadline is absolute. Once live, the route policy rejects a
    // repatched master immediately. Churn on the isolated headphones alone
    // must not eventually cut a valid master. The cycle watchdog stays active.
    pub fn observe(
        &mut self,
        now: Instant,
        generation: u64,
        exact: bool,
        live: bool,
    ) -> Result<(), &'static str> {
        if exact && self.ready(generation) {
            return Ok(());
        }
        self.confirmed = None;
        let start = *self.waiting.get_or_insert(now);
        if !live && now.duration_since(start) >= SETUP {
            return Err("Connexions audio instables ou incorrectes. Vérifiez les destinations");
        }
        match self.candidate {
            _ if !exact => self.candidate = None,
            Some((g, calls, since)) if g == generation => {
                if self.calls.wrapping_sub(calls) >= CYCLES && now.duration_since(since) >= QUIET {
                    self.confirmed = Some(generation);
                    self.waiting = None;
                    self.candidate = None;
                }
            }
            _ => self.candidate = Some((generation, self.calls, now)),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmations_need_exact_ports_and_real_cycles_after_last_change() {
        let t = Instant::now();
        let mut w = Watch::new(t, 10);
        let at = |ms| t + Duration::from_millis(ms);
        w.observe(t, 0, true, false).unwrap();
        w.tick(at(20), 12).unwrap();
        w.observe(at(20), 0, true, false).unwrap();
        assert!(!w.ready(0));
        w.tick(at(21), 13).unwrap();
        w.observe(at(21), 1, true, false).unwrap();
        assert!(!w.ready(1));
        w.tick(at(40), 20).unwrap();
        w.observe(at(40), 1, false, false).unwrap();
        w.observe(at(41), 1, true, false).unwrap();
        w.tick(at(50), 24).unwrap();
        w.observe(at(50), 1, true, false).unwrap();
        assert!(!w.ready(1));
        w.observe(at(54), 1, true, false).unwrap();
        assert!(w.ready(1));
        assert!(!w.ready(2));
        assert!(w.tick(at(2050), 24).is_err());
    }
    #[test]
    fn no_callback_and_perpetual_repatch_have_separate_deadlines() {
        let t = Instant::now();
        let mut w = Watch::new(t, 0);
        assert!(w.tick(t + STALL, 0).is_err());
        let mut w = Watch::new(t, 0);
        for i in 0..5 {
            let at = t + Duration::from_secs(i);
            w.tick(at, i * 300).unwrap();
            w.observe(at, i, true, false).unwrap();
            assert!(!w.ready(i));
        }
        assert!(w.observe(t + SETUP, 6, true, false).is_err());
    }

    #[test]
    fn live_master_survives_headphone_churn_but_not_callback_loss() {
        let t = Instant::now();
        let mut w = Watch::new(t, 0);
        for i in 0..8 {
            let at = t + Duration::from_secs(i);
            w.tick(at, i * 300).unwrap();
            w.observe(at, i, true, true).unwrap();
        }
        assert!(w.tick(t + Duration::from_secs(7) + STALL, 2100).is_err());
    }
}
