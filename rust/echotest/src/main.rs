//! echotest - the `echoes` extra's DLL side (player 2026-11-08: "the distant vehicle will sound echo like ... the
//! sound bouncing on them terrains and buildings") on the REAL 32-bit crdrive.dll and REAL DirectSound. The game is
//! faked in memory: the audio manager's engine table with one engineloop voice (a real looping 3D buffer), a car,
//! the camera, one land part with buildings. Everything plays ~600 m from DirectSound's listener at -15 dB (about
//! -57 dB in all: inaudible). Checks what DirectSound itself holds, not only what the DLL computed.
//!     echotest [crdrive.dll]      exit 0 = all checks passed
use std::ffi::c_void;
use std::ptr::null_mut;
use std::time::Instant;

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
const MAP: usize = 0x012D_0CE0;
const PART_N: usize = MAP + 0x10C;
const PART_TABLE: usize = MAP + 0x158;
const CAMERA: usize = 0x0261_0010;
const MGR: usize = 0x026B_70B8;
const TABLE: usize = MGR + 0x4204;
const SETTINGS: usize = 0x0270_6300;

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
fn poke3(addr: usize, v: [f32; 3]) {
    for (k, x) in v.iter().enumerate() {
        poke(addr + 4 * k, *x);
    }
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const IID_DS3DBUFFER: Guid = Guid(0x279AFA86, 0x4981, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
const IID_DSBUFFER8: Guid = Guid(0x6825A449, 0x7524, 0x4D82, [0x92, 0x0F, 0x50, 0xE3, 0x6A, 0xB3, 0xAB, 0x1E]);
#[repr(C)]
struct WaveFormat { tag: u16, ch: u16, rate: u32, bytes_s: u32, align: u16, bits: u16, cb: u16 }
#[repr(C)]
struct BufDesc { size: u32, flags: u32, bytes: u32, res: u32, fmt: *const WaveFormat, alg: [u32; 4] }

unsafe fn slot(o: *mut c_void, n: usize) -> usize {
    *(*(o as *const *const usize)).add(n)
}
macro_rules! com {
    ($o:expr, $n:expr, fn($($t:ty),*) $(, $a:expr)*) => {{
        let f: extern "system" fn(*mut c_void $(, $t)*) -> i32 = std::mem::transmute(slot($o, $n));
        f($o $(, $a)*)
    }};
}

type Frame = extern "C" fn(u32);
type Pause = extern "C" fn();
type Debug = extern "C" fn(u32, *mut f32);

/// a building of the fake land part: an upright box, origin `t`, local min / size
fn building(t: [f32; 3], min: [f32; 3], size: [f32; 3]) -> usize {
    let o = alloc(0, 0x1000);
    poke3(o, [1.0, 0.0, 0.0]);
    poke3(o + 0x10, [0.0, 1.0, 0.0]);
    poke3(o + 0x20, [0.0, 0.0, 1.0]);
    poke3(o + 0x30, t);
    poke(o + 0x9d0, 0x100u32);
    poke(o + 0xa34, 1u32);
    let m = alloc(0, 0x1000);
    poke(o + 0x8a4, m as u32);
    poke3(m + 0x400, min);
    poke3(m + 0x410, size);
    poke(m + 0x25c, (m + 0x400) as u32);
    poke(m + 0x29c, (m + 0x410) as u32);
    o
}

/// one engineloop voice: a real looping 3D buffer marked "DSLP", as racemod's engineloop leaves it
unsafe fn voice(ds: *mut c_void, pos: [f32; 3]) -> (usize, *mut c_void) {
    let rate = 22050u32;
    let fmt = WaveFormat { tag: 1, ch: 1, rate, bytes_s: rate * 2, align: 2, bits: 16, cb: 0 };
    let bytes = rate * 2;
    let desc = BufDesc { size: 36, flags: 0x380B0, bytes, res: 0, fmt: &fmt, alg: [0; 4] };
    let mut b = null_mut();
    assert!(com!(ds, 3, fn(*const BufDesc, *mut *mut c_void, *mut c_void), &desc, &mut b, null_mut()) >= 0);
    let (mut p1, mut n1, mut p2, mut n2) = (null_mut::<i16>(), 0u32, null_mut::<i16>(), 0u32);
    assert!(com!(b, 11, fn(u32, u32, *mut *mut i16, *mut u32, *mut *mut i16, *mut u32, u32), 0, bytes, &mut p1, &mut n1,
                 &mut p2, &mut n2, 0) >= 0);
    for i in 0..(n1 / 2) as usize {
        let ph = (i as f32 * 110.0 / rate as f32).fract(); // a 110 Hz saw: bright, like an engine
        *p1.add(i) = ((ph * 2.0 - 1.0) * 9000.0) as i16;
    }
    com!(b, 19, fn(*mut i16, u32, *mut i16, u32), p1, n1, p2, n2);
    let mut b8 = null_mut();
    com!(b, 0, fn(*const Guid, *mut *mut c_void), &IID_DSBUFFER8, &mut b8);
    let mut b3 = null_mut();
    com!(b, 0, fn(*const Guid, *mut *mut c_void), &IID_DS3DBUFFER, &mut b3);
    com!(b3, 19, fn(f32, f32, f32, u32), pos[0], pos[1], pos[2], 0);
    com!(b8, 15, fn(i32), -1500);
    com!(b8, 12, fn(u32, u32, u32), 0, 0, 1);
    let v = alloc(0, 0x1000);
    poke(v + 0xfc, 0x504C5344u32);
    poke(v + 0x138, b8 as u32);
    poke(v + 0x13c, b3 as u32);
    poke(v + 0x11c, 5.0f32);
    (v, b8)
}

fn main() {
    let dll = std::env::args().nth(1).unwrap_or_else(|| {
        r"D:\Projects Overflow\City Racing Work\rust\crdrive\target\i686-pc-windows-msvc\release\crdrive.dll".into()
    });
    reserve(0x012D_0000, 0x1000);
    reserve(0x0270_6000, 0x1000);
    let dt = 1.0f32 / 144.0;
    poke(FRAME_DT, dt);
    poke(SOUND_ON, 1u32);
    poke(SETTINGS, *b"CRDV");
    poke(SETTINGS + 4, 1.0f32);
    poke(SETTINGS + 32, 1u32); // echoes on
    poke(SETTINGS + 36, 1.0f32); // strength 100 %
    let h = unsafe { LoadLibraryA(format!("{dll}\0").as_ptr()) };
    assert!(!h.is_null(), "load {dll}");
    let get = |n: &str| unsafe { GetProcAddress(h, format!("{n}\0").as_ptr()) } as usize;
    let frame: Frame = unsafe { std::mem::transmute(get("cr_echo_frame")) };
    let pause: Pause = unsafe { std::mem::transmute(get("cr_echo_pause")) };
    let debug: Debug = unsafe { std::mem::transmute(get("cr_echo_debug")) };
    let mut ok = 0;
    let mut check = |label: &str, good: bool| {
        println!("  {}  {label}", if good { "OK" } else { "FAIL" });
        ok += good as u32;
        if !good {
            std::process::exit(2);
        }
    };
    let dbg = |i: u32| {
        let mut o = [0.0f32; 30];
        debug(i, o.as_mut_ptr());
        o
    };
    unsafe {
        let ds_dll = LoadLibraryA(b"dsound.dll\0".as_ptr());
        let create: extern "system" fn(*const c_void, *mut *mut c_void, *mut c_void) -> i32 =
            std::mem::transmute(GetProcAddress(ds_dll, b"DirectSoundCreate8\0".as_ptr()));
        let mut ds = null_mut();
        assert!(create(std::ptr::null(), &mut ds, null_mut()) >= 0);
        assert!(com!(ds, 6, fn(*mut c_void, u32), GetDesktopWindow(), 2) >= 0);
        poke(MGR, ds as u32);
        // the world: x ~ 600 (part 15, 10), a long wall north of the road (z 10..20, x 550..650, 10 m high)
        let (cx, part_x, part_z) = (600.0f32, 15usize, 10usize);
        poke(PART_N, 20u32);
        let part = alloc(0, 0x6000);
        poke(PART_TABLE + 4 * (part_z * 20 + part_x), part as u32);
        poke(part + 0x114, 1u32);
        let wall = building([cx, 0.0, 15.0], [-50.0, 0.0, -5.0], [100.0, 10.0, 10.0]);
        poke(part + 0x324, wall as u32);
        poke(part + 0x5324, 1u32);
        // the camera 10 m east of the car, both 1 m up
        let cam = alloc(0, 0x1000);
        poke(CAMERA, cam as u32);
        poke3(cam + 0x70, [cx + 10.0, 1.0, 0.0]);
        let car = alloc(0, 0x10000);
        poke3(car + 0xa18, [cx, 1.0, 0.0]);
        let (v, main) = voice(ds, [cx, 1.0, 0.0]);
        poke(TABLE, v as u32);
        poke(TABLE + 4, car as u32);
        // the game's frame: it sets the voice's pitch (revving 20 -> 40 kHz over 2 s) and volume, then our door
        let mut t = 0.0f32;
        let freq_at = |t: f32| (20000.0 + 10000.0 * t.min(2.0)) as u32;
        let step = |n: usize, t: &mut f32| {
            for _ in 0..n {
                *t += dt;
                com!(main, 17, fn(u32), freq_at(*t));
                com!(main, 15, fn(i32), -1500);
                frame(MGR as u32);
            }
        };
        step(144, &mut t); // 1 s
        let d = dbg(0);
        check(&format!("the echo voices play (twin / echo / echo status {} {} {}), the wall is found ({} box)",
                       d[22], d[23], d[24], d[19]), d[0] == 1.0 && d[22] == 5.0 && d[23] == 5.0 && d[19] == 1.0);
        let delay = ((500.0f32).sqrt() - 10.0) / 343.0;
        check(&format!("echo 1: {:.1} ms late (the mirror maths: {:.1}), from ({:.1}, {:.1}, {:.1}) = the car's image in \
                        the wall", d[8] * 1000.0, delay * 1000.0, d[5], d[6], d[7]),
              (d[8] - delay).abs() < 1e-4 && (d[5] - cx).abs() < 0.01 && (d[7] - 20.0).abs() < 0.01);
        let then = freq_at(t - delay) as f32;
        check(&format!("echo 1 plays the pitch of back then: DirectSound holds {} Hz, the voice had {then} Hz {:.0} ms \
                        ago (now {})", d[25], delay * 1000.0, freq_at(t)), (d[25] - then).abs() < 80.0);
        check(&format!("echo 1 volume in DirectSound {} mB = the voice's -1500 + the wall's -100, 3D min distance {} (the \
                        voice's 5 m x 100 %)", d[26], d[29]), (d[26] + 1600.0).abs() <= 2.0 && d[29] == 5.0);
        check(&format!("nothing in the way: the voice keeps the game's volume ({}), the dull twin is silent ({})", d[28],
                       d[27]), d[28] == -1500.0 && d[27] == -10000.0);
        // a kiosk between the car and the camera: muffled
        let kiosk = building([cx + 5.0, 0.0, 0.0], [-1.0, 0.0, -1.0], [2.0, 4.0, 2.0]);
        poke(part + 0x328, kiosk as u32);
        poke(part + 0x5324, 2u32);
        poke3(cam + 0x70, [cx + 10.0, 1.0, 0.01]); // a nudge so the walls are read again
        step(72, &mut t);
        poke3(cam + 0x70, [cx + 10.0, 1.0, 0.0]);
        step(72, &mut t);
        let d = dbg(0);
        check(&format!("a building in the way: occlusion {:.2}, the voice down to {} mB (game -1500 - 1800), the dull \
                        twin up to {} (-1500 - 300)", d[1], d[28], d[27]),
              d[1] > 0.98 && (d[28] + 3300.0).abs() < 30.0 && (d[27] + 1800.0).abs() < 30.0);
        // the kiosk gone: the voice gets the game's volume back
        poke(part + 0x5324, 1u32);
        poke3(cam + 0x70, [cx + 10.0, 1.0, 0.01]);
        step(144, &mut t);
        let d = dbg(0);
        check(&format!("way clear again: voice {} mB, twin {} (occlusion {:.3})", d[28], d[27], d[1]),
              d[28] == -1500.0 && d[27] < -6000.0);
        // the game pauses its sounds
        pause();
        let d = dbg(0);
        check(&format!("pause: echo voices stopped (status {} {} {}), the voice itself untouched", d[22], d[23], d[24]),
              d[22] == 0.0 && d[23] == 0.0 && d[24] == 0.0);
        step(2, &mut t);
        let d = dbg(0);
        check(&format!("the next frame: playing again ({} {} {})", d[22], d[23], d[24]), d[22] == 5.0 && d[23] == 5.0);
        // the slider at 0 %
        poke(SETTINGS + 36, 0.0f32);
        step(20, &mut t);
        let d = dbg(0);
        check(&format!("strength 0 %: echo volume {} (silent)", d[26]), d[26] == -10000.0);
        poke(SETTINGS + 36, 4.0f32);
        step(20, &mut t);
        let d = dbg(0);
        check(&format!("strength 400 %: the echo's 3D min distance {} m (x4 = +12 dB as heard), volume still {} (the \
                        wall's loss only)", d[29], d[26]), d[29] == 20.0 && (d[26] + 1600.0).abs() <= 2.0);
        poke(SETTINGS + 36, 9.0f32);
        step(4, &mut t);
        check(&format!("a slider value past 400 % is held at 400 % ({} m)", dbg(0)[29]), dbg(0)[29] == 20.0);
        poke(SETTINGS + 36, 1.0f32);
        // the car leaves (the game releases its voice)
        poke(TABLE + 4, 0u32);
        step(2, &mut t);
        let d = dbg(0);
        check(&format!("the voice released: echo voices stopped ({} {} {})", d[22], d[23], d[24]),
              d[22] == 0.0 && d[23] == 0.0 && d[24] == 0.0);
        poke(TABLE + 4, car as u32);
        step(4, &mut t);
        check("back with a car: playing", dbg(0)[22] == 5.0);
        // echoes off in the settings: everything stops
        poke(SETTINGS + 32, 0u32);
        step(2, &mut t);
        let d = dbg(0);
        check(&format!("echoes switched off: stopped ({} {} {}), the voice's volume is the game's ({})", d[22], d[23],
                       d[24], d[28]), d[22] == 0.0 && d[23] == 0.0 && d[28] == -1500.0);
        poke(SETTINGS + 32, 1u32);
        // ---- a crash and a tyre screech: the game's REAL sounds (MP3 in WAV, from SD.pak), decoded by the DLL
        let k32 = LoadLibraryA(b"kernel32.dll\0".as_ptr());
        poke(0x0056_805C, GetProcAddress(k32, b"LoadLibraryA\0".as_ptr()) as u32);
        poke(0x0056_8060, GetProcAddress(k32, b"GetProcAddress\0".as_ptr()) as u32);
        let probe: extern "system" fn(*mut f32) -> u32 = std::mem::transmute(get("cr_echo_probe"));
        let mut pb = vec![0.0f32; 80 * 30 + 16];
        let tail = |pb: &mut Vec<f32>| {
            probe(pb.as_mut_ptr());
            pb[80 * 30..80 * 30 + 13].to_vec()
        };
        let sp = std::env::var("ECHOTEST_WAVS").unwrap_or_else(|_| {
            r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad".into()
        });
        let oneshot = |file: &str, table: usize| -> usize {
            let wav = std::fs::read(format!("{sp}\\{file}")).expect(file);
            let mem = alloc(0, wav.len() + 16);
            std::ptr::copy_nonoverlapping(wav.as_ptr(), mem as *mut u8, wav.len());
            let file_rec = alloc(0, 0x100);
            poke(file_rec, mem as u32);
            poke(file_rec + 4, wav.len() as u32);
            let (_, path) = voice(ds, [cx, 1.0, 0.0]); // stands in for the DirectMusic audiopath buffer
            com!(path, 15, fn(i32), -800);
            com!(path, 17, fn(u32), 26000);
            com!(path, 18, fn());
            let v = alloc(0, 0x1000);
            poke(v + 0x124, file_rec as u32);
            poke(v + 0x138, path as u32);
            poke(v + 0x114, 22050u32);
            poke(v + 0x11c, 5.0f32);
            poke(MGR + table, v as u32);
            poke(MGR + table + 4, car as u32);
            v
        };
        oneshot("imp01.wav", 0x409c);
        poke(MGR + 0x4488, 0u32);
        step(1, &mut t);
        poke(MGR + 0x4488, 1u32); // the game played crash voice 0
        step(1, &mut t);
        let a = tail(&mut pb);
        check(&format!("a crash noticed ({} played), its echoes queued ({}), the MP3 decoded: {} bytes of PCM, loudest \
                        sample {}", a[0], a[1], a[5], a[6]), a[0] == 1.0 && a[1] >= 1.0 && a[3] == 1.0 && a[5] > 4000.0
                        && a[6] > 1000.0);
        let mut frames = 1;
        while tail(&mut pb)[2] < 1.0 && frames < 100 {
            step(1, &mut t);
            frames += 1;
        }
        let a = tail(&mut pb);
        let delay = ((500.0f32).sqrt() - 10.0) / 343.0;
        let late = (frames - 1) as f32 * dt; // frame 1 is the crash's own
        check(&format!("its echo started {:.1} ms after the crash (the wall: {:.1} ms)", late * 1000.0, delay * 1000.0),
              late >= delay && late <= delay + 2.5 * dt);
        check(&format!("the echo: {} Hz (the crash's own pitch x1.18 kept), {} mB (the crash -800, DirectMusic's -400, \
                        the wall's -100), from ({}, {}, {}), min distance {} m", a[7], a[8], a[9], a[10], a[11], a[12]),
              a[7] == 26000.0 && (a[8] + 1300.0).abs() < 1.0 && (a[9] - cx).abs() < 0.01 && (a[11] - 20.0).abs() < 0.01
              && a[12] == 5.0);
        Sleep(1000); // DirectSound plays in real time (these frames ran at once); the crash is 0.84 s
        step(1, &mut t);
        let a = tail(&mut pb);
        check(&format!("1 s later (real time) the crash echo ({:.2} s, {} bytes as decoded) is done and let go (waiting                         {}, playing {})", a[5] / 44100.0, a[5], a[1], a[2]), a[1] == 0.0 && a[2] == 0.0);
        oneshot("whs04.wav", 0x413c);
        poke(MGR + 0x448c, 0u32);
        step(1, &mut t);
        poke(MGR + 0x448c, 1u32);
        step(12, &mut t);
        let a = tail(&mut pb);
        check(&format!("a tyre screech: noticed ({} played in all), its MP3 decoded ({} screech copy), echo playing ({})",
                       a[0], a[4], a[2]), a[0] == 2.0 && a[4] == 1.0 && a[2] >= 1.0);
        pause();
        let a = tail(&mut pb);
        check(&format!("pause: the one-shot echoes stop too (waiting {}, playing {})", a[1], a[2]), a[1] == 0.0 && a[2] == 0.0);
        // the cost: 10 voices (one row), 200 buildings round the camera
        for k in 0..199usize {
            let (gx, gz) = ((k % 20) as f32 * 9.0 - 90.0, (k / 20) as f32 * 9.0 - 45.0);
            if gz.abs() < 6.0 {
                continue; // keep the road free
            }
            let b = building([cx + gx, 0.0, gz], [-3.0, 0.0, -3.0], [6.0, 12.0, 6.0]);
            poke(part + 0x328 + 4 * k, b as u32);
        }
        poke(part + 0x5324, 200u32);
        let mut cars = vec![car];
        for k in 1..10usize {
            let c = alloc(0, 0x10000);
            poke3(c + 0xa18, [cx - 40.0 + 9.0 * k as f32, 1.0, if k % 2 == 0 { 2.0 } else { -2.0 }]);
            let (vk, _) = voice(ds, [cx, 1.0, 0.0]);
            poke(TABLE + 8 * k, vk as u32);
            poke(TABLE + 8 * k + 4, c as u32);
            cars.push(c);
        }
        step(30, &mut t);
        let t0 = Instant::now();
        let frames = 1440;
        for k in 0..frames {
            // the camera drives along the road: walls are re-read every 8 m
            poke3(cam + 0x70, [cx - 60.0 + 120.0 * k as f32 / frames as f32, 3.0, 0.0]);
            frame(MGR as u32);
        }
        let per = t0.elapsed().as_secs_f64() / frames as f64 * 1e6;
        let boxes = dbg(0)[19];
        let playing = (0..10).filter(|&i| dbg(i)[22] == 5.0).count();
        check(&format!("10 voices, {boxes} buildings: {per:.0} microseconds a frame ({playing} voices with echoes)"),
              per < 1500.0 && playing == 10 && boxes >= 150.0);
        let echoes = (0..10).filter(|&i| dbg(i)[3] > -10000.0).count();
        let late = (0..10).filter(|&i| dbg(i)[10] > -10000.0).count();
        check(&format!("in the street: {echoes} of 10 cars have their first echo voice sounding, {late} the second"),
              echoes >= 7);
        pause();
        Sleep(50);
    }
    println!("{ok} checks passed");
}
