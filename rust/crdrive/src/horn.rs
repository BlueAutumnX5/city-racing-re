//! H = YOUR car's horn, held as long as you hold H (player 2026-11-13: "use all of the shipped horns, and you make it
//! so all of it can loop cleanly. Just do it slow ... flawless. Then make 1 car with that 1 chosen horn"; a tap beeps
//! as long as pressed, at least MIN_TAP). Traffic keeps the game's own horn player and its rotation (shipped).
//!
//! Each horn is the game's own clip Hrn01..08 in three parts (horn_table.rs, made and QA'd by
//! investigations/2026-11-13-horn: horn_build -> horn_qa 56/56 -> horn_export): HEAD = the clip from the onset of its
//! longest press into its settled tone, LOOP = that steady tone rebuilt seamlessly, RELEASE = the press's real ending.
//! Letting go joins the release where its waves line up with what is playing (`release_offset`, the same rule as
//! horn_qa.release_join, checked against its renders in the tests).
//!
//! Playing: one 3D DirectSound buffer on the game's device, a RING the DLL keeps filled AHEAD of the play cursor
//! (`Player`: pure, simulated sample-for-sample in the tests); a let-go rewrites the ring from just past the device's
//! write cursor. The key's state comes from GetAsyncKeyState, found through the game's own LoadLibraryA /
//! GetProcAddress (the DLL imports nothing).

use crate::horn_table::{HornDef, FADE, HORNS, HORN_PCM};

/// the shortest beep (player 2026-11-13 modal: "Beep as long as pressed", at least 0.12 s)
pub const MIN_TAP: u32 = 2_646;
/// release spots within this of the best match, at most REL_K of them; of those the one whose crossfade dips least
pub const REL_NEAR: f64 = 0.05;
pub const REL_K: usize = 4;
/// the dip measure's window, 2 ms, stepped by half
const DIP_H: u32 = 44;
/// a press while the last one still sounds: the old sound fades out over this many samples (5 ms) under the new
pub const CUT: u32 = 110;
/// the ring: 0.5 s; kept written this far ahead of the play cursor (0.1 s: frames up to 10 / s never run dry)
pub const RING: u32 = 11_025;
pub const AHEAD: u32 = 2_205;
/// a let-go rewrites from this far past the device's write cursor (2 ms)
pub const SAFE: u32 = 44;
/// which horn each car model has (index = model 1..8, 0 = unknown); horn = 0..7 for Hrn01..08. Player 2026-11-13
/// modal "By character": the old cruiser the old low horn, the SUV the deep two-tone, small cars high beeps
pub static MODEL_HORN: [u8; 9] = [
    6, // unknown: Hrn07, the classic two-tone
    4, // 01 Galant S500     Hrn05 big two-tone, uneven (180 Hz)
    1, // 02 Clio NSX        Hrn02 high beep, steadier (415 Hz)
    3, // 03 Rover H1200     Hrn04 deep two-tone (186 Hz pair)
    2, // 04 Cosmo R200      Hrn03 bright two-tone (453 Hz)
    5, // 05 Thunder-1960    Hrn06 old single low tone (237 Hz)
    0, // 06 Accord Z8       Hrn01 small high buzzy beep (415 Hz)
    6, // 07 Alpha GRX8      Hrn07 classic two-tone (413 + 502 Hz)
    7, // 08 Uber Atom-2000  Hrn08 pure clear tone (320 Hz)
];

#[inline]
pub fn pcm(i: u32) -> f32 {
    let k = (i * 2) as usize;
    i16::from_le_bytes([HORN_PCM[k], HORN_PCM[k + 1]]) as f32
}

/// the stream of a held horn: HEAD, then the LOOP round and round
#[inline]
pub fn base(h: &HornDef, t: u32) -> f32 {
    if t < h.head_len { pcm(h.head + t) } else { pcm(h.lp + (t - h.head_len) % h.lp_len) }
}

#[inline]
fn rel(h: &HornDef, k: u32) -> f32 {
    if k < h.rel_len { pcm(h.rel + k) } else { 0.0 }
}

#[inline]
fn fade(h: &HornDef, k: u32) -> f32 {
    FADE[(h.fade + k) as usize]
}

/// SSE2 square root of a double (no_std has no libm)
#[inline]
fn sqrt64(x: f64) -> f64 {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::{_mm_cvtsd_f64, _mm_set_sd, _mm_sqrt_pd};
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::{_mm_cvtsd_f64, _mm_set_sd, _mm_sqrt_pd};
    unsafe { _mm_cvtsd_f64(_mm_sqrt_pd(_mm_set_sd(x))) }
}

/// how deep the crossfade of a release at t into release spot o dips: its lowest 2 ms level / the level of the
/// stretch round it (the stream's w before, the joint, the release's w after) - larger = shallower (horn_qa: hm.dip)
fn dip_ratio(h: &HornDef, t: u32, o: u32) -> f64 {
    let w = h.w;
    let j = |k: u32| (base(h, t + k) * (1.0 - fade(h, k)) + rel(h, o + k) * fade(h, k)) as f64;
    let mut ctx = 0.0f64;
    for k in 0..w {
        let a = base(h, t - w + k) as f64;
        let b = j(k);
        let c = rel(h, o + w + k) as f64;
        ctx += a * a + b * b + c * c;
    }
    let ctx = sqrt64(ctx / (3 * w) as f64);
    let mut lo = f64::MAX;
    let mut i = 0;
    while i + DIP_H <= w {
        let mut e = 0.0f64;
        for k in i..i + DIP_H {
            let v = j(k);
            e += v * v;
        }
        lo = lo.min(sqrt64(e / DIP_H as f64));
        i += DIP_H / 2;
    }
    lo / (ctx + 1e-9)
}

/// where the release joins a let-go at stream sample t (t >= w): the spots o in 0..=lead-w whose release[o..o+w]
/// matches the stream's next w samples (normalised correlation) within REL_NEAR of the best and are local peaks, the
/// best REL_K of them, and of those the one whose crossfade dips least. (lead - w) / 2 = on time.
pub fn release_offset(h: &HornDef, t: u32) -> u32 {
    // no score table (the DLL has no stack probes past 4 KB): one pass for the best score, a second that walks the
    // scores again with the previous / next at hand to find the peaks
    let n = h.lead - h.w + 1;
    let mut tt = 0.0f64;
    for k in 0..h.w {
        let v = base(h, t + k) as f64;
        tt += v * v;
    }
    let tt = sqrt64(tt);
    let score = |o: u32| {
        let (mut num, mut rr) = (0.0f64, 0.0f64);
        for k in 0..h.w {
            let r = rel(h, o + k) as f64;
            num += base(h, t + k) as f64 * r;
            rr += r * r;
        }
        num / (sqrt64(rr) * tt + 1e-9)
    };
    let mut best = f64::MIN;
    for o in 0..n {
        best = best.max(score(o));
    }
    // the near-best local peaks, best first (ties: the earlier spot, as Python's stable sort)
    let mut pick = [(f64::MIN, u32::MAX); REL_K];
    let (mut prev, mut cur) = (f64::MIN, score(0));
    for k in 0..n {
        let next = if k + 1 < n { score(k + 1) } else { f64::MIN };
        let peak = (k == 0 || cur >= prev) && (k == n - 1 || cur >= next);
        if peak && cur >= best - REL_NEAR {
            let mut i = REL_K;
            while i > 0 && (pick[i - 1].1 == u32::MAX || pick[i - 1].0 < cur) {
                i -= 1;
            }
            if i < REL_K {
                let mut j = REL_K - 1;
                while j > i {
                    pick[j] = pick[j - 1];
                    j -= 1;
                }
                pick[i] = (cur, k);
            }
        }
        prev = cur;
        cur = next;
    }
    let mut out = (f64::MIN, (h.lead - h.w) / 2);
    for &(_, o) in pick.iter().filter(|p| p.1 != u32::MAX) {
        let d = dip_ratio(h, t, o);
        if d > out.0 {
            out = (d, o);
        }
    }
    out.1
}

/// one press of a horn, in its own time (0 = the press)
#[derive(Clone, Copy)]
pub struct Voice {
    pub horn: u8,
    /// u32::MAX = still held
    pub rel_at: u32,
    pub rel_o: u32,
}

impl Voice {
    pub fn new(horn: u8) -> Voice {
        Voice { horn, rel_at: u32::MAX, rel_o: 0 }
    }
    pub fn def(&self) -> &'static HornDef {
        &HORNS[self.horn as usize]
    }
    /// let go at t (at least MIN_TAP); returns the release moment used
    pub fn release(&mut self, t: u32) -> u32 {
        if self.rel_at == u32::MAX {
            let t = t.max(MIN_TAP);
            self.rel_o = release_offset(self.def(), t);
            self.rel_at = t;
        }
        self.rel_at
    }
    pub fn sample(&self, t: u32) -> f32 {
        let h = self.def();
        if t < self.rel_at {
            return base(h, t);
        }
        let k = t - self.rel_at;
        if k < h.w {
            let f = fade(h, k);
            base(h, t) * (1.0 - f) + rel(h, self.rel_o + k) * f
        } else {
            rel(h, self.rel_o + k)
        }
    }
    /// the first sample after the release has ended (u32::MAX while held)
    pub fn end(&self) -> u32 {
        if self.rel_at == u32::MAX { u32::MAX } else { self.rel_at + self.def().rel_len - self.rel_o }
    }
}

/// to 16 bits, rounded half away from zero (no libm)
#[inline]
pub fn to_i16(x: f32) -> i16 {
    let r = if x >= 0.0 { (x + 0.5) as i32 } else { (x - 0.5) as i32 };
    r.clamp(-32768, 32767) as i16
}

/// a voice placed in the stream: it starts at `start`; `cut` = when a newer press took over (it fades out over CUT)
#[derive(Clone, Copy)]
pub struct Track {
    pub v: Voice,
    pub start: u32,
    pub cut: u32,
}

impl Track {
    fn sample(&self, t: u32) -> f32 {
        if t < self.start {
            return 0.0;
        }
        let s = self.v.sample(t - self.start);
        if t < self.cut { s } else if t - self.cut < CUT { s * (1.0 - (t - self.cut) as f32 / CUT as f32) } else { 0.0 }
    }
    fn end(&self) -> u32 {
        let e = self.v.end();
        let e = if e == u32::MAX { u32::MAX } else { self.start + e };
        e.min(self.cut.saturating_add(CUT))
    }
}

/// the ring player, free of DirectSound: stream time t (samples since the buffer started), the ring position of
/// the next write, and how far the device has played
pub struct Player {
    pub cur: Track,
    pub old: Option<Track>,
    /// the stream time / ring position of the next sample to write
    pub t_w: u32,
    pub wpos: u32,
    /// the stream time at the play cursor, and the cursor last seen
    pub t_play: u32,
    pub last_play: u32,
}

impl Player {
    /// a new press on a fresh buffer: the stream and the ring both start at 0
    pub fn new(horn: u8) -> Player {
        Player { cur: Track { v: Voice::new(horn), start: 0, cut: u32::MAX }, old: None, t_w: 0, wpos: 0, t_play: 0,
                 last_play: 0 }
    }
    pub fn sample(&self, t: u32) -> f32 {
        self.cur.sample(t) + self.old.map_or(0.0, |o| o.sample(t))
    }
    /// the device's play cursor moved to `play` (ring samples): the stream time follows; if it ran past what was
    /// written (a long hitch), writing resumes at the cursor
    pub fn advance(&mut self, play: u32) {
        self.t_play += (play + RING - self.last_play) % RING;
        self.last_play = play;
        if self.t_play > self.t_w {
            self.t_w = self.t_play;
            self.wpos = play;
        }
    }
    /// the earliest stream time that may still be rewritten: just past the device's write cursor
    pub fn safe(&self, play: u32, write: u32) -> u32 {
        self.t_play + (write + RING - play) % RING + SAFE
    }
    fn rewind(&mut self, t: u32) {
        if t < self.t_w {
            self.wpos = (self.wpos + RING - (self.t_w - t) % RING) % RING;
            self.t_w = t;
        }
    }
    /// H let go: the press releases at `safe` (or its MIN_TAP, if later); rewrites from there
    pub fn release(&mut self, safe: u32) {
        let c = &mut self.cur;
        let t = c.start + c.v.release(safe.saturating_sub(c.start));
        self.rewind(t);
    }
    /// H pressed again while the last press still sounds: a new press at `safe`, the old one fades out under it
    pub fn press(&mut self, horn: u8, safe: u32) {
        let mut old = self.cur;
        old.cut = old.cut.min(safe);
        self.old = Some(old);
        self.cur = Track { v: Voice::new(horn), start: safe, cut: u32::MAX };
        self.rewind(safe);
    }
    /// everything has sounded (the play cursor is past every voice's end)
    pub fn done(&self) -> bool {
        self.t_play >= self.cur.end().max(self.old.map_or(0, |o| o.end()))
    }
    /// the next samples to write, up to the stream time `upto`: fills `out` (at most its length) and returns the
    /// ring position they go to and how many; the caller writes them there (wrapping at RING)
    pub fn fill(&mut self, upto: u32, out: &mut [i16]) -> (u32, usize) {
        let pos = self.wpos;
        let n = (upto.saturating_sub(self.t_w) as usize).min(out.len());
        for (k, s) in out.iter_mut().take(n).enumerate() {
            *s = to_i16(self.sample(self.t_w + k as u32));
        }
        self.t_w += n as u32;
        self.wpos = (self.wpos + n as u32) % RING;
        if let Some(o) = self.old {
            if self.t_play >= o.end() {
                self.old = None;
            }
        }
        (pos, n)
    }
}

// ------------------------------------------------------------------------------------------- in the game (32-bit)

#[cfg(all(not(test), target_arch = "x86"))]
mod live {
    use super::*;
    use crate::{rf, ru};

    const AUDIO: u32 = 0x026B_70B8; // CAudioManager: +0 IDirectSound8
    const SOUND_ON: u32 = 0x012D_041C;
    const RUNNING: u32 = 0x0059_0448;
    const PLAYER: u32 = 0x012D_0C88;
    // the game's volume rule for a 3D voice (SetVol 0x0046b6e0, type 2): mB = -50 x (100 - a x b x vol / 1e4), the
    // horn's vol = 100 (PlayHorn 0x0046d3f0); its horns go through DirectMusic's synth path, measured 3.8-4.0 dB
    // quieter than a plain DirectSound buffer (engineloop) -> -400 mB here
    const VOL_A: u32 = 0x012D_048C;
    const VOL_B: u32 = 0x012D_0484;
    const DMUSIC_PATH_MB: i32 = -400;
    // the game's Hrn voices (min / max distance of the clip this horn came from): table +0x41ac, 8 bytes each
    const HRN_TABLE: u32 = 0x41ac;
    const V_MIN: u32 = 0x11c;
    const V_MAX: u32 = 0x120;
    const C_POS: u32 = 0xa18;
    const C_VEL: u32 = 0xc20;
    const QUIET_MS: u32 = 150;
    const IAT_LOADLIBRARYA: u32 = 0x0056_805C;
    const IAT_GETPROCADDRESS: u32 = 0x0056_8060;
    const VK_H: i32 = 0x48;

    // a 3D voice, with volume and position reads; no GLOBALFOCUS: quiet with the window's focus, like the game's
    const FLAGS: u32 = 0x10 | 0x20 | 0x80 | 0x1_0000 | 0x2_0000;
    const DS_CREATE: u32 = 3;
    const B_QI: u32 = 0;
    const B_RELEASE: u32 = 2;
    const B_GET_POS: u32 = 4;
    const B_GET_STATUS: u32 = 9;
    const B_LOCK: u32 = 11;
    const B_PLAY: u32 = 12;
    const B_SET_POS: u32 = 13;
    const B_SET_VOLUME: u32 = 15;
    const B_STOP: u32 = 18;
    const B_UNLOCK: u32 = 19;
    const B_RESTORE: u32 = 20;
    const D3_SET_MAX: u32 = 16;
    const D3_SET_MIN: u32 = 17;
    const D3_SET_POS: u32 = 19;
    const D3_SET_VEL: u32 = 20;
    const IMMEDIATE: u32 = 0;
    static IID_DS3DBUFFER: [u32; 4] = [0x279A_FA86, 0x11CE_4981, 0x2000_21A5, 0x60E5_0BAF];

    #[repr(C, packed(2))]
    struct WaveFormat {
        tag: u16,
        channels: u16,
        rate: u32,
        bytes_per_sec: u32,
        align: u16,
        bits: u16,
        extra: u16,
    }
    #[repr(C)]
    struct BufferDesc {
        size: u32,
        flags: u32,
        bytes: u32,
        reserved: u32,
        format: *const WaveFormat,
        algorithm: [u32; 4],
    }
    static FORMAT: WaveFormat = WaveFormat { tag: 1, channels: 1, rate: 22_050, bytes_per_sec: 44_100, align: 2,
                                             bits: 16, extra: 0 };

    fn method(obj: u32, slot: u32) -> usize {
        ru(ru(obj) + 4 * slot) as usize
    }
    fn call1(obj: u32, slot: u32) -> i32 {
        let f: extern "system" fn(u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj)
    }
    fn call_u(obj: u32, slot: u32, a: u32) -> i32 {
        let f: extern "system" fn(u32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, a)
    }
    fn call_f(obj: u32, slot: u32, a: f32) -> i32 {
        let f: extern "system" fn(u32, f32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, a, IMMEDIATE)
    }
    fn call_v3(obj: u32, slot: u32, a: u32) -> i32 {
        let f: extern "system" fn(u32, f32, f32, f32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, rf(a), rf(a + 4), rf(a + 8), IMMEDIATE)
    }

    fn now_ms() -> u32 {
        ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32
    }

    struct Live {
        ds: u32,
        buf: u32,
        b3: u32,
        playing: bool,
        held: bool,
        player: Option<Player>,
        last_tick: u32,
        key: u32, // GetAsyncKeyState, 0 = not found yet, 1 = not found at all
        chunk: [i16; CHUNK], // the samples on their way to the ring (static: the DLL has no stack probes past 4 KB)
    }
    const CHUNK: usize = 2_048;
    static mut L: Live = Live { ds: 0, buf: 0, b3: 0, playing: false, held: false, player: None, last_tick: 0, key: 0,
                                chunk: [0; CHUNK] };
    #[allow(static_mut_refs)]
    fn l() -> &'static mut Live {
        unsafe { &mut *core::ptr::addr_of_mut!(L) }
    }

    /// is H down (GetAsyncKeyState through the game's LoadLibraryA / GetProcAddress); None = no way to tell
    fn h_down(s: &mut Live) -> Option<bool> {
        if s.key == 0 {
            s.key = 1;
            let ll: extern "system" fn(*const u8) -> u32 = unsafe { core::mem::transmute(ru(IAT_LOADLIBRARYA) as usize) };
            let gpa: extern "system" fn(u32, *const u8) -> u32 =
                unsafe { core::mem::transmute(ru(IAT_GETPROCADDRESS) as usize) };
            let user32 = ll(b"user32.dll\0".as_ptr());
            if user32 != 0 {
                let f = gpa(user32, b"GetAsyncKeyState\0".as_ptr());
                if f != 0 {
                    s.key = f;
                }
            }
        }
        if s.key <= 1 {
            return None;
        }
        let f: extern "system" fn(i32) -> i16 = unsafe { core::mem::transmute(s.key as usize) };
        Some(f(VK_H) as u16 & 0x8000 != 0)
    }

    fn make(s: &mut Live, ds: u32) -> bool {
        let desc = BufferDesc { size: core::mem::size_of::<BufferDesc>() as u32, flags: FLAGS, bytes: RING * 2,
                                reserved: 0, format: &FORMAT, algorithm: [0; 4] };
        let create: extern "system" fn(u32, *const BufferDesc, *mut u32, u32) -> i32 =
            unsafe { core::mem::transmute(method(ds, DS_CREATE)) };
        let mut buf = 0u32;
        if create(ds, &desc, &mut buf, 0) < 0 || buf == 0 {
            return false;
        }
        let qi: extern "system" fn(u32, *const u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(buf, B_QI)) };
        let mut b3 = 0u32;
        if qi(buf, IID_DS3DBUFFER.as_ptr(), &mut b3) < 0 || b3 == 0 {
            call1(buf, B_RELEASE);
            return false;
        }
        s.ds = ds;
        s.buf = buf;
        s.b3 = b3;
        true
    }

    /// write `n` samples to ring position `pos` (wrapping)
    fn put(buf: u32, pos: u32, data: &[i16]) -> bool {
        type Lock = extern "system" fn(u32, u32, u32, *mut *mut u8, *mut u32, *mut *mut u8, *mut u32, u32) -> i32;
        type Unlock = extern "system" fn(u32, *mut u8, u32, *mut u8, u32) -> i32;
        let lock: Lock = unsafe { core::mem::transmute(method(buf, B_LOCK)) };
        let unlock: Unlock = unsafe { core::mem::transmute(method(buf, B_UNLOCK)) };
        let (mut p1, mut n1, mut p2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if data.is_empty() {
            return true;
        }
        if lock(buf, pos * 2, data.len() as u32 * 2, &mut p1, &mut n1, &mut p2, &mut n2, 0) < 0 || p1.is_null() {
            return false;
        }
        let a = (n1 as usize / 2).min(data.len());
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), p1 as *mut i16, a) };
        if !p2.is_null() {
            let b = (n2 as usize / 2).min(data.len() - a);
            unsafe { core::ptr::copy_nonoverlapping(data.as_ptr().add(a), p2 as *mut i16, b) };
        }
        unlock(buf, p1, n1, p2, n2);
        true
    }

    fn cursors(buf: u32) -> Option<(u32, u32)> {
        let f: extern "system" fn(u32, *mut u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(buf, B_GET_POS)) };
        let (mut p, mut w) = (0u32, 0u32);
        if f(buf, &mut p, &mut w) < 0 {
            return None;
        }
        Some(((p / 2) % RING, (w / 2) % RING))
    }

    fn stop(s: &mut Live) {
        if s.playing {
            call1(s.buf, B_STOP);
            s.playing = false;
        }
        s.player = None;
        s.held = false;
    }

    /// the game's horn voice of this clip: its min / max distance (fallback: the game's usual 3D voice numbers)
    fn distances(horn: u8) -> (f32, f32) {
        let v = ru(AUDIO + HRN_TABLE + 8 * horn as u32);
        if v == 0 {
            return (5.0, 300.0);
        }
        let (a, b) = (rf(v + V_MIN), rf(v + V_MAX));
        if a > 0.0 && b > a && b < 1.0e6 { (a, b) } else { (5.0, 300.0) }
    }

    fn volume_mb() -> i32 {
        let a = ru(VOL_A) as f32;
        let b = ru(VOL_B) as f32;
        let v = -50.0 * (100.0 - a * b * 100.0 * 0.0001);
        (v as i32 + DMUSIC_PATH_MB).clamp(-10_000, 0)
    }

    /// H pressed (keydown door, not auto-repeat, not paused): your car's horn starts; false = could not (the caller
    /// falls back to the game's own honk)
    pub fn press(model: u32) -> bool {
        let s = l();
        let ds = if ru(SOUND_ON) != 0 { ru(AUDIO) } else { 0 };
        if ds == 0 {
            return true; // sound off: nothing to hear either way
        }
        if ds != s.ds || s.buf == 0 {
            s.playing = false;
            s.player = None;
            if !make(s, ds) {
                s.ds = 0;
                return false;
            }
        }
        let horn = MODEL_HORN[(model as usize).min(8)];
        let (mn, mx) = distances(horn);
        call_f(s.b3, D3_SET_MIN, mn);
        call_f(s.b3, D3_SET_MAX, mx);
        s.last_tick = now_ms();
        let still = if s.playing && s.player.is_some() { cursors(s.buf) } else { None };
        if let (Some((play, write)), Some(p)) = (still, s.player.as_mut()) {
            // the last press still sounds: the new one takes over just past the write cursor
            p.advance(play);
            let t = p.safe(play, write);
            p.press(horn, t);
        } else {
            let mut st = 0u32;
            let status: extern "system" fn(u32, *mut u32) -> i32 =
                unsafe { core::mem::transmute(method(s.buf, B_GET_STATUS)) };
            if status(s.buf, &mut st) >= 0 && st & 2 != 0 && call1(s.buf, B_RESTORE) < 0 {
                return false; // DSBSTATUS_BUFFERLOST and no way back
            }
            call1(s.buf, B_STOP);
            s.playing = false;
            call_u(s.buf, B_SET_POS, 0);
            // silence round the whole ring, then the press from 0
            s.chunk = [0; CHUNK];
            let mut at = 0;
            while at < RING {
                let n = (RING - at).min(CHUNK as u32);
                if !put(s.buf, at, &s.chunk[..n as usize]) {
                    return false;
                }
                at += n;
            }
            let mut p = Player::new(horn);
            loop {
                let (pos, n) = p.fill(AHEAD, &mut s.chunk);
                if n == 0 {
                    break;
                }
                if !put(s.buf, pos, &s.chunk[..n]) {
                    return false;
                }
            }
            s.player = Some(p);
        }
        s.held = true;
        follow(s);
        if !s.playing {
            let play: extern "system" fn(u32, u32, u32, u32) -> i32 =
                unsafe { core::mem::transmute(method(s.buf, B_PLAY)) };
            s.playing = play(s.buf, 0, 0, 1) >= 0; // DSBPLAY_LOOPING: the ring
        }
        if !s.playing {
            s.player = None;
        }
        s.playing
    }

    /// the voice at your car, at the game's horn volume
    fn follow(s: &mut Live) {
        let car = ru(PLAYER);
        if car != 0 {
            call_v3(s.b3, D3_SET_POS, car + C_POS);
            call_v3(s.b3, D3_SET_VEL, car + C_VEL);
        }
        call_u(s.buf, B_SET_VOLUME, volume_mb() as u32);
    }

    /// every frame (the player's engine-sound door and the HUD): follow the car, top the ring up, let go on key-up
    pub fn tick() {
        let s = l();
        if s.player.is_none() {
            return;
        }
        if ru(RUNNING) == 0 || ru(SOUND_ON) == 0 {
            stop(s);
            return;
        }
        s.last_tick = now_ms();
        let Some((play, write)) = cursors(s.buf) else {
            stop(s);
            return;
        };
        let up = s.held && h_down(s) != Some(true);
        if up {
            s.held = false;
        }
        let buf = s.buf;
        let done = {
            let Some(p) = s.player.as_mut() else { return };
            p.advance(play);
            if up {
                let t = p.safe(play, write);
                p.release(t);
            }
            if !p.done() {
                loop {
                    let (pos, n) = p.fill(p.t_play + AHEAD, &mut s.chunk);
                    if n == 0 || !put(buf, pos, &s.chunk[..n]) {
                        break;
                    }
                }
            }
            p.done()
        };
        if done {
            stop(s);
            return;
        }
        follow(s);
    }

    /// Esc / the pause menu: quiet now
    pub fn off() {
        stop(l());
    }

    /// from the draw doors: no frame tick for a while (menus, loading) = quiet
    pub fn watchdog() {
        let s = l();
        if s.playing && now_ms().wrapping_sub(s.last_tick) > QUIET_MS {
            stop(s);
        }
    }
}

#[cfg(all(not(test), target_arch = "x86"))]
pub use live::{off, press, tick, watchdog};

#[cfg(any(test, not(target_arch = "x86")))]
pub fn press(_model: u32) -> bool {
    true
}
#[cfg(any(test, not(target_arch = "x86")))]
pub fn tick() {}
#[cfg(any(test, not(target_arch = "x86")))]
pub fn off() {}
#[cfg(any(test, not(target_arch = "x86")))]
pub fn watchdog() {}

/// the shipped one-shot honk (the traffic's own call): the fallback when the held horn cannot play
#[cfg(all(not(test), target_arch = "x86"))]
pub fn honk(car: u32) {
    const AUDIO: u32 = 0x026B_70B8; // CAudioManager
    const PLAY_HORN: u32 = 0x0046_D3F0;
    if car == 0 {
        return;
    }
    type Play = extern "thiscall" fn(u32, u32) -> u32;
    let play: Play = unsafe { core::mem::transmute(PLAY_HORN as usize) };
    play(AUDIO, car); // the game checks "sound on", the clip and the distance itself
}

#[cfg(any(test, not(target_arch = "x86")))]
pub fn honk(_car: u32) {}

#[cfg(test)]
mod t {
    use super::*;

    fn refs() -> Vec<(u8, u32, u32, Vec<i16>)> {
        let b: &[u8] = include_bytes!("../testdata/horn_ref.bin");
        let u = |k: usize| u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
        let mut out = vec![];
        let mut k = 4;
        for _ in 0..u(0) {
            let (n, t, o, len) = (u(k), u(k + 4), u(k + 8), u(k + 12) as usize);
            k += 16;
            let seg = (0..len).map(|i| i16::from_le_bytes([b[k + 2 * i], b[k + 2 * i + 1]])).collect();
            k += 2 * len;
            out.push((n as u8, t, o, seg));
        }
        out
    }

    #[test]
    fn releases_match_the_python_reference() {
        // horn_export rendered 6 presses per horn (0.05 -> the 0.12 s minimum, 0.3 .. 4.7 s) with horn_qa's rule
        let r = refs();
        assert_eq!(r.len(), 48);
        for (n, t, o, seg) in r {
            let mut v = Voice::new(n);
            let used = v.release(t);
            assert_eq!(used, t, "Hrn{:02} release moment", n + 1);
            assert_eq!(v.rel_o, o, "Hrn{:02} at {}: release spot", n + 1, t);
            let w = HORNS[n as usize].w;
            assert_eq!(v.end() - (t - w), seg.len() as u32, "Hrn{:02}: release length", n + 1);
            for (k, &e) in seg.iter().enumerate() {
                let got = to_i16(v.sample(t - w + k as u32));
                assert!((got as i32 - e as i32).abs() <= 1, "Hrn{:02} at {} + {}: {} vs {}", n + 1, t, k, got, e);
            }
        }
    }

    #[test]
    fn a_held_horn_is_its_head_then_its_loop_round_and_round() {
        for h in HORNS.iter() {
            assert_eq!(base(h, 0), pcm(h.head));
            assert_eq!(base(h, h.head_len), pcm(h.lp));
            assert_eq!(base(h, h.head_len + h.lp_len), pcm(h.lp)); // round again
            assert_eq!(base(h, h.head_len + 3 * h.lp_len + 7), pcm(h.lp + 7));
            assert!(h.lead > h.w && h.lead - h.w + 1 <= 1024 && h.w <= 400);
        }
    }

    #[test]
    fn each_car_its_own_horn_as_the_player_chose() {
        use crate::model::MODELS;
        let want = [("Galant", 5), ("Clio", 2), ("Rover", 4), ("Cosmo", 3), ("Thunder", 6), ("Accord", 1), ("Alpha", 7),
                    ("Uber", 8)];
        let mut used = [false; 8];
        for (m, (name, hrn)) in want.iter().enumerate() {
            assert!(MODELS[m + 1].name.contains(name), "model {} is {}", m + 1, MODELS[m + 1].name);
            assert_eq!(MODEL_HORN[m + 1] + 1, *hrn, "{} -> Hrn{:02}", name, hrn);
            assert!(!used[*hrn as usize - 1], "Hrn{:02} twice", hrn);
            used[*hrn as usize - 1] = true;
        }
        assert!(used.iter().all(|&u| u), "every shipped horn on a car");
    }

    #[test]
    fn a_tap_lasts_at_least_min_tap() {
        let mut v = Voice::new(6);
        assert_eq!(v.release(100), MIN_TAP);
        assert_eq!(v.release(9_999), MIN_TAP); // released once
    }

    /// a simulated DirectSound ring: the play cursor moves by frame times, the write cursor runs WC ahead; each tick
    /// runs the player as the DLL does. What the cursor plays must be, sample for sample, the stream of the release
    /// moment that was used (and of the second press), and nothing it already played is ever rewritten.
    fn simulate(horn: u8, frames: &[u32], release_at_frame: usize, repress: Option<(usize, u8)>)
                -> (Vec<i16>, Player, Option<Track>) {
        const WC: u32 = 660; // the write cursor ~30 ms past the play cursor
        let mut ring = vec![0i16; RING as usize];
        let mut p = Player::new(horn);
        let mut chunk = [0i16; 2_048];
        let mut wrote = |p: &mut Player, ring: &mut Vec<i16>| loop {
            let (pos, n) = p.fill(p.t_play + AHEAD, &mut chunk);
            if n == 0 {
                break;
            }
            for k in 0..n {
                ring[((pos as usize) + k) % RING as usize] = chunk[k];
            }
        };
        wrote(&mut p, &mut ring);
        let mut played = vec![];
        let mut play = 0u32;
        let mut snapshot = None;
        for (f, &dt) in frames.iter().enumerate() {
            for _ in 0..dt {
                played.push(ring[play as usize]);
                play = (play + 1) % RING;
            }
            p.advance(play);
            // nothing between the play and the write cursor may change from here on: the player's rewrites start
            // at `safe`, past the write cursor
            let write = (play + WC) % RING;
            if f == release_at_frame {
                let t = p.safe(play, write);
                p.release(t);
            }
            if let Some((rf, h2)) = repress {
                if f == rf {
                    let t = p.safe(play, write);
                    p.press(h2, t);
                    snapshot = p.old;
                }
            }
            wrote(&mut p, &mut ring);
            if p.done() {
                break;
            }
        }
        (played, p, snapshot)
    }

    #[test]
    fn the_ring_plays_exactly_the_stream_of_the_release_used() {
        let mut seed = 0x1234_5678u32;
        let mut rnd = |m: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % m
        };
        for horn in 0..8u8 {
            for _ in 0..6 {
                // frames of 4..40 ms (25..250 fps), the key let go somewhere in the first 3 s
                let frames: Vec<u32> = (0..900).map(|_| 88 + rnd(800)).collect();
                let rel_f = rnd(150) as usize;
                let (played, p, _) = simulate(horn, &frames, rel_f, None);
                let v = p.cur.v;
                assert!(v.rel_at != u32::MAX && v.rel_at >= MIN_TAP);
                assert!(p.done(), "Hrn{:02}: the release ends", horn + 1);
                for (t, &s) in played.iter().enumerate() {
                    let want = if (t as u32) < v.end() { to_i16(v.sample(t as u32)) } else { 0 };
                    assert_eq!(s, want, "Hrn{:02} sample {} (release at {})", horn + 1, t, v.rel_at);
                }
            }
        }
    }

    #[test]
    fn a_new_press_during_the_release_takes_over_smoothly() {
        // let go at frame 40, press again (another horn) at frame 42 - inside the old release - and never let go
        let frames = vec![300u32; 200];
        let (played, p, old) = simulate(6, &frames, 40, Some((42, 3)));
        let old = old.expect("the first press was still sounding");
        let start = p.cur.start;
        assert!(start > 0 && p.cur.v.rel_at == u32::MAX, "the second press took over and is still held");
        assert!(old.v.rel_at != u32::MAX && old.cut == start, "the first press was let go, then cut by the second");
        for (t, &s) in played.iter().enumerate() {
            let want = to_i16(old.sample(t as u32) + p.cur.sample(t as u32));
            assert_eq!(s, want, "sample {}", t);
        }
        // the takeover is no click: no sample-to-sample step there bigger than inside the horns themselves
        let step = |a: &[i16]| a.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
        let around = step(&played[start as usize - 200..start as usize + 200]);
        let inside = step(&played[1_000..start as usize - 1_000]);
        assert!(around <= inside * 12 / 10, "takeover step {} vs the horn's own {}", around, inside);
    }

    #[test]
    fn a_long_hitch_resumes_at_the_cursor() {
        let mut p = Player::new(0);
        let mut chunk = [0i16; 2_048];
        let _ = p.fill(AHEAD, &mut chunk);
        p.advance(5_000); // the cursor ran past everything written
        assert_eq!((p.t_w, p.wpos, p.t_play), (5_000, 5_000, 5_000));
        let (pos, n) = p.fill(p.t_play + AHEAD, &mut chunk);
        assert_eq!((pos, n), (5_000, 2_048));
        assert_eq!(chunk[0], to_i16(p.sample(5_000)));
    }
}
