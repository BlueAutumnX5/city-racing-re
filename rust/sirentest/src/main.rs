//! sirentest - racemod `sirens` (each police car its own siren, following it; audio Stage 3, 2026-11-28) on the REAL
//! 32-bit crdrive.dll and REAL DirectSound. The game is faked in memory: the settings, the audio manager with a real
//! DirectSound device, the camera, the car list with police cars. The sirens play ~1 km from DirectSound's listener
//! (at its origin) at about -50 dB in all: inaudible. Checks what DirectSound itself holds (cr_siren_debug reads it).
//!     sirentest [crdrive.dll]      exit 0 = all checks passed
use std::ffi::c_void;
use std::ptr::null_mut;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(a: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
    fn Sleep(ms: u32);
}
#[link(name = "user32")]
extern "system" {
    fn GetDesktopWindow() -> *mut c_void;
}

const SOUND_ON: usize = 0x012D_041C;
const FRAME_DT: usize = 0x012D_04A8;
const VOL_A: usize = 0x012D_048C;
const VOL_B: usize = 0x012D_0484;
const CAMERA: usize = 0x0261_0010;
const AUDIO: usize = 0x026B_70B8;
const CARMGR: usize = 0x0264_9368; // list +0x28, count +0x128
const CL_LIST: usize = 0x0271_1000 + 0x15_3000;
const SETTINGS: usize = 0x0270_6300;
const RATE: f32 = 22050.0;

#[used]
static mut ARENA: [u8; 0x0260_0000] = [0; 0x0260_0000];

fn reserve(addr: usize, size: usize) {
    let lo = std::ptr::addr_of!(ARENA) as usize;
    if addr >= lo && addr + size <= lo + 0x0260_0000 {
        return;
    }
    // outside the arena: Windows reserves on 64 KB boundaries
    let base = addr & !0xFFFF;
    let span = ((addr + size - base) + 0xFFFF) & !0xFFFF;
    assert_eq!(alloc(base, span), base, "cannot reserve 0x{addr:08x} (arena 0x{lo:08x}..0x{:08x})", lo + 0x0260_0000);
}
fn alloc(at: usize, size: usize) -> usize {
    let p = unsafe { VirtualAlloc(at as *mut c_void, size, 0x3000, 0x04) } as usize;
    assert!(p != 0, "VirtualAlloc {at:#x} {size:#x}");
    p
}
fn poke<T: Copy>(addr: usize, v: T) {
    unsafe { (addr as *mut T).write_unaligned(v) }
}
fn poke3(addr: usize, v: [f32; 3]) {
    for (k, x) in v.iter().enumerate() {
        poke(addr + 4 * k, *x);
    }
}
unsafe fn slot(o: *mut c_void, n: usize) -> usize {
    *(*(o as *const *const usize)).add(n)
}
macro_rules! com {
    ($o:expr, $n:expr, fn($($t:ty),*) $(, $a:expr)*) => {{
        let f: extern "system" fn(*mut c_void $(, $t)*) -> i32 = std::mem::transmute(slot($o, $n));
        f($o $(, $a)*)
    }};
}

type Ask = extern "C" fn(u32) -> u32;
type Frame = extern "C" fn(u32);
type Pause = extern "C" fn();
type Debug = extern "C" fn(u32, *mut f32);

fn main() {
    let dll = std::env::args().nth(1).unwrap_or_else(|| {
        r"D:\Projects Overflow\City Racing Work\rust\crdrive\target\i686-pc-windows-msvc\release\crdrive.dll".into()
    });
    reserve(0x012D_0000, 0x1000);
    reserve(0x0270_6000, 0x1000);
    reserve(CL_LIST & !0xFFF, 0x1000);
    reserve(CARMGR & !0xFFF, 0x1000);
    let dt = 1.0f32 / 60.0;
    poke(FRAME_DT, dt);
    poke(SOUND_ON, 1u32);
    poke(VOL_A, 100u32);
    poke(VOL_B, 100u32); // -> the game's horn volume rule gives 0 mB, less DirectMusic's 400
    poke(SETTINGS, *b"CRDV");
    poke(SETTINGS + 4, 1.0f32);
    poke(SETTINGS + 32, 0u32); // echoes off: this checks the sirens alone (their frame runs either way)
    poke(SETTINGS + 80, 1u32); // sirens on
    poke(CL_LIST, 0u32); // no carlimit: the manager's own list
    let h = unsafe { LoadLibraryA(format!("{dll}\0").as_ptr()) };
    assert!(!h.is_null(), "load {dll}");
    let get = |n: &str| unsafe { GetProcAddress(h, format!("{n}\0").as_ptr()) } as usize;
    assert!(get("cr_siren") != 0 && get("cr_siren_debug") != 0, "this crdrive.dll has no sirens");
    let ask: Ask = unsafe { std::mem::transmute(get("cr_siren")) };
    let frame: Frame = unsafe { std::mem::transmute(get("cr_echo_frame")) };
    let pause: Pause = unsafe { std::mem::transmute(get("cr_echo_pause")) };
    let debug: Debug = unsafe { std::mem::transmute(get("cr_siren_debug")) };
    let mut ok = 0;
    let mut check = |label: &str, good: bool| {
        println!("  {}  {label}", if good { "OK" } else { "FAIL" });
        ok += good as u32;
        if !good {
            std::process::exit(2);
        }
    };
    let dbg = |car: usize| -> Option<[f32; 13]> {
        for i in 0..20 {
            let mut o = [0.0f32; 13];
            debug(i, o.as_mut_ptr());
            if o[0] as usize == car {
                return Some(o);
            }
        }
        None
    };
    unsafe {
        let ds_dll = LoadLibraryA(b"dsound.dll\0".as_ptr());
        let create: extern "system" fn(*const c_void, *mut *mut c_void, *mut c_void) -> i32 =
            std::mem::transmute(GetProcAddress(ds_dll, b"DirectSoundCreate8\0".as_ptr()));
        let mut ds = null_mut();
        assert!(create(std::ptr::null(), &mut ds, null_mut()) >= 0);
        assert!(com!(ds, 6, fn(*mut c_void, u32), GetDesktopWindow(), 2) >= 0);
        poke(AUDIO, ds as u32);
        // far from DirectSound's listener (its origin): x ~ 1000. The game's camera (our distances) at x 1000
        let cam = alloc(0, 0x1000);
        poke(CAMERA, cam as u32);
        poke3(cam + 0x70, [1000.0, 1.0, 0.0]);
        let cop = |pos: [f32; 3], vel: [f32; 3]| -> usize {
            let c = alloc(0, 0x10000);
            poke(c + 0xc8c, 2u32);
            poke3(c + 0xa18, pos);
            poke3(c + 0xc20, vel);
            c
        };
        let a = cop([1040.0, 1.0, 0.0], [0.0, 0.0, 20.0]); // 40 m
        let b = cop([1000.0, 1.0, 200.0], [0.0, 0.0, 0.0]); // 200 m
        let c = cop([1000.0, 1.0, 320.0], [0.0, 0.0, 0.0]); // 320 m: beyond the 300 m range
        let set_list = |cars: &[usize]| {
            for (i, &x) in cars.iter().enumerate() {
                poke(CARMGR + 0x28 + 4 * i, x as u32);
            }
            poke(CARMGR + 0x128, cars.len() as u32);
        };
        set_list(&[a, b, c]);
        // the game's frames: the chase brains ask, then the frame door; real time so DirectSound plays
        // the game's frame clock = the real time since the last frame (Sleep(16) really sleeps ~16-31 ms)
        let last = std::cell::Cell::new(std::time::Instant::now());
        let run = |frames: usize, asking: &[usize]| {
            for _ in 0..frames {
                let now = std::time::Instant::now();
                poke(FRAME_DT, (now - last.get()).as_secs_f32().clamp(0.001, 0.25));
                last.set(now);
                for &x in asking {
                    assert_eq!(ask(x as u32), 0, "cr_siren must answer 0 (no horn handle)");
                }
                frame(AUDIO as u32);
                Sleep(16);
            }
        };
        run(30, &[a, b, c]); // 0.5 s
        let (da, db) = (dbg(a).expect("car a has no slot"), dbg(b).expect("car b has no slot"));
        check(&format!("two chasing cops = two own sirens playing (status {} {}), masters made {}", da[4], db[4], da[12]),
              da[4] as u32 & 1 == 1 && db[4] as u32 & 1 == 1 && da[12] == 1.0);
        let pitch_ok = |f: f32| (RATE * 0.65 - 1.0..=RATE * 1.155 + 1.0).contains(&f);
        check(&format!("pitch = the game's rule (rate x 0.65..1.155): DirectSound holds {} / {} Hz (chosen {} / {})",
                       da[5], db[5], da[3], db[3]), pitch_ok(da[5]) && pitch_ok(db[5]) && da[5] == da[3] && db[5] == db[3]);
        check(&format!("3D position = the car: ({:.1}, {:.1}, {:.1}) and ({:.1}, {:.1}, {:.1}); min {} m, max {} m",
                       da[7], da[8], da[9], db[7], db[8], db[9], da[10], da[11]),
              (da[7] - 1040.0).abs() < 0.01 && (db[9] - 200.0).abs() < 0.01 && da[10] == 5.0 && da[11] == 300.0);
        check(&format!("volume = the game's horn rule (0 mB here) - 400 (DirectMusic path), faded in: {} / {} mB",
                       da[6], db[6]), da[6] == -400.0 && db[6] == -400.0);
        let dc = dbg(c);
        check(&format!("a cop beyond 300 m: kept but silent (slot {}, clip {:?})", dc.is_some(), dc.map(|d| d[1])),
              dc.map_or(false, |d| d[1] == -1.0 && d[2] == 0.0));
        // a's car drives on: the siren follows (the game set the position once)
        poke3(a + 0xa18, [1040.0, 1.0, 30.0]);
        run(1, &[a, b, c]);
        let da = dbg(a).unwrap();
        check(&format!("the cop moved 30 m: the siren follows ({:.1}, {:.1}, {:.1})", da[7], da[8], da[9]),
              (da[9] - 30.0).abs() < 0.01);
        // the clip ends -> the other clip at a new pitch (each clip 4.36 s at x0.65..1.155 = 3.8..6.7 s)
        let first = dbg(a).unwrap()[1];
        let mut flipped = None;
        for _ in 0..(8 * 60) {
            run(1, &[a, b, c]);
            let d = dbg(a).unwrap();
            if d[1] >= 0.0 && d[1] != first {
                flipped = Some(d);
                break;
            }
        }
        check(&format!("the clip ended: the other one plays (clip {first} -> {:?}, at {:?} Hz, status {:?})",
                       flipped.map(|d| d[1]), flipped.map(|d| d[5]), flipped.map(|d| d[4])),
              flipped.map_or(false, |d| d[4] as u32 & 1 == 1 && pitch_ok(d[5])));
        // the chase ends for a: held 0.5 s (real time), then a 0.6 s fade (game time = real time here), then free
        let t0 = std::time::Instant::now();
        let until = |secs: f32, asking: &[usize]| {
            while t0.elapsed().as_secs_f32() < secs {
                run(1, asking);
            }
        };
        until(0.30, &[b, c]);
        let da = dbg(a).unwrap();
        check(&format!("a stops asking: still full for the hold, 0.3 s on ({} mB)", da[6]), da[6] == -400.0);
        until(0.85, &[b, c]);
        let da = dbg(a);
        check(&format!("then fading, 0.85 s on: {:?} mB", da.map(|d| d[6])),
              da.map_or(false, |d| d[6] < -400.0 && d[6] > -10000.0));
        until(1.60, &[b, c]);
        check("then, 1.6 s on, the slot is free (silent)", dbg(a).is_none());
        // b is removed from the game (wrecked / despawned): silent at once, its slot free
        set_list(&[a, c]);
        run(1, &[b, c]);
        check("a cop removed from the car list: silenced at once, slot free", dbg(b).is_none());
        // the game pauses its sounds; the switch off
        set_list(&[a, b, c]);
        run(10, &[a, b]);
        check("asking again: playing", dbg(a).map_or(false, |d| d[4] as u32 & 1 == 1));
        pause();
        check("the game's pause: every siren stopped", dbg(a).is_none() && dbg(b).is_none());
        poke(SETTINGS + 80, 0u32);
        run(10, &[a, b]);
        check("the extra switched off (SETTINGS +80 = 0): nothing plays", dbg(a).is_none() && dbg(b).is_none());
    }
    println!("{ok} checks passed");
}
