"""Echo rework part 2 (player 2026-11-13 modal "Natural city sound"): real-world echo strength (facade -4 dB, hill
-8 dB), air absorption over the extra path, the late echo voice from the DULL copy (a far facade = a distant boom),
and the twin (dull copy) as a soft street wash when the way is clear."""
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\echo.rs"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:80], s.count(old))
    s = s.replace(old, new)


rep("pub const LOSS_BUILDING_MB: f32 = -100.0;\n",
    "pub const LOSS_BUILDING_MB: f32 = -400.0; // 2026-11-13 modal \"Natural city sound\": -1 dB sounded like a second car\n")
rep("pub const LOSS_TERRAIN_MB: f32 = -600.0;\n", "pub const LOSS_TERRAIN_MB: f32 = -800.0;\n")
rep("/// the direct sound through a building is gone but for what bends round it: -18 dB on the bright voice ...\n",
    """/// air (and a facade's roughness) takes the highs and some level over a long path: -0.5 dB per 100 m of EXTRA path
/// (2026-11-13; air at 1 kHz ~0.5 dB / 100 m); the late echo voice also plays the dull copy (a far facade booms)
pub const AIR_MB_PER_M: f32 = -0.5;
/// the street's wash (2026-11-13 "Natural city sound"): the many weak late reflections between the walls, heard
/// from all round (the twin, at the listener), this far under the loudest echo and this much after it
pub const WASH_MB: f32 = -1000.0;
pub const WASH_LATE: f32 = 0.04;
/// the direct sound through a building is gone but for what bends round it: -18 dB on the bright voice ...
""")
rep("""            vol: (h.vol + pl.loss_mb + mb(sl.gain)).clamp(VOL_MIN, 0.0),
            delay,""", """            vol: (h.vol + pl.loss_mb + mb(sl.gain) + AIR_MB_PER_M * (path - d)).clamp(VOL_MIN, 0.0),
            delay,""")
rep("""    VoiceOut { main_mb: occl * OCC_MAIN_MB, twin, echo }
}""", """    // the street's wash: when the way is clear the dull twin is the soft wash of late reflections round the listener
    // (no direction: it stands at the ears), WASH_MB under the loudest echo, WASH_LATE after it; behind a building
    // the twin stays the muffled car round the corner, whichever is louder
    let mut twin = twin;
    if let Some(top) = echo.iter().filter(|e| e.vol > VOL_MIN).max_by(|a, b| a.vol.partial_cmp(&b.vol).unwrap()) {
        let late = top.delay + WASH_LATE;
        let h = st.hist.at(now.t - late as f64);
        let wash = (top.vol + WASH_MB).clamp(VOL_MIN, 0.0);
        if wash > twin.vol {
            twin = Params { pos: l, vel: [0.0; 3], freq: h.freq, vol: wash, delay: late, min_k: 1.0 };
        }
    }
    VoiceOut { main_mb: occl * OCC_MAIN_MB, twin, echo }
}""")
# the late echo voice (slot 2 = echo[1]) from the dull copy
rep("            if dup(ds, if k == 0 { dull } else { bright }, &mut b) < 0 || b == 0 {",
    "            // twin and the late echo from the dull copy (a far wall booms), the first echo bright (a near slap)\n"
    "            if dup(ds, if k == 1 { bright } else { dull }, &mut b) < 0 || b == 0 {")
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))
print("echo.rs: natural city sound")
