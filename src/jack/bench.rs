//! Exercise the real process entry point on memory ports. The output WAV is
//! checked sample by sample in a private temporary directory, then removed.
use super::*;
use crate::{
    demo,
    record::Recorder,
    runtime::{self, Epoch, Event, Generation, Plan, Revision, Stamp},
};
use gv_core::Action;
use std::time::{Duration, Instant};

unsafe extern "C" fn buffer(port: Ptr, _: u32) -> Ptr {
    port
}

#[test]
#[ignore = "Mesure locale du rappel JACK sur tampons mémoire et capture temporaire"]
fn callback_profiles() -> Result<()> {
    for pass in 0..5 {
        let mut profiles = [
            (44100, 64),
            (44100, 128),
            (44100, 256),
            (44100, 512),
            (48000, 64),
            (48000, 128),
            (48000, 256),
            (48000, 512),
        ];
        if pass % 2 == 1 {
            profiles.reverse();
        }
        for (rate, quantum) in profiles {
            let time = profile(rate, quantum)?;
            println!(
                "CALLBACK {}",
                json!({"backend":"memory","capture":true,"readers":3,
                "pass":pass,"rate":rate,"quantum":quantum,"callback":time})
            );
        }
    }
    Ok(())
}

fn profile(rate: u32, quantum: usize) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("master.wav");
    let (recorder, tap) = Recorder::new(rate)?;
    let (mut client, processor) = runtime::pair(rate, Epoch(1), true, tap);
    let mut lines = [[0f32; 512]; 4];
    let mut signals = Signals {
        ports: lines.each_mut().map(|line| line.as_mut_ptr().cast()),
        ..Signals::new(null_mut(), rate, buffer, None)
    };
    let mut rt = Callback {
        processor,
        frames: vec![Frame::default(); 512].into_boxed_slice(),
        profile: Profile::Komplete,
        signals: &signals,
        get_buffer: buffer,
        test_pos: 0,
        test_revision: 0,
    };
    for channel in 0..4 {
        signals.routing.begin(TEST + channel, 4)?;
        signals.routing.finish(signals.routing.get());
        signals.routing.hear(channel as usize, 4)?;
    }
    signals.routing.begin(ARMED, 4)?;
    for deck in 0..3 {
        let stamp = Stamp {
            epoch: Epoch(1),
            generation: Generation(1),
            deck,
            grid: Revision(1),
        };
        client
            .load(Plan {
                deck,
                epoch: stamp.epoch,
                generation: stamp.generation,
                replace: None,
                source: demo::prepare(deck % 2).source,
            })
            .map_err(anyhow::Error::msg)?;
        let mut send = |action| {
            client
                .send(Event {
                    stamp,
                    action,
                    reference: None,
                    protect: false,
                })
                .map_err(anyhow::Error::msg)
        };
        send(Action::Play(true))?;
        send(Action::Loop(4.))?;
        if deck < 2 {
            send(Action::Eq(0, 0.87))?;
            send(Action::Filter(0.13))?;
            send(Action::Fx(1, 0.18))?;
            if deck == 1 {
                send(Action::Tempo)?;
                send(Action::Pfl(true))?;
            } else {
                send(Action::Cross(0.5))?;
            }
        }
    }
    let render = |rt: &mut Callback| {
        // SAFETY: the four distinct test buffers live throughout this call.
        // No driver thread exists. The context is borrowed synchronously.
        unsafe { process(quantum as u32, ptr::from_mut(rt).cast()) };
    };
    for _ in 0..64 {
        render(&mut rt);
    }
    while let Some(r) = client.receipt() {
        r.status.map_err(anyhow::Error::msg)?;
    }
    while client.retire().is_some() {}
    client.latest();
    signals.timing = Timing::new();
    rt.signals = &signals;
    recorder.start(path.clone())?;
    let before = Instant::now();
    while !recorder.running() {
        ensure!(
            before.elapsed() < Duration::from_secs(3),
            "Impossible de démarrer la capture de test"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let blocks = (rate as usize).div_ceil(quantum);
    let mut expected = Vec::with_capacity(blocks * quantum * 2);
    for _ in 0..blocks {
        render(&mut rt);
        for (&left, &right) in lines[0][..quantum].iter().zip(&lines[1]) {
            expected.push(left.to_bits());
            expected.push(right.to_bits());
        }
        let state = client.latest().context("État audio non publié")?.state;
        assert!(
            state
                .decks
                .iter()
                .chain([&state.preview])
                .all(|d| d.playing && d.underruns == 0)
        );
    }
    recorder.stop();
    assert_eq!(
        recorder.results.recv_timeout(Duration::from_secs(5))??,
        (blocks * quantum) as u64
    );
    assert!(!signals.failed.load(Acquire));
    assert!(expected.iter().any(|&v| v != 0));
    let mut wav = hound::WavReader::open(path)?;
    assert!(
        wav.samples::<f32>()
            .map(|v| v.unwrap().to_bits())
            .eq(expected)
    );
    Ok(signals.timing.report())
}
