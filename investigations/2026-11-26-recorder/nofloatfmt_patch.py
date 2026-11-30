r"""nofloatfmt_patch.py - the x86 DLL links no C runtime: core's float formatting ({:.1}) needs __aulldiv (64-bit
division) and a 23 KB temporary (`*self = Rec::NEW`) / a 10 KB snapshot copy need __chkstk. Replace every float format
with recorder::F / P (32-bit integer maths), reset the recorder in place, read the snapshot without copying it.
Every replacement must match exactly once (2026-11-26)."""
import shutil

SRC = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src"
BK = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-26-recorder"

REC = [
    ('''/// "12.345": seconds since the start''',
     '''/// a float with `.1` digits (0..3), from 32-bit integer maths only: core's float formatting needs a 64-bit division
/// (__aulldiv) the DLL cannot link (no C runtime). Beyond +-2e9 / 10^digits: "big".
#[derive(Clone, Copy, Debug)]
pub struct F(pub f32, pub u8);

impl fmt::Display for F {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let d = self.1.min(3) as usize;
        let scale = [1u32, 10, 100, 1000][d];
        let v = self.0 * scale as f32;
        if v.is_nan() {
            return f.write_str("nan");
        }
        let neg = v < 0.0;
        let r = if neg { -v } else { v } + 0.5;
        if r >= 2.0e9 {
            return f.write_str(if neg { "-big" } else { "big" });
        }
        let n = r as u32;
        if neg && n != 0 {
            f.write_str("-")?;
        }
        if d == 0 {
            write!(f, "{n}")
        } else {
            write!(f, "{}.{:0w$}", n / scale, n % scale, w = d)
        }
    }
}

/// a position "x,y,z" with one decimal
#[derive(Clone, Copy, Debug)]
pub struct P(pub [f32; 3]);

impl fmt::Display for P {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{},{},{}", F(self.0[0], 1), F(self.0[1], 1), F(self.0[2], 1))
    }
}

/// "12.345": seconds since the start'''),
    ('''        *self = Rec::NEW;
        self.started = true;''',
     '''        // reset in place (a whole Rec::NEW is a 23 KB temporary: __chkstk, which the DLL cannot link)
        for s in self.slots.iter_mut() {
            *s = Slot::default();
        }
        self.steps = 0;
        self.worst = 0;
        self.hitches = 0;
        self.marks = 0;
        self.last_ev.clear();
        self.started = true;'''),
    ('''format_args!("#{n} at {:.1},{:.1},{:.1} (F9)", at[0], at[1], at[2])''',
     '''format_args!("#{n} at {} (F9)", P(at))'''),
    ('''        self.event(now, "AI", format_args!("{} {car:08x} {ta} -> {tb}  {kmh:.0} km/h at {:.1},{:.1},{:.1}",
                                           role_name(role), pos[0], pos[1], pos[2]), out);''',
     '''        self.event(now, "AI", format_args!("{} {car:08x} {ta} -> {tb}  {} km/h at {}", role_name(role), F(kmh, 0), P(pos)),
                   out);'''),
    ('''write!(self.l, "YOU {:.1} km/h gear ", y.kmh);''', '''write!(self.l, "YOU {} km/h gear ", F(y.kmh, 1));'''),
    ('''                let _ = write!(self.l, " eng {:.2} gas {:.2} brake {:.2} wanted {:.2} bar {} arrest {:.1} dmg {:.2} \\
                                        at {:.1},{:.1},{:.1} above ground {:.1} road {rk}/{rm}",
                               y.eng, y.throttle, y.brake, y.wanted, y.bar, y.arrest, y.dmg, y.pos[0], y.pos[1],
                               y.pos[2], y.pos[1] - g);''',
     '''                let _ = write!(self.l, " eng {} gas {} brake {} wanted {} bar {} arrest {} dmg {} at {} above ground {} \\
                                        road {rk}/{rm}",
                               F(y.eng, 2), F(y.throttle, 2), F(y.brake, 2), F(y.wanted, 2), y.bar, F(y.arrest, 1),
                               F(y.dmg, 2), P(y.pos), F(y.pos[1] - g, 1));'''),
    ('''        let mut snap = self.snap;
        let n = view.cars(&mut snap);''',
     '''        // straight into the recorder's own buffer (a copy on the stack would be 10 KB: __chkstk)
        let n = view.cars(&mut self.snap);'''),
    ('''        for (k, c) in snap.iter().enumerate().take(n) {
            if c.role == ROLE_PLAYER || c.id == 0 {''',
     '''        for k in 0..n {
            let c = &self.snap[k].clone();
            if c.role == ROLE_PLAYER || c.id == 0 {'''),
    ('''            let c = snap[k];
            let g = view.ground(c.pos[0], c.pos[2]);''',
     '''            let c = self.snap[k];
            let g = view.ground(c.pos[0], c.pos[2]);'''),
    ('''            let _ = write!(self.l, "CAR {:08x} {} state {}/{} {:.0} km/h {:.0} m at {:.1},{:.1},{:.1} above ground {:.1} \\
                                    road {rk}/{rm}",
                           c.id, role_name(c.role), c.state, c.prev, c.kmh, d, c.pos[0], c.pos[1], c.pos[2],
                           c.pos[1] - g);''',
     '''            let _ = write!(self.l, "CAR {:08x} {} state {}/{} {} km/h {} m at {} above ground {} road {rk}/{rm}",
                           c.id, role_name(c.role), c.state, c.prev, F(c.kmh, 0), F(d, 0), P(c.pos), F(c.pos[1] - g, 1));'''),
    ('''            let _ = write!(l, "STATE {:08x} {} {}/{} -> {} {}/{}  {:.0} m", c.id, role_name(c.role), s.state, s.prev,
                           role_name(c.role), c.state, c.prev, d);''',
     '''            let _ = write!(l, "STATE {:08x} {} {}/{} -> {} {}/{}  {} m", c.id, role_name(c.role), s.state, s.prev,
                           role_name(c.role), c.state, c.prev, F(d, 0));'''),
    ('''                let _ = write!(l, "STUCK {:08x} {} state {}/{} for {} s at {:.1},{:.1},{:.1} above ground {:.1} road \\
                                   {rk}/{rm}  {:.0} m",
                               c.id, role_name(c.role), c.state, c.prev, now.wrapping_sub(since) / 1000, c.pos[0],
                               c.pos[1], c.pos[2], c.pos[1] - g, d);''',
     '''                let _ = write!(l, "STUCK {:08x} {} state {}/{} for {} s at {} above ground {} road {rk}/{rm}  {} m",
                               c.id, role_name(c.role), c.state, c.prev, now.wrapping_sub(since) / 1000, P(c.pos),
                               F(c.pos[1] - g, 1), F(d, 0));'''),
    ('''                let _ = write!(l, "MOVED {:08x} {} after {} s stuck at {:.1},{:.1},{:.1}", c.id, role_name(c.role),
                               now.wrapping_sub(since) / 1000, at[0], at[1], at[2]);''',
     '''                let _ = write!(l, "MOVED {:08x} {} after {} s stuck at {}", c.id, role_name(c.role),
                               now.wrapping_sub(since) / 1000, P(at));'''),
]
POL = [
    ('''"blame {car:08x} {} for {} heat {heat:.2}", who(car),''',
     '''"blame {car:08x} {} for {} heat {}", who(car),'''),
    ('''if kind == BLAME_PED { "a pedestrian" } else { "ramming a cop" })),''',
     '''if kind == BLAME_PED { "a pedestrian" } else { "ramming a cop" }, F(heat, 2))),'''),
    ('''"chase cop {cop:08x} -> {car:08x} {} at {dist:.0} m", who(car))),''',
     '''"chase cop {cop:08x} -> {car:08x} {} at {} m", who(car), F(dist, 0))),'''),
    ('''        use crate::recorder::{glue, role_name};''', '''        use crate::recorder::{glue, role_name, F};'''),
]
for name, reps in (("recorder.rs", REC), ("police.rs", POL)):
    p = SRC + "\\" + name
    s = open(p, encoding="utf-8").read()
    for old, new in reps:
        n = s.count(old)
        assert n == 1, f"{name}: {n} matches for:\n{old}"
        s = s.replace(old, new)
    assert ":.0}" not in s and ":.1}" not in s and ":.2}" not in s, name + ": a float format is left"
    shutil.copy2(p, BK + "\\" + name.replace(".rs", "_before_nofloatfmt.rs"))
    open(p, "w", encoding="utf-8").write(s)
    print(name, "patched:", len(reps))
