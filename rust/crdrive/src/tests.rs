//! Native unit tests of the gearbox logic (`cargo test`); the real game hooks are proven in drivesim2.py.
use crate::drive::*;
use crate::model::*;

fn inp(m: &Model, v: f32, throttle: f32) -> Input {
    let _ = m;
    Input { v, accel: 2.0, f: 2000.0, fmax: 2000.0, fbase: 2000.0, throttle, pedal: 0.0, upgrade: 0, trans: 0,
            kc: 1.0, clutch: false, dt: 1.0 / 60.0, power: 1.0, ai: false, role: 0, s_top: 1.0, punch: 1.0, slope: 0.0 }
}

#[test]
fn paths_give_models() {
    assert_eq!(model_from_path(b"Data/Vehicles/08/Main.obj"), (8, false));
    assert_eq!(model_from_path(b"Data/Vehicles/03/Police.obj"), (3, true));
    assert_eq!(model_from_path(b"Data/Vehicles/09/Main.obj"), (0, false));
    assert_eq!(model_from_path(b"Data/Other/01/Main.obj"), (0, false));
}

#[test]
fn table_matches_the_spec() {
    let k = |i: usize| (MODELS[i].kind, MODELS[i].gears);
    assert_eq!(k(1), (Kind::Auto, 4)); // Galant 4AT (4th = OD)
    assert_eq!(k(2), (Kind::Manual, 5)); // Clio
    assert_eq!(k(3), (Kind::Auto, 6)); // Rover quick-shift
    assert_eq!(k(4), (Kind::Manual, 6)); // Cosmo close-ratio
    assert_eq!(k(5), (Kind::Auto, 3)); // Thunder
    assert_eq!(k(6), (Kind::Manual, 5)); // Accord kei
    assert_eq!(k(7), (Kind::Manual, 6)); // Alpha rotary
    assert_eq!(k(8), (Kind::F1, 6)); // Uber F1
    for m in &MODELS {
        for g in 1..m.gears {
            assert!(m.gt[g] > m.gt[g - 1], "{}: ratios must rise", m.name);
        }
        // top gear at the design speed pushes exactly like stock
        let g_ts = (m.gears - m.od) as i32; // the gear that meets the stock top speed
        assert!((m.tc(1.0 / m.gt_of(g_ts)) * m.tcn() - 1.0).abs() < 1e-5);
        assert!((m.mm(m.gears as i32)).abs() < 1e-6 && (m.mm(1) - 1.25).abs() < 1e-6);
    }
}

#[test]
fn automatic_shifts_up_with_speed_and_down_when_slowing() {
    let m = &MODELS[1]; // Galant 4AT
    let mut s = new_state(m);
    s.up = 1; // N -> D
    let mut i = inp(m, 0.0, 2000.0);
    step(m, &i, &mut s);
    assert_eq!((s.sel, s.gear), (SEL_D, 1));
    let mut gears = vec![];
    for k in 0..400 {
        i.v = k as f32 * 0.4; // 0 .. 160 km/h over 400 steps
        step(m, &i, &mut s);
        if gears.last() != Some(&s.gear) {
            gears.push(s.gear);
        }
    }
    assert_eq!(gears, vec![1, 2, 3, 4], "upshifts in order");
    i.throttle = 0.0;
    for k in (0..400).rev() {
        i.v = k as f32 * 0.4;
        step(m, &i, &mut s);
    }
    assert_eq!(s.gear, 1, "back in 1st when stopped");
}

#[test]
fn selector_2_and_1_hold_low_gears() {
    let m = &MODELS[3]; // Rover 6AT
    let mut s = new_state(m);
    let mut i = inp(m, 0.0, 2000.0);
    s.up = 3; // N -> D -> 2 -> 1 (one per step)
    for _ in 0..3 {
        step(m, &i, &mut s);
    }
    assert_eq!(s.sel, SEL_1);
    for k in 0..300 {
        i.v = k as f32 * 0.3;
        let o = step(m, &i, &mut s);
        assert_eq!(s.gear, 1);
        if wheel_r(m, &i, 1) >= 1.0 {
            assert_eq!(o.force, 0.0, "limiter, never an upshift in 1");
        }
    }
}

fn wheel_r(m: &Model, i: &Input, g: i32) -> f32 {
    i.v.abs() / (gear_speed(i) * m.gt_of(g))
}

#[test]
fn reverse_at_any_speed_park_only_when_slow() {
    let m = &MODELS[5]; // Thunder 3AT
    let mut s = new_state(m);
    let mut i = inp(m, 30.0, 0.0);
    s.dn = 1; // N -> R at 30 km/h: allowed (player 2026-11-01)
    step(m, &i, &mut s);
    assert_eq!((s.sel, s.gear), (SEL_R, -1));
    s.dn = 1; // R -> P while rolling: refused
    step(m, &i, &mut s);
    assert_eq!(s.sel, SEL_R, "no park pawl at 30 km/h");
    i.v = 0.0;
    i.throttle = 2000.0;
    let o = step(m, &i, &mut s);
    assert!(o.force < 0.0, "R drives backwards");
    s.dn = 1;
    i.throttle = 0.0;
    let o = step(m, &i, &mut s);
    assert_eq!(s.sel, SEL_P);
    assert_eq!(o.brake, Some(100.0));
}

#[test]
fn manual_and_f1_shift_on_keys_with_their_own_shift_times() {
    // yours: a good driver's 0.30 s (player 2026-11-13); the F1 robot 0.10 s
    for (idx, want) in [(2usize, PLAYER_MANUAL_SHIFT), (8, 0.10)] {
        let m = &MODELS[idx];
        let mut s = new_state(m);
        let i = inp(m, 20.0, 2000.0);
        s.up = 1;
        let o = step(m, &i, &mut s);
        assert_eq!(s.gear, 2);
        assert!((s.shift_t - (want - i.dt)).abs() < 1e-6);
        assert_eq!(o.force, 0.0, "no drive while the clutch is in");
    }
}

#[test]
fn rotary_is_weak_low_and_strong_high() {
    let rot = &MODELS[7];
    let v8 = &MODELS[1];
    // raw torque shapes (1.0 = each engine's own peak): every car is normalised at TOP_AT, so compare shapes
    let lo = |m: &Model| m.tc(0.3);
    let hi = |m: &Model| m.tc(0.95);
    assert!(lo(rot) < lo(v8) && hi(rot) > hi(v8));
    assert!(rot.eb < 0.5 * MODELS[4].eb, "barely any engine braking (under half the Cosmo's)");
}

#[test]
fn gear_text() {
    let mut t = [0u8; 8];
    let m = &MODELS[1];
    let mut s = new_state(m);
    s.sel = SEL_D;
    s.gear = 3;
    crate::drive::gear_text(m, &s, 50.0, &mut t);
    assert_eq!(&t[..3], b"D 3");
    s.sel = SEL_P;
    crate::drive::gear_text(m, &s, 0.0, &mut t);
    assert_eq!(t[0], b'P');
    let m = &MODELS[8];
    let mut s = new_state(m);
    s.gear = -1;
    crate::drive::gear_text(m, &s, -3.0, &mut t);
    assert_eq!(t[0], b'R');
}

#[test]
fn manual_reverse_at_any_speed_and_refused_park_flashes_p() {
    let mut t = [0u8; 8];
    // Clio manual from N, Z at 30 km/h: R goes in (player 2026-11-01)
    let m = &MODELS[2];
    let mut s = new_state(m);
    s.gear = 0;
    let i = inp(m, 30.0, 0.0);
    s.dn = 1;
    step(m, &i, &mut s);
    assert_eq!(s.gear, -1, "Clio: R at 30 km/h");
    // Thunder automatic rolling in R, Z towards P: refused, P blinks with R
    let m = &MODELS[5];
    let mut s = new_state(m);
    s.sel = SEL_R;
    s.gear = -1;
    s.dn = 1;
    step(m, &i, &mut s);
    assert_eq!(s.sel, SEL_R, "Thunder: still R");
    let mut shown = vec![];
    for _ in 0..45 {
        crate::drive::gear_text(m, &s, 30.0, &mut t);
        shown.push(t[0]);
        step(m, &i, &mut s);
    }
    assert!(shown.contains(&b'P') && shown.contains(&b'R'), "P blinks with R");
    assert_eq!(*shown.last().unwrap(), b'R', "back to R after the flash");
}

#[test]
fn ai_shifts_itself_and_keeps_its_throttle_ramp() {
    for idx in 1..=8usize {
        let m = &MODELS[idx];
        let mut s = new_state(m);
        let mut i = inp(m, 0.0, 1000.0);
        i.ai = true;
        i.f = 500.0; // the AI's own (stock) ramp, not yet at max
        let o = step(m, &i, &mut s);
        assert_eq!(o.f, 500.0, "{}: AI keeps its F", m.name);
        assert_eq!(s.gear, 1, "{}: AI starts in 1st (automatics in D)", m.name);
        // launch: full throttle pushes at once, whatever the ramp says (no more start-line lag)
        let launch = |f: f32, throttle: f32| {
            let mut j = inp(m, 0.0, throttle);
            j.ai = true;
            j.f = f;
            step(m, &j, &mut new_state(m)).force
        };
        assert_eq!(launch(0.0, 2000.0), launch(2000.0, 2000.0), "{}: AI full force from F = 0", m.name);
        assert_eq!(launch(0.0, 4000.0), launch(2000.0, 2000.0), "{}: x4000 is still full", m.name);
        let half = launch(0.0, 1000.0);
        assert!(half > 0.0 && half < launch(2000.0, 2000.0), "{}: half throttle = less force", m.name);
        let mut gears = vec![1];
        for k in 0..600 {
            i.v = k as f32 * 0.25; // 0 .. 150 km/h
            i.f = 2000.0;
            step(m, &i, &mut s);
            if *gears.last().unwrap() != s.gear {
                gears.push(s.gear);
            }
        }
        assert!(gears.windows(2).all(|w| w[1] == w[0] + 1) && gears.len() >= 2, "{}: {:?}", m.name, gears);
        // braking to a stop (the stock brake path slows it frame by frame): 1st the moment it is stopped
        let mut v = 150.0f32;
        while v > 3.0 {
            v -= 1.5;
            i.v = v;
            step(m, &i, &mut s);
        }
        i.v = 2.0;
        step(m, &i, &mut s);
        assert_eq!(s.gear, 1, "{}: straight back to 1st", m.name);
    }
}

/// Not a check: prints full-throttle drive force per car, upgrade level, gear and revs, for the
/// power/torque charts (engine_curves.py). Run: `cargo test print_curves -- --ignored --nocapture`.
/// CR_CARS = "model:base_force:base_accel,..." (the stock Main.obj values).
#[test]
#[ignore]
fn print_curves() {
    let cars = std::env::var("CR_CARS").expect("set CR_CARS");
    println!("CURVE model,level,gear,r,v_kmh,force");
    for spec in cars.split(',') {
        let p: Vec<&str> = spec.split(':').collect();
        let id: usize = p[0].parse().unwrap();
        let (fbase, accel0): (f32, f32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let m = &MODELS[id];
        for lvl in 0..4 {
            let fmax = fbase + 200.0 * lvl as f32;
            for g in 1..=m.gears as i32 {
                for k in 10..100 {
                    let r = k as f32 / 100.0;
                    let v = r * fbase * 0.06 * m.gt_of(g); // gears sit on the stock design speed
                    let i = Input { v, accel: accel0 + 0.2 * lvl as f32, f: fmax, fmax, fbase, throttle: 2000.0,
                                    pedal: 0.0, upgrade: lvl, trans: 0, kc: 1.0, clutch: false, dt: 1.0 / 60.0,
                                    power: 1.0, ai: false, role: 0, s_top: 1.0, punch: 1.0, slope: 0.0 };
                    let mut s = new_state(m);
                    s.gear = g;
                    s.sel = SEL_D;
                    s.since = 0.0; // no automatic shift during the sample
                    let o = step(m, &i, &mut s);
                    println!("CURVE {id},{lvl},{g},{r:.2},{v:.3},{:.3}", o.force);
                }
            }
        }
    }
}


/// Engine upgrade = power only (same shift speeds); Transmission upgrade = 15 % longer gears per level. The stock
/// car meets its top speed at 95 % of the redline in top gear (overdrive cars: in the gear below, the overdrive
/// cruises at low revs); more Engine on the stock Transmission hits the rev limiter in that gear instead;
/// Transmission 3 lets even Engine 3 reach its full top speed. Wherever the
/// top speed is below the limiter, top gear still pushes the stock force there, minus at most 5 % when the top
/// speed falls right at the redline (past the torque peak, like a real car geared to its limit). Player 2026-11-01.
#[test]
fn engine_adds_power_transmission_lengthens_gears() {
    // stock Main.obj base force per model (police cars are stronger = more room)
    const FBASE: [f32; 9] = [0.0, 2000.0, 1300.0, 1700.0, 2300.0, 1800.0, 1300.0, 2200.0, 2500.0];
    for idx in 1..=8usize {
        let m = &MODELS[idx];
        let mut i = inp(m, 60.0, 2000.0);
        i.fbase = FBASE[idx];
        let r0 = wheel_r(m, &i, 2);
        i.upgrade = 3;
        assert_eq!(wheel_r(m, &i, 2), r0, "{}: Engine 3 leaves 2nd gear's revs alone", m.name);
        i.trans = 3;
        let r3 = wheel_r(m, &i, 2);
        assert!((r0 / r3 - 1.45).abs() < 1e-4, "{}: Transmission 3 = 45 % longer ({r0} -> {r3})", m.name);
        for up in 0..4 {
            for tr in 0..4 {
                let mut i = inp(m, 0.0, 2000.0);
                i.fbase = FBASE[idx];
                i.upgrade = up;
                i.trans = tr;
                i.fmax = i.fbase + 200.0 * up as f32;
                i.f = i.fmax;
                i.v = design_speed(&i);
                let g_ts = (m.gears - m.od) as i32; // top gear, or the gear below an overdrive
                let r_top = wheel_r(m, &i, g_ts);
                if up == 0 && tr == 0 {
                    assert!((r_top - TOP_AT).abs() < 1e-4, "{}: stock top speed at 95 % ({r_top})", m.name);
                }
                if tr == 0 && up > 0 {
                    assert!(r_top > 1.0, "{}: E{up} T0 hits the rev limiter in gear {g_ts} ({r_top})", m.name);
                    continue;
                }
                if tr == 3 {
                    assert!(r_top < 1.0, "{}: E{up} T3 reaches its full top speed ({r_top})", m.name);
                }
                if r_top >= 1.0 && m.od == 0 {
                    continue; // rev-limited in top gear: that is the point
                }
                // an overdrive still reaches the top speed, at low revs
                assert!(m.od == 0 || wheel_r(m, &i, m.gears as i32) < 0.9, "{}: overdrive cruises", m.name);
                let mut s = new_state(m);
                s.gear = m.gears as i32;
                s.sel = SEL_D;
                s.since = 0.0;
                let k = step(m, &i, &mut s).force / i.fmax;
                assert!((0.95..=1.0001).contains(&k), "{}: E{up} T{tr} top-gear force at top speed x{k}", m.name);
            }
        }
    }
}

/// Automatic kickdown (player 2026-11-01: "braking at gear 5 to gear-3 speed, then gas: it stays in 5th"):
/// gas held for the box's own delay -> ONE shift to the lowest gear below the upshift point; coasting down
/// follows the speed one gear at a time and never shifts back up.
#[test]
fn automatic_kicks_down_after_its_delay_and_coasts_down() {
    let rover = &MODELS[3];
    let thunder = &MODELS[5];
    for (m, from, v, want) in [(rover, 5, 45.0, 3), (thunder, 3, 40.0, 2)] {
        let mut s = new_state(m);
        s.sel = SEL_D;
        s.gear = from;
        s.since = 5.0;
        let mut i = inp(m, v, 2000.0);
        i.fbase = if m.name.starts_with("Rover") { 1700.0 } else { 1800.0 };
        let mut t = 0.0;
        while s.gear == from && t < 3.0 {
            step(m, &i, &mut s);
            t += i.dt;
        }
        assert_eq!(s.gear, want, "{}: kicks down to {want}", m.name);
        assert!((t - m.kick).abs() < 0.05, "{}: after its {} s delay (took {t:.2})", m.name, m.kick);
    }
    assert!(thunder.kick > MODELS[1].kick && MODELS[1].kick > rover.kick, "clunky 1960 box slowest, Rover quickest");
    // coast down from top speed, no gas
    let mut s = new_state(rover);
    s.sel = SEL_D;
    s.gear = 6;
    let mut i = inp(rover, 140.0, 0.0);
    i.fbase = 1700.0;
    let mut gears = vec![6];
    while i.v > 0.0 {
        i.v -= 0.05; // 3 km/h per second
        step(rover, &i, &mut s);
        if *gears.last().unwrap() != s.gear {
            gears.push(s.gear);
        }
    }
    assert!(gears.windows(2).all(|w| w[1] == w[0] - 1), "coasting: one gear at a time, never up: {gears:?}");
    assert_eq!(*gears.last().unwrap(), 1);
}

/// Engine braking (2026-11-01: was ~4 % of the drive force, 0.001-0.08 g): manual top gear at 90 % revs now
/// 0.03-0.08 g like a real car, low gears stronger, the rotary Alpha weak; automatics (11-14) the engine's whole drag
/// at its slipping revs.
#[test]
fn engine_braking_is_real_strength() {
    const FBASE: [f32; 9] = [0.0, 2000.0, 1300.0, 1700.0, 2300.0, 1800.0, 1300.0, 2200.0, 2500.0];
    const ACCEL: [f32; 9] = [0.0, 2.0, 1.0, 1.5, 2.0, 1.25, 1.0, 2.25, 2.5];
    const MASS: [f32; 9] = [0.0, 1000.0, 800.0, 1200.0, 1000.0, 1200.0, 800.0, 1000.0, 1000.0];
    let decel = |idx: usize, gear: i32| {
        let m = &MODELS[idx];
        let mut i = inp(m, 0.0, 0.0);
        i.fbase = FBASE[idx];
        i.fmax = FBASE[idx];
        i.f = FBASE[idx];
        i.accel = ACCEL[idx];
        i.v = 0.9 * gear_speed(&i) * m.gt_of(gear);
        let mut s = new_state(m);
        s.gear = gear;
        s.sel = SEL_D;
        s.since = 0.0;
        s.eng = 0.9; // coasting from speed: the engine was at the wheels' revs (90 %)
        // 2026-11-14: an automatic's open converter pulls the engine to its coasting revs through the fluid, not
        // in one step - measure after 1 s of steady overrun at this speed (the box held in this gear)
        let mut f = 0.0;
        for _ in 0..60 {
            s.since = 0.0;
            s.gear = gear;
            f = step(m, &i, &mut s).force;
        }
        -2.0 * f / MASS[idx] / 9.81
    };
    for idx in 1..=8usize {
        let m = &MODELS[idx];
        let (top, low) = (decel(idx, m.gears as i32), decel(idx, 1));
        assert!(low > top && top > 0.0, "{}: 1st brakes harder than top ({low:.3} vs {top:.3} g)", m.name);
        let (lo, hi) = match (m.kind, idx) {
            // 2026-11-14: through a slipping converter the whole drag of the slower-turning engine (COAST_EB 1.0;
            // before: x0.4, 0.008-0.035) - the manuals' band, the slip and coasting upshifts make it gentler in driving
            (Kind::Auto, _) => (0.03, 0.08),
            (_, 7) => (0.008, 0.025), // rotary
            _ => (0.03, 0.08),
        };
        assert!((lo..=hi).contains(&top), "{}: top gear at 90 % revs {top:.3} g", m.name);
    }
}

/// Clutch dump (player: Shift + gas, then let go) and the landing kick (gas while the driven wheels are in the
/// air, then touch down) push harder for a moment and fade; one driven wheel up = a smaller kick; the AI gets
/// the landing kick too (it has no clutch pedal). Never tested before 2026-11-01.
#[test]
fn clutch_dump_and_landing_kick() {
    let m = &MODELS[4]; // Cosmo 6MT
    let base = |ai: bool, v: f32| {
        let mut i = inp(m, v, 2000.0);
        i.ai = ai;
        let mut s = new_state(m);
        s.gear = if ai { 2 } else { 1 };
        (i, s)
    };
    // clutch dump in 1st at 5 km/h
    let (mut i, mut s) = base(false, 5.0);
    let plain = step(m, &i, &mut new_state(m)).force;
    i.clutch = true;
    for _ in 0..60 {
        step(m, &i, &mut s);
    }
    assert!(s.eng > 0.9, "clutch in + gas: revs up ({})", s.eng);
    i.clutch = false;
    let dump = step(m, &i, &mut s).force;
    assert!(dump > 1.5 * plain, "the dump kicks ({dump} vs {plain})");
    for _ in 0..60 {
        step(m, &i, &mut s);
    }
    let later = step(m, &i, &mut s).force;
    assert!(later < 1.05 * plain, "and fades within a second ({later} vs {plain})");
    // landing kick: 1 s airborne with gas, then touch down; one wheel up = smaller
    // (2nd gear at half revs: the kick is the gap between free revs and wheel revs, so near the limiter it is small)
    for ai in [false, true] {
        let land = |kc_air: f32| {
            let (mut i, mut s) = base(ai, 30.0);
            s.gear = 2;
            let plain = step(m, &i, &mut s).force; // on the ground first: engine = wheel revs
            i.kc = kc_air;
            for _ in 0..60 {
                step(m, &i, &mut s);
            }
            i.kc = 1.0;
            step(m, &i, &mut s).force / plain
        };
        let (both, one) = (land(0.0), land(0.5));
        assert!(both > 1.3 && one > 1.05 && one < both, "ai {ai}: landing kick both {both:.2}, one wheel {one:.2}");
    }
}

/// HUD widescreen fix (player 2026-11-01): at 1920x1080 the game's x scale is 2.4 but y is 1.8. A batch is
/// narrowed by 1.8/2.4 and pinned to its own edge, so the speedometer (virtual 621..801) stays in the
/// bottom-right corner, its needle pivot (711) moves with the dial, centred pieces stay centred, 4:3 is
/// untouched, and a full-width backdrop is left alone.
#[test]
fn hud_unstretch_keeps_edges_and_groups() {
    use crate::hud::*;
    let (w, sx, sy) = (1920.0f32, 2.4f32, 1.8f32);
    let quad = |xs: [f32; 4]| {
        let mut v = vec![0u8; 4 * 0x1c];
        for (i, x) in xs.iter().enumerate() {
            v[i * 0x1c..i * 0x1c + 4].copy_from_slice(&(x * sx).to_le_bytes());
        }
        v
    };
    let xs = |v: &[u8]| (0..4).map(|i| f32::from_le_bytes(v[i * 0x1c..i * 0x1c + 4].try_into().unwrap()))
        .collect::<Vec<_>>();
    // speedometer dial 621..801 virtual: right edge stays at the screen edge, width x0.75
    let mut dial = quad([621.0, 801.0, 621.0, 801.0]);
    unstretch(&mut dial, 4, 0x1c, sx, sy, w);
    let d = xs(&dial);
    assert!((d[1] - (w + (801.0 * sx - w) * 0.75)).abs() < 0.01 && ((d[1] - d[0]) - 180.0 * sy).abs() < 0.01);
    // a needle around the pivot 711 maps with the same map: its pivot stays at the dial's centre
    let mut needle = quad([700.0, 760.0, 700.0, 760.0]);
    unstretch(&mut needle, 4, 0x1c, sx, sy, w);
    let pivot = |x: f32| w + (x * sx - w) * 0.75;
    assert!((xs(&needle)[0] - pivot(700.0)).abs() < 0.01);
    assert!(((d[0] + d[1]) * 0.5 - pivot(711.0)).abs() < 0.01, "dial centre = needle pivot");
    // centred piece stays centred; a left piece keeps x = 0
    let mut mid = quad([350.0, 450.0, 350.0, 450.0]);
    unstretch(&mut mid, 4, 0x1c, sx, sy, w);
    let m = xs(&mid);
    assert!(((m[0] + m[1]) * 0.5 - w * 0.5).abs() < 0.01);
    let mut left = quad([0.0, 120.0, 0.0, 120.0]);
    unstretch(&mut left, 4, 0x1c, sx, sy, w);
    assert_eq!(xs(&left)[0], 0.0);
    // full-width backdrop and a 4:3 screen: untouched
    let mut full = quad([0.0, 800.0, 0.0, 800.0]);
    let before = full.clone();
    unstretch(&mut full, 4, 0x1c, sx, sy, w);
    assert_eq!(full, before);
    let mut four3 = quad([621.0, 801.0, 621.0, 801.0]);
    let before = four3.clone();
    unstretch(&mut four3, 4, 0x1c, 1.6, 1.6, 1280.0);
    assert_eq!(four3, before);
    assert_eq!((prim_verts(4, 2), prim_verts(5, 2), prim_verts(6, 3)), (6, 4, 5));
}

/// rpm dial: the needle reads rpm / dial max over 270 degrees on every car's own face (redline where the
/// red zone starts), and the face files are Main_01..08.dds.
#[test]
fn rpm_dial_needle_and_faces() {
    use crate::hud::*;
    for m in 1..=8usize {
        let (red, dial) = DIAL[m];
        assert!((dial_angle(m, 0.0)).abs() < 1e-6);
        assert!((dial_angle(m, 1.0) - red / dial * ARC).abs() < 1e-5, "redline at the red zone");
        assert_eq!(dial_angle(m, 1.3), ARC, "an over-rev stops at the dial's end");
        let mut name = [0u8; 48];
        face_name(m, &mut name);
        let want = format!("Data/Interface/HUD/SpeedBar/Main_{m:02}.dds");
        assert_eq!(&name[..want.len()], want.as_bytes());
        assert_eq!(name[want.len()], 0);
    }
    assert_eq!(DIAL[7], (10000.0, 11000.0), "Alpha: player's numbers");
    assert_eq!((DIAL[3].1, DIAL[4].1, DIAL[5].1, DIAL[8].1), (6500.0, 8500.0, 5500.0, 9500.0));
}

/// The Transmission upgrade no longer adds launch (player 2026-11-01): its +0.2 accel per level is taken back
/// out; the damage reduction in the game's value stays.
#[test]
fn transmission_adds_no_launch() {
    assert_eq!(launch_accel(2.0, 2.0, 0), 2.0);
    assert!((launch_accel(2.6, 2.0, 3) - 2.0).abs() < 1e-6, "T3 on a 2.0 car: back to 2.0");
    assert!((launch_accel(2.6 * 0.7, 2.0, 3) - 2.0 * 0.7).abs() < 1e-6, "damage (x0.7) kept");
    assert_eq!(launch_accel(1.5, 0.0, 2), 1.5, "no base value: left alone");
    // in a drive step: T3 pulls exactly like T0 in 1st gear
    let m = &MODELS[4];
    let force = |trans: i32| {
        let mut i = inp(m, 10.0, 2000.0);
        i.trans = trans;
        i.accel = launch_accel(2.0 + 0.2 * trans as f32, 2.0, trans);
        let mut s = new_state(m);
        s.gear = 1;
        step(m, &i, &mut s).force
    };
    assert_eq!(force(0), force(3), "T3 launch = T0 launch");
}

/// Human-like AI shifting (player 2026-11-01): one driver per car, skill by role, varying shift to shift.
#[test]
fn ai_drives_like_a_human() {
    // first upshift from 1st with the speed rising 6 km/h/s: (revs at the shift, the shift's duration)
    let first_up = |m: &Model, role: u8, seed: u32, t: f32| {
        let mut s = new_state(m);
        s.rng = seed;
        s.gear = 1;
        let mut i = inp(m, 5.0, 2000.0 * t);
        i.ai = true;
        i.role = role;
        let g_v = 2000.0 * 0.06 * m.gt_of(1);
        loop {
            step(m, &i, &mut s);
            if s.gear == 2 {
                return (i.v / g_v, s.shift_t, s.skill);
            }
            i.v += 0.1;
            assert!(i.v < 1.2 * g_v, "{} role {role}: never shifted out of 1st", m.name);
        }
    };
    let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
    for idx in [2usize, 4, 6, 7, 8] {
        let m = &MODELS[idx];
        let runs = |role: u8, t: f32| (1..=40u32).map(|k| first_up(m, role, k * 7919, t)).collect::<Vec<_>>();
        let racers = runs(ROLE_RACER, 1.0);
        let traffic = runs(ROLE_TRAFFIC, 1.0);
        let cruising = runs(ROLE_TRAFFIC, 0.3);
        let r_rac: Vec<f32> = racers.iter().map(|x| x.0).collect();
        let r_trf: Vec<f32> = traffic.iter().map(|x| x.0).collect();
        let r_cru: Vec<f32> = cruising.iter().map(|x| x.0).collect();
        // racers rev it out (a slow reaction may touch the limiter), traffic shifts earlier, cruising short-shifts
        // a street crowd (2026-11-08): enthusiasts rev it out, a wannabe short-shifts a little (0.82 + 0.13 x 0.2)
        assert!(r_rac.iter().all(|&r| (0.83..=1.06).contains(&r)), "{}: racer shift revs {r_rac:?}", m.name);
        // street racers rev higher than traffic flooring it, but they are enthusiasts, not pros: a smaller gap
        assert!(mean(&r_trf) < mean(&r_rac) - 0.015, "{}: traffic {} vs racers {}", m.name, mean(&r_trf), mean(&r_rac));
        assert!(r_cru.iter().all(|&r| r < 0.60) && mean(&r_cru) < 0.53, "{}: light-throttle traffic short-shifts {r_cru:?}",
                m.name);
        // every driver is different, the same driver is the same
        let spread = r_rac.iter().cloned().fold(0.0f32, f32::max) - r_rac.iter().cloned().fold(9.0f32, f32::min);
        assert!(spread > 0.02, "{}: racers all alike ({spread})", m.name);
        assert_eq!(first_up(m, ROLE_RACER, 4242, 1.0).0, first_up(m, ROLE_RACER, 4242, 1.0).0);
        // skill by role
        assert!(racers.iter().all(|x| (0.20..=0.92).contains(&x.2)) && traffic.iter().all(|x| x.2 <= 0.35));
        let t_rac: Vec<f32> = racers.iter().map(|x| x.1).collect();
        let t_trf: Vec<f32> = traffic.iter().map(|x| x.1).collect();
        if m.kind == Kind::Manual {
            // a person's shift: racers about the box's time, traffic slower, sloppy drivers fumble now and then
            // traffic shifts slower than the street racers (enthusiasts shift slower than pros did: 1.2 -> 1.08)
            assert!(mean(&t_trf) > 1.08 * mean(&t_rac), "{}: shift time traffic {} racers {}", m.name,
                    mean(&t_trf), mean(&t_rac));
            assert!((0.8 * m.shift_time..1.45 * m.shift_time).contains(&mean(&t_rac)), "{}: racers {}", m.name,
                    mean(&t_rac));
            let fumbles = (1..=400u32).filter(|&k| first_up(m, ROLE_TRAFFIC, k * 104_729, 1.0).1
                                              > 1.9 * 1.25 * m.shift_time).count();
            assert!((4..=60).contains(&fumbles), "{}: {fumbles}/400 traffic shifts fumbled", m.name);
        } else {
            // the F1 robot shifts in its own time whoever drives
            assert!(t_rac.iter().chain(&t_trf).all(|&t| t == m.shift_time), "{}: F1 shift times", m.name);
        }
    }
    // braking from high in 5th: one gear at a time while the stock code brakes, never into over-revs, 1st at
    // the stop - so it comes off the brake in a gear that pulls
    let m = &MODELS[4]; // Cosmo 6MT
    for role in [ROLE_RACER, ROLE_TRAFFIC] {
        for seed in [11u32, 222, 3333] {
            let mut s = new_state(m);
            s.rng = seed;
            s.gear = 5;
            let mut i = inp(m, 0.8 * 120.0 * m.gt_of(5), 0.0);
            i.ai = true;
            i.role = role;
            i.pedal = 1.0;
            let mut seen = vec![5];
            while i.v > 0.0 {
                ai_braking(m, &i, &mut s);
                if *seen.last().unwrap() != s.gear {
                    let r = i.v / (120.0 * m.gt_of(s.gear));
                    assert!(r < 0.9 || s.gear == 1, "role {role}: downshift to {} at {r:.2} revs", s.gear);
                    seen.push(s.gear);
                }
                i.v -= 0.4; // ~0.7 g
            }
            assert_eq!(*seen.last().unwrap(), 1, "role {role}: 1st at the stop {seen:?}");
            assert!(seen.windows(2).all(|w| w[1] < w[0]), "role {role}: only down while braking {seen:?}");
            // a racer works down gear by gear; a lazy driver braking hard may skip (5 -> 2), like people do
            if role == ROLE_RACER {
                assert!(seen.windows(2).filter(|w| w[0] - w[1] == 1).count() >= 3,
                        "seed {seed}: a racer downshifts gear by gear {seen:?}");
            }
        }
    }
    // an automatic's shift point follows the throttle; it never hunts at part throttle
    let m = &MODELS[1]; // Galant 4AT
    let half = first_up(m, ROLE_TRAFFIC, 5, 0.5).0;
    let full = first_up(m, ROLE_TRAFFIC, 5, 1.0).0;
    assert!(half < full - 0.1, "Galant: half throttle {half:.2} vs full {full:.2}");
}

/// Realistic gearing (player 2026-11-01): top speed halfway to the real car's, every acceleration x k with the
/// top speed held - engine x k plus (1 - k) of the game's linear drag (v / 0.06) given back.
#[test]
fn realistic_gearing_scales_acceleration_and_holds_top_speed() {
    // halfway top speeds from the stock base forces; police +10 % real; Off = untouched
    let (s, k) = real_scale(1, 2000.0, false, MODE_HALF);
    assert!((s * 120.0 - 155.0).abs() < 0.01 && k == REAL[1].half, "Galant {s} {k}");
    let (sp, _) = real_scale(1, 2000.0, true, MODE_HALF);
    assert!((sp * 120.0 - (120.0 + 209.0) / 2.0).abs() < 0.01, "Galant police {}", sp * 120.0);
    assert_eq!(real_scale(1, 2000.0, false, MODE_REAL).1, REAL[1].real);
    assert_eq!(real_scale(1, 2000.0, false, MODE_OFF), (1.0, 1.0));
    assert_eq!(real_scale(0, 2000.0, false, MODE_HALF), (1.0, 1.0), "unknown car untouched");
    for idx in 1..=8usize {
        let m = &MODELS[idx];
        let fbase = 2000.0;
        let (s_top, _) = real_scale(idx, fbase, false, MODE_HALF);
        for k in [1.0f32, 0.6, 0.3] {
            // what is left after the game's drag AND gravity along the slope (sin pitch)
            let net = |v: f32, g: i32, gas: f32, k: f32, slope: f32| {
                let mut i = inp(m, v, gas);
                i.fbase = fbase;
                i.fmax = fbase;
                i.s_top = s_top;
                i.punch = k;
                i.slope = slope;
                let mut st = new_state(m);
                st.gear = g;
                st.sel = SEL_D;
                st.since = 0.0;
                step(m, &i, &mut st).force - v * DRAG_PER_KMH - FORCE_PER_MS2 * GRAVITY * slope
            };
            for g in 1..=m.gears as i32 {
                for v in [10.0f32, 40.0, 80.0, 130.0] {
                    for gas in [2000.0f32, 0.0] {
                        for slope in [0.0f32, 0.31, -0.2, 0.66] {
                            // on flat ground everything is x k (top speed held); on ANY slope, on the gas or off it,
                            // the original game's FULL gravity comes on top - nothing is given back (player
                            // 2026-11-22: "turn off any helpers")
                            let (a1, ak) = (net(v, g, gas, 1.0, slope), net(v, g, gas, k, slope));
                            let gravity = FORCE_PER_MS2 * GRAVITY * slope;
                            let want = k * (a1 + gravity) - gravity;
                            assert!((ak - want).abs() <= 1e-3 * want.abs().max(1.0),
                                    "{} g{g} {v} km/h gas {gas} slope {slope}: net {ak} vs full gravity {want}", m.name);
                        }
                    }
                }
            }
        }
        // top speed: the new design speed is where full throttle in the top-speed gear meets the drag
        let vd = 2000.0 * 0.06 * s_top;
        let g = (m.gears - m.od) as i32;
        let mut i = inp(m, vd, 2000.0);
        i.fmax = 2000.0;
        i.s_top = s_top;
        i.punch = 0.5;
        let mut st = new_state(m);
        st.gear = g;
        st.sel = SEL_D;
        let left = step(m, &i, &mut st).force - vd * DRAG_PER_KMH;
        assert!(left.abs() < 0.03 * vd * DRAG_PER_KMH, "{}: at {vd:.0} km/h {left:.0} left over", m.name);
    }
}

/// player 2026-11-22, the Real-car Uber on a 41 deg mountain side: the car coasts up, rolls back, climbs and backs up
/// with the original game's FULL gravity - no climbing help at all ("turn off any helpers"; hillprobe measured 0.19 x
/// real gravity while the 2026-11-01 help acted).
#[test]
fn gravity_is_always_the_original_games() {
    let m = &MODELS[8]; // Uber F1
    let (s_top, k) = real_scale(8, 2000.0, false, MODE_REAL);
    assert!(k < 0.5, "Real-car Uber punch {k}");
    let side = 0.658f32; // sin(pitch) the player sat at, live 2026-11-22
    // the drive force of one step, the drag given back taken off (that one does not care about the slope)
    let run = |v: f32, gear: i32, sel: u8, gas: f32, slope: f32| {
        let mut i = inp(m, v, gas);
        i.s_top = s_top;
        i.punch = k;
        i.slope = slope;
        let mut st = new_state(m);
        st.gear = gear;
        st.sel = sel;
        st.since = 0.0;
        step(m, &i, &mut st).force - drag_back(&i)
    };
    // the slope adds NOTHING to the drive force - off the gas (coasting up in 1st / 2nd, rolling back tail first in 1st
    // = the gear against the roll, neutral, R) AND on the gas (climbing, rolling back while the engine cannot hold it,
    // backing up the hill in R, driving downhill): the game's own full gravity is all the slope does
    let cases = [(10.0f32, 1, SEL_D), (30.0, 2, SEL_D), (-20.0, 1, SEL_D), (-20.0, 0, SEL_N), (-5.0, -1, SEL_R),
                 (-3.0, 1, SEL_D), (40.0, 2, SEL_D)];
    for (v, gear, sel) in cases {
        for gas in [0.0f32, 2000.0] {
            for slope in [side, -side, 0.31, -0.3] {
                let extra = run(v, gear, sel, gas, slope) - run(v, gear, sel, gas, 0.0);
                assert!(extra.abs() < 1e-3, "{v} km/h gear {gear} gas {gas} slope {slope}: the slope adds {extra}");
            }
        }
    }
}

// ---- the engine as a spinning mass (player 2026-11-02) ----

/// free revs, neutral, floored for `secs` at frame time dt: (time to 50 % and 95 % of the way idle -> redline,
/// lowest and highest revs over the last second, limiter cuts per second over the last second)
fn free_rev(m: &Model, dt: f32, secs: f32) -> (f32, f32, f32, f32, f32) {
    let mut s = new_state(m);
    s.gear = 0;
    s.sel = SEL_N;
    let mut i = inp(m, 0.0, 2000.0);
    i.dt = dt;
    let (half, top) = (m.idle + 0.5 * (1.0 - m.idle), m.idle + 0.95 * (1.0 - m.idle));
    let (mut t_half, mut t_top) = (f32::NAN, f32::NAN);
    let (mut lo, mut hi, mut cuts0) = (f32::MAX, f32::MIN, 0);
    let n = (secs / dt) as usize;
    let last = n - (1.0 / dt) as usize;
    for k in 0..n {
        if k == last {
            cuts0 = s.cuts;
        }
        step(m, &i, &mut s);
        let t = (k + 1) as f32 * dt;
        if t_half.is_nan() && s.eng >= half { t_half = t; }
        if t_top.is_nan() && s.eng >= top { t_top = t; }
        if k >= last {
            lo = lo.min(s.eng);
            hi = hi.max(s.eng);
        }
    }
    (t_half, t_top, lo, hi, (s.cuts - cuts0) as f32)
}

/// Neutral, floored: the revs CLIMB (torque, not the old ease that slowed near the top and never arrived) in about
/// the car's rev_up, then each car's own limiter: hard cuts bounce fast and shallow, the Galant's fuel cut deep and
/// slow, the Rover's soft limiter hardly moves, the Thunder (none) runs past the redline into valve float and
/// stays there. The same at 30 and 144 FPS. Run with --nocapture for the table.
#[test]
fn free_revs_climb_and_bounce_off_each_cars_limiter() {
    use crate::model::Limiter;
    println!("model            rise  half/rise  last-second revs     cuts/s  (30 FPS)");
    for (idx, m) in MODELS.iter().enumerate().skip(1) {
        let (t_half, t_top, lo, hi, cuts) = free_rev(m, 1.0 / 144.0, 4.0);
        let (_, _, lo30, hi30, cuts30) = free_rev(m, 1.0 / 30.0, 4.0);
        println!("{idx} {:22} {t_top:.2}s  {:.2}   {lo:.3}..{hi:.3}  {cuts:4.0}   ({lo30:.3}..{hi30:.3} {cuts30:.0})",
                 m.name, t_half / t_top);
        assert!((t_top / m.rev_up - 0.95).abs() < 0.3, "{}: idle -> redline {t_top:.2} s vs {}", m.name, m.rev_up);
        let shape = t_half / t_top;
        assert!((0.35..0.7).contains(&shape), "{}: climbs steadily (half way at {shape:.2} of the time)", m.name);
        match m.limiter {
            Limiter::Hard => {
                assert!(hi < 1.015 && lo > 0.99 - m.lim_depth, "{}: hard cut {lo:.3}..{hi:.3}", m.name);
                assert!((6.0..30.0).contains(&cuts), "{}: hard cut bounces {cuts} /s", m.name);
            }
            Limiter::FuelCut => {
                assert!(hi < 1.015 && lo < 1.0 - 0.8 * m.lim_depth, "{}: fuel cut {lo:.3}..{hi:.3}", m.name);
                assert!((2.5..8.0).contains(&cuts), "{}: fuel cut bounces {cuts} /s", m.name);
            }
            Limiter::Soft => assert!(hi <= 1.0 && hi - lo < 0.01 && hi > 0.97, "{}: soft {lo:.3}..{hi:.3}", m.name),
            Limiter::None => assert!(lo > 1.02 && hi < 1.12 && hi - lo < 0.01, "{}: valve float {lo:.3}..{hi:.3}",
                                     m.name),
        }
        // 30 FPS: the engine runs in 2 ms sub-steps, so the same bounce
        assert!((cuts30 - cuts).abs() <= 0.25 * cuts + 1.0, "{}: {cuts30} cuts/s at 30 FPS vs {cuts}", m.name);
        assert!((hi30 - hi).abs() < 0.01 && (lo30 - lo).abs() < 0.02, "{}: 30 FPS range", m.name);
    }
}

/// Player 2026-11-02: "airborne, let go of the gas, the RPM still follows the airspeed; higher if I shift down".
/// Now in the air the driven wheels spin with the engine: off the gas the revs fall toward idle whatever the speed,
/// a downshift does not move them, the gas revs them to the limiter.
#[test]
fn in_the_air_the_revs_are_the_engines() {
    let m = &MODELS[4]; // Cosmo
    let mut i = inp(m, 0.0, 2000.0);
    let mut s = new_state(m);
    s.gear = 4;
    i.v = 0.8 * gear_speed(&i) * m.gt_of(4);
    for _ in 0..30 {
        step(m, &i, &mut s);
    }
    assert!((shown_rpm(&s) - 0.8).abs() < 0.03, "on the ground: the wheels' revs ({})", shown_rpm(&s));
    i.kc = 0.0;
    i.throttle = 0.0;
    for _ in 0..90 {
        step(m, &i, &mut s); // 1.5 s in the air, same airspeed
    }
    assert!(shown_rpm(&s) < 0.3, "lifted in the air: toward idle ({})", shown_rpm(&s));
    let before = shown_rpm(&s);
    s.dn = 1;
    step(m, &i, &mut s);
    assert_eq!(s.gear, 3);
    assert!(shown_rpm(&s) <= before + 0.01, "a downshift in the air does not raise them ({before} -> {})",
            shown_rpm(&s));
    i.throttle = 2000.0;
    for _ in 0..60 {
        step(m, &i, &mut s);
    }
    assert!(shown_rpm(&s) > 0.95, "gas in the air: up to the limiter ({})", shown_rpm(&s));
}

/// the extra force over `secs` against the same car with its engine already at the wheels' revs: the momentum
/// (force x s) a landing / clutch dump / neutral drop added
fn extra_impulse(m: &Model, i: &Input, s: &State, secs: f32) -> f32 {
    let (mut a, mut b) = (*s, *s);
    b.eng = 0.0; // steady twin: snap it to the wheels on its first step
    b.free = false;
    let mut total = 0.0;
    for k in 0..(secs / i.dt) as usize {
        let fa = step(m, i, &mut a).force;
        if k == 0 {
            b.eng = a.rpm.max(m.idle);
        }
        let fb = step(m, i, &mut b).force;
        total += (fa - fb) * i.dt;
    }
    total
}

/// Landing (player 2026-11-02: "lurch, try to make it realistic"; and the forward shove: "Realistic or not?").
/// The engine's spinning mass meets the car: revved up in the air it SHOVES the car on, lifted to idle it DRAGS it
/// back - the same momentum both ways, whether or not the gas is down, much bigger in 1st than in top gear (the
/// flywheel seen through a short gear is heavy), at most what the flywheel actually held.
#[test]
fn landing_shoves_or_drags_by_the_flywheels_momentum() {
    let m = &MODELS[4]; // Cosmo
    let jump = |gear: i32, r: f32, gas_air: bool, gas_land: bool| {
        let mut i = inp(m, 0.0, 2000.0);
        i.v = r * gear_speed(&i) * m.gt_of(gear);
        let mut s = new_state(m);
        s.gear = gear;
        for _ in 0..30 {
            step(m, &i, &mut s);
        }
        i.kc = 0.0;
        i.throttle = if gas_air { 2000.0 } else { 0.0 };
        for _ in 0..60 {
            step(m, &i, &mut s);
        }
        i.kc = 1.0;
        i.throttle = if gas_land { 2000.0 } else { 0.0 };
        let gap = s.eng - s.rpm.max(m.idle);
        (extra_impulse(m, &i, &s, 1.0), gap, i.v)
    };
    for gas_land in [false, true] {
        let (lurch, gap, _) = jump(2, 0.7, false, gas_land);
        assert!(gap < -0.3 && lurch < 0.0, "lifted in the air: a lurch back (gap {gap:.2}, {lurch:.0})");
        let (shove, gap, _) = jump(2, 0.5, true, gas_land);
        assert!(gap > 0.3 && shove > 0.0, "revved in the air: a shove (gap {gap:.2}, {shove:.0})");
    }
    // momentum: ~ J/(1+J) x the rev gap in km/h, 600 units = 1 m/s^2
    let (low, gap1, _) = jump(1, 0.3, true, true);
    let (top, gap6, _) = jump(6, 0.3, true, true);
    let i = inp(m, 0.0, 2000.0);
    let kmh = |g: i32, gap: f32| {
        let j = m.inertia_at(g);
        j / (1.0 + j) * gap * gear_speed(&i) * m.gt_of(g) / 3.6 * FORCE_PER_MS2
    };
    println!("1st: {low:.0} (flywheel {:.0}), 6th: {top:.0} (flywheel {:.0})", kmh(1, gap1), kmh(6, gap6));
    // the flywheel's momentum at the wheels goes with the gear ratio (its spin x ratio / wheel radius): 1st here is
    // 3.4x 6th, a little less as 1st's heavy flywheel slows the car with it (J / (1 + J))
    assert!(low > 2.2 * top, "1st shoves much harder than top ({low:.0} vs {top:.0})");
    assert!(low < 1.1 * kmh(1, gap1) && low > 0.5 * kmh(1, gap1), "1st: the flywheel's momentum");
}

/// Player 2026-11-02: "the car jerks forward if we rev the engine and put it in Drive or Reverse". A neutral drop:
/// the converter takes up the revved engine - forward in D, backward in R (half the flywheel's shove gets
/// through the fluid coupling; the heavy V8 flywheel makes up the rest).
#[test]
fn neutral_drop_shoves_the_way_of_the_gear() {
    let m = &MODELS[1]; // Galant automatic
    let drop = |press_up: bool, rev: bool| {
        let mut i = inp(m, 0.0, if rev { 2000.0 } else { 0.0 });
        let mut s = new_state(m);
        s.sel = SEL_N;
        for _ in 0..90 {
            step(m, &i, &mut s);
        }
        if press_up { s.up = 1 } else { s.dn = 1 }
        i.throttle = 2000.0;
        let mut total = 0.0;
        for _ in 0..30 {
            total += step(m, &i, &mut s).force * i.dt;
        }
        (total, s.sel)
    };
    let (d_rev, sel) = drop(true, true);
    let (d_cold, _) = drop(true, false);
    assert_eq!(sel, SEL_D);
    // 600 units x s = 1 m/s: a revved drop adds a few km/h in a jolt on top of the launch
    assert!(d_rev - d_cold > 300.0, "revved N -> D shoves forward ({d_rev:.0} vs {d_cold:.0})");
    let (r_rev, sel) = drop(false, true);
    let (r_cold, _) = drop(false, false);
    assert_eq!(sel, SEL_R);
    assert!(r_rev - r_cold < -300.0, "revved N -> R shoves backward ({r_rev:.0} vs {r_cold:.0})");
    // the same rev gap through a clutch (Clio, dump in 1st) pushes harder than through the converter
    let c = &MODELS[2];
    let mut i = inp(c, 0.0, 2000.0);
    i.clutch = true;
    let mut s = new_state(c);
    for _ in 0..90 {
        step(c, &i, &mut s);
    }
    i.clutch = false;
    let dump = extra_impulse(c, &i, &s, 0.5);
    println!("neutral drop D {:.0} / R {:.0}, Clio clutch dump {dump:.0}", d_rev - d_cold, r_rev - r_cold);
    assert!(dump > 0.0);
}

/// In gear at the limiter the power pulses on and off and the revs flutter a little (the driveline's give); the
/// Thunder (no limiter) held in 1 just runs out of breath past the redline; in D it shifts at 80 % anyway.
#[test]
fn in_gear_limiter_pulses_and_the_thunder_fades() {
    let c = &MODELS[2]; // Clio, hard cut
    let mut i = inp(c, 0.0, 2000.0);
    let mut s = new_state(c);
    s.gear = 2;
    i.v = 1.0 * gear_speed(&i) * c.gt_of(2);
    let (mut on, mut lo, mut hi, mut flips, mut last) = (0, f32::MAX, f32::MIN, 0, true);
    for k in 0..120 {
        let o = step(c, &i, &mut s);
        if k >= 60 {
            let p = o.force > 0.0;
            on += p as i32;
            flips += (p != last) as i32;
            last = p;
            lo = lo.min(s.eng);
            hi = hi.max(s.eng);
        }
    }
    println!("Clio 2nd on the limiter: power on {on}/60 frames, {flips} flips, revs {lo:.3}..{hi:.3}");
    assert!(flips >= 6 && on > 10 && on < 55, "the power pulses ({on} on, {flips} flips)");
    assert!(hi - lo > 0.003 && hi - lo < 0.04 && hi < 1.02, "the needle flutters ({lo:.3}..{hi:.3})");

    let m = &MODELS[5]; // Thunder held in 1
    let force = |r: f32| {
        let mut i = inp(m, 0.0, 2000.0);
        i.v = r * gear_speed(&i) * m.gt_of(1);
        let mut s = new_state(m);
        s.sel = SEL_1;
        s.gear = 1;
        let mut f = 0.0;
        for _ in 0..30 {
            f = step(m, &i, &mut s).force;
        }
        (f, s.gear)
    };
    let (f95, f105, f112, f116) = (force(0.95).0, force(1.05).0, force(1.12).0, force(1.16).0);
    println!("Thunder in 1: {f95:.0} {f105:.0} {f112:.0} {f116:.0}");
    assert!(f105 > 0.5 * f95, "past the redline it still pulls ({f105:.0} vs {f95:.0})");
    assert!(f112 < 0.6 * f95 && f112 > 0.0, "valve float: the power falls away ({f112:.0})");
    assert_eq!(f116, 0.0, "nothing left");
    assert_eq!(force(1.12).1, 1, "held in 1: no upshift");
}

/// Over-revving wears the engine out in real time (player 2026-11-02): the Thunder floating its valves in 1 lasts
/// minutes, not seconds; a money shift 30 % over is gone at once; on the limiter (or in neutral) nothing wears.
/// Blown: no drive, the revs wind down to nothing.
#[test]
fn over_revving_wears_the_engine_out_in_real_time() {
    let m = &MODELS[5];
    let mut i = inp(m, 0.0, 2000.0);
    i.v = 1.12 * gear_speed(&i) * m.gt_of(1);
    let mut s = new_state(m);
    s.sel = SEL_1;
    s.gear = 1;
    let mut t = 0.0;
    while !s.blown && t < 1200.0 {
        step(m, &i, &mut s);
        t += i.dt;
    }
    println!("Thunder floating its valves in 1 (r 1.12 at the wheels): blown after {t:.0} s");
    assert!((60.0..600.0).contains(&t), "minutes, not seconds ({t:.0} s)");
    assert_eq!(step(m, &i, &mut s).force, 0.0, "blown: no drive");
    for _ in 0..180 {
        step(m, &i, &mut s);
    }
    assert!(shown_rpm(&s) < 0.05 && !buzzing(m, &s), "it winds down to nothing ({})", shown_rpm(&s));

    // money shift: 3rd -> 2nd at a speed that is 130 % in 2nd
    let c = &MODELS[4];
    let mut i = inp(c, 0.0, 2000.0);
    i.v = 1.3 * gear_speed(&i) * c.gt_of(2);
    let mut s = new_state(c);
    s.gear = 3;
    step(c, &i, &mut s);
    s.dn = 1;
    for _ in 0..30 {
        step(c, &i, &mut s);
    }
    assert!(s.blown, "money shift 30 % over: gone within half a second (wear {})", s.wear);

    // on the limiter: no wear, a minute in neutral or in gear
    for (idx, gear) in [(2usize, 0), (4, 2), (3, 1), (1, 1)] {
        let m = &MODELS[idx];
        let mut i = inp(m, 0.0, 2000.0);
        let mut s = new_state(m);
        s.gear = gear;
        s.sel = if gear == 0 { SEL_N } else { SEL_1 };
        i.v = if gear == 0 { 0.0 } else { 1.0 * gear_speed(&i) * m.gt_of(gear) };
        for _ in 0..3600 {
            step(m, &i, &mut s);
        }
        assert_eq!(s.wear, 0.0, "{} gear {gear}: the limiter protects it", m.name);
    }
}

/// the rotary's rev warning buzzer (player 2026-11-02): from 90 % of the redline, only the Alpha
#[test]
fn rotary_buzzer() {
    for (idx, m) in MODELS.iter().enumerate() {
        let mut s = new_state(m);
        s.eng = 0.91;
        assert_eq!(buzzing(m, &s), idx == 7, "{}", m.name);
        s.eng = 0.89;
        assert!(!buzzing(m, &s));
    }
}

// ------------------------------------------------------------------ turn signals (lamps.rs, Milestone 3 #9)
use crate::lamps;

/// Rust decides exactly like the reference re-tools/blinksim.py on real routes from the game's own route
/// builder (testdata: `blinksim.py --fixtures`, the live map's cell kinds)
#[test]
fn signals_match_the_reference_on_real_routes() {
    let kinds: &[u8] = include_bytes!("../testdata/kinds.bin");
    let kind = |c: usize| kinds[c];
    let text = include_str!("../testdata/blink_fixtures.txt");
    let (mut pts, mut n, mut same, mut lit) = (Vec::new(), 0, 0, 0);
    let mut miss = Vec::new();
    for line in text.lines() {
        let mut w = line.split(' ');
        match w.next() {
            Some("route") => {
                pts = w.map(|p| {
                    let mut xz = p.split(',').map(|v| v.parse::<f32>().unwrap());
                    [xz.next().unwrap(), xz.next().unwrap()]
                }).collect();
            }
            Some("step") => {
                let v: Vec<f64> = w.map(|x| x.parse().unwrap()).collect();
                let (pos, fwd) = ([v[0] as f32, v[1] as f32], [v[2] as f32, v[3] as f32]);
                let right = [fwd[1], -fwd[0]];
                let got = lamps::decide(&kind, &pts, v[4] as usize, pos, fwd, right, 50.0 / 3.6, 0);
                n += 1;
                if got as f64 == v[5] { same += 1 } else { miss.push((n, got, v[5])) }
                lit += (v[5] != 0.0) as i32;
            }
            _ => {}
        }
    }
    println!("{same}/{n} decisions identical ({lit} signalling); differences {miss:?}");
    assert!(n > 400 && lit > 100);
    assert_eq!(same, n, "Rust and the reference disagree");
}

#[test]
fn junction_cells_follow_the_games_degree_rule() {
    let kinds: &[u8] = include_bytes!("../testdata/kinds.bin");
    let kind = |c: usize| kinds[c];
    // 500 high-degree blobs on the map (2026-11-05 survey): a point on one of them is a junction ...
    let (mut hits, mut cells) = (0, 0);
    for r in 1..599i32 {
        for c in 1..599i32 {
            let k = kinds[(r * 600 + c) as usize];
            if k != 3 && k != 4 {
                continue;
            }
            let deg = (-1..=1).flat_map(|dr| (-1..=1).map(move |dc| (dr, dc)))
                .filter(|&(dr, dc)| (dr, dc) != (0, 0) && kinds[((r + dr) * 600 + c + dc) as usize] == k).count();
            if deg >= 3 {
                cells += 1;
                let (x, z) = (-1198.0 + 4.0 * c as f32, 1198.0 - 4.0 * r as f32);
                hits += lamps::is_junction(&kind, x, z) as i32;
            }
        }
    }
    assert_eq!(hits, cells, "every high-degree line cell is found");
    // ... and open ground far from any road is not
    assert!(!lamps::is_junction(&kind, -1190.0, 1190.0));
}

#[test]
fn a_signal_blinks_86_a_minute_and_stops_300_ms_after_the_turn() {
    let mut b = lamps::Blinker::default();
    assert_eq!(b.update(-1, 1000), -1);
    assert!(lamps::phase_on(b.start, 1000) && lamps::phase_on(b.start, 1349));
    assert!(!lamps::phase_on(b.start, 1350) && !lamps::phase_on(b.start, 1699));
    assert!(lamps::phase_on(b.start, 1700), "a 700 ms period: on first");
    assert_eq!(b.update(-1, 2000), -1);
    assert_eq!(b.update(0, 2200), -1, "held 300 ms after the route straightens");
    assert_eq!(b.update(0, 2301), 0);
    // switching side restarts the phase ON
    b.update(-1, 5000);
    b.update(1, 5500);
    assert!(b.side == 1 && b.start == 5500 && lamps::phase_on(b.start, 5500));
    // the tick counter wraps after 49 days
    let mut w = lamps::Blinker::default();
    w.update(1, u32::MAX - 100);
    assert!(lamps::phase_on(w.start, 200), "300 ms in: on");
    assert_eq!(w.update(0, 150), 1, "251 ms after its last want, across the wrap: still on");
    assert_eq!(w.update(0, 250), 0, "351 ms: off");
}

#[test]
fn the_players_q_e_w_switches() {
    let mut s = lamps::Switches::default();
    assert_eq!(s.lit(0), (false, false));
    s.turn(-1, 100);
    assert_eq!(s.lit(100), (true, false), "Q: left, on at once");
    assert_eq!(s.lit(500), (false, false), "... off half a period later");
    s.turn(1, 600);
    assert_eq!(s.lit(600), (false, true), "E while left: right instead");
    s.turn(1, 900);
    assert_eq!(s.lit(900), (false, false), "E again: off");
    s.turn(-1, 1000);
    s.toggle_hazard(1100);
    assert_eq!(s.lit(1100), (true, true), "W: both, over the left signal");
    assert_eq!(s.lit(1500), (false, false));
    s.toggle_hazard(2000);
    assert_eq!(s.lit(2000 + 700 * 3), (true, false), "W again: the left signal is back");
}

#[test]
fn lamp_masks_follow_the_sides() {
    // the Galant's 6 amber points (Data/Vehicles/01/Main.msh, type 3): x < 0 = left
    let xs = [-0.73, 0.73, -0.5, 0.5, -0.73, 0.73];
    assert_eq!(lamps::lamp_mask(&xs, true, false), 0b010101);
    assert_eq!(lamps::lamp_mask(&xs, false, true), 0b101010);
    assert_eq!(lamps::lamp_mask(&xs, true, true), 0b111111);
    assert_eq!(lamps::lamp_mask(&xs, false, false), 0);
    // bit 31 is the reverse flag's, never a lamp's
    assert_eq!(lamps::lamp_mask(&[-1.0; 32], true, true), 0x7FFF_FFFF);
}

#[test]
fn reverse_lamps_with_r_engaged_or_rolling_back() {
    for player in [true, false] {
        assert!(lamps::reversing(Some(-1), 0.0, player), "R engaged, standing: on (a real car's are)");
        assert!(!lamps::reversing(Some(3), 80.0, player) && !lamps::reversing(None, 0.0, player));
        assert!(!lamps::reversing(Some(0), -0.5, player), "a creep of 0.5 km/h: off");
    }
    assert!(lamps::reversing(None, -5.0, false), "AI (stock reversing, no R), rolling back: on");
    assert!(lamps::reversing(Some(1), -3.0, false), "AI in 1st reversing out of a crash: on");
    assert!(!lamps::reversing(Some(1), -3.0, true), "you, 1st, rolling back down a hill: off (no R)");
}

#[test]
fn sqrt_without_libm() {
    for x in [0.0f32, 1e-6, 0.25, 2.0, 16.0, 1234.5, 3.0e6] {
        assert!((lamps::sqrt(x) - x.sqrt()).abs() <= 1e-6 * x.sqrt().max(1.0), "{x}");
    }
}

// ------------------------------------------------------------------ wheels in the air (Milestone 3 #1)

/// driven wheels in the air turn with the ENGINE through the engaged gear (player 2026-11-05 modal), for every
/// car - yours and the AI's - and are free (None: the asm spins them down, half every 3 s) when nothing connects
#[test]
fn driven_wheels_in_the_air_follow_the_engine() {
    for (idx, m) in MODELS.iter().enumerate().skip(1) {
        for ai in [false, true] {
            // cruising in a middle gear: on the ground the engine is locked to the wheels, so the wheel speed
            // the engine gives back must be the road speed
            let g = (m.gears as i32 + 1) / 2;
            let mut i = inp(m, 0.0, 600.0);
            i.ai = ai;
            let mut s = new_state(m);
            s.gear = g;
            s.sel = SEL_D;
            // the AI may shift up on its own: from 80 % revs even its next gear stays above an automatic's
            // converter stall (below it the converter rightly holds the engine faster than the wheels)
            i.v = if ai { 0.8 } else { 0.6 } * gear_speed(&i) * m.gt_of(g);
            // the AI driver may pick another gear: let it, and let any shift finish (an automatic slurs its revs
            // through a shift since 2026-11-13, so the engine is locked to the wheels only once it is done)
            for _ in 0..240 {
                step(m, &i, &mut s);
            }
            for _ in 0..120 {
                if s.shift_t <= 0.0 {
                    break;
                }
                step(m, &i, &mut s);
            }
            for _ in 0..30 {
                step(m, &i, &mut s); // settle in the gear it is in
            }
            let kmh = air_wheel_kmh(&s).expect("in gear: connected");
            assert!((kmh - i.v).abs() < 0.03 * i.v, "{} ai={ai} gear {g}: wheels {kmh:.1} vs road {:.1}", m.name, i.v);
            // floor it: the revs climb, so would the wheels
            let k0 = kmh;
            s.eng *= 1.2;
            assert!(air_wheel_kmh(&s).unwrap() > k0 * 1.15, "{}: more revs = faster wheels", m.name);
        }
        // neutral, clutch, a blown engine: free
        let mut i = inp(m, 40.0, 0.0);
        let mut s = new_state(m);
        s.gear = 0;
        s.sel = SEL_N;
        step(m, &i, &mut s);
        assert!(air_wheel_kmh(&s).is_none(), "{} neutral: free", m.name);
        if m.kind == Kind::Manual {
            s.gear = 2;
            i.clutch = true;
            step(m, &i, &mut s);
            assert!(air_wheel_kmh(&s).is_none(), "{} clutch in: free", m.name);
        }
        i.clutch = false;
        s.gear = 2;
        s.blown = true;
        step(m, &i, &mut s);
        assert!(air_wheel_kmh(&s).is_none(), "{} blown: free", m.name);
        // reverse: the wheels turn backwards
        let mut s = new_state(m);
        s.gear = -1;
        s.sel = SEL_R;
        let mut i = inp(m, -5.0, 300.0);
        i.v = -5.0;
        step(m, &i, &mut s);
        assert!(air_wheel_kmh(&s).is_some_and(|k| k < 0.0), "{} R: backwards", m.name);
        let _ = idx;
    }
}

// ------------------------------------------------------------------ shift-light bar (hud.rs, Milestone 3 #13)
#[test]
fn the_shift_bar_fills_then_flashes() {
    use crate::hud::*;
    let top = LED_TOP_MANUAL;
    let lit = |r: [u8; LEDS]| r.iter().filter(|&&x| x != 0).count();
    assert_eq!(led_rows(0.3, top, false, true), [0; LEDS], "idle: dark");
    let mut last = 0;
    for k in 0..=100 {
        let t = 0.5 + 0.47 * k as f32 / 100.0;
        let n = lit(led_rows(t.min(top - 1e-4), top, false, true));
        assert!(n >= last, "fills monotonically ({t})");
        last = n;
    }
    assert_eq!(last, LEDS - 1, "9 just under the top: the 10th IS the top");
    assert_eq!(led_rows(top, top, false, true), [1; LEDS], "full at the top");
    assert_eq!(led_rows(0.90, top, true, true), [2; LEDS], "flashing: all flash ...");
    assert_eq!(led_rows(0.90, top, true, false), [0; LEDS], "... on and off");
    assert_eq!(led_rows(0.95, LED_TOP_AUTO, false, true), [1; LEDS], "an automatic: full, no flash");
    // layout: centred at the top, the same size on 4:3 and 16:9 of the same height, inside the screen
    for (w, h) in [(1920.0, 1080.0), (1440.0, 1080.0), (1280.0, 720.0)] {
        let r = bar_rect(w, h);
        assert!((0.5 * (r[0] + r[2]) - 0.5 * w).abs() <= 1.0 && r[1] > 0.0 && r[3] < 0.1 * h);
    }
    let (a, b) = (bar_rect(1920.0, 1080.0), bar_rect(1440.0, 1080.0));
    assert_eq!(a[2] - a[0], b[2] - b[0]);
    // quads: the frame + one per lit LED, inside the bar; texture rows right; the texture is the embedded size
    let mut q = [[[0.0; 4]; 2]; LEDS + 1];
    let rows = led_rows(0.70, top, false, true);
    let n = bar_quads(a, &rows, &mut q);
    assert_eq!(n, 1 + lit(rows));
    assert_eq!(q[0][0], a);
    for k in 1..n {
        let (s, t) = (q[k][0], q[k][1]);
        assert!(s[0] >= a[0] && s[2] <= a[2] && s[1] == a[1] && s[3] == a[3], "{s:?}");
        assert!(t[1] > 64.0 / 256.0 && t[3] < 128.0 / 256.0, "lit = row 1: {t:?}");
    }
    assert_eq!(crate::SHIFTBAR_TEX.len(), 512 * 256 * 4);
}

#[test]
fn reverse_lamps_sit_beside_the_tail_lamps() {
    // the Galant's tail lamps (Data/Vehicles/01/Main.msh, type 2)
    let (l, r) = (lamps::rev_point(1, [-0.53, 0.34, -2.16]), lamps::rev_point(1, [0.54, 0.34, -2.16]));
    assert!((l[0] + 0.318).abs() < 1e-5 && (r[0] - 0.324).abs() < 1e-5 && l[1] == 0.34 && r[2] == -2.16);
    assert_eq!(lamps::rev_point(99, [1.0, 2.0, 3.0]), [0.6, 2.0, 3.0], "an unknown model: the default");
}

/// where each manual / F1 car should shift up at full throttle: the revs in gear g at which gear g + 1 first pushes
/// at least as hard at the same road speed (the real step(), realistic gearing 50/50). 1.00 = never before the
/// redline = rev it to the limiter. CR_CARS as print_curves. Shift light study, player 2026-11-07.
#[test]
#[ignore]
fn print_shift_points() {
    let cars = std::env::var("CR_CARS").expect("set CR_CARS");
    for spec in cars.split(',') {
        let p: Vec<&str> = spec.split(':').collect();
        let id: usize = p[0].parse().unwrap();
        let (fbase, accel0): (f32, f32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let m = &MODELS[id];
        if m.kind == Kind::Auto {
            continue;
        }
        for mode in [MODE_HALF, MODE_OFF] {
            for lvl in 0..4 {
                let (s_top, punch) = real_scale(id, fbase, false, mode);
                let fmax = fbase + 200.0 * lvl as f32;
                let force = |g: i32, v: f32| {
                    let i = Input { v, accel: accel0, f: fmax, fmax, fbase, throttle: 2000.0, pedal: 0.0, upgrade: lvl,
                                    trans: 0, kc: 1.0, clutch: false, dt: 1.0 / 60.0, power: 1.0, ai: false, role: 0,
                                    s_top, punch, slope: 0.0 };
                    let mut s = new_state(m);
                    s.gear = g;
                    s.since = 0.0;
                    let r = v / (gear_speed(&i) * m.gt_of(g));
                    s.eng = r.max(m.idle);
                    s.free = false;
                    s.sync = false;
                    step(m, &i, &mut s).force
                };
                let gs = fbase * 0.06 * s_top;
                let mut row = format!("SHIFT {id} {:<20} mode {mode} E{lvl}:", m.name);
                for g in 1..m.gears as i32 {
                    let mut at = 1.0f32;
                    for k in 40..=200 {
                        let r = k as f32 / 200.0;
                        let v = r * gs * m.gt_of(g);
                        if force(g + 1, v) >= force(g, v) {
                            at = r;
                            break;
                        }
                    }
                    row += &format!(" {g}>{}:{at:.3}", g + 1);
                }
                println!("{row}");
            }
        }
    }
}

/// full-throttle run from a standstill, shifting at the limiter: seconds each gear spends from a light threshold to
/// the limiter (the warning a shift light at that threshold gives). Drag = the measured linear drag. Player 2026-11-07.
#[test]
#[ignore]
fn print_shift_warning() {
    let cars = std::env::var("CR_CARS").expect("set CR_CARS");
    const TH: [f32; 6] = [0.85, 0.88, 0.92, 0.95, 0.97, 0.98];
    for spec in cars.split(',') {
        let p: Vec<&str> = spec.split(':').collect();
        let id: usize = p[0].parse().unwrap();
        let (fbase, accel0): (f32, f32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let m = &MODELS[id];
        if m.kind == Kind::Auto {
            continue;
        }
        for (mode, lvl) in [(MODE_HALF, 0), (MODE_HALF, 3), (MODE_REAL, 0)] {
            let (s_top, punch) = real_scale(id, fbase, false, mode);
            let fmax = fbase + 200.0 * lvl as f32;
            let dt = 1.0 / 60.0;
            let mut s = new_state(m);
            s.gear = 1;
            let mut v = 0.0f32;
            let mut t = 0.0f32;
            let mut hit = [[-1.0f32; 6]; 7];
            let mut top = [-1.0f32; 7];
            while t < 60.0 && s.gear <= m.gears as i32 - 1 {
                let i = Input { v, accel: accel0, f: fmax, fmax, fbase, throttle: 2000.0, pedal: 0.0, upgrade: lvl,
                                trans: 0, kc: 1.0, clutch: false, dt, power: 1.0, ai: false, role: 0, s_top, punch,
                                slope: 0.0 };
                let o = step(m, &i, &mut s);
                v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                t += dt;
                let g = s.gear as usize;
                let e = shown_rpm(&s);
                for (k, &th) in TH.iter().enumerate() {
                    if hit[g][k] < 0.0 && e >= th && s.shift_t <= 0.0 {
                        hit[g][k] = t;
                    }
                }
                if top[g] < 0.0 && (e >= 0.995 || s.cut) {
                    top[g] = t;
                    s.gear += 1;
                    s.shift_t = m.shift_time;
                }
            }
            let mut row = format!("WARN {id} {:<20} mode {mode} E{lvl}:", m.name);
            for g in 1..m.gears {
                row += &format!(" g{g}[");
                for k in 0..TH.len() {
                    row += &format!("{:.2} ", top[g] - hit[g][k]);
                }
                row += "]";
            }
            println!("{row}");
        }
    }
}

/// the shift light (player 2026-11-07: "the red blinking one is happen too early" -> "Smart, per gear. But can you make
/// the first gear at 90 percent?"): full throttle from a standstill through every gear of every manual / F1 car on the
/// real step(), shifting at the limiter; the light (fed the revs the needle shows) must start at 90 % in 1st, give
/// every other gear at least ~SHIFT_LEAD of warning but never start before 90 % or after 98 %, flash once per gear
/// (no flicker on the limiter's bounce), and the old fixed 88 % must have flashed far earlier in the top gears.
#[test]
fn the_shift_light_flashes_per_gear() {
    use crate::hud::*;
    // (model, base force, base accel): the stock Main.obj values (engine_curves.py)
    for (id, fbase, accel) in [(2usize, 1300.0f32, 1.0f32), (4, 2300.0, 2.0), (6, 1300.0, 1.0), (7, 2200.0, 2.25),
                               (8, 2500.0, 2.5)] {
        let m = &MODELS[id];
        for mode in [MODE_HALF, MODE_REAL, MODE_OFF] {
            let (s_top, punch) = real_scale(id, fbase, false, mode);
            let dt = 1.0 / 60.0;
            let mut s = new_state(m);
            s.gear = 1;
            let (mut v, mut t) = (0.0f32, 0.0f32);
            let mut light = ShiftLight::NEW;
            let mut tach = 0.15f32;
            // per gear: (revs, time) the light started, times it started, time of the limiter, time the old 88 % hit
            let mut start = [(-1.0f32, -1.0f32); 7];
            let mut starts = [0u32; 7];
            let mut limit = [-1.0f32; 7];
            let mut old = [-1.0f32; 7];
            let mut was = false;
            let mut at_limit = 0.0f32;
            while t < 90.0 && (s.gear as usize) < m.gears {
                let i = Input { v, accel, f: fbase, fmax: fbase, fbase, throttle: 2000.0, pedal: 0.0, upgrade: 0,
                                trans: 0, kc: 1.0, clutch: false, dt, power: 1.0, ai: false, role: 0, s_top, punch,
                                slope: 0.0 };
                let o = step(m, &i, &mut s);
                v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                t += dt;
                tach += (shown_rpm(&s) - tach) * (dt * 30.0).min(1.0); // the needle's smoothing (lib.rs TACH_RATE)
                let g = s.gear as usize;
                let on = light.update(tach, s.gear, dt);
                if on && !was {
                    starts[g] += 1;
                    if start[g].1 < 0.0 {
                        start[g] = (tach, t);
                    }
                }
                was = on;
                if old[g] < 0.0 && tach >= 0.88 && s.shift_t <= 0.0 {
                    old[g] = t;
                }
                // the hard cut fires at 1.0 - in the gear itself, not while the last shift's revs are still coming
                // down (2026-11-13: a real shift lets them fall instead of snapping)
                if limit[g] < 0.0 && s.shift_t <= 0.0 && !s.sync && (s.cut || shown_rpm(&s) >= 1.0) {
                    limit[g] = t;
                }
                // the driver shifts a reaction after the limiter: the limiter bounces a little first
                if limit[g] >= 0.0 {
                    at_limit += dt;
                    if at_limit >= 0.15 {
                        at_limit = 0.0;
                        s.up = 1; // the driver presses X (2026-11-13: a real shift - clutch, revs falling, clutch out)
                        s.cut = false;
                    }
                }
            }
            for g in 1..m.gears {
                let (r0, t0) = start[g];
                let who = format!("{} mode {mode} gear {g}", m.name);
                assert!(t0 >= 0.0 && limit[g] >= 0.0, "{who}: light {t0} limiter {}", limit[g]);
                assert_eq!(starts[g], 1, "{who}: one flash, no flicker");
                assert!((FLASH_MIN - 0.01..=FLASH_MAX + 0.02).contains(&r0), "{who}: starts at {r0:.3}");
                if g == 1 {
                    // the first frame at or past 90 %: a kei engine in 1st climbs ~1.7 % a frame at 60 fps
                    assert!(r0 >= FIRST_AT && r0 - FIRST_AT < 0.03, "{who}: 1st at 90 % ({r0:.3})");
                } else {
                    let warn = limit[g] - t0;
                    // the needle's own lag eats a frame or two; a 90 % floor can give more
                    if r0 < FLASH_MIN + 0.02 {
                        // the 90 % floor (never earlier than 1st gear): a very fast climb gets what is left from there
                        // (the first frame at or past 90 %: up to ~1.2 % a frame in a short gear)
                        println!("{who}: at the 90 % floor, {warn:.2} s before the limiter");
                    } else {
                        assert!(warn >= SHIFT_LEAD - 0.06, "{who}: only {warn:.2} s before the limiter at {r0:.3}");
                    }
                    assert!(r0 >= FLASH_MAX - 0.005 || warn <= SHIFT_LEAD + 0.12, "{who}: {warn:.2} s early at {r0:.3}");
                    assert!(t0 >= old[g], "{who}: never earlier than the old 88 %");
                }
            }
            let top = m.gears - 1;
            println!("{} mode {mode}: top gear {top} old 88 % flashed {:.2} s before the limiter, now {:.2} s (at {:.3})",
                     m.name, limit[top] - old[top], limit[top] - start[top].1, start[top].0);
        }
    }
}

/// the race crash of 2026-11-07 (crdrive.dll +0x6d81): a slot left by a removed car still held a vehicle address that
/// a new car's vehicle then reused; cr_wheel_air read the freed car through it. Now it never reads a car: a slot not
/// seen by cr_drive lately is ignored, and a fresh one answers from the axles saved from the live car. The stale
/// car pointer here is unmapped memory: reading it would kill this test process.
#[test]
fn a_removed_cars_slot_never_reads_the_freed_car() {
    use crate::*;
    let gl = g();
    let (old, fresh) = (SLOTS - 1, SLOTS - 2); // the far end of the table: no other test uses these
    let now = now_ms();
    gl.slots[old] = Slot { car: 0x0000_1000, pos: [0.0; 3], veh: 0x0BAD_0000, driven: 3, seen: now.wrapping_sub(5_000), model: 2,
                           police: false, st: drive::BLANK };
    assert_eq!(air_slot(0x0BAD_0000, now), None, "a car gone for 5 s: its slot is not used");
    assert_eq!(cr_wheel_air(0x0BAD_0000, 0, 0, 1.0 / 144.0), 0, "and nothing is read or written");
    gl.slots[fresh] = Slot { car: 0x0000_2000, pos: [0.0; 3], veh: 0x0BAD_1000, driven: 2, seen: now, model: 2, police: false,
                             st: drive::BLANK };
    assert_eq!(air_slot(0x0BAD_1000, now), Some(fresh));
    assert_eq!(cr_wheel_air(0x0BAD_1000, 0, 0, 1.0 / 144.0), 0, "a front wheel of a rear-driven car: saved axles");
    gl.slots[old].car = 0;
    gl.slots[fresh].car = 0;
}

/// over-rev pitch (player 2026-11-07): the sound keeps climbing past the redline at the same slope, every car, up to
/// PITCH_REV_MAX; idle and the redline unchanged
#[test]
fn the_engine_sound_keeps_rising_past_the_redline() {
    for m in MODELS.iter() {
        let mut s = new_state(m);
        let load = |s: &mut State, e: f32| {
            s.eng = e;
            sound_load(m, s)
        };
        assert!(load(&mut s, m.idle).abs() < 1e-6, "{}: idle = the stock idle pitch", m.name);
        assert!((load(&mut s, 1.0) - m.pitch_top).abs() < 1e-5, "{}: the redline as before", m.name);
        let slope = m.pitch_top / (1.0 - m.idle);
        let mut last = load(&mut s, 1.0);
        for k in 1..=50 {
            let e = 1.0 + k as f32 * 0.01;
            let l = load(&mut s, e);
            assert!(l > last, "{}: higher at {e}", m.name);
            assert!((l - (m.pitch_top + (e - 1.0) * slope)).abs() < 1e-4, "{}: same slope at {e}", m.name);
            last = l;
        }
        assert_eq!(load(&mut s, 2.5), load(&mut s, PITCH_REV_MAX), "{}: a screaming money-shift tops out", m.name);
    }
}

// ------------------------------------------------------------------ water (water.rs, player 2026-11-07)

/// a car standing level with its tyres on y = 0: Clio-like box (track 1.41, wheelbase 1.97, hard points 0.255 m up,
/// measured live), at speed `v` m/s along +z
fn water_car(v: f32, inv_mass: f32) -> (crate::water::Body, crate::water::Wheels) {
    use crate::water::*;
    let hp = [[-0.705, 0.255, 0.936], [0.705, 0.255, 0.936], [-0.705, 0.255, -1.038], [0.705, 0.255, -1.038]];
    let b = Body { leak: 1.0, up: [0.0, 1.0, 0.0], com: [0.0, 0.39, 0.0], v: [0.0, 0.0, v], w: [0.0; 3], inv_mass,
                   inv_inertia: [[0.0011, 0.0, 0.0], [0.0, 0.0009, 0.0], [0.0, 0.0, 0.0026]] };
    (b, Wheels { hp, tyre_y: [0.0; 4], floating: false })
}

#[test]
fn water_sqrt_is_exact_enough() {
    for k in 1..2000 {
        let x = k as f32 * 0.37;
        let r = crate::water::libm_sqrt(x);
        assert!((r * r - x).abs() <= 1e-5 * x, "{x}: {r}");
    }
    assert_eq!(crate::water::libm_sqrt(0.0), 0.0);
}

/// the stock water took 10 % a FRAME; this one is per second: the same slow-down at 30, 60 and 144 fps, it never
/// reverses the car, and deeper water slows harder (player: "not even speed differences on how deep we gets?")
#[test]
fn water_drag_is_the_same_at_any_frame_rate_and_grows_with_depth() {
    use crate::water::*;
    let after_1s = |depth: f32, fps: f32| {
        let (mut b, wh) = water_car(80.0 / 3.6, 1.0 / 800.0);
        let mut flood = [0.0; 4];
        let dt = 1.0 / fps;
        for _ in 0..fps as usize {
            if let Some((v, _)) = frame(&b, &wh, depth, &mut flood, dt, None) {
                b.v[2] = v[2];
            }
            assert!(b.v[2] > 0.0);
        }
        b.v[2] * 3.6
    };
    let mut last = 81.0;
    for depth in [0.05f32, 0.10, 0.20, 0.30, 0.40] {
        let (a, b, c) = (after_1s(depth, 30.0), after_1s(depth, 60.0), after_1s(depth, 144.0));
        println!("coasting into {:.0} cm at 80 km/h: after 1 s {b:.1} km/h (30 fps {a:.1}, 144 fps {c:.1})",
                 depth * 100.0);
        assert!((a - c).abs() < 0.03 * b && (b - c).abs() < 0.02 * b, "{depth}: frame rate changes it");
        assert!(b < last, "{depth}: deeper is slower");
        last = b;
    }
    assert!(after_1s(0.05, 60.0) > 60.0, "5 cm: a tug, not a wall");
    assert!(after_1s(0.30, 60.0) > 12.0, "30 cm: hard, but never the stock 3 km/h");
}

/// full throttle through water of a fixed depth on the real drive code (AI racer shifting, 50/50 realism): the speed
/// each car settles at. Deeper is slower for every car; the numbers are printed for the record.
#[test]
fn water_top_speeds_by_depth() {
    use crate::water::*;
    let cars = [(1usize, 2000.0f32, 2.0f32), (2, 1300.0, 1.0), (3, 1700.0, 1.5), (4, 2300.0, 2.0), (5, 1800.0, 1.25),
                (6, 1300.0, 1.0), (7, 2200.0, 2.25), (8, 2500.0, 2.5)];
    for (id, fbase, accel) in cars {
        let m = &MODELS[id];
        let (s_top, punch) = real_scale(id, fbase, false, MODE_HALF);
        let mut row = format!("{:<20}", m.name);
        let mut last = f32::MAX;
        for depth in [0.0f32, 0.10, 0.25, 0.40] {
            let mut s = new_state(m);
            s.gear = 1;
            s.sel = SEL_D;
            let mut v = 0.0f32; // km/h
            let (mut b, wh) = water_car(0.0, 1.0 / 1200.0);
            let mut flood = [0.0; 4];
            let dt = 1.0 / 60.0;
            for _ in 0..(60.0 / dt) as usize {
                let i = Input { v, accel, f: fbase, fmax: fbase, fbase, throttle: 2000.0, pedal: 0.0, upgrade: 0,
                                trans: 0, kc: 1.0, clutch: false, dt, power: 1.0, ai: true, role: ROLE_RACER, s_top,
                                punch, slope: 0.0 };
                let o = step(m, &i, &mut s);
                v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                b.v = [0.0, 0.0, v / 3.6];
                if depth > 0.0 {
                    if let Some((nv, _)) = frame(&b, &wh, depth, &mut flood, dt, None) {
                        v = nv[2] * 3.6;
                    }
                }
                v = v.max(0.0);
            }
            row += &format!(" {:>3.0} cm {v:>5.1} km/h |", depth * 100.0);
            assert!(v < last, "{}: {depth} m not slower", m.name);
            last = v;
        }
        println!("{row}");
    }
}

/// a 2-D car (heave + pitch, four suspension springs, gravity) standing in still water of depth `water`: the
/// water code moves it like Bullet would. Returns per second: (com height, nose minus tail height, wheel load share)
fn water_float_run(water: f32, secs: usize) -> Vec<(f32, f32, f32, f32, f32)> {
    water_float_run_k(water, secs, 1.0)
}

/// ... with a leak factor (1 / the model's SINK_K, x damage): (centre, nose - tail, wheel load, mean / least water over
/// the sills)
fn water_float_run_k(water: f32, secs: usize, leak: f32) -> Vec<(f32, f32, f32, f32, f32)> {
    use crate::water::*;
    let mass = 800.0f32;
    let (half_t, zf, zr, hp_y, reach) = (0.705f32, 0.936f32, -1.038f32, -0.134f32, 0.255f32 + 0.05);
    let inertia = mass * ((zf - zr + 1.7).powi(2) + BOX_H * BOX_H) / 12.0;
    let k_spring = mass * G / 4.0 / 0.05; // 5 cm sag under the car's weight
    let dt = 1.0 / 60.0;
    // com, pitch (+ = nose down): on the ground, or dropped onto deep water from 30 cm above it (as cars arrive)
    let y0 = if water > 0.6 { water + 0.3 } else { 0.39 };
    let (mut y, mut vy, mut th, mut wth) = (y0, 0.0f32, 0.0f32, 0.0f32);
    let mut flood = [0.0f32; 4];
    let mut out = vec![];
    let mut prev: Option<([f32; 3], [f32; 3])> = None;
    for step_i in 0..secs * 60 {
        let corner = |y: f32, th: f32, z: f32| (y + hp_y * th.cos() - z * th.sin(), hp_y * th.sin() + z * th.cos());
        let mut hp = [[0.0f32; 3]; 4];
        let mut tyre_y = [0.0f32; 4];
        let mut load = 0.0f32;
        let (mut fy, mut tq) = (-mass * G, 0.0f32);
        for i in 0..4 {
            let z = if i < 2 { zf } else { zr };
            let (cy, cz) = corner(y, th, z);
            hp[i] = [if i % 2 == 0 { -half_t } else { half_t }, cy, cz];
            // the spring pushes while the hard point is within reach of the ground (y = 0)
            let comp = reach - cy;
            if comp > 0.0 {
                let vz = vy - cz * wth; // point's vertical speed (approx)
                let f = (k_spring * comp - 0.15 * k_spring * vz * 0.1).max(0.0);
                fy += f;
                tq += -cz * f;
                load += f;
                tyre_y[i] = 0.0;
            } else {
                tyre_y[i] = cy - reach;
            }
        }
        // gravity + springs (Bullet's part), then the water's frame (the door's part)
        vy += fy / mass * dt;
        wth += tq / inertia * dt; // a lift at the front (z > 0) gives tq < 0: nose up
        let b = Body { leak, up: [0.0, th.cos(), th.sin()], com: [0.0, y, 0.0], v: [0.0, vy, 0.0], w: [wth, 0.0, 0.0], inv_mass: 1.0 / mass,
                       inv_inertia: [[1.0 / inertia, 0.0, 0.0], [0.0, 1.0 / inertia, 0.0], [0.0, 0.0, 1.0 / inertia]] };
        prev = frame(&b, &Wheels { hp, tyre_y, floating: load <= 0.0 }, water, &mut flood, dt, prev);
        if let Some((v, w)) = prev {
            vy = v[1];
            wth = w[0]; // rotation about x by th: y' = y cos th - z sin th, so w.x = d th / dt
        }
        y += vy * dt;
        th += wth * dt;
        if step_i % 60 == 59 {
            let nose = corner(y, th, zf).0 - corner(y, th, zr).0;
            let subs: Vec<f32> = hp.iter().map(|p| (water - (p[1] - SILL_BELOW_HP)).clamp(0.0, BOX_H)).collect();
            let mean = subs.iter().sum::<f32>() / 4.0;
            let least = subs.iter().cloned().fold(f32::MAX, f32::min);
            out.push((y, nose, load / (mass * G), mean, least));
        }
    }
    out
}

/// floats, then sinks (options modal): 25 cm keeps the wheels on the ground; 1 m lifts the car off within a few
/// seconds; it floods nose first and is resting on the bottom (wheels loaded again) within a minute
#[test]
fn water_floats_then_sinks_nose_first() {
    let shallow = water_float_run(0.25, 10);
    assert!(shallow.iter().all(|&(_, _, load, _, _)| load > 0.4), "25 cm: still on its wheels {shallow:?}");
    let deep = water_float_run(1.0, 200);
    for (t, &(y, nose, load, _, _)) in deep.iter().enumerate() {
        println!("1 m of water, t {:>2} s: centre {y:.2} m, nose - tail {nose:+.2} m, wheel load {:.0} %", t + 1,
                 load * 100.0);
    }
    let lifted = deep[..5].iter().any(|&(_, _, load, _, _)| load < 0.05);
    assert!(lifted, "1 m: it floats off its wheels");
    let peak = deep.iter().map(|d| d.0).fold(0.0f32, f32::max);
    assert!(peak > 0.6, "it rose with the water ({peak:.2})");
    assert!(deep[20..80].iter().any(|&(_, nose, _, _, _)| nose < -0.1), "the nose goes down first");
    let end = deep[deep.len() - 1];
    assert!(end.2 > 0.5 && end.0 < 0.5, "in the end it rests on the bottom: {end:?}");
}

/// the bob (player 2026-11-07: "going up and downs artificially quick", modal "Heavy and slow"): a floating Clio
/// dropped 30 cm above its float line in 2 m of water, heave only. With the added water mass + wave damping it bobs
/// slowly (period 1.4-2.6 s) and is mostly calm after two bobs; the old cork (no added mass) is printed beside it.
#[test]
fn water_floating_bob_is_heavy_and_slow() {
    use crate::water::*;
    let run = |heavy: bool| {
        let mass = 800.0f32;
        let water = 2.0f32;
        let (mut y, mut vy) = (water + 0.057 + 0.3, 0.0f32);
        let mut flood = [0.0f32; 4];
        let mut prev = None;
        let dt = 1.0 / 60.0;
        let mut ys = vec![];
        for _ in 0..(12.0 / dt) as usize {
            vy -= G * dt; // Bullet's gravity during the frame
            let hp_y = y - 0.134;
            let hp = [[-0.705, hp_y, 0.936], [0.705, hp_y, 0.936], [-0.705, hp_y, -1.038], [0.705, hp_y, -1.038]];
            let b = Body { leak: 1.0, up: [0.0, 1.0, 0.0], com: [0.0, y, 0.0], v: [0.0, vy, 0.0], w: [0.0; 3], inv_mass: 1.0 / mass,
                           inv_inertia: [[0.0011, 0.0, 0.0], [0.0, 0.0009, 0.0], [0.0, 0.0, 0.0026]] };
            let wh = Wheels { hp, tyre_y: [hp_y - 0.36; 4], floating: heavy };
            prev = frame(&b, &wh, water, &mut flood, dt, prev);
            if let Some((v, _)) = prev {
                vy = v[1];
            }
            y += vy * dt;
            ys.push(y);
        }
        // turning points of the bob: (time, height)
        let mut turns = vec![];
        for i in 1..ys.len() - 1 {
            if (ys[i] - ys[i - 1]) * (ys[i + 1] - ys[i]) < 0.0 {
                turns.push((i as f32 * dt, ys[i]));
            }
        }
        turns
    };
    let (cork, heavy) = (run(false), run(true));
    let show = |t: &Vec<(f32, f32)>| t.iter().take(8).map(|(a, b)| format!("{a:.2}s {b:.2}")).collect::<Vec<_>>();
    println!("old cork:  {:?}", show(&cork));
    println!("heavy:     {:?}", show(&heavy));
    assert!(heavy.len() >= 3, "it does bob");
    let period = 2.0 * (heavy[2].0 - heavy[1].0);
    let cork_period = 2.0 * (cork[2].0 - cork[1].0);
    let first = (heavy[1].1 - heavy[0].1).abs();
    let third = (heavy[3].1 - heavy[2].1).abs();
    println!("period {period:.2} s (cork {cork_period:.2} s), swing {first:.3} m -> {third:.3} m two half-bobs later");
    assert!((1.4..2.6).contains(&period), "slow: {period}");
    assert!(period > 1.8 * cork_period, "much slower than the cork");
    assert!(third < 0.45 * first, "calms down: {first} -> {third}");
}

/// a FORD (2026-11-14, player: water "unrealistically stopping power"): the 2-D Clio (heave + pitch on four springs,
/// gravity, 800 kg) rolls at v0 down an 8 % ramp into still water (surface y = 0), crosses `flat` metres at `depth`,
/// climbs out. `drive` = a pushing force (N) shared by the wheels' load (0 = coasting). Returns (speed at the end of
/// the flat km/h, lowest speed km/h, worst one-frame deceleration g, most nose-up deg, lowest wheel load share,
/// metres it got into the flat (flat = crossed it))
fn water_ford(depth: f32, flat: f32, v0: f32, drive: f32) -> (f32, f32, f32, f32, f32, f32) {
    water_ford_fps(depth, flat, v0, drive, 60.0, 0.0).0
}

/// ... at a frame rate, the water's surface at `surface` (-1000 = the same ramp dry); also returns the fastest the body
/// ever rose (m/s) and the highest the centre got over its start
fn water_ford_fps(depth: f32, flat: f32, v0: f32, drive: f32, fps: f32, surface: f32) -> ((f32, f32, f32, f32, f32, f32), f32, f32) {
    use crate::water::*;
    let mass = 800.0f32;
    let (half_t, zf, zr, hp_y, reach) = (0.705f32, 0.936f32, -1.038f32, -0.134f32, 0.255f32 + 0.05);
    let inertia = mass * ((zf - zr + 1.7).powi(2) + BOX_H * BOX_H) / 12.0;
    let k_spring = mass * G / 4.0 / 0.05;
    let dt = 1.0 / fps;
    let dry = 0.10f32; // the road before the ramp, over the water
    let ramp = (dry + depth) / 0.08;
    let (x_in, x_out) = (ramp, ramp + flat); // the flat, x from the top of the ramp
    let ground = |x: f32| {
        if x < 0.0 { dry } else if x < x_in { dry - 0.08 * x } else if x < x_out { -depth }
        else { (-depth + 0.08 * (x - x_out)).min(dry) }
    };
    let mut x = -5.0f32;
    let (mut y, mut vy, mut th, mut wth, mut vz) = (dry + 0.39, 0.0f32, 0.0f32, 0.0f32, v0 / 3.6);
    let mut flood = [0.0f32; 4];
    let mut prev: Option<([f32; 3], [f32; 3])> = None;
    let (mut v_end, mut v_min, mut g_max, mut nose_up, mut load_min) = (f32::NAN, f32::MAX, 0.0f32, 0.0f32, f32::MAX);
    let (mut rise_max, mut high) = (0.0f32, f32::MIN);
    for _ in 0..(40.0 / dt) as usize {
        let corner = |y: f32, th: f32, z: f32| (y + hp_y * th.cos() - z * th.sin(), hp_y * th.sin() + z * th.cos());
        let mut hp = [[0.0f32; 3]; 4];
        let mut tyre_y = [0.0f32; 4];
        let mut load = 0.0f32;
        let (mut fy, mut tq) = (-mass * G, 0.0f32);
        for i in 0..4 {
            let z = if i < 2 { zf } else { zr };
            let (cy, cz) = corner(y, th, z);
            let gy = ground(x + cz);
            hp[i] = [if i % 2 == 0 { -half_t } else { half_t }, cy, x + cz];
            let comp = reach - (cy - gy);
            if comp > 0.0 {
                let vpt = vy - cz * wth;
                // damping ~0.3 of critical (a real damper)
                let f = (k_spring * comp - 0.043 * k_spring * vpt).max(0.0);
                fy += f;
                tq += -cz * f;
                load += f;
                tyre_y[i] = gy;
            } else {
                tyre_y[i] = cy - reach;
            }
        }
        vy += fy / mass * dt;
        wth += tq / inertia * dt;
        // the slope: gravity along it on the wheels' share; the drive likewise
        let share = (load / (mass * G)).min(1.0);
        let slope = (ground(x + 0.5) - ground(x - 0.5)).clamp(-0.2, 0.2);
        vz += (drive * share / mass - G * slope * share) * dt;
        let before = vz;
        let b = Body { leak: 1.0, up: [0.0, th.cos(), th.sin()], com: [0.0, y, x], v: [0.0, vy, vz], w: [wth, 0.0, 0.0],
                       inv_mass: 1.0 / mass,
                       inv_inertia: [[1.0 / inertia, 0.0, 0.0], [0.0, 1.0 / inertia, 0.0], [0.0, 0.0, 1.0 / inertia]] };
        prev = frame(&b, &Wheels { hp, tyre_y, floating: load <= 0.0 }, surface, &mut flood, dt, prev);
        if let Some((v, w)) = prev {
            vy = v[1];
            vz = v[2];
            wth = w[0];
        }
        g_max = g_max.max((before - vz) / dt / G);
        rise_max = rise_max.max(vy);
        y += vy * dt;
        th += wth * dt;
        x += vz * dt;
        high = high.max(y - (dry + 0.39));
        if std::env::var("FORD_TRACE").is_ok() && x > x_in - 4.0 && x < x_out + 1.0 {
            let fs = (water_ford_sill(&hp, 0) + water_ford_sill(&hp, 1)) * 0.5;
            let rs = (water_ford_sill(&hp, 2) + water_ford_sill(&hp, 3)) * 0.5;
            println!("  x {:>6.2} (flat from {x_in:.1}) v {:>5.1} km/h  decel {:>5.2} g  nose up {:>5.1} deg  water over front sill \
                      {:>5.2} rear {:>5.2}  wheel load {:>3.0} %", x, vz * 3.6, (before - vz) / dt / G, -th.to_degrees(),
                     -fs, -rs, share * 100.0);
        }
        if x > x_in && x < x_out {
            v_min = v_min.min(vz * 3.6);
            nose_up = nose_up.max(-th.to_degrees());
            load_min = load_min.min(share);
        }
        if x >= x_out && v_end.is_nan() {
            v_end = vz * 3.6;
        }
        if vz < 0.05 || x > x_out + 30.0 {
            break;
        }
    }
    let got = if x >= x_out { flat } else { (x - x_in).max(0.0) };
    ((if v_end.is_nan() { 0.0 } else { v_end }, if v_min == f32::MAX { vz * 3.6 } else { v_min }, g_max, nose_up,
      if load_min == f32::MAX { 1.0 } else { load_min }, got), rise_max, high)
}

/// NASA TN D-2056 fig. 17: the tyre's water drag (speed^2 x the share left) grows to Vp, then falls, to ~72-80 % of
/// the peak by 1.6-2 Vp (25 psi curve), and never rises again
#[test]
fn water_aquaplaning_follows_nasa() {
    use crate::water::*;
    let vp = vp();
    assert!((vp * 3.6 - 91.3).abs() < 0.5, "30 psi: Vp {:.1} km/h", vp * 3.6);
    let drag = |r: f32| (r * vp) * (r * vp) * aquaplane(r * vp) / (vp * vp);
    assert_eq!(aquaplane(0.5 * vp), 1.0);
    assert!((drag(1.0) - 1.0).abs() < 1e-5 && (drag(1.0001) - 1.0).abs() < 1e-3, "continuous at Vp");
    let mut last = 1.0f32;
    for k in 1..=100 {
        let d = drag(1.0 + k as f32 * 0.01);
        assert!(d <= last + 1e-6, "falls above Vp: {k} {d} {last}");
        last = d;
    }
    for (r, lo, hi) in [(1.2f32, 0.90f32, 0.98f32), (1.6, 0.76, 0.86), (2.0, 0.72, 0.80)] {
        assert!((lo..hi).contains(&drag(r)), "{r} Vp: {:.2} of the peak", drag(r));
    }
}

/// the ford, coasting, is the same at 30, 60 and 144 fps
#[test]
fn water_ford_is_the_same_at_any_frame_rate() {
    for (depth, v0) in [(0.10f32, 80.0f32), (0.30, 50.0), (0.30, 120.0), (0.40, 120.0)] {
        let at = |fps: f32| water_ford_fps(depth, 20.0, v0, 0.0, fps, 0.0).0 .0;
        let (a, b, c) = (at(30.0), at(60.0), at(144.0));
        println!("{:.0} cm at {v0} km/h: out {a:.1} / {b:.1} / {c:.1} km/h at 30 / 60 / 144 fps", depth * 100.0);
        assert!((a - b).abs() < 3.0 + 0.08 * b && (c - b).abs() < 3.0 + 0.08 * b, "{depth} {v0}: {a} {b} {c}");
    }
}

/// the water lifts the nose out, never launches the car: from 50 to 200 km/h into 10..60 cm, at 30..144 fps, the body
/// rises no faster and no higher than on the same ramp DRY (the ramp's crest throws it at speed) + 1.2 m/s / 0.25 m
#[test]
fn water_ride_up_never_launches() {
    for depth in [0.10f32, 0.20, 0.30, 0.40, 0.60] {
        for v0 in [50.0f32, 120.0, 200.0] {
            for fps in [30.0f32, 60.0, 144.0] {
                let (_, rise, high) = water_ford_fps(depth, 20.0, v0, 0.0, fps, 0.0);
                let (_, rise_d, high_d) = water_ford_fps(depth, 20.0, v0, 0.0, fps, -1000.0);
                assert!(rise < rise_d + 1.2 && high < high_d + 0.25,
                        "{depth} m, {v0} km/h, {fps} fps: rose {rise:.2} m/s, {high:.2} m (dry {rise_d:.2}, {high_d:.2})");
            }
        }
    }
}

/// player 2026-11-14 ("unrealistically stopping power"): deep water at speed is no longer a wall (the old model came
/// out of 20 m of 30 cm at 16 km/h from 120, 4 km/h from 40 cm), shallow water at speed lets go above Vp (old: 10 cm
/// x 40 m from 120 -> 72 km/h); at wading speed deep water still stops a coasting car
#[test]
fn water_deep_at_speed_is_no_wall() {
    let out = |d: f32, flat: f32, v: f32| water_ford(d, flat, v, 0.0).0;
    assert!(out(0.30, 20.0, 120.0) > 35.0, "30 cm from 120: {}", out(0.30, 20.0, 120.0));
    assert!(out(0.40, 20.0, 120.0) > 30.0, "40 cm from 120: {}", out(0.40, 20.0, 120.0));
    assert!(out(0.10, 40.0, 120.0) > 76.0, "10 cm from 120: {}", out(0.10, 40.0, 120.0));
    assert!(out(0.40, 20.0, 50.0) < 5.0, "40 cm from 50 still stops: {}", out(0.40, 20.0, 50.0));
    // below Vp the tyres are as before (NASA: speed^2 up to Vp)
    let below = water_ford(0.05, 40.0, 50.0, 0.0).0;
    assert!((below - 38.2).abs() < 1.0, "5 cm from 50 as before: {below}");
}

/// sideways and backwards into deep water: it slows, never speeds up, the lift stays within T_CLEAR's clearing speed
#[test]
fn water_sideways_and_reverse_are_sane() {
    use crate::water::*;
    for v in [[18.0f32, 0.0, 0.0], [-18.0, 0.0, 0.0], [0.0, 0.0, -15.0], [12.0, 0.0, 12.0], [0.0, 0.0, 30.0]] {
        let (mut b, wh) = water_car(0.0, 1.0 / 800.0);
        b.v = v;
        let mut flood = [0.0; 4];
        let u0 = (v[0] * v[0] + v[2] * v[2]).sqrt();
        let (nv, nw) = frame(&b, &wh, 0.35, &mut flood, 1.0 / 60.0, None).expect("wet");
        let u1 = (nv[0] * nv[0] + nv[2] * nv[2]).sqrt();
        assert!(nv.iter().chain(nw.iter()).all(|x| x.is_finite()), "{v:?}: finite");
        assert!(u1 < u0 && u1 > 0.0 && nv[0] * v[0] >= 0.0 && nv[2] * v[2] >= 0.0, "{v:?}: slows, never reverses: {nv:?}");
        assert!(nv[1] < (0.35 - 0.205) / T_CLEAR + 0.5, "{v:?}: lift {:.2} m/s", nv[1]);
    }
}

/// a corner's sill height over the water surface (y = 0)
fn water_ford_sill(hp: &[[f32; 3]; 4], i: usize) -> f32 {
    hp[i][1] - crate::water::SILL_BELOW_HP
}

#[test]
#[ignore]
fn print_ford_trace() {
    let d: f32 = std::env::var("FORD_D").ok().and_then(|s| s.parse().ok()).unwrap_or(0.30);
    let v: f32 = std::env::var("FORD_V").ok().and_then(|s| s.parse().ok()).unwrap_or(80.0);
    println!("{:?}", water_ford(d, 20.0, v, 0.0));
}

#[test]
#[ignore]
fn print_fords() {
    println!("Vp {:.1} km/h; tyre drag share left: 100 km/h {:.2}, 120 {:.2}, 150 {:.2}, 200 {:.2}",
             crate::water::vp() * 3.6, crate::water::aquaplane(100.0 / 3.6), crate::water::aquaplane(120.0 / 3.6),
             crate::water::aquaplane(150.0 / 3.6), crate::water::aquaplane(200.0 / 3.6));
    for (depth, flat) in [(0.05f32, 40.0f32), (0.10, 40.0), (0.20, 20.0), (0.30, 20.0), (0.40, 20.0)] {
        for v0 in [50.0f32, 80.0, 120.0] {
            for drive in [0.0f32, 3000.0] {
                let (end, low, g, nose, load, got) = water_ford(depth, flat, v0, drive);
                println!("{:>2.0} cm x {flat:>2.0} m, {v0:>3.0} km/h {}: out {end:>5.1} km/h, lowest {low:>5.1}, worst {g:>5.2} g, \
                          nose up {nose:>4.1} deg, wheel load >= {:>3.0} %, got {got:>4.1} m",
                         depth * 100.0, if drive > 0.0 { "gas  " } else { "coast" }, load * 100.0);
            }
        }
    }
}

/// the sinking timeline in 4 m of water (2-D model, the Clio = the baseline, player 2026-11-08: per-car table from
/// the research, Clio water at the windows ~45 s, fully under ~2 min, physical fall): a slight dip early, the nose
/// leading but not standing on it, resting on the bottom soon after it went under
#[test]
fn print_sink_timeline() {
    let run = water_float_run(4.0, 240);
    let (mut windows, mut under, mut bottom) = (None, None, None);
    let (mut max_deg, mut early) = (0.0f32, 0.0f32);
    for (t, &(y, nose, load, mean, least)) in run.iter().enumerate() {
        let deg = (-nose / 1.974).clamp(-1.0, 1.0).asin().to_degrees();
        if (t + 1) % 10 == 0 {
            println!("SINK t {:>3} s: centre {:+.2} m vs the surface, nose down {deg:>5.1} deg, water over the sills \
                      {mean:.2} m (least {least:.2}), wheel load {:>3.0} %", t + 1, y - 4.0, load * 100.0);
        }
        if t < 30 {
            early = early.max(deg);
        }
        if t >= 10 && windows.is_none() && mean >= WINDOW_LINE {
            windows = Some(t + 1);
        }
        if t >= 10 && under.is_none() && least >= crate::water::BOX_H - 1e-3 {
            under = Some(t + 1);
        }
        if under.is_some() && bottom.is_none() && load > 0.4 {
            bottom = Some(t + 1);
        }
        if bottom.is_none() {
            max_deg = max_deg.max(deg);
        }
    }
    let (w, u, b) = (windows.expect("windows"), under.expect("goes under"), bottom.expect("reaches the bottom"));
    println!("SUMMARY windows at {w} s, fully under at {u} s, on the bottom at {b} s, steepest {max_deg:.0} deg, \
              first 30 s up to {early:.0} deg");
    assert!((35..=70).contains(&w) && (100..=140).contains(&u) && b <= u + 20 && max_deg <= 45.0 && early < 15.0);
}

/// the water line at the bottom of the side windows, over the sills (a sedan's beltline ~0.95 m off the road)
const WINDOW_LINE: f32 = 0.70;

/// hydrolock (player 2026-11-07, on/off in the panel): a running engine with its intake under water misfires, then
/// locks in ~1.7 s at idle and ~0.6 s near the redline; a stopped engine never; an intake back above dries; a
/// drowned engine gives no drive and shows 0 revs; a put-back car runs again
#[test]
fn hydrolock_locks_a_running_engine_and_a_reset_frees_it() {
    let m = &MODELS[4];
    let dt = 1.0 / 60.0;
    let time_to_lock = |revs: f32| {
        let mut s = new_state(m);
        let mut t = 0.0;
        while !s.drowned && t < 10.0 {
            s.eng = revs;
            hydro_step(&mut s, true, dt);
            t += dt;
        }
        t
    };
    let (idle, high) = (time_to_lock(0.15), time_to_lock(0.95));
    println!("hydrolock: idle {idle:.2} s, near the redline {high:.2} s");
    assert!((1.4..2.0).contains(&idle) && (0.5..0.8).contains(&high), "{idle} {high}");
    // stopped: never
    let mut s = new_state(m);
    s.eng = 0.0;
    for _ in 0..600 {
        hydro_step(&mut s, true, dt);
    }
    assert!(!s.drowned && s.ingest == 0.0, "an engine that is not turning does not swallow water");
    // back above the water before it locked: dries, no lock
    let mut s = new_state(m);
    s.eng = 0.5;
    for _ in 0..20 {
        hydro_step(&mut s, true, dt);
    }
    let wet = s.ingest;
    for _ in 0..120 {
        hydro_step(&mut s, false, dt);
    }
    assert!(wet > 0.3 && s.ingest == 0.0 && !s.drowned, "dried ({wet})");
    // misfires take the power before the lock
    let force_at = |ingest: f32| {
        let mut s = new_state(m);
        s.gear = 2;
        s.eng = 0.6;
        s.ingest = ingest;
        step(m, &inp(m, 40.0, 2000.0), &mut s).force
    };
    let (f0, f5) = (force_at(0.0), force_at(0.5));
    assert!(f5 < 0.75 * f0 && f5 > 0.5 * f0, "misfiring: {f0} -> {f5}");
    // drowned: no drive, no revs, the wheels not driven in the air
    let mut s = new_state(m);
    s.gear = 2;
    s.drowned = true;
    let o = step(m, &inp(m, 40.0, 2000.0), &mut s);
    assert!(o.force <= 0.0 && s.eng == 0.0 && air_wheel_kmh(&s).is_none(), "{o:?} {}", s.eng);
    // the car put back: runs again
    reset_engine_water(&mut s, m.idle);
    assert!(!s.drowned && s.ingest == 0.0 && s.eng == m.idle, "started again at idle");
    let mut o = step(m, &inp(m, 40.0, 2000.0), &mut s);
    for _ in 0..30 {
        o = step(m, &inp(m, 40.0, 2000.0), &mut s);
    }
    assert!(o.force > 0.0 && s.eng > m.idle, "drives again: {o:?}");
    // what counts as put back
    assert!(!crate::teleported([0.0, 0.0, 0.0], [1.4, 0.2, 0.0], 3.0), "300 km/h at 60 fps: driving");
    assert!(crate::teleported([0.0, 0.0, 0.0], [0.0, 4.0, 1.0], 3.0), "lifted onto the bridge: a reset");
}

/// limp home (player 2026-11-08, modal "Limp, and races too"): a blown engine put back restarts weak and rev-capped;
/// the Workshop's repair makes it new; an engine that was not blown is untouched by a reset
#[test]
fn a_blown_engine_limps_after_a_reset_until_the_workshop() {
    let m = &MODELS[4];
    let force = |s: &mut State| {
        let mut o = step(m, &inp(m, 25.0, 2000.0), s);
        for _ in 0..30 {
            o = step(m, &inp(m, 25.0, 2000.0), s);
        }
        o.force
    };
    let mut healthy = new_state(m);
    healthy.gear = 2;
    let f_new = force(&mut healthy);
    let mut s = new_state(m);
    s.gear = 2;
    s.blown = true;
    assert!(force(&mut s) <= 0.0, "blown: no drive");
    assert!(limp_after_reset(&mut s, m.idle), "put back: limps");
    assert!(!s.blown && s.limp && s.eng == m.idle);
    let f_limp = force(&mut s);
    println!("25 km/h in 2nd: new {f_new:.0}, limping {f_limp:.0}");
    assert!(f_limp > 0.3 * f_new && f_limp < 0.5 * f_new, "weak: {f_limp} of {f_new}");
    // floored in neutral it will not rev past LIMP_REVS
    let mut n = s;
    n.gear = 0;
    for _ in 0..600 {
        step(m, &inp(m, 0.0, 2000.0), &mut n);
    }
    assert!(n.eng < LIMP_REVS + 0.03, "rev-capped: {}", n.eng);
    // the Workshop: damage back to 0
    limp_repaired(&mut s, LIMP_DAMAGE);
    assert!(s.limp, "still damaged: still limping");
    limp_repaired(&mut s, 0.0);
    assert!(!s.limp && (force(&mut s) - f_new).abs() < 0.05 * f_new, "repaired: as new");
    // a healthy engine is untouched by a reset
    let mut h = new_state(m);
    assert!(!limp_after_reset(&mut h, m.idle) && !h.limp);
}

/// limping racers and automatics still shift up (under the rev cap): full throttle from a stop on the real drive code,
/// an AI racer's manual box and an automatic, both reach top gear limping
#[test]
fn limping_cars_still_shift_up() {
    for (id, role) in [(4usize, ROLE_RACER), (1, ROLE_RACER)] {
        let m = &MODELS[id];
        let mut s = new_state(m);
        s.limp = true;
        s.gear = 1;
        s.sel = SEL_D;
        let mut v = 0.0f32;
        let dt = 1.0 / 60.0;
        let mut top = 0;
        for _ in 0..(90.0 / dt) as usize {
            let mut i = inp(m, v, 2000.0);
            i.ai = true;
            i.role = role;
            let o = step(m, &i, &mut s);
            v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
            v = v.max(0.0);
            top = top.max(s.gear);
            assert!(s.eng < LIMP_REVS + 0.04, "{}: revs {}", m.name, s.eng);
        }
        println!("{} limping: up to gear {top}, {v:.0} km/h", m.name);
        assert!(top >= m.gears as i32 - 1, "{}: stuck in gear {top}", m.name);
    }
}

/// alt-tab (player 2026-11-08: "the cars float back to the top"): a car's flood stays with it however long the game
/// was paused - the table counts game frames, not the wall clock - while 60 other cars come and go around it
#[test]
fn a_cars_flood_survives_a_pause() {
    use crate::*;
    let car = 0x7777_0000u32;
    water_slot(car).flood[1] = 0.6;
    std::thread::sleep(std::time::Duration::from_millis(3500)); // longer than the old 3 s wall-clock forget
    for f in 0..2000u32 {
        water_slot(0x7000_0000 + 0x100 * (f % 60));
    }
    assert_eq!(water_slot(car).flood[1], 0.6, "still flooded after a 3.5 s pause and 2000 other cars' frames");
}

/// upside down (player 2026-11-08): the box hangs below the sills, so an upside-down car floats on its trapped air too
/// (and then floods and sinks) instead of dropping to the bottom; a column on its side never jumps all-or-nothing
#[test]
fn an_upside_down_car_floats_too() {
    use crate::water::*;
    // the same car, upright and upside down, held level at the same height in deep water: the same lift
    let lift_at = |up_y: f32, hp_y: f32| {
        let hp = [[-0.705, hp_y, 0.936], [0.705, hp_y, 0.936], [-0.705, hp_y, -1.038], [0.705, hp_y, -1.038]];
        let b = Body { leak: 1.0, up: [0.0, up_y, 0.0], com: [0.0, 2.0, 0.0], v: [0.0; 3], w: [0.0; 3],
                       inv_mass: 1.0 / 800.0, inv_inertia: [[0.0011, 0.0, 0.0], [0.0, 0.0009, 0.0], [0.0, 0.0, 0.0026]] };
        let wh = Wheels { hp, tyre_y: [hp_y - 0.36 * up_y; 4], floating: true };
        let mut flood = [0.0; 4];
        frame(&b, &wh, 2.0, &mut flood, 1.0 / 60.0, None).map_or(0.0, |(v, _)| v[1])
    };
    // upright: sills 0.4 m under the surface (box above them); upside down: the box hangs 1.1 m below the sills,
    // sills at the surface + 0.7 m -> the same 0.4 m of box under water
    let up = lift_at(1.0, 2.0 - 0.4 + SILL_BELOW_HP);
    let down = lift_at(-1.0, 2.0 + 0.7 - SILL_BELOW_HP);
    println!("lift this frame: upright {up:.4} m/s, upside down {down:.4} m/s");
    assert!(up > 0.0 && (down - up).abs() < 0.02 * up, "upside down floats like upright ({up} vs {down})");
    // on its side the column spans a quarter box: partly under, never all-or-nothing
    let side = column_under(2.0, 0.0, 2.0);
    assert!(side > 0.3 * BOX_H && side < 0.7 * BOX_H, "on its side: {side}");
    assert_eq!(column_under(2.0, 1.0, 1.0), 0.0);
    assert_eq!(column_under(2.0, 1.0, 5.0), BOX_H);
}

/// the per-car table (player 2026-11-08): each model's SINK_K stretches the whole timeline (2-D model, Clio body)
#[test]
fn every_model_sinks_on_its_own_clock() {
    use crate::water::*;
    let names = ["unknown", "Galant", "Clio", "Rover", "Cosmo", "Thunder", "Accord", "Alpha", "Uber"];
    let mut last_full = 0;
    let mut order: Vec<(f32, usize, usize)> = vec![];
    for (m, &k) in SINK_K.iter().enumerate().skip(1) {
        let run = water_float_run_k(4.0, 400, 1.0 / k);
        let win = run.iter().enumerate().skip(10).find(|(_, r)| r.3 >= WINDOW_LINE).map(|(t, _)| t + 1).unwrap();
        let full = run.iter().enumerate().skip(10).find(|(_, r)| r.4 >= BOX_H - 1e-3).map(|(t, _)| t + 1).unwrap();
        println!("{:<8} x{k:<5}: water at the windows {win:>3} s, fully under {full:>3} s ({:.1} min)", names[m],
                 full as f32 / 60.0);
        order.push((k, win, full));
        last_full = last_full.max(full);
    }
    // the clock follows the factor: a longer factor never sinks sooner
    order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert!(order.windows(2).all(|p| p[1].2 >= p[0].2), "{order:?}");
    // the table: Uber ~1.25 min, Rover ~3 min (tolerance: the 2-D Clio body stands in for every car)
    let full_of = |k: f32| order.iter().find(|o| o.0 == k).unwrap().2 as f32;
    assert!((60.0..=95.0).contains(&full_of(0.625)) && (150.0..=210.0).contains(&full_of(1.5)));
}

/// rammed from behind (player 2026-11-08: "Usually it needs time to upshift"): in 2nd at 90 % revs, a hit adds `kick`
/// km/h at once, then the car rolls on, no throttle. Automatics (yours and the AI's) upshift at once by road speed /
/// their overspeed point and never over-rev; an AI driver upshifts after their reaction and survives a 10-20 km/h
/// shove; 35 km/h forces 1.4 x the redline within that reaction - a money shift that breaks it, as it would
#[test]
fn print_rammed_from_behind() {
    for (id, ai, label) in [(1usize, false, "Galant automatic, you"), (1, true, "Galant automatic, AI"),
                            (4, true, "Cosmo manual, AI racer"), (4, false, "Cosmo manual, you (no shift)")] {
        for kick in [10.0f32, 20.0, 35.0] {
            let m = &MODELS[id];
            let mut s = new_state(m);
            s.gear = 2;
            s.sel = SEL_D;
            s.since = 5.0;
            let mut i0 = inp(m, 0.0, 0.0);
            let r2 = 0.9;
            let v0 = r2 * i0.fbase * 0.06 * m.gt_of(2);
            let mut v = v0 + kick;
            s.eng = r2;
            let dt = 1.0 / 60.0;
            let (mut peak, mut gears, mut t_up) = (0.0f32, vec![2], None);
            for k in 0..180 {
                i0 = inp(m, v, 0.0);
                i0.ai = ai;
                i0.role = ROLE_RACER;
                let o = step(m, &i0, &mut s);
                v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                peak = peak.max(s.eng);
                if *gears.last().unwrap() != s.gear {
                    gears.push(s.gear);
                    if t_up.is_none() {
                        t_up = Some(k as f32 * dt);
                    }
                }
            }
            println!("RAM {label:<30} +{kick:>2} km/h ({v0:.0} -> {:.0}): gears {gears:?}, first shift after {}, \
                      peak revs {peak:.2} x redline, wear {:.2}, blown {}", v0 + kick,
                     t_up.map_or("never".into(), |t| format!("{t:.2} s")), s.wear, s.blown);
            if m.kind == Kind::Auto {
                assert!(t_up.is_some_and(|t| t < 0.05) && peak < 0.95 && !s.blown, "{label} +{kick}: an automatic");
            } else if ai {
                assert!(t_up.is_some_and(|t| t < 0.7), "{label} +{kick}: the driver upshifts after a reaction");
                assert!(kick > 25.0 || !s.blown, "{label} +{kick}: survives a moderate shove");
            }
        }
    }
}

/// the street crowd (player 2026-11-08): race opponents are ~80 % enthusiasts (0.35-0.80), ~15 % wannabes (0.20-0.40),
/// ~5 % near-pros (0.85-0.92) - never a full pro; police and traffic keep their ranges
#[test]
fn race_opponents_are_a_street_crowd() {
    let m = &MODELS[4];
    let mut s = new_state(m);
    let (mut ent, mut wan, mut pro, n) = (0, 0, 0, 20000);
    for k in 0..n {
        s.rng = (k as u32).wrapping_mul(0x9E37_79B1) | 1;
        let x = draw_skill(ROLE_RACER, &mut s);
        assert!((0.20..=0.92).contains(&x), "{x}");
        if x >= 0.85 { pro += 1 } else if x < 0.35 { wan += 1 } else { ent += 1 }
    }
    let pct = |c: i32| c as f32 * 100.0 / n as f32;
    println!("racers: enthusiasts {:.1} %, wannabes {:.1} %, near-pros {:.1} %", pct(ent), pct(wan), pct(pro));
    // wannabes 0.20-0.40 overlap the enthusiasts' 0.35-0.40 a little: count by the bands
    assert!((76.0..86.0).contains(&pct(ent)) && (9.0..15.5).contains(&pct(wan)) && (3.5..6.5).contains(&pct(pro)));
    for k in 0..2000u32 {
        s.rng = k.wrapping_mul(0x85EB_CA6B) | 1;
        assert!((0.45..=0.9).contains(&draw_skill(ROLE_POLICE, &mut s)));
        assert!((0.0..=0.35).contains(&draw_skill(ROLE_TRAFFIC, &mut s)));
    }
}

/// the street crowd shoved from behind (player 2026-11-08: "don't forget about their behavior when got shoved from the
/// back"): 300 racers drawn from the mix, each in 2nd at 90 % revs on a manual Cosmo, hit for +10 / +20 / +35 km/h with
/// the throttle off - how fast they react, how many engines survive
#[test]
fn the_street_crowd_shoved_from_behind() {
    let m = &MODELS[4];
    for kick in [10.0f32, 20.0, 35.0] {
        let (mut blown, mut reacts, mut worst) = (0, vec![], 0.0f32);
        for k in 0..300u32 {
            let mut s = new_state(m);
            s.rng = k.wrapping_mul(0x9E37_79B1) | 1;
            s.gear = 2;
            s.since = 5.0;
            s.eng = 0.9;
            let v0 = 0.9 * 2000.0 * 0.06 * m.gt_of(2);
            let mut v = v0 + kick;
            let dt = 1.0 / 60.0;
            let mut t_up = None;
            for f in 0..120 {
                let mut i = inp(m, v, 0.0);
                i.ai = true;
                i.role = ROLE_RACER;
                let o = step(m, &i, &mut s);
                v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                if t_up.is_none() && s.gear > 2 {
                    t_up = Some(f as f32 * dt);
                }
            }
            blown += s.blown as u32;
            let t = t_up.unwrap_or(9.0);
            worst = worst.max(t);
            reacts.push(t);
        }
        reacts.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("SHOVE +{kick:>2} km/h: upshift after {:.2} s (median), {:.2} s (slowest), engines blown {blown}/300",
                 reacts[150], worst);
        assert!(worst < 0.8, "every driver upshifts within a reaction ({worst})");
        if kick <= 10.0 {
            assert_eq!(blown, 0, "a light shove never blows an engine");
        }
    }
}

/// a blown AI engine (player 2026-11-08: "the engine still revving to redline. But the car is totaled. Engine should
/// be totaled too"): lib.rs stops running its gearbox, so dead_tick must still wind it down - to a stop in about a
/// second, the sound falling with it and fading out below idle; a hydrolocked one is silent at once
#[test]
fn a_dead_ai_engine_dies_away() {
    let m = &MODELS[4];
    let mut s = new_state(m);
    s.gear = 2;
    s.eng = 1.4; // a money shift: 1.4 x the redline
    s.blown = true;
    assert_eq!(engine_loudness(m, &s), 1.0, "the bang itself is loud");
    let dt = 1.0 / 60.0;
    let (mut t_idle, mut t_stop) = (None, None);
    for f in 0..180 {
        dead_tick(m, &mut s, dt);
        let t = (f + 1) as f32 * dt;
        if t_idle.is_none() && s.eng < m.idle {
            t_idle = Some(t);
        }
        if t_stop.is_none() && engine_loudness(m, &s) <= 0.0 {
            t_stop = Some(t);
        }
        assert!(s.rpm == s.eng && s.vrev == 0.0);
    }
    let (ti, ts) = (t_idle.expect("below idle"), t_stop.expect("silent"));
    println!("BLOWN AI ENGINE: under idle after {ti:.2} s, silent after {ts:.2} s, revs then {:.3}", s.eng);
    assert!(ti > 0.3 && ti < 1.5, "winds down over a moment, not at once nor forever ({ti})");
    assert!(ts < 2.0 && s.eng == 0.0, "stopped, silent ({ts}, {})", s.eng);
    // the pitch the sound plays while it dies: from the scream down to nothing
    assert_eq!(sound_load(m, &s), 0.0);
    // hydrolocked: the crank stopped dead - silent at once
    let mut d = new_state(m);
    d.eng = 0.6;
    d.drowned = true;
    dead_tick(m, &mut d, dt);
    assert_eq!((d.eng, engine_loudness(m, &d)), (0.0, 0.0));
    // a live engine is never quieted
    let a = new_state(m);
    assert_eq!(engine_loudness(m, &a), 1.0);
}

/// player 2026-11-08: "a Galant that was in front of me racing suddenly blown its engine without reason. Nothing
/// touching it". The gearbox reads the game's speed (Bullet's vehicle speed = the LENGTH of the whole velocity, sideways
/// and vertical included): a car sliding through a corner looks faster to the gearbox than its wheels turn. An AI
/// racer Galant, flat out, slides at an angle for a while: does its engine blow?
#[test]
#[ignore]
fn print_a_sliding_racer() {
    let m = &MODELS[1];
    for deg in [0.0f32, 20.0, 30.0, 40.0, 50.0] {
        let k = 1.0 / (deg.to_radians().cos());
        for (start, slide_s) in [(60.0f32, 1.5f32), (100.0, 1.5), (140.0, 1.5), (100.0, 3.0)] {
            let mut s = new_state(m);
            s.gear = 1;
            s.sel = SEL_D;
            let dt = 1.0 / 60.0;
            let mut v = 10.0f32;
            // accelerate to `start` road speed, then slide (the game's speed = road speed / cos)
            let (mut t, mut sliding, mut worst) = (0.0f32, 0.0f32, 0.0f32);
            while sliding < slide_s && t < 60.0 {
                let slide = v >= start;
                if slide {
                    sliding += dt;
                }
                let mut i = inp(m, if slide { v * k } else { v }, 2000.0);
                i.ai = true;
                i.role = ROLE_RACER;
                let o = step(m, &i, &mut s);
                if !slide {
                    v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                }
                worst = worst.max(s.eng);
                t += dt;
            }
            println!("SLIDE {deg:>2} deg from {start:>3} km/h for {slide_s} s: gear {}, revs peak {worst:.2}, wear {:.3}, \
                      blown {}", s.gear, s.wear, s.blown);
        }
    }
}

/// ... and a SPIKE: the game's speed jumps for a few frames (Bullet pushing a car out of a kerb / pavement edge - the
/// whole velocity's length, up and sideways included), the racer flat out just under its shift point
#[test]
#[ignore]
fn print_a_speed_spike() {
    let m = &MODELS[1];
    for (start, label) in [(70.0f32, "2nd near its shift"), (110.0, "3rd near its shift"), (150.0, "4th")] {
        for spike in [0.10f32, 0.25, 0.40] {
            for frames in [1usize, 3, 8] {
                let mut s = new_state(m);
                s.gear = 1;
                s.sel = SEL_D;
                let dt = 1.0 / 144.0;
                let mut v = 10.0f32;
                let mut t = 0.0;
                while v < start && t < 60.0 {
                    let mut i = inp(m, v, 2000.0);
                    i.ai = true;
                    i.role = ROLE_RACER;
                    i.dt = dt;
                    let o = step(m, &i, &mut s);
                    v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                    t += dt;
                }
                let (g0, e0) = (s.gear, s.eng);
                let mut peak = 0.0f32;
                for f in 0..frames + 30 {
                    let seen = if f < frames { v * (1.0 + spike) } else { v };
                    let mut i = inp(m, seen, 2000.0);
                    i.ai = true;
                    i.role = ROLE_RACER;
                    i.dt = dt;
                    step(m, &i, &mut s);
                    peak = peak.max(s.eng);
                }
                println!("SPIKE +{:>2.0} % for {frames} frames, {label} (gear {g0}, revs {e0:.2}): revs peak {peak:.2}, \
                          wear {:.3}, blown {}", spike * 100.0, s.wear, s.blown);
            }
        }
    }
}

/// ... and a JUMP: flat out, the driven wheels off the ground for a while (partly, then not at all), then landing
#[test]
#[ignore]
fn print_a_racer_jump() {
    let m = &MODELS[1];
    for start in [60.0f32, 110.0, 150.0] {
        for air in [0.3f32, 1.0, 2.5] {
            let mut s = new_state(m);
            s.gear = 1;
            s.sel = SEL_D;
            let dt = 1.0 / 144.0;
            let mut v = 10.0f32;
            let mut t = 0.0;
            let mk = |v: f32, kc: f32| {
                let mut i = inp(m, v, 2000.0);
                i.ai = true;
                i.role = ROLE_RACER;
                i.dt = dt;
                i.kc = kc;
                i
            };
            while v < start && t < 60.0 {
                let o = step(m, &mk(v, 1.0), &mut s);
                v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                t += dt;
            }
            let mut peak = 0.0f32;
            let n = (air / dt) as usize;
            for f in 0..n + 300 {
                // take-off: half contact for 3 frames; in the air; landing: half contact, then down (landing a bit
                // faster: down the ramp's far side)
                let kc = if f < 3 { 0.5 } else if f < n { 0.0 } else if f < n + 3 { 0.5 } else { 1.0 };
                let seen = if f >= n && f < n + 4 { v * 1.15 } else { v };
                step(m, &mk(seen, kc), &mut s);
                peak = peak.max(s.eng);
            }
            println!("JUMP from {start:>3} km/h, {air} s in the air: gear {}, revs peak {peak:.2}, wear {:.4}, blown {}",
                     s.gear, s.wear, s.blown);
        }
    }
}

/// player 2026-11-08: a racing Galant blew "without reason"; its slot in the live game: blown, wear 2.254 = the
/// engine at >= ~1.37 x the redline within ONE frame. Fuzz the AI gearbox with random but possible racing: hard
/// braking (the stock brake path: only ai_braking runs, the engine is not stepped), lifts, jumps, crashes (speed
/// halved), short speed spikes, frame hitches - and catch the first frame the engine is forced past 1.3.
#[test]
#[ignore]
fn print_fuzz_a_racing_galant() {
    for (h, g) in [((0.3f32, 1.0f32), 0.3f32), ((0.3, 1.0), 1.5)] {
        unsafe {
            HITCH = h;
            GLITCH = (g, 0.0);
        }
        println!("-- speed spikes up to +{:.0} %, single-frame zeros, spin-round sign flips", (0.15 + g) * 100.0);
        fuzz_once();
    }
}

static mut GLITCH: (f32, f32) = (0.3, 0.0);

static mut HITCH: (f32, f32) = (0.3, 1.0);

#[allow(static_mut_refs)]
fn fuzz_once() {
    let hitch = unsafe { HITCH };
    let glitch = unsafe { GLITCH };
    let m = &MODELS[1];
    let mut rng = 0x1234_5678u32;
    let mut rnd = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        (rng >> 8) as f32 / 16_777_216.0
    };
    let mut found = 0;
    for run in 0..400 {
        let mut s = new_state(m);
        s.rng = run * 7919 + 1;
        let mut v = 0.0f32;
        let mut hist: Vec<String> = Vec::new();
        let (mut mode, mut mode_t) = (0u32, 0.0f32);
        for f in 0..20_000 {
            let dt = if rnd() < 0.002 { hitch.0 + rnd() * (hitch.1 - hitch.0) } else { [1.0 / 144.0, 1.0 / 60.0, 1.0 / 30.0][f % 3] };
            if mode_t <= 0.0 {
                // 0 flat out, 1 lift, 2 brake hard, 3 airborne, 4 crash, 5 spike
                let r = rnd();
                mode = if r < 0.45 { 0 } else if r < 0.6 { 1 } else if r < 0.75 { 2 } else if r < 0.83 { 3 } else if r < 0.88 { 4 }
                       else if r < 0.93 { 5 } else if r < 0.965 { 6 } else { 7 };
                mode_t = match mode { 3 => 0.2 + rnd() * 1.5, 4 | 5 | 6 => dt * (1.0 + (rnd() * 4.0).floor()), 7 => 0.2 + rnd(),
                                      _ => 0.3 + rnd() * 3.0 };
                if mode == 4 {
                    v *= 0.3 + rnd() * 0.4;
                }
            }
            mode_t -= dt;
            let seen = match mode {
                5 => v * (1.15 + rnd() * glitch.0),
                6 => 0.0,       // the game's speed reads 0 for a frame
                7 => -v,        // spun round: Bullet's sign flips, the size stays
                _ => v,
            };
            let mut i = inp(m, seen, if mode == 0 { 2000.0 } else { 0.0 });
            i.ai = true;
            i.role = ROLE_RACER;
            i.dt = dt;
            i.kc = if mode == 3 { 0.0 } else { 1.0 };
            let before = (s.gear, s.eng, s.shift_t, s.since);
            let force: f32;
            if mode == 2 && v > 5.0 {
                i.pedal = 100.0; // the stock brake: crdrive only keeps the driver working the gears
                ai_braking(m, &i, &mut s);
                force = 0.0;
                v = (v - 30.0 * dt.min(1.0 / 18.0)).max(0.0);
            } else {
                force = step(m, &i, &mut s).force;
                if mode != 3 {
                    // the game's physics: 144 steps a second, at most 8 a frame - a long frame moves the car 1/18 s
                    v = (v + 3.6 * (force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt.min(1.0 / 18.0)).max(0.0);
                }
            }
            hist.push(format!("f{f} mode {mode} dt {dt:.3} v {v:.0} seen {seen:.0} | gear {}->{} eng {:.2}->{:.2} shift_t \
                               {:.2} since {:.2} vprev {:.0} glitch_t {:.3}", before.0, s.gear, before.1, s.eng, before.2, before.3, s.vprev, s.glitch_t));
            if s.eng > 1.3 || s.blown {
                found += 1;
                if found <= 3 {
                    println!("FUZZ run {run}: engine {:.2}, blown {} - the last frames:", s.eng, s.blown);
                    for h in hist.iter().rev().take(14).rev() {
                        println!("   {h}");
                    }
                }
                break;
            }
            if hist.len() > 50 {
                hist.remove(0);
            }
        }
    }
    println!("FUZZ (hitches {:.1}-{:.1} s): {found} of 400 races forced the engine past 1.3", hitch.0, hitch.1);
}

/// player 2026-11-08: a racing Galant blew "without reason". The game's speed read 0 for a frame, the box dropped to
/// 1st at once, the real speed came back next frame and dragged the engine to 1.6 x: blown. A one-frame (or a few
/// frames') zero - or a sudden too-low reading - must hold the gear; a real stop still gets 1st. Every model, AI and
/// your own automatic, on and off the throttle.
#[test]
fn a_glitch_in_the_speed_never_drops_a_gear() {
    for (idx, m) in MODELS.iter().enumerate().skip(1) {
        for ai in [true, false] {
            if !ai && m.kind != Kind::Auto {
                continue; // your manual: you pick the gears
            }
            for gas in [2000.0f32, 0.0] {
                let mut s = new_state(m);
                s.gear = 1;
                s.sel = SEL_D;
                let dt = 1.0 / 144.0;
                let mk = |v: f32| {
                    let mut i = inp(m, v, gas);
                    i.ai = ai;
                    i.role = ROLE_RACER;
                    i.dt = dt;
                    i
                };
                // up to speed under its own power, in whatever gear its box / driver picks
                let mut v = 5.0f32;
                let mut t = 0.0;
                while v < 90.0 && t < 60.0 {
                    let mut i = mk(v);
                    i.throttle = 2000.0;
                    let o = step(m, &i, &mut s);
                    v += 3.6 * (o.force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt;
                    t += dt;
                }
                let g0 = s.gear;
                assert!(g0 >= 2 && !s.blown && v >= 90.0, "{} reached {v:.0} km/h in gear {g0} (blown {})", m.name, s.blown);
                // the reading drops suddenly (to 0, or to a fifth) for 1..6 frames: the gear is held
                let wild: &[(usize, f32)] = &[(1, 0.0), (4, 0.0), (6, v * 0.2)];
                for &(zero_frames, reading) in wild {
                    let mut peak = 0.0f32;
                    for f in 0..(zero_frames + 200) {
                        let seen = if f < zero_frames { reading } else { v };
                        step(m, &mk(seen), &mut s);
                        peak = peak.max(s.eng);
                    }
                    assert!(!s.blown && s.wear < 1e-3 && peak < 1.1,
                            "{} (#{idx}, ai {ai}, gas {gas}): {zero_frames} frames of {reading} km/h: gear {g0} -> {}, revs peak                              {peak:.2}, wear {:.4}, blown {}", m.name, s.gear, s.wear, s.blown);
                }
                // a REAL stop still gets 1st
                for _ in 0..144 {
                    step(m, &mk(0.0), &mut s);
                }
                assert_eq!(s.gear, 1, "{} (ai {ai}): stopped = 1st", m.name);
            }
        }
    }
}

/// tools (player 2026-11-08: "Back to their original automatics values"): every automatic, yours and the AI's, driven
/// through launches, half throttle, lifts, kickdowns, braking to a stop and a shove - gear, revs and force EVERY frame,
/// printed; run on two versions of drive.rs and diff: normal driving must be the same to the last bit
#[test]
#[ignore]
fn print_auto_traces() {
    let dt = 1.0f32 / 144.0;
    for (idx, m) in MODELS.iter().enumerate() {
        if m.kind != Kind::Auto {
            continue;
        }
        for ai in [false, true] {
            let mut s = new_state(m);
            if !ai {
                s.sel = SEL_D;
                s.gear = 1;
            }
            let mut v = 0.0f32;
            // (seconds, throttle 0..2000, brake: km/h lost per second, a shove in km/h at its start)
            let plan: [(f32, f32, f32, f32); 9] = [(12.0, 2000.0, 0.0, 0.0), (4.0, 0.0, 0.0, 0.0), (5.0, 900.0, 0.0, 0.0),
                (2.0, 2000.0, 0.0, 0.0), (3.0, 0.0, 25.0, 0.0), (6.0, 2000.0, 0.0, 0.0), (1.5, 0.0, 0.0, 20.0),
                (8.0, 0.0, 30.0, 0.0), (6.0, 2000.0, 0.0, 0.0)];
            let mut f = 0u32;
            for (k, (secs, gas, brake, shove)) in plan.iter().enumerate() {
                v += shove;
                let n = (secs / dt) as u32;
                for _ in 0..n {
                    let mut i = inp(m, v, *gas);
                    i.ai = ai;
                    i.role = if ai { ROLE_RACER } else { 0 };
                    i.dt = dt;
                    if *brake > 0.0 {
                        i.pedal = 100.0;
                    }
                    let force = if *brake > 0.0 && ai {
                        ai_braking(m, &i, &mut s);
                        0.0
                    } else {
                        step(m, &i, &mut s).force
                    };
                    if *brake > 0.0 {
                        v = (v - brake * dt).max(0.0);
                    } else {
                        v = (v + 3.6 * (force - v * DRAG_PER_KMH) / FORCE_PER_MS2 * dt).max(0.0);
                    }
                    println!("TRACE {idx} {} {k} {f} {} {:.6} {:.6} {:.3} {:.3}", ai as u8, s.gear, s.eng, s.rpm, force, v);
                    f += 1;
                }
            }
        }
    }
}

/// Player 2026-11-13: "the automatics now behave like dual clutch?" then "Make the shift as REALISTIC as Possible".
/// Floored through the 1-2 upshift of every automatic, the car's speed integrated from the force: the shift lasts the
/// car's realistic time (Thunder 0.90 s, Galant 0.60, Rover 0.30); in the TORQUE PHASE (first SHIFT_HOLD of it) the
/// engine stays on the OLD gear's revs (they keep climbing with the car, as in a real box); in the INERTIA PHASE it
/// travels from the old gear's revs to the new gear's in an S-curve (30-70 % of the way at its middle, slow at both
/// ends); at the end it sits at its normal locked slip over the wheels; the pull never steps by more than 10 % of the
/// new gear's.
#[test]
fn automatic_upshifts_are_soft() {
    for (idx, want_t) in [(1usize, 0.60f32), (3, 0.30), (5, 0.90)] {
        let m = &MODELS[idx];
        assert!((m.shift_time - want_t).abs() < 1e-6, "{}: realistic shift time {want_t}", m.name);
        let mut s = new_state(m);
        s.sel = SEL_D;
        s.gear = 1;
        s.since = 5.0;
        let mut i = inp(m, 5.0, 2000.0);
        let (mut eng, mut rpm, mut force, mut gear, mut shifting) = (vec![], vec![], vec![], vec![], vec![]);
        let (mut r1, mut r2) = (vec![], vec![]); // the wheels' revs in 1st and 2nd at this speed
        let mut t = 0.0;
        let mut done = -1.0f32;
        while t < 20.0 {
            r1.push(wheel_r(m, &i, 1).max(m.stall));
            r2.push(wheel_r(m, &i, 2).max(m.stall));
            let o = step(m, &i, &mut s);
            i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
            eng.push(s.eng);
            rpm.push(s.rpm);
            force.push(o.force);
            gear.push(s.gear);
            shifting.push(s.shift_t > 0.0);
            t += i.dt;
            if done < 0.0 && s.gear == 2 && s.shift_t <= 0.0 {
                done = t;
            }
            if done > 0.0 && t > done + 0.5 {
                break;
            }
        }
        let a = gear.iter().position(|&g| g == 2).expect("an upshift");
        let b = a + shifting[a..].iter().position(|&x| !x).expect("the shift ends");
        let n = (b - a) as f32;
        let dur = n * i.dt;
        assert!((dur - m.shift_time).abs() <= 1.5 * i.dt, "{}: lasts {dur:.2} s", m.name);
        let hold_end = a + (n * SHIFT_HOLD_TEST) as usize;
        // torque phase: on the old gear (its locked slip at most)
        let off_old = (a..hold_end).map(|k| (eng[k] - r1[k]).abs()).fold(0.0f32, f32::max);
        assert!(off_old < 0.06, "{}: torque phase stays on the old gear's revs (off by {off_old:.3})", m.name);
        // inertia phase: the share of the way from the old gear's revs to the new gear's
        let way = |k: usize| (r1[k] - eng[k]) / (r1[k] - r2[k]);
        let mid = a + (n * (SHIFT_HOLD_TEST + 1.0) / 2.0) as usize;
        let early = hold_end + ((b - hold_end) as f32 * 0.15) as usize;
        let late = hold_end + ((b - hold_end) as f32 * 0.85) as usize;
        assert!((0.3..=0.7).contains(&way(mid)), "{}: S-curve, {:.0} % of the way at the middle", m.name, way(mid) * 100.0);
        assert!(way(early) < 0.25 && way(late) > 0.75, "{}: slow at both ends ({:.2} / {:.2})", m.name, way(early),
                way(late));
        // a frame later on, still in 2nd and not shifting (the quick Rover's 2nd is short in this fast test drive)
        let after = (b + 1..b + 21).take_while(|&k| gear[k] == 2 && !shifting[k]).last().unwrap_or(b);
        let slip_end = eng[b] - rpm[b];
        let slip_after = eng[after] - rpm[after];
        assert!((slip_end - slip_after).abs() < 0.02, "{}: at its normal slip by the end ({slip_end:.3} vs {slip_after:.3})",
                m.name);
        let settled = force[after];
        let step_up = (a + 1..=after).map(|k| (force[k] - force[k - 1]).abs()).fold(0.0f32, f32::max);
        // no step: a smooth curve's steepest frame is 1.5x its average one; the quick Rover's torque phase is only
        // ~5 frames, so its pull must move faster per frame than the lazy boxes' (still no jump)
        let nt = (n * SHIFT_HOLD_TEST).max(1.0);
        let swing = (force[a - 1] - m.shift_floor * settled).abs();
        let allowed = (0.10 * settled).max(1.6 * swing / nt);
        assert!(step_up <= allowed, "{}: no step in the pull ({step_up:.0}, allowed {allowed:.0})", m.name);
        let push = force[a..=b].iter().cloned().fold(0.0f32, f32::max);
        println!("{}: {dur:.2} s; torque phase on the old gear (off {off_old:.3}); inertia {:.0} % of the way at its \
                  middle ({:.2} early, {:.2} late); pull before {:.0}, max in the shift {push:.0}, settled {settled:.0}",
                 m.name, way(mid) * 100.0, way(early), way(late), force[a - 1]);
    }
}

/// the torque phase's share, as drive.rs has it (kept here so the test reads the same number)
const SHIFT_HOLD_TEST: f32 = 0.27;

/// Player 2026-11-13: "the automatics when starting from 0 is burst power instead of slipping like normal automatics".
/// Floored from a stop: the first frame no longer pushes hardest (was 2x any later pull), the pull builds in while the
/// revs flare to stall at the car's own pace - the Thunder's heavy flywheel slowest, the Rover quickest.
#[test]
fn automatic_launch_flares_then_pulls() {
    let mut flare_t = vec![];
    for idx in [1usize, 3, 5] {
        let m = &MODELS[idx];
        let mut s = new_state(m);
        s.sel = SEL_D;
        s.gear = 1;
        let mut i = inp(m, 0.0, 2000.0);
        let (mut eng, mut force) = (vec![], vec![]);
        for _ in 0..60 {
            let o = step(m, &i, &mut s);
            i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
            eng.push(s.eng);
            force.push(o.force);
        }
        let peak = force.iter().cloned().fold(0.0f32, f32::max);
        assert!(force[0] < 0.45 * peak, "{}: no burst at frame 0 ({:.0} of peak {peak:.0})", m.name, force[0]);
        let k95 = eng.iter().position(|&e| e >= 0.95 * m.stall).expect("flares to stall");
        // the pull builds in up to its peak, which comes as the revs reach stall (then the converter's torque
        // multiplication fades as the wheels catch up - real)
        let kp = force.iter().position(|&f| f == peak).unwrap();
        assert!((1..=kp).all(|k| force[k] >= force[k - 1] - 1.0), "{}: the pull builds in to its peak", m.name);
        assert!((kp as f32 - k95 as f32).abs() * i.dt <= 0.1, "{}: the peak comes as the revs reach stall", m.name);
        assert!(eng[..k95].windows(2).all(|w| w[1] >= w[0]), "{}: the revs climb, no yank", m.name);
        let t = k95 as f32 * i.dt;
        println!("{}: flare to stall {t:.2} s, pull frame 0 {:.0} -> peak {peak:.0}", m.name, force[0]);
        flare_t.push((m.name, t));
    }
    // each car's flywheel (rev_up: Galant 1.1, Rover 1.3, Thunder 1.5): the heavy 1960 V8 flares slowest
    let (g, r, th) = (flare_t[0].1, flare_t[1].1, flare_t[2].1);
    // (the Thunder's lower stall, 1,824 rpm like a 1960 converter, offsets its heavier flywheel: it ties the Rover)
    assert!(th >= r - 1e-4 && r > g, "Thunder not quicker than the Rover, Galant quickest: {flare_t:?}");
}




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
/// into the launch: half a second in (before 1st gear's limiter caps both) the car is clearly FASTER than after a plain
/// floored launch (it was 0.1-0.5 km/h slower: the limiter kept cutting while a slow clutch dragged the revs down), with
/// a kick at the start.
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
            for _ in 0..30 {
                let o = step(m, &i, &mut s);
                i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
                peak = peak.max(o.force);
            }
            (i.v, peak)
        };
        let ((v0, p0), (v1, p1)) = (launch(false), launch(true));
        println!("{}: plain launch {v0:.1} km/h after 0.5 s (peak {p0:.0}); dump {v1:.1} km/h (+{:.1}, peak {p1:.0})",
                 m.name, v1 - v0);
        assert!(v1 > v0 + 2.0, "{}: the dump launches harder ({v1:.1} vs {v0:.1})", m.name);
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


/// 2026-11-14 (parked #5, torque-converter overrun slip): what the automatics do OFF the gas today. Each car in D,
/// floored to speed v, then 3 s off the gas with the speed held: gear, engine revs vs the wheels' revs (slip), the
/// engine braking (g). Print only.
#[test]
#[ignore]
fn print_overrun_today() {
    let dt = 1.0f32 / 144.0;
    for (idx, m) in MODELS.iter().enumerate() {
        if m.kind != Kind::Auto {
            continue;
        }
        for v in [15.0f32, 30.0, 50.0, 80.0, 110.0, 140.0] {
            let mut s = new_state(m);
            s.sel = SEL_D;
            s.gear = 1;
            let mut vv = 0.0f32;
            for _ in 0..(20.0 / dt) as u32 {
                let i = Input { dt, ..inp(m, vv, 2000.0) };
                let o = step(m, &i, &mut s);
                vv = (vv + 3.6 * (o.force - vv * DRAG_PER_KMH) / FORCE_PER_MS2 * dt).clamp(0.0, v);
            }
            let (e_on, r_on) = (s.eng, s.rpm);
            let mut last = (0.0, 0.0, 0.0, 0);
            for k in 0..(3.0 / dt) as u32 {
                let i = Input { dt, ..inp(m, v, 0.0) };
                let o = step(m, &i, &mut s);
                if k == 2 || k + 1 == (3.0 / dt) as u32 {
                    println!("OVR {idx} {:<14} v {v:5.0} {} gear {} eng {:.3} wheels {:.3} slip {:+.3} brake {:.3} g  (on gas: eng {e_on:.3} wheels {r_on:.3})",
                             m.name, if k == 2 { "lift " } else { "after" }, s.gear, s.eng, s.rpm, s.eng - s.rpm,
                             -o.force / FORCE_PER_MS2 / 9.81);
                }
                last = (s.eng, s.rpm, o.force, s.gear);
            }
            let _ = last;
        }
    }
}

/// 2026-11-14 (parked #5, player modals: "the most realistic" braking = the engine's whole drag; Rover "locked off the
/// gas"): OFF the gas the converter runs backwards. Galant + Thunder (open): the engine settles BELOW the wheels by
/// fric(e) / (COAST_K r) - the slip grows as the speed falls, never under idle; lifting off drops the revs (they were
/// above the wheels on the gas); the braking is exactly the engine's drag at its own revs (the locked formula at the
/// engine's revs). Rover: from 3rd up above COAST_LOCK_KMH the lockup holds (revs on the wheels, the locked braking);
/// in 2nd or below 40 km/h it slips like the others.
#[test]
fn converter_slips_on_overrun() {
    let dt = 1.0f32 / 144.0;
    let coast = |idx: usize, gear: i32, v: f32| {
        let m = &MODELS[idx];
        let mut s = new_state(m);
        s.sel = SEL_D;
        s.gear = gear;
        let i = Input { dt, ..inp(m, v, 2000.0) };
        for _ in 0..288 {
            s.since = 0.0;
            s.gear = gear;
            step(m, &i, &mut s); // on the gas at this speed
        }
        let on = s.eng;
        let i = Input { dt, ..inp(m, v, 0.0) };
        let mut f = 0.0;
        for _ in 0..432 {
            s.since = 0.0;
            s.gear = gear;
            f = step(m, &i, &mut s).force; // 3 s off the gas, the box held, the speed held
        }
        let r = v / (gear_speed(&i) * m.gt_of(gear));
        (on, s.eng, r, f, m.eb * i.fmax * i.s_top * i.punch * (1.0 + i.accel * m.mm(gear)) / (1.0 - m.idle))
    };
    for idx in [1usize, 5] {
        let m = &MODELS[idx];
        let mut last_gap = 0.0f32;
        for (k, gear) in (1..=m.gears as i32).rev().enumerate() {
            let v = 0.45 * gear_speed(&inp(m, 0.0, 0.0)) * m.gt_of(gear);
            let (on, e, r, f, per) = coast(idx, gear, v);
            let gap = r - e;
            let want = r - m.fric(e) / (COAST_K * r);
            assert!(on > r && e < r && gap > 0.02, "{} gear {gear}: on gas {on:.3} > wheels {r:.3} > off gas {e:.3}", m.name);
            assert!((e - want.max(m.idle)).abs() < 0.004, "{} gear {gear}: settles at {e:.4}, the coupling says {want:.4}", m.name);
            assert!(e >= m.idle - 1e-4, "{}: never under idle", m.name);
            assert!((-f - (e - m.idle).max(0.0) * per).abs() < 0.01 * per, "{} gear {gear}: braking {:.1} = drag at the engine's revs {:.1}",
                    m.name, -f, (e - m.idle) * per);
            if k > 0 {
                assert!(gap / r >= last_gap * 0.999, "{} gear {gear}: the slip share grows as the revs fall", m.name);
            }
            last_gap = gap / r;
        }
    }
    let rover = &MODELS[3];
    let v = 0.6 * gear_speed(&inp(rover, 0.0, 0.0)) * rover.gt_of(4);
    assert!(v > COAST_LOCK_KMH);
    let (_, e, r, f, per) = coast(3, 4, v);
    assert!((r - e).abs() < 0.015 && (-f - (r - rover.idle) * per).abs() < 0.01 * per,
            "Rover 4th at {v:.0} km/h: locked, revs {e:.3} on the wheels {r:.3}, the locked braking");
    let v2 = 30.0f32.min(0.6 * gear_speed(&inp(rover, 0.0, 0.0)) * rover.gt_of(3));
    let (_, e2, r2, _, _) = coast(3, 3, v2);
    assert!(v2 < COAST_LOCK_KMH && r2 - e2 > 0.02, "Rover 3rd at {v2:.0} km/h: the converter opens ({e2:.3} under {r2:.3})");
    let v3 = 0.6 * gear_speed(&inp(rover, 0.0, 0.0)) * rover.gt_of(2);
    let (_, e3, r3, _, _) = coast(3, 2, v3.max(COAST_LOCK_KMH + 5.0));
    assert!(r3 - e3 > 0.02, "Rover 2nd: the converter opens ({e3:.3} under {r3:.3})");
}
