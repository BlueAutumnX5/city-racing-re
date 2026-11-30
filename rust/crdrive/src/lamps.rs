//! Turn signals (Milestone 3 #9, player 2026-11-05): "Real + dim when not turning"; the player's car on
//! Q (left) / E (right) / W (hazards); the AI signals from its ROUTE, not the wheel angle: "if it goes into a
//! left intersection it turns the signal on first, then when it has made it onto that road it turns it off".
//!
//! The game draws the amber "addon" lamps (`GEFFECT_DIRECTLIGHTS`, type 3 points in each car's .msh, 4 per car,
//! 6 on the Galant) as one glow set, always lit. racemod `blinkers` asks `cr_lamps` which of them are FULL
//! this frame; the rest are drawn dim. This module is the decision; `re-tools/blinksim.py` is its reference
//! (same constants, same steps), proven on 298 real routes from the game's own route builder: junction turns
//! 107/107 signalled on the right side only, straight crossings 31/31 and plain curves 12/13 dark.

/// look ahead 3 s of driving, 20..45 m (median start 42 m before the corner at 50 km/h)
pub const LOOK_S: f32 = 3.0;
pub const LOOK_MIN: f32 = 20.0;
pub const LOOK_MAX: f32 = 45.0;
/// the route's direction at point k: P[k] -> P[k + 2] (~8 m)
pub const CHORD: usize = 2;
/// tan 40 deg starts a side, tan 20 deg keeps it (and marks where a bend starts)
pub const TAN_ON: f32 = 0.839_099_6;
pub const TAN_OFF: f32 = 0.363_970_2;
pub const TAN_BEND: f32 = 0.363_970_2;
/// the junction must sit within 4 route points (~16 m) of the bend's start: a long curve INTO a junction is
/// not a junction turn
pub const BEND_PTS: usize = 4;
/// junction cells within +-1 of a route point's cell (route points are smoothed, up to 5.7 m off a centre)
pub const WIN: i32 = 1;
pub const HOLD_OFF_MS: u32 = 300;
/// 86 flashes a minute (the rule: 60..120), half on
pub const PERIOD_MS: u32 = 700;
pub const ON_MS: u32 = 350;
/// GlobalRoute grid: 600 x 600 cells of 4 m, X = -1198 + 4 col, Z = 1198 - 4 row
pub const SIDE: i32 = 600;

/// no_std has no libm: the SSE square root (i686 has SSE2; the tests run on x86_64)
#[inline]
pub fn sqrt(x: f32) -> f32 {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
    unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))) }
}

#[inline]
fn floor_i(v: f32) -> i32 {
    let t = v as i32;
    if (t as f32) > v { t - 1 } else { t }
}

#[inline]
fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dz) = (a[0] - b[0], a[1] - b[1]);
    sqrt(dx * dx + dz * dz)
}

/// a driving-line cell (kind 3 / 4) with >= 3 same-kind 8-neighbours - the game's own degree rule - within
/// +-WIN of the cell the point (x, z) rounds to. `kind(cell)` = the cell's kind (0..4).
pub fn is_junction(kind: &impl Fn(usize) -> u8, x: f32, z: f32) -> bool {
    let c = floor_i((x + 1198.0) / 4.0 + 0.5);
    let r = floor_i((1198.0 - z) / 4.0 + 0.5);
    for rr in r - WIN..=r + WIN {
        for cc in c - WIN..=c + WIN {
            if !(1..SIDE - 1).contains(&rr) || !(1..SIDE - 1).contains(&cc) {
                continue;
            }
            let k = kind((rr * SIDE + cc) as usize);
            if k != 3 && k != 4 {
                continue;
            }
            let mut n = 0;
            for dr in -1..=1 {
                for dc in -1..=1 {
                    if (dr != 0 || dc != 0) && kind(((rr + dr) * SIDE + cc + dc) as usize) == k {
                        n += 1;
                    }
                }
            }
            if n >= 3 {
                return true;
            }
        }
    }
    false
}

/// -1 left / +1 right / 0: the side a car on this route should signal now. `pts` = its route (x, z),
/// `idx` = the point it drives to, `pos` / `fwd` / `right` = its xz position and unit axes (right = local +x),
/// `cur` = what it signals now (keeping a side needs 20 deg, starting one 40).
/// The FIRST place ahead where the route leaves the heading decides: at a junction -> that side; a plain bend
/// -> nothing (and nothing beyond it is looked at).
#[allow(clippy::too_many_arguments)]
pub fn decide(kind: &impl Fn(usize) -> u8, pts: &[[f32; 2]], idx: usize, pos: [f32; 2], fwd: [f32; 2],
              right: [f32; 2], v_ms: f32, cur: i8) -> i8 {
    let n = pts.len();
    if n < 3 || idx >= n - 1 {
        return 0;
    }
    let look = (LOOK_S * v_ms).clamp(LOOK_MIN, LOOK_MAX);
    let mut ahead = dist(pts[idx], pos);
    let mut bend: Option<usize> = None;
    let mut k = idx;
    while k < n - 1 {
        if k > idx {
            ahead += dist(pts[k], pts[k - 1]);
            if ahead > look {
                break;
            }
        }
        let m = (k + CHORD).min(n - 1);
        let (dx, dz) = (pts[m][0] - pts[k][0], pts[m][1] - pts[k][1]);
        let lx = dx * right[0] + dz * right[1];
        let lz = dx * fwd[0] + dz * fwd[1];
        if bend.is_none() && (lx.abs() > TAN_BEND * lz.max(0.0) || lz <= 0.0) {
            bend = Some(k);
        }
        let side: i8 = if lx > 0.0 { 1 } else { -1 };
        let tan = if side == cur { TAN_OFF } else { TAN_ON };
        if lx.abs() > tan * lz.max(0.0) || lz <= 0.0 {
            let b0 = bend.unwrap_or(k);
            let (lo, hi) = (b0.saturating_sub(1), (k.min(b0 + BEND_PTS) + 1).min(n - 1));
            return if (lo..=hi).any(|j| is_junction(kind, pts[j][0], pts[j][1])) { side } else { 0 };
        }
        k += 1;
    }
    0
}

/// one car's signal: the side, when it started (the blink phase starts ON) and when it was last wanted
#[derive(Clone, Copy, Default)]
pub struct Blinker {
    pub side: i8,
    pub start: u32,
    pub last: u32,
}

impl Blinker {
    pub fn update(&mut self, want: i8, now: u32) -> i8 {
        if want != 0 {
            if want != self.side {
                self.side = want;
                self.start = now;
            }
            self.last = now;
        } else if self.side != 0 && now.wrapping_sub(self.last) > HOLD_OFF_MS {
            self.side = 0;
        }
        self.side
    }
}

/// a signal switched on at `start`: is it in its ON half now?
#[inline]
pub fn phase_on(start: u32, now: u32) -> bool {
    now.wrapping_sub(start) % PERIOD_MS < ON_MS
}

/// bit 31 of cr_lamps' answer: the car is reversing (racemod `revlights` draws its tail glows again in white)
pub const REVERSING: u32 = 1 << 31;

/// a car's reverse lamps are on: R engaged (gear -1, manual or automatic, even standing), like a real car's
/// switch on the gearbox. The AI's reversing is the stock code (it never selects R), so an AI car also lights
/// them rolling backwards faster than 1 km/h; the player's car only with R.
pub fn reversing(gear: Option<i32>, v_kmh: f32, player: bool) -> bool {
    gear.is_some_and(|g| g < 0) || (!player && v_kmh < -1.0)
}

/// where a car's reverse lamps sit: the models have none, so by default beside each tail lamp, nearer the centre
/// (player 2026-11-06: "beside the tail lamps, for now")
pub const REV_X: f32 = 0.6;
/// per model 1..=8 (index 0 = unknown): the right lamp's exact point in the car's mesh space (x > 0; the left one is
/// mirrored), None = beside the tail lamps. The player places them per car (their styles differ).
pub const REV_SPOT: [Option<[f32; 3]>; 9] = [None; 9];

/// a reverse lamp's point for the tail lamp at `tail` on model `model`
pub fn rev_point(model: usize, tail: [f32; 3]) -> [f32; 3] {
    match REV_SPOT[if model < REV_SPOT.len() { model } else { 0 }] {
        Some(p) => [if tail[0] < 0.0 { -p[0] } else { p[0] }, p[1], p[2]],
        None => [tail[0] * REV_X, tail[1], tail[2]],
    }
}

/// bit j set = lamp j FULL (the rest are drawn dim): left lamps are x < 0, right x > 0 (car-local; the
/// "Left Side Wheel" mesh goes on the -x wheels 0 / 2, wheel draw 0x0043bdf8). Bit 31 is REVERSING's.
pub fn lamp_mask(xs: &[f32], left: bool, right: bool) -> u32 {
    let mut m = 0;
    for (j, &x) in xs.iter().enumerate().take(31) {
        if (x < 0.0 && left) || (x > 0.0 && right) {
            m |= 1 << j;
        }
    }
    m
}

/// the player's own switches (Q / E / W): left and right exclude each other, hazards blink both on top
#[derive(Clone, Copy, Default)]
pub struct Switches {
    pub side: i8,
    pub side_start: u32,
    pub hazard: bool,
    pub hazard_start: u32,
}

impl Switches {
    /// Q = -1, E = +1: on, or off when that side is already on
    pub fn turn(&mut self, side: i8, now: u32) {
        if self.side == side {
            self.side = 0;
        } else {
            self.side = side;
            self.side_start = now;
        }
    }
    pub fn toggle_hazard(&mut self, now: u32) {
        self.hazard = !self.hazard;
        self.hazard_start = now;
    }
    /// (left lit, right lit) now
    pub fn lit(&self, now: u32) -> (bool, bool) {
        if self.hazard {
            let on = phase_on(self.hazard_start, now);
            return (on, on);
        }
        let on = self.side != 0 && phase_on(self.side_start, now);
        (on && self.side < 0, on && self.side > 0)
    }
}
