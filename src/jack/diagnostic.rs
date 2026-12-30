//! Measurements are prepared on the control thread. JACK only publishes
//! atomic samples into preallocated memory. Inputs are never monitored.
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

// Single-writer sequence counter. A racing control read falls back to the
// last rendered boundary, never to an unrelated epoch or a partially read pair.
#[derive(Default)]
pub(super) struct Cycle {
    seq: AtomicU64,
    jack: AtomicU32,
    engine: AtomicU64,
}
impl Cycle {
    pub fn publish(&self, jack: u32, engine: u64) {
        use std::sync::atomic::Ordering::SeqCst;
        self.seq.fetch_add(1, SeqCst);
        self.jack.store(jack, SeqCst);
        self.engine.store(engine, SeqCst);
        self.seq.fetch_add(1, SeqCst);
    }
    pub fn convert(&self, now: u32) -> Option<u64> {
        use std::sync::atomic::Ordering::SeqCst;
        let before = self.seq.load(SeqCst);
        let delta = now.wrapping_sub(self.jack.load(SeqCst));
        let base = self.engine.load(SeqCst);
        if before == 0
            || before & 1 != 0
            || before != self.seq.load(SeqCst)
            || delta > super::MAX_QUANTUM as u32 * 2
        {
            return None;
        }
        base.checked_add(u64::from(delta))
    }
}
const RECENT: usize = 8192;
const REPEATS: usize = 5;
// A shifted copy of another bus must not fall outside our observation
// window. Measure the strongest 20 ms of the entire 250 ms slot.
fn max_rms(samples: &[f64], width: usize) -> f64 {
    let mut sum = 0.;
    let mut max = 0.0_f64;
    for (i, &v) in samples.iter().enumerate() {
        sum += v * v;
        if i >= width {
            sum -= samples[i - width] * samples[i - width];
        }
        max = max.max(sum);
    }
    (max / width as f64).sqrt()
}
pub(super) struct Timing {
    count: AtomicU64,
    over: AtomicU64,
    worst_ns: AtomicU64,
    bins: Box<[AtomicU64]>,
    recent: Box<[AtomicU64]>,
}

/// Values copied into JACK, indexed in physical selection order. A nonzero
/// sample is evidence of a write, never proof that the hardware played it.
#[derive(Default)]
pub(super) struct Output {
    blocks: AtomicU64,
    frames: AtomicU64,
    nonzero: [AtomicU64; 4],
    maximum: [AtomicU32; 4],
    last: [AtomicU32; 4],
}

impl Output {
    pub fn publish(&self, n: usize, peaks: [f32; 4]) {
        self.blocks.fetch_add(1, Relaxed);
        self.frames.fetch_add(n as u64, Relaxed);
        for (i, p) in peaks.into_iter().enumerate() {
            let bits = p.to_bits();
            self.last[i].store(bits, Relaxed);
            if p > 0. {
                self.nonzero[i].fetch_add(1, Relaxed);
                // One writer, finite nonnegative levels have ordered bit patterns.
                if bits > self.maximum[i].load(Relaxed) {
                    self.maximum[i].store(bits, Relaxed);
                }
            }
        }
    }

    pub fn report(&self, channels: usize) -> Value {
        let peaks = |a: &[AtomicU32; 4]| a.each_ref().map(|p| f32::from_bits(p.load(Relaxed)));
        json!({"blocks": self.blocks.load(Relaxed),"frames":self.frames.load(Relaxed),
               "nonzeroBlocks":&self.nonzero.each_ref().map(|n|n.load(Relaxed))[..channels],
               "peak":&peaks(&self.maximum)[..channels], "lastPeak":&peaks(&self.last)[..channels]})
    }
}
impl Timing {
    pub fn new() -> Self {
        Self {
            count: 0.into(),
            over: 0.into(),
            worst_ns: 0.into(),
            bins: (0..=1001).map(|_| AtomicU64::default()).collect(),
            recent: (0..RECENT).map(|_| AtomicU64::default()).collect(),
        }
    }
    pub fn push(&self, ns: u64, rate: u32, frames: usize) -> u64 {
        // Hundredths of the percentage of the current quantum.
        let pct = (u128::from(ns) * u128::from(rate) / (frames as u128 * 100_000)) as u64;
        let i = self.count.fetch_add(1, Relaxed) as usize % RECENT;
        self.recent[i].store(ns, Relaxed);
        self.worst_ns.fetch_max(ns, Relaxed);
        self.bins[(pct.div_ceil(10) as usize).min(1001)].fetch_add(1, Relaxed);
        if u128::from(ns) * u128::from(rate) > frames as u128 * 1_000_000_000 {
            self.over.fetch_add(1, Relaxed);
        }
        pct
    }
    pub fn report(&self) -> Value {
        let bins: Vec<_> = self.bins.iter().map(|b| b.load(Relaxed)).collect();
        let count = bins.iter().sum::<u64>();
        let percentile = |p: u64| {
            let mut n = 0;
            let index = bins.iter().position(|v| {
                n += v;
                n >= (count * p).div_ceil(1000)
            })?;
            (count > 0 && index < 1001).then_some(index as f64 / 10.)
        };
        let cursor = self.count.load(Relaxed) as usize;
        let recent: Vec<_> = (cursor.saturating_sub(RECENT)..cursor)
            .map(|i| self.recent[i % RECENT].load(Relaxed))
            .collect();
        json!({"blocks":count,"overBudget":self.over.load(Relaxed),"maxNs":self.worst_ns.load(Relaxed),
              "p50BudgetPct":percentile(500),"p95BudgetPct":percentile(950),"p99BudgetPct":percentile(990),
              "p999BudgetPct":percentile(999),"recentNs":recent})
    }
}

// Quiet baseline followed by four separated bursts, one per output. A
// detection is an electrical round trip, including the capture path.
pub(super) struct Probe {
    rate: usize,
    slot: usize,
    samples: Box<[[AtomicU32; 2]]>,
    burst: Box<[f32]>,
}
impl Probe {
    pub fn new(rate: u32) -> Self {
        let rate = rate as usize;
        let slot = rate / 4;
        let burst = (0..rate / 20)
            .map(|i| {
                let edge = (i.min(rate / 20 - i) as f32 / (rate as f32 * 0.002)).min(1.);
                let phase = std::f32::consts::TAU * 997. * i as f32 / rate as f32;
                0.01 * edge * phase.sin()
            })
            .collect();
        Self {
            rate,
            slot,
            burst,
            samples: (0..(1 + 4 * REPEATS) * slot)
                .map(|_| Default::default())
                .collect(),
        }
    }
    pub fn len(&self) -> usize {
        self.samples.len()
    }
    pub fn step(&self, i: usize, inputs: [f32; 2]) -> (usize, f32) {
        for (to, sample) in self.samples[i].iter().zip(inputs) {
            to.store(sample.to_bits(), Relaxed);
        }
        if i < self.slot {
            return (0, 0.);
        }
        (
            (i / self.slot - 1) % 4,
            self.burst.get(i % self.slot).copied().unwrap_or_default(),
        )
    }
    pub fn analyze(&self, pair: usize) -> Value {
        let mut valid = true;
        let mut passed = true;
        let channels:Vec<_>=(0..2).map(|c| {
            let data:Vec<_>=self.samples.iter().map(|s|f32::from_bits(s[c].load(Relaxed)) as f64).collect();
            let peak=data.iter().fold(0.0_f64,|m,v|m.max(v.abs()));
            let rms=|x:&[f64]| (x.iter().map(|v|v*v).sum::<f64>()/x.len() as f64).sqrt();
            let noise=rms(&data[..self.slot]);
            let window=self.rate/50;
            let mut latency=vec![];
            let mut reference=vec![];
            let mut leak=vec![];
            let mut crossed=vec![];
            for row in 0..REPEATS {
                let start=(1+4*row+2*pair+c)*self.slot;
                let local=&data[start..start+self.slot];
                let level=local.iter().fold(0.0_f64,|m,v|m.max(v.abs()));
                if let Some(arrival)=local.iter().position(|v|v.abs()>level*0.5 && v.abs()>noise*8.)
                    && arrival+window<self.slot {
                    // Same threshold on the original burst cancels its fade-in.
                    let direct=self.burst.iter().position(|v|v.abs()>0.005).unwrap_or_default();
                    latency.push(arrival.saturating_sub(direct) as f64*1000./self.rate as f64);
                    reference.push(rms(&local[arrival..arrival+window]));
                    // Measure both channels of the *opposite* bus.
                    let other=(1+4*row+2*(1-pair))*self.slot;
                    for k in [other,other+self.slot] {leak.push(max_rms(&data[k..k+self.slot],window));}
                    let adjacent=(1+4*row+2*pair+(1-c))*self.slot;
                    crossed.push(max_rms(&data[adjacent..adjacent+self.slot],window));
                }
            }
            latency.sort_by(f64::total_cmp);
            let ref_min=reference.iter().copied().reduce(f64::min).unwrap_or(0.);
            let leak_max=leak.iter().copied().fold(noise,f64::max);
            let usable=latency.len()==REPEATS && peak<0.98 && data.iter().all(|v|v.is_finite())
                && ref_min>1e-5 && ref_min>noise*1000.
                && crossed.iter().all(|cross|*cross<ref_min*0.1);
            let rejection=20.*(ref_min.max(1e-12)/leak_max.max(1e-12)).log10();
            valid &= usable;
            passed &= rejection>=60.;
            json!({"physical":pair*2+c+1,"peak":peak,"noiseRms":noise,"referenceRms":reference,"oppositeBusRms":leak,"otherChannelRms":crossed,
                   "roundTripMs":latency,"medianMs":latency.get(REPEATS/2),"p99Ms":latency.last(),
                   "rejectionDb":usable.then_some(rejection),"usable":usable})
        }).collect();
        let status = if !valid {
            "non concluant"
        } else if passed {
            "conforme"
        } else {
            "séparation insuffisante"
        };
        json!({"status":status,"channels":channels,"pair":pair,"thresholdDb":60,"rate":self.rate})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loopback_is_calibrated_and_rejects_noise_or_leakage() {
        let p = Probe::new(48000);
        for (leak, expected) in [
            (0., "conforme"),
            (0.1, "séparation insuffisante"),
            (1., "non concluant"),
        ] {
            for i in 0..p.len() {
                let mut x = [0.; 2];
                if i >= 240 && leak < 1. {
                    let k = i - 240;
                    if k >= p.slot {
                        let j = (k / p.slot - 1) % 4;
                        x[j % 2] = p.burst.get(k % p.slot).copied().unwrap_or_default()
                            * if j < 2 { 1. } else { leak };
                    }
                }
                p.step(i, x);
            }
            let report = p.analyze(0);
            assert_eq!(report["status"], expected);
            if leak < 1. {
                assert_eq!(report["channels"][1]["medianMs"], 5.);
            }
        }
    }
    #[test]
    fn returns_reject_duplicate_mono_and_late_bleed() {
        let p = Probe::new(48000);
        for mono in [false, true] {
            for i in 0..p.len() {
                let mut x = [0.; 2];
                if i >= p.slot {
                    let channel = (i / p.slot - 1) % 4;
                    let k = i % p.slot;
                    let delayed = if channel >= 2 {
                        k.checked_sub(2400)
                    } else {
                        Some(k)
                    };
                    let v = delayed
                        .and_then(|j| p.burst.get(j).copied())
                        .unwrap_or_default();
                    if mono && channel < 2 {
                        x = [v; 2];
                    } else if !mono {
                        x[channel % 2] = v;
                    }
                }
                p.step(i, x);
            }
            assert_eq!(
                p.analyze(0)["status"],
                if mono {
                    "non concluant"
                } else {
                    "séparation insuffisante"
                }
            );
        }
    }
    #[test]
    fn cycle_wraps_without_carrying_over_a_stale_epoch() {
        let clock = Cycle::default();
        assert_eq!(clock.convert(1), None);
        clock.publish(u32::MAX - 4, 9_000_000_000);
        assert_eq!(clock.convert(2), Some(9_000_000_007));
        assert_eq!(clock.convert(100_000), None);
    }
    #[test]
    fn timings_use_the_actual_quantum() {
        let t = Timing::new();
        for _ in 0..1000 {
            t.push(1_000_000, 48000, 96);
        }
        t.push(2_000_001, 48000, 96);
        assert_eq!(t.report()["p999BudgetPct"], 50.);
        assert_eq!(t.report()["overBudget"], 1);
    }
}
