//! Each police car its OWN siren, following it (audio Stage 3; the player's modal 2026-11-22: "sirens = EACH POLICE CAR
//! ITS OWN, following it (Hrn10/11, random pitch per loop as original)"; built 2026-11-28).
//!
//! The game (PlayHorn 0x0046d3f0, police branch): ONE siren voice for all police. The chase brain asks for it every frame
//! of state 4 while the car holds no horn handle [car+0x7ff8] (0x0043d5b2..0x0043d5c8); the first car to ask while the
//! voice is silent gets it - position + velocity set ONCE at the start (it never followed the car), only within 50 m
//! ([0x00568f58]), pitch = the clip's rate x (rand() % 101 x 0.005 + 0.65) ([0x005682fc], [0x005697ec]), Hrn10 / Hrn11
//! in turn (slot +0x4494 9 <-> 10), each clip ~2.5 s of siren then ~1.8 s of silence, the next play once it ended.
//!
//! Now (racemod `sirens`: the call at 0x0043d5c0 -> cr_siren(car), which answers 0 so the brain asks again next frame):
//! every chasing police car gets its own pair of voices - the same clips (Hrn10 / Hrn11 decoded offline with Windows'
//! ACM: sirens.pcm, investigations\2026-11-28-sirens), the same rhythm and pitch rule (the game's own rand()), its
//! position + velocity every frame (DirectSound's Doppler does the rest), heard to RANGE m (the player's 300 m hearing
//! range; faded over the last RANGE_FADE m), faded in on the first ask and out when the car stops asking (chase over,
//! wrecked, removed).
//! Pure: `Bank` decides (tests below); `glue` (the game build only) owns the DirectSound buffers.

pub const RATE: u32 = 22_050;
/// (first sample, samples) of Hrn10 and Hrn11 in SIREN_PCM (siren_build.py)
pub const CLIPS: [(u32, u32); 2] = [(0, 96_192), (96_192, 96_192)];
#[cfg(all(not(test), target_arch = "x86"))]
pub static SIREN_PCM: &[u8; 384_768] = include_bytes!("sirens.pcm");
/// police cars with a siren at once (the game holds up to 20 police: racemod POLICE_MAX_RANGE)
pub const MAX: usize = 20;
/// the brain asks every frame of its chase; no ask for this long = it stopped
pub const HOLD_MS: u32 = 500;
pub const FADE_IN_S: f32 = 0.15;
pub const FADE_OUT_S: f32 = 0.6;
/// heard to this far from the camera (the player's 300 m), fading out over the last RANGE_FADE m
pub const RANGE: f32 = 300.0;
pub const RANGE_FADE: f32 = 50.0;
/// the game's pitch rule: rate x (PITCH_LO + rand() % 101 x PITCH_STEP)
pub const PITCH_LO: f32 = 0.65;
pub const PITCH_STEP: f32 = 0.005;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Siren {
    /// the police car (0 = free slot)
    pub car: u32,
    pub asked_ms: u32,
    /// 0..1: fades in while asked, out when not
    pub fade: f32,
    /// the clip that plays next (0 = Hrn10, 1 = Hrn11) and the one sounding now
    pub next: u8,
    pub sounding: Option<u8>,
    pub freq: u32,
    /// fade x the range gain: what the voice is set to (0..1)
    pub gain: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// nothing new (an active voice is still followed by the glue: position, velocity, volume)
    Keep,
    /// play clip `clip` from its start at `freq`, once
    Start { clip: u8, freq: u32 },
    /// silence the slot's voices; the slot is free again
    Free,
}

pub struct Bank {
    pub s: [Siren; MAX],
    /// the CRT's rand() state (the game's own generator: x 214013 + 2531011, bits 16..30)
    pub seed: u32,
}

pub fn range_gain(d: f32) -> f32 {
    if d >= RANGE {
        0.0
    } else if d <= RANGE - RANGE_FADE {
        1.0
    } else {
        (RANGE - d) / RANGE_FADE
    }
}

impl Bank {
    pub const fn new() -> Self {
        Bank { s: [Siren { car: 0, asked_ms: 0, fade: 0.0, next: 0, sounding: None, freq: 0, gain: 0.0 }; MAX], seed: 1 }
    }

    pub fn rand(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.seed >> 16) & 0x7fff
    }

    /// the game's pitch for one play
    pub fn pitch(&mut self) -> u32 {
        (RATE as f32 * (PITCH_LO + (self.rand() % 101) as f32 * PITCH_STEP)) as u32
    }

    /// the chase brain asks for `car`'s siren (every frame of its chase)
    pub fn ask(&mut self, car: u32, now: u32) {
        if car == 0 {
            return;
        }
        if let Some(x) = self.s.iter_mut().find(|x| x.car == car) {
            x.asked_ms = now;
            return;
        }
        // a new car: a free slot (none free = the table is full of sirens; it waits)
        let first = (self.rand() & 1) as u8;
        if let Some(x) = self.s.iter_mut().find(|x| x.car == 0) {
            *x = Siren { car, asked_ms: now, fade: 0.0, next: first, sounding: None, freq: 0, gain: 0.0 };
        }
    }

    /// one frame: `dist(car)` = its distance to the listener while it is alive (None = gone), `playing(slot)` = its
    /// voice still sounds. Writes what the glue must do per slot
    pub fn frame(&mut self, now: u32, dt: f32, dist: &dyn Fn(u32) -> Option<f32>, playing: &dyn Fn(usize) -> bool,
                 out: &mut [Act; MAX]) {
        for i in 0..MAX {
            out[i] = Act::Keep;
            let car = self.s[i].car;
            if car == 0 {
                continue;
            }
            let Some(d) = dist(car) else {
                // gone (removed, wrecked into a non-police car): silent at once
                self.s[i] = Siren::default();
                out[i] = Act::Free;
                continue;
            };
            let asked = now.wrapping_sub(self.s[i].asked_ms) <= HOLD_MS;
            let x = &mut self.s[i];
            x.fade = if asked {
                (x.fade + dt / FADE_IN_S).min(1.0)
            } else {
                (x.fade - dt / FADE_OUT_S).max(0.0)
            };
            x.gain = x.fade * range_gain(d);
            if x.sounding.is_some() && !playing(i) {
                x.sounding = None; // the clip ended (its silence included): the next may start
            }
            if !asked && x.fade <= 0.0 {
                self.s[i] = Siren::default();
                out[i] = Act::Free;
                continue;
            }
            if asked && x.sounding.is_none() && d < RANGE {
                let clip = x.next;
                x.next ^= 1;
                x.sounding = Some(clip);
                let f = self.pitch();
                self.s[i].freq = f;
                out[i] = Act::Start { clip, freq: f };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// a fake voice per slot: sounds for len / freq seconds after a Start
    struct Voices {
        until: [f32; MAX],
    }

    fn run(bank: &mut Bank, v: &mut Voices, t: &mut f32, secs: f32, asks: &[u32], dist: &dyn Fn(u32) -> Option<f32>,
           log: &mut Vec<(f32, usize, Act)>) {
        let end = *t + secs;
        while *t < end {
            let now = (*t * 1000.0) as u32;
            for &c in asks {
                bank.ask(c, now);
            }
            let tt = *t;
            let until = v.until;
            let mut out = [Act::Keep; MAX];
            bank.frame(now, DT, dist, &|i| until[i] > tt, &mut out);
            for (i, a) in out.iter().enumerate() {
                match *a {
                    Act::Start { clip, freq } => {
                        v.until[i] = *t + CLIPS[clip as usize].1 as f32 / freq as f32;
                        log.push((*t, i, *a));
                    }
                    Act::Free => {
                        v.until[i] = 0.0;
                        log.push((*t, i, *a));
                    }
                    Act::Keep => {}
                }
            }
            *t += DT;
        }
    }

    #[test]
    fn every_chasing_car_has_its_own_siren_alternating_at_the_games_pitch() {
        let mut b = Bank::new();
        let mut v = Voices { until: [0.0; MAX] };
        let (mut t, mut log) = (0.0f32, Vec::new());
        let cars = [0x1000u32, 0x2000, 0x3000];
        run(&mut b, &mut v, &mut t, 20.0, &cars, &|_| Some(40.0), &mut log);
        for (k, &c) in cars.iter().enumerate() {
            let slot = b.s.iter().position(|x| x.car == c).unwrap();
            let starts: Vec<(f32, u8, u32)> = log.iter().filter(|e| e.1 == slot)
                .filter_map(|e| if let Act::Start { clip, freq } = e.2 { Some((e.0, clip, freq)) } else { None }).collect();
            // 20 s of 2.5-6.7 s plays (4.36 s clip / 0.65..1.155): at least 3 plays, each car its own
            assert!(starts.len() >= 3, "car {k}: {} plays", starts.len());
            for w in starts.windows(2) {
                assert_ne!(w[0].1, w[1].1, "car {k}: Hrn10 / Hrn11 must alternate");
                // the next play starts the frame its clip ended: no overlap, no long gap
                let len = CLIPS[w[0].1 as usize].1 as f32 / w[0].2 as f32;
                assert!((w[1].0 - (w[0].0 + len)).abs() < 2.5 * DT, "car {k}: next play {} vs end {}", w[1].0, w[0].0 + len);
            }
            for s in &starts {
                let k = s.2 as f32 / RATE as f32;
                assert!((PITCH_LO - 1e-3..=PITCH_LO + 100.0 * PITCH_STEP + 1e-3).contains(&k), "pitch x{k}");
            }
        }
        // three cars = three independent sirens sounding at once (the game had one)
        let t_mid = 10.0;
        let sounding = cars.iter().filter(|&&c| {
            let slot = b.s.iter().position(|x| x.car == c).unwrap();
            log.iter().filter(|e| e.1 == slot && e.0 <= t_mid).any(|_| true)
        }).count();
        assert_eq!(sounding, 3);
        // pitches vary between plays (the game's random rule, not one fixed pitch)
        let freqs: Vec<u32> = log.iter().filter_map(|e| if let Act::Start { freq, .. } = e.2 { Some(freq) } else { None }).collect();
        assert!(freqs.iter().any(|&f| f != freqs[0]));
    }

    #[test]
    fn a_chase_that_ends_fades_out_and_frees_the_slot() {
        let mut b = Bank::new();
        let mut v = Voices { until: [0.0; MAX] };
        let (mut t, mut log) = (0.0f32, Vec::new());
        run(&mut b, &mut v, &mut t, 3.0, &[0x1000], &|_| Some(30.0), &mut log);
        assert!(b.s[0].fade > 0.99 && b.s[0].gain > 0.99);
        // the brain stops asking: still full for HOLD_MS, then down over FADE_OUT_S, then free
        run(&mut b, &mut v, &mut t, HOLD_MS as f32 / 1000.0 - 0.05, &[], &|_| Some(30.0), &mut log);
        assert!(b.s[0].car == 0x1000 && b.s[0].fade > 0.99, "dropped while still within the hold");
        run(&mut b, &mut v, &mut t, 0.3, &[], &|_| Some(30.0), &mut log);
        assert!(b.s[0].car == 0x1000 && b.s[0].fade < 0.99 && b.s[0].fade > 0.0, "fade {}", b.s[0].fade);
        run(&mut b, &mut v, &mut t, FADE_OUT_S + 0.1, &[], &|_| Some(30.0), &mut log);
        assert_eq!(b.s[0].car, 0);
        assert!(matches!(log.last().unwrap().2, Act::Free));
        // no new play started after the asking stopped
        let stop_t = 3.0;
        assert!(!log.iter().any(|e| e.0 > stop_t + 0.05 && matches!(e.2, Act::Start { .. })));
    }

    #[test]
    fn a_removed_car_is_silenced_at_once() {
        let mut b = Bank::new();
        let mut v = Voices { until: [0.0; MAX] };
        let (mut t, mut log) = (0.0f32, Vec::new());
        run(&mut b, &mut v, &mut t, 1.0, &[0x1000], &|_| Some(30.0), &mut log);
        run(&mut b, &mut v, &mut t, DT * 1.5, &[0x1000], &|_| None, &mut log);
        assert_eq!(b.s[0].car, 0);
        assert!(matches!(log.last().unwrap().2, Act::Free));
    }

    #[test]
    fn heard_to_300_m_fading_over_the_last_50() {
        assert_eq!(range_gain(10.0), 1.0);
        assert_eq!(range_gain(250.0), 1.0);
        assert!((range_gain(275.0) - 0.5).abs() < 1e-6);
        assert_eq!(range_gain(300.0), 0.0);
        let mut b = Bank::new();
        let mut v = Voices { until: [0.0; MAX] };
        let (mut t, mut log) = (0.0f32, Vec::new());
        // a chase beyond the range: kept (it may come closer) but never started
        run(&mut b, &mut v, &mut t, 2.0, &[0x1000], &|_| Some(320.0), &mut log);
        assert!(!log.iter().any(|e| matches!(e.2, Act::Start { .. })));
        assert_eq!(b.s[0].gain, 0.0);
        run(&mut b, &mut v, &mut t, 1.0, &[0x1000], &|_| Some(200.0), &mut log);
        assert!(log.iter().any(|e| matches!(e.2, Act::Start { .. })));
        assert!(b.s[0].gain > 0.99);
    }

    #[test]
    fn a_full_table_waits_and_no_car_is_doubled() {
        let mut b = Bank::new();
        for c in 1..=(MAX as u32 + 5) {
            b.ask(c * 0x100, 0);
            b.ask(c * 0x100, 1);
        }
        let cars: Vec<u32> = b.s.iter().map(|x| x.car).collect();
        assert!(cars.iter().all(|&c| c != 0));
        let mut sorted = cars.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), MAX, "a car in two slots");
    }

    #[test]
    fn the_games_rand_and_pitch_rule() {
        // the MS CRT rand() from seed 1: 41, 18467, 6334, 26500 (the well-known first values)
        let mut b = Bank::new();
        assert_eq!([b.rand(), b.rand(), b.rand(), b.rand()], [41, 18467, 6334, 26500]);
        let mut b = Bank::new();
        let f = b.pitch(); // rand 41 -> 41 % 101 = 41 -> 0.65 + 0.205 = 0.855
        assert_eq!(f, (RATE as f32 * (0.65 + 41.0 * 0.005)) as u32);
    }
}

#[cfg(all(not(test), target_arch = "x86"))]
pub mod glue {
    use super::*;
    use crate::{rf, ru};

    const SETTINGS: u32 = 0x0270_6300;
    const SETTINGS_MAGIC: u32 = u32::from_le_bytes(*b"CRDV");
    const S_SIRENS: u32 = SETTINGS + 80; // racemod `sirens`: 1 = on
    const AUDIO: u32 = 0x026B_70B8; // CAudioManager: +0 IDirectSound8
    const SOUND_ON: u32 = 0x012D_041C;
    const FRAME_DT: u32 = 0x012D_04A8;
    const CAMERA: u32 = 0x0261_0010;
    const CAM_EYE: u32 = 0x70;
    const MGR: u32 = 0x0264_9368;
    const CL_LIST_VA: u32 = 0x0271_1000 + 0x15_3000;
    const C_ROLE: u32 = 0xc8c;
    const C_POS: u32 = 0xa18;
    const C_VEL: u32 = 0xc20;
    const ROLE_POLICE: u32 = 2;
    // the game's Hrn10 voice (horn table +0x41ac, slot 9): its min distance; volume rule as horn.rs (SetVol 0x0046b6e0,
    // type 2, the siren's vol 100 = [0x005682e8]) less DirectMusic's synth path, measured ~4 dB quieter
    const HRN_TABLE: u32 = 0x41ac;
    const V_MIN: u32 = 0x11c;
    const VOL_A: u32 = 0x012D_048C;
    const VOL_B: u32 = 0x012D_0484;
    const DMUSIC_PATH_MB: i32 = -400;

    const FLAGS: u32 = 0x10 | 0x20 | 0x80 | 0x1_0000 | 0x2_0000; // 3D, frequency, volume, cursor, mute at max distance
    const DS_CREATE: u32 = 3;
    const DS_DUPLICATE: u32 = 5;
    const B_QI: u32 = 0;
    const B_RELEASE: u32 = 2;
    const B_GET_STATUS: u32 = 9;
    const B_LOCK: u32 = 11;
    const B_PLAY: u32 = 12;
    const B_SET_POS: u32 = 13;
    const B_SET_VOLUME: u32 = 15;
    const B_SET_FREQ: u32 = 17;
    const B_STOP: u32 = 18;
    const B_UNLOCK: u32 = 19;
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
    static FORMAT: WaveFormat = WaveFormat { tag: 1, channels: 1, rate: RATE, bytes_per_sec: RATE * 2, align: 2, bits: 16,
                                             extra: 0 };

    /// a slot's voices: a duplicate of each master (Hrn10, Hrn11) + their 3D interfaces
    #[derive(Clone, Copy)]
    struct Voice {
        b: [u32; 2],
        b3: [u32; 2],
        on: Option<u8>,
    }
    struct Live {
        ds: u32,
        master: [u32; 2],
        failed: bool,
        v: [Voice; MAX],
        bank: Bank,
        min_d: f32,
    }
    static mut L: Live = Live { ds: 0, master: [0; 2], failed: false,
                                v: [Voice { b: [0; 2], b3: [0; 2], on: None }; MAX], bank: Bank::new(), min_d: 5.0 };
    #[allow(static_mut_refs)]
    fn l() -> &'static mut Live {
        unsafe { &mut *core::ptr::addr_of_mut!(L) }
    }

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
    fn call_f(obj: u32, slot: u32, a: f32, flag: u32) -> i32 {
        let f: extern "system" fn(u32, f32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, a, flag)
    }
    fn call_v3(obj: u32, slot: u32, a: u32, flag: u32) -> i32 {
        let f: extern "system" fn(u32, f32, f32, f32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, rf(a), rf(a + 4), rf(a + 8), flag)
    }
    fn release(obj: u32) {
        if obj != 0 {
            call1(obj, B_RELEASE);
        }
    }
    fn ok(p: u32) -> bool {
        p >= 0x10000 && p < 0xFFFF_0000 && p & 3 == 0
    }
    fn now_ms() -> u32 {
        ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32
    }
    fn enabled() -> bool {
        ru(SETTINGS) == SETTINGS_MAGIC && ru(S_SIRENS) == 1
    }
    /// a police car still in the game's car list (a kept pointer is read only while it is: the screech / ghost-cop lesson)
    fn police_alive(car: u32) -> bool {
        if !ok(car) {
            return false;
        }
        let list = if ru(CL_LIST_VA) != 0 { CL_LIST_VA } else { MGR + 0x28 };
        let n = ru(MGR + 0x128).min(1024);
        (0..n).any(|i| ru(list + 4 * i) == car) && ru(car + C_ROLE) & 0xff == ROLE_POLICE
    }
    fn volume_mb(gain: f32) -> i32 {
        let a = ru(VOL_A) as f32;
        let b = ru(VOL_B) as f32;
        let base = -50.0 * (100.0 - a * b * 100.0 * 0.0001) + DMUSIC_PATH_MB as f32;
        let g = if gain > 1e-4 { 2000.0 * crate::echo::ln(gain) / core::f32::consts::LN_10 } else { -10_000.0 };
        ((base + g) as i32).clamp(-10_000, 0)
    }

    /// the two masters (Hrn10, Hrn11), made once per device from the decoded clips
    fn masters(s: &mut Live, ds: u32) -> bool {
        if s.ds == ds && s.master[0] != 0 && s.master[1] != 0 {
            return true;
        }
        if s.ds == ds && s.failed {
            return false;
        }
        drop_all(s);
        s.ds = ds;
        s.failed = true;
        type Lock = extern "system" fn(u32, u32, u32, *mut *mut u8, *mut u32, *mut *mut u8, *mut u32, u32) -> i32;
        type Unlock = extern "system" fn(u32, *mut u8, u32, *mut u8, u32) -> i32;
        for k in 0..2 {
            let (first, n) = CLIPS[k];
            let desc = BufferDesc { size: core::mem::size_of::<BufferDesc>() as u32, flags: FLAGS, bytes: n * 2,
                                    reserved: 0, format: &FORMAT, algorithm: [0; 4] };
            let create: extern "system" fn(u32, *const BufferDesc, *mut u32, u32) -> i32 =
                unsafe { core::mem::transmute(method(ds, DS_CREATE)) };
            let mut buf = 0u32;
            if create(ds, &desc, &mut buf, 0) < 0 || buf == 0 {
                return false;
            }
            let lock: Lock = unsafe { core::mem::transmute(method(buf, B_LOCK)) };
            let unlock: Unlock = unsafe { core::mem::transmute(method(buf, B_UNLOCK)) };
            let (mut p1, mut n1, mut p2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
            if lock(buf, 0, n * 2, &mut p1, &mut n1, &mut p2, &mut n2, 0) < 0 || p1.is_null() {
                release(buf);
                return false;
            }
            let src = &SIREN_PCM[(first * 2) as usize..((first + n) * 2) as usize];
            let m = (n1 as usize).min(src.len());
            unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), p1, m) };
            unlock(buf, p1, n1, p2, n2);
            s.master[k] = buf;
        }
        // the game's own min distance for its siren clip (fallback 5 m)
        let hv = ru(AUDIO + HRN_TABLE + 8 * 9);
        let mn = if ok(hv) { rf(hv + V_MIN) } else { 5.0 };
        s.min_d = if mn > 0.1 && mn < 100.0 { mn } else { 5.0 };
        s.failed = false;
        true
    }

    /// a slot's two duplicates (made on first use, kept for the next car in that slot)
    fn voice(s: &mut Live, i: usize) -> bool {
        if s.v[i].b[0] != 0 {
            return true;
        }
        let dup: extern "system" fn(u32, u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(s.ds, DS_DUPLICATE)) };
        let mut v = Voice { b: [0; 2], b3: [0; 2], on: None };
        for k in 0..2 {
            if dup(s.ds, s.master[k], &mut v.b[k]) < 0 || v.b[k] == 0 {
                release(v.b[0]);
                return false;
            }
            let qi: extern "system" fn(u32, *const u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(v.b[k], B_QI)) };
            if qi(v.b[k], IID_DS3DBUFFER.as_ptr(), &mut v.b3[k]) < 0 || v.b3[k] == 0 {
                release(v.b[0]);
                release(v.b[1]);
                return false;
            }
            call_f(v.b3[k], D3_SET_MIN, s.min_d, 0);
            call_f(v.b3[k], D3_SET_MAX, RANGE, 0);
            call_u(v.b[k], B_SET_VOLUME, (-10_000i32) as u32);
        }
        s.v[i] = v;
        true
    }

    fn silence(v: &mut Voice) {
        for k in 0..2 {
            if v.b[k] != 0 {
                call1(v.b[k], B_STOP);
            }
        }
        v.on = None;
    }

    fn drop_all(s: &mut Live) {
        for v in s.v.iter_mut() {
            silence(v);
            for k in 0..2 {
                if v.b3[k] != 0 {
                    release(v.b3[k]);
                }
                release(v.b[k]);
            }
            *v = Voice { b: [0; 2], b3: [0; 2], on: None };
        }
        for m in s.master.iter_mut() {
            release(*m);
            *m = 0;
        }
        s.bank = Bank::new();
    }

    fn sounding(v: &Voice) -> bool {
        let Some(k) = v.on else { return false };
        let mut st = 0u32;
        let f: extern "system" fn(u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(v.b[k as usize], B_GET_STATUS)) };
        f(v.b[k as usize], &mut st) >= 0 && st & 1 != 0
    }

    /// the door at 0x0043d5c0 (the chase brain asking for the siren): remember the car; the caller writes 0 to its
    /// horn handle, so it asks again next frame
    pub fn ask(car: u32) {
        if enabled() {
            let s = l();
            s.bank.ask(car, now_ms());
        }
    }

    /// every frame, from the echoes' frame door (0x0046e709, after the game's engine sounds)
    pub fn frame(mgr: u32) {
        let s = l();
        if !enabled() || ru(SOUND_ON) == 0 || !ok(mgr) || !ok(ru(mgr)) {
            pause();
            return;
        }
        let ds = ru(mgr);
        if !masters(s, ds) {
            return;
        }
        let cam = ru(CAMERA);
        if !ok(cam) {
            return;
        }
        let eye = [rf(cam + CAM_EYE), rf(cam + CAM_EYE + 4), rf(cam + CAM_EYE + 8)];
        let dt = rf(FRAME_DT).clamp(0.0, 0.25);
        let dist = |car: u32| -> Option<f32> {
            if !police_alive(car) {
                return None;
            }
            let p = [rf(car + C_POS), rf(car + C_POS + 4), rf(car + C_POS + 8)];
            Some(crate::echo::len(crate::echo::sub(p, eye)))
        };
        let v = s.v;
        let playing = |i: usize| sounding(&v[i]);
        let mut out = [Act::Keep; MAX];
        s.bank.frame(now_ms(), dt, &dist, &playing, &mut out);
        for i in 0..MAX {
            match out[i] {
                Act::Free => silence(&mut s.v[i]),
                Act::Start { clip, freq } => {
                    if !voice(s, i) {
                        continue;
                    }
                    let vv = &mut s.v[i];
                    silence(vv);
                    let b = vv.b[clip as usize];
                    call_u(b, B_SET_POS, 0);
                    call_u(b, B_SET_FREQ, freq);
                    vv.on = Some(clip);
                    let play: extern "system" fn(u32, u32, u32, u32) -> i32 = unsafe { core::mem::transmute(method(b, B_PLAY)) };
                    if play(b, 0, 0, 0) < 0 {
                        vv.on = None;
                    }
                }
                Act::Keep => {}
            }
            // follow: position, velocity (Doppler), volume (fade x range x the game's horn volume)
            let car = s.bank.s[i].car;
            if let (Some(k), true) = (s.v[i].on, car != 0) {
                let (b, b3) = (s.v[i].b[k as usize], s.v[i].b3[k as usize]);
                // IMMEDIATE: a deferred change waits for someone's CommitDeferredSettings (not proven to happen)
                call_v3(b3, D3_SET_POS, car + C_POS, IMMEDIATE);
                call_v3(b3, D3_SET_VEL, car + C_VEL, IMMEDIATE);
                call_u(b, B_SET_VOLUME, volume_mb(s.bank.s[i].gain) as u32);
            }
        }
    }

    /// tools (rust\sirentest): slot `i` as DirectSound holds it. out[0] car, [1] clip sounding (-1 none), [2] gain,
    /// [3] the frequency chosen, [4] status of the sounding buffer (1 = playing), [5] its frequency, [6] its volume
    /// (mB), [7..10] its 3D position, [10] 3D min, [11] 3D max, [12] masters made (1)
    pub fn debug(i: u32, out: *mut f32) {
        let s = l();
        let o = unsafe { core::slice::from_raw_parts_mut(out, 13) };
        for x in o.iter_mut() {
            *x = 0.0;
        }
        let i = i as usize;
        if i >= MAX {
            return;
        }
        let x = s.bank.s[i];
        o[0] = x.car as f32;
        o[1] = match s.v[i].on { Some(k) => k as f32, None => -1.0 };
        o[2] = x.gain;
        o[3] = x.freq as f32;
        o[12] = if s.master[0] != 0 && s.master[1] != 0 { 1.0 } else { 0.0 };
        let Some(k) = s.v[i].on else { return };
        let (b, b3) = (s.v[i].b[k as usize], s.v[i].b3[k as usize]);
        let mut st = 0u32;
        let f: extern "system" fn(u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(b, B_GET_STATUS)) };
        f(b, &mut st);
        o[4] = st as f32;
        let mut fr = 0u32;
        let g: extern "system" fn(u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(b, 8)) }; // GetFrequency
        g(b, &mut fr);
        o[5] = fr as f32;
        let mut vol = 0i32;
        let gv: extern "system" fn(u32, *mut i32) -> i32 = unsafe { core::mem::transmute(method(b, 6)) }; // GetVolume
        gv(b, &mut vol);
        o[6] = vol as f32;
        let mut p = [0.0f32; 3];
        let gp: extern "system" fn(u32, *mut f32) -> i32 = unsafe { core::mem::transmute(method(b3, 10)) }; // GetPosition
        gp(b3, p.as_mut_ptr());
        o[7] = p[0];
        o[8] = p[1];
        o[9] = p[2];
        let (mut mn, mut mx) = (0.0f32, 0.0f32);
        let gmn: extern "system" fn(u32, *mut f32) -> i32 = unsafe { core::mem::transmute(method(b3, 8)) }; // GetMinDistance
        let gmx: extern "system" fn(u32, *mut f32) -> i32 = unsafe { core::mem::transmute(method(b3, 7)) }; // GetMaxDistance
        gmn(b3, &mut mn);
        gmx(b3, &mut mx);
        o[10] = mn;
        o[11] = mx;
    }

    /// the game paused its sounds (menu), the sound is off, or the extra is off: every siren stops
    pub fn pause() {
        let s = l();
        for v in s.v.iter_mut() {
            silence(v);
        }
        s.bank = Bank::new();
    }
}
