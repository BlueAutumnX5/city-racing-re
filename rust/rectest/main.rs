//! rectest - the debug recorder on REAL Windows (2026-11-26). The emulator checks stub Windows away, so this 32-bit
//! program loads crdrive.dll itself with fake game memory at the game's fixed addresses (settings, the player, the car
//! list, the height map, the road grid, the game's import table holding the real LoadLibraryA / GetProcAddress), then:
//!   - drives cr_drive for the player's car at ~144 steps a second for 7 s (the recorder's heartbeat),
//!   - presses F9 through cr_key (a MARK), blames a racer through cr_police (a POL line),
//!   - leaves one cop standing still (STUCK after 5 s), changes a car's state (a STATE line), sleeps 0.3 s (a HITCH),
//!   - ends with a real process exit (ExitProcess: the writer thread stops, then DllMain detach = the EXIT line).
//! rectest.exe <crdrive.dll> [off]   - the log lands in "Play logs" next to rectest.exe; recordercheck.py reads it.
use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, ty: u32, prot: u32) -> *mut c_void;
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetModuleHandleA(name: *const u8) -> *mut c_void;
    fn Sleep(ms: u32);
    fn VirtualQuery(addr: *const c_void, info: *mut [usize; 7], len: usize) -> usize;
    fn VirtualProtect(addr: *mut c_void, size: usize, prot: u32, old: *mut u32) -> i32;
}

// ---- the on-screen line (racemod `rechud`, 2026-11-26): cr_overlay(hud) draws with the game's font functions
// 0x00470360 (line height, thiscall, 1 float arg) and 0x00470260 (text, thiscall, 6 args) - here two stand-ins at those
// very addresses (assembled with keystone) record what crdrive hands them: counts at OV+0 / +4, line height's
// ecx / scale at +0x10, the text call's ecx + 6 args at +0x20, its text copied to +0x40, the line height 12.5 at +0xC0
const OV: usize = 0x029F_0000;
const STUB_LINEH: [u8; 30] = [0xff, 0x05, 0x00, 0x00, 0x9f, 0x02, 0x89, 0x0d, 0x10, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24,
    0x04, 0xa3, 0x14, 0x00, 0x9f, 0x02, 0xd9, 0x05, 0xc0, 0x00, 0x9f, 0x02, 0xc2, 0x04, 0x00];
const STUB_TEXT: [u8; 93] = [0xff, 0x05, 0x04, 0x00, 0x9f, 0x02, 0x89, 0x0d, 0x20, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24,
    0x04, 0xa3, 0x24, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24, 0x08, 0xa3, 0x28, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24, 0x0c,
    0xa3, 0x2c, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24, 0x10, 0xa3, 0x30, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24, 0x14, 0xa3,
    0x34, 0x00, 0x9f, 0x02, 0x8b, 0x44, 0x24, 0x18, 0xa3, 0x38, 0x00, 0x9f, 0x02, 0x56, 0x57, 0x51, 0x8b, 0x74, 0x24,
    0x18, 0xbf, 0x40, 0x00, 0x9f, 0x02, 0xb9, 0x7f, 0x00, 0x00, 0x00, 0xf3, 0xa4, 0x59, 0x5f, 0x5e, 0xd9, 0xe8, 0xc2,
    0x18, 0x00];

fn ru(a: usize) -> u32 {
    unsafe { std::ptr::read_volatile(a as *const u32) }
}
fn rfl(a: usize) -> f32 {
    unsafe { std::ptr::read_volatile(a as *const f32) }
}

/// the stand-ins in place, a HUD whose font has a glyph for every printable byte but '~' and '@' (the World Editor's
/// crash bytes); returns the HUD
fn overlay_setup() -> usize {
    here(0x0047_0260);
    here(OV);
    let mut old = 0u32;
    if unsafe { VirtualProtect(0x0047_0000 as *mut c_void, 0x1000, 0x40, &mut old) } == 0 {
        eprintln!("FAIL VirtualProtect for the font stand-ins");
        std::process::exit(2);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(STUB_LINEH.as_ptr(), 0x0047_0360 as *mut u8, STUB_LINEH.len());
        std::ptr::copy_nonoverlapping(STUB_TEXT.as_ptr(), 0x0047_0260 as *mut u8, STUB_TEXT.len());
    }
    wf(OV + 0xC0, 12.5);
    let hud = Box::leak(vec![0u8; 0x2400].into_boxed_slice()).as_mut_ptr() as usize;
    for c in 0x20u32..0x7F {
        let w: u16 = if c == b'~' as u32 || c == b'@' as u32 { 0xFFFF } else { 0x100 };
        unsafe { std::ptr::write_unaligned((hud + 0x154 + 0x1FE6 + c as usize * 2) as *mut u16, w) };
    }
    hud
}

/// one cr_overlay call: "OVERLAY <label> lineh <n> text <n> font <ok> hscale <f> x <f> y <f> col <hex> scale <f> z <n> |<text>|"
fn overlay_call(label: &str, f: extern "C" fn(u32), hud: usize, arg: usize) {
    for a in (0..0xC0).step_by(4) {
        wu(OV + a, 0);
    }
    f(arg as u32);
    let t = unsafe { std::ffi::CStr::from_ptr((OV + 0x40) as *const std::ffi::c_char) };
    println!("OVERLAY {label} lineh {} text {} font {} hscale {} x {} y {} col {:08x} scale {} z {} |{}|", ru(OV),
             ru(OV + 4), (ru(OV + 0x10) as usize == hud + 0x154 && ru(OV + 0x20) as usize == hud + 0x154) as u8,
             rfl(OV + 0x14), rfl(OV + 0x24), rfl(OV + 0x28), ru(OV + 0x30), rfl(OV + 0x34), ru(OV + 0x38),
             t.to_string_lossy());
}

const SETTINGS: usize = 0x0270_6300;
const PLAYER: usize = 0x012D_0C88;
const WANTED: usize = 0x012D_044C;
const BAR: usize = 0x012D_0448;
const FRAME_DT: usize = 0x012D_04A8;
const HEIGHTS: usize = 0x012D_0CE0 + 0x215C;
const ROUTE_GRID: usize = 0x0148_a580;
const MGR: usize = 0x0264_9368;
const IAT_LL: usize = 0x0056_805C;
const IAT_GPA: usize = 0x0056_8060;

fn alloc(at: usize, size: usize) {
    let p = unsafe { VirtualAlloc(at as *mut c_void, size, 0x3000, 0x04) } as usize;
    if p == 0 || p > at || p + size < at {
        let mut q = [0usize; 7];
        unsafe { VirtualQuery(at as *const c_void, &mut q, 28) };
        eprintln!("FAIL could not map {at:#x} (+{size:#x}): already there: base {:#x} allocation base {:#x} size {:#x}                    state {:#x} type {:#x} protect {:#x}", q[0], q[1], q[3], q[4], q[6], q[5]);
        std::process::exit(2);
    }
}

static mut MAPPED: Vec<usize> = Vec::new();
/// this program's own image covers 0x00440000.. 0x02a40000 like game.exe's (its import table, .data, the
/// settings, .crhl): every fixed address the DLL reads is in it - Windows' own mappings cannot sit there
static mut PAD: [u8; 0x260_0000] = [0; 0x260_0000];

/// `a` is inside this program's PAD, else mapped
#[allow(static_mut_refs)]
fn here(a: usize) {
    let pad = unsafe { core::ptr::addr_of!(PAD) } as usize;
    if !(pad..pad + 0x260_0000).contains(&a) {
        need(a);
    }
}

/// the 64 KB piece holding `a` (the 18 MB height map + road grid range is partly Windows' own in a small process:
/// only the spots the recorder reads are mapped)
#[allow(static_mut_refs)]
fn need(a: usize) {
    let base = a & !0xFFFF;
    unsafe {
        if MAPPED.contains(&base) {
            return;
        }
        MAPPED.push(base);
    }
    alloc(base, 0x1_0000);
}
fn wu(a: usize, v: u32) {
    unsafe { std::ptr::write_volatile(a as *mut u32, v) }
}
fn wf(a: usize, v: f32) {
    unsafe { std::ptr::write_volatile(a as *mut f32, v) }
}
fn wb(a: usize, v: u8) {
    unsafe { std::ptr::write_volatile(a as *mut u8, v) }
}

fn car(role: u32, state: u32, x: f32, kmh: f32) -> usize {
    let c = Box::leak(vec![0u8; 0x9000].into_boxed_slice()).as_mut_ptr() as usize;
    let c = (c + 15) & !15;
    wu(c + 0xc8c, role);
    wu(c + 0x1e74, state);
    wu(c + 0x1e78, state);
    wf(c + 0xa18, x);
    wf(c + 0xa1c, 20.0);
    wf(c + 0xa20, -50.0);
    wf(c + 0x7f70, kmh);
    c
}

fn main() {
    let dll = std::env::args().nth(1).expect("rectest.exe <crdrive.dll> [off]");
    let off = std::env::args().nth(2).as_deref() == Some("off"); // the panel box off: no file at all
    // the game's fixed addresses, before the DLL is loaded (so it cannot land there)
    for a in [IAT_LL, 0x0059_0448, PLAYER, HEIGHTS, MGR, SETTINGS, 0x0286_4000] {
        here(a); // all inside the image: checked
    }
    here(0x0059_0448); // RUNNING
    let k = unsafe { GetModuleHandleA(b"kernel32.dll\0".as_ptr()) };
    wu(IAT_LL, unsafe { GetProcAddress(k, b"LoadLibraryA\0".as_ptr()) } as u32);
    wu(IAT_GPA, unsafe { GetProcAddress(k, b"GetProcAddress\0".as_ptr()) } as u32);
    wu(SETTINGS, u32::from_le_bytes(*b"CRDV"));
    wu(SETTINGS + 48, 1); // police chase: racers (for the POL line)
    wf(SETTINGS + 60, 125.0);
    wf(SETTINGS + 72, 80.0);
    wu(SETTINGS + 128, if off { 0 } else { 1 }); // the recorder on / off
    wf(FRAME_DT, 1.0 / 144.0);
    // the ground (19.5 m) and the road cell under every car the test places (x 100..900, z -50): the recorder reads the
    // 4 height-map points around a car and the road cell it is on
    for x in [100.0f32, 130.0, 160.0, 900.0] {
        let (fx, fz) = ((x + 1200.0) * 0.25, (1200.0f32 + 50.0) * 0.25);
        let (c, r) = (fx as usize, fz as usize);
        for (rr, cc) in [(r, c), (r, c + 1), (r + 1, c), (r + 1, c + 1)] {
            let a = HEIGHTS + 4 * (rr * 600 + cc);
            here(a);
            wf(a, 19.5);
        }
        let cell = ROUTE_GRID + 48 * (r * 600 + c);
        here(cell);
        here(cell + 0x22);
        if x == 100.0 {
            wb(cell, 1); // the player is on a road of material 3
            wb(cell + 0x22, 3);
        }
    }
    let me = car(0, 0, 100.0, 77.0);
    let cop = car(2, 2, 130.0, 0.0); // stands still: STUCK after 5 s
    let traffic = car(3, 2, 160.0, 40.0);
    let racer = car(1, 3, 900.0, 150.0);
    wu(PLAYER, me as u32);
    wf(WANTED, 0.12);
    wu(BAR, 1);
    for (i, c) in [me, cop, traffic, racer].iter().enumerate() {
        wu(MGR + 0x28 + 4 * i, *c as u32);
    }
    wu(MGR + 0x128, 4);

    let mut name = dll.clone().into_bytes();
    name.push(0);
    let h = unsafe { LoadLibraryA(name.as_ptr()) };
    if h.is_null() {
        eprintln!("FAIL LoadLibrary {dll}");
        std::process::exit(2);
    }
    let get = |n: &[u8]| unsafe { GetProcAddress(h, n.as_ptr()) } as usize;
    let cr_drive: unsafe extern "C" fn(u32, *mut f32) -> i32 = unsafe { std::mem::transmute(get(b"cr_drive\0")) };
    let cr_key: extern "C" fn(u32, u32) = unsafe { std::mem::transmute(get(b"cr_key\0")) };
    let cr_police: extern "C" fn(u32, u32, u32) -> u32 = unsafe { std::mem::transmute(get(b"cr_police\0")) };
    let mut force = 0f32;
    let t0 = std::time::Instant::now();
    let mut k = 0u32;
    while t0.elapsed().as_millis() < 7000 {
        unsafe { cr_drive(me as u32, &mut force) };
        k += 1;
        match k {
            100 => cr_key(0x78, 0),           // F9: a MARK
            150 => {
                cr_police(1, racer as u32, 1); // a racer kills a pedestrian: POL blame
            }
            200 => {
                // the on-screen line, right after the POL event: on (+132 = 1), off (+132 = 0), no HUD
                let ov = get(b"cr_overlay\0");
                if ov == 0 {
                    println!("OVERLAY none (this crdrive.dll has no cr_overlay)");
                } else {
                    let f: extern "C" fn(u32) = unsafe { std::mem::transmute(ov) };
                    let hud = overlay_setup();
                    wu(SETTINGS + 132, 1);
                    if off {
                        overlay_call("recoff", f, hud, hud); // the line wanted, the recorder off: nothing
                    } else {
                        overlay_call("on", f, hud, hud);
                        overlay_call("nohud", f, hud, 0);
                        wu(SETTINGS + 132, 0);
                        overlay_call("flag0", f, hud, hud);
                    }
                }
            }
            300 => wu(traffic + 0x1e74, 5), // the traffic car gets stuck-state: a STATE line
            400 => unsafe { Sleep(300) },   // a slow frame: a HITCH
            _ => {}
        }
        unsafe { Sleep(6) };
    }
    println!("rectest: {k} steps in {} ms; exiting the process (DllMain detach writes EXIT)", t0.elapsed().as_millis());
    std::process::exit(0);
}
