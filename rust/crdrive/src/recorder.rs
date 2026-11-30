//! recorder.rs - the DEBUG RECORDER (player 2026-11-22: "maybe add a debugger in the Control Panel, and we can turn it
//! on or off, so you can see my gameplay better and know which function to add/change/delete?"; 2026-11-26: "continue
//! on making a super debugger so you know whats happening when i am playing").
//! Player's choices (modal 11-22): AI decisions; a car snapshot each second; your driving (2x/s); frame time + crashes
//! (a clean EXIT line, so a missing one = a crash -> read the dump); "AI reactions and car moving data on the edited
//! world landscape" (ground under each car, road or not, in the air, stuck spots); F9 marks the moment; log + a small
//! on-screen line (later, switchable: it shows in YouTube recordings).
//!
//! Lines are made on the game's thread into a RING (no file work there); a worker thread writes them to
//! `Play logs\<date> <time>.log` next to game.exe; a clean exit (DllMain detach) writes the rest + EXIT.
//! Pure core here (ring, line format, timers, snapshots, stuck spots, state changes); the glue at the end.
//!
//! Line format: `<seconds since start> <TAG> ...`, tags: HDR, YOU, SEC, CAR, STATE, STUCK, MOVED, HITCH, GAP, MARK,
//! POL (police.rs), AI (racer / traffic decisions), DROP (the ring was full), EXIT.

use core::cell::UnsafeCell;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicU32, Ordering};

/// the ring: 256 KB of text (~2 s of a worst case; the writer empties it 5x a second)
pub const RING: usize = 1 << 18;
/// one line at most (longer ones are cut, still ending in '\n')
pub const LINE: usize = 320;
/// your driving: every this many ms
pub const YOU_MS: u32 = 500;
/// the car snapshot + frame stats: every this many ms
pub const SEC_MS: u32 = 1000;
/// cars nearer than this (m) are in the snapshot, nearest first, at most SNAP_MAX
pub const SNAP_M: f32 = 250.0;
pub const SNAP_MAX: usize = 48;
/// a step gap this long (ms) is a hitch; this long or more is a GAP (pause, menu, loading)
pub const HITCH_MS: u32 = 60;
pub const GAP_MS: u32 = 1500;
/// a car slower than this (km/h) for this long (ms), not waiting (state 1) or wrecked (0): STUCK
pub const STUCK_KMH: f32 = 2.0;
pub const STUCK_MS: u32 = 5000;
/// cars remembered for state changes / stuck spots
pub const SLOTS: usize = 256;

/// car roles [car+0xc8c]
pub const ROLE_PLAYER: u32 = 0;
pub const ROLE_RACER: u32 = 1;
pub const ROLE_POLICE: u32 = 2;
pub const ROLE_TRAFFIC: u32 = 3;

pub fn role_name(r: u32) -> &'static str {
    match r {
        ROLE_PLAYER => "you",
        ROLE_RACER => "racer",
        ROLE_POLICE => "cop",
        ROLE_TRAFFIC => "traffic",
        _ => "?",
    }
}

// ---- one line

pub struct Line {
    pub b: [u8; LINE],
    pub n: usize,
}

impl Line {
    pub const fn new() -> Line {
        Line { b: [0; LINE], n: 0 }
    }
    pub fn clear(&mut self) {
        self.n = 0;
    }
    /// the text with its '\n'
    pub fn done(&mut self) -> &[u8] {
        if self.n == LINE {
            self.n = LINE - 1;
        }
        self.b[self.n] = b'\n';
        &self.b[..self.n + 1]
    }
    pub fn text(&self) -> &[u8] {
        &self.b[..self.n.min(LINE - 1)]
    }
}

impl Default for Line {
    fn default() -> Line {
        Line::new()
    }
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &c in s.as_bytes() {
            if self.n >= LINE - 1 {
                break;
            }
            // one record = one line: no newlines inside
            self.b[self.n] = if c == b'\n' || c == b'\r' { b' ' } else { c };
            self.n += 1;
        }
        Ok(())
    }
}

/// a float with `.1` digits (0..3), from 32-bit integer maths only: core's float formatting needs a 64-bit division
/// (__aulldiv) the DLL cannot link (no C runtime). Beyond +-2e9 / 10^digits: "big".
#[derive(Clone, Copy, Debug)]
pub struct F(pub f32, pub u8);

impl fmt::Display for F {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let d = self.1.min(3) as usize;
        let scale = [1u32, 10, 100, 1000][d];
        let v = self.0 * scale as f32;
        if v.is_nan() {
            return f.write_str("nan");
        }
        let neg = v < 0.0;
        let r = if neg { -v } else { v } + 0.5;
        if r >= 2.0e9 {
            return f.write_str(if neg { "-big" } else { "big" });
        }
        let n = r as u32;
        if neg && n != 0 {
            f.write_str("-")?;
        }
        if d == 0 {
            write!(f, "{n}")
        } else {
            write!(f, "{}.{:0w$}", n / scale, n % scale, w = d)
        }
    }
}

/// a position "x,y,z" with one decimal
#[derive(Clone, Copy, Debug)]
pub struct P(pub [f32; 3]);

impl fmt::Display for P {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{},{},{}", F(self.0[0], 1), F(self.0[1], 1), F(self.0[2], 1))
    }
}

/// "12.345": seconds since the start
pub fn stamp(l: &mut Line, ms: u32) {
    let _ = write!(l, "{}.{:03} ", ms / 1000, ms % 1000);
}

// ---- the ring: one writer (the game's thread), one reader (the file thread)

pub struct Ring {
    buf: UnsafeCell<[u8; RING]>,
    head: AtomicU32,
    tail: AtomicU32,
    pub dropped: AtomicU32,
}

// SAFETY: one producer writes only [head, tail + RING), one consumer reads only [tail, head); the indices are atomics
// published with Release / read with Acquire
unsafe impl Sync for Ring {}

impl Ring {
    pub const fn new() -> Ring {
        Ring { buf: UnsafeCell::new([0; RING]), head: AtomicU32::new(0), tail: AtomicU32::new(0),
               dropped: AtomicU32::new(0) }
    }

    /// the whole line or nothing (full: counted in `dropped`)
    pub fn push(&self, s: &[u8]) -> bool {
        let h = self.head.load(Ordering::Relaxed);
        let t = self.tail.load(Ordering::Acquire);
        let used = h.wrapping_sub(t) as usize;
        if s.len() > RING - used {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let buf = self.buf.get() as *mut u8;
        for (k, &c) in s.iter().enumerate() {
            // SAFETY: the slot is in the free part, which only this producer touches
            unsafe { *buf.add((h as usize).wrapping_add(k) % RING) = c };
        }
        self.head.store(h.wrapping_add(s.len() as u32), Ordering::Release);
        true
    }

    /// up to out.len() bytes, oldest first
    pub fn drain(&self, out: &mut [u8]) -> usize {
        let t = self.tail.load(Ordering::Relaxed);
        let h = self.head.load(Ordering::Acquire);
        let n = (h.wrapping_sub(t) as usize).min(out.len());
        let buf = self.buf.get() as *const u8;
        for (k, o) in out.iter_mut().take(n).enumerate() {
            // SAFETY: the slot is in the filled part, which only this consumer reads
            *o = unsafe { *buf.add((t as usize).wrapping_add(k) % RING) };
        }
        self.tail.store(t.wrapping_add(n as u32), Ordering::Release);
        n
    }

    pub fn used(&self) -> usize {
        self.head.load(Ordering::Acquire).wrapping_sub(self.tail.load(Ordering::Acquire)) as usize
    }
}

// ---- what the recorder reads of the game (the glue: memory; the tests: a fake)

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarRec {
    pub id: u32,
    pub role: u32,
    pub state: u32,
    /// the remembered state [+0x1e78] (the lightbar / busted search counts a remembered 4)
    pub prev: u32,
    pub pos: [f32; 3],
    pub kmh: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct You {
    pub pos: [f32; 3],
    pub kmh: f32,
    /// -1 R, 0 N, 1.. (crdrive's gearbox; i32::MIN = not ours)
    pub gear: i32,
    /// the engine's revs as crdrive shows them
    pub eng: f32,
    pub throttle: f32,
    pub brake: f32,
    /// the game's wanted meter [0x012d044c], the lightbar [0x012d0448], the arrest timer [0x012d0450]
    pub wanted: f32,
    pub bar: u32,
    pub arrest: f32,
    /// engine damage 0..1 [car+0x7fd8]
    pub dmg: f32,
}

pub trait View {
    /// the player's car (None: no car - menus)
    fn you(&self) -> Option<You>;
    /// every car in the game's list (the player's too); returns how many were written
    fn cars(&self, out: &mut [CarRec]) -> usize;
    /// the ground (height map) under x, z
    fn ground(&self, x: f32, z: f32) -> f32;
    /// the road grid at x, z: (kind, material) - kind 0 = no road
    fn road(&self, x: f32, z: f32) -> (u8, u8);
}

// ---- the recorder

#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    id: u32,
    role: u32,
    state: u32,
    prev: u32,
    /// slow since (ms, 0 = moving), and STUCK told
    slow_since: u32,
    told: bool,
    at: [f32; 3],
    /// the last AI decision flags (racer / traffic, lib.rs td_flags)
    ai: u32,
    seen: u32,
}

pub struct Rec {
    pub started: bool,
    t0: u32,
    last: u32,
    you_due: u32,
    sec_due: u32,
    steps: u32,
    worst: u32,
    hitches: u32,
    pub marks: u32,
    slots: [Slot; SLOTS],
    snap: [CarRec; SNAP_MAX * 6],
    pub l: Line,
    /// the last event (the on-screen line)
    pub last_ev: Line,
}

impl Default for Rec {
    fn default() -> Rec {
        Rec::NEW
    }
}

impl Rec {
    pub const NEW: Rec = Rec { started: false, t0: 0, last: 0, you_due: 0, sec_due: 0, steps: 0, worst: 0, hitches: 0,
                               marks: 0,
                               slots: [Slot { id: 0, role: 0, state: 0, prev: 0, slow_since: 0, told: false,
                                              at: [0.0; 3], ai: 0, seen: 0 }; SLOTS],
                               snap: [CarRec { id: 0, role: 0, state: 0, prev: 0, pos: [0.0; 3], kmh: 0.0 }; SNAP_MAX * 6],
                               l: Line::new(), last_ev: Line::new() };

    /// ms since the start
    pub fn t(&self, now: u32) -> u32 {
        now.wrapping_sub(self.t0)
    }

    /// the first line of a session
    pub fn start(&mut self, now: u32, version: u32, date: &str, out: &mut dyn FnMut(&[u8])) {
        // reset in place (a whole Rec::NEW is a 23 KB temporary: __chkstk, which the DLL cannot link)
        for s in self.slots.iter_mut() {
            *s = Slot::default();
        }
        self.steps = 0;
        self.worst = 0;
        self.hitches = 0;
        self.marks = 0;
        self.last_ev.clear();
        self.started = true;
        self.t0 = now;
        self.last = now;
        self.you_due = now;
        self.sec_due = now.wrapping_add(SEC_MS);
        self.l.clear();
        stamp(&mut self.l, 0);
        let _ = write!(self.l, "HDR City Racing RE debug recorder, crdrive v{version}, started {date}");
        out(self.l.done());
    }

    fn slot(&mut self, id: u32, now: u32) -> &mut Slot {
        let i = match self.slots.iter().position(|s| s.id == id) {
            Some(i) => i,
            None => {
                // a free one, else the longest unseen
                let i = self.slots.iter().position(|s| s.id == 0).unwrap_or_else(|| {
                    let mut best = 0;
                    for (k, s) in self.slots.iter().enumerate() {
                        if now.wrapping_sub(s.seen) > now.wrapping_sub(self.slots[best].seen) {
                            best = k;
                        }
                    }
                    best
                });
                self.slots[i] = Slot { id, ..Slot::default() };
                i
            }
        };
        self.slots[i].seen = now;
        &mut self.slots[i]
    }

    /// an event line from another module (police, AI); also the on-screen line
    pub fn event(&mut self, now: u32, tag: &str, args: fmt::Arguments, out: &mut dyn FnMut(&[u8])) {
        if !self.started {
            return;
        }
        self.l.clear();
        let t = self.t(now);
        stamp(&mut self.l, t);
        let _ = self.l.write_str(tag);
        let _ = self.l.write_str(" ");
        let _ = self.l.write_fmt(args);
        self.last_ev.clear();
        let _ = self.last_ev.write_str(tag);
        let _ = self.last_ev.write_str(" ");
        let _ = self.last_ev.write_fmt(args);
        out(self.l.done());
    }

    /// F9: a MARK (the player saw something); returns its number
    pub fn mark(&mut self, now: u32, view: &dyn View, out: &mut dyn FnMut(&[u8])) -> u32 {
        if !self.started {
            return 0;
        }
        self.marks += 1;
        let n = self.marks;
        let at = view.you().map_or([0.0; 3], |y| y.pos);
        self.event(now, "MARK", format_args!("#{n} at {} (F9)", P(at)), out);
        n
    }

    /// a racer's / traffic car's decision flags after its brain (lib.rs td_flags): a line when they change
    pub fn ai(&mut self, now: u32, car: u32, role: u32, flags: u32, pos: [f32; 3], kmh: f32, out: &mut dyn FnMut(&[u8])) {
        if !self.started {
            return;
        }
        let s = self.slot(car, now);
        let was = s.ai;
        if was == flags {
            return;
        }
        s.ai = flags;
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        let (na, nb) = (flag_text(was, &mut a), flag_text(flags, &mut b));
        let (ta, tb) = (core::str::from_utf8(&a[..na]).unwrap_or("?"), core::str::from_utf8(&b[..nb]).unwrap_or("?"));
        self.event(now, "AI", format_args!("{} {car:08x} {ta} -> {tb}  {} km/h at {}", role_name(role), F(kmh, 0), P(pos)),
                   out);
    }

    /// every player step (lib.rs cr_drive for the player's car): hitches, your driving, the snapshot
    pub fn step(&mut self, now: u32, view: &dyn View, out: &mut dyn FnMut(&[u8])) {
        if !self.started {
            return;
        }
        let gap = now.wrapping_sub(self.last);
        self.last = now;
        self.steps += 1;
        self.worst = self.worst.max(gap);
        let t = self.t(now);
        if gap >= GAP_MS {
            self.l.clear();
            stamp(&mut self.l, t);
            let _ = write!(self.l, "GAP {gap} ms (paused / menu / loading)");
            out(self.l.done());
            // timers restart after a pause
            self.you_due = now;
            self.sec_due = now.wrapping_add(SEC_MS);
            self.worst = 0;
            self.steps = 0;
        } else if gap >= HITCH_MS {
            self.hitches += 1;
            self.l.clear();
            stamp(&mut self.l, t);
            let _ = write!(self.l, "HITCH {gap} ms");
            out(self.l.done());
        }
        if now.wrapping_sub(self.you_due) < 0x8000_0000 {
            self.you_due = now.wrapping_add(YOU_MS);
            if let Some(y) = view.you() {
                let g = view.ground(y.pos[0], y.pos[2]);
                let (rk, rm) = view.road(y.pos[0], y.pos[2]);
                self.l.clear();
                stamp(&mut self.l, t);
                let _ = write!(self.l, "YOU {} km/h gear ", F(y.kmh, 1));
                let _ = match y.gear {
                    i32::MIN => self.l.write_str("-"),
                    -1 => self.l.write_str("R"),
                    0 => self.l.write_str("N"),
                    k => write!(self.l, "{k}"),
                };
                let _ = write!(self.l, " eng {} gas {} brake {} wanted {} bar {} arrest {} dmg {} at {} above ground {} \
                                        road {rk}/{rm}",
                               F(y.eng, 2), F(y.throttle, 2), F(y.brake, 2), F(y.wanted, 2), y.bar, F(y.arrest, 1),
                               F(y.dmg, 2), P(y.pos), F(y.pos[1] - g, 1));
                out(self.l.done());
            }
        }
        if now.wrapping_sub(self.sec_due) < 0x8000_0000 {
            self.sec_due = now.wrapping_add(SEC_MS);
            self.second(now, view, out);
        }
    }

    fn second(&mut self, now: u32, view: &dyn View, out: &mut dyn FnMut(&[u8])) {
        let t = self.t(now);
        self.l.clear();
        stamp(&mut self.l, t);
        let _ = write!(self.l, "SEC steps {} worst {} ms hitches {}", self.steps, self.worst, self.hitches);
        out(self.l.done());
        self.steps = 0;
        self.worst = 0;
        let me = view.you().map(|y| y.pos);
        // straight into the recorder's own buffer (a copy on the stack would be 10 KB: __chkstk)
        let n = view.cars(&mut self.snap);
        // every car: state changes + stuck spots; the near ones: a CAR line each
        let mut near: [(f32, usize); SNAP_MAX] = [(f32::MAX, 0); SNAP_MAX];
        let mut nn = 0usize;
        for k in 0..n {
            let c = &self.snap[k].clone();
            if c.role == ROLE_PLAYER || c.id == 0 {
                continue;
            }
            let d = me.map_or(f32::MAX, |m| {
                let (dx, dy, dz) = (c.pos[0] - m[0], c.pos[1] - m[1], c.pos[2] - m[2]);
                libm_sqrt(dx * dx + dy * dy + dz * dz)
            });
            self.changes(now, t, c, d, view, out);
            if d < SNAP_M {
                if nn < SNAP_MAX {
                    near[nn] = (d, k);
                    nn += 1;
                } else if let Some(w) = (0..SNAP_MAX).max_by(|&a, &b| near[a].0.total_cmp(&near[b].0)) {
                    if d < near[w].0 {
                        near[w] = (d, k);
                    }
                }
            }
        }
        near[..nn].sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for &(d, k) in &near[..nn] {
            let c = self.snap[k];
            let g = view.ground(c.pos[0], c.pos[2]);
            let (rk, rm) = view.road(c.pos[0], c.pos[2]);
            self.l.clear();
            stamp(&mut self.l, t);
            let _ = write!(self.l, "CAR {:08x} {} state {}/{} {} km/h {} m at {} above ground {} road {rk}/{rm}",
                           c.id, role_name(c.role), c.state, c.prev, F(c.kmh, 0), F(d, 0), P(c.pos), F(c.pos[1] - g, 1));
            out(self.l.done());
        }
    }

    /// STATE (any change of state / remembered state since the last second), STUCK / MOVED
    fn changes(&mut self, now: u32, t: u32, c: &CarRec, d: f32, view: &dyn View, out: &mut dyn FnMut(&[u8])) {
        let fresh = !self.slots.iter().any(|s| s.id == c.id);
        let s = *self.slot(c.id, now);
        let mut l = Line::new();
        if !fresh && (s.state != c.state || s.prev != c.prev || s.role != c.role) {
            stamp(&mut l, t);
            let _ = write!(l, "STATE {:08x} {} {}/{} -> {} {}/{}  {} m", c.id, role_name(c.role), s.state, s.prev,
                           role_name(c.role), c.state, c.prev, F(d, 0));
            if s.role != c.role {
                let _ = write!(l, " (was {})", role_name(s.role));
            }
            out(l.done());
        }
        let slow = c.kmh.abs() < STUCK_KMH && c.state != 1 && c.state != 0;
        let (mut since, mut told, mut at) = (s.slow_since, s.told, s.at);
        if slow {
            if since == 0 {
                since = now.max(1);
                at = c.pos;
            } else if !told && now.wrapping_sub(since) >= STUCK_MS {
                told = true;
                let g = view.ground(c.pos[0], c.pos[2]);
                let (rk, rm) = view.road(c.pos[0], c.pos[2]);
                l.clear();
                stamp(&mut l, t);
                let _ = write!(l, "STUCK {:08x} {} state {}/{} for {} s at {} above ground {} road {rk}/{rm}  {} m",
                               c.id, role_name(c.role), c.state, c.prev, now.wrapping_sub(since) / 1000, P(c.pos),
                               F(c.pos[1] - g, 1), F(d, 0));
                out(l.done());
            }
        } else {
            if told {
                l.clear();
                stamp(&mut l, t);
                let _ = write!(l, "MOVED {:08x} {} after {} s stuck at {}", c.id, role_name(c.role),
                               now.wrapping_sub(since) / 1000, P(at));
                out(l.done());
            }
            since = 0;
            told = false;
        }
        let s = self.slot(c.id, now);
        s.role = c.role;
        s.state = c.state;
        s.prev = c.prev;
        s.slow_since = since;
        s.told = told;
        s.at = at;
    }

    /// the last line of a clean session
    pub fn exit(&mut self, now: u32, dropped: u32, out: &mut dyn FnMut(&[u8])) {
        if !self.started {
            return;
        }
        self.l.clear();
        let t = self.t(now);
        stamp(&mut self.l, t);
        let _ = write!(self.l, "EXIT clean (marks {}, hitches {}, lines dropped {dropped})", self.marks, self.hitches);
        out(self.l.done());
        self.started = false;
    }
}

/// the AI flags as letters (lib.rs td_flags: 1 dodge, 2 brace, 4 around, 8 hold, 16 escape, 32 racer, 64 staying put
/// for a fast car (Y, 2026-11-28), why << 8)
pub fn flag_text(f: u32, out: &mut [u8; 16]) -> usize {
    let mut n = 0;
    // 2026-11-29: T turning around, P passing a dead queue, O backing out of someone's way, R rocking out
    for (bit, c) in [(1u32, b'D'), (2, b'B'), (4, b'A'), (8, b'H'), (16, b'E'), (64, b'Y'), (128, b'T'), (1 << 16, b'P'),
                     (1 << 17, b'O'), (1 << 18, b'R')] {
        if f & bit != 0 {
            out[n] = c;
            n += 1;
        }
    }
    let why = (f >> 8) & 0xff;
    if f & 8 != 0 && why != 0 {
        out[n] = b'0' + (why.min(9)) as u8;
        n += 1;
    }
    if n == 0 {
        out[0] = b'-';
        n = 1;
    }
    n
}

/// square root without std (Newton; enough for distances)
pub fn libm_sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut r = f32::from_bits((x.to_bits() >> 1) + 0x1fbd_1df5);
    for _ in 0..3 {
        r = 0.5 * (r + x / r);
    }
    r
}

/// the on-screen line (racemod `rechud`, player's modal 2026-11-26: "Last event line", "Top-left, under stats"): at most
/// this many characters of the last event
pub const HUD_CHARS: usize = 96;

/// its row under the developer overlay 0x00402630: 17 lines always, + 3 (wheels / engine / brakes) with a player car;
/// the overlay's line k sits at y = k x the font's line height (its y starts at -h and adds h before each line)
pub fn hud_row(player: bool) -> f32 {
    if player { 20.0 } else { 17.0 }
}

/// "REC  " + the last event ("REC  on" before the first one); a byte the font has no picture for becomes '-' (' ' when
/// '-' has none either) - the game's text draw 0x00470260 does not check and reads past its glyph table (it crashed
/// the World Editor 2026-11-12 on '~' / '@'); cut at HUD_CHARS and 0-terminated. Returns the length without the 0.
pub fn hud_text(ev: &[u8], glyph: &dyn Fn(u8) -> bool, out: &mut [u8; HUD_CHARS + 1]) -> usize {
    let head: &[u8] = if ev.is_empty() { b"REC  on" } else { b"REC  " };
    let dash = if glyph(b'-') { b'-' } else { b' ' };
    let mut n = 0;
    for &c in head.iter().chain(ev.iter()) {
        if n >= HUD_CHARS {
            break;
        }
        out[n] = if c == b' ' || glyph(c) { c } else { dash };
        n += 1;
    }
    out[n] = 0;
    n
}

#[cfg(all(not(test), target_arch = "x86"))]
#[path = "recorder_glue.rs"]
pub mod glue;
