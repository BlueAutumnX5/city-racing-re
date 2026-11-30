"""crdrive test: the automatics' full-throttle upshift is soft (revs slur, pull fades in)."""
import io
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\tests.rs"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")
assert "automatic_upshifts_are_soft" not in t
t += '''
/// Player 2026-11-13: "the automatics now behave like dual clutch? Usually when Thunder shifts, it is soft". Floored
/// through the 1-2 upshift of every automatic, the car's speed integrated from the force: the revs slur down over the
/// shift (no single step takes more than a third of the drop; a dual-clutch-like snap took all of it in one step) and
/// reach the new gear by the end; the pull never steps up by more than 10 % of the new gear's settled pull (the old
/// end of shift stepped from the floor straight to full).
#[test]
fn automatic_upshifts_are_soft() {
    for idx in [1usize, 3, 5] {
        let m = &MODELS[idx];
        let mut s = new_state(m);
        s.sel = SEL_D;
        s.gear = 1;
        s.since = 5.0;
        let mut i = inp(m, 5.0, 2000.0);
        let (mut eng, mut force, mut gear, mut shifting) = (vec![], vec![], vec![], vec![]);
        let mut t = 0.0;
        let mut done = -1.0f32;
        while t < 20.0 {
            let o = step(m, &i, &mut s);
            i.v += o.force / FORCE_PER_MS2 * i.dt * 3.6;
            eng.push(s.eng);
            force.push(o.force);
            gear.push(s.gear);
            shifting.push(s.shift_t > 0.0);
            t += i.dt;
            if done < 0.0 && s.gear == 2 && s.shift_t <= 0.0 {
                done = t;
            }
            if done > 0.0 && t > done + 0.4 {
                break;
            }
        }
        let a = gear.iter().position(|&g| g == 2).expect("an upshift");
        let b = a + shifting[a..].iter().position(|&x| !x).expect("the shift ends");
        let drop = eng[a - 1] - eng[b + 20];
        let worst = (a..=b).map(|k| eng[k - 1] - eng[k]).fold(0.0f32, f32::max);
        assert!(drop > 0.05, "{}: the revs come down on the upshift ({drop:.3})", m.name);
        assert!(worst <= drop / 3.0, "{}: the revs slur (worst step {worst:.3} of {drop:.3})", m.name);
        let settled = force[b + 20];
        let jump = (a + 1..b + 20).map(|k| force[k] - force[k - 1]).fold(0.0f32, f32::max);
        assert!(jump <= 0.10 * settled, "{}: the pull fades in (largest step up {jump:.0} of {settled:.0})", m.name);
        let gap = (eng[b + 3] - eng[b + 20]).abs();
        assert!(gap < 0.15 * drop, "{}: the revs reach the new gear by the shift's end (gap {gap:.3})", m.name);
        println!("{}: shift {:.2} s, rev drop {drop:.3} worst step {worst:.3}, pull step {jump:.0} / {settled:.0}",
                 m.name, (b - a) as f32 * i.dt);
    }
}
'''
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("test added")
