//! reverb.rs tests (audio Stage 2, 2026-11-22): the bus mixer and the calibration chain
use crate::reverb::*;

fn sine(hz: f32, rate: u32, secs: f32, amp: f32) -> Vec<i16> {
    let n = (rate as f32 * secs) as usize;
    (0..n).map(|i| (amp * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin()) as i16).collect()
}

#[test]
fn the_mixer_resamples_at_the_right_pitch_and_level() {
    // a 1 kHz tone recorded at 22050 Hz (exactly 1000 cycles: a seamless loop), into the 44.1 kHz bus at its own
    // pitch: still 1 kHz, at gain 0.5 half as loud
    let pcm = sine(1000.0, 22050, 1.0, 20000.0);
    let mut f = Feed { pcm: &pcm, pos: 0.0, step: 22050.0 / BUS_RATE as f64, g0: 0.5, g1: 0.5, looping: true };
    let mut acc = vec![0.0f32; BUS_RATE as usize];
    assert!(mix_into(&mut f, &mut acc));
    let crossings = acc.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    assert!((crossings as i32 - 2000).abs() <= 3, "1 kHz = 2000 zero crossings a second: {crossings}");
    let peak = acc.iter().fold(0.0f32, |m, a| m.max(a.abs()));
    assert!((peak - 10000.0).abs() < 60.0, "half of 20000: {peak}");
    // the same tone at pitch x1.5: 1.5 kHz
    let mut f = Feed { pcm: &pcm, pos: 0.0, step: 1.5 * 22050.0 / BUS_RATE as f64, g0: 1.0, g1: 1.0, looping: true };
    let mut acc = vec![0.0f32; BUS_RATE as usize];
    mix_into(&mut f, &mut acc);
    let crossings = acc.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    assert!((crossings as i32 - 3000).abs() <= 4, "x1.5 = 1.5 kHz: {crossings}");
}

#[test]
fn gains_ramp_one_shots_end_and_loops_wrap() {
    // a steady 10000 with the gain ramped 0 -> 1 over the block: a straight line, no step
    let dc = vec![10000i16; 1000];
    let mut f = Feed { pcm: &dc, pos: 0.0, step: 1.0, g0: 0.0, g1: 1.0, looping: true };
    let mut acc = vec![0.0f32; 400];
    mix_into(&mut f, &mut acc);
    assert!(acc[0].abs() < 1e-3 && (acc[200] - 5000.0).abs() < 30.0 && acc.windows(2).all(|w| w[1] >= w[0]));
    // a one-shot of 100 samples into 300 frames: ends, adds nothing after its end
    let shot = vec![8000i16; 100];
    let mut f = Feed { pcm: &shot, pos: 0.0, step: 1.0, g0: 1.0, g1: 1.0, looping: false };
    let mut acc = vec![0.0f32; 300];
    assert!(!mix_into(&mut f, &mut acc), "it ended");
    assert!(acc[..100].iter().all(|a| *a > 7999.0) && acc[100..].iter().all(|a| *a == 0.0));
    // a loop carries its place across blocks and wraps without a jump
    let ramp: Vec<i16> = (0..100).map(|i| i as i16 * 100).collect();
    let mut f = Feed { pcm: &ramp, pos: 95.0, step: 1.0, g0: 1.0, g1: 1.0, looping: true };
    let mut acc = vec![0.0f32; 10];
    mix_into(&mut f, &mut acc);
    assert_eq!(acc[4], 9900.0);
    assert_eq!(acc[5], 0.0, "back to the loop's start");
    assert!((f.pos - 5.0).abs() < 1e-9, "its place carried on: {}", f.pos);
}

#[test]
fn the_stream_is_stereo_and_clips_instead_of_wrapping() {
    let acc = [40000.0f32, -40000.0, 123.4];
    let mut out = [0i16; 6];
    to_stereo(&acc, &mut out);
    assert_eq!(out, [32767, 32767, -32768, -32768, 123, 123]);
}

#[test]
fn the_calibration_chain_gives_the_players_tunnel() {
    // the player's tunnel as estimated -> the real tail they approved (4.5 s), the bus set ~5.77 s, +7 dB in all
    // (every bounce after the first at the tunnel's closed share: closed() = TUNNEL_CLOSED, whatever BOUNCES is)
    let mut kept = [TUNNEL_CLOSED; BOUNCES];
    kept[0] = 0.99;
    let r = Room { kept, keep: 0.98, mfp: 9.5, near: 8.0, nearest: 3.0, rt60: TUNNEL_RT60, cast: 2019 };
    let t = tune(&r);
    assert!((t.real - 4.5).abs() < 1e-4, "the real tail: {}", t.real);
    assert!((t.decay - 4.5 / 0.78).abs() < 1e-3, "the bus setting: {}", t.decay);
    assert!((t.wet_db - tunnel_wet_db()).abs() < 0.05, "wet {}", t.wet_db);
    // the input gain into the bus: +6 dB wet over dry = the effect's -4 and the 2D/3D offset (tuned by ear: 0.6) made up
    assert!((bus_in_db(t.wet_db) - (6.03 + 4.0 - 0.6)).abs() < 0.05, "{}", bus_in_db(t.wet_db));
    assert!((db_lin(-6.0206) - 0.5).abs() < 1e-3 && db_lin(-100.0) == 0.0);
    // first reflections from the nearest wall (3 m: 17.5 ms), the tail after one free path (9.5 m: 27.7 ms)
    assert!((t.refl_delay - 6.0 / 343.0).abs() < 1e-4 && (t.rev_delay - 9.5 / 343.0).abs() < 1e-4);
}
