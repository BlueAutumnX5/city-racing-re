"""crdrive: realistic MANUAL / F1 shifts and a real clutch dump (player 2026-11-13 modal: Good driver for you,
skill-based AI, Uber head nod; "if I press gas while I press clutch at first gear, make it raw jerks like people do
clutch dump"; "the clutch dump ... I feel a little presence"). See README "MANUAL REVISIT"."""
W = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\drive.rs"
b = open(W, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in b else "\n"
t = b.replace("\r\n", "\n")


def rep(a, c):
    global t
    assert t.count(a) == 1, (a[:80], t.count(a))
    t = t.replace(a, c)


# state: this shift's blip
rep("    pub cur_g: i32,    // the gear the box was in last step, and the gear a shift started from (two-phase shifts)\n"
    "    pub from_g: i32,\n}\n",
    "    pub cur_g: i32,    // the gear the box was in last step, and the gear a shift started from (two-phase shifts)\n"
    "    pub from_g: i32,\n"
    "    pub blip: bool,    // manual / F1: this downshift gets a throttle blip (rev-matched); its clutch speed is free_k\n}\n")
rep("                                 cur_g: 0, from_g: 0 };",
    "                                 cur_g: 0, from_g: 0, blip: false };")

# constants
rep("const SHIFT_HOLD: f32 = 0.27;\n",
    "const SHIFT_HOLD: f32 = 0.27;\n\n"
    "// ---- manual / F1 shifts (player 2026-11-13: realistic, \"Good driver\" for you, skill-based AI, the Uber's head nod).\n"
    "// The clutch is in for the whole shift: going up, the driver is off the gas and the revs fall at the engine's own\n"
    "// pace; going down, a blip brings them to the new gear (you always, the F1 robot always, the AI by skill) or they\n"
    "// fall too and the clutch drags them up (a jerk). When the clutch comes out, engine and car meet through the\n"
    "// flywheel-momentum sync (the same lurch as letting the clutch in), as fast as this clutch is let in (/s):\n"
    "const ENGAGE_SMOOTH: f32 = 6.0; // a good driver: you, a skilled AI\n"
    "const ENGAGE_SLOPPY: f32 = 16.0; // a sloppy driver lets it snap\n"
    "const ENGAGE_ROBOT: f32 = 14.0; // the F1 box's robot clutch: quick and firm (the head nod)\n"
    "const BLIP_K: f32 = 25.0; // a blip takes the revs to the new gear's this fast (/s)\n"
    "/// your manual shift (X / Z, the game works the clutch): a good driver's 0.30 s (the model's shift_time stays the AI's base)\n"
    "pub const PLAYER_MANUAL_SHIFT: f32 = 0.30;\n"
    "/// a clutch DUMP (player 2026-11-13: \"make it raw jerks like people do clutch dump ... to move a heavy car\"): let out\n"
    "/// with the engine this far over the wheels on the gas it grabs at once (SYNC_DUMP) and loads the engine under its\n"
    "/// cut, so the flywheel's spin goes INTO the launch (before: the limiter kept cutting while a slow 8/s clutch dragged\n"
    "/// the revs down - 0.1-0.5 km/h SLOWER after 1 s than a plain launch)\n"
    "const DUMP_GAP: f32 = 0.25;\n"
    "const SYNC_DUMP: f32 = 30.0;\n")

# your key shifts
rep("""    let mut g = s.gear;
    if up && g < m.gears as i32 {
        g += 1;
        s.shift_t = m.shift_time;
    }
    // N -> R at any speed (player 2026-11-01); rolling forward fast, R just sits on its limiter
    if dn && g > -1 {
        g -= 1;
        s.shift_t = m.shift_time;
    }
    s.gear = g;
""", """    let mut g = s.gear;
    // you: a good driver (smooth clutch, rev-matched downshifts); the F1 box: its robot
    let own_t = if m.kind == Kind::Manual { PLAYER_MANUAL_SHIFT } else { m.shift_time };
    if up && g < m.gears as i32 {
        g += 1;
        s.shift_t = own_t;
    }
    // N -> R at any speed (player 2026-11-01); rolling forward fast, R just sits on its limiter
    if dn && g > -1 {
        g -= 1;
        s.shift_t = own_t;
    }
    if g != s.gear {
        s.blip = true;
        s.free_k = if m.kind == Kind::F1 { ENGAGE_ROBOT } else { ENGAGE_SMOOTH };
    }
    s.gear = g;
""")

# the AI's shifts: blip + clutch from its skill
rep("""fn ai_shift_to(m: &Model, s: &mut State, g: i32) {
    s.gear = g;
    s.shift_t = human_shift_time(m, s);
""", """fn ai_shift_to(m: &Model, s: &mut State, g: i32) {
    s.gear = g;
    s.shift_t = human_shift_time(m, s);
    // how this driver works the clutch and the throttle this time (manual: by skill, a little different every shift;
    // the F1 robot always the same). Automatics draw nothing here (their random numbers stay as they were)
    if m.kind == Kind::F1 {
        s.blip = true;
        s.free_k = ENGAGE_ROBOT;
    } else if m.kind == Kind::Manual {
        let sloppy = 1.0 - s.skill.clamp(0.0, 1.0);
        s.blip = rnd(s) < 0.25 + 0.75 * (1.0 - sloppy);
        s.free_k = ENGAGE_SMOOTH + (ENGAGE_SLOPPY - ENGAGE_SMOOTH) * sloppy * (0.5 + rnd(s));
    }
""")

# the shift itself
rep("""            engine(m, s, gasf, Hold::To(target, LOCK_MANUAL), i.dt);
        } else {
            s.eng = rc;
        }
        s.free = false;
        s.sync = false;
        wear(m, s, i.dt); // ... but a downshift into too low a gear is a money shift
""", """            engine(m, s, gasf, Hold::To(target, LOCK_MANUAL), i.dt);
            s.free = false;
        } else {
            // manual / F1: the clutch is in. Up: off the gas, the revs fall at the engine's pace. Down: a blip to
            // the new gear's revs, or (no blip) they fall too and the clutch will drag them up. The engagement speed
            // set when the shift started (free_k) is used by the sync once the clutch comes out
            let down = s.from_g >= 1 && s.gear >= 1 && s.gear < s.from_g;
            if down && s.blip {
                engine(m, s, gasf, Hold::To(rc, BLIP_K), i.dt);
            } else {
                engine(m, s, 0.0, Hold::Free(1.0), i.dt);
            }
            s.free = true;
        }
        s.sync = false;
        wear(m, s, i.dt); // ... but a downshift into too low a gear is a money shift
""")

# the dump
rep("""        if s.free && fabs(s.eng - rc) > SYNC_GAP {
            s.sync = true; // clutch let in / N -> D / landing: engine and car meet
        }
""", """        if s.free && !auto && gas && s.free_k == SYNC_CLUTCH && s.eng - rc > DUMP_GAP {
            s.free_k = SYNC_DUMP; // the clutch let go with the engine screaming: it grabs at once
        }
        if s.free && fabs(s.eng - rc) > SYNC_GAP {
            s.sync = true; // clutch let in / N -> D / landing / a shift's clutch out: engine and car meet
        }
""")
rep("""            engine(m, s, gasf, Hold::To(rc, k), i.dt);
            // the spin the flywheel lost""", """            engine(m, s, gasf, Hold::To(rc, k), i.dt);
            if k >= SYNC_DUMP && s.eng > rc {
                s.cut = false; // a dumped clutch loads the engine under its cut at once: it keeps pulling
            }
            // the spin the flywheel lost""")

open(W, "wb").write(t.replace("\n", nl).encode("utf-8"))
print("manual realism done")
