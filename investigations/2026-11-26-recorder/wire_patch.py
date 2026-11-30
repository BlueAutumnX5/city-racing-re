r"""wire_patch.py - wire the debug recorder into crdrive (2026-11-26): cr_drive (the player's step = the heartbeat),
cr_key (F9 = MARK), DllMain (process detach = the clean EXIT), the racer / traffic doors (decision flags: td_flags,
shared with the drive log), the police door (POL events). Every replacement must match exactly once."""
import shutil

SRC = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src"
BK = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-26-recorder"
X86 = '#[cfg(all(not(test), target_arch = "x86"))]'

LIB = [
    ("""    let player = car == ru(PLAYER);
    put_back_check(car);""",
     f"""    let player = car == ru(PLAYER);
    {X86}
    if player {{
        recorder::glue::tick(); // the debug recorder's heartbeat (off: one settings read)
    }}
    put_back_check(car);"""),
    ("""    if ru(RUNNING) == 0 || lparam & 0x4000_0000 != 0 {
        return;
    }
    match vk {""",
     f"""    {X86}
    if vk == VK_F9 && lparam & 0x4000_0000 == 0 {{
        recorder::glue::mark(); // the debug recorder: the player marks this moment (also while paused)
    }}
    if ru(RUNNING) == 0 || lparam & 0x4000_0000 != 0 {{
        return;
    }}
    match vk {{"""),
    ("const VK_H: u32 = 0x48;\n", "const VK_H: u32 = 0x48;\nconst VK_F9: u32 = 0x78; // the debug recorder's MARK\n"),
    ("""fn td_write(car: u32, mem: &traffic::Mem, racer: bool) {
    let i = match traffic_slot_find(car) {
        Some(i) => i,
        None => return,
    };
    if i >= TR_SLOTS {
        return;
    }
    let e = TD_TABLE + 32 * i as u32;
    let mut flags = (mem.why as u32) << 8;""",
     """/// a racer's / traffic car's decision as flags (the drive log, the debug recorder's AI lines): 1 dodge, 2 brace,
/// 4 around, 8 hold, 16 escape, 32 racer, why << 8
fn td_flags(mem: &traffic::Mem, racer: bool) -> u32 {
    let mut flags = (mem.why as u32) << 8;"""),
    ("""    if racer {
        flags |= 32;
    }
    let ms = ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32;""",
     """    if racer {
        flags |= 32;
    }
    flags
}

fn td_write(car: u32, mem: &traffic::Mem, racer: bool) {
    let i = match traffic_slot_find(car) {
        Some(i) => i,
        None => return,
    };
    if i >= TR_SLOTS {
        return;
    }
    let e = TD_TABLE + 32 * i as u32;
    let flags = td_flags(mem, racer);
    let ms = ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32;"""),
    ("    td_write(car, &mem, true);\n",
     f"    td_write(car, &mem, true);\n    {X86}\n    recorder::glue::ai(car, true, td_flags(&mem, true));\n"),
    ("    td_write(car, &mem, false);\n",
     f"    td_write(car, &mem, false);\n    {X86}\n    recorder::glue::ai(car, false, td_flags(&mem, false));\n"),
    ("""pub extern "system" fn _DllMainCRTStartup(_module: *mut u8, _reason: u32, _reserved: *mut u8) -> i32 {
    1
}""",
     """pub extern "system" fn _DllMainCRTStartup(_module: *mut u8, reason: u32, _reserved: *mut u8) -> i32 {
    if reason == 0 {
        // DLL_PROCESS_DETACH: the game quit cleanly (a crash never gets here) - the debug recorder's EXIT line
        recorder::glue::exit();
    }
    1
}"""),
]

POL = [
    ("""        let mut g = Game;
        let pol = p();
        match op {""",
     """        let mut g = Game;
        let pol = p();
        let r = match op {"""),
    ("""            5 => {
                pol.new_race(&mut g);
                0
            }
            _ => 0,
        }
    }
""",
     """            5 => {
                pol.new_race(&mut g);
                0
            }
            _ => 0,
        };
        events(&g, pol);
        r
    }

    /// what happened in this door call -> the debug recorder's POL lines (the queue is always emptied)
    fn events(g: &Game, pol: &mut Police) {
        use crate::recorder::{glue, role_name};
        if glue::live() {
            // a car's role is read only while it is still one of the game's cars (a freed one is never touched)
            let who = |c: u32| if g.alive(c) { role_name(ru(c + 0xc8c)) } else { "gone" };
            for e in pol.ev[..pol.nev].iter().copied() {
                match e {
                    PEv::None => {}
                    PEv::Blame { car, kind, heat } => glue::ev("POL", format_args!(
                        "blame {car:08x} {} for {} heat {heat:.2}", who(car),
                        if kind == BLAME_PED { "a pedestrian" } else { "ramming a cop" })),
                    PEv::Chase { cop, car, dist } => glue::ev("POL", format_args!(
                        "chase cop {cop:08x} -> {car:08x} {} at {dist:.0} m", who(car))),
                    PEv::End { cop, car, why } => glue::ev("POL", format_args!(
                        "end cop {cop:08x} on {car:08x}: {}", WHY_NAMES[(why as usize).min(WHY_NAMES.len() - 1)])),
                    PEv::Forgive { car, why } => glue::ev("POL", format_args!(
                        "forgive {car:08x}: {}", WHY_NAMES[(why as usize).min(WHY_NAMES.len() - 1)])),
                    PEv::Caught { car } => glue::ev("POL", format_args!("caught {car:08x} {} (out of the race)", who(car))),
                    PEv::Ghost { cop, state } => glue::ev("POL", format_args!(
                        "ghost cop {cop:08x} (state {state}, {}): its remembered chase cleared", who(cop))),
                    PEv::StrayYou { cop } => glue::ev("POL", format_args!(
                        "you-off: cop {cop:08x} was about to chase you -> patrol")),
                }
            }
        }
        pol.nev = 0;
    }
"""),
]

for name, reps in (("lib.rs", LIB), ("police.rs", POL)):
    p = SRC + "\\" + name
    s = open(p, encoding="utf-8").read()
    for old, new in reps:
        n = s.count(old)
        assert n == 1, f"{name}: {n} matches for:\n{old}"
        s = s.replace(old, new)
    shutil.copy2(p, BK + "\\" + name.replace(".rs", "_before_wire.rs"))
    open(p, "w", encoding="utf-8").write(s)
    print(name, "wired:", len(reps))
