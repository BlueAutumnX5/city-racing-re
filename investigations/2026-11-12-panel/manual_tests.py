"""Tests for the realistic manual / F1 shifts and the clutch dump (2026-11-13); removes the zz_measure_dump probe."""
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\tests.rs"
b = open(p, "rb").read().decode("utf-8").replace("\r\n", "\n")
if "\n#[test]\nfn zz_measure_dump()" in b:
    b = b[:b.index("\n#[test]\nfn zz_measure_dump()")] + "\n"
assert "fn manual_shifts_are_real" not in b
b += r'''
/// one manual car driven floored in `gear` from `v` until the revs reach `at`, then one key shift (up or down);
/// returns the frames from the key press on: (shift_t, eng, wheel revs of the gear, force)
fn manual_shift_run(m: &Model, gear: i32, v: f32, at: f32, up: bool, blip: Option<bool>, gas: bool)
                    -> Vec<(f32, f32, f32, f32)> {
    let mut i = inp(m, v, 2000.0);
    let mut s = new_state(m);
    s.gear = gear;
    for _ in 0..600 {
        let o = step(m, &i, &mut s);
        i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
        if s.eng >= at {
            break;
        }
    }
    if !gas {
        i.throttle = 0.0;
    }
    if up { s.up = 1 } else { s.dn = 1 }
    let mut out = vec![];
    for k in 0..90 {
        let o = step(m, &i, &mut s);
        if k == 0 {
            if let Some(b) = blip {
                s.blip = b; // a driver who does / does not blip this time
            }
        }
        i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
        out.push((s.shift_t, s.eng, wheel_r(m, &i, s.gear), o.force));
    }
    out
}

/// Player 2026-11-13 (modal "Good driver"): a manual shift is a real one. Up: no rev snap - the clutch is in and the
/// revs fall at the engine's own pace while there is no drive, then the clutch comes out and engine and car meet with
/// a gentle nudge. Down: your blip takes the revs to the new gear, so it is smooth; the same downshift WITHOUT a blip
/// (a sloppy driver) jerks the car back clearly harder.
#[test]
fn manual_shifts_are_real() {
    for idx in [2usize, 4, 6, 7] {
        let m = &MODELS[idx];
        // up 2 -> 3 at 95 % revs, floored
        let r = manual_shift_run(m, 2, 30.0, 0.95, true, None, true);
        let n = r.iter().position(|x| x.0 <= 0.0).expect("the shift ends");
        assert!((n as f32 / 60.0 - PLAYER_MANUAL_SHIFT).abs() < 0.03, "{}: your shift takes {:.2} s", m.name, n as f32 / 60.0);
        let worst = (1..n).map(|k| r[k - 1].1 - r[k].1).fold(0.0f32, f32::max);
        let fell = r[0].1 - r[n - 1].1;
        assert!(r[..n].iter().all(|x| x.3 == 0.0), "{}: no drive while the clutch is in", m.name);
        assert!(fell > 0.0 && worst < 0.5 * fell, "{}: the revs fall over the shift, no snap ({worst:.3} of {fell:.3})", m.name);
        assert!((1..n).all(|k| r[k].1 <= r[k - 1].1 + 1e-6), "{}: off the gas: the revs only fall", m.name);
        let steady = r[n + 40].3;
        let nudge = r[n..n + 30].iter().map(|x| x.3).fold(0.0f32, f32::max);
        println!("{}: up {:.2} s, revs {:.3} -> {:.3} (worst frame {worst:.3}), clutch out: peak {nudge:.0} vs steady {steady:.0}",
                 m.name, n as f32 / 60.0, r[0].1, r[n - 1].1);
        assert!(nudge < 2.5 * steady, "{}: a good driver's clutch: a nudge, not a kick ({nudge:.0} vs {steady:.0})", m.name);
        // down 4 -> 3 at 60 % revs off the gas, with and without a blip
        let jerk = |blip: bool| {
            let r = manual_shift_run(m, 4, 60.0, 0.6, false, Some(blip), false);
            let n = r.iter().position(|x| x.0 <= 0.0).unwrap();
            let gap = (r[n - 1].1 - r[n - 1].2).abs();
            let worst = r[n..n + 30].iter().map(|x| x.3).fold(0.0f32, f32::min);
            (gap, worst)
        };
        let ((gap_b, jerk_b), (gap_n, jerk_n)) = (jerk(true), jerk(false));
        println!("{}: down with a blip: gap at clutch-out {gap_b:.3}, worst pull {jerk_b:.0}; no blip: gap {gap_n:.3}, \
                  worst {jerk_n:.0}", m.name);
        assert!(gap_b < 0.05, "{}: the blip matches the revs ({gap_b:.3})", m.name);
        assert!(jerk_n < 2.0 * jerk_b.min(-1.0), "{}: no blip jerks clearly harder ({jerk_n:.0} vs {jerk_b:.0})", m.name);
    }
}

/// Player 2026-11-13: "if I press gas while I press clutch at first gear, make it raw jerks like people do clutch dump
/// ... so I can move a heavy car". Revved on the clutch and let go, the clutch grabs at once and the flywheel's spin goes
/// into the launch: after a second the car is FASTER than a plain floored launch (it was 0.1-0.5 km/h slower: the
/// limiter kept cutting while a slow clutch dragged the revs down), with a kick at the start.
#[test]
fn clutch_dump_launches_harder() {
    for idx in [2usize, 4, 6, 7, 8] {
        let m = &MODELS[idx];
        let launch = |dump: bool| {
            let mut i = inp(m, 0.0, 2000.0);
            let mut s = new_state(m);
            s.gear = 1;
            if dump {
                i.clutch = true;
                for _ in 0..90 {
                    step(m, &i, &mut s);
                }
                i.clutch = false;
            }
            let mut peak = 0.0f32;
            for _ in 0..60 {
                let o = step(m, &i, &mut s);
                i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
                peak = peak.max(o.force);
            }
            (i.v, peak)
        };
        let ((v0, p0), (v1, p1)) = (launch(false), launch(true));
        println!("{}: plain launch {v0:.1} km/h after 1 s (peak {p0:.0}); dump {v1:.1} km/h (+{:.1}, peak {p1:.0})",
                 m.name, v1 - v0);
        assert!(v1 > v0 + 1.0, "{}: the dump launches harder ({v1:.1} vs {v0:.1})", m.name);
        assert!(p1 > 1.3 * p0, "{}: with a kick ({p1:.0} vs {p0:.0})", m.name);
    }
}

/// AI manual drivers (player 2026-11-13 modal "Skill-based"): every shift drawn from the driver's skill - a sloppy one
/// lets the clutch in harder and blips fewer downshifts than a skilled one, and no two shifts are quite the same.
#[test]
fn ai_manual_shifts_follow_skill() {
    let m = &MODELS[4];
    let draw = |skill: f32| {
        let mut s = new_state(m);
        s.skill = skill;
        s.rng = 0x1234_5678;
        let (mut k, mut blips, mut ks) = (0.0f32, 0u32, vec![]);
        for _ in 0..400 {
            let i = inp(m, 60.0, 2000.0);
            s.gear = 3;
            s.shift_t = 0.0;
            s.need = 0.0;
            s.over = 10.0;
            ai_force_shift_for_test(m, &i, &mut s);
            k += s.free_k;
            ks.push(s.free_k);
            blips += s.blip as u32;
        }
        let spread = ks.iter().cloned().fold(f32::MIN, f32::max) - ks.iter().cloned().fold(f32::MAX, f32::min);
        (k / 400.0, blips as f32 / 400.0, spread)
    };
    let ((k_good, b_good, s_good), (k_bad, b_bad, s_bad)) = (draw(0.95), draw(0.05));
    println!("skilled: clutch {k_good:.1}/s, blips {:.0} %, spread {s_good:.1}; sloppy: clutch {k_bad:.1}/s, blips {:.0} %, \
              spread {s_bad:.1}", b_good * 100.0, b_bad * 100.0);
    assert!(k_bad > k_good + 3.0, "a sloppy driver lets the clutch in harder");
    assert!(b_good > b_bad + 0.4, "a skilled driver blips far more downshifts");
    assert!(s_bad > 1.0, "every shift a little different");
}

/// The Uber's F1 box (modal "Add the head nod"): still a 0.10 s robot shift, but the revs fall during it (no snap)
/// and its clutch re-engages with a small nod.
#[test]
fn f1_shift_nods() {
    let m = &MODELS[8];
    let r = manual_shift_run(m, 2, 40.0, 0.95, true, None, true);
    let n = r.iter().position(|x| x.0 <= 0.0).unwrap();
    assert!((n as f32 / 60.0 - 0.10).abs() < 0.02, "0.10 s ({:.2})", n as f32 / 60.0);
    let fell = r[0].1 - r[n - 1].1;
    let worst = (1..n).map(|k| r[k - 1].1 - r[k].1).fold(0.0f32, f32::max);
    let steady = r[n + 40].3;
    let nod = r[n..n + 20].iter().map(|x| x.3).fold(0.0f32, f32::max);
    println!("Uber F1: {:.2} s, revs fell {fell:.3} (worst frame {worst:.3}), nod peak {nod:.0} vs steady {steady:.0}",
             n as f32 / 60.0);
    assert!(fell > 0.0 && worst < fell, "the revs fall over the shift");
    assert!(nod > 1.05 * steady && nod < 3.0 * steady, "a small nod ({nod:.0} vs {steady:.0})");
}
'''
open(p, "wb").write(b.replace("\n", "\r\n").encode("utf-8"))
print("tests added")
