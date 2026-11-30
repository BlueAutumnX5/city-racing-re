//! dsduptest - can an engine voice (racemod engineloop: a DirectSound 3D buffer, flags 0x380b0, mono 16-bit PCM) be
//! DUPLICATED into an echo voice with its own pitch, volume, 3D position and play cursor, sharing the PCM? Real
//! DirectSound, everything at volume -10000 (silent). Exit 0 = all checks passed.
use std::ffi::c_void;
use std::ptr::null_mut;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
    fn Sleep(ms: u32);
}
#[link(name = "user32")]
extern "system" {
    fn GetDesktopWindow() -> *mut c_void;
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const IID_DS3DBUFFER: Guid = Guid(0x279AFA86, 0x4981, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
const IID_DSBUFFER8: Guid = Guid(0x6825A449, 0x7524, 0x4D82, [0x92, 0x0F, 0x50, 0xE3, 0x6A, 0xB3, 0xAB, 0x1E]);

#[repr(C)]
struct WaveFormat { tag: u16, ch: u16, rate: u32, bytes_s: u32, align: u16, bits: u16, cb: u16 }
#[repr(C)]
struct BufDesc { size: u32, flags: u32, bytes: u32, res: u32, fmt: *const WaveFormat, alg: [u32; 4] }

/// vtable slot `n` of COM object `o`
unsafe fn slot(o: *mut c_void, n: usize) -> usize {
    *(*(o as *const *const usize)).add(n)
}
macro_rules! com {
    ($o:expr, $n:expr, fn($($t:ty),*) $(, $a:expr)*) => {{
        let f: extern "system" fn(*mut c_void $(, $t)*) -> i32 = std::mem::transmute(slot($o, $n));
        f($o $(, $a)*)
    }};
}

fn main() {
    let mut ok = 0;
    let mut check = |label: &str, good: bool| {
        println!("  {}  {label}", if good { "OK" } else { "FAIL" });
        ok += good as u32;
        if !good {
            std::process::exit(2);
        }
    };
    unsafe {
        let ds_dll = LoadLibraryA(b"dsound.dll\0".as_ptr());
        let create: extern "system" fn(*const c_void, *mut *mut c_void, *mut c_void) -> i32 =
            std::mem::transmute(GetProcAddress(ds_dll, b"DirectSoundCreate8\0".as_ptr()));
        let mut ds = null_mut();
        let hr = create(std::ptr::null(), &mut ds, null_mut());
        check(&format!("DirectSoundCreate8 {hr:#x}"), hr >= 0 && !ds.is_null());
        let hr = com!(ds, 6, fn(*mut c_void, u32), GetDesktopWindow(), 2); // SetCooperativeLevel PRIORITY
        check(&format!("SetCooperativeLevel {hr:#x}"), hr >= 0);
        // 1 s of a 220 Hz tone, mono 16-bit 22050 Hz, like the game's E0x.wav
        let rate = 22050u32;
        let fmt = WaveFormat { tag: 1, ch: 1, rate, bytes_s: rate * 2, align: 2, bits: 16, cb: 0 };
        let bytes = rate * 2;
        let desc = BufDesc { size: 36, flags: 0x380B0, bytes, res: 0, fmt: &fmt, alg: [0; 4] };
        let mut b = null_mut();
        let hr = com!(ds, 3, fn(*const BufDesc, *mut *mut c_void, *mut c_void), &desc, &mut b, null_mut());
        check(&format!("CreateSoundBuffer, the engineloop flags 0x380b0: {hr:#x}"), hr >= 0);
        let (mut p1, mut n1, mut p2, mut n2) = (null_mut::<i16>(), 0u32, null_mut::<i16>(), 0u32);
        let hr = com!(b, 11, fn(u32, u32, *mut *mut i16, *mut u32, *mut *mut i16, *mut u32, u32), 0, bytes, &mut p1,
                      &mut n1, &mut p2, &mut n2, 0);
        check(&format!("Lock {hr:#x}"), hr >= 0);
        for i in 0..(n1 / 2) as usize {
            *p1.add(i) = ((i as f32 * 220.0 * 6.2832 / rate as f32).sin() * 8000.0) as i16;
        }
        com!(b, 19, fn(*mut i16, u32, *mut i16, u32), p1, n1, p2, n2);
        let mut b8 = null_mut();
        com!(b, 0, fn(*const Guid, *mut *mut c_void), &IID_DSBUFFER8, &mut b8);
        check("the original as IDirectSoundBuffer8 (what the game keeps at voice+0x138)", !b8.is_null());
        // THE question: duplicate it from the IDirectSoundBuffer8 the game holds
        let mut d = null_mut();
        let hr = com!(ds, 5, fn(*mut c_void, *mut *mut c_void), b8, &mut d);
        check(&format!("DuplicateSoundBuffer from the voice's IDirectSoundBuffer8: {hr:#x}"), hr >= 0 && !d.is_null());
        let mut d3 = null_mut();
        let hr = com!(d, 0, fn(*const Guid, *mut *mut c_void), &IID_DS3DBUFFER, &mut d3);
        check(&format!("the echo has its own 3D interface {hr:#x}"), hr >= 0 && !d3.is_null());
        let mut caps = [0u32; 5];
        caps[0] = 20;
        com!(d, 3, fn(*mut u32), caps.as_mut_ptr());
        check(&format!("the echo's flags {:#x} (3D, frequency, volume kept)", caps[1]), caps[1] & 0xB0 == 0xB0);
        // silent, both
        for x in [b8, d] {
            com!(x, 15, fn(i32), -10000);
        }
        // own pitch
        com!(b8, 17, fn(u32), 33075);
        com!(d, 17, fn(u32), 16000);
        let (mut f1, mut f2) = (0u32, 0u32);
        com!(b8, 8, fn(*mut u32), &mut f1);
        com!(d, 8, fn(*mut u32), &mut f2);
        check(&format!("own pitch: voice {f1} Hz, echo {f2} Hz"), f1 == 33075 && f2 == 16000);
        // own 3D place (immediate), min/max distance
        let mut v3 = null_mut();
        com!(b8, 0, fn(*const Guid, *mut *mut c_void), &IID_DS3DBUFFER, &mut v3);
        com!(v3, 19, fn(f32, f32, f32, u32), 1.0, 0.0, 5.0, 0);
        com!(d3, 19, fn(f32, f32, f32, u32), -40.0, 0.0, 90.0, 0);
        com!(d3, 16, fn(f32, u32), 1000.0, 0);
        let mut q = [0.0f32; 3];
        let mut r = [0.0f32; 3];
        com!(v3, 10, fn(*mut f32), q.as_mut_ptr());
        com!(d3, 10, fn(*mut f32), r.as_mut_ptr());
        let mut mx = 0.0f32;
        com!(d3, 7, fn(*mut f32), &mut mx);
        check(&format!("own 3D place: voice {q:?}, echo {r:?}, echo max distance {mx}"), q[0] == 1.0 && r[0] == -40.0 && mx == 1000.0);
        // own play cursor: start the voice, the echo 300 ms later
        let hr1 = com!(b8, 12, fn(u32, u32, u32), 0, 0, 1);
        Sleep(300);
        let hr2 = com!(d, 12, fn(u32, u32, u32), 0, 0, 1);
        Sleep(100);
        let (mut s1, mut s2) = (0u32, 0u32);
        com!(b8, 9, fn(*mut u32), &mut s1);
        com!(d, 9, fn(*mut u32), &mut s2);
        let (mut c1, mut w1, mut c2, mut w2) = (0u32, 0u32, 0u32, 0u32);
        com!(b8, 4, fn(*mut u32, *mut u32), &mut c1, &mut w1);
        com!(d, 4, fn(*mut u32, *mut u32), &mut c2, &mut w2);
        check(&format!("both play looping (status {s1:#x} / {s2:#x}, Play {hr1:#x} / {hr2:#x})"),
              s1 & 5 == 5 && s2 & 5 == 5);
        check(&format!("own play cursors: voice at byte {c1}, echo at {c2}"), c1 != c2);
        // stopping the echo leaves the voice playing
        com!(d, 18, fn());
        Sleep(50);
        com!(b8, 9, fn(*mut u32), &mut s1);
        com!(d, 9, fn(*mut u32), &mut s2);
        check(&format!("stop the echo only: voice status {s1:#x}, echo {s2:#x}"), s1 & 1 == 1 && s2 & 1 == 0);
        com!(b8, 18, fn());
        // releasing the echo leaves the voice usable
        com!(d3, 2, fn());
        com!(d, 2, fn());
        let hr = com!(b8, 12, fn(u32, u32, u32), 0, 0, 1);
        com!(b8, 9, fn(*mut u32), &mut s1);
        com!(b8, 18, fn());
        check(&format!("echo released, the voice still plays ({hr:#x}, status {s1:#x})"), hr >= 0 && s1 & 1 == 1);
        com!(v3, 2, fn());
        com!(b8, 2, fn());
        com!(b, 2, fn());
        com!(ds, 2, fn());
    }
    println!("{ok}/14 checks passed");
}
