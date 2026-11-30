//! reverb.rs - the ROOM round the listener (audio Stage 2, 2026-11-22). The player in their building-tunnel: "it sounded
//! not like in tunnel because the reverb after it stops is not long, like real tunnel"; chose a 6 s tunnel decay by ear
//! (re-tools\reverbtunnel.ps1 -Decay 6) and "+10 dB ... is more realistic, cars in tunnel is more loud, especially
//! horns" -> about +7 dB in the tunnel.
//!
//! The estimate: RAYS from the ears in an even spread (Fibonacci sphere), up to BOUNCES specular bounces off the real
//! walls (walls.rs) and the ground (a plane at the ground under the ears). Per bounce: does the ray hit anything
//! within REACH, and how far. From that:
//!   kept   = share of the rays still bouncing after each bounce, averaged over bounces 1..BOUNCES (how closed in)
//!   mfp    = mean free path: the mean length of the 2nd.. segments (the room's size)
//!   rt60   = Eyring: 60 dB / (dB lost per bounce) x the time per bounce (mfp / c); a bounce keeps
//!            kept x (1 - ABSORB) of the energy
//! Then the player's calibration (TUNNEL_*): their tunnel's estimate maps to their 6 s and +7 dB.
//!
//! Pure: no game memory, no DirectSound (the glue feeds it walls + the ground height, the worker runs it).

use crate::echo::{add, dot, mul, sub, V3, C_SOUND};
use crate::walls::{sqrt, Walls};

/// rays from the ears (the player's "High" ray quality, 512 rays; 8 bounces since the player asked for Sound Physics
/// Perfected-like settings, 2026-11-22: a long tunnel lets rays out only after many bounces along it)
pub const RAYS: usize = 512;
pub const BOUNCES: usize = 8;
/// a ray that meets nothing within this escapes (open sky, a long open street)
pub const REACH: f32 = 250.0;
/// energy a hard city surface (concrete, brick, asphalt) swallows per bounce at the engine's frequencies
pub const ABSORB: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    /// share of the rays still bouncing, per bounce (1..=BOUNCES)
    pub kept: [f32; BOUNCES],
    /// the mean of kept[1..] / kept[..]: what one more bounce keeps (0 = open, 1 = sealed)
    pub keep: f32,
    /// mean free path (m)
    pub mfp: f32,
    /// first-segment mean length of the rays that hit (m): how near the walls are
    pub near: f32,
    /// the nearest first hit (m, at least 0.5): when the first reflection comes back
    pub nearest: f32,
    /// the physical estimate (s)
    pub rt60: f32,
    /// rays cast (all segments)
    pub cast: u32,
}

/// the RAYS directions one by one: a Fibonacci sphere (golden-angle turns by rotation - no sin / cos in core). Made as
/// they are needed, not kept: a 6 KB table on the stack would need __chkstk, which this DLL (linked against nothing)
/// does not have
struct Dirs {
    i: usize,
    x: f32,
    z: f32,
}

impl Dirs {
    fn new() -> Dirs {
        Dirs { i: 0, x: 1.0, z: 0.0 }
    }
}

impl Iterator for Dirs {
    type Item = V3;
    fn next(&mut self) -> Option<V3> {
        // golden angle 2.399963 rad
        const C: f32 = -0.737_368_9;
        const S: f32 = 0.675_490_3;
        if self.i >= RAYS {
            return None;
        }
        let y = 1.0 - 2.0 * (self.i as f32 + 0.5) / RAYS as f32;
        let r = sqrt(1.0 - y * y);
        let d = [self.x * r, y, self.z * r];
        let (nx, nz) = (self.x * C - self.z * S, self.x * S + self.z * C);
        let k = 1.0 / sqrt(nx * nx + nz * nz);
        self.x = nx * k;
        self.z = nz * k;
        self.i += 1;
        Some(d)
    }
}

/// the nearest of: a wall (walls.rs), the ground plane y = ground (only going down). (t, normal)
fn hit(w: &Walls, o: V3, d: V3, ground: f32) -> Option<(f32, V3)> {
    let mut best = w.closest(o, d, REACH);
    if d[1] < -1e-4 {
        let t = (ground - o[1]) / d[1];
        if t > 1e-3 && t < best.map_or(REACH, |b| b.0) {
            best = Some((t, [0.0, 1.0, 0.0]));
        }
    }
    best
}

/// the room round the ears `l` (the ground under them at height `ground`)
pub fn estimate(w: &Walls, l: V3, ground: f32) -> Room {
    let mut alive = [0u32; BOUNCES];
    let (mut seg_sum, mut seg_n) = (0.0f64, 0u32);
    let (mut near_sum, mut near_n) = (0.0f64, 0u32);
    let mut nearest = REACH;
    let mut cast = 0u32;
    let o0 = [l[0], l[1].max(ground + 0.2), l[2]];
    for d0 in Dirs::new() {
        let (mut o, mut d) = (o0, d0);
        for b in 0..BOUNCES {
            cast += 1;
            let Some((t, n)) = hit(w, o, d, ground) else { break };
            alive[b] += 1;
            if b == 0 {
                near_sum += t as f64;
                near_n += 1;
                nearest = nearest.min(t.max(0.5));
            } else {
                seg_sum += t as f64;
                seg_n += 1;
            }
            let p = add(o, mul(d, t));
            d = sub(d, mul(n, 2.0 * dot(d, n)));
            o = add(p, mul(n, 0.01));
        }
    }
    let mut kept = [0.0f32; BOUNCES];
    for b in 0..BOUNCES {
        kept[b] = alive[b] as f32 / RAYS as f32;
    }
    // what one more bounce keeps: the ratio of rays alive after bounce b+1 to after b, averaged where defined
    let (mut ks, mut kn) = (0.0f32, 0);
    for b in 0..BOUNCES - 1 {
        if alive[b] > 0 {
            ks += alive[b + 1] as f32 / alive[b] as f32;
            kn += 1;
        }
    }
    let keep = if kn > 0 { ks / kn as f32 } else { 0.0 };
    let near = if near_n > 0 { (near_sum / near_n as f64) as f32 } else { REACH };
    // (no second segment: nothing bounced twice - the room is the first hits' distance, not REACH)
    let mfp = if seg_n > 0 { (seg_sum / seg_n as f64) as f32 } else { near.min(REACH) };
    // Eyring: per bounce the energy x keep x (1 - ABSORB); 60 dB at 10 log10 per bounce, a bounce every mfp / c
    let per = (keep * (1.0 - ABSORB)).clamp(1e-4, 0.9999);
    let db_per_bounce = -10.0 * log10(per);
    let rt60 = 60.0 / db_per_bounce * mfp / C_SOUND;
    Room { kept, keep, mfp, near, nearest, rt60, cast }
}

impl Room {
    /// how closed in: the share of rays still bouncing after bounces 2..BOUNCES (open ground 0, a street ~0.25, the
    /// player's tunnel 0.96, a sealed room 1)
    pub fn closed(&self) -> f32 {
        self.kept[1..].iter().sum::<f32>() / (BOUNCES - 1) as f32
    }

    /// the ears are INSIDE something (a chase camera through a wall or roof): every ray trapped within a couple of
    /// metres. Such an estimate is not the place the player hears - the glue keeps the last good one
    pub fn inside(&self) -> bool {
        self.kept[0] > 0.995 && self.near < INSIDE_NEAR
    }
}

/// a mean first hit nearer than this with every ray trapped = inside a mesh (a real tunnel 7 m wide has ~4-8 m)
pub const INSIDE_NEAR: f32 = 2.5;

// ---- the player's calibration (2026-11-22): their building-tunnel, as dumped live (scene_tunnel_200.txt at the ears)
// measured closed 0.96, rt60 5.30 s by this estimate; they chose by ear a 6 s decay and "about +7 dB" louder

/// their tunnel's numbers from this estimate (walls_tests::real_rooms_tunnel_vs_city; 8 bounces: kept 0.99 .. 0.79;
/// with 4 bounces it was closed 0.96, rt60 5.30 s)
pub const TUNNEL_CLOSED: f32 = 0.89;
pub const TUNNEL_RT60: f32 = 4.24;
/// what they chose there: the REAL tail they heard and approved (reverbtunnel.ps1 -Decay 6 = I3DL2 set to 10.12 s on
/// the E08 engine played at x1.687; the effect runs BEFORE the pitch change, so it rang 7.62 s (dmofxwav.ps1, the
/// same settings, no pitch) / 1.687 = 4.5 s) and +7 dB louder in all
pub const TARGET_DECAY_REAL: f32 = 4.5;
pub const TARGET_LOUDER_DB: f32 = 7.0;

// ---- the reverb BUS (one stereo 44.1 kHz stream with the I3DL2 effect; every nearby sound mixed into it). Measured
// SILENTLY on the very effect (re-tools\dmofx.cs: the DMO through IMediaObjectInPlace, no audio device)

/// its fixed I3DL2 settings: the player's approved ones (roomHF -400, HF ratio 0.7, reflections -400, reverb -100)
/// with the room at full (0 mB, the most) so the input never has to be boosted
pub const BUS_ROOM_MB: i32 = 0;
pub const BUS_ROOM_HF_MB: i32 = -400;
pub const BUS_HF_RATIO: f32 = 0.7;
pub const BUS_REFL_MB: i32 = -400;
pub const BUS_REVERB_MB: i32 = -100;
/// its steady output over its input: -14 dB at room -1000 (dmofx.ps1, any decay 0.3..12 s), so -4 at room 0
pub const BUS_OUT_DB: f32 = -4.0;
/// a 2D stream against the game's 3D voices at the same DirectSound volume. First estimated +12.6 dB (reverblisten
/// loopback vs dmofx); the player tuned it BY EAR in their tunnel (2026-11-22, live strength x4 = +12 dB: "right"),
/// so the real offset is 12 dB less
pub const BUS_VS_3D_DB: f32 = 0.6;
/// engine sound on the bus rings ~0.78 x the set decay (dmofx bus run, E08 at x1.687 into 44.1 kHz: 5.5 -> 4.28 s,
/// 6.0 -> 4.70 s)
pub const BUS_DECAY_K: f32 = 1.0 / 0.78;
pub const BUS_RATE: u32 = 44100;

/// a sound's gain into the bus (dB) for a wanted wet level over its dry sound (dB)
pub fn bus_in_db(wet_db: f32) -> f32 {
    wet_db - BUS_OUT_DB - BUS_VS_3D_DB
}
/// the reverb's level falls with the cube of `closed` (power 3 in energy): a street (0.25) sits ~17 dB under the
/// tunnel, an open field has none
pub const LEVEL_POWER: f32 = 3.0;
/// I3DL2's decay range (s) and the longest we allow
pub const DECAY_MIN: f32 = 0.1;
pub const DECAY_MAX: f32 = 12.0;

/// what the reverb is set to: decay (the bus's I3DL2 setting, s), the real tail that gives (s), the wet level over the
/// dry sound (dB), the first reflections' and the tail's delay (s, I3DL2's ranges 0..0.3 and 0..0.1)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    pub decay: f32,
    pub real: f32,
    pub wet_db: f32,
    pub refl_delay: f32,
    pub rev_delay: f32,
}

/// the wet level over the dry sound that makes dry + wet TARGET_LOUDER_DB louder than dry alone
pub fn tunnel_wet_db() -> f32 {
    // 10 log10(1 + 10^(w/10)) = L  ->  w = 10 log10(10^(L/10) - 1)
    10.0 * log10(exp10(TARGET_LOUDER_DB / 10.0) - 1.0)
}

/// a room estimate -> the reverb's settings (the player's calibration)
pub fn tune(r: &Room) -> Tune {
    let real = r.rt60 * TARGET_DECAY_REAL / TUNNEL_RT60;
    let decay = (real * BUS_DECAY_K).clamp(DECAY_MIN, DECAY_MAX);
    let c = r.closed();
    let wet_db = if c <= 1e-3 {
        -100.0
    } else {
        tunnel_wet_db() + 10.0 * LEVEL_POWER * log10(c / TUNNEL_CLOSED)
    };
    let refl_delay = (2.0 * r.nearest / C_SOUND).clamp(0.0, 0.3);
    let rev_delay = (r.mfp / C_SOUND).clamp(0.0, 0.1);
    Tune { decay, real, wet_db: wet_db.clamp(-100.0, 12.0), refl_delay, rev_delay }
}

// ---- the bus mixer: each sound resampled (linear) at its own pitch, at its gain, summed; then to the stereo stream

/// one sound into the bus this block: its mono 16-bit samples, where it is in them (source samples, carried over by
/// the caller), how fast it plays (source samples per bus frame = its rate x pitch / BUS_RATE), its gain at the
/// block's start and end (linear: ramped, no zipper noise), and whether it loops (an engine) or ends (a crash)
pub struct Feed<'a> {
    pub pcm: &'a [i16],
    pub pos: f64,
    pub step: f64,
    pub g0: f32,
    pub g1: f32,
    pub looping: bool,
}

/// add one feed into `acc` (mono, one value per bus frame); its `pos` moves on. False: a one-shot that has ended
pub fn mix_into(f: &mut Feed, acc: &mut [f32]) -> bool {
    let n = f.pcm.len();
    if n < 2 || f.step <= 0.0 {
        return false;
    }
    let len = n as f64;
    let frames = acc.len().max(1) as f32;
    for (k, a) in acc.iter_mut().enumerate() {
        if f.pos >= len {
            if !f.looping {
                return false;
            }
            // (no f64::floor in core: pos >= 0, so the integer part by truncation)
            f.pos -= len * ((f.pos / len) as u64) as f64;
        }
        let i = f.pos as usize;
        let fr = (f.pos - i as f64) as f32;
        let j = if i + 1 < n { i + 1 } else if f.looping { 0 } else { i };
        let s = f.pcm[i] as f32 * (1.0 - fr) + f.pcm[j] as f32 * fr;
        let g = f.g0 + (f.g1 - f.g0) * (k as f32 / frames);
        *a += s * g;
        f.pos += f.step;
    }
    true
}

/// the mono mix to the stereo 16-bit stream (both channels; the effect spreads it), clipped
pub fn to_stereo(acc: &[f32], out: &mut [i16]) {
    for (k, a) in acc.iter().enumerate() {
        let v = a.clamp(-32768.0, 32767.0) as i16;
        if 2 * k + 1 < out.len() {
            out[2 * k] = v;
            out[2 * k + 1] = v;
        }
    }
}

/// a gain in dB as linear (amplitude)
pub fn db_lin(db: f32) -> f32 {
    if db <= -100.0 {
        return 0.0;
    }
    exp10(db / 20.0)
}

/// 10^x without libm
fn exp10(x: f32) -> f32 {
    let y = x / core::f32::consts::LOG10_E; // ln(10^x)
    if y <= 0.0 {
        crate::echo::exp_neg(-y)
    } else {
        1.0 / crate::echo::exp_neg(y)
    }
}

/// log10 without libm (crate::echo::ln)
fn log10(x: f32) -> f32 {
    crate::echo::ln(x) * core::f32::consts::LOG10_E
}
