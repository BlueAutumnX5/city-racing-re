//! shiftbartest - crdrive.dll's shift-light bar (cr_hud_end -> draw_shift_bar, Milestone 3 #13) on REAL 32-bit
//! Direct3D 9. The game's few fixed addresses the DLL reads on this path are reserved FIRST thing (settings "CRDV" +
//! the shiftbar flag at 0x02706318, the renderer's screen width / scales, the player pointer, the frame time, the
//! "running" flag), a hidden window + device are made, a HUD-like state is set (alpha blending, a texture,
//! FVF XYZRHW|DIFFUSE|TEX1, odd render states), and the game's own sequence runs: cr_hud_begin(0), one HUD draw
//! through cr_dpup (how the DLL learns the device), cr_hud_end. Checks: the bar's pixels at the top centre and
//! nothing elsewhere, every render / texture-stage state, the FVF and the bound texture with its reference count
//! as before; with the flag off nothing is drawn.
//! Build: cargo build --release --target i686-pc-windows-msvc; run target\i686-pc-windows-msvc\release\shiftbartest.exe
#![allow(clippy::upper_case_acronyms)]
use std::ffi::c_void;

type HR = i32;
#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(a: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}
#[link(name = "user32")]
extern "system" {
    fn CreateWindowExA(ex: u32, class: *const u8, title: *const u8, style: u32, x: i32, y: i32, w: i32, h: i32,
                       parent: *mut c_void, menu: *mut c_void, inst: *mut c_void, p: *mut c_void) -> *mut c_void;
}
#[link(name = "d3d9")]
extern "system" {
    fn Direct3DCreate9(sdk: u32) -> *mut c_void;
}

const W: u32 = 1280;
const H: u32 = 720;
const BG: u32 = 0xFF20_3060;

fn vt(obj: *mut c_void, slot: usize) -> usize {
    unsafe { *(*(obj as *const *const usize)).add(slot) }
}
macro_rules! call {
    ($obj:expr, $slot:expr, fn($($t:ty),*) -> $r:ty, $($a:expr),*) => {{
        let f: extern "system" fn(*mut c_void, $($t),*) -> $r = unsafe { std::mem::transmute(vt($obj, $slot)) };
        f($obj, $($a),*)
    }};
}

fn ck(hr: HR, what: &str) {
    if hr < 0 {
        panic!("{what} failed hr=0x{hr:08x}");
    }
}

/// the image (fixed base 0x400000, build.rs) ends far past the game's highest address the DLL reads: this
/// zero-filled array is what lies there
#[used]
static mut ARENA: [u8; 0x0240_0000] = [0; 0x0240_0000];

/// a game address must lie in this process's own memory (the ARENA); VirtualAlloc it if the image did not cover it
fn reserve(addr: usize, size: usize) {
    let lo = std::ptr::addr_of!(ARENA) as usize;
    if addr >= lo && addr + size <= lo + 0x0240_0000 {
        return;
    }
    let p = unsafe { VirtualAlloc(addr as *mut c_void, size, 0x3000, 0x04) };
    assert_eq!(p as usize, addr, "cannot reserve the game address 0x{addr:08x} (arena at 0x{lo:08x})");
}

fn poke<T: Copy>(addr: usize, v: T) {
    unsafe { std::ptr::write_volatile(addr as *mut T, v) }
}

struct Out {
    ok: u32,
    bad: u32,
}
impl Out {
    fn check(&mut self, label: &str, good: bool) {
        if good { self.ok += 1 } else { self.bad += 1 }
        println!("  {} {label}", if good { "OK " } else { "BAD" });
    }
}

const RS: [u32; 8] = [7, 15, 22, 27, 19, 20, 14, 137]; // z, alpha test, cull, blend, src, dst, z-write, lighting
const TSS: [(u32, u32); 6] = [(0, 1), (0, 2), (0, 4), (0, 5), (1, 1), (0, 3)];
const SS: [u32; 5] = [5, 6, 7, 1, 2]; // mag, min, mip filter, address u, v

type HudBegin = extern "C" fn(u32);
type HudEnd = extern "C" fn();
type Dpup = extern "system" fn(*mut c_void, u32, u32, *const f32, u32) -> HR;

fn main() {
    // the game's addresses, before anything else takes them
    reserve(0x0270_6000, 0x1000); // SETTINGS 0x02706300 (+24 = shiftbar)
    reserve(0x012D_0000, 0x1000); // PLAYER 0x012d0c88, FRAME_DT 0x012d04a8
    reserve(0x0259_F000, 0x1000); // renderer: screen width 0x0259f7ec, x / y scale +0x7f4 / +0x804
    reserve(0x0059_0000, 0x1000); // RUNNING 0x00590448
    poke(0x0270_6300, u32::from_le_bytes(*b"CRDV"));
    poke(0x0259_F7EC, W as f32);
    poke(0x0259_F7F4, W as f32 / 800.0);
    poke(0x0259_F804, H as f32 / 600.0);
    poke(0x012D_04A8, 1.0f32 / 60.0);

    let dll_path = std::env::args().nth(1).unwrap_or_else(|| {
        r"D:\Projects Overflow\City Racing Work\rust\crdrive\target\i686-pc-windows-msvc\release\crdrive.dll".into()
    });
    let cpath = format!("{dll_path}\0");
    let dll = unsafe { LoadLibraryA(cpath.as_ptr()) };
    assert!(!dll.is_null(), "cannot load {dll_path}");
    let get = |n: &str| {
        let c = format!("{n}\0");
        let p = unsafe { GetProcAddress(dll, c.as_ptr()) };
        assert!(!p.is_null(), "crdrive.dll has no {n}");
        p as usize
    };
    let hud_begin: HudBegin = unsafe { std::mem::transmute(get("cr_hud_begin")) };
    let hud_end: HudEnd = unsafe { std::mem::transmute(get("cr_hud_end")) };
    let dpup: Dpup = unsafe { std::mem::transmute(get("cr_dpup")) };

    let hwnd = unsafe {
        CreateWindowExA(0, b"STATIC\0".as_ptr(), b"shiftbartest\0".as_ptr(), 0, 0, 0, W as i32, H as i32,
                        std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
    };
    assert!(!hwnd.is_null(), "CreateWindow");
    let d3d = unsafe { Direct3DCreate9(32) };
    assert!(!d3d.is_null(), "Direct3DCreate9");
    let mut pp = [0u32; 14]; // D3DPRESENT_PARAMETERS
    pp[0] = W;
    pp[1] = H;
    pp[2] = 22; // X8R8G8B8
    pp[3] = 1;
    pp[6] = 1; // DISCARD
    pp[7] = hwnd as u32;
    pp[8] = 1; // windowed
    let mut dev: *mut c_void = std::ptr::null_mut();
    ck(call!(d3d, 16, fn(u32, u32, *mut c_void, u32, *mut u32, *mut *mut c_void) -> HR,
             0, 1, hwnd, 0x20, pp.as_mut_ptr(), &mut dev), "CreateDevice");
    println!("device {:p} ({W}x{H})", dev);

    let mut out = Out { ok: 0, bad: 0 };
    for flag in [1u32, 1, 0] {
        poke(0x0270_6318, flag);
        println!("--- shiftbar flag {flag} (the second frame reuses the texture)");
        frame(dev, hud_begin, hud_end, dpup, flag == 1, &mut out);
    }
    println!("\n{}/{} checks passed", out.ok, out.ok + out.bad);
    std::process::exit(if out.bad == 0 { 0 } else { 1 });
}

fn frame(dev: *mut c_void, hud_begin: HudBegin, hud_end: HudEnd, dpup: Dpup, want: bool, out: &mut Out) {
    let mut tex: *mut c_void = std::ptr::null_mut();
    ck(call!(dev, 23, fn(u32, u32, u32, u32, u32, u32, *mut *mut c_void, *mut c_void) -> HR,
             4, 4, 1, 0, 21, 1, &mut tex, std::ptr::null_mut()), "CreateTexture");
    ck(call!(dev, 41, fn() -> HR,), "BeginScene");
    ck(call!(dev, 43, fn(u32, *const c_void, u32, u32, f32, u32) -> HR, 0, std::ptr::null(), 1, BG, 1.0, 0), "Clear");
    let set_rs = |s: u32, v: u32| call!(dev, 57, fn(u32, u32) -> HR, s, v);
    let get_rs = |s: u32| { let mut v = 0u32; call!(dev, 58, fn(u32, *mut u32) -> HR, s, &mut v); v };
    let set_tss = |st: u32, ty: u32, v: u32| call!(dev, 67, fn(u32, u32, u32) -> HR, st, ty, v);
    let get_tss = |st: u32, ty: u32| { let mut v = 0u32; call!(dev, 66, fn(u32, u32, *mut u32) -> HR, st, ty, &mut v); v };
    // a HUD-like state with deliberate values
    for (s, v) in [(7, 1), (15, 1), (22, 3), (27, 1), (19, 2), (20, 2), (14, 0), (137, 0)] {
        set_rs(s, v);
    }
    for (st, ty, v) in [(0, 1, 4), (0, 2, 2), (0, 4, 4), (0, 5, 2), (1, 1, 1), (0, 3, 0)] {
        set_tss(st, ty, v);
    }
    let set_ss = |ty: u32, v: u32| call!(dev, 69, fn(u32, u32, u32) -> HR, 0, ty, v);
    let get_ss = |ty: u32| { let mut v = 0u32; call!(dev, 68, fn(u32, u32, *mut u32) -> HR, 0, ty, &mut v); v };
    for (ty, v) in [(5, 1), (6, 1), (7, 2), (1, 1), (2, 1)] {
        set_ss(ty, v);
    }
    call!(dev, 65, fn(u32, *mut c_void) -> HR, 0, tex);
    call!(dev, 89, fn(u32) -> HR, 0x144);
    let rs_before: Vec<u32> = RS.iter().map(|&s| get_rs(s)).collect();
    let tss_before: Vec<u32> = TSS.iter().map(|&(st, ty)| get_tss(st, ty)).collect();
    let ss_before: Vec<u32> = SS.iter().map(|&ty| get_ss(ty)).collect();
    call!(tex, 1, fn() -> u32,);
    let ref_before = call!(tex, 2, fn() -> u32,);

    // the game's sequence
    hud_begin(0);
    let white = f32::from_bits(0xFFFF_FFFF);
    let tri: [f32; 21] = [10.0, 700.0, 0.0, 1.0, white, 0.0, 0.0, 20.0, 700.0, 0.0, 1.0, white, 0.0, 0.0,
                          10.0, 710.0, 0.0, 1.0, white, 0.0, 0.0];
    ck(dpup(dev, 4, 1, tri.as_ptr(), 28), "cr_dpup");
    hud_end();

    let rs_after: Vec<u32> = RS.iter().map(|&s| get_rs(s)).collect();
    let tss_after: Vec<u32> = TSS.iter().map(|&(st, ty)| get_tss(st, ty)).collect();
    let ss_after: Vec<u32> = SS.iter().map(|&ty| get_ss(ty)).collect();
    let mut fvf = 0u32;
    call!(dev, 90, fn(*mut u32) -> HR, &mut fvf);
    let mut tex_now: *mut c_void = std::ptr::null_mut();
    call!(dev, 64, fn(u32, *mut *mut c_void) -> HR, 0, &mut tex_now);
    let mut ref_now = 0;
    if !tex_now.is_null() {
        call!(tex_now, 2, fn() -> u32,);
        call!(tex, 1, fn() -> u32,);
        ref_now = call!(tex, 2, fn() -> u32,);
    }
    ck(call!(dev, 42, fn() -> HR,), "EndScene");
    out.check(&format!("render states (z, alpha test, cull, blending, z-write, lighting) as before: {rs_after:?}"),
              rs_before == rs_after);
    out.check(&format!("texture-stage states as before: {tss_after:?}"), tss_before == tss_after);
    out.check(&format!("sampler states as before: {ss_after:?}"), ss_before == ss_after);
    out.check(&format!("FVF as before (0x144): {fvf:#x}"), fvf == 0x144);
    out.check(&format!("the HUD's texture still bound, reference count unchanged ({ref_before} -> {ref_now})"),
              tex_now == tex && ref_now == ref_before);

    // pixels
    let mut rt: *mut c_void = std::ptr::null_mut();
    let mut off: *mut c_void = std::ptr::null_mut();
    ck(call!(dev, 38, fn(u32, *mut *mut c_void) -> HR, 0, &mut rt), "GetRenderTarget");
    ck(call!(dev, 36, fn(u32, u32, u32, u32, *mut *mut c_void, *mut c_void) -> HR,
             W, H, 22, 2, &mut off, std::ptr::null_mut()), "CreateOffscreenPlainSurface");
    ck(call!(dev, 32, fn(*mut c_void, *mut c_void) -> HR, rt, off), "GetRenderTargetData");
    let mut lr = [0usize; 2];
    ck(call!(off, 13, fn(*mut usize, *const c_void, u32) -> HR, lr.as_mut_ptr(), std::ptr::null(), 0x10), "LockRect");
    let (pitch, bits) = (lr[0], lr[1] as *const u8);
    let px = |x: u32, y: u32| unsafe { *(bits.add(y as usize * pitch + x as usize * 4) as *const u32) } | 0xFF00_0000;
    // hud::bar_rect(1280, 720) and the texture's layout (shiftbar_paint.py)
    let h = H as f32;
    let (bw, bh) = (0.34 * h, 0.0425 * h);
    let (x0, y0) = ((0.5 * (W as f32 - bw) + 0.5) as u32 as f32, (0.012 * h + 0.5) as u32 as f32);
    let k = (bw + 0.5).floor() / 512.0;
    let spot = |tx: f32, ty: f32| (x0 + tx * k, y0 + ty * (bh + 0.5).floor() / 64.0);
    let at = |tx: f32, ty: f32| { let (x, y) = spot(tx, ty); px(x as u32, y as u32) };
    let face = at(36.0, 32.0);
    let bezel = at(5.0 + 2.0, 32.0).max(at(256.0, 5.0));
    let led1 = at(58.0, 32.0);
    let far = [px(W / 2, H / 2), px(50, 5), px(W - 50, 5), px(W / 2, 80)];
    println!("   pixels: face {face:08x} bezel {bezel:08x} LED1 {led1:08x}; elsewhere {far:08x?}");
    let elsewhere = far.iter().all(|&c| c == BG);
    // black at alpha 68 over the background: the speedometer face as drawn (136 in Main.dds x vertex alpha 0x80; player 2026-11-07)
    const FACE_A: u32 = 136 * 128 / 255;
    let blend = |c: u32, sh: u32| ((c >> sh) & 0xff) * (255 - FACE_A) / 255;
    let near = |a: u32, b: u32| a.abs_diff(b) <= 4;
    let face_ok = near(face >> 16 & 0xff, blend(BG, 16)) && near(face >> 8 & 0xff, blend(BG, 8)) && near(face & 0xff, blend(BG, 0));
    if want {
        out.check("the bar at the top centre: the face = black at the speedometer's on-screen alpha 68 over the background, \
                   the olive bezel, a dark LED; nothing anywhere else",
                  face_ok && bezel != BG && (bezel >> 16 & 0xff) > 0x50 && led1 != BG && led1 != face && elsewhere);
    } else {
        out.check("flag off: nothing drawn (the bar's place is the plain background)", face == BG && led1 == BG && elsewhere);
    }
    call!(off, 14, fn() -> HR,);
    call!(off, 2, fn() -> u32,);
    call!(rt, 2, fn() -> u32,);
    call!(dev, 65, fn(u32, *mut c_void) -> HR, 0, std::ptr::null_mut());
    call!(tex, 2, fn() -> u32,);
}
