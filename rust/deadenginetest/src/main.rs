//! deadenginetest - player 2026-11-08: "a traffic car (or maybe a racer) that got blown engine from overrev ... the
//! engine still revving to redline. But the car is totaled. Engine should be totaled too". Replayed on the REAL
//! 32-bit DLL: an AI Cosmo pulls in 2nd, is shoved +45 km/h from behind (a money shift = blown), then the dead car
//! rolls on. Its revs must wind to a stop, its drive stay 0, and cr_sound must fade its volume to silence through
//! the sound door's cap (racemod DT_HUD + 0x14). A healthy car must keep full volume.
//!     deadenginetest [crdrive.dll]      exit 0 = all checks passed
use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(a: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}

const PLAYER: usize = 0x012D_0C88;
const FRAME_DT: usize = 0x012D_04A8;
const SETTINGS: usize = 0x0270_6300;
const SOUND_CAP: usize = 0x0270_6444;
const C_PATH: usize = 0x8c8;
const C_ROLE: usize = 0xc8c;
const C_V: usize = 0x7f70;
const C_ACCEL: usize = 0x7f78;
const C_ACCEL_BASE: usize = 0x7f7c;
const C_F: usize = 0x7f80;
const C_FMAX: usize = 0x7f84;
const C_FBASE: usize = 0x7f88;
const C_THROTTLE: usize = 0x7f8c;
const C_REAR_DRIVEN: usize = 0x7fb4;
const C_ENGINE_DMG: usize = 0x7fd8;

#[used]
static mut ARENA: [u8; 0x0240_0000] = [0; 0x0240_0000];

fn reserve(addr: usize, size: usize) {
    let lo = std::ptr::addr_of!(ARENA) as usize;
    if addr >= lo && addr + size <= lo + 0x0240_0000 {
        return;
    }
    assert_eq!(alloc(addr, size), addr, "cannot reserve 0x{addr:08x} (arena at 0x{lo:08x})");
}
fn alloc(at: usize, size: usize) -> usize {
    let p = unsafe { VirtualAlloc(at as *mut c_void, size, 0x3000, 0x04) } as usize;
    assert!(p != 0, "VirtualAlloc {at:#x} {size:#x}");
    p
}
fn poke<T: Copy>(addr: usize, v: T) {
    unsafe { (addr as *mut T).write_unaligned(v) }
}
fn peek<T: Copy>(addr: usize) -> T {
    unsafe { (addr as *const T).read_unaligned() }
}

type CarInit = unsafe extern "C" fn(u32, *const u8);
type Drive = unsafe extern "C" fn(u32, *mut f32) -> i32;
type Debug = unsafe extern "C" fn(u32, *mut f32);
type Sound = extern "C" fn(u32, f32) -> f32;

fn car(path: &str, role: u32) -> usize {
    let c = alloc(0, 0x10000);
    poke(c + C_FBASE, 2300.0f32);
    poke(c + C_FMAX, 2300.0f32);
    poke(c + C_ACCEL, 1.0f32);
    poke(c + C_ACCEL_BASE, 1.0f32);
    poke(c + C_REAR_DRIVEN, 1u32);
    poke(c + C_ROLE, role);
    for (k, b) in path.bytes().chain(std::iter::once(0)).enumerate() {
        poke(c + C_PATH + k, b);
    }
    c
}

/// the game's engine volume for this frame (0x00434d64.. after the door): 70 + 30 x min(load, cap) when the door
/// changed the load, else the stock 70 + 30 x load
fn volume(ret: f32, game_load: f32) -> f32 {
    if ret.to_bits() == game_load.to_bits() {
        70.0 + 30.0 * game_load
    } else {
        70.0 + 30.0 * ret.min(peek::<f32>(SOUND_CAP))
    }
}

fn main() {
    let dll = std::env::args().nth(1).unwrap_or_else(|| {
        r"D:\Projects Overflow\City Racing Work\rust\crdrive\target\i686-pc-windows-msvc\release\crdrive.dll".into()
    });
    reserve(0x012D_0000, 0x1000);
    reserve(0x0059_0000, 0x1000);
    reserve(0x0270_6000, 0x1000);
    let dt = 1.0f32 / 60.0;
    poke(FRAME_DT, dt);
    poke(SETTINGS, *b"CRDV");
    poke(SETTINGS + 4, 1.0f32); // power
    poke(SETTINGS + 8, 1u32); // AI gearboxes on
    poke(SOUND_CAP, 1.0f32); // as racemod ships it
    let h = unsafe { LoadLibraryA(format!("{dll}\0").as_ptr()) };
    assert!(!h.is_null(), "load {dll}");
    let get = |n: &str| unsafe { GetProcAddress(h, format!("{n}\0").as_ptr()) } as usize;
    let init: CarInit = unsafe { std::mem::transmute(get("cr_car_init")) };
    let drive: Drive = unsafe { std::mem::transmute(get("cr_drive")) };
    let debug: Debug = unsafe { std::mem::transmute(get("cr_debug")) };
    let sound: Sound = unsafe { std::mem::transmute(get("cr_sound")) };
    let mut ok = 0;
    let mut check = |label: &str, good: bool| {
        println!("  {}  {label}", if good { "OK" } else { "FAIL" });
        ok += good as u32;
        if !good {
            std::process::exit(2);
        }
    };
    let st = |c: usize| {
        let mut o = [0.0f32; 6];
        unsafe { debug(c as u32, o.as_mut_ptr()) };
        o
    };
    poke(PLAYER, 0u32);
    // an AI Cosmo (racer) that will blow, and a second one that stays healthy
    let a = car("Data/Vehicles/04/Main.obj", 1);
    let b = car("Data/Vehicles/04/Main.obj", 1);
    unsafe { init(a as u32, (a + C_PATH) as *const u8) };
    unsafe { init(b as u32, (b + C_PATH) as *const u8) };
    let mut out = 0.0f32;
    // floor it from a stop until 2nd gear near the redline
    let mut v = 0.0f32;
    poke(a + C_THROTTLE, 2000.0f32);
    poke(a + C_F, 2300.0f32);
    let mut frames = 0;
    loop {
        poke(a + C_V, v);
        unsafe { drive(a as u32, &mut out) };
        v += 3.6 * out / 600.0 * dt;
        frames += 1;
        let s = st(a);
        if s[0] == 2.0 && s[3] >= 0.88 && s[4] <= 0.0 {
            break;
        }
        assert!(frames < 60 * 30, "never reached 2nd near the redline: {s:?} at {v:.0} km/h");
    }
    let s = st(a);
    println!("  pulling in 2nd at {v:.0} km/h, revs {:.2} of the redline", s[3]);
    // shoved +45 km/h from behind, off the gas
    v += 45.0;
    poke(a + C_THROTTLE, 0.0f32);
    poke(a + C_F, 0.0f32);
    let mut peak = 0.0f32;
    for _ in 0..30 {
        poke(a + C_V, v);
        unsafe { drive(a as u32, &mut out) };
        peak = peak.max(st(a)[3]);
        if peak > 1.1 && peek::<f32>(a + C_ENGINE_DMG) >= 1.0 {
            break;
        }
    }
    check(&format!("shoved: revs forced to {peak:.2} x the redline, engine BLOWN (damage {:.2})",
                   peek::<f32>(a + C_ENGINE_DMG)), peek::<f32>(a + C_ENGINE_DMG) >= 1.0);
    let at_blow = st(a)[3];
    // the dead car rolls on for 3 s: what the game asks every frame (drive, then the sound door with its own load)
    let game_load = 0.6f32;
    let (mut max_force, mut t_quiet, mut first_vol) = (0.0f32, None, None);
    let mut healthy_min = 100.0f32;
    let mut rows = vec![];
    for f in 0..180 {
        poke(a + C_V, v);
        let r = unsafe { drive(a as u32, &mut out) };
        max_force = max_force.max(out.abs() * r as f32);
        v = (v - 8.0 * dt).max(0.0);
        let ret = sound(a as u32, game_load);
        let vol = volume(ret, game_load);
        first_vol.get_or_insert(vol);
        let t = (f + 1) as f32 * dt;
        if t_quiet.is_none() && vol <= 0.01 {
            t_quiet = Some(t);
        }
        if f % 15 == 14 {
            rows.push(format!("t {t:.2} s  revs {:.2}  volume {vol:5.1}", st(a)[3]));
        }
        // the healthy car in the same frame: full volume
        let rb = sound(b as u32, game_load);
        healthy_min = healthy_min.min(volume(rb, game_load));
    }
    for r in &rows {
        println!("    {r}");
    }
    let end = st(a)[3];
    check(&format!("revs at the blow {at_blow:.2} -> {end:.2} after 3 s (they wind to a stop)"), end == 0.0);
    check(&format!("no drive from the dead engine in 3 s (largest force {max_force:.1})"), max_force == 0.0);
    let tq = t_quiet.unwrap_or(99.0);
    check(&format!("the sound: volume {:.0} at the bang, silent after {tq:.2} s", first_vol.unwrap()),
          first_vol.unwrap() >= 70.0 && tq > 0.3 && tq < 2.0);
    check(&format!("the healthy car kept its volume every frame (lowest {healthy_min:.1})"), healthy_min >= 70.0);
    println!("{ok}/5 checks passed");
}
