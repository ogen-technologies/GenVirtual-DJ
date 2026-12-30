use crate::{
    jack::{Client, Profile},
    record::Recorder,
    runtime::{self, Epoch, Processor, Remote, Snapshot},
};
use anyhow::{Context, Result, ensure};
use gv_core::Frame;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct Clock {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    load: Arc<AtomicU64>,
}
impl Clock {
    fn start(mut processor: Processor) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let load = Arc::new(AtomicU64::new(0));
        let timing = load.clone();
        let join = thread::Builder::new()
            .name("horloge-simulée".into())
            .spawn(move || {
                let period = Duration::from_secs_f64(128. / 48000.);
                let mut deadline = Instant::now();
                let mut output = [Frame::default(); 128];
                while !end.load(Ordering::Acquire) {
                    let start = Instant::now();
                    processor.process(&mut output);
                    timing.store(
                        (start.elapsed().as_secs_f64() / period.as_secs_f64() * 10000.) as u64,
                        Ordering::Relaxed,
                    );
                    deadline += period;
                    let now = Instant::now();
                    if deadline > now {
                        thread::sleep(deadline - now);
                    } else if now - deadline > period * 4 {
                        deadline = now;
                    }
                }
            })?;
        Ok(Self {
            stop,
            join: Some(join),
            load,
        })
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
    }
}

enum Driver {
    Clock(Clock),
    Jack(Box<Client>),
}
pub struct Session {
    driver: Driver,
    pub recorder: Recorder,
    pub remote: Remote,
    pub snapshot: Snapshot,
    pub rate: u32,
    pub epoch: Epoch,
}
impl Session {
    pub fn new(epoch: Epoch, target: Option<(Client, &[String])>) -> Result<Self> {
        let rate = target.as_ref().map_or(48_000, |(c, _)| c.rate());
        let independent = target
            .as_ref()
            .is_none_or(|(c, _)| c.profile != Profile::Stereo);
        let (recorder, tap) = Recorder::new(rate)?;
        let (remote, processor) = runtime::pair(rate, epoch, independent, tap);
        let driver = match target {
            Some((mut c, names)) => {
                c.activate(processor, names)?;
                Driver::Jack(Box::new(c))
            }
            None => Driver::Clock(Clock::start(processor)?),
        };
        let mut snapshot = Snapshot::default();
        for (i, d) in snapshot.state.decks.iter_mut().enumerate() {
            d.speed = 1.;
            d.gain = 1.;
            d.fader = 1.;
            d.eq = [1.; 3];
            snapshot.stamps[i].epoch = epoch;
            snapshot.stamps[i].deck = i;
        }
        snapshot.preview_stamp.epoch = epoch;
        snapshot.preview_stamp.deck = 2;
        snapshot.state.preview.gain = 0.5;
        snapshot.state.master = 0.5;
        snapshot.state.headphones = 0.25;
        snapshot.state.independent = independent;
        Ok(Self {
            driver,
            recorder,
            remote,
            snapshot,
            rate,
            epoch,
        })
    }
    pub fn jack(&self) -> Option<&Client> {
        if let Driver::Jack(c) = &self.driver {
            Some(c)
        } else {
            None
        }
    }
    pub fn jack_mut(&mut self) -> Option<&mut Client> {
        if let Driver::Jack(c) = &mut self.driver {
            Some(c)
        } else {
            None
        }
    }
    pub fn load(&self) -> f64 {
        match &self.driver {
            Driver::Jack(c) => c.load(),
            Driver::Clock(clock) => clock.load.load(Ordering::Relaxed) as f64 / 100.,
        }
    }
    pub fn ready(&self) -> bool {
        self.jack().is_none_or(Client::armed)
    }
    pub fn check(&self) -> Result<()> {
        if let Some(c) = self.jack() {
            c.poll()?;
        }
        Ok(())
    }
    pub fn arm(&self) -> Result<()> {
        self.jack().context("Configurez les sorties")?.arm()
    }
    pub fn require_idle(&self) -> Result<()> {
        ensure!(
            !self.recorder.active(),
            "Terminez la prise avant de changer de sortie"
        );
        ensure!(
            (!self.ready() || self.remote.idle())
                && !self.snapshot.state.preview.playing
                && !self.snapshot.state.decks.iter().any(|d| d.playing)
                && self.snapshot.pending.iter().all(Option::is_none),
            "Arrêtez les platines et la préécoute, puis attendez la fin des effets"
        );
        Ok(())
    }
}
