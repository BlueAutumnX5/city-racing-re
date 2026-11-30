"""crdrive: a real torque-converter launch for the automatics (player 2026-11-13: "the automatics when starting from 0
is burst power instead of slipping like normal automatics"; modal: all 3 automatics, AI too).
Was: below stall the engine was yanked to the stall revs (LOCK_AUTO, ~0.1 s) and the force used the full stall torque
x tr0 from the first frame - 2x the pull of any later moment, before the engine had spun up.
Now, while the converter slips under gas (wheel revs below stall): the engine revs up at its OWN pace (its flywheel,
rev_up) and settles at stall (the converter's load), and the converter passes torque as (engine revs / stall)^2 (a
fluid coupling's capacity), so the pull builds in as the revs flare. Manual / F1 untouched."""
import io
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\drive.rs"
b = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in b else "\n"
t = b.replace("\r\n", "\n")


def rep(a, c):
    global t
    assert t.count(a) == 1, (a[:70], t.count(a))
    t = t.replace(a, c)


rep("""        } else {
            engine(m, s, gasf, Hold::To(rc, if auto { LOCK_AUTO } else { LOCK_MANUAL }), i.dt);
        }
""", """        } else if auto && gas && r < m.stall && s.eng < rc {
            // the converter slipping on a launch: the engine flares up at its own pace (its flywheel) and settles
            // at the stall revs, where the converter's load matches its torque (player 2026-11-13: "burst power
            // instead of slipping like normal automatics")
            engine(m, s, gasf, Hold::Free(1.0), i.dt);
            s.eng = s.eng.min(rc);
        } else {
            engine(m, s, gasf, Hold::To(rc, if auto { LOCK_AUTO } else { LOCK_MANUAL }), i.dt);
        }
""")

rep("""        if r < m.stall {
            tr = 1.0 + (m.tr0 - 1.0) * (1.0 - r / m.stall);
            r = m.stall;
            s.rpm = r;
        }
""", """        if r < m.stall {
            tr = 1.0 + (m.tr0 - 1.0) * (1.0 - r / m.stall);
            // a fluid coupling passes torque as the square of the engine's revs: full only once it has flared to
            // stall (at idle the Thunder passes 16 %), so a launch builds in instead of a burst
            let flare = (s.eng / m.stall).clamp(0.0, 1.0);
            tr *= flare * flare;
            r = m.stall;
            s.rpm = r;
        }
""")
io.open(p, "w", encoding="utf-8", newline="").write(t.replace("\n", nl))
print("converter launch done")
