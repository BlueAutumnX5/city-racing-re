//! recorder::glue - the debug recorder's game side (x86 game build only): the settings, the file, the writer thread,
//! the game's memory (2026-11-26). The pure part is recorder.rs.
use super::*;
use crate::{rb, rf, ru};

const SETTINGS: u32 = 0x0270_6300;
const SETTINGS_MAGIC: u32 = u32::from_le_bytes(*b"CRDV");
/// racemod `recorder`: +128 on (1), +132 the on-screen line (1) - free: no patch writes +76..+255, nothing read it
const S_ON: u32 = SETTINGS + 128;
pub const S_HUD: u32 = SETTINGS + 132;
const IAT_LOADLIBRARYA: u32 = 0x0056_805C;
const IAT_GETPROCADDRESS: u32 = 0x0056_8060;
const PLAYER: u32 = 0x012D_0C88;
const WANTED: u32 = 0x012D_044C;
const BAR: u32 = 0x012D_0448;
const ARREST: u32 = 0x012D_0450;
const MGR: u32 = 0x0264_9368;
const CL_LIST_VA: u32 = 0x0271_1000 + 0x15_3000;
const HEIGHTS: u32 = 0x012D_0CE0 + 0x215C;
const ROUTE_GRID: u32 = 0x0148_a580;
const ROUTE_REC: u32 = 48;
const ROUTE_MATERIAL: u32 = 0x22;
const WRITER_MS: u32 = 200;

struct K {
    create_file: usize,
    write_file: usize,
    close: usize,
    create_dir: usize,
    local_time: usize,
    sleep: usize,
    module_name: usize,
    create_thread: usize,
    beep: usize,
}

static mut REC: Rec = Rec::NEW;
static RB: Ring = Ring::new();
/// 0 untried, 1 recording, 2 could not start / ended
static mut ST: u32 = 0;
static mut FILE: u32 = 0;
static mut KF: K = K { create_file: 0, write_file: 0, close: 0, create_dir: 0, local_time: 0, sleep: 0, module_name: 0,
                       create_thread: 0, beep: 0 };
static mut BUF: [u8; 1 << 16] = [0; 1 << 16];

#[allow(static_mut_refs)]
fn rec() -> &'static mut Rec {
    unsafe { &mut *core::ptr::addr_of_mut!(REC) }
}
#[allow(static_mut_refs)]
fn kf() -> &'static K {
    unsafe { &*core::ptr::addr_of!(KF) }
}

fn ok(p: u32) -> bool {
    (0x10000..0xFFFF_0000).contains(&p) && p & 3 == 0
}
fn fn_ok(f: usize) -> bool {
    (0x10000..0xFFFF_0000).contains(&f)
}
fn now_ms() -> u32 {
    ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32
}

/// the panel's tick box
pub fn on() -> bool {
    ru(SETTINGS) == SETTINGS_MAGIC && ru(S_ON) == 1
}

fn out(b: &[u8]) {
    RB.push(b);
}

/// kernel32 / user32 through the game's own LoadLibraryA / GetProcAddress (the DLL imports nothing)
fn resolve() -> bool {
    let (ll, gpa) = (ru(IAT_LOADLIBRARYA), ru(IAT_GETPROCADDRESS));
    if !fn_ok(ll as usize) || !fn_ok(gpa as usize) {
        return false;
    }
    let load: extern "system" fn(*const u8) -> u32 = unsafe { core::mem::transmute(ll as usize) };
    let get: extern "system" fn(u32, *const u8) -> usize = unsafe { core::mem::transmute(gpa as usize) };
    let k = load(b"kernel32.dll\0".as_ptr());
    if !ok(k) || ru(k) & 0xffff != 0x5a4d {
        return false; // not a real module: a harness stub
    }
    let u = load(b"user32.dll\0".as_ptr());
    let f = K { create_file: get(k, b"CreateFileA\0".as_ptr()), write_file: get(k, b"WriteFile\0".as_ptr()),
                close: get(k, b"CloseHandle\0".as_ptr()), create_dir: get(k, b"CreateDirectoryA\0".as_ptr()),
                local_time: get(k, b"GetLocalTime\0".as_ptr()), sleep: get(k, b"Sleep\0".as_ptr()),
                module_name: get(k, b"GetModuleFileNameA\0".as_ptr()),
                create_thread: get(k, b"CreateThread\0".as_ptr()),
                beep: if ok(u) { get(u, b"MessageBeep\0".as_ptr()) } else { 0 } };
    let all = [f.create_file, f.write_file, f.close, f.create_dir, f.local_time, f.sleep, f.module_name, f.create_thread];
    if !all.iter().all(|&p| fn_ok(p)) {
        return false;
    }
    unsafe { KF = f };
    true
}

/// `Play logs\<date> <time>.log` next to game.exe, the header, the writer thread
fn begin() -> bool {
    if !resolve() {
        return false;
    }
    let k = kf();
    // the folder of game.exe
    let mut path = [0u8; 400];
    let module_name: extern "system" fn(u32, *mut u8, u32) -> u32 = unsafe { core::mem::transmute(k.module_name) };
    let n = module_name(0, path.as_mut_ptr(), 260) as usize;
    if n == 0 || n >= 260 {
        return false;
    }
    let cut = path[..n].iter().rposition(|&c| c == b'\\').map_or(0, |i| i + 1);
    let mut st = [0u16; 8];
    let local_time: extern "system" fn(*mut u16) = unsafe { core::mem::transmute(k.local_time) };
    local_time(st.as_mut_ptr());
    let mut l = Line::new();
    let _ = l.write_str(core::str::from_utf8(&path[..cut]).unwrap_or(""));
    let _ = l.write_str("Play logs");
    let mut z = [0u8; LINE + 1];
    z[..l.n].copy_from_slice(&l.b[..l.n]);
    let create_dir: extern "system" fn(*const u8, u32) -> i32 = unsafe { core::mem::transmute(k.create_dir) };
    create_dir(z.as_ptr(), 0); // already there: fine
    let _ = write!(l, "\\{:04}-{:02}-{:02} {:02}-{:02}-{:02}.log", st[0], st[1], st[3], st[4], st[5], st[6]);
    let mut z = [0u8; LINE + 1];
    z[..l.n].copy_from_slice(&l.b[..l.n]);
    let create_file: extern "system" fn(*const u8, u32, u32, u32, u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute(k.create_file) };
    // GENERIC_WRITE, share read (I read it while you play), CREATE_ALWAYS, normal
    let h = create_file(z.as_ptr(), 0x4000_0000, 1, 0, 2, 0x80, 0);
    if h == 0 || h == 0xFFFF_FFFF {
        return false;
    }
    unsafe { FILE = h };
    let mut date = Line::new();
    let _ = write!(date, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}", st[0], st[1], st[3], st[4], st[5], st[6]);
    let d = core::str::from_utf8(date.text()).unwrap_or("?");
    rec().start(now_ms(), crate::VERSION, d, &mut out);
    // the settings block as racemod wrote it (which extras / values this game.exe has)
    let mut s = Line::new();
    stamp(&mut s, 0);
    let _ = s.write_str("HDR settings");
    for i in 0..34 {
        let _ = write!(s, " {:08x}", ru(SETTINGS + 4 * i));
    }
    out(s.done());
    // the writer: made once, here (never from DllMain, whose loader lock a new thread's start waits on)
    type Start = extern "system" fn(u32) -> u32;
    let create_thread: extern "system" fn(u32, u32, Start, u32, u32, *mut u32) -> u32 =
        unsafe { core::mem::transmute(k.create_thread) };
    create_thread(0, 0x1_0000, writer, 0, 0, core::ptr::null_mut()) != 0
}

/// everything in the ring to the file (the writer thread; at a clean exit the game's thread, the writer gone)
fn flush() {
    let h = unsafe { FILE };
    if h == 0 {
        return;
    }
    let write_file: extern "system" fn(u32, *const u8, u32, *mut u32, u32) -> i32 =
        unsafe { core::mem::transmute(kf().write_file) };
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF) };
    loop {
        let n = RB.drain(buf);
        if n == 0 {
            break;
        }
        let mut done = 0u32;
        write_file(h, buf.as_ptr(), n as u32, &mut done, 0);
    }
}

extern "system" fn writer(_: u32) -> u32 {
    let sleep: extern "system" fn(u32) = unsafe { core::mem::transmute(kf().sleep) };
    loop {
        sleep(WRITER_MS);
        flush();
    }
}

/// recording now
pub fn live() -> bool {
    unsafe { ST == 1 }
}

/// every step of the PLAYER's car (lib.rs cr_drive): starts the session the first time, then the timers
pub fn tick() {
    if !on() {
        return;
    }
    unsafe {
        if ST == 0 {
            ST = if begin() { 1 } else { 2 };
        }
    }
    if live() {
        rec().step(now_ms(), &Game, &mut out);
    }
}

/// an event line (police, ...)
pub fn ev(tag: &str, args: fmt::Arguments) {
    if live() {
        rec().event(now_ms(), tag, args, &mut out);
    }
}

/// a racer's / traffic car's decision flags after its brain
pub fn ai(car: u32, racer: bool, flags: u32) {
    if live() {
        let pos = [rf(car + 0xa18), rf(car + 0xa1c), rf(car + 0xa20)];
        let role = if racer { ROLE_RACER } else { ROLE_TRAFFIC };
        rec().ai(now_ms(), car, role, flags, pos, rf(car + 0x7f70), &mut out);
    }
}

/// F9 (lib.rs cr_key): a MARK + a beep
pub fn mark() {
    if live() {
        rec().mark(now_ms(), &Game, &mut out);
        if fn_ok(kf().beep) {
            let beep: extern "system" fn(u32) -> i32 = unsafe { core::mem::transmute(kf().beep) };
            beep(0); // MB_OK: the default sound, does not wait
        }
    }
}

/// DllMain, process detach = a CLEAN exit (a crash never gets here): the rest of the ring + EXIT, the file closed
pub fn exit() {
    if !live() {
        return;
    }
    rec().exit(now_ms(), RB.dropped.load(core::sync::atomic::Ordering::Relaxed), &mut out);
    flush();
    let close: extern "system" fn(u32) -> i32 = unsafe { core::mem::transmute(kf().close) };
    unsafe {
        close(FILE);
        FILE = 0;
        ST = 2;
    }
}

/// the game's font object hud + 0x154 (thiscall): line height for a scale 0x00470360, text draw 0x00470260 (x, y,
/// 0-terminated text, ARGB colour, scale, 0) - the developer overlay's own calls
type LineH = extern "thiscall" fn(u32, f32) -> f32;
type Text = extern "thiscall" fn(u32, f32, f32, *const u8, u32, f32, i32) -> f32;
/// the overlay's scale ([0x0056853c]) and yellow
const OV_SCALE: f32 = 0.525;
const OV_COLOUR: u32 = 0xFFFF_FF00;

/// the font has a picture for this byte (its width entry at font + 0x1FE6 + c x 2; crworld's has_glyph, live-proven)
fn has_glyph(font: u32, c: u8) -> bool {
    if !(0x20..0x7F).contains(&c) {
        return false;
    }
    let a = font + 0x1FE6 + c as u32 * 2;
    (rb(a) as u32 | (rb(a + 1) as u32) << 8) <= 0x400
}

/// racemod `rechud`: cr_overlay at the end of the developer overlay 0x00402630 (only while it shows: G hides it like
/// the stats) - the last event, one line under the overlay's last line, in its own font, size and colour
pub fn overlay(hud: u32) {
    if !live() || ru(S_HUD) != 1 || hud == 0 {
        return;
    }
    let font = hud + 0x154;
    let mut buf = [0u8; HUD_CHARS + 1];
    let g = |c: u8| has_glyph(font, c);
    hud_text(rec().last_ev.text(), &g, &mut buf);
    let lineh: LineH = unsafe { core::mem::transmute(0x0047_0360usize) };
    let text: Text = unsafe { core::mem::transmute(0x0047_0260usize) };
    let h = lineh(font, OV_SCALE);
    text(font, 0.0, h * hud_row(ru(PLAYER) != 0), buf.as_ptr(), OV_COLOUR, OV_SCALE, 0);
}

/// the game's memory as the recorder sees it
struct Game;

impl View for Game {
    fn you(&self) -> Option<You> {
        let car = ru(PLAYER);
        if !ok(car) {
            return None;
        }
        let (gear, eng) = match crate::find(car) {
            Some(i) => {
                let s = &crate::g().slots[i].st;
                (s.gear, s.eng)
            }
            None => (i32::MIN, 0.0),
        };
        Some(You { pos: [rf(car + 0xa18), rf(car + 0xa1c), rf(car + 0xa20)], kmh: rf(car + 0x7f70), gear, eng,
                   throttle: rf(car + 0x7f8c), brake: rf(car + 0x7f94), wanted: rf(WANTED), bar: ru(BAR),
                   arrest: rf(ARREST), dmg: rf(car + 0x7fd8) })
    }
    fn cars(&self, out: &mut [CarRec]) -> usize {
        let list = if ru(CL_LIST_VA) != 0 { CL_LIST_VA } else { MGR + 0x28 };
        let n = (ru(MGR + 0x128) as usize).min(1024);
        let mut k = 0;
        for i in 0..n {
            if k >= out.len() {
                break;
            }
            let c = ru(list + 4 * i as u32);
            if !ok(c) {
                continue;
            }
            out[k] = CarRec { id: c, role: ru(c + 0xc8c), state: ru(c + 0x1e74), prev: ru(c + 0x1e78),
                              pos: [rf(c + 0xa18), rf(c + 0xa1c), rf(c + 0xa20)], kmh: rf(c + 0x7f70) };
            k += 1;
        }
        k
    }
    fn ground(&self, x: f32, z: f32) -> f32 {
        let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.999);
        let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.999);
        let (c, r) = (fx as u32, fz as u32);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: u32, cc: u32| rf(HEIGHTS + 4 * (rr * 600 + cc));
        let a = at(r, c) * (1.0 - u) + at(r, c + 1) * u;
        let b = at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u;
        a * (1.0 - v) + b * v
    }
    fn road(&self, x: f32, z: f32) -> (u8, u8) {
        let col = (((x + 1200.0) * 0.25) as i32).clamp(0, 599) as u32;
        let row = (((1200.0 - z) * 0.25) as i32).clamp(0, 599) as u32;
        let rec = ROUTE_GRID + ROUTE_REC * (row * 600 + col);
        (rb(rec), rb(rec + ROUTE_MATERIAL))
    }
}
