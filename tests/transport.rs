//! Integration checks use the same queues and processor as the JACK client.
use genvirtual_dj::{record::Recorder, runtime::*};
use gv_core::{Action, BeatAnchor, BeatMap, Frame, Source};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
thread_local! {static COUNTS:Cell<Option<(usize,usize)>>=const{Cell::new(None)};}
struct Measured;
// SAFETY: transparent delegation to System using the identical layout, pointer
// and allocator. The counter is non-allocating and local to the test thread.
unsafe impl GlobalAlloc for Measured {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = COUNTS.try_with(|c| {
            if let Some((a, b)) = c.get() {
                c.set(Some((a + 1, b)));
            }
        });
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let _ = COUNTS.try_with(|c| {
            if let Some((a, b)) = c.get() {
                c.set(Some((a, b + 1)));
            }
        });
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Measured = Measured;
fn source(i: usize) -> Source {
    Source::from_samples(
        vec![if i == 0 { [0.125, 0.] } else { [0., -0.25] }; 192_000],
        48000,
        [120., 128.][i],
    )
}
fn plan(i: usize, n: u64) -> Plan {
    Plan {
        epoch: Epoch(1),
        deck: i,
        generation: Generation(n),
        source: source(i),
        replace: None,
    }
}
fn event(i: usize, action: Action) -> Event {
    Event {
        stamp: Stamp {
            epoch: Epoch(1),
            generation: Generation(1),
            deck: i,
            grid: Revision(1),
        },
        action,
        reference: None,
        protect: true,
    }
}
fn pair_loaded() -> (Remote, Processor, Recorder) {
    let (rec, tap) = Recorder::new(48000).unwrap();
    let (mut client, mut engine) = pair(48000, Epoch(1), true, tap);
    for i in 0..2 {
        client.load(plan(i, 1)).unwrap();
    }
    engine.process(&mut [Frame::default(); 128]);
    for _ in 0..2 {
        assert!(client.retire().unwrap().rejected.is_none());
    }
    (client, engine, rec)
}
#[test]
fn no_rt_allocations_or_frees_during_adoption_dsp_and_control_pressure() {
    let (mut client, mut audio, _r) = pair_loaded();
    client.load(plan(1, 2)).unwrap();
    for a in [
        Action::Play(true),
        Action::Eq(0, 0.25),
        Action::Filter(-0.2),
        Action::Fx(1, 0.8),
        Action::Loop(4.),
    ] {
        client.send(event(0, a)).unwrap();
    }
    let mut buffer = [Frame::default(); 512];
    COUNTS.set(Some((0, 0)));
    for _ in 0..230 {
        audio.process(&mut buffer);
    }
    let counts = COUNTS.replace(None);
    assert_eq!(counts, Some((0, 0)));
    assert!(client.retire().unwrap().old.is_some());
    assert_eq!(client.latest().unwrap().stamps[1].generation, Generation(2));
}
#[test]
fn quantized_publication_and_gui_pause() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(0, Action::Play(true))).unwrap();
    let mut out = [Frame::default(); 128];
    audio.process(&mut out);
    c.send(event(1, Action::Tempo)).unwrap();
    c.send(Event {
        reference: Some(event(0, Action::Tempo).stamp),
        ..event(1, Action::Play(true))
    })
    .unwrap();
    for _ in 0..750 {
        audio.process(&mut out);
    }
    let mut replies = vec![];
    while let Some(r) = c.receipt() {
        replies.push(r);
    }
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[2].frame, 24_128);
    assert!(replies[2].status.is_ok());
    assert_eq!(replies[2].state.speed, 0.9375);
    c.latest();
    audio.process(&mut out);
    let s = c.latest().unwrap();
    assert!(s.state.decks[1].playing);
    assert!((s.state.decks[0].pos - 24_000. - s.state.decks[1].pos / 0.9375).abs() < 0.001);
}
#[test]
fn queue_pressure_never_leaves_a_cue_or_pending_launch_active() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(1, Action::Cue(true))).unwrap();
    let mut out = [Frame::default(); 128];
    audio.process(&mut out);
    assert!(c.latest().unwrap().held[1]);
    for _ in 0..255 {
        c.send(event(1, Action::Fader(0.5))).unwrap();
    }
    assert!(c.send(event(0, Action::Play(true))).is_err());
    c.send(event(1, Action::Cue(false))).unwrap();
    audio.process(&mut out);
    assert!(!c.latest().unwrap().held[1]);
    c.stop();
    for _ in 0..8 {
        audio.process(&mut out);
    }
    let s = c.latest().unwrap();
    assert!(!s.state.decks.iter().any(|d| d.playing));
    // The priority release also owns one receipt credit.
    assert_eq!(std::iter::from_fn(|| c.receipt()).count(), 257);
    assert!(
        out.iter()
            .all(|f| f.master == [0.; 2] && f.phones == [0.; 2])
    );
}
#[test]
fn load_generation_rechecked_after_fader_and_reconnection() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(1, Action::Play(true))).unwrap();
    c.send(event(0, Action::Cross(1.))).unwrap();
    let mut out = [Frame::default(); 512];
    audio.process(&mut out);
    c.load(plan(1, 2)).unwrap();
    audio.process(&mut out);
    assert!(c.retire().unwrap().rejected.unwrap().contains("diffusion"));
    c.load(plan(0, 2)).unwrap();
    c.invalidate(0, Generation(3));
    audio.process(&mut out);
    assert!(c.retire().unwrap().rejected.unwrap().contains("périmé"));
    c.receipt();
    c.receipt();
    let mut action = event(1, Action::Play(false));
    action.stamp.epoch = Epoch(0);
    c.send(action).unwrap();
    audio.process(&mut out);
    assert!(c.receipt().unwrap().status.is_err());
    assert!(c.latest().unwrap().state.decks[1].playing);
}
#[test]
fn preview_disconnect_does_not_change_master() {
    let (mut c, mut audio, _r) = pair_loaded();
    for i in 0..2 {
        c.send(event(i, Action::Play(true))).unwrap();
    }
    c.send(event(1, Action::Pfl(true))).unwrap();
    let mut out = [Frame::default(); 512];
    audio.process(&mut out);
    let reference = out[511];
    assert!(reference.master[0] > 0. && reference.phones[1] < 0.);
    assert_eq!(reference.master[1], 0.);
    audio.lose_phones();
    audio.process(&mut out);
    assert!(
        out.iter()
            .all(|f| f.master == reference.master && f.phones == [0.; 2])
    );
}
#[test]
fn grid_change_cancels_admitted_launch() {
    let (mut c, mut audio, _r) = pair_loaded();
    let mut out = [Frame::default(); 128];
    c.send(event(0, Action::Play(true))).unwrap();
    audio.process(&mut out);
    c.receipt();
    c.send(Event {
        reference: Some(event(0, Action::Tempo).stamp),
        ..event(1, Action::Play(true))
    })
    .unwrap();
    audio.process(&mut out);
    assert!(c.latest().unwrap().pending[1].is_some());
    c.send(event(
        0,
        Action::Grid {
            bpm: 123.,
            first: 0.,
        },
    ))
    .unwrap();
    audio.process(&mut out);
    audio.process(&mut out);
    assert!(c.receipt().unwrap().status.is_ok());
    assert!(c.receipt().unwrap().status.unwrap_err().contains("Grille"));
    assert!(c.latest().unwrap().pending[1].is_none());
}

#[test]
fn command_on_fractional_beat_uses_the_current_rounded_frame() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(
        0,
        Action::Grid {
            bpm: 123.,
            first: 0.,
        },
    ))
    .unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    let mut buffer = [Frame::default(); 512];
    let mut left = 23_415;
    while left > 0 {
        let n = left.min(buffer.len());
        audio.process(&mut buffer[..n]);
        c.latest();
        left -= n;
    }
    let grid = c.receipt().unwrap().grid;
    c.receipt();
    let mut reference = event(0, Action::Tempo).stamp;
    reference.grid = grid;
    c.send(Event {
        reference: Some(reference),
        ..event(1, Action::Play(true))
    })
    .unwrap();
    audio.process(&mut buffer);
    let r = c.receipt().unwrap();
    assert!(r.status.is_ok());
    assert_eq!(r.frame, 128 + 23415);
}

#[test]
fn last_frame_and_next_block_are_distinct_at_every_profile() {
    for rate in [44_100, 48_000] {
        for quantum in [64, 128, 256, 512] {
            for at_end in [true, false] {
                let (recorder, tap) = Recorder::new(rate).unwrap();
                let (mut client, mut audio) = pair(rate, Epoch(1), true, tap);
                let mut out = vec![Frame::default(); quantum];
                for deck in 0..2 {
                    client.load(plan(deck, 1)).unwrap();
                }
                client.send(event(0, Action::Play(true))).unwrap();
                let target = rate as usize / 2;
                let offset = if at_end { quantum } else { quantum - 1 };
                let mut left = target - offset;
                while left > 0 {
                    let n = left.min(quantum);
                    audio.process(&mut out[..n]);
                    left -= n;
                    client.latest();
                }
                assert!(client.receipt().unwrap().status.is_ok());
                client
                    .send(Event {
                        reference: Some(event(0, Action::Tempo).stamp),
                        ..event(1, Action::Play(true))
                    })
                    .unwrap();
                audio.process(&mut out);
                if at_end {
                    assert!(client.receipt().is_none());
                    audio.process(&mut out);
                }
                let r = client.receipt().unwrap();
                assert!(r.status.is_ok());
                assert_eq!(r.frame, target as u64);
                drop(recorder);
            }
        }
    }
}

fn with_map() -> Source {
    let mut source = source(0);
    let anchors = [(0., 0), (24_000., 1), (40_000., 2), (100_000., 5)]
        .map(|(frame, beat)| BeatAnchor { frame, beat })
        .to_vec();
    source.map = Some(Arc::new(BeatMap::new(anchors, 48_000, false).unwrap()));
    source
}

fn launch(reference: Stamp) -> Event {
    Event {
        reference: Some(reference),
        ..event(1, Action::Play(true))
    }
}

fn against_a(action: Action) -> Event {
    Event {
        reference: Some(event(0, Action::Tempo).stamp),
        ..event(1, action)
    }
}

fn before_launch(position: f64) -> (Remote, Processor, Recorder) {
    let (mut client, mut audio, recorder) = pair_loaded();
    client
        .send(event(0, Action::Seek(position - 128.)))
        .unwrap();
    client.send(event(0, Action::Play(true))).unwrap();
    audio.process(&mut [Frame::default(); 128]);
    for _ in 0..2 {
        assert!(client.receipt().unwrap().status.is_ok());
    }
    let state = client.latest().unwrap().state;
    assert_eq!((state.frame, state.decks[0].pos), (256, position));
    (client, audio, recorder)
}

#[test]
fn sync_is_immediate_and_explicit_launch_survives_quantize_off() {
    let (mut c, mut audio, _r) = before_launch(23_744.);
    c.send(event(1, Action::Seek(1_234.125))).unwrap();
    let sync = c.send(against_a(Action::Sync)).unwrap();
    let launch = c.send(against_a(Action::Launch { bar: false })).unwrap();
    let fader = c.send(against_a(Action::Fader(0.5))).unwrap();
    c.quantize_off();
    let mut buffer = [Frame::default(); 128];
    COUNTS.set(Some((0, 0)));
    audio.process(&mut buffer);
    assert_eq!(COUNTS.replace(None), Some((0, 0)));
    assert!(c.receipt().unwrap().status.is_ok());
    let matched = c.receipt().unwrap();
    assert_eq!(
        (matched.seq, matched.frame, matched.status),
        (sync, 256, Ok(()))
    );
    assert_eq!(
        (matched.state.pos, matched.state.speed),
        (1_234.125, 0.9375)
    );
    assert!(!matched.state.playing && !matched.state.lock);
    let skipped = c.receipt().unwrap();
    assert_eq!(skipped.seq, fader);
    assert!(skipped.status.is_err());
    let pending = c.latest().unwrap().waiting[0].unwrap();
    assert_eq!((pending.seq, pending.target), (launch, Some(512)));
    audio.process(&mut buffer);
    assert!(c.receipt().is_none());
    COUNTS.set(Some((0, 0)));
    audio.process(&mut buffer);
    assert_eq!(COUNTS.replace(None), Some((0, 0)));
    let started = c.receipt().unwrap();
    assert_eq!(
        (started.seq, started.frame, started.status),
        (launch, 512, Ok(()))
    );
    assert_eq!(
        (started.state.pos, started.state.speed),
        (1_234.125, 0.9375)
    );
    assert!(started.state.playing && !started.state.lock);
    c.send(event(1, Action::CancelLaunch)).unwrap();
    audio.process(&mut buffer);
    let late = c.receipt().unwrap();
    assert!(late.status.is_ok() && late.state.playing);
    assert_eq!(c.latest().unwrap().state.decks[1].pos, 1_234.125 + 240.);
}

#[test]
fn independent_beat_and_bar_share_a_reference_and_retime_without_restarting() {
    let (mut c, mut audio, _r) = before_launch(23_936.);
    c.send(event(
        1,
        Action::Range {
            start: 251.125,
            end: 9_750.,
        },
    ))
    .unwrap();
    let beat = c.send(against_a(Action::Fader(0.5))).unwrap();
    let bar = c.send(against_a(Action::Launch { bar: true })).unwrap();
    let duplicate = c
        .send_from(against_a(Action::Launch { bar: false }), GestureId(1))
        .unwrap();
    audio.process(&mut [Frame::default(); 128]);
    let first = c.latest().unwrap();
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert!(
        replies
            .iter()
            .any(|r| r.seq == duplicate && r.status.is_err())
    );
    assert!(
        replies
            .iter()
            .any(|r| r.seq == beat && r.frame == 320 && r.status.is_ok())
    );
    assert_eq!(first.waiting.iter().flatten().count(), 1);
    assert_eq!(first.waiting[0].unwrap().seq, bar);
    assert_eq!(first.pending[1], Some(72_320));
    assert!(!first.state.decks[1].playing);
    c.send(event(0, Action::Speed(2.))).unwrap();
    let expected = 384 + (96_000 - 24_064) / 2;
    let mut buffer = [Frame::default(); 512];
    audio.process(&mut buffer);
    assert_eq!(c.latest().unwrap().pending[1], Some(expected));
    assert!(c.receipt().unwrap().status.is_ok());
    for _ in 0..80 {
        audio.process(&mut buffer);
        c.latest();
        if let Some(r) = c.receipt() {
            assert_eq!((r.seq, r.frame, r.status), (bar, expected, Ok(())));
            assert_eq!(
                (r.state.pos, r.state.speed, r.state.fader),
                (251.125, 1.875, 0.5)
            );
            assert_eq!(r.state.loop_range, Some((251.125, 9_750.)));
            return;
        }
    }
    panic!("Départ à la mesure absent");
}

#[test]
fn launch_uses_the_crossing_even_if_the_same_sample_wraps_past_out() {
    let (mut client, mut audio, _r) = pair_loaded();
    for action in [
        Action::Seek(23_999.5),
        Action::RestoreRange {
            start: 17_000.,
            end: 24_000.125,
            manual: true,
        },
        Action::Play(true),
    ] {
        client.send(event(0, action)).unwrap();
    }
    let launch = client
        .send(against_a(Action::Launch { bar: false }))
        .unwrap();
    audio.process(&mut [Frame::default(); 32]);
    for _ in 0..3 {
        assert!(client.receipt().unwrap().status.is_ok());
    }
    let receipt = client.receipt().unwrap();
    assert_eq!(
        (receipt.seq, receipt.status, receipt.frame),
        (launch, Ok(()), 129)
    );
    let [a, b] = client.latest().unwrap().state.decks;
    assert_eq!((a.pos, b.pos), (17_031.375, 31. * 0.9375));
}

#[test]
fn cue_audition_cannot_trigger_a_launch_or_become_a_sync_reference() {
    let (mut client, mut audio, _r) = pair_loaded();
    client.send(event(0, Action::Cue(true))).unwrap();
    client
        .send(against_a(Action::Launch { bar: false }))
        .unwrap();
    client.send(against_a(Action::Sync)).unwrap();
    audio.process(&mut [Frame::default(); 128]);
    assert!(client.receipt().unwrap().status.is_ok());
    assert!(client.receipt().unwrap().status.is_err());
    assert!(client.receipt().unwrap().status.is_err());
    let b = client.latest().unwrap().state.decks[1];
    assert_eq!((b.speed, b.playing), (1., false));
}

#[test]
fn launch_uses_the_tempo_at_the_crossed_anchor_not_at_admission() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.load(Plan {
        source: with_map(),
        ..plan(0, 2)
    })
    .unwrap();
    let mut buffer = [Frame::default(); 128];
    audio.process(&mut buffer);
    assert!(c.retire().unwrap().rejected.is_none());
    let stamp = c.latest().unwrap().stamps[0];
    for action in [Action::Seek(39_935.5), Action::Play(true)] {
        c.send(Event {
            stamp,
            ..event(0, action)
        })
        .unwrap();
    }
    c.send(event(1, Action::Seek(777.25))).unwrap();
    c.send(Event {
        reference: Some(stamp),
        ..event(1, Action::Launch { bar: false })
    })
    .unwrap();
    audio.process(&mut buffer);
    for _ in 0..3 {
        assert!(c.receipt().unwrap().status.is_ok());
    }
    let r = c.receipt().unwrap();
    assert_eq!(
        (r.frame, r.status, r.state.pos, r.state.speed),
        (321, Ok(()), 777.25, 144. / 128.)
    );
    assert_eq!(c.latest().unwrap().state.decks[1].pos, 777.25 + 63. * 1.125);
}

#[test]
fn cancelling_is_selective_and_cannot_revoke_a_fresh_launch() {
    let (mut c, mut audio, _r) = before_launch(23_744.);
    let first = c.send(against_a(Action::Launch { bar: true })).unwrap();
    let other = c.send(against_a(Action::Fader(0.625))).unwrap();
    let mut buffer = [Frame::default(); 128];
    audio.process(&mut buffer);
    assert_eq!(c.latest().unwrap().waiting.iter().flatten().count(), 2);
    let cancel = c.send(event(1, Action::CancelLaunch)).unwrap();
    let next = c.send(against_a(Action::Launch { bar: false })).unwrap();
    audio.process(&mut buffer);
    let s = c.latest().unwrap();
    assert_eq!(s.waiting.iter().flatten().count(), 2);
    assert!(!s.state.decks[1].playing);
    audio.process(&mut buffer);
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert_eq!(replies.len(), 4);
    assert!(
        replies
            .iter()
            .any(|r| r.seq == first && r.status == Err(LAUNCH_CANCELLED))
    );
    assert!(replies.iter().any(|r| r.seq == cancel && r.status.is_ok()));
    for seq in [other, next] {
        assert!(
            replies
                .iter()
                .any(|r| r.seq == seq && r.frame == 512 && r.status.is_ok())
        );
    }
    let b = c.latest().unwrap().state.decks[1];
    assert_eq!((b.playing, b.fader), (true, 0.625));
}

#[test]
fn cancellation_has_reserved_credit_even_on_a_full_queue_at_the_launch_edge() {
    let (mut c, mut audio, _r) = before_launch(23_872.);
    let first = c.send(against_a(Action::Launch { bar: false })).unwrap();
    let mut buffer = [Frame::default(); 128];
    audio.process(&mut buffer);
    assert_eq!(c.latest().unwrap().pending[1], Some(384));
    for _ in 0..255 {
        c.send(event(0, Action::Fader(0.5))).unwrap();
    }
    assert!(c.send(event(0, Action::Fader(0.15))).is_err());
    let cancel = c.send(event(1, Action::CancelLaunch)).unwrap();
    COUNTS.set(Some((0, 0)));
    for _ in 0..9 {
        audio.process(&mut buffer);
    }
    assert_eq!(COUNTS.replace(None), Some((0, 0)));
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert_eq!(replies.len(), 257);
    assert!(
        replies
            .iter()
            .any(|r| r.seq == first && r.frame == 384 && r.status == Err(LAUNCH_CANCELLED))
    );
    assert!(
        replies
            .iter()
            .any(|r| r.seq == cancel && r.frame == 384 && r.status.is_ok())
    );
    assert!(!c.latest().unwrap().state.decks[1].playing);
}

#[test]
fn explicit_launch_revoked_by_transport_or_impossible_speed_cannot_mutate_the_target() {
    for (deck, action) in [
        (0, Action::Play(false)),
        (0, Action::Seek(48_000.)),
        (1, Action::Seek(310.25)),
        (1, Action::Speed(1.125)),
        (0, Action::Speed(0.25)),
    ] {
        let (mut c, mut audio, _r) = before_launch(23_872.);
        let seq = c.send(against_a(Action::Launch { bar: false })).unwrap();
        let mut buffer = [Frame::default(); 128];
        audio.process(&mut buffer);
        c.send(Event {
            protect: false,
            ..event(deck, action)
        })
        .unwrap();
        audio.process(&mut buffer);
        let s = c.latest().unwrap();
        assert!(s.waiting.iter().all(Option::is_none));
        let b = s.state.decks[1];
        assert!(!b.playing, "{action:?}");
        assert_eq!(
            b.pos,
            if deck == 1 && matches!(action, Action::Seek(_)) {
                310.25
            } else {
                0.
            }
        );
        assert_eq!(
            b.speed,
            if deck == 1 && matches!(action, Action::Speed(_)) {
                1.125
            } else {
                1.
            }
        );
        assert!(std::iter::from_fn(|| c.receipt()).any(|r| r.seq == seq && r.status.is_err()));
    }
}

#[test]
fn launch_and_sync_reject_missing_self_or_stale_references_and_stale_target_grids() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(against_a(Action::Launch { bar: false })).unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    for action in [Action::Sync, Action::Launch { bar: false }] {
        c.send(event(1, action)).unwrap();
        let mut wrong = against_a(action);
        wrong.reference = Some(wrong.stamp);
        c.send(wrong).unwrap();
        let mut stale = against_a(action);
        stale.reference.as_mut().unwrap().generation = Generation(2);
        c.send(stale).unwrap();
        let mut grid = against_a(action);
        grid.stamp.grid = Revision(9);
        c.send(grid).unwrap();
    }
    audio.process(&mut [Frame::default(); 128]);
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert_eq!(replies.len(), 10);
    assert_eq!(replies.iter().filter(|r| r.status.is_err()).count(), 9);
    let b = c.latest().unwrap().state.decks[1];
    assert_eq!((b.playing, b.speed, b.pos), (false, 1., 0.));
}

#[test]
fn protected_scratch_rejects_even_zero_but_never_blocks_release() {
    let (mut c, mut audio, _r) = before_launch(23_744.);
    let mut buffer = [Frame::default(); 128];
    for pos in [0., 500.] {
        c.send(event(0, Action::Scratch(pos))).unwrap();
    }
    audio.process(&mut buffer);
    for _ in 0..2 {
        assert!(
            c.receipt()
                .unwrap()
                .status
                .unwrap_err()
                .contains("protégée")
        );
    }
    assert_eq!(c.latest().unwrap().state.decks[0].pos, 23_872.);
    c.send(Event {
        protect: false,
        ..event(0, Action::Scratch(0.))
    })
    .unwrap();
    audio.process(&mut buffer);
    assert!(c.receipt().unwrap().status.is_ok());
    assert_eq!(c.latest().unwrap().state.decks[0].pos, 0.);
    c.send(event(0, Action::Scratch(-1.))).unwrap();
    audio.process(&mut buffer);
    assert!(c.receipt().unwrap().status.is_ok());
    assert_eq!(c.latest().unwrap().state.decks[0].pos, 128.);
}

#[test]
fn variable_grid_change_of_speed_and_three_timestamps_under_queue_pressure() {
    let (mut client, mut audio, _r) = pair_loaded();
    client
        .load(Plan {
            source: with_map(),
            ..plan(0, 2)
        })
        .unwrap();
    let mut buffer = [Frame::default(); 128];
    audio.process(&mut buffer);
    assert!(client.retire().unwrap().rejected.is_none());
    let stamp = client.latest().unwrap().stamps[0];
    for action in [Action::Seek(24_500.), Action::Play(true)] {
        client
            .send(Event {
                stamp,
                ..event(0, action)
            })
            .unwrap();
    }
    // Exactly one block's admission budget precedes the request.
    for _ in 2..32 {
        client.send(event(1, Action::Fader(0.5))).unwrap();
    }
    let seq = client.send(launch(stamp)).unwrap();
    audio.process(&mut buffer);
    for _ in 0..32 {
        assert!(client.receipt().unwrap().status.is_ok());
    }
    assert!(client.receipt().is_none());
    audio.process(&mut buffer);
    assert_eq!(client.latest().unwrap().pending[1], Some(256 + 15_500));
    client
        .send(Event {
            stamp,
            ..event(0, Action::Speed(2.))
        })
        .unwrap();
    audio.process(&mut buffer);
    assert!(client.receipt().unwrap().status.is_ok());
    let expected = 256 + 256 + (15_500 - 256) / 2;
    assert_eq!(client.latest().unwrap().pending[1], Some(expected));
    let mut done = None;
    for _ in 0..64 {
        audio.process(&mut buffer);
        client.latest();
        if let Some(receipt) = client.receipt() {
            done = Some(receipt);
            break;
        }
    }
    let receipt = done.unwrap();
    assert_eq!(receipt.seq, seq);
    assert!(receipt.status.is_ok());
    assert_eq!(
        (receipt.requested, receipt.admitted, receipt.frame),
        (256, 384, expected)
    );
}

#[test]
fn nudge_ramp_triggers_on_the_actual_first_source_crossing() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(0, Action::Seek(23_700.))).unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    audio.process(&mut [Frame::default(); 64]);
    c.receipt();
    c.receipt();
    let stamp = c.latest().unwrap().stamps[0];
    c.send(launch(stamp)).unwrap();
    c.send(event(0, Action::Nudge(0.3))).unwrap();
    let mut last_position = 23_764.;
    for _ in 0..235 {
        audio.process(&mut [Frame::default()]);
        let s = c.latest().unwrap();
        while let Some(r) = c.receipt() {
            if r.deck == 1 {
                assert!(r.status.is_ok());
                assert_eq!(r.frame, s.state.frame - 1);
                assert!(last_position >= 24_000.);
                assert!(r.frame < 128 + 300);
                return;
            }
        }
        assert!(last_position < 24_000.);
        last_position = s.state.decks[0].pos;
    }
    panic!("Launch did not follow nudge");
}

#[test]
fn discontinuous_reference_changes_cancel_without_late_launch() {
    for action in [
        None,
        Some(Action::Play(false)),
        Some(Action::Seek(52_000.)),
        Some(Action::Scratch(1000.)),
    ] {
        let (mut c, mut audio, _r) = pair_loaded();
        c.send(event(0, Action::Play(true))).unwrap();
        let mut buffer = [Frame::default(); 128];
        audio.process(&mut buffer);
        c.receipt();
        let stamp = c.latest().unwrap().stamps[0];
        c.send(launch(stamp)).unwrap();
        audio.process(&mut buffer);
        assert!(c.latest().unwrap().pending[1].is_some());
        match action {
            Some(action) => {
                c.send(Event {
                    protect: false,
                    ..event(0, action)
                })
                .unwrap();
            }
            None => c.reference_changed(),
        }
        audio.process(&mut buffer);
        let s = c.latest().unwrap();
        assert_eq!(s.pending[1], None);
        assert!(!s.state.decks[1].playing);
        let receipts: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
        assert!(receipts.iter().any(|r| r.deck == 1 && r.status.is_err()));
    }
}

#[test]
fn cue_ownership_is_per_origin_even_in_the_priority_mailboxes() {
    let (mut c, mut audio, _r) = pair_loaded();
    let mut buffer = [Frame::default(); 128];
    for id in [0, 1] {
        c.send_from(event(1, Action::Cue(true)), GestureId(id))
            .unwrap();
    }
    audio.process(&mut buffer);
    assert!(c.latest().unwrap().held[1]);
    for _ in 0..254 {
        c.send(event(0, Action::Fader(0.8))).unwrap();
    }
    let mut stale = event(1, Action::Cue(false));
    stale.stamp.generation = Generation(0);
    assert!(c.send(stale).is_err());
    c.send_from(event(1, Action::Cue(false)), GestureId(1))
        .unwrap();
    audio.process(&mut buffer);
    assert!(c.latest().unwrap().held[1]);
    c.send(event(1, Action::Cue(false))).unwrap();
    audio.process(&mut buffer);
    let s = c.latest().unwrap();
    assert!(!s.held[1] && !s.state.decks[1].playing);
    assert_eq!(s.state.decks[1].pos, 0.);
    assert_eq!(c.receipt().unwrap().origin, GestureId(0));
    assert_eq!(c.receipt().unwrap().origin, GestureId(1));
}

#[test]
fn stale_continuous_releases_do_not_cancel_the_new_owner() {
    let (mut c, mut audio, _r) = pair_loaded();
    let mut buffer = [Frame::default(); 400];
    let midi = GestureId(1);
    c.send_from(event(0, Action::Scratch(800.)), midi).unwrap();
    // The second gesture deliberately takes over an audible scratch.
    c.send(Event {
        protect: false,
        ..event(0, Action::Scratch(1600.))
    })
    .unwrap();
    c.send_from(event(0, Action::Scratch(-1.)), midi).unwrap();
    audio.process(&mut buffer);
    assert_eq!(c.latest().unwrap().state.decks[0].pos, 800.);
    c.send(event(0, Action::Scratch(-1.))).unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    c.send(event(0, Action::Nudge(-0.2))).unwrap();
    c.send_from(event(0, Action::Nudge(0.2)), midi).unwrap();
    c.send(event(0, Action::Nudge(0.))).unwrap();
    audio.process(&mut buffer);
    assert!(c.latest().unwrap().state.decks[0].pos > 1_240.);
    c.send_from(event(0, Action::Nudge(0.)), midi).unwrap();
    c.stop();
    audio.process(&mut buffer);
    assert!(!c.latest().unwrap().state.decks[0].playing);
}

#[test]
fn idle_requires_actual_engine_ack_retirement_gestures_fx_and_pending_work() {
    let (mut c, mut audio, _r) = pair_loaded();
    assert!(c.idle());
    let mut buffer = [Frame::default(); 256];
    c.load(plan(1, 2)).unwrap();
    assert!(!c.idle());
    audio.process(&mut buffer);
    assert!(!c.idle());
    c.retire();
    assert!(c.idle());
    c.send(event(0, Action::Scratch(12.))).unwrap();
    assert!(!c.idle());
    audio.process(&mut buffer);
    c.receipt();
    assert!(!c.idle());
    c.send(event(0, Action::Scratch(-1.))).unwrap();
    audio.process(&mut buffer);
    c.receipt();
    assert!(c.idle());
    // Deliberately keep the telemetry ring full. It must not be used as
    // proof that a session can be replaced.
    for _ in 0..40 {
        audio.process(&mut buffer);
    }
    c.send(event(0, Action::Fx(1, 0.5))).unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    assert!(!c.idle());
    audio.process(&mut buffer);
    c.receipt();
    c.receipt();
    assert!(!c.idle());
    assert!(!c.latest().unwrap().state.decks[0].playing);
    c.send(event(0, Action::Play(false))).unwrap();
    audio.process(&mut buffer);
    c.receipt();
    assert!(!c.idle());
    c.stop();
    assert!(!c.idle());
    audio.process(&mut buffer);
    assert!(c.idle());
}

#[test]
fn preview_plan_no_rt_drop_pressure_stop_and_headphone_loss() {
    let (mut c, mut audio, _r) = pair_loaded();
    let mut buffer = [Frame::default(); 512];
    c.load(Plan {
        deck: 2,
        source: with_map(),
        ..plan(0, 1)
    })
    .unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    c.send(event(1, Action::Play(true))).unwrap();
    c.send(event(1, Action::Pfl(true))).unwrap();
    audio.process(&mut buffer);
    while c.receipt().is_some() {}
    assert!(c.retire().unwrap().rejected.is_none());
    let s = c.latest().unwrap();
    assert_eq!(s.preview_stamp, event(2, Action::Play(true)).stamp);
    assert!(!s.state.preview.playing);
    let reference = buffer[511];
    for action in [
        Action::Range {
            start: 24_000.,
            end: 40_000.,
        },
        Action::SetHot(0),
        Action::Play(true),
    ] {
        c.send(event(2, action)).unwrap();
    }
    COUNTS.set(Some((0, 0)));
    audio.process(&mut buffer);
    let counts = COUNTS.replace(None);
    assert_eq!(counts, Some((0, 0)));
    assert_eq!(buffer[511].master, reference.master);
    assert!(buffer[511].phones[0] > 0. && buffer[511].phones[1] == 0.);
    while let Some(r) = c.receipt() {
        assert_eq!(r.deck, 2);
        assert!(r.status.is_ok());
    }
    for _ in 0..256 {
        c.send(event(2, Action::Play(true))).unwrap();
    }
    let stop = c.send(event(2, Action::PreviewStop)).unwrap();
    for _ in 0..8 {
        audio.process(&mut buffer);
        let s = c.latest().unwrap();
        assert!(!s.state.preview.playing);
        assert_eq!(buffer[511].phones, reference.phones);
        assert_eq!(buffer[511].master, reference.master);
    }
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert_eq!(replies.len(), 257);
    assert!(replies.iter().any(|r| r.seq == stop && r.status.is_ok()));
    assert!(
        replies
            .iter()
            .filter(|r| r.seq != stop)
            .all(|r| r.status.is_err())
    );
    c.send(event(2, Action::Play(true))).unwrap();
    audio.lose_phones();
    audio.process(&mut buffer);
    assert!(c.receipt().unwrap().status.is_err());
    assert!(
        buffer
            .iter()
            .all(|f| f.master == reference.master && f.phones == [0.; 2])
    );
    c.load(Plan {
        deck: 2,
        source: with_map(),
        ..plan(0, 2)
    })
    .unwrap();
    COUNTS.set(Some((0, 0)));
    audio.process(&mut buffer);
    let counts = COUNTS.replace(None);
    assert_eq!(counts, Some((0, 0)));
    assert!(c.retire().unwrap().old.is_some());
}

#[test]
fn restoring_three_plans_and_controls_together_never_starts_preview() {
    let (_recorder, tap) = Recorder::new(48_000).unwrap();
    let (mut client, mut audio) = pair(48_000, Epoch(1), true, tap);
    for deck in 0..3 {
        client.load(Plan { deck, ..plan(0, 1) }).unwrap();
        client.send(event(deck, Action::Seek(512.))).unwrap();
    }
    client.send(event(2, Action::Gain(0.35))).unwrap();
    assert!(!client.idle());
    let mut block = [Frame::default(); 128];
    audio.process(&mut block);
    for deck in 0..3 {
        let r = client.retire().unwrap();
        assert_eq!(r.deck, deck);
        assert!(r.rejected.is_none());
        let ack = client.receipt().unwrap();
        assert!(ack.status.is_ok());
        assert_eq!(ack.state.pos, 512.);
        assert_eq!(ack.frame, 0);
    }
    assert_eq!(client.receipt().unwrap().state.gain, 0.35);
    assert!(client.idle());
    client
        .load(Plan {
            deck: 2,
            ..plan(0, 2)
        })
        .unwrap();
    audio.process(&mut block);
    let preview = client.latest().unwrap().state.preview;
    assert_eq!(preview.gain, 0.35);
    assert_eq!(preview.pos, 0.);
    assert!(!preview.playing);
    assert!(
        block
            .iter()
            .all(|f| f.phones == [0.; 2] && f.master == [0.; 2])
    );
}

#[test]
fn ready_waits_for_matching_snapshot_even_when_the_telemetry_queue_is_full() {
    let (mut client, mut audio, _r) = pair_loaded();
    let mut buffer = [Frame::default(); 128];
    // Freeze the UI until all snapshot slots are occupied by generation 1.
    for _ in 0..40 {
        audio.process(&mut buffer);
    }
    client.load(plan(0, 2)).unwrap();
    client
        .load(Plan {
            deck: 2,
            ..plan(1, 1)
        })
        .unwrap();
    audio.process(&mut buffer);
    let stale = client.latest().unwrap();
    assert_eq!(stale.stamps[0].generation, Generation(1));
    assert!(client.retire_visible(&stale).is_none());
    assert!(!client.idle());
    audio.process(&mut buffer);
    let now = client.latest().unwrap();
    assert_eq!(
        client.retire_visible(&now).unwrap().generation,
        Generation(2)
    );
    assert!(client.retire_visible(&stale).is_none());
    assert_eq!(client.retire_visible(&now).unwrap().deck, 2);
    assert!(client.idle());
    client
        .send(Event {
            stamp: now.stamps[0],
            ..event(0, Action::Play(true))
        })
        .unwrap();
    audio.process(&mut buffer);
    assert!(client.receipt().unwrap().status.is_ok());
    assert!(client.latest().unwrap().state.decks[0].playing);
    client.load(plan(0, 3)).unwrap();
    audio.process(&mut buffer);
    assert!(client.retire_visible(&now).unwrap().rejected.is_some());
}

#[test]
fn target_gestures_revoke_pending_launch_even_on_its_exact_block_edge() {
    for action in [
        Action::Play(false),
        Action::Seek(512.),
        Action::Scratch(2048.),
        Action::Nudge(0.1),
        Action::Cue(true),
        Action::Range {
            start: 5.,
            end: 250.,
        },
        Action::LoopIn,
        Action::Slip(true),
    ] {
        let (mut c, mut audio, _r) = pair_loaded();
        c.send(event(0, Action::Seek(23_744.))).unwrap();
        c.send(event(0, Action::Play(true))).unwrap();
        let mut out = [Frame::default(); 128];
        audio.process(&mut out);
        let stamp = c.latest().unwrap().stamps[0];
        c.receipt();
        c.receipt();
        let origin = GestureId(1);
        let seq = c.send_from(launch(stamp), origin).unwrap();
        audio.process(&mut out);
        let s = c.latest().unwrap();
        assert_eq!(s.waiting.iter().flatten().count(), 1);
        let p = s.waiting[0].unwrap();
        assert_eq!((p.seq, p.origin, p.deck, p.reference), (seq, origin, 1, 0));
        assert_eq!(p.action, Action::Play(true));
        assert_eq!((p.requested, p.admitted, p.target), (256, 256, Some(384)));
        c.send_from(event(1, action), GestureId(2)).unwrap();
        audio.process(&mut out);
        let s = c.latest().unwrap();
        assert!(s.waiting.iter().all(Option::is_none));
        assert_eq!(s.pending[1], None);
        let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
        assert_eq!(replies.len(), 2);
        let refusal = replies.iter().find(|r| r.seq == seq).unwrap();
        assert!(refusal.status.unwrap_err().contains("cible"), "{action:?}");
        assert_eq!(refusal.frame, 384);
        assert!(
            replies
                .iter()
                .any(|r| r.action == action && r.status.is_ok())
        );
        if action == Action::Cue(true) {
            assert!(s.held[1]);
            c.send_from(event(1, Action::Cue(false)), GestureId(2))
                .unwrap();
        }
        audio.process(&mut out);
        assert!(!c.latest().unwrap().state.decks[1].playing);
    }
}

#[test]
fn rejected_target_motion_and_mixer_edits_keep_the_same_pending_intent() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(0, Action::Play(true))).unwrap();
    let mut out = [Frame::default(); 512];
    audio.process(&mut out);
    c.receipt();
    let stamp = c.latest().unwrap().stamps[0];
    let seq = c.send(launch(stamp)).unwrap();
    c.send(event(1, Action::Seek(-2.))).unwrap();
    c.send(event(1, Action::CutIn(0.12))).unwrap();
    audio.process(&mut out);
    let s = c.latest().unwrap();
    assert_eq!(s.waiting[0].unwrap().seq, seq);
    assert!(c.receipt().unwrap().status.is_err());
    assert!(c.receipt().unwrap().status.is_ok());
    for _ in 0..48 {
        audio.process(&mut out);
    }
    let started = c.receipt().unwrap();
    assert_eq!(
        (started.seq, started.frame, started.status),
        (seq, 24_128, Ok(()))
    );
}

#[test]
fn old_reference_motion_cannot_cancel_a_new_matching_request() {
    let (mut client, mut audio, _r) = pair_loaded();
    let mut buffer = [Frame::default(); 128];
    client.send(event(0, Action::Play(true))).unwrap();
    audio.process(&mut buffer);
    let stamp = client.latest().unwrap().stamps[0];
    client.receipt();
    let old = client.send(launch(stamp)).unwrap();
    audio.process(&mut buffer);
    client
        .send(Event {
            protect: false,
            ..event(0, Action::Seek(23_700.))
        })
        .unwrap();
    let fresh = client.send(launch(stamp)).unwrap();
    audio.process(&mut buffer);
    assert_eq!(client.latest().unwrap().waiting[0].unwrap().seq, fresh);
    audio.process(&mut buffer);
    audio.process(&mut buffer);
    let results: Vec<_> = std::iter::from_fn(|| client.receipt()).collect();
    assert!(results.iter().any(|r| r.seq == old && r.status.is_err()));
    assert!(
        results
            .iter()
            .any(|r| r.seq == fresh && r.status.is_ok() && r.frame == 684)
    );
}

#[test]
fn unsupported_key_lock_never_changes_direct_audio_or_starts_a_worker() {
    let (_rec, tap) = Recorder::new(96_000).unwrap();
    let (mut client, mut audio) = pair(96_000, Epoch(1), true, tap);
    let mut out = [Frame::default(); 512];
    client.load(plan(0, 1)).unwrap();
    audio.process(&mut out);
    client.retire();
    let why = client.send(event(0, Action::KeyLock(true))).unwrap_err();
    assert!(why.contains("48 kHz"));
    client.send(event(0, Action::Play(true))).unwrap();
    audio.process(&mut out);
    let s = client.latest().unwrap().state.decks[0];
    assert_eq!(s.key_status, why);
    assert!(!s.key_ready && !s.key_active && !s.key_lock);
    assert_eq!(s.pos, 256.);
    assert!(out[511].master[0] > 0.);
}

#[test]
#[ignore = "Rubber Band 4 natif, deux workers, aucun périphérique audio"]
fn native_key_workers_share_no_clocks_or_audio_and_survive_gestures() {
    use genvirtual_dj::pitch::qualification;
    use std::{
        thread,
        time::{Duration, Instant},
    };
    for rate in [44_100, 48_000] {
        let (_rec, tap) = Recorder::new(rate).unwrap();
        let (mut client, mut audio) = pair(rate, Epoch(1), true, tap);
        let mut out = [Frame::default(); 256];
        let source_rates = [48_000, 44_100];
        let speeds = [0.75, 1.25];
        let marks = [37, 2_653, 5_047];
        let start = 0.25;
        let end = 7_111.75;
        for deck in 0..2 {
            let mut pcm = vec![[0.; 2]; 48_000];
            for i in marks {
                pcm[i][deck] = 0.8;
            }
            let source = Source::from_samples(pcm, source_rates[deck], 120.);
            client
                .load(Plan {
                    source,
                    ..plan(deck, 1)
                })
                .unwrap();
        }
        audio.process(&mut out);
        client.retire();
        client.retire();
        let timeout = Instant::now() + Duration::from_secs(8);
        while qualification(rate).is_none() {
            assert!(Instant::now() < timeout);
            thread::sleep(Duration::from_millis(5));
        }
        let report = qualification(rate).unwrap();
        assert!(report.available, "{} {}", report.reason, report.detail);
        client.send(event(1, Action::Pfl(true))).unwrap();
        for (deck, speed) in speeds.into_iter().enumerate() {
            for a in [
                Action::Speed(speed),
                Action::Range { start, end },
                Action::KeyLock(true),
            ] {
                client.send(event(deck, a)).unwrap();
            }
        }
        let callback = |audio: &mut Processor, buffer: &mut [Frame]| {
            COUNTS.set(Some((0, 0)));
            audio.process(buffer);
            let counts = COUNTS.replace(None);
            assert_eq!(counts, Some((0, 0)));
        };
        loop {
            callback(&mut audio, &mut out);
            let s = client.latest().unwrap().state;
            if s.decks.iter().all(|d| d.key_buffer >= 11_000) {
                break;
            }
            assert!(Instant::now() < timeout, "préparation {s:?}");
            thread::sleep(Duration::from_millis(2));
        }
        for r in std::iter::from_fn(|| client.receipt()) {
            assert!(r.status.is_ok(), "{r:?}");
        }
        for d in 0..2 {
            client.send(event(d, Action::Play(true))).unwrap();
        }
        let mut frames = Vec::new();
        let mut reserve_min = u32::MAX;
        for _ in 0..124 {
            callback(&mut audio, &mut out);
            let state = client.latest().unwrap().state;
            for d in state.decks {
                assert!(
                    d.key_active && d.key_fallbacks == 0 && d.underruns == 0,
                    "{d:?}"
                );
                reserve_min = reserve_min.min(d.key_buffer);
            }
            frames.extend_from_slice(&out);
            thread::sleep(Duration::from_secs_f64(out.len() as f64 / rate as f64));
        }
        let mut max_error = 0_u64;
        for deck in 0..2 {
            for cycle in 0..3 {
                for mark in marks {
                    let source_pos = cycle as f64 * (end - start) + mark as f64 - start;
                    let exact = source_pos * f64::from(rate)
                        / (speeds[deck] * f64::from(source_rates[deck]));
                    let expected = exact.round() as usize;
                    let mut peak = (0., 0);
                    for (i, frame) in frames.iter().enumerate().skip(expected - 16).take(33) {
                        let value = if deck == 0 {
                            frame.master[0]
                        } else {
                            frame.phones[1]
                        };
                        if value.abs() > peak.0 {
                            peak = (value.abs(), i);
                        }
                    }
                    let error = expected.abs_diff(peak.1) as u64;
                    assert!(
                        peak.0 > 0.001 && error <= 1,
                        "{rate} Hz, platine {deck}, tour {cycle}, repère {mark}, cible {expected}, crête {peak:?}"
                    );
                    max_error = max_error.max(error);
                }
            }
        }
        println!(
            "{rate} Hz, deux platines, réserve minimale {reserve_min}, écart maximal {max_error} trame(s)"
        );
        let before = client.latest();
        assert!(before.is_none());
        client.send(event(1, Action::Scratch(600.))).unwrap();
        client.send(event(0, Action::Nudge(0.2))).unwrap();
        callback(&mut audio, &mut out);
        let s = client.latest().unwrap().state;
        assert!(s.decks.iter().all(|d| d.key_lock && !d.key_active));
        client.send(event(1, Action::Scratch(-1.))).unwrap();
        client.send(event(0, Action::Nudge(0.))).unwrap();
        for _ in 0..100 {
            callback(&mut audio, &mut out);
            if client
                .latest()
                .unwrap()
                .state
                .decks
                .iter()
                .all(|d| d.key_active)
            {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        callback(&mut audio, &mut out);
        assert!(
            client
                .latest()
                .unwrap()
                .state
                .decks
                .iter()
                .all(|d| d.key_active)
        );
        client.stop();
        client.load(plan(1, 2)).unwrap();
        callback(&mut audio, &mut out);
        callback(&mut audio, &mut out);
        let s = client.latest().unwrap().state;
        assert!(
            s.decks
                .iter()
                .all(|d| !d.key_lock && !d.key_active && d.key_buffer == 0)
        );
        assert!(
            out.iter()
                .all(|f| f.master == [0.; 2] && f.phones == [0.; 2])
        );
    }
}

/// 22 MiB temporary stereo file, disposed with this test's private directory.
/// Wall-clock pacing and callback cost are independent measurements. This is
/// the real processor and take writer but does not open a sound device.
#[test]
#[ignore = "60 secondes réelles, Rubber Band 4, aucun périphérique audio"]
fn paced_minute_two_key_workers_preview_fx_and_lossless_recording() {
    use genvirtual_dj::pitch::qualification;
    use std::{
        thread,
        time::{Duration, Instant},
    };
    const RATE: u32 = 48_000;
    const QUANTUM: usize = 128;
    const N: usize = RATE as usize * 60 / QUANTUM;
    let (recorder, tap) = Recorder::new(RATE).unwrap();
    let (mut client, mut audio) = pair(RATE, Epoch(1), true, tap);
    let mut buffer = [Frame::default(); QUANTUM];
    let deadline = Instant::now() + Duration::from_secs(12);
    for deck in 0..3 {
        let tone = [373., 571., 1703.][deck];
        let samples = (0..RATE * 2)
            .map(|i| {
                let at = std::f64::consts::TAU * f64::from(i) / f64::from(RATE);
                let pulse = if i % 12_000 == 1303 { 0.4 } else { 0. };
                [
                    pulse + 0.16 * (tone * at).sin() as f32,
                    0.12 * ((tone + 6.) * at).cos() as f32,
                ]
            })
            .collect();
        client
            .load(Plan {
                epoch: Epoch(1),
                generation: Generation(1),
                deck,
                source: Source::from_samples(samples, RATE, 120.),
                replace: None,
            })
            .unwrap();
    }
    audio.process(&mut buffer);
    for _ in 0..3 {
        assert!(client.retire().unwrap().rejected.is_none());
    }
    while qualification(RATE).is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        qualification(RATE).unwrap().available,
        "{:?}",
        qualification(RATE)
    );
    for d in 0..3 {
        client.send(event(d, Action::Loop(4.))).unwrap();
        if d < 2 {
            for action in [
                Action::Speed([0.75, 1.25][d]),
                Action::KeyLock(true),
                Action::Fx([1, 3][d], 0.35),
                Action::Eq(1, 0.8),
                Action::Filter(0.1),
            ] {
                client.send(event(d, action)).unwrap();
            }
        }
    }
    client.send(event(0, Action::Cross(0.5))).unwrap();
    loop {
        audio.process(&mut buffer);
        while let Some(r) = client.receipt() {
            assert!(r.status.is_ok(), "{r:?}");
        }
        let s = client.latest().unwrap().state;
        if s.decks.iter().all(|d| d.key_buffer >= 11_000) {
            break;
        }
        assert!(Instant::now() < deadline, "préparation {s:?}");
        thread::sleep(Duration::from_millis(3));
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("master.wav");
    let mut expected = Vec::<u32>::with_capacity(N * QUANTUM * 2);
    let mut cost = Vec::with_capacity(N);
    let mut schedule_misses = 0;
    let mut min_reserve = [u32::MAX; 2];
    let mut locked = [0; 2];
    let mut missing = [0; 3];
    let mut fallbacks = [0; 2];
    let period = Duration::from_secs_f64(QUANTUM as f64 / f64::from(RATE));
    recorder.start(path.clone()).unwrap();
    while !recorder.running() {
        assert!(Instant::now() < deadline && recorder.active());
        thread::sleep(Duration::from_millis(1));
    }
    for deck in 0..3 {
        client.send(event(deck, Action::Play(true))).unwrap();
    }
    let zero = Instant::now();
    for n in 1..=N {
        let target = zero + Duration::from_secs_f64((n * QUANTUM) as f64 / f64::from(RATE));
        COUNTS.set(Some((0, 0)));
        let tick = Instant::now();
        audio.process(&mut buffer);
        let done = Instant::now();
        let counts = COUNTS.replace(None);
        assert_eq!(counts, Some((0, 0)));
        cost.push((done - tick).as_nanos() as u64);
        schedule_misses += usize::from(done > target);
        while let Some(r) = client.receipt() {
            assert!(r.status.is_ok(), "{r:?}");
        }
        let s = client.latest().unwrap().state;
        assert!(s.preview.playing);
        missing[2] = s.preview.underruns;
        for (i, d) in s.decks.iter().enumerate() {
            min_reserve[i] = min_reserve[i].min(d.key_buffer);
            locked[i] += usize::from(d.key_active);
            missing[i] = d.underruns;
            fallbacks[i] = d.key_fallbacks;
        }
        for f in &buffer {
            expected.extend(f.master.map(f32::to_bits));
        }
        if let Some(wait) = target.checked_duration_since(Instant::now()) {
            thread::sleep(wait);
        }
    }
    let elapsed = zero.elapsed();
    recorder.stop();
    let recorded = recorder
        .results
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    cost.sort_unstable();
    let q = |permille: usize| cost[(N * permille).div_ceil(1000) - 1] as f64 / 1000.;
    let over = cost
        .iter()
        .filter(|&&c| c > period.as_nanos() as u64)
        .count();
    let report = recorder.report();
    let stats = serde_json::json!({
        "rate": RATE, "quantum":QUANTUM, "blocks":N, "debug":cfg!(debug_assertions),
        "seconds": elapsed.as_secs_f64(), "deadline_us": period.as_secs_f64()*1e6,
        "callback_us":{"p50":q(500),"p95":q(950),"p99":q(990),"p99.9":q(999),"max":q(1000)},
        "callbacks_over_budget":over, "paced_deadline_misses":schedule_misses,
        "key_active_blocks":locked,"key_fallbacks":fallbacks,"min_key_buffer":min_reserve,
        "underruns":missing,"recording":report
    });
    println!("{stats}");
    assert_eq!(recorded, (N * QUANTUM) as u64);
    assert_eq!(report["accepted"], recorded);
    assert_eq!(report["written"], recorded);
    assert_eq!(report["synced"], recorded);
    assert_eq!(report["lost"], 0);
    let mut wav = hound::WavReader::open(path).unwrap();
    assert_eq!(wav.duration() as u64, recorded);
    assert!(
        wav.samples::<f32>()
            .map(|x| x.unwrap().to_bits())
            .eq(expected)
    );
    assert_eq!(missing, [0; 3]);
    assert_eq!(locked, [N; 2]);
    assert_eq!(fallbacks, [0; 2]);
    assert!(q(990) <= period.as_secs_f64() * 5e5 && q(999) <= period.as_secs_f64() * 7.5e5);
}

#[test]
#[ignore = "R3 natif, changements de vitesse synchronisés et déconnexion simulée"]
fn native_pitch_waits_for_sync_settling_and_discards_old_session() {
    use genvirtual_dj::pitch::qualification;
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let (_rec, tap) = Recorder::new(48000).unwrap();
    let (mut client, mut audio) = pair(48000, Epoch(1), true, tap);
    let b = plan(1, 1);
    let retired_source = Arc::downgrade(&b.source.pcm);
    client.load(plan(0, 1)).unwrap();
    client.load(b).unwrap();
    let mut buffer = [Frame::default(); 128];
    audio.process(&mut buffer);
    client.retire();
    client.retire();
    let limit = Instant::now() + Duration::from_secs(8);
    while qualification(48000).is_none() {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
    let cycle = |client: &mut Remote, audio: &mut Processor| {
        let mut out = [Frame::default(); 128];
        COUNTS.set(Some((0, 0)));
        audio.process(&mut out);
        let counts = COUNTS.replace(None);
        assert_eq!(counts, Some((0, 0)));
        for f in out {
            assert!(f.master.into_iter().chain(f.phones).all(f32::is_finite));
        }
        let s = client.latest().unwrap();
        for r in std::iter::from_fn(|| client.receipt()) {
            assert!(r.status.is_ok(), "{r:?}");
        }
        s
    };
    let wait = |client: &mut Remote, audio: &mut Processor, playing: bool| {
        let mut s = cycle(client, audio);
        for _ in 0..400 {
            let b = s.state.decks[1];
            if b.key_buffer >= gv_core::KEY_RESERVE && b.key_active == playing {
                return s;
            }
            thread::sleep(Duration::from_millis(3));
            s = cycle(client, audio);
        }
        panic!("Réserve indisponible {:?}", s.state.decks[1]);
    };
    for a in [Action::Lock(true), Action::KeyLock(true)] {
        client.send(event(1, a)).unwrap();
    }
    let s = wait(&mut client, &mut audio, false);
    assert_eq!(s.state.decks[1].speed, 0.9375);
    for d in 0..2 {
        client.send(event(d, Action::Play(true))).unwrap();
    }
    assert!(cycle(&mut client, &mut audio).state.decks[1].key_active);
    client.send(event(0, Action::Speed(1.125))).unwrap();
    let b = cycle(&mut client, &mut audio).state.decks[1];
    assert!(b.key_lock && !b.key_active && b.lock);
    assert_eq!(b.speed, 1.125 * 0.9375);
    wait(&mut client, &mut audio, true);
    for v in [1.4, 0.7] {
        client.send(event(0, Action::Speed(v))).unwrap();
        cycle(&mut client, &mut audio);
        let b = cycle(&mut client, &mut audio).state.decks[1];
        assert!(!b.key_active && b.lock && b.key_lock);
        assert_eq!(b.key_buffer, 0);
        assert!(b.key_status.contains("±25"), "{b:?}");
    }
    client.send(event(0, Action::Speed(1.))).unwrap();
    wait(&mut client, &mut audio, true);
    client.send(event(1, Action::Nudge(0.25))).unwrap();
    let b = cycle(&mut client, &mut audio).state.decks[1];
    assert!(!b.key_active && b.key_lock && b.lock && b.key_status.contains("geste"));
    client.send(event(1, Action::Nudge(0.))).unwrap();
    let state = wait(&mut client, &mut audio, true).state;
    let [a, b] = state.decks;
    assert!((a.beat.unwrap() - b.beat.unwrap()).abs() < 1. / 22_500.);
    assert_eq!(b.key_fallbacks, 0);
    audio.lose_phones();
    let s = cycle(&mut client, &mut audio);
    assert!(!s.state.independent && s.state.decks[1].key_active);
    assert_eq!(s.phones, [0.; 2]);
    // Match Session's destruction order, while the worker still has
    // prefetched frames and an Arc to the last track.
    drop(audio);
    drop(client);
    assert!(retired_source.upgrade().is_none());
    let (_rec2, tap) = Recorder::new(48_000).unwrap();
    let (mut fresh, mut processor) = pair(48000, Epoch(2), false, tap);
    fresh
        .load(Plan {
            epoch: Epoch(2),
            ..plan(1, 1)
        })
        .unwrap();
    assert!(fresh.send(event(1, Action::KeyLock(true))).is_err());
    let b = cycle(&mut fresh, &mut processor).state.decks[1];
    assert_eq!(b.pos, 0.);
    assert!(b.key_ready && !b.key_lock && !b.key_active && !b.playing);
}

#[test]
fn quantized_hot_cue_is_bound_to_the_observed_marker() {
    let (mut client, mut audio, _r) = pair_loaded();
    for a in [Action::SetHot(0), Action::Seek(512.)] {
        client.send(event(1, a)).unwrap();
    }
    client.send(event(0, Action::Play(true))).unwrap();
    let mut buffer = [Frame::default(); 128];
    audio.process(&mut buffer);
    while client.receipt().is_some() {}
    let reference = client.latest().unwrap().stamps[0];
    let seq = client
        .send(Event {
            action: Action::Hot(0),
            ..launch(reference)
        })
        .unwrap();
    audio.process(&mut buffer);
    assert_eq!(client.latest().unwrap().waiting[0].unwrap().seq, seq);
    client.send(event(1, Action::SetHot(0))).unwrap();
    audio.process(&mut buffer);
    assert!(client.latest().unwrap().pending[1].is_none());
    let replies: Vec<_> = std::iter::from_fn(|| client.receipt()).collect();
    let err = replies
        .iter()
        .find(|r| r.seq == seq)
        .unwrap()
        .status
        .unwrap_err();
    assert!(err.contains("Repère"));
}

#[test]
fn guarded_adoption_cannot_replace_a_muted_deck_during_a_gesture() {
    for action in [Action::Nudge(-0.15), Action::Scratch(360.)] {
        let (mut c, mut audio, _r) = pair_loaded();
        c.send(event(1, action)).unwrap();
        let mut out = [Frame::default(); 128];
        audio.process(&mut out);
        assert!(c.receipt().unwrap().status.is_ok());
        c.load_checked(plan(1, 2), true).unwrap();
        audio.process(&mut out);
        assert!(c.retire().unwrap().rejected.is_some());
        assert_eq!(c.latest().unwrap().stamps[1].generation, Generation(1));
    }
}

#[test]
fn the_exclusive_out_edge_is_not_a_beat_inside_a_loop() {
    let (mut c, mut audio, _r) = pair_loaded();
    c.send(event(
        0,
        Action::Range {
            start: 23_996.,
            end: 24_000.,
        },
    ))
    .unwrap();
    c.send(event(0, Action::Play(true))).unwrap();
    let mut out = [Frame::default(); 128];
    audio.process(&mut out);
    while c.receipt().is_some() {}
    let reference = c.latest().unwrap().stamps[0];
    c.send(launch(reference)).unwrap();
    audio.process(&mut out);
    assert!(
        c.receipt()
            .unwrap()
            .status
            .unwrap_err()
            .contains("Aucun temps")
    );
    assert!(!c.latest().unwrap().state.decks[1].playing);
}

#[test]
fn mix_priority_releases_have_receipts_at_all_queue_depths() {
    for count in [0, 31, 32, 255, 256] {
        let (mut c, mut audio, _r) = pair_loaded();
        let mut block = [Frame::default(); 128];
        c.send(event(1, Action::Cue(true))).unwrap();
        audio.process(&mut block);
        assert!(c.receipt().unwrap().status.is_ok());
        let s = c.latest().unwrap();
        assert!(s.held[1]);
        for _ in 0..count {
            c.send(event(0, Action::Fader(0.7))).unwrap();
        }
        let release = c.send(event(1, Action::Cue(false))).unwrap();
        COUNTS.set(Some((0, 0)));
        audio.process(&mut block);
        let counts = COUNTS.replace(None);
        assert_eq!(counts, Some((0, 0)));
        let released = c.latest().unwrap();
        assert!(!released.held[1] && !released.state.decks[1].playing);
        for _ in 0..8 {
            audio.process(&mut block);
        }
        let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
        assert_eq!(replies.len(), count + 1);
        let release_reply = replies.iter().find(|r| r.seq == release).unwrap();
        assert_eq!(release_reply.status, Ok(()));
        assert_eq!(release_reply.frame, s.state.frame);
        assert!(!c.latest().unwrap().state.decks[1].playing);
    }
}

#[test]
fn mix_queued_gestures_cannot_outlive_their_owner_or_a_stop() {
    for (down, up) in [
        (Action::Cue(true), Action::Cue(false)),
        (Action::Scratch(64_000.), Action::Scratch(-1.)),
        (Action::Nudge(0.3), Action::Nudge(0.)),
    ] {
        let (mut c, mut audio, _r) = pair_loaded();
        let mut out = [Frame::default(); 128];
        for _ in 0..255 {
            c.send(event(0, Action::Fader(0.8))).unwrap();
        }
        let midi = GestureId(1);
        let press = c.send_from(event(1, down), midi).unwrap();
        let end = c.send_from(event(1, up), midi).unwrap();
        for _ in 0..8 {
            audio.process(&mut out);
        }
        let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
        assert_eq!(replies.len(), 257);
        assert!(
            replies
                .iter()
                .any(|r| r.seq == press && r.status == Err("Geste déjà relâché"))
        );
        assert!(
            replies
                .iter()
                .any(|r| r.seq == end && r.frame == 128 && r.status.is_ok())
        );
        let snapshot = c.latest().unwrap();
        assert!(!snapshot.state.decks[1].playing && !snapshot.held[1]);
        assert_eq!(snapshot.state.decks[1].pos, 0.);
        c.send_from(event(1, down), midi).unwrap();
        c.stop();
        c.send_from(event(1, Action::Cue(true)), midi).unwrap();
        audio.process(&mut out);
        assert!(c.receipt().unwrap().status.is_err());
        assert!(c.receipt().unwrap().status.is_ok());
        assert!(c.latest().unwrap().held[1]);
        let stop = c.send(event(1, Action::Stop)).unwrap();
        audio.process(&mut out);
        let ack = c.receipt().unwrap();
        assert_eq!((ack.seq, ack.status), (stop, Ok(())));
        assert!(!c.latest().unwrap().held[1]);
    }
}

#[test]
fn mix_repeated_edges_reserve_a_credit_for_every_active_origin() {
    let (mut c, mut audio, _r) = pair_loaded();
    let mut out = [Frame::default(); 128];
    let midi = GestureId(1);
    c.send_from(event(1, Action::Cue(true)), midi).unwrap();
    audio.process(&mut out);
    assert!(c.latest().unwrap().held[1]);
    let mut accepted = 1;
    for _ in 0..256 {
        if c.send(event(0, Action::Scratch(-1.))).is_err() {
            break;
        }
        accepted += 1;
    }
    assert!(accepted > 1 && accepted < 257);
    c.send_from(event(1, Action::Cue(false)), midi).unwrap();
    audio.process(&mut out);
    assert!(!c.latest().unwrap().held[1]);
    assert_eq!(std::iter::from_fn(|| c.receipt()).count(), accepted + 1);
}

#[test]
fn mix_targeted_cancellation_does_not_consume_a_replacement_or_pause_a_deck() {
    let (mut c, mut audio, _r) = before_launch(23_488.);
    let mut out = [Frame::default(); 128];
    let first = c.send(against_a(Action::Launch { bar: true })).unwrap();
    audio.process(&mut out);
    let stamp = c.latest().unwrap().stamps[1];
    let cancelled = c.cancel_launch(stamp, first).unwrap();
    let next = c.send(against_a(Action::Launch { bar: false })).unwrap();
    audio.process(&mut out);
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert!(
        replies
            .iter()
            .any(|r| r.seq == first && r.status == Err(LAUNCH_CANCELLED))
    );
    assert!(
        replies
            .iter()
            .any(|r| r.seq == cancelled && r.status.is_ok())
    );
    c.cancel_launch(stamp, first).unwrap();
    audio.process(&mut out);
    assert!(c.receipt().unwrap().status.is_err());
    assert!(
        c.latest()
            .unwrap()
            .waiting
            .iter()
            .flatten()
            .any(|q| q.seq == next)
    );
    audio.process(&mut out);
    audio.process(&mut out);
    assert_eq!(c.receipt().unwrap().seq, next);
    c.cancel_launch(stamp, next).unwrap();
    audio.process(&mut out);
    let late = c.receipt().unwrap();
    assert!(late.status.is_err() && late.state.playing);
    assert!(c.latest().unwrap().state.decks[1].playing);
}

#[test]
fn mix_split_block_retains_transients_on_both_sides_of_the_beat() {
    for impulse in [0, 63, 64, 127] {
        let render = |split: bool| {
            let (_rec, tap) = Recorder::new(48_000).unwrap();
            let (mut c, mut audio) = pair(48_000, Epoch(1), true, tap);
            let mut pcm = vec![[0.; 2]; 48_000];
            pcm[24_000 - 64 + impulse] = [0.5, -0.75];
            c.load(Plan {
                source: Source::from_samples(pcm, 48_000, 120.),
                ..plan(0, 1)
            })
            .unwrap();
            c.load(plan(1, 1)).unwrap();
            c.send(event(0, Action::Seek(24_000. - 64. - 512.)))
                .unwrap();
            c.send(event(0, Action::Play(true))).unwrap();
            c.send(event(0, Action::Pfl(true))).unwrap();
            audio.process(&mut [Frame::default(); 512]);
            c.latest();
            if split {
                c.send(against_a(Action::Fader(0.5))).unwrap();
            }
            let mut out = [Frame::default(); 128];
            audio.process(&mut out);
            let s = c.latest().unwrap();
            if split {
                assert_eq!(s.state.decks[1].fader, 0.5);
            }
            assert!(s.channels[0][0] > 0.25 && s.channels[0][1] > 0.45);
            assert_eq!(s.channels[0], s.state.decks[0].peak);
            (s.channels, out.map(|f| (f.master, f.phones)))
        };
        assert_eq!(render(false), render(true));
    }
}

// Long virtual PCM keeps the transfer and its failure cases independent of
// the size of the test machine's page cache and any external decoder.
struct PreviewSignal {
    hole: Option<usize>,
}
impl gv_core::Pcm for PreviewSignal {
    fn get(&self, frame: usize) -> Option<gv_core::Stereo> {
        (self.hole != Some(frame) && frame < 800_000).then_some([0.0625, 0.1875])
    }
}
fn preview_source(rate: u32, hole: Option<usize>) -> Source {
    let mut cues = [None; 8];
    cues[3] = Some(88_192.25);
    Source {
        rate,
        len: 800_000,
        pcm: Arc::new(PreviewSignal { hole }),
        bpm: 132.,
        first: 12.,
        cues,
        map: None,
    }
}

fn transfer_pair(rate: u32) -> (Remote, Processor, Recorder) {
    let (mut client, mut audio, recorder) = pair_loaded();
    client
        .load(Plan {
            epoch: Epoch(1),
            deck: 2,
            generation: Generation(1),
            source: preview_source(rate, None),
            replace: None,
        })
        .unwrap();
    audio.process(&mut [Frame::default(); 128]);
    assert!(client.retire().unwrap().rejected.is_none());
    (client, audio, recorder)
}

fn transfer_plan(deck: usize, rate: u32) -> Plan {
    Plan {
        epoch: Epoch(1),
        deck,
        generation: Generation(2),
        source: preview_source(rate, None),
        replace: None,
    }
}

#[test]
fn mix_transfer_pins_the_displayed_frame_and_preserves_every_output_bit() {
    for (rate, deck) in [(48_000, 1), (44_100, 0)] {
        let render = |transfer: bool| {
            let (mut c, mut audio, _r) = transfer_pair(rate);
            let live = 1 - deck;
            let position = f64::from(rate) * 15. + 0.375;
            for (i, action) in [
                (0, Action::Pfl(true)),
                (1, Action::Pfl(true)),
                (live, Action::Play(true)),
                (live, Action::Cross(live as f32)),
                (deck, Action::Fader(0.625)),
                (deck, Action::Gain(1.25)),
                (2, Action::Seek(position - 512. * f64::from(rate) / 48_000.)),
                (2, Action::Play(true)),
            ] {
                c.send(event(i, action)).unwrap();
            }
            let mut out = [Frame::default(); 512];
            audio.process(&mut out);
            while let Some(r) = c.receipt() {
                assert!(r.status.is_ok());
            }
            let click = c.latest().unwrap();
            assert_eq!(click.state.preview.pos, position);
            let guard = TransferGuard::new(&click, deck, click.state.preview.pos).unwrap();
            // The producer normally reserves the target generation before
            // dispatching its decode ticket. This is not a revocation.
            c.invalidate(deck, Generation(2));
            let mut remain = 24_000;
            while remain > 0 {
                let n = remain.min(128);
                audio.process(&mut out[..n]);
                remain -= n;
                let s = c.latest().unwrap();
                guard.validate(&s).unwrap();
            }
            if transfer {
                c.transfer(transfer_plan(deck, rate), guard).unwrap();
            }
            COUNTS.set(Some((0, 0)));
            audio.process(&mut out);
            let counts = COUNTS.replace(None);
            assert_eq!(counts, Some((0, 0)));
            let converted = c.latest().unwrap();
            let d = converted.state.decks[deck];
            assert!(converted.state.preview.playing);
            assert!(converted.state.preview.pos > position + 22_000.);
            assert!(converted.state.decks.iter().all(|d| d.pfl));
            assert_eq!((d.fader, d.gain), (0.625, 1.25));
            if transfer {
                let ack = c.retire_visible(&converted).unwrap();
                assert_eq!(ack.rejected, None);
                assert!(ack.old.is_some());
                assert_eq!(converted.stamps[deck].generation, Generation(2));
                assert_eq!((d.pos, d.cue, d.playing), (position, position, false));
                assert_eq!(d.cues[3], Some(88_192.25));
                assert_eq!(d.loop_range, None);
                assert!(guard.validate(&converted).is_err());
            }
            let bits = |f: Frame| (f.master.map(f32::to_bits), f.phones.map(f32::to_bits));
            let mut witness = out.map(bits).to_vec();
            c.send(event(2, Action::PreviewStop)).unwrap();
            audio.process(&mut out);
            assert!(c.receipt().unwrap().status.is_ok());
            witness.extend(out.map(bits));
            let stopped = c.latest().unwrap();
            assert!(!stopped.state.preview.playing);
            assert!(stopped.state.decks.iter().all(|d| d.pfl));
            assert!(out[511].phones[live].abs() > 0.);
            if transfer {
                for down in [true, false] {
                    c.send(Event {
                        stamp: converted.stamps[deck],
                        ..event(deck, Action::Cue(down))
                    })
                    .unwrap();
                    audio.process(&mut out);
                    let ack = c.receipt().unwrap();
                    assert!(ack.status.is_ok());
                    assert_eq!((ack.state.playing, ack.state.pos), (down, position));
                }
            }
            witness
        };
        assert_eq!(render(true), render(false));
    }
}

#[test]
fn mix_transfer_invalidations_and_same_block_commands_preserve_the_old_reader() {
    for cause in 0..12 {
        let (mut c, mut audio, _r) = transfer_pair(48_000);
        let mut out = [Frame::default(); 128];
        let before = c.latest().unwrap();
        let guard = TransferGuard::new(&before, 1, 4_095.75).unwrap();
        let mut candidate = transfer_plan(1, 48_000);
        if cause == 0 {
            candidate.source = preview_source(48_000, Some(4_103));
        }
        let pcm = candidate.source.pcm.clone();
        c.transfer(candidate, guard).unwrap();
        match cause {
            0 => (),
            1 => c.stop(),
            2 => c.revoke_transfer(1),
            3 => c.invalidate(1, Generation(3)),
            4 => c.invalidate(2, Generation(2)),
            5 => audio.lose_phones(),
            6 => {
                c.send(event(1, Action::Cue(true))).unwrap();
            }
            7 => {
                c.send(event(2, Action::Seek(200.))).unwrap();
            }
            8 => {
                c.send(event(0, Action::Lock(true))).unwrap();
            }
            9 => {
                c.send(event(2, Action::PreviewStop)).unwrap();
            }
            10 => {
                c.send(event(1, Action::LoopIn)).unwrap();
            }
            _ => {
                for _ in 0..255 {
                    c.send(event(0, Action::Fader(0.4))).unwrap();
                }
                c.send(event(1, Action::Play(true))).unwrap();
            }
        }
        COUNTS.set(Some((0, 0)));
        audio.process(&mut out);
        let counts = COUNTS.replace(None);
        assert_eq!(counts, Some((0, 0)));
        let ack = c.retire().unwrap();
        assert!(ack.rejected.is_some(), "cause {cause}");
        assert!(Arc::ptr_eq(&pcm, &ack.old.unwrap().pcm));
        let s = c.latest().unwrap();
        assert_eq!(s.stamps[1], before.stamps[1]);
        assert_eq!(s.state.decks[1].cues, before.state.decks[1].cues);
        if cause == 6 {
            assert!(s.held[1]);
        } else {
            assert_eq!(s.state.decks[1].pos, before.state.decks[1].pos);
        }
        if cause == 8 {
            assert!(s.state.decks[0].lock);
        }
        if cause == 11 {
            for _ in 0..7 {
                audio.process(&mut out);
            }
            assert!(c.latest().unwrap().state.decks[1].playing);
        }
        while let Some(r) = c.receipt() {
            assert!(r.status.is_ok(), "{cause}: {r:?}");
        }
    }
}

#[test]
fn mix_transfer_rejects_stale_display_after_a_round_trip_and_guards_both_clocks() {
    let (mut c, mut audio, _r) = transfer_pair(48_000);
    let s = c.latest().unwrap();
    for frame in [-1., 800_000., f64::INFINITY, f64::NAN] {
        assert!(TransferGuard::new(&s, 1, frame).is_err());
    }
    assert!(TransferGuard::new(&s, 2, 0.).is_err());
    let mut block = [Frame::default(); 512];
    for i in [2, 1] {
        audio.process(&mut block);
        let before = c.latest().unwrap();
        let old = TransferGuard::new(&before, 1, 100.).unwrap();
        c.send(event(i, Action::Seek(2_000.))).unwrap();
        c.send(event(i, Action::Seek(0.))).unwrap();
        audio.process(&mut block);
        let moved = c.latest().unwrap();
        assert_eq!(before.state.preview.pos, moved.state.preview.pos);
        assert_eq!(before.state.decks[1].pos, moved.state.decks[1].pos);
        assert!(old.validate(&moved).is_err());
        assert!(TransferGuard::new(&moved, 1, 0.).is_ok());
    }
    c.send(event(0, Action::Play(true))).unwrap();
    audio.process(&mut block);
    c.send(against_a(Action::Launch { bar: true })).unwrap();
    audio.process(&mut block);
    let s = c.latest().unwrap();
    assert!(TransferGuard::new(&s, 0, 0.).is_err());
    assert!(
        TransferGuard::new(&s, 1, 0.)
            .unwrap_err()
            .contains("attente")
    );
}

#[test]
fn mix_transfer_checks_loop_gestures_and_both_follow_directions() {
    for (deck, action) in [
        (0, Action::Lock(true)),
        (1, Action::Lock(true)),
        (1, Action::LoopIn),
        (1, Action::Loop(4.)),
        (1, Action::Cue(true)),
        (1, Action::Scratch(1_000.)),
        (1, Action::Nudge(0.1)),
        (1, Action::Play(true)),
    ] {
        let (mut c, mut audio, _r) = transfer_pair(48_000);
        c.send(event(1, Action::Fader(0.))).unwrap();
        c.send(event(deck, action)).unwrap();
        audio.process(&mut [Frame::default(); 512]);
        while let Some(r) = c.receipt() {
            assert!(r.status.is_ok());
        }
        let s = c.latest().unwrap();
        assert!(TransferGuard::new(&s, 1, 0.).is_err(), "{deck}: {action:?}");
    }
}

#[test]
fn mix_cue_handoff_preserves_position_but_a_fresh_press_restarts() {
    let (mut c, mut audio, _r) = pair_loaded();
    let mut out = [Frame::default(); 128];
    let mouse = GestureId(2);
    c.send_from(event(1, Action::Cue(true)), mouse).unwrap();
    audio.process(&mut out);
    assert_eq!(c.latest().unwrap().state.decks[1].pos, 128.);
    c.send(event(1, Action::Cue(true))).unwrap();
    c.send_from(event(1, Action::Cue(false)), mouse).unwrap();
    audio.process(&mut out);
    let held = c.latest().unwrap();
    assert!(held.held[1]);
    assert_eq!(held.state.decks[1].pos, 256.);
    c.send(event(1, Action::Cue(false))).unwrap();
    c.send(event(1, Action::Cue(true))).unwrap();
    audio.process(&mut out);
    let fresh = c.latest().unwrap();
    assert!(fresh.held[1]);
    assert_eq!(fresh.state.decks[1].pos, 128.);
    let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
    assert_eq!(replies.len(), 5);
    assert!(replies.iter().all(|r| r.status.is_ok()));
}

#[test]
fn mix_transfer_to_empty_deck_and_first_sample_with_stopped_preview() {
    let (_rec, tap) = Recorder::new(48_000).unwrap();
    let (mut c, mut audio) = pair(48_000, Epoch(1), true, tap);
    let mut preview = transfer_plan(2, 48_000);
    preview.generation = Generation(1);
    c.load(preview).unwrap();
    let mut out = [Frame::default(); 512];
    c.send(event(2, Action::Play(true))).unwrap();
    audio.process(&mut out);
    assert!(c.retire().unwrap().rejected.is_none());
    assert!(c.receipt().unwrap().status.is_ok());
    let playing = c.latest().unwrap();
    let stale = TransferGuard::new(&playing, 1, playing.state.preview.pos).unwrap();
    c.send(event(2, Action::PreviewStop)).unwrap();
    audio.process(&mut out);
    assert!(c.receipt().unwrap().status.is_ok());
    c.send(event(2, Action::Seek(0.))).unwrap();
    audio.process(&mut out);
    let paused = c.latest().unwrap();
    assert!(stale.validate(&paused).is_err());
    assert!(!paused.state.preview.playing);
    let guard = TransferGuard::new(&paused, 1, paused.state.preview.pos).unwrap();
    assert_eq!(guard.target.generation, Generation(0));
    let mut first = transfer_plan(1, 48_000);
    first.generation = Generation(1);
    c.transfer(first, guard).unwrap();
    COUNTS.set(Some((0, 0)));
    audio.process(&mut out);
    let counts = COUNTS.replace(None);
    assert_eq!(counts, Some((0, 0)));
    let ack = c.retire().unwrap();
    assert!(ack.rejected.is_none() && ack.old.is_none());
    let s = c.latest().unwrap();
    let target = s.state.decks[1];
    assert_eq!((target.pos, target.cue, target.playing), (0., 0., false));
    assert_eq!(s.stamps[1].generation, Generation(1));
    assert!(
        out.iter()
            .all(|f| f.master == [0.; 2] && f.phones == [0.; 2])
    );
}

#[test]
fn mix_stop_blocks_old_edges_and_commands_but_not_the_next_press() {
    for dedicated in [true, false] {
        let (mut c, mut audio, _r) = pair_loaded();
        let mut out = [Frame::default(); 512];
        for i in 0..96 {
            c.send(event(0, Action::Fader(i as f32 / 96.))).unwrap();
        }
        let stale = c.send(event(1, Action::Cue(true))).unwrap();
        let previous_end = c.send(event(1, Action::Cue(false))).unwrap();
        let stopped = if dedicated {
            c.stop();
            None
        } else {
            Some(c.send(event(1, Action::Stop)).unwrap())
        };
        let fresh = c.send(event(1, Action::Cue(true))).unwrap();
        for _ in 0..3 {
            audio.process(&mut out);
            let s = c.latest().unwrap();
            assert!(!s.held[1] && !s.state.decks[1].playing);
            assert!(
                out.iter()
                    .all(|f| f.master == [0.; 2] && f.phones == [0.; 2])
            );
        }
        audio.process(&mut out);
        let s = c.latest().unwrap();
        assert!(s.held[1] && s.state.decks[1].playing);
        let replies: Vec<_> = std::iter::from_fn(|| c.receipt()).collect();
        assert_eq!(replies.len(), 99 + usize::from(stopped.is_some()));
        for seq in [stale, previous_end] {
            assert!(replies.iter().any(|r| r.seq == seq && r.status.is_err()));
        }
        for seq in [Some(fresh), stopped].into_iter().flatten() {
            assert!(replies.iter().any(|r| r.seq == seq && r.status.is_ok()));
        }
        c.send(event(1, Action::Cue(false))).unwrap();
        audio.process(&mut out);
        assert!(!c.latest().unwrap().held[1]);
    }
}
