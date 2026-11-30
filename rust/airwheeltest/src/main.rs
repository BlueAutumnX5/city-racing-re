//! airwheeltest - the race crash of 2026-11-07 (crdrive.dll +0x6d81, cr_wheel_air) replayed on the REAL 32-bit DLL:
//! car A is built and driven, then FREED (its memory unmapped, as the game frees a removed car); a wheel of the
//! vehicle A used is then in the air (that address reused by the next car). The old DLL read the freed car there and
//! died; the fixed one must survive, answer B through the saved axles once B is driven, and drop a quiet slot.
//!     airwheeltest [crdrive.dll]      exit 0 = all checks passed
use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(a: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn VirtualFree(a: *mut c_void, size: usize, ty: u32) -> i32;
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
    fn Sleep(ms: u32);
}

const PLAYER: usize = 0x012D_0C88;
const FRAME_DT: usize = 0x012D_04A8;
const C_PATH: usize = 0x8c8;
const C_FBASE: usize = 0x7f88;
const C_FMAX: usize = 0x7f84;
const C_FRONT_DRIVEN: usize = 0x7fb0;
const C_REAR_DRIVEN: usize = 0x7fb4;
const C_VEHICLE: usize = 0x8024;
const BT_RADIUS: usize = 0xd4;

/// the image (fixed base 0x400000, build.rs, as shiftbartest) ends past the game's highest address the DLL reads:
/// this zero-filled array is what lies there
#[used]
static mut ARENA: [u8; 0x0240_0000] = [0; 0x0240_0000];

/// a game address must lie in this process's own memory: the ARENA, else VirtualAlloc it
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

type CarInit = unsafe extern "C" fn(u32, *const u8);
type Drive = unsafe extern "C" fn(u32, *mut f32) -> i32;
type WheelAir = extern "C" fn(u32, u32, u32, f32) -> u32;

fn car(path: &str, vehicle: usize, front: u32, rear: u32) -> usize {
    let c = alloc(0, 0x10000);
    poke(c + C_FBASE, 2300.0f32);
    poke(c + C_FMAX, 2300.0f32);
    poke(c + C_FRONT_DRIVEN, front);
    poke(c + C_REAR_DRIVEN, rear);
    poke(c + C_VEHICLE, vehicle as u32);
    for (k, b) in path.bytes().chain(std::iter::once(0)).enumerate() {
        poke(c + C_PATH + k, b);
    }
    c
}

fn main() {
    let dll = std::env::args().nth(1).unwrap_or_else(|| {
        r"D:\Projects Overflow\City Racing Work\rust\crdrive\target\i686-pc-windows-msvc\release\crdrive.dll".into()
    });
    reserve(0x012D_0000, 0x1000); // PLAYER, FRAME_DT
    reserve(0x0059_0000, 0x1000); // RUNNING
    reserve(0x0270_6000, 0x1000); // racemod settings (left 0: no magic = stock settings)
    poke(FRAME_DT, 1.0f32 / 144.0);
    let h = unsafe { LoadLibraryA(format!("{dll}\0").as_ptr()) };
    assert!(!h.is_null(), "load {dll}");
    let get = |n: &str| unsafe { GetProcAddress(h, format!("{n}\0").as_ptr()) } as usize;
    let init: CarInit = unsafe { std::mem::transmute(get("cr_car_init")) };
    let drive: Drive = unsafe { std::mem::transmute(get("cr_drive")) };
    let air: WheelAir = unsafe { std::mem::transmute(get("cr_wheel_air")) };
    let vehicle = alloc(0, 0x1000); // its wheel list +0xa4 = 0: "all wheels touching" for contact()
    let info = alloc(0, 0x1000);
    poke(info + BT_RADIUS, 0.33f32);
    let mut ok = 0;
    let mut check = |label: &str, good: bool| {
        println!("  {}  {label}", if good { "OK" } else { "FAIL" });
        ok += good as u32;
        if !good {
            std::process::exit(2);
        }
    };
    let mut out = 0.0f32;
    // car A: the player's rear-driven Cosmo, driven a few steps (the slot learns its vehicle)
    let a = car("Data/Vehicles/04/Main.obj", vehicle, 0, 1);
    poke(PLAYER, a as u32);
    unsafe { init(a as u32, (a + C_PATH) as *const u8) };
    for _ in 0..5 {
        unsafe { drive(a as u32, &mut out) };
    }
    check("car A built and driven", true);
    // A removed: its memory gone, as the game frees it; nobody tells crdrive
    poke(PLAYER, 0u32);
    assert!(unsafe { VirtualFree(a as *mut c_void, 0, 0x8000) } != 0);
    println!("  car A freed at {a:#x}; a wheel of vehicle {vehicle:#x} now in the air ...");
    let r = air(vehicle as u32, 2, info as u32, 1.0 / 144.0);
    check(&format!("the vehicle's wheel in the air right after: no read of the freed car (answer {r})"), true);
    // car B takes the same vehicle address: front-driven
    let b = car("Data/Vehicles/02/Main.obj", vehicle, 1, 0);
    poke(PLAYER, b as u32);
    unsafe { init(b as u32, (b + C_PATH) as *const u8) };
    unsafe { drive(b as u32, &mut out) };
    check("car B (front-driven) on that vehicle: a rear wheel is not driven",
          air(vehicle as u32, 2, info as u32, 1.0 / 144.0) == 0);
    // B removed too, nothing drives that vehicle for 0.6 s: its slot goes quiet
    poke(PLAYER, 0u32);
    assert!(unsafe { VirtualFree(b as *mut c_void, 0, 0x8000) } != 0);
    unsafe { Sleep(600) };
    check("0.6 s later nobody answers for that vehicle", air(vehicle as u32, 0, info as u32, 1.0 / 144.0) == 0);
    println!("{ok}/4 checks passed");
}
