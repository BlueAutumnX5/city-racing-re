"""Replace the automatic shift test with the two-phase version, drop the temporary trace test."""
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\tests.rs"
b = open(p, "rb").read().decode("utf-8").replace("\r\n", "\n")
if "\n#[test]\nfn zz_trace_galant_shift()" in b:
    b = b[:b.index("\n#[test]\nfn zz_trace_galant_shift()")] + "\n"
s = b.index("/// Player 2026-11-13: \"the automatics now behave like dual clutch?")
e = b.index("/// the torque phase's share, as drive.rs has it")
NEW = r'''/// Player 2026-11-13: "the automatics now behave like dual clutch?" then "Make the shift as REALISTIC as Possible".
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
        let slip_end = eng[b] - rpm[b];
        let slip_after = eng[b + 20] - rpm[b + 20];
        assert!((slip_end - slip_after).abs() < 0.02, "{}: at its normal slip by the end ({slip_end:.3} vs {slip_after:.3})",
                m.name);
        let settled = force[b + 20];
        let step_up = (a + 1..b + 20).map(|k| (force[k] - force[k - 1]).abs()).fold(0.0f32, f32::max);
        assert!(step_up <= 0.10 * settled, "{}: no step in the pull ({step_up:.0} of {settled:.0})", m.name);
        let push = force[a..=b].iter().cloned().fold(0.0f32, f32::max);
        println!("{}: {dur:.2} s; torque phase on the old gear (off {off_old:.3}); inertia {:.0} % of the way at its \
                  middle ({:.2} early, {:.2} late); pull before {:.0}, max in the shift {push:.0}, settled {settled:.0}",
                 m.name, way(mid) * 100.0, way(early), way(late), force[a - 1]);
    }
}

'''
b = b[:s] + NEW + b[e:]
open(p, "wb").write(b.replace("\n", "\r\n").encode("utf-8"))
print("test replaced")
