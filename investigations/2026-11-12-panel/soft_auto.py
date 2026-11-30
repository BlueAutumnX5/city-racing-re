"""crdrive: torque-converter automatics shift SOFTLY again (player 2026-11-13: "the automatics now behave like dual
clutch? Usually when Thunder shifts, it is soft, now it feels like dual clutch").
Was: every shift snapped the engine revs to the new gear at once (s.eng = rc - heard as an instant 'brap') and held
the pull at shift_floor, then stepped to full at the end (a kick). Now, automatics only: the revs slur across to the
new gear over the shift (the next band taking up while the converter slips) and the pull fades in smoothly from
shift_floor to full (smoothstep: no step at either end). Manual / F1 unchanged."""
import io
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\drive.rs"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:70], t.count(a))
    t = t.replace(a, b)


rep("const LOCK_AUTO: f32 = 25.0;\n",
    "const LOCK_AUTO: f32 = 25.0;\n"
    "/// an automatic's shift: the revs slur to the new gear's at this many 'time constants' per shift (3 = 95 % of the\n"
    "/// way by its end) - the next band takes up while the converter slips, no snap like a robotised / dual-clutch box\n"
    "/// (player 2026-11-13: \"Usually when Thunder shifts, it is soft, now it feels like dual clutch\")\n"
    "const AUTO_SLUR: f32 = 3.0;\n")

rep("""    } else if s.shift_t > 0.0 {
        // a shift: the driver / the box matches the revs (no shove from a shift, as before)
        s.eng = rc;
""", """    } else if s.shift_t > 0.0 {
        // a shift: the driver / the box matches the revs (no shove from a shift, as before). A torque-converter
        // automatic lets them slur across over the shift instead of snapping (AUTO_SLUR)
        if auto {
            engine(m, s, gasf, Hold::To(rc, AUTO_SLUR / m.shift_time.max(0.05)), i.dt);
        } else {
            s.eng = rc;
        }
""")

rep("""    let mut shift_k = 1.0;
    if s.shift_t > 0.0 {
        if m.shift_floor <= 0.0 {
            return zero(f);
        }
        shift_k = m.shift_floor;
    }
""", """    let mut shift_k = 1.0;
    if s.shift_t > 0.0 {
        if m.shift_floor <= 0.0 {
            return zero(f);
        }
        shift_k = m.shift_floor;
        if auto {
            // the pull fades in from the floor to full over the shift (smoothstep: no step at either end)
            let p = (1.0 - s.shift_t / m.shift_time.max(1e-3)).clamp(0.0, 1.0);
            shift_k += (1.0 - m.shift_floor) * p * p * (3.0 - 2.0 * p);
        }
    }
""")
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("soft auto done")
