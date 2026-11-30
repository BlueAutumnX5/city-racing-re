//! Water (player 2026-11-07: "we have some speed, suddenly it is around 3 km/h when we touch deeper water ... not even
//! speed differences on how deep we gets? And, water floats real cars?"). The stock code (car update 0x00439732..,
//! once per DRAWN FRAME) took 10 % of the hull's speed every frame whatever the depth (0.2 % left after 1 s at 60 fps)
//! and lifted it 0.25 m/s x depth every frame (it floated like a boat forever). Options modal: "Real, by depth",
//! "Floats, then sinks", engine keeps running (hydrolock: the player's own ideas later).
//!
//! Real water, per second (the same at any frame rate), every car:
//! - DRAG = 0.5 x 1000 kg/m3 x Cd x the car's underwater front x speed^2. Below the sills only the tyres push water
//!   (Cd 0.5: they roll and part it); above them the whole body front (Cd 1.0, a bluff box + bow wave). Sideways
//!   the side does. Solved implicitly (u / (1 + k u dt)): never overshoots, any dt.
//! - BUOYANCY at each corner of the body box (footprint = track + 0.3 m by wheelbase + 1.7 m, from the sills up
//!   BOX_H): 1000 x 9.81 x the corner's underwater volume, as a force at that corner, so it rights and tilts the car.
//!   An 800 kg Clio lifts off at ~35 cm, a 1200 kg car at ~47 cm (US weather service: 30 cm floats many cars).
//! - FLOODING (2026-11-07, the player's research: Giesbrecht & McDonald 2010, cars floated 15-63 s before the water
//!   reached the side windows, intact longest; modal: "Intact car, ~60 s", "Gradual to ~35 deg", "Physical"
//!   descent, "damage floods faster"): two waters inside. The ENGINE BAY is open below: it fills in ~T_BAY and
//!   costs BAY_SHARE of the front's lift (the early, gentle nose dip). The CABIN fills through seals and vents,
//!   faster the deeper they sit (sqrt), ~T_CAB; its water runs to the low end (POOL_*), so the tilt grows as it
//!   fills, to ~35 deg as it goes under at ~60 s. Crash damage (car +0x7fd8) multiplies both leaks. A full box keeps
//!   only FULL_KEEP of its lift (the car's own solid volume) -> it falls (drag-limited) and settles on the bottom.
//!   Out of the water it drains in T_DRAIN.
//! - Damping: the wet bottom resists heave (Cd 1.2 flat plate), the water resists spin.
//! Measured live 2026-11-07 (twgeo.py): mass = 1 / body +0x138 (Clio 800, traffic 1200), wheel hard point +0x24 is
//! 0.255-0.38 m above the road, the sills SILL_BELOW_HP under it.

pub const RHO: f32 = 1000.0;
pub const G: f32 = 9.81;
pub const CD_TYRE: f32 = 0.5;
pub const CD_BODY: f32 = 1.0;
pub const CD_HEAVE: f32 = 1.2;
/// the tyres' front to the water: two tyres side by side (m), and seen from the side two tyre lengths
pub const TYRE_W_FRONT: f32 = 0.45;
pub const TYRE_W_SIDE: f32 = 1.3;
/// the body box: sills this far under the wheels' hard points, BOX_H tall (the sealed cabin + doors)
pub const SILL_BELOW_HP: f32 = 0.05;
pub const BOX_H: f32 = 1.1;
pub const TRACK_PLUS: f32 = 0.3;
pub const WHEELBASE_PLUS: f32 = 1.7;
/// flooding (seconds to fill when fully under; deeper fills faster: sqrt of how much is under)
pub const T_BAY: f32 = 12.0;
pub const BAY_SHARE: f32 = 0.65;
pub const T_CAB: f32 = 120.0;
/// the cabin's water runs forward with the tilt: the front half gets cabin x (1 + p), the rear x (1 - p),
/// p = nose-down angle / POOL_RAD, at most POOL_MAX
pub const POOL_RAD: f32 = 0.6;
pub const POOL_MAX: f32 = 0.0;
/// crash damage (0..1) multiplies the leaks by 1 + this (a wreck floats ~15-25 s)
pub const LEAK_DAMAGE: f32 = 2.5;
pub const T_DRAIN: f32 = 20.0;
/// the FINAL phase (player 2026-11-08 research: cars take ~2.5 min (Michigan State Police average) to 2-4 min to go
/// fully under, "descend slowly" at first and faster as they fill; the old 5 s "rush" sank them in ~70 s): with the
/// nose's corners completely under, the cabin's air works back to the tail and out through its seals - the cabin
/// fills faster by (share of the front corners under) / T_TAIL; once the WHOLE box has been under RUSH_AFTER, by a
/// further 1 / T_FULL (it goes on filling as it falls). Both x the leak (per car, damage).
pub const T_TAIL: f32 = 30.0;
pub const T_FULL: f32 = 15.0;
pub const RUSH_AFTER: f32 = 2.0;
/// how long each model takes to sink, x the baseline (the Clio: water at the windows ~45 s, fully under ~2 min):
/// its size (a tall box holds more air) and its era's seals (player 2026-11-08, per-car table). Index = model 0..8:
/// unknown, Galant ~2.5 min, Clio ~2, Rover ~3, Cosmo ~1.5, Thunder-1960 ~1.5 (old seals), Accord van ~2.75,
/// Alpha ~1.5, Uber ~1.25
pub const SINK_K: [f32; 9] = [1.0, 1.25, 1.0, 1.5, 0.75, 0.75, 1.375, 0.75, 0.625];
/// lift a full corner keeps: the car's own volume (~0.3 m3 of steel, glass, rubber in ~9 m3 of box)
pub const FULL_KEEP: f32 = 0.035;
/// the share of the box that holds air at all (player 2026-11-08: "it's floating too high", modal "Mid-door"): a
/// real body is rounded, its wheel arches are open, the floor seams and the boot leak at once - half the footprint
/// box floats it, so a Clio sits ~25 cm into the water over its sills (was ~13 cm, every wheel showing)
pub const SEALED: f32 = 0.5;
/// spin damping in water: per second, plus per (rad/s), times the share of the box under water
pub const ANG_LIN: f32 = 1.5;
pub const ANG_Q: f32 = 6.0;
/// FLOATING (no wheel on the ground; player 2026-11-07: "going up and downs artificially quick as a floating thing",
/// options modal "Heavy and slow"): the water a flat bottom drags along when it bobs, rho x pi/8 x width^2 x length
/// x the wet share of the bottom (a flat plate at the surface; ~4200 kg under an 800 kg Clio): every vertical and
/// rocking change of the frame - gravity, the lift - acts on the car + that water, so it rises and falls slowly
pub const ADDED_MASS_K: f32 = 0.392_699; // pi / 8
/// ... and a bobbing hull loses energy making waves: this share of the damping that would stop it dead
pub const WAVE_ZETA: f32 = 0.3;

// 2026-11-14 (player: "the current one is unrealistically stopping power", modal "Both": shallow AND deep). Measured
// before: 30 cm at 120 km/h = 15 g, half the speed gone in 5 m whatever the speed (a wall); 10 cm held every car near
// 70 km/h.
/// AQUAPLANING (NASA TN D-2056, Horne & Dreher 1963, p. 9 + fig. 17): a tyre's water drag grows with speed^2 up to the
/// hydroplaning speed Vp = 9 sqrt(p psi) knots, then falls "appreciably" as the tyres lift off and part less water;
/// at 25 psi to ~75 % of the peak by 1.6-2 Vp (fig. 17 b). A car tyre at TYRE_PSI: Vp 25.4 m/s = 91 km/h.
pub const TYRE_PSI: f32 = 30.0;
pub const AQ_FLOOR: f32 = 0.72;
pub const AQ_W: f32 = 0.4;
/// RIDE-UP: the water a moving body meets head on is thrown UP as well as aside (the rounded nose, the bumper lip, the
/// approach angle): a lift FACE_LIFT x the leading face's drag, at the leading corners. Never more than it takes to
/// lift that corner clear of the water within T_CLEAR, nor faster than sqrt(2 g depth) (thrown up that fast it comes to
/// rest at the surface): the water lifts the nose out, never launches it.
pub const FACE_LIFT: f32 = 1.0;
pub const T_CLEAR: f32 = 0.05;
/// PLANING: the floor between the leading and the trailing corners, when the trailing ones sit deeper (nose up, trim
/// tau), is a ramp the water runs under: the slice dh deep is turned DOWN by tau, so it lifts the trailing corners by
/// rho u^2 dh w sin tau and holds the car back by only rho u^2 dh w (1 - cos tau) (a skimming hull's high lift / drag).
/// Plus skin friction on the wet floor (turbulent plate ~0.003, + spray).
pub const CF_SKIN: f32 = 0.005;

/// the hydroplaning speed (m/s): 9 sqrt(psi) knots
pub fn vp() -> f32 {
    9.0 * libm_sqrt(TYRE_PSI) * 0.514_444
}

/// what share of the plain speed^2 tyre drag is left at speed u (1 up to Vp, NASA fig. 17 above it)
pub fn aquaplane(u: f32) -> f32 {
    let (u, vp) = (fabs(u), vp());
    if u <= vp {
        return 1.0;
    }
    let r = u / vp;
    let x = (r - 1.0) / AQ_W;
    (AQ_FLOOR + (1.0 - AQ_FLOOR) / (1.0 + x * x)) / (r * r)
}

/// one corner of the body box at this moment (world y values)
#[derive(Clone, Copy, Debug, Default)]
pub struct Corner {
    /// bottom of the tyre (the road under a wheel on the ground)
    pub tyre: f32,
    /// the body's sill above it
    pub sill: f32,
}

impl Corner {
    /// water over the tyre bottom, and over the sill (0..BOX_H)
    pub fn depths(&self, water: f32) -> (f32, f32) {
        ((water - self.tyre).max(0.0), (water - self.sill).clamp(0.0, BOX_H))
    }
}

/// upward force (N) on a corner: its box column under water, less what the flood took
pub fn lift(sub: f32, flood: f32, area: f32) -> f32 {
    // a leaking hull: what floats it is the air under the waterline = the water OUTSIDE minus the water already
    // INSIDE (flood = the inside's height, share of the box); the solid parts float by their own small volume
    let inside = flood.clamp(0.0, 1.0) * BOX_H;
    RHO * G * area * (SEALED * (sub - inside).max(0.0) + FULL_KEEP * sub)
}

/// the water inside after dt: flood[0] = engine bay, flood[1] = cabin (0..1), flood[2] = seconds wholly under. body_h = the corners' depth over the
/// sills, leak = 1 (intact) .. 1 + LEAK_DAMAGE (a wreck)
pub fn flood_step(flood: &mut [f32; 4], body_h: &[f32; 4], leak: f32, dt: f32) {
    let front = (body_h[0] + body_h[1]) * 0.5;
    let all = (body_h[0] + body_h[1] + body_h[2] + body_h[3]) * 0.25;
    if all <= 0.0 {
        flood[0] = (flood[0] - dt / T_DRAIN).max(0.0);
        flood[1] = (flood[1] - dt / T_DRAIN).max(0.0);
        return;
    }
    // water runs in at a rate set by the HEAD: the water outside (over the sills, share of the box) minus the water
    // already inside - as the inside catches up it slows, the car sits lower, a little more runs in: the slow creep
    // of a leaking hull (sqrt: flow through a gap ~ sqrt of the head)
    flood[0] = (flood[0] + leak * dt * libm_sqrt((front / BOX_H - flood[0]).max(0.0)) / T_BAY).min(1.0);
    // only once the WHOLE box is under (a dipped nose alone still has the cabin's air behind it), for RUSH_AFTER
    // (flood[2] = how long it has been)
    flood[2] = if body_h.iter().all(|&s| s >= BOX_H - 1e-3) { flood[2] + dt } else { 0.0 };
    let full = if flood[2] >= RUSH_AFTER { 1.0 } else { 0.0 };
    let nose = (body_h[0] >= BOX_H - 1e-3) as u8 as f32 * 0.5 + (body_h[1] >= BOX_H - 1e-3) as u8 as f32 * 0.5;
    let head = (all / BOX_H - flood[1]).max(0.0);
    flood[1] = (flood[1] + leak * dt * (libm_sqrt(head) / T_CAB + nose / T_TAIL + full / T_FULL)).min(1.0);
}

/// the share of each corner's lift the water inside has taken, at nose-down angle `pitch` (rad)
pub fn flood_lost(flood: &[f32; 4], pitch: f32) -> [f32; 4] {
    let (bay, cab) = (flood[0], flood[1]);
    let p = (pitch / POOL_RAD).clamp(0.0, POOL_MAX);
    let cab_f = (cab * (1.0 + p)).min(1.0);
    let cab_r = (2.0 * cab - cab_f).clamp(0.0, 1.0);
    let f = BAY_SHARE * bay + (1.0 - BAY_SHARE) * cab_f;
    [f, f, cab_r, cab_r]
}

/// the car's front to the water (m2) moving along a direction that is cos_f along the car and cos_s across it,
/// already weighted by Cd. tyre_h: mean water over the tyre bottoms (only up to the sills), x aquaplane() by the
/// caller; lead_h: water over the sills at the two LEADING corners (the face that meets the water head on; what
/// sits behind it is the planing floor, frame())
pub fn drag_area(tyre_h: f32, lead_h: f32, cos_f: f32, cos_s: f32, width: f32, length: f32) -> f32 {
    let (cf, cs) = (fabs(cos_f), fabs(cos_s));
    CD_TYRE * tyre_h * (cf * TYRE_W_FRONT + cs * TYRE_W_SIDE) + CD_BODY * lead_h * (cf * width + cs * length)
}

/// lift one corner by up to `j` (N s), never past the speed that clears its `depth` metres of water in T_CLEAR
fn lift_corner(b: &Body, v: &mut V3, w: &mut V3, p: V3, depth: f32, j: f32) {
    let r = sub(p, b.com);
    let rise = v[1] + w[2] * r[0] - w[0] * r[2]; // the corner's upward speed: v + (w x r), y
    // clear within T_CLEAR, but never faster than sqrt(2 g depth): thrown up that fast it comes to rest AT the surface
    let want = (depth / T_CLEAR).min(libm_sqrt(2.0 * G * depth)) - rise;
    if want <= 0.0 || j <= 0.0 {
        return;
    }
    // the impulse that changes that corner's upward speed by 1 m/s: 1 / (1/m + ((I^-1 (r x y)) x r).y)
    let irn = mat(&b.inv_inertia, cross(r, [0.0, 1.0, 0.0]));
    let k = b.inv_mass + irn[2] * r[0] - irn[0] * r[2];
    let j = j.min(want / k.max(1e-6));
    v[1] += j * b.inv_mass;
    let dw = mat(&b.inv_inertia, cross(r, [0.0, j, 0.0]));
    for k in 0..3 {
        w[k] += dw[k];
    }
}

/// speed factor after dt under quadratic drag F = 0.5 rho A u^2 (A already x Cd): implicit, so it never reverses
pub fn drag_factor(u: f32, area: f32, inv_mass: f32, dt: f32) -> f32 {
    1.0 / (1.0 + 0.5 * RHO * area * inv_mass * fabs(u) * dt)
}

/// heave: the wet bottom (m2) resisting vertical speed
pub fn heave_factor(w: f32, wet_area: f32, inv_mass: f32, dt: f32) -> f32 {
    1.0 / (1.0 + 0.5 * RHO * CD_HEAVE * wet_area * inv_mass * fabs(w) * dt)
}

/// spin damping factor after dt, `under` = the share of the box under water (0..1)
pub fn spin_factor(omega: f32, under: f32, dt: f32) -> f32 {
    1.0 / (1.0 + (ANG_LIN + ANG_Q * fabs(omega)) * under.clamp(0.0, 1.0) * dt)
}

// ---------------------------------------------------------------- the car's body, per frame

pub type V3 = [f32; 3];

fn fabs(x: f32) -> f32 {
    if x < 0.0 { -x } else { x }
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn mat(m: &[V3; 3], v: V3) -> V3 {
    [m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2], m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
     m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2]]
}
fn len2(x: f32, z: f32) -> f32 {
    libm_sqrt(x * x + z * z)
}
/// no_std: sqrt through the SSE instruction (f32::sqrt needs std)
/// how much of a corner's box column (BOX_H long from the sill at `sill_y` along the car's up, whose world y part is
/// `up_y`) is under the water at `water`, as the height of an upright column with the same share (0..BOX_H). On its
/// side the column still spans a quarter box (the body's width), so it never jumps all-or-nothing.
pub fn column_under(sill_y: f32, up_y: f32, water: f32) -> f32 {
    let top = sill_y + up_y * BOX_H;
    let (lo, hi) = if top >= sill_y { (sill_y, top) } else { (top, sill_y) };
    let span = (hi - lo).max(0.25 * BOX_H);
    let mid = 0.5 * (lo + hi);
    let lo = mid - 0.5 * span;
    ((water - lo) / span).clamp(0.0, 1.0) * BOX_H
}

/// asin for the angles here (|x| <= 1): atan(x / sqrt(1 - x^2)) by a few terms is plenty for a tilt; no libm
fn asin_small(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    // asin x = x + x^3/6 + 3x^5/40 + 5x^7/112 (to 60 deg within 0.3 deg)
    let x2 = x * x;
    x * (1.0 + x2 * (1.0 / 6.0 + x2 * (3.0 / 40.0 + x2 * 5.0 / 112.0)))
}

pub fn libm_sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // Newton from a bit-trick start: 4 rounds is float-exact for the ranges here (lengths 0.01..1000)
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fbd_1df5);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

/// what one frame of water does to a car's body
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// 1 = intact .. 1 + LEAK_DAMAGE = a wreck (lib.rs: from the crash damage)
    pub leak: f32,
    /// the car's own up (world): the box stands on the sills ALONG it - upside down it hangs below them (player
    /// 2026-11-08: "Intended behavior if we plunged to water at upside down?" - the box was measured along world up,
    /// so an upside-down car had no box in the water at all and dropped to the bottom)
    pub up: V3,
    pub com: V3,
    pub v: V3,
    pub w: V3,
    pub inv_mass: f32,
    pub inv_inertia: [V3; 3],
}

/// wheels 0, 1 front (left, right), 2, 3 rear: their hard points (world) and tyre bottoms (world y); `floating` =
/// none of them on the ground (Bullet leaves a wheel that touches nothing at its rest length)
#[derive(Clone, Copy, Debug)]
pub struct Wheels {
    pub hp: [V3; 4],
    pub tyre_y: [f32; 4],
    pub floating: bool,
}

/// one frame: the body's new linear + angular velocity, the corners' new flood levels. None = dry (only draining).
/// `prev` = the velocities this left the frame before (what the physics steps since then changed is what the added
/// water mass slows)
pub fn frame(b: &Body, wh: &Wheels, water: f32, flood: &mut [f32; 4], dt: f32, prev: Option<(V3, V3)>)
             -> Option<(V3, V3)> {
    if !(dt > 0.0) || !(b.inv_mass > 0.0) {
        return None;
    }
    let mut corners = [Corner::default(); 4];
    let mut tyre_h = [0f32; 4];
    let mut body_h = [0f32; 4];
    let mut wet = false;
    for i in 0..4 {
        corners[i] = Corner { tyre: wh.tyre_y[i], sill: wh.hp[i][1] - SILL_BELOW_HP * b.up[1] };
        let t = (water - corners[i].tyre).max(0.0);
        let s = column_under(corners[i].sill, b.up[1], water);
        // the tyre zone is only up to the sill; above it the body takes over
        tyre_h[i] = t.min((corners[i].sill - corners[i].tyre).max(0.0));
        body_h[i] = s;
        wet |= t > 0.0 || s > 0.0; // the tyres OR the body (upside down the tyres are in the air)
    }
    flood_step(flood, &body_h, b.leak, dt);
    if !wet {
        return None;
    }
    // the box from the wheels
    let width = len2(wh.hp[0][0] - wh.hp[1][0], wh.hp[0][2] - wh.hp[1][2]) + TRACK_PLUS;
    let mid_f = [(wh.hp[0][0] + wh.hp[1][0]) * 0.5, (wh.hp[0][2] + wh.hp[1][2]) * 0.5];
    let mid_r = [(wh.hp[2][0] + wh.hp[3][0]) * 0.5, (wh.hp[2][2] + wh.hp[3][2]) * 0.5];
    let wb = len2(mid_f[0] - mid_r[0], mid_f[1] - mid_r[1]);
    let length = wb + WHEELBASE_PLUS;
    let fwd = if wb > 0.01 { [(mid_f[0] - mid_r[0]) / wb, (mid_f[1] - mid_r[1]) / wb] } else { [0.0, 1.0] };
    let area_c = width * length * 0.25;
    // nose-down angle from the hard points (front axle below the rear = positive)
    let dy = (wh.hp[2][1] + wh.hp[3][1] - wh.hp[0][1] - wh.hp[1][1]) * 0.5;
    let hyp = libm_sqrt(dy * dy + wb * wb).max(1e-3);
    let (sin_p, cos_p) = (dy / hyp, wb / hyp);
    let pitch = if wb > 0.01 { asin_small(sin_p) } else { 0.0 };
    let lost = flood_lost(flood, pitch);

    let mut v = b.v;
    let mut w = b.w;
    // floating: the water dragged along (added mass) takes its share of every vertical / rocking change
    let wet: [f32; 4] = [0, 1, 2, 3].map(|i| (body_h[i] / 0.05).min(1.0));
    let wet_share = (wet[0] + wet[1] + wet[2] + wet[3]) * 0.25;
    let mass = 1.0 / b.inv_mass;
    // the water a floating car shoves is the water under its SEALED floor (open arches and the bay let it through)
    let added = if wh.floating { ADDED_MASS_K * RHO * SEALED * width * width * length * wet_share } else { 0.0 };
    let keep = mass / (mass + added);
    if let (Some((pv, pw)), true) = (prev, added > 0.0) {
        v[1] = pv[1] + (v[1] - pv[1]) * keep;
        for k in [0, 2] {
            w[k] = pw[k] + (w[k] - pw[k]) * keep; // roll + pitch (world x / z); yaw is not a bob
        }
    }
    // buoyancy at the corners (an impulse over this frame), on the car + its added water
    for i in 0..4 {
        if body_h[i] <= 0.0 {
            continue;
        }
        let j = lift(body_h[i], lost[i], area_c) * dt;
        v[1] += j * b.inv_mass * keep;
        // at the middle of the column's part under water (its centre of buoyancy)
        let along = if b.up[1] >= 0.0 { 0.5 * body_h[i] } else { BOX_H - 0.5 * body_h[i] };
        let p0 = [wh.hp[i][0] - SILL_BELOW_HP * b.up[0], corners[i].sill, wh.hp[i][2] - SILL_BELOW_HP * b.up[2]];
        let p = [p0[0] + b.up[0] * along, p0[1] + b.up[1] * along, p0[2] + b.up[2] * along];
        let r = sub(p, b.com);
        let dw = mat(&b.inv_inertia, cross(r, [0.0, j, 0.0]));
        for k in 0..3 {
            w[k] += dw[k] * if k == 1 { 1.0 } else { keep };
        }
    }
    // floating: wave-making damping, WAVE_ZETA of critical for the bob's own frequency
    if added > 0.0 {
        let stiff = RHO * G * SEALED * area_c * (wet[0] + wet[1] + wet[2] + wet[3]);
        let lam = 2.0 * WAVE_ZETA * libm_sqrt(stiff / (mass + added));
        let k = 1.0 / (1.0 + lam * dt);
        v[1] *= k;
        w[0] *= k;
        w[2] *= k;
    }
    // drag along the water
    let u = len2(v[0], v[2]);
    if u > 1e-3 {
        let (dx, dz) = (v[0] / u, v[2] / u);
        let cos_f = dx * fwd[0] + dz * fwd[1];
        let cos_s = dx * fwd[1] - dz * fwd[0];
        // the two corners furthest along the motion lead: they meet the water head on
        let along = [0, 1, 2, 3].map(|i| wh.hp[i][0] * dx + wh.hp[i][2] * dz);
        let mut order = [0usize, 1, 2, 3];
        for a in 1..4 {
            let mut c = a;
            while c > 0 && along[order[c]] > along[order[c - 1]] {
                order.swap(c, c - 1);
                c -= 1;
            }
        }
        let lead_h = (body_h[order[0]] + body_h[order[1]]) * 0.5;
        let trail_h = (body_h[order[2]] + body_h[order[3]]) * 0.5;
        let face = fabs(cos_f) * width + fabs(cos_s) * length;
        let q2 = RHO * u * u; // twice the dynamic pressure
        let sill_pt = |i: usize| [wh.hp[i][0] - SILL_BELOW_HP * b.up[0], corners[i].sill, wh.hp[i][2] - SILL_BELOW_HP * b.up[2]];
        // ride-up: the face's water lifts the leading corners
        if lead_h > 0.0 {
            let f_face = 0.5 * q2 * CD_BODY * lead_h * face;
            for &i in &order[..2] {
                if body_h[i] > 0.0 {
                    let j = FACE_LIFT * f_face * body_h[i] / (2.0 * lead_h) * dt;
                    lift_corner(b, &mut v, &mut w, sill_pt(i), body_h[i], j);
                }
            }
        }
        // planing: the floor ramp from the face down to the deeper trailing corners
        let dh = (trail_h - lead_h).max(0.0);
        let span = (along[order[0]] + along[order[1]] - along[order[2]] - along[order[3]]) * 0.5;
        let (sin_t, one_cos) = if dh > 0.0 && span > 0.1 {
            let s = (dh / libm_sqrt(dh * dh + span * span)).min(1.0);
            (s, s * s / (1.0 + libm_sqrt(1.0 - s * s))) // 1 - cos, without the cancellation
        } else {
            (0.0, 0.0)
        };
        if sin_t > 0.0 {
            let f_lift = q2 * dh * face * sin_t;
            let deep = body_h[order[2]] + body_h[order[3]];
            for &i in &order[2..] {
                if body_h[i] > 0.0 {
                    lift_corner(b, &mut v, &mut w, sill_pt(i), body_h[i], f_lift * body_h[i] / deep * dt);
                }
            }
        }
        let wet_area: f32 = (0..4).map(|i| area_c * (body_h[i] / 0.05).min(1.0)).sum();
        let mean = |a: &[f32; 4]| (a[0] + a[1] + a[2] + a[3]) * 0.25;
        // all as a 0.5 rho A u^2 area: the face + tyres, the ramp's (1 - cos tau) share, the skin
        let area = drag_area(mean(&tyre_h) * aquaplane(u), lead_h, cos_f, cos_s, width, length)
            + 2.0 * dh * face * one_cos + CF_SKIN * wet_area;
        let k = drag_factor(u, area, b.inv_mass, dt);
        v[0] *= k;
        v[2] *= k;
    }
    // heave + spin
    // the bottom facing the vertical motion: tilted, part of it is the front end (falls nose first a little faster)
    let tilt = fabs(cos_p) + BOX_H / length * fabs(sin_p);
    let wet_area: f32 = body_h.iter().map(|&s| area_c * (s / 0.05).min(1.0)).sum::<f32>() * tilt.min(1.0);
    v[1] *= heave_factor(v[1], wet_area, b.inv_mass * keep, dt);
    let under = body_h.iter().sum::<f32>() / (4.0 * BOX_H);
    let om = libm_sqrt(w[0] * w[0] + w[1] * w[1] + w[2] * w[2]);
    let k = spin_factor(om, under, dt);
    for x in w.iter_mut() {
        *x *= k;
    }
    Some((v, w))
}
