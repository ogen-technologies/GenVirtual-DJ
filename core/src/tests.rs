use crate::{Action::*, *};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const RATE: u32 = 48_000;

fn track(x: Stereo, len: usize, bpm: f64) -> Source {
    Source::from_samples(vec![x; len], RATE, bpm)
}

fn pair(live: bool) -> Engine {
    let mut e = Engine::new(RATE, live);
    assert!(e.load(0, track([0.25, 0.], 144_000, 120.)).is_none());
    assert!(e.load(1, track([0., -0.5], 144_000, 128.)).is_none());
    e.apply(0, Independent(true)).unwrap();
    e
}

fn run(e: &mut Engine, n: usize) -> Vec<Frame> {
    let mut out = vec![Frame::default(); n];
    e.process_block(&mut out);
    out
}

fn one(e: &mut Engine) -> Frame {
    let mut out = [Frame::default()];
    e.process_block(&mut out);
    out[0]
}

#[test]
fn absolute_grid_keeps_rounded_boundaries_and_detects_overflow() {
    assert_eq!(next_beat(23_415, 0, RATE, 123_000), Some(23_415));
    assert_eq!(next_beat(23_416, 0, RATE, 123_000), Some(46_830));
    assert_eq!(next_beat(1, 200, RATE, 120_000), Some(200));
    assert_eq!(next_beat(u64::MAX, 0, RATE, 123_000), None);
    assert_eq!(next_beat(u64::MAX, u64::MAX, RATE, 123_000), Some(u64::MAX));
    assert_eq!(next_beat(123, 0, 0, 120_000), None);
    assert_eq!(next_beat(123, 0, RATE, 0), None);
    for k in 1..=10_000_u64 {
        let expected = 77 + (k * 60_000 * 44_100).div_ceil(125_119);
        for request in [expected - 1, expected] {
            assert_eq!(next_beat(request, 77, 44_100, 125_119), Some(expected));
        }
    }
}

#[test]
fn oracle_preaccepted_command_at_offset_64_and_four_beat_loop() {
    let mut e = Engine::new(RATE, false);
    let amplitude = 1024. / 32768.;
    for (i, period, bpm, click) in [
        (0, 24_000, 120., [amplitude, 0.]),
        (1, 22_500, 128., [0., -amplitude]),
    ] {
        let mut pcm = vec![[0.; 2]; 384_000];
        for x in pcm.iter_mut().step_by(period) {
            *x = click;
        }
        assert!(e.load(i, Source::from_samples(pcm, RATE, bpm)).is_none());
    }
    e.apply(0, Independent(true)).unwrap();
    e.apply(0, Play(true)).unwrap();
    e.apply(1, Pfl(true)).unwrap();
    let target = next_beat(23_940, 0, RATE, 120_000).unwrap();
    assert_eq!(target, 24_000);
    let start = 23_936;
    let offset = target as usize - start;
    assert_eq!(offset, 64);
    let prefix = run(&mut e, start);
    assert_eq!(prefix[0].master, [amplitude, 0.]);
    let mut block = [Frame::default(); 128];
    e.process_block(&mut block[..offset]);
    assert_eq!(e.state().frame, target);
    e.apply(1, Tempo).unwrap();
    e.apply(1, Loop(4.)).unwrap();
    e.apply(1, Play(true)).unwrap();
    assert_eq!(e.state().decks[1].speed, 0.9375);
    e.process_block(&mut block[offset..]);
    assert!(block[..offset].iter().all(|f| f.phones == [0.; 2]));
    assert_eq!(block[offset].master, [amplitude, 0.]);
    assert_eq!(block[offset].phones, [0., -amplitude]);
    let output = run(&mut e, 96_000 - (128 - offset) - 1);
    assert!(
        output
            .iter()
            .all(|f| f.master[1] == 0. && f.phones[0] == 0.)
    );
    assert_eq!(e.state().decks[1].pos, 90_000. - 0.9375);
    one(&mut e);
    assert_eq!(e.state().decks[1].pos, 0.);
    assert_eq!(one(&mut e).phones, [0., -amplitude]);
    assert!(e.contributes(0));
    assert!(!e.contributes(1));
    e.apply(0, Independent(false)).unwrap();
    assert_eq!(one(&mut e).phones, [0.; 2]);
    assert!(!e.state().decks[1].pfl);
    assert!(e.apply(1, Pfl(true)).is_err());
}

#[test]
fn recall_is_atomic_and_never_moves_the_playing_cursor() {
    let mut e = pair(false);
    e.apply(0, Loop(2.)).unwrap();
    e.apply(0, Play(true)).unwrap();
    run(&mut e, 1200);
    let mut cues = [None; 8];
    cues[3] = Some(2_345.25);
    e.apply(
        0,
        Recall {
            bpm: 123.,
            first: 12.,
            cues,
        },
    )
    .unwrap();
    let state = e.state().decks[0];
    assert_eq!(state.cues, cues);
    assert_eq!(state.pos, 1_200.);
    assert_eq!(state.bpm, 123.);
    assert_eq!(state.loop_beats, 2.);
    cues[1] = Some(144_000.);
    assert!(
        e.apply(
            0,
            Recall {
                bpm: 110.,
                first: 5.,
                cues
            }
        )
        .is_err()
    );
    assert_eq!(e.state().decks[0].bpm, 123.);
    assert_eq!(e.state().decks[0].cues, state.cues);
    e.apply(
        0,
        Grid {
            bpm: 20.,
            first: 0.,
        },
    )
    .unwrap();
    assert_eq!(e.state().decks[0].loop_beats, 0.);
    assert_eq!(e.state().decks[0].pos, 1_200.);
}

#[test]
fn cue_average_pre_fader_and_exact_endpoints() {
    let mut e = pair(false);
    for i in [0, 1] {
        e.apply(i, Play(true)).unwrap();
        e.apply(i, Pfl(true)).unwrap();
    }
    e.apply(1, Fader(0.)).unwrap();
    assert_eq!(one(&mut e).phones, [0.125, -0.25]);
    assert_eq!(one(&mut e).master, [0.25, 0.]);
    e.apply(0, Pfl(false)).unwrap();
    e.apply(0, Blend(0.5)).unwrap();
    assert_eq!(one(&mut e).phones, [0.125, -0.25]);
    e.apply(1, Fader(1.)).unwrap();
    e.apply(0, Cross(1.)).unwrap();
    assert_eq!(one(&mut e).master, [0., -0.5]);
    for i in 0..=100 {
        e.apply(0, Cross(i as f32 * 0.01)).unwrap();
        let [a, b] = one(&mut e).master;
        assert!(((a / 0.25).powi(2) + (b / 0.5).powi(2) - 1.).abs() < 1e-6);
    }
}

#[test]
fn manual_in_out_preserves_fractional_frames_and_does_not_drift() {
    let mut e = pair(false);
    e.apply(0, Speed(0.9375)).unwrap();
    e.apply(0, Seek(1_234.25)).unwrap();
    e.apply(0, Play(true)).unwrap();
    e.apply(0, LoopIn).unwrap();
    assert_eq!(e.state().decks[0].loop_in, Some(1_234.25));
    assert_eq!(e.state().decks[0].loop_beats, 0.);
    run(&mut e, 35);
    e.apply(0, LoopOut).unwrap();
    let initial = e.state().decks[0];
    assert_eq!(initial.pos, 1_234.25);
    assert_eq!(initial.loop_in, Some(initial.pos));
    assert_eq!(initial.loop_beats, 32.8125 / 24_000.);
    assert!(initial.playing);
    assert!(e.contributes(0));
    for _ in 0..70 {
        e.process_block(&mut [Frame::default(); 500]);
    }
    assert_eq!(e.state().decks[0].pos, initial.pos);
    assert_eq!(e.state().frame, 35_035);
    e.apply(
        0,
        Grid {
            bpm: 128.,
            first: 12.,
        },
    )
    .unwrap();
    assert_eq!(e.state().decks[0].loop_beats, 32.8125 / 22_500.);
    run(&mut e, 35);
    assert_eq!(e.state().decks[0].pos, initial.pos);
    e.apply(0, Loop(0.)).unwrap();
    run(&mut e, 35);
    assert_eq!(e.state().decks[0].pos, initial.pos + 32.8125);
    assert_eq!(e.state().decks[0].loop_in, None);
}

#[test]
fn manual_points_require_valid_order_and_do_not_survive_cancellation_or_reload() {
    let mut e = pair(false);
    assert!(e.apply(0, LoopOut).is_err());
    e.apply(0, Seek(300.)).unwrap();
    e.apply(0, LoopIn).unwrap();
    for pos in [300., 240., 300.5] {
        e.apply(0, Seek(pos)).unwrap();
        assert!(e.apply(0, LoopOut).is_err());
        assert_eq!(e.state().decks[0].loop_in, Some(300.));
        assert_eq!(e.state().decks[0].pos, pos);
    }
    e.apply(0, Seek(400.)).unwrap();
    e.apply(0, LoopOut).unwrap();
    assert_eq!(e.state().decks[0].pos, 300.);
    assert!(!e.state().decks[0].playing);
    assert!(!e.contributes(0));
    assert!(e.apply(0, LoopOut).is_err());
    e.apply(0, LoopIn).unwrap();
    e.apply(0, Loop(0.)).unwrap();
    assert_eq!(e.state().decks[0].loop_in, None);
    e.apply(0, Seek(501.)).unwrap();
    assert!(e.apply(0, LoopOut).is_err());
    e.apply(0, LoopIn).unwrap();
    let next = Source::from_samples(vec![[0.; 2]; 40_000], 1_000, 400.);
    assert!(e.load(0, next).is_some());
    assert_eq!(e.state().decks[0].loop_in, None);
    assert!(e.apply(0, LoopOut).is_err());
    e.apply(0, LoopIn).unwrap();
    e.apply(0, Seek(39_000.)).unwrap();
    assert!(e.apply(0, LoopOut).is_err());
    e.apply(0, Stop).unwrap();
    assert_eq!(e.state().decks[0].loop_in, None);
    e.apply(0, Seek(40_000.)).unwrap();
    assert!(e.apply(0, LoopIn).is_err());
}

#[test]
fn manual_out_refuses_unavailable_pages_without_moving_the_audible_head() {
    let mut e = pair(false);
    let pages = Arc::new(Pages(AtomicBool::new(true)));
    let mut src = track([0.; 2], 1, 120.);
    src.len = 2000;
    src.pcm = pages.clone();
    assert!(e.load(0, src).is_some());
    e.apply(0, Play(true)).unwrap();
    e.apply(0, LoopIn).unwrap();
    run(&mut e, 128);
    pages.0.store(false, Ordering::Relaxed);
    assert!(e.apply(0, LoopOut).is_err());
    let d = e.state().decks[0];
    assert!(d.playing);
    assert_eq!(d.pos, 128.);
    assert_eq!(d.loop_in, Some(0.));
    assert_eq!(d.loop_beats, 0.);
    pages.0.store(true, Ordering::Relaxed);
    e.apply(0, LoopOut).unwrap();
    assert_eq!(e.state().decks[0].pos, 0.);
}

#[test]
fn sharp_curve_respects_exact_dead_zones_and_does_not_change_pfl() {
    let mut e = pair(false);
    assert!(!e.state().sharp);
    for i in [0, 1] {
        e.apply(i, Play(true)).unwrap();
    }
    e.apply(1, Pfl(true)).unwrap();
    e.apply(0, Curve(true)).unwrap();
    assert!(e.state().sharp);
    for (x, expected) in [
        (0., [0.25, 0.]),
        (0.02, [0.25, 0.]),
        (0.5, [0.25, -0.5]),
        (0.98, [0., -0.5]),
        (1., [0., -0.5]),
    ] {
        e.apply(0, Cross(x)).unwrap();
        assert_eq!(e.contributes(0), expected[0] != 0.);
        assert_eq!(e.contributes(1), expected[1] != 0.);
        let frame = one(&mut e);
        assert_eq!(frame.master, expected);
        assert_eq!(frame.phones, [0., -0.5]);
    }
    e.apply(0, Cross(0.05)).unwrap();
    assert!((one(&mut e).master[1] + 0.25).abs() < 1e-6);
}

#[test]
fn changing_curve_and_fader_mid_ramp_protects_both_audible_decks() {
    let mut e = pair(true);
    for i in [0, 1] {
        e.apply(i, Play(true)).unwrap();
    }
    e.apply(0, Cross(0.01)).unwrap();
    run(&mut e, 256);
    assert!(e.contributes(1));
    e.apply(0, Curve(true)).unwrap();
    assert!(e.contributes(1));
    run(&mut e, 239);
    assert!(e.contributes(1));
    assert_eq!(one(&mut e).master[1], 0.);
    assert!(!e.contributes(1));
    let mut previous = one(&mut e).master;
    for (action, n) in [
        (Cross(0.5), 100),
        (Curve(false), 75),
        (Curve(true), 47),
        (Cross(1.), 240),
    ] {
        e.apply(0, action).unwrap();
        assert!(e.contributes(0) && e.contributes(1));
        for f in run(&mut e, n) {
            for i in [0, 1] {
                assert!((f.master[i] - previous[i]).abs() < 0.002);
            }
            previous = f.master;
        }
    }
    assert_eq!(previous, [0., -0.25]);
    assert!(!e.contributes(0));
    assert!(e.contributes(1));
}

#[test]
fn master_pcm_is_bit_exact_under_headphone_changes_even_with_ramps_and_fx() {
    let [mut control, mut wet] = [pair(true), pair(true)];
    for e in [&mut control, &mut wet] {
        for d in 0..2 {
            e.apply(d, Play(true)).unwrap();
            e.apply(d, Fx(1, 0.55)).unwrap();
        }
    }
    let mut different_phones = false;
    for i in 0..=100 {
        let x = i as f32 / 100.;
        for e in [&mut control, &mut wet] {
            e.apply(0, Cross(x)).unwrap();
        }
        wet.apply(1, Pfl(i % 3 != 0)).unwrap();
        wet.apply(0, Pfl(i % 5 == 0)).unwrap();
        wet.apply(0, Blend(1. - x)).unwrap();
        wet.apply(0, Headphones(x)).unwrap();
        for (f, g) in run(&mut control, 512).into_iter().zip(run(&mut wet, 512)) {
            assert_eq!(f.master.map(f32::to_bits), g.master.map(f32::to_bits));
            different_phones |= f.phones != g.phones;
        }
    }
    assert!(different_phones);
}

#[test]
fn live_ramps_pause_stop_and_release_the_transport_without_advancing_it() {
    let mut e = pair(true);
    assert!(!e.contributes(0));
    e.apply(0, Play(true)).unwrap();
    assert!(e.contributes(0));
    let start = run(&mut e, 256);
    assert!(start[0].master[0] < 0.01);
    assert_eq!(start[255].master[0], 0.125);
    let paused = e.state().decks[0].pos;
    e.apply(0, Play(false)).unwrap();
    let fade = run(&mut e, 256);
    assert!(fade.windows(2).all(|p| p[0].master[0] >= p[1].master[0]));
    assert_eq!(fade[255].master, [0.; 2]);
    assert_eq!(e.state().decks[0].pos, paused);
    assert!(!e.contributes(0));
    e.apply(0, Play(true)).unwrap();
    e.apply(0, Fx(2, 0.4)).unwrap();
    run(&mut e, 500);
    e.apply(0, Stop).unwrap();
    let stopped = run(&mut e, 16_000);
    assert!(stopped[0].master[0] > 0.);
    assert!(
        stopped[240..]
            .iter()
            .all(|f| f.master == [0.; 2] && f.phones == [0.; 2])
    );
    assert_eq!(e.state().decks[0].pos, paused + 500.);
    assert!(!e.contributes(0));
}

#[test]
fn cue_hold_release_and_play_takeover() {
    let mut e = pair(false);
    e.apply(0, Seek(909.5)).unwrap();
    e.apply(0, Cue(true)).unwrap();
    e.apply(0, Cue(false)).unwrap();
    assert_eq!(e.state().decks[0].cue, 909.5);
    assert!(!e.state().decks[0].playing);
    e.apply(0, Cue(true)).unwrap();
    assert!(e.cue_held(0));
    run(&mut e, 128);
    e.apply(0, Cue(false)).unwrap();
    assert!(!e.cue_held(0));
    assert_eq!(e.state().decks[0].pos, 909.5);
    e.apply(0, Cue(true)).unwrap();
    run(&mut e, 64);
    e.apply(0, Play(true)).unwrap();
    e.apply(0, Cue(false)).unwrap();
    assert!(e.state().decks[0].playing);
    assert_eq!(e.state().decks[0].pos, 973.5);
    e.apply(0, Cue(true)).unwrap();
    assert!(!e.state().decks[0].playing);
    assert_eq!(e.state().decks[0].pos, 909.5);
}

#[test]
fn slip_rejoins_ghost_and_hot_cues_use_source_frames() {
    let mut e = pair(false);
    for pad in 0..8 {
        e.apply(0, Seek(pad as f64 * 700. + 0.5)).unwrap();
        e.apply(0, SetHot(pad)).unwrap();
    }
    e.apply(0, Hot(2)).unwrap();
    e.apply(0, Slip(true)).unwrap();
    e.apply(0, Hot(6)).unwrap();
    e.apply(0, Jump(2.)).unwrap();
    assert_eq!(e.state().decks[0].pos, 52_200.5);
    e.apply(0, Loop(1. / 64.)).unwrap();
    run(&mut e, 1024);
    assert_eq!(e.state().decks[0].pos, 52_474.5);
    e.apply(0, Slip(false)).unwrap();
    assert_eq!(e.state().decks[0].pos, 2424.5);
    assert_eq!(e.state().decks[0].loop_beats, 0.);
    e.apply(0, ClearHot(6)).unwrap();
    assert!(e.apply(0, Hot(6)).is_err());
}

#[test]
fn mixed_rates_and_fractional_loop_keep_the_remainder_across_1000_turns() {
    let mut e = Engine::new(RATE, false);
    let source = Source::from_samples(vec![[0.1, 0.]; 48_000], 44_100, 237.133);
    assert!(e.load(0, source).is_none());
    assert!(e.load(1, track([0., 0.1], 100_000, 120.)).is_none());
    e.apply(0, Speed(2.137)).unwrap();
    e.apply(0, Loop(1. / 64.)).unwrap();
    for i in 0..2 {
        e.apply(i, Play(true)).unwrap();
    }
    let period = 60. * 44_100. / 237.133 / 64.;
    let step = 44_100. / 48_000. * 2.137;
    let n = (period * 1000. / step + 1.) as usize;
    let mut buf = vec![Frame::default(); 512];
    for i in (0..n).step_by(512) {
        e.process_block(&mut buf[..(n - i).min(512)]);
    }
    let state = e.state();
    assert!((state.decks[0].pos - (n as f64 * step - period * 1000.)).abs() < 1e-6);
    assert_eq!(state.decks[1].pos, n as f64);
    assert_eq!(state.frame, n as u64);
}

#[test]
fn phase_lock_handles_either_reference_and_a_manual_nudge() {
    for follower in [0, 1] {
        let mut e = pair(false);
        let leader = 1 - follower;
        e.apply(0, Cross(leader as f32)).unwrap();
        e.apply(leader, Play(true)).unwrap();
        run(&mut e, 8_000);
        e.apply(follower, Lock(true)).unwrap();
        assert!(e.apply(leader, Lock(true)).is_err());
        e.apply(follower, Play(true)).unwrap();
        e.apply(follower, Nudge(0.15)).unwrap();
        run(&mut e, 4_000);
        e.apply(follower, Nudge(0.)).unwrap();
        run(&mut e, 60_000);
        let [a, b] = e.state().decks;
        assert!((a.pos / 24_000. - b.pos / 22_500.).abs() < 1. / 22_500.);
        e.apply(follower, Scratch(500.)).unwrap();
        assert!(!e.state().decks[follower].lock);
    }
}

#[test]
fn audible_phase_never_teleports_and_scratch_plays_in_reverse() {
    let mut e = pair(false);
    let signal = (0..48_000).map(|i| [i as f32 / 48_000., 0.]).collect();
    assert!(
        e.load(0, Source::from_samples(signal, RATE, 120.))
            .is_some()
    );
    e.apply(0, Seek(5000.)).unwrap();
    for i in 0..2 {
        e.apply(i, Play(true)).unwrap();
    }
    e.apply(0, Phase).unwrap();
    assert_eq!(e.state().decks[0].pos, 5000.);
    one(&mut e);
    assert!((5000.94..=5001.06).contains(&e.state().decks[0].pos));
    e.apply(0, Scratch(3400.)).unwrap();
    let reverse = run(&mut e, 400);
    assert!(reverse[300].master[0] < reverse[10].master[0]);
    e.apply(0, Scratch(-1.)).unwrap();
    let forward = run(&mut e, 400);
    assert!(forward[300].master[0] > forward[10].master[0]);
    e.apply(0, Scratch(3000.)).unwrap();
    run(&mut e, 4900);
    assert!(e.state().decks[0].pos > 3000.);
}

#[test]
fn fx_tail_is_a_local_insert_and_never_bypasses_the_crossfader() {
    let mut e = Engine::new(RATE, false);
    assert!(e.load(1, track([0., -0.5], 1, 120.)).is_none());
    e.apply(0, Independent(true)).unwrap();
    e.apply(1, Pfl(true)).unwrap();
    e.apply(1, Fx(1, 0.5)).unwrap();
    e.apply(1, Play(true)).unwrap();
    let output = run(&mut e, 24_001);
    assert_eq!(output[0].phones, [0., -0.25]);
    assert_eq!(output[24_000].phones, [0., -0.25]);
    assert!(output.iter().all(|f| f.master == [0.; 2]));
    assert!(!e.state().decks[1].playing);
    e.apply(0, Cross(1.)).unwrap();
    assert!(e.contributes(1));
    assert!(run(&mut e, 24_000)[23_999].master[1] < 0.);
}

#[test]
fn eq_at_unity_is_exact_and_all_bands_can_be_killed() {
    let mut e = pair(false);
    e.apply(0, Play(true)).unwrap();
    e.apply(0, Pfl(true)).unwrap();
    assert!(run(&mut e, 1000).iter().all(|f| f.master == [0.25, 0.]));
    for band in 0..3 {
        e.apply(0, Eq(band, 0.)).unwrap();
    }
    let killed = one(&mut e);
    assert_eq!(killed.master, [0.; 2]);
    assert_eq!(killed.phones, [0.; 2]);
    for band in 0..3 {
        e.apply(0, Eq(band, 1.)).unwrap();
    }
    e.apply(0, Filter(0.75)).unwrap();
    assert!(run(&mut e, 512)[511].master[0].abs() < 1e-5);
    e.apply(0, Filter(0.)).unwrap();
    assert_eq!(one(&mut e).master, [0.25, 0.]);
}

#[test]
fn correlated_center_is_limited_and_reports_reduction_in_db() {
    let mut e = Engine::new(RATE, false);
    for i in 0..2 {
        assert!(e.load(i, track([1., 0.5], 1024, 120.)).is_none());
        e.apply(i, Play(true)).unwrap();
    }
    e.apply(0, Cross(0.5)).unwrap();
    let frame = one(&mut e);
    assert!((frame.master[0] - 1.).abs() < 1e-6);
    assert!((frame.master[1] - 0.5).abs() < 1e-6);
    assert!((e.state().reduction - 3.0103).abs() < 0.001);
}

struct Pages(AtomicBool);
impl Pcm for Pages {
    fn get(&self, frame: usize) -> Option<Stereo> {
        (frame < 32 || self.0.load(Ordering::Relaxed)).then_some([0., -0.25])
    }
}

#[test]
fn missing_page_keeps_old_cursor_then_only_one_deck_drops_out_and_recovers_in_time() {
    let pages = Arc::new(Pages(AtomicBool::new(false)));
    let mut e = pair(false);
    let mut s = track([0.; 2], 1, 128.);
    s.pcm = pages.clone();
    s.len = 100_000;
    assert!(e.load(1, s).is_some());
    for i in 0..2 {
        e.apply(i, Play(true)).unwrap();
    }
    e.apply(1, Pfl(true)).unwrap();
    assert!(e.apply(1, Seek(1234.)).is_err());
    assert_eq!(e.state().decks[1].pos, 0.);
    let lost = run(&mut e, 128);
    assert!(lost.iter().all(|f| f.master == [0.25, 0.]));
    assert_eq!(lost[31].phones, [0., -0.25]);
    assert_eq!(lost[32].phones, [0.; 2]);
    assert_eq!(e.state().decks[1].underruns, 1);
    assert_eq!(e.state().decks[1].pos, 128.);
    pages.0.store(true, Ordering::Relaxed);
    assert_eq!(one(&mut e).phones, [0., -0.25]);
    e.apply(1, Seek(1234.)).unwrap();
    assert_eq!(e.state().decks[1].pos, 1234.);
}

#[test]
fn corrupt_samples_and_out_of_range_commands_do_not_poison_state() {
    let mut e = pair(false);
    for bad in [
        Cross(f32::NAN),
        Master(-1.),
        Fader(f32::INFINITY),
        Gain(10.),
        Blend(1.2),
        Headphones(-0.1),
        Hot(8),
        SetHot(8),
        ClearHot(8),
        Seek(-1.),
        Loop(0.0001),
        Jump(f64::NAN),
        Scratch(-2.),
        Nudge(f64::INFINITY),
        Speed(-1.),
        Eq(4, 1.),
        Filter(2.),
        Fx(5, 1.),
        Grid {
            bpm: 0.,
            first: 12.,
        },
        Grid {
            bpm: 120.,
            first: 144_000.,
        },
    ] {
        assert!(e.apply(0, bad).is_err(), "{bad:?}");
    }
    assert!(e.apply(8, Play(true)).is_err());
    assert!(!e.contributes(8));
    assert!(e.load(0, track([0.; 2], 0, 123.)).is_some());
    assert_eq!(e.state().decks[0].bpm, 120.);
    assert!(e.load(0, track([f32::NAN, 0.], 1000, 123.)).is_some());
    e.apply(0, Play(true)).unwrap();
    assert!(run(&mut e, 100).iter().all(|f| f.master == [0.; 2]));
    assert_eq!(e.state().decks[0].underruns, 1);
}

fn anchors() -> Vec<BeatAnchor> {
    // Deux temps à 120 BPM puis deux temps à 180 BPM.
    [(12_000., 0), (60_000., 2), (92_000., 4)]
        .map(|(frame, beat)| BeatAnchor { frame, beat })
        .to_vec()
}

fn mapped() -> Source {
    let mut source = track([0.25, 0.], 144_000, 120.);
    source.map = Some(Arc::new(BeatMap::new(anchors(), RATE, false).unwrap()));
    source
}

#[test]
fn variable_grid_has_one_boundary_at_each_anchor_and_only_approved_extrapolation() {
    let map = BeatMap::new(anchors(), RATE, false).unwrap();
    assert_eq!(map.beat_at(11_999.99), None);
    assert_eq!(map.beat_at(92_000.), Some(4.));
    assert_eq!(map.frame_at(4.0001), None);
    assert_eq!(map.bpm_at(59_999.99), Some(120.));
    assert_eq!(map.bpm_at(60_000.), Some(180.));
    assert_eq!(map.frame_at(2.5), Some(68_000.));
    for frame in 12_000..=92_000 {
        let beat = map.beat_at(frame as f64).unwrap();
        assert!((map.frame_at(beat).unwrap() - frame as f64).abs() < 1e-8);
    }
    let map = map.with_approved_range(6_000., 100_000.).unwrap();
    assert_eq!(map.frame_at(-0.25), Some(6_000.));
    assert_eq!(map.frame_at(-0.2501), None);
    assert_eq!(map.beat_at(100_000.), Some(4.5));
    assert_eq!(map.beat_at(100_000.1), None);
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(map.beat_at(invalid).is_none());
        assert!(map.frame_at(invalid).is_none());
    }
    let map = BeatMap::new(anchors(), RATE, true).unwrap();
    assert_eq!(map.beat_at(0.), Some(-0.5));
    assert_eq!(map.beat_at(-1.), None);
}

#[test]
fn variable_grid_refuses_degenerate_segments_bad_rates_and_unrepresentable_coordinates() {
    assert!(BeatMap::new(vec![], RATE, true).is_err());
    assert!(BeatMap::new(anchors(), 0, true).is_err());
    assert!(
        BeatMap::new(anchors(), RATE, false)
            .unwrap()
            .with_approved_range(13_000., 90_000.)
            .is_err()
    );
    for (frame, beat) in [
        (12_000., 2),
        (0., 2),
        (60_000., 0),
        (60_000., -1),
        (12_010., 2),
        (f64::NAN, 2),
        (f64::INFINITY, 2),
        (60_000., i64::MAX),
    ] {
        let mut a = anchors();
        a[1] = BeatAnchor { frame, beat };
        assert!(BeatMap::new(a, RATE, false).is_err());
    }
    let mut src = mapped();
    src.rate = 44_100;
    assert!(!valid_source(&src));
    src.rate = RATE;
    src.len = 91_999;
    assert!(!valid_source(&src));
}

#[test]
fn anchor_crossing_drives_tempo_phase_loop_jump_and_refuses_unapproved_sync() {
    let mut e = pair(false);
    assert!(e.load(0, mapped()).is_some());
    assert_eq!(e.state().decks[0].beat, None);
    for action in [Tempo, Lock(true), Phase, Jump(1.), Loop(1.)] {
        assert!(e.apply(0, action).is_err());
    }
    assert!(e.apply(1, Tempo).is_err());
    e.apply(0, Seek(48_000.)).unwrap();
    assert_eq!(e.state().decks[0].beat, Some(1.5));
    e.apply(0, Loop(1.)).unwrap();
    assert_eq!(e.state().decks[0].loop_range, Some((48_000., 68_000.)));
    e.apply(0, Play(true)).unwrap();
    e.apply(1, Lock(true)).unwrap();
    run(&mut e, 12_000);
    assert_eq!(e.state().decks[0].bpm, 180.);
    one(&mut e);
    assert_eq!(e.state().decks[1].speed, 180. / 128.);
    run(&mut e, 7_999);
    assert_eq!(e.state().decks[0].pos, 48_000.);
    assert_eq!(e.state().decks[0].bpm, 120.);
    e.apply(0, Jump(1.)).unwrap();
    assert_eq!(e.state().decks[0].pos, 68_000.);
    e.apply(0, Jump(-1.)).unwrap();
    assert_eq!(e.state().decks[0].pos, 48_000.);
    assert!(
        e.apply(
            0,
            Grid {
                bpm: 125.,
                first: 0.
            }
        )
        .is_err()
    );
    e.apply(0, Seek(92_010.)).unwrap();
    one(&mut e);
    assert!(!e.state().decks[1].lock);
}

#[test]
fn saved_region_replaces_an_existing_loop_atomically_and_preserves_play_state() {
    let mut e = pair(false);
    assert!(e.load(0, mapped()).is_some());
    let first = Range {
        start: 48_000.,
        end: 68_000.,
    };
    e.apply(0, first).unwrap();
    let d = e.state().decks[0];
    assert_eq!(d.pos, 48_000.);
    assert_eq!(d.loop_beats, 1.);
    assert!(!d.playing);
    e.apply(0, Play(true)).unwrap();
    run(&mut e, 153);
    for (start, end) in [
        (1., 1.),
        (10., 9.),
        (1., f64::NAN),
        (1., 144_001.),
        (-1., 100.),
    ] {
        assert!(e.apply(0, Range { start, end }).is_err());
        assert_eq!(e.state().decks[0].loop_range, d.loop_range);
        assert_eq!(e.state().decks[0].pos, 48_153.);
    }
    e.apply(
        0,
        Range {
            start: 100.25,
            end: 112.75,
        },
    )
    .unwrap();
    assert_eq!(e.state().decks[0].pos, 100.25);
    assert!(e.state().decks[0].playing);
    run(&mut e, 12_500);
    assert_eq!(e.state().decks[0].pos, 100.25);
    e.apply(0, Loop(0.)).unwrap();
    assert!(e.state().decks[0].loop_range.is_none());
}

#[test]
fn preparation_is_a_private_cue_source_before_blend_and_returns_to_current_pfl() {
    let mut e = pair(false);
    assert!(e.load(2, mapped()).is_none());
    for i in [0, 1] {
        e.apply(i, Play(true)).unwrap();
    }
    e.apply(1, Pfl(true)).unwrap();
    assert!(!e.state().preview.playing && !e.contributes(2));
    assert_eq!(one(&mut e).phones, [0., -0.5]);
    e.apply(2, Gain(0.5)).unwrap();
    e.apply(2, Seek(62_000.)).unwrap();
    e.apply(2, SetHot(2)).unwrap();
    e.apply(2, Hot(2)).unwrap();
    assert_eq!(one(&mut e).phones, [0.125, 0.]);
    e.apply(0, Blend(0.5)).unwrap();
    assert_eq!(one(&mut e).phones, [0.1875, 0.]);
    e.apply(0, Blend(1.)).unwrap();
    assert_eq!(one(&mut e).phones, [0.25, 0.]);
    e.apply(0, Blend(0.)).unwrap();
    e.apply(0, Pfl(true)).unwrap();
    e.apply(2, PreviewStop).unwrap();
    assert_eq!(one(&mut e).phones, [0.125, -0.25]);
    assert_eq!(e.state().preview.cues[2], Some(62_000.));
    assert_eq!(e.state().decks[0].cues[2], None);
    e.apply(2, ClearHot(2)).unwrap();
    assert!(e.apply(2, Hot(2)).is_err());
    for action in [
        Cross(1.),
        Master(0.),
        Pfl(true),
        Independent(false),
        Fx(1, 0.5),
    ] {
        assert!(e.apply(2, action).is_err());
    }
}

#[test]
fn preview_five_ms_fades_and_loss_leave_every_master_sample_unchanged() {
    let [mut control, mut prep] = [pair(true), pair(true)];
    for engine in [&mut control, &mut prep] {
        for i in [0, 1] {
            engine.apply(i, Play(true)).unwrap();
        }
        engine.apply(1, Pfl(true)).unwrap();
        engine.apply(0, Fx(1, 0.4)).unwrap();
        run(engine, 256);
    }
    assert!(prep.load(2, track([0.75, 0.], 144_000, 120.)).is_none());
    assert_eq!(prep.state().preview.gain, 0.5);
    prep.apply(2, Gain(1.)).unwrap();
    prep.apply(2, Play(true)).unwrap();
    let mut compare = |prep: &mut Engine, n| {
        let frames = run(prep, n);
        for (f, g) in frames.iter().zip(run(&mut control, n)) {
            assert_eq!(f.master.map(f32::to_bits), g.master.map(f32::to_bits));
        }
        frames
    };
    let fade = compare(&mut prep, 240);
    assert!(fade[0].phones[1] < -0.12 && fade[238].phones[1] < 0.);
    assert_eq!(fade[239].phones, [0.1875, 0.]);
    prep.apply(2, Loop(1. / 64.)).unwrap();
    compare(&mut prep, 25_000);
    prep.apply(2, PreviewStop).unwrap();
    let fade = compare(&mut prep, 240);
    assert!(fade[0].phones[0] > 0.18 && fade[238].phones[0] > 0.);
    assert_eq!(fade[239].phones, [0., -0.125]);
    prep.apply(2, Play(true)).unwrap();
    compare(&mut prep, 240);
    prep.apply(0, Independent(false)).unwrap();
    assert!(compare(&mut prep, 512).iter().all(|f| f.phones == [0.; 2]));
    assert!(!prep.state().preview.playing);
    assert!(prep.apply(2, Play(true)).is_err());
    prep.apply(0, Independent(true)).unwrap();
    assert!(compare(&mut prep, 512).iter().all(|f| f.phones == [0.; 2]));
}

#[test]
fn preparation_eof_and_underrun_restore_pfl_without_late_restarts() {
    let mut e = pair(false);
    e.apply(1, Play(true)).unwrap();
    e.apply(1, Pfl(true)).unwrap();
    assert!(e.load(2, track([0.5, 0.], 2, 120.)).is_none());
    e.apply(2, Play(true)).unwrap();
    assert_eq!(run(&mut e, 2)[1].phones, [0.25, 0.]);
    assert_eq!(one(&mut e).phones, [0., -0.5]);
    let mut s = track([0.; 2], 1000, 120.);
    let pages = Arc::new(Pages(AtomicBool::new(false)));
    s.pcm = pages.clone();
    assert!(e.load(2, s).is_some());
    e.apply(2, Play(true)).unwrap();
    run(&mut e, 40);
    assert!(!e.state().preview.playing);
    assert_eq!(e.state().preview.underruns, 1);
    pages.0.store(true, Ordering::Relaxed);
    assert_eq!(one(&mut e).phones, [0., -0.5]);
}

#[test]
fn paged_loop_refusal_preserves_active_range_and_releases_on_exit() {
    struct PagedLoop {
        reserved: AtomicBool,
        accept: AtomicBool,
    }
    impl Pcm for PagedLoop {
        fn get(&self, _: usize) -> Option<Stereo> {
            Some([0.25, 0.])
        }
        fn reserve_loop(&self, range: Option<(usize, usize)>) -> bool {
            if let Some(bounds) = range {
                if !self.accept.load(Ordering::Relaxed) {
                    return false;
                }
                assert_eq!(bounds, (4095, 65_537));
            }
            self.reserved.store(range.is_some(), Ordering::Relaxed);
            true
        }
    }
    let pcm = Arc::new(PagedLoop {
        reserved: AtomicBool::new(false),
        accept: AtomicBool::new(true),
    });
    let mut source = track([0.; 2], 1, 120.);
    source.len = 24_000_000;
    source.pcm = pcm.clone();
    let mut e = Engine::new(RATE, false);
    assert!(e.load(2, source).is_none());
    e.apply(0, Independent(true)).unwrap();
    e.apply(
        2,
        Range {
            start: 4095.25,
            end: 65_536.5,
        },
    )
    .unwrap();
    e.apply(2, Play(true)).unwrap();
    run(&mut e, 128);
    let before = e.state().preview;
    pcm.accept.store(false, Ordering::Relaxed);
    assert!(
        e.apply(
            2,
            Range {
                start: 20_000_000.,
                end: 20_020_000.
            }
        )
        .is_err()
    );
    assert_eq!(e.state().preview.loop_range, before.loop_range);
    assert_eq!(e.state().preview.pos, before.pos);
    assert!(pcm.reserved.load(Ordering::Relaxed));
    e.apply(2, PreviewStop).unwrap();
    assert!(!pcm.reserved.load(Ordering::Relaxed));
}

#[test]
fn quantization_in_a_loop_wraps_only_if_a_beat_can_be_reached() {
    let mut e = pair(false);
    e.apply(
        0,
        Range {
            start: 23_996.,
            end: 24_004.,
        },
    )
    .unwrap();
    e.apply(0, Play(true)).unwrap();
    run(&mut e, 6);
    let next = e.next_boundary(0).unwrap();
    let mut block = [Frame::default(); 32];
    let n = e.process_until(&mut block, [Some(next), None]);
    assert_eq!(n, 6);
    assert_eq!(e.state().decks[0].pos, 24_000.);
    e.apply(
        0,
        Range {
            start: 10.,
            end: 40.,
        },
    )
    .unwrap();
    assert!(e.next_boundary(0).is_err());
}

#[test]
fn one_shot_sync_preserves_a_paused_cue_and_rechecks_tempo_after_a_muted_jump() {
    let mut e = pair(false);
    e.apply(0, Speed(1.125)).unwrap();
    e.apply(0, Seek(1_200.)).unwrap();
    e.apply(1, Seek(7_500.25)).unwrap();
    for playing in [false, true] {
        e.apply(0, Play(playing)).unwrap();
        e.apply(1, Sync).unwrap();
        let b = e.state().decks[1];
        assert_eq!((b.pos, b.speed), (7_500.25, 135. / 128.));
        assert!(!b.playing && !b.lock);
    }

    // On the muted channel the nearest matching phase is beyond the
    // 120 -> 180 BPM anchor. The ratio must use the destination segment.
    assert!(e.load(1, mapped()).is_some());
    e.apply(1, Seek(59_000.)).unwrap();
    e.apply(1, Play(true)).unwrap();
    e.apply(1, Sync).unwrap();
    let b = e.state().decks[1];
    assert!((b.pos - 60_800.).abs() < 1e-8);
    assert_eq!((b.bpm, b.speed), (180., 135. / 180.));
    assert!(b.playing && !b.lock);
}

#[test]
fn one_shot_live_phase_correction_is_bounded_and_never_chases_a_later_seek() {
    let mut e = pair(false);
    e.apply(0, Cross(1.)).unwrap();
    e.apply(1, Seek(937.5)).unwrap();
    for deck in 0..2 {
        e.apply(deck, Play(true)).unwrap();
    }
    assert!(e.contributes(1));
    e.apply(1, Sync).unwrap();
    let b = e.state().decks[1];
    assert_eq!((b.pos, b.speed, b.lock), (937.5, 0.9375, false));
    one(&mut e);
    let step = e.state().decks[1].pos - b.pos;
    assert!((0.94 * b.speed - 1e-10..b.speed).contains(&step));
    e.apply(0, Seek(6_001.)).unwrap();
    e.apply(0, Speed(1.5)).unwrap();
    run(&mut e, 59_999);
    let b = e.state().decks[1];
    assert_eq!(b.speed, 0.9375);
    assert!((b.pos - 56_250.).abs() < 1e-8, "{b:?}");
}

#[test]
fn launch_requires_a_real_boundary_keeps_the_fractional_in_and_clears_an_old_lock() {
    let mut e = pair(false);
    let action = Launch { bar: true };
    assert!(e.apply(1, action).is_err());
    e.apply(0, Seek(95_999.25)).unwrap();
    e.apply(0, Play(true)).unwrap();
    e.apply(1, Lock(true)).unwrap();
    e.apply(
        1,
        Range {
            start: 5_123.25,
            end: 9_000.,
        },
    )
    .unwrap();
    assert!(e.apply(1, action).is_err());
    assert!(e.state().decks[1].lock);
    one(&mut e);
    e.apply(1, action).unwrap();
    let b = e.state().decks[1];
    assert_eq!((b.speed, b.pos), (0.9375, 5_123.25));
    assert!(b.playing && !b.lock);
    assert_eq!(b.loop_range, Some((5_123.25, 9_000.)));
    e.apply(0, Speed(1.5)).unwrap();
    e.apply(1, CancelLaunch).unwrap();
    run(&mut e, 64);
    assert_eq!(e.state().decks[1].pos, 5_123.25 + 60.);
}

#[test]
fn a_bar_can_wrap_a_bounded_map_but_never_land_on_exclusive_out() {
    let mut e = pair(false);
    assert!(e.load(0, mapped()).is_some());
    e.apply(0, Seek(91_999.5)).unwrap();
    e.apply(
        0,
        RestoreRange {
            start: 12_000.,
            end: 92_000.,
            manual: true,
        },
    )
    .unwrap();
    e.apply(0, Play(true)).unwrap();
    let bar = e.next_launch(1, true).unwrap();
    assert_eq!(e.estimate(0, bar), Some(1));
    assert_eq!(
        e.process_until(&mut [Frame::default(); 4], [Some(bar), None]),
        1
    );
    assert_eq!(e.state().decks[0].pos, 12_000.5);
    e.apply(1, Launch { bar: true }).unwrap();
    assert_eq!(e.state().decks[1].speed, 120. / 128.);
    e.apply(1, Play(false)).unwrap();
    e.apply(
        0,
        Range {
            start: 36_000.,
            end: 92_000.,
        },
    )
    .unwrap();
    assert!(e.next_launch(1, true).is_err());
    assert!(e.next_launch(1, false).is_ok());
}

#[test]
fn one_shot_operations_reject_an_impossible_tempo_without_side_effects() {
    let mut e = pair(false);
    e.apply(
        1,
        Grid {
            bpm: 20.,
            first: 0.,
        },
    )
    .unwrap();
    e.apply(1, Speed(0.8)).unwrap();
    e.apply(1, Seek(123.25)).unwrap();
    e.apply(0, Play(true)).unwrap();
    assert!(e.next_launch(1, false).is_err());
    assert!(e.apply(1, Launch { bar: false }).is_err());
    assert!(!e.state().decks[1].playing);
    e.apply(1, Play(true)).unwrap();
    assert!(e.apply(1, Sync).is_err());
    let b = e.state().decks[1];
    assert!(b.playing && !b.lock);
    assert_eq!((b.pos, b.speed), (123.25, 0.8));
}

#[test]
fn cut_in_has_exact_symmetric_edges_and_is_silent_outside_scratch_mode() {
    let mut e = pair(false);
    assert_eq!(e.state().cut_in, 0.02);
    for d in 0..2 {
        e.apply(d, Play(true)).unwrap();
    }
    e.apply(0, Cross(0.1)).unwrap();
    let equal_power = one(&mut e).master;
    e.apply(0, CutIn(0.25)).unwrap();
    assert_eq!(one(&mut e).master, equal_power);
    for bad in [f64::NAN, f64::INFINITY, -0.01, 0.251] {
        assert!(e.apply(0, CutIn(bad)).is_err());
        assert_eq!(e.state().cut_in, 0.25);
    }
    e.apply(0, Curve(true)).unwrap();
    for cut in [0., 0.1, 0.25] {
        e.apply(0, CutIn(cut)).unwrap();
        for (x, muted) in [(cut as f32, 1), (1. - cut as f32, 0)] {
            e.apply(0, Cross(x)).unwrap();
            assert!(!e.contributes(muted));
            assert_eq!(one(&mut e).master[muted], 0.);
        }
        e.apply(0, Cross(cut as f32 + 0.03)).unwrap();
        assert!((one(&mut e).master[1] + 0.25).abs() < 1e-6);
    }
}

#[test]
fn moving_cut_in_during_the_ramp_never_unprotects_an_audible_deck() {
    let mut e = pair(true);
    e.apply(1, Play(true)).unwrap();
    e.apply(1, Curve(true)).unwrap();
    e.apply(1, Cross(0.12)).unwrap();
    run(&mut e, 256);
    let mut last = one(&mut e).master[1];
    for (cut, frames) in [(0.15, 47), (0., 70), (0.25, 240)] {
        e.apply(1, CutIn(cut)).unwrap();
        for _ in 0..frames {
            assert!(e.contributes(1));
            let x = one(&mut e).master[1];
            assert!((last - x).abs() <= 0.0011);
            last = x;
        }
    }
    assert_eq!(last, 0.);
    assert!(!e.contributes(1));
}

struct FakePitch {
    available: Arc<std::sync::atomic::AtomicU32>,
    revisions: Arc<std::sync::atomic::AtomicU64>,
    failed: Arc<AtomicBool>,
    offset: u64,
}
impl KeyStream for FakePitch {
    fn readiness(&self) -> Result<(), &'static str> {
        if self.failed.load(Ordering::Acquire) {
            Err("banc rejeté")
        } else {
            Ok(())
        }
    }
    fn prepare(&mut self, _: &Source, _: f64, _: f64, _: Option<(f64, f64)>) -> bool {
        self.revisions.fetch_add(1, Ordering::Relaxed);
        self.offset = 0;
        true
    }
    fn cancel(&mut self) {}
    fn sample(&mut self, offset: u64) -> (Option<Stereo>, u32) {
        assert!(offset == self.offset || offset == self.offset + 1);
        self.offset = offset;
        let n = self.available.load(Ordering::Acquire);
        ((n > 0).then_some([0., 0.125]), n)
    }
}

#[test]
fn key_lock_admits_only_prepared_audio_and_never_owns_the_timeline() {
    let mut e = pair(false);
    assert!(e.apply(0, KeyLock(true)).is_err());
    let available = Arc::new(std::sync::atomic::AtomicU32::new(KEY_RESERVE - 1));
    let revisions = Arc::new(std::sync::atomic::AtomicU64::default());
    let failed = Arc::new(AtomicBool::new(true));
    e.install_key_stream(
        0,
        Box::new(FakePitch {
            available: available.clone(),
            revisions: revisions.clone(),
            failed: failed.clone(),
            offset: 0,
        }),
    );
    assert_eq!(e.apply(0, KeyLock(true)), Err("banc rejeté"));
    failed.store(false, Ordering::Release);
    e.apply(0, Speed(1.251)).unwrap();
    assert!(e.apply(0, KeyLock(true)).is_err());
    e.apply(0, Speed(0.75)).unwrap();
    e.apply(0, KeyLock(true)).unwrap();
    run(&mut e, 128);
    assert_eq!(e.state().decks[0].pos, 0.);
    e.apply(0, Play(true)).unwrap();
    assert_eq!(one(&mut e).master, [0.25, 0.]);
    available.store(KEY_RESERVE, Ordering::Release);
    assert_eq!(one(&mut e).master, [0., 0.125]);
    assert!(e.state().decks[0].key_active);
    assert_eq!(e.state().decks[0].pos, 1.5);
    assert_eq!(revisions.load(Ordering::Relaxed), 1);
    e.apply(0, Play(false)).unwrap();
    run(&mut e, 64);
    assert_eq!(e.state().decks[0].pos, 1.5);
    e.apply(0, Play(true)).unwrap();
    assert_eq!(one(&mut e).master, [0., 0.125]);
    assert_eq!(revisions.load(Ordering::Relaxed), 1);
    e.apply(0, Seek(20_000.)).unwrap();
    e.apply(0, Speed(1.25)).unwrap();
    assert_eq!(one(&mut e).master, [0., 0.125]);
    assert_eq!(revisions.load(Ordering::Relaxed), 2);
    available.store(0, Ordering::Release);
    let frame = one(&mut e);
    assert!((frame.master[0] - 0.25).abs() < 1e-6);
    let s = e.state().decks[0];
    assert_eq!(s.pos, 20_002.5);
    assert_eq!(s.key_fallbacks, 1);
    assert_eq!(s.underruns, 0);
    available.store(KEY_RESERVE, Ordering::Release);
    assert_eq!(one(&mut e).master, [0., 0.125]);
    e.apply(0, Nudge(0.1)).unwrap();
    assert_eq!(one(&mut e).master[1], 0.);
    assert!(!e.state().decks[0].key_active && e.state().decks[0].key_lock);
    e.apply(0, Nudge(0.)).unwrap();
    e.apply(0, Scratch(22_000.)).unwrap();
    run(&mut e, 128);
    assert!(!e.state().decks[0].key_active);
    e.apply(0, Scratch(-1.)).unwrap();
    assert_eq!(one(&mut e).master, [0., 0.125]);
    assert_eq!(revisions.load(Ordering::Relaxed), 3);
    failed.store(true, Ordering::Release);
    assert_eq!(one(&mut e).master[1], 0.);
    let s = e.state().decks[0];
    assert!(!s.key_ready && !s.key_active && !s.key_lock);
    assert_eq!(s.key_status, "banc rejeté");
}

#[test]
fn key_stream_drains_to_direct_before_starvation_without_a_click() {
    let mut e = pair(true);
    let available = Arc::new(std::sync::atomic::AtomicU32::new(KEY_RESERVE));
    e.install_key_stream(
        0,
        Box::new(FakePitch {
            available: available.clone(),
            revisions: Arc::default(),
            failed: Arc::default(),
            offset: 0,
        }),
    );
    e.apply(0, Speed(0.875)).unwrap();
    e.apply(0, KeyLock(true)).unwrap();
    e.apply(0, Play(true)).unwrap();
    run(&mut e, 256);
    let mut previous = one(&mut e).master;
    assert_eq!(previous, [0., 0.0625]);
    for remaining in (0..=241).rev() {
        available.store(remaining, Ordering::Release);
        let x = one(&mut e).master;
        assert!(
            x.into_iter()
                .zip(previous)
                .all(|(a, b)| (a - b).abs() < 0.0006)
        );
        previous = x;
    }
    let s = e.state().decks[0];
    assert_eq!(s.key_fallbacks, 1);
    assert!(s.key_lock && !s.key_active);
    assert_eq!(previous[1], 0.);
    assert!(previous[0] > 0.124);
    assert!(e.load(0, track([0., 0.], 1024, 120.)).is_some());
    let s = e.state().decks[0];
    assert_eq!(s.key_fallbacks, 0);
    assert!(!s.key_lock && !s.key_active && s.key_ready);
}

#[test]
fn mix_relative_controls_use_the_actual_preceding_state() {
    let mut e = pair(true);
    e.apply(0, TogglePfl).unwrap();
    assert!(e.state().decks[0].pfl);
    e.apply(0, TogglePfl).unwrap();
    assert!(!e.state().decks[0].pfl);
    e.apply(0, SelectFx(2)).unwrap();
    assert_eq!(e.state().decks[0].wet, 0.25);
    e.apply(0, Wet(0.7)).unwrap();
    e.apply(0, SelectFx(4)).unwrap();
    assert!(e.apply(0, SelectFx(5)).is_err());
    assert!(e.apply(0, Wet(f32::NAN)).is_err());
    let d = e.state().decks[0];
    assert_eq!((d.fx, d.wet), (4, 0.7));
    e.apply(0, Independent(false)).unwrap();
    assert!(e.apply(0, TogglePfl).is_err());
    assert!(!e.state().decks[0].pfl);
}

#[test]
fn mix_transfer_checks_the_whole_interpolation_window_before_committing() {
    let mut e = pair(false);
    let source = track([0.3, 0.1], 8192, 134.);
    assert!(e.load(2, source.clone()).is_none());
    e.apply(1, Seek(200.25)).unwrap();
    let before = e.motion(1);
    let mut corrupt = vec![[0.3, 0.1]; 8192];
    corrupt[4098][1] = f32::NAN;
    for candidate in [source, Source::from_samples(corrupt, RATE, 134.)] {
        let (retired, reason) = e.transfer_if(1, candidate, 4095.5, || panic!("prise prématurée"));
        assert!(reason.is_some() && retired.is_some());
        assert_eq!(e.motion(1), before);
        assert_eq!(e.state().decks[1].pos, 200.25);
    }
    let fresh = || track([0.3, 0.1], 8192, 134.);
    let (retired, reason) = e.transfer_if(1, fresh(), 4095.5, || Err("Version modifiée"));
    assert_eq!(reason, Some("Version modifiée"));
    assert!(retired.is_some());
    assert_eq!(e.motion(1), before);
    assert_eq!(e.state().decks[1].pos, 200.25);
    for edge in [0., 8191.875] {
        let (retired, reason) = e.transfer_if(1, fresh(), edge, || Ok(()));
        assert!(retired.is_some() && reason.is_none());
        let target = e.state().decks[1];
        assert_eq!(
            (target.pos, target.cue, target.playing),
            (edge, edge, false)
        );
    }
}

#[test]
fn mix_transfer_uses_the_segment_of_the_clicked_point() {
    let mut e = pair(false);
    let make = || {
        let mut source = track([0.25, 0.125], 192_000, 120.);
        source.map = Some(Arc::new(
            BeatMap::new(
                vec![
                    BeatAnchor { frame: 0., beat: 0 },
                    BeatAnchor {
                        frame: 48_000.,
                        beat: 2,
                    },
                    BeatAnchor {
                        frame: 88_000.,
                        beat: 4,
                    },
                ],
                RATE,
                false,
            )
            .unwrap(),
        ));
        source
    };
    assert!(e.load(2, make()).is_none());
    let (old, reason) = e.transfer_if(1, make(), 68_000., || Ok(()));
    assert!(old.is_some() && reason.is_none());
    assert_eq!(e.state().decks[1].beat, Some(3.));
    assert_eq!(e.state().decks[1].bpm, 144.);
}
