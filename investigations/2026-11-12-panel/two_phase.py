"""crdrive: REALISTIC two-phase automatic shifts (player 2026-11-13: "Two-phase + realistic shift time. Make the shift
as REALISTIC as Possible. change the Rover's Quickshift to realistic too").
A real torque-converter upshift: TORQUE PHASE (the oncoming clutch takes the load: the engine stays on the old gear's
revs while the output pull slides from the old gear's level to a little under the new gear's), then INERTIA PHASE (the
revs sink to the new gear in an S-curve; without engine torque management the flywheel's spin gives a small push).
Sources: torque + inertia phases ~0.15-0.5 s each, clutch take-up 70-150 ms before the revs move (shift-control
patents, Nature 2022 7-speed study); ZF 6HP quick box ~200 ms best case, the generation before up to 800 ms.
Per car (shift_time = the whole shift, SHIFT_HOLD of it the torque phase, shift_floor = the dip under the new gear's
pull at the end of the torque phase, shift_bump = the inertia push):
  Thunder 1960 hydraulic 3-speed: 0.90 s, dip 0.75, push 1.15 (no torque management)
  Galant 4-speed (Crown-Vic-like): 0.60 s, dip 0.80, push 1.05 (mild spark retard)
  Rover 6-speed quick box: 0.30 s, dip 0.85, push 1.00 (ECU torque cut)
Replaces the AUTO_SLUR exponential (revs fell fastest at the start = felt quick). Manual / F1 untouched."""
import io

W = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src"


def edit(name, pairs):
    p = W + "\\" + name
    b = open(p, "rb").read().decode("utf-8")
    nl = "\r\n" if "\r\n" in b else "\n"
    t = b.replace("\r\n", "\n")
    for a, c in pairs:
        assert t.count(a) == 1, (name, a[:70], t.count(a))
        t = t.replace(a, c)
    open(p, "wb").write(t.replace("\n", nl).encode("utf-8"))
    print(name, "done")


edit("model.rs", [
    ("    /// fraction of the drive force kept while a shift happens (0 = clutch in, autos keep some)\n"
     "    pub shift_floor: f32,\n",
     "    /// fraction of the drive force kept while a shift happens (0 = clutch in). Automatics: the dip under the new\n"
     "    /// gear's pull at the end of the torque phase (2026-11-13 two-phase shifts)\n"
     "    pub shift_floor: f32,\n"
     "    /// automatics: the inertia phase's push over the new gear's pull (the flywheel's spin given back; 1 = an\n"
     "    /// engine with torque management, none)\n"
     "    pub shift_bump: f32,\n"),
    ("    Model { name, kind: Kind::Auto, gears, gt, shift_time, shift_floor, tr0, stall, up_full, up_light: 0.45,\n",
     "    Model { name, kind: Kind::Auto, gears, gt, shift_time, shift_floor, shift_bump: 1.0, tr0, stall, up_full,\n"
     "            up_light: 0.45,\n"),
    ("    Model { name, kind: Kind::Manual, gears, gt, shift_time: 0.25, shift_floor: 0.0, tr0: 1.0, stall: 0.0,\n",
     "    Model { name, kind: Kind::Manual, gears, gt, shift_time: 0.25, shift_floor: 0.0, shift_bump: 1.0, tr0: 1.0,\n"
     "            stall: 0.0,\n"),
    # Galant: 0.45 s / 0.30 -> 0.60 s / dip 0.80, push 1.05
    ("    Model { od: 1, rev_up: 1.1, rev_fall: 0.8, inertia: 0.32,\n"
     "            ..auto(\"Galant S500\", 4, [0.40, 0.70, 1.05, 1.50, 0.0, 0.0], 0.45, 0.30, 2.0, 0.40, 0.84, 0.45, 1.2,\n",
     "    //    Shifts (2026-11-13, realistic two-phase): 0.60 s, dip 0.80, a small push 1.05 (mild spark retard)\n"
     "    Model { od: 1, rev_up: 1.1, rev_fall: 0.8, inertia: 0.32, shift_bump: 1.05,\n"
     "            ..auto(\"Galant S500\", 4, [0.40, 0.70, 1.05, 1.50, 0.0, 0.0], 0.60, 0.80, 2.0, 0.40, 0.84, 0.45, 1.2,\n"),
    # Rover: 0.18 s / 0.50 -> 0.30 s / dip 0.85 (ECU torque cut: no push)
    ("            ..auto(\"Rover H1200\", 6, [0.28, 0.45, 0.65, 0.88, 1.15, 1.50], 0.18, 0.50, 1.8, 0.42, 0.86, 0.45, 1.1, 0.8,\n",
     "            // shifts (2026-11-13): 0.30 s, dip 0.85, no push - a quick ZF-6HP-like box with ECU torque cut (0.18 s was\n"
     "            // the maker's best case, not a floored upshift)\n"
     "            ..auto(\"Rover H1200\", 6, [0.28, 0.45, 0.65, 0.88, 1.15, 1.50], 0.30, 0.85, 1.8, 0.42, 0.86, 0.45, 1.1, 0.8,\n"),
    # Thunder: 0.55 s / 0.35 -> 0.90 s / dip 0.75, push 1.15
    ("            safe_over: 0.06, inertia: 0.35,\n"
     "            ..auto(\"Thunder-1960\", 3, [0.45, 0.85, 1.50, 0.0, 0.0, 0.0], 0.55, 0.35, 2.2, 0.38, 0.80, 0.40,\n",
     "            safe_over: 0.06, inertia: 0.35,\n"
     "            // shifts (2026-11-13): a lazy 1960 hydraulic box, 0.90 s, dip 0.75, and the push of a heavy flywheel\n"
     "            // with no torque management (1.15)\n"
     "            shift_bump: 1.15,\n"
     "            ..auto(\"Thunder-1960\", 3, [0.45, 0.85, 1.50, 0.0, 0.0, 0.0], 0.90, 0.75, 2.2, 0.38, 0.80, 0.40,\n"),
])

edit("drive.rs", [
    ("    pub glitch_t: f32, // ... how long the reading has stayed down after such a drop\n}\n",
     "    pub glitch_t: f32, // ... how long the reading has stayed down after such a drop\n"
     "    pub cur_g: i32,    // the gear the box was in last step, and the gear a shift started from (two-phase shifts)\n"
     "    pub from_g: i32,\n}\n"),
    ("up_jit: 0.0, need: 0.0, over: 0.0, vprev: 0.0, glitch_t: 0.0 };",
     "up_jit: 0.0, need: 0.0, over: 0.0, vprev: 0.0, glitch_t: 0.0,\n"
     "                                 cur_g: 0, from_g: 0 };"),
    ("/// an automatic's shift: the revs slur to the new gear's at this many 'time constants' per shift (3 = 95 % of the\n"
     "/// way by its end) - the next band takes up while the converter slips, no snap like a robotised / dual-clutch box\n"
     "/// (player 2026-11-13: \"Usually when Thunder shifts, it is soft, now it feels like dual clutch\")\n"
     "const AUTO_SLUR: f32 = 3.0;\n",
     "/// an automatic's shift in two phases (player 2026-11-13: \"Make the shift as REALISTIC as Possible\"): this share\n"
     "/// of it is the TORQUE PHASE (the oncoming clutch takes the load, the revs stay on the old gear), the rest the\n"
     "/// INERTIA PHASE (the revs sink to the new gear in an S-curve). Every car's ~0.27: Thunder 0.25 of 0.90 s, Galant\n"
     "/// 0.16 of 0.60 s, Rover 0.08 of 0.30 s (clutch take-up 70-150 ms before the revs move)\n"
     "const SHIFT_HOLD: f32 = 0.27;\n\n"
     "/// 0..1 -> 0..1 with no step and no kink at either end\n"
     "fn smooth(x: f32) -> f32 {\n"
     "    let x = x.clamp(0.0, 1.0);\n"
     "    x * x * (3.0 - 2.0 * x)\n"
     "}\n"),
    # remember where a shift came from
    ("    if i.ai {\n        ai_gear(m, i, s);\n    } else if m.kind == Kind::Auto {\n        auto_shift(m, i, s);\n    }\n",
     "    if i.ai {\n        ai_gear(m, i, s);\n    } else if m.kind == Kind::Auto {\n        auto_shift(m, i, s);\n    }\n"
     "    if s.gear != s.cur_g {\n        s.from_g = s.cur_g; // a two-phase shift starts from here\n"
     "        s.cur_g = s.gear;\n    }\n"),
    # revs: hold on the old gear, then an S-curve to the new one
    ("        // a shift: the driver / the box matches the revs (no shove from a shift, as before). A torque-converter\n"
     "        // automatic lets them slur across over the shift instead of snapping (AUTO_SLUR)\n"
     "        if auto {\n"
     "            // the next band's grip builds through the shift (gentle at first, the gear's normal lock by the end,\n"
     "            // so nothing is left to snap when it is done)\n"
     "            let p = (1.0 - s.shift_t / m.shift_time.max(1e-3)).clamp(0.0, 1.0);\n"
     "            engine(m, s, gasf, Hold::To(rc, AUTO_SLUR / m.shift_time.max(0.05) + LOCK_AUTO * p * p), i.dt);\n"
     "        } else {\n",
     "        // a shift: the driver / the box matches the revs (no shove from a shift, as before). An automatic in two\n"
     "        // phases: the revs stay on the old gear while the next clutch takes the load, then sink in an S-curve\n"
     "        if auto {\n"
     "            let p = (1.0 - s.shift_t / m.shift_time.max(1e-3)).clamp(0.0, 1.0);\n"
     "            let rf = if s.from_g >= 1 {\n"
     "                let r0 = wheel_rpm(m, i, s.from_g);\n"
     "                if gas && r0 < m.stall { m.stall } else { r0 }.max(m.idle)\n"
     "            } else {\n"
     "                rc\n"
     "            };\n"
     "            let target = rf + (rc - rf) * smooth((p - SHIFT_HOLD) / (1.0 - SHIFT_HOLD));\n"
     "            engine(m, s, gasf, Hold::To(target, LOCK_AUTO), i.dt);\n"
     "        } else {\n"),
    # pull: torque phase old -> dip, inertia phase dip -> push -> full
    ("        shift_k = m.shift_floor;\n"
     "        if auto {\n"
     "            // the pull fades in from the floor to full over the shift (smoothstep: no step at either end)\n"
     "            let p = (1.0 - s.shift_t / m.shift_time.max(1e-3)).clamp(0.0, 1.0);\n"
     "            shift_k += (1.0 - m.shift_floor) * p * p * (3.0 - 2.0 * p);\n"
     "        }\n",
     "        shift_k = m.shift_floor;\n"),
    ("    Output { force: sign * force * shift_k * i.punch + shove_f, f, brake: None }\n}\n",
     "    if auto && s.shift_t > 0.0 {\n"
     "        // two phases (2026-11-13): the torque phase slides the pull from the old gear's to the dip under the new\n"
     "        // gear's, the inertia phase brings it up to full with the flywheel's push on the way (no step anywhere)\n"
     "        let p = (1.0 - s.shift_t / m.shift_time.max(1e-3)).clamp(0.0, 1.0);\n"
     "        shift_k = if p < SHIFT_HOLD {\n"
     "            let k0 = if s.from_g >= 1 && force > 1e-3 { gear_pull(m, i, s, s.from_g, fe, vd) / force } else { 1.0 };\n"
     "            k0 + (m.shift_floor - k0) * smooth(p / SHIFT_HOLD)\n"
     "        } else {\n"
     "            let q = (p - SHIFT_HOLD) / (1.0 - SHIFT_HOLD);\n"
     "            m.shift_floor + (1.0 - m.shift_floor) * smooth(q) + (m.shift_bump - 1.0) * 4.0 * q * (1.0 - q)\n"
     "        };\n"
     "    }\n"
     "    Output { force: sign * force * shift_k * i.punch + shove_f, f, brake: None }\n}\n\n"
     "/// an automatic's pull in `gear` at this moment (the drive force below, before the sign / shift / punch): the old\n"
     "/// gear's pull a torque phase starts from. The same steps as the drive force, for an automatic on the gas\n"
     "fn gear_pull(m: &Model, i: &Input, s: &State, gear: i32, fe: f32, vd: f32) -> f32 {\n"
     "    let mut r = wheel_rpm(m, i, gear);\n"
     "    let mut tr = 1.0;\n"
     "    if r < m.stall {\n"
     "        tr = 1.0 + (m.tr0 - 1.0) * (1.0 - r / m.stall);\n"
     "        let flare = (s.eng / m.stall).clamp(0.0, 1.0);\n"
     "        tr *= flare * flare;\n"
     "        r = m.stall;\n"
     "    }\n"
     "    let mg = 1.0 + i.accel * m.mm(gear);\n"
     "    let tq = m.tc(r.max(m.idle)) * m.tcn();\n"
     "    let mut force = tq * tr * mg * fe;\n"
     "    let av = fabs(i.v).max(1.0);\n"
     "    let fr = (vd / av).max(1.0) * fe;\n"
     "    let fs = (1.0 + (50.0 - av).max(0.0) * i.accel / 40.0) * fe;\n"
     "    force = force.min(fs + i.power * (fr - fs));\n"
     "    force *= m.shape(s.eng.max(r));\n"
     "    force *= 1.0 - MISFIRE * s.ingest.clamp(0.0, 1.0);\n"
     "    if s.limp {\n"
     "        force *= if s.eng.max(r) >= LIMP_REVS { 0.0 } else { LIMP_POWER };\n"
     "    }\n"
     "    force\n"
     "}\n"),
])
