"""Echo rework part 1 (player: "it plays the whole tire screech sound instead of stopping when the tires are now
gripping"): a screech echo follows its source - the game stops the car's screech voice when grip returns
(0x00439bce: [car+0x8188] skid gone -> 0x0046d750, [car+0x7ff4] cleared); the echo copy stops its own delay later."""
p = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\echo.rs"
s = open(p, "rb").read().decode("utf-8")
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")


def rep(old, new, n=1):
    global s
    assert s.count(old) == n, (old[:80], s.count(old))
    s = s.replace(old, new)


# pure rule + test
rep("/// one echo of a one-shot sound (a crash, a tyre screech): when it starts after the sound, where it stands, how loud\n",
    """/// a screech echo follows its source (player 2026-11-13: "it plays the whole tire screech sound instead of stopping
/// when the tires are now gripping"): the game stops a car's screech the moment its tyres grip again; the wall's copy
/// of the last of it arrives `delay` later, so the echo stops then - not at the end of its sample. Returns the stop
/// time (0 = still following) and whether to stop now. `same` = the car still has that screech voice.
pub fn screech_follow(stop_at: f64, same: bool, now: f64, delay: f32) -> (f64, bool) {
    let stop_at = if stop_at == 0.0 && !same { now + delay as f64 } else { stop_at };
    (stop_at, stop_at > 0.0 && now >= stop_at)
}

/// one echo of a one-shot sound (a crash, a tyre screech): when it starts after the sound, where it stands, how loud
""")

# slot fields
rep("""        pos: V3,
        min_d: f32,
    }

    impl ShotSlot {
        const FREE: ShotSlot = ShotSlot { state: 0, master: 0, buf: 0, b3: 0, at: 0.0, freq: 0, vol: 0.0, pos: [0.0; 3],
                                          min_d: 5.0 };
    }""", """        pos: V3,
        min_d: f32,
        /// a screech: its car, the game's voice it copies, its delay, when it stops (0 = still following)
        follow: bool,
        car: u32,
        voice: u32,
        delay: f32,
        stop_at: f64,
    }

    impl ShotSlot {
        const FREE: ShotSlot = ShotSlot { state: 0, master: 0, buf: 0, b3: 0, at: 0.0, freq: 0, vol: 0.0, pos: [0.0; 3],
                                          min_d: 5.0, follow: false, car: 0, voice: 0, delay: 0.0, stop_at: 0.0 };
    }""")
rep("    fn schedule(ds: u32, voice: u32, car: u32, master: u32, now: f64, l: V3, scene: &Scene, strength: f32) {",
    "    fn schedule(ds: u32, voice: u32, car: u32, master: u32, now: f64, l: V3, scene: &Scene, strength: f32,\n"
    "                follow: bool) {")
rep("""                *x = ShotSlot { state: 1, master, buf: 0, b3: 0, at: now + sh.delay as f64, freq, vol: sh.vol, pos: sh.pos,
                                min_d: (min_d * sh.min_k).clamp(0.05, 500.0) };""",
    """                *x = ShotSlot { state: 1, master, buf: 0, b3: 0, at: now + sh.delay as f64, freq, vol: sh.vol, pos: sh.pos,
                                min_d: (min_d * sh.min_k).clamp(0.05, 500.0), follow, car, voice, delay: sh.delay,
                                stop_at: 0.0 };""")
rep("                        schedule(ds, voice, car, m, now, l, scene, strength);",
    "                        schedule(ds, voice, car, m, now, l, scene, strength, table == WHS_TABLE);")
rep("""        for x in one().shots.iter_mut() {
            match x.state {
                1 if now >= x.at => {""", """        for x in one().shots.iter_mut() {
            if x.state != 0 && x.follow {
                // the game still plays this car's screech while [car+0x7ff4] holds that voice (0x00439bce)
                let same = ok(x.car) && ru(x.car + CAR_SCREECH) == x.voice;
                let (stop_at, stop) = screech_follow(x.stop_at, same, now, x.delay);
                x.stop_at = stop_at;
                if stop {
                    free_shot(x);
                    continue;
                }
            }
            match x.state {
                1 if now >= x.at => {""")
rep("    const SHOTS: usize = 48;", "    const CAR_SCREECH: u32 = 0x7ff4; // the car's playing screech voice (0 = none)\n    const SHOTS: usize = 48;")

# unit test
rep("""        let [loud, _] = shots(&scene, s, l, -800.0, 4.0);""", """        let [loud, _] = shots(&scene, s, l, -800.0, 4.0);""")
s = s.rstrip("\n")
assert s.endswith("}")
s = s[:-1].rstrip("\n") + """

    #[test]
    fn screech_echo_stops_its_delay_after_the_screech() {
        // still screeching: keeps playing, no stop time
        assert_eq!(screech_follow(0.0, true, 5.0, 0.12), (0.0, false));
        // grip at t = 5.0: the echo (0.12 s late) still plays the last 0.12 s, then stops
        let (at, now) = screech_follow(0.0, false, 5.0, 0.12);
        assert!((at - 5.12).abs() < 1e-9 && !now);
        assert_eq!(screech_follow(at, false, 5.1, 0.12), (at, false));
        assert_eq!(screech_follow(at, false, 5.12, 0.12), (at, true));
        // the car screeches again later with a new voice: this echo's stop time stays
        assert_eq!(screech_follow(at, true, 5.05, 0.12), (at, false));
    }
}
"""
open(p, "wb").write(s.replace("\n", nl).encode("utf-8"))
print("echo.rs: screech echoes follow their source")
