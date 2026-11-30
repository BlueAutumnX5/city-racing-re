//! Terrain shaping on the game's height grid (AltitudeMap.dat: 600 x 600 f32, sample r * 600 + c at x = 4c - 1200, z = 1200 - 4r).
//! No game addresses here, so every shape is tested against the real map. The live side is game/terraintool.rs.
//!
//! Every function returns the samples it would change as (index, new height), and whether the height limit stopped any of them. The
//! caller writes them, keeps the old ones for undo, and refreshes the land mesh. `guard` gives each sample a weight 0..1: 0 on a
//! bridge deck's end, rising to 1 a few metres away, so a deck is never buried or left hanging and the new land blends round it.
//! Roads, paint and sidewalks are NOT guarded any more (player 2026-11-12): they follow the land (roadmesh::roads_follow and co).

pub const SIDE: usize = 600;
pub const CELL_M: f32 = 4.0;
/// lowest ground allowed: the sea floor is just under the water. The highest is the game's own limit, see height_limit.
pub const H_MIN: f32 = -20.0;
/// the game's MaxAlt ([map+0x114]) when it cannot be read: the shipped map's
pub const MAX_ALT_SHIPPED: f32 = 80.0;
/// the factory multiplier at 0x00568594 (disp32 at 0x0043091E and three in GetExactAltitude); racemod `tallland` points them at 6.0
pub const K_SHIPPED: f32 = 2.0;
/// how far from a deck end the land is free again (guard rises from 0 to 1 over this)
pub const GUARD_M: f32 = 8.0;

/// The highest land the game copes with. Its terrain collision is a Bullet heightfield whose box runs to MaxAlt * K / 2 + 1 (wheels
/// fall through land above it), and GetExactAltitude casts its ray down from MaxAlt * K (land above that = the endless
/// "GetExactAltitude() error!" box). One metre under the lower of the two. Factory (K 2, MaxAlt 80): 80 m; `tallland` (K 6): 240 m.
pub fn height_limit(max_alt: f32, k: f32) -> f32 {
    let (a, k) = (if max_alt.is_finite() && max_alt > 0.0 && max_alt < 10_000.0 { max_alt } else { MAX_ALT_SHIPPED }, if k.is_finite() && k > 0.0 && k < 1000.0 { k } else { K_SHIPPED });
    (a * k / 2.0 + 1.0).min(a * k) - 1.0
}

/// what the editor says when a stroke reaches the limit; without the `tallland` patch it says how to get more room
pub fn limit_message(limit: f32, tall: bool) -> String {
    let mut s = format!("Height limit reached ({limit:.0} m)");
    if !tall {
        s += " - tick 'Tall land' in RE Control Panel and Apply to go higher";
    }
    s
}

/// A new height kept inside the allowed range: never above `top` (land already above it may stay where it is or go down, but not
/// up), never under H_MIN. The flag says the limit at the top stopped it.
pub fn cap(old: f32, new: f32, top: f32) -> (f32, bool) {
    let (lo, hi) = (H_MIN.min(old), top.max(old));
    if new > hi {
        (hi, true)
    } else if new < lo {
        (lo, false)
    } else {
        (new, false)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// up, at the brush's rate
    Raise,
    /// down
    Lower,
    /// towards the average of the neighbours: takes bumps and edges off
    Smooth,
    /// towards the height under the cursor when the stroke began
    Flatten,
    /// towards a chosen height
    SetHeight,
    /// at once to the stroke's start height plus the cliff height: a plateau or a pit with a vertical wall
    Cliff,
    /// into flat steps of `step` metres
    Terrace,
    /// natural bumps
    Roughen,
    /// slopes steeper than the rest angle slide down, as soil does
    Erode,
    /// two points: a straight even slope from one to the other
    Ramp,
    /// several points: a curved band at an even grade
    Path,
    /// two clicks on a road: the land under that stretch becomes a road bed (road_bed): level across, smooth along
    LevelRoad,
}

impl Shape {
    pub const ALL: [Shape; 12] = [
        Shape::Raise,
        Shape::Lower,
        Shape::Smooth,
        Shape::Flatten,
        Shape::SetHeight,
        Shape::Cliff,
        Shape::Terrace,
        Shape::Roughen,
        Shape::Erode,
        Shape::Ramp,
        Shape::Path,
        Shape::LevelRoad,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Raise => "Raise",
            Shape::Lower => "Lower",
            Shape::Smooth => "Smooth",
            Shape::Flatten => "Flatten",
            Shape::SetHeight => "Set height",
            Shape::Cliff => "Cliff",
            Shape::Terrace => "Terrace",
            Shape::Roughen => "Roughen",
            Shape::Erode => "Erode",
            Shape::Ramp => "Line ramp",
            Shape::Path => "Curve path",
            Shape::LevelRoad => "Level road",
        }
    }

    /// shaped by clicking points, not by holding the brush down
    pub fn by_points(self) -> bool {
        matches!(self, Shape::Ramp | Shape::Path | Shape::LevelRoad)
    }
}

/// how the brush fades towards its rim
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge {
    Soft,
    Linear,
    Hard,
}

impl Edge {
    pub fn name(self) -> &'static str {
        match self {
            Edge::Soft => "Soft",
            Edge::Linear => "Linear",
            Edge::Hard => "Hard",
        }
    }

    /// weight at t = distance / radius, 1 at the centre, 0 at and past the rim
    pub fn weight(self, t: f32) -> f32 {
        if t >= 1.0 {
            return 0.0;
        }
        let t = t.max(0.0);
        match self {
            Edge::Soft => {
                let s = 1.0 - t * t;
                s * s
            }
            Edge::Linear => 1.0 - t,
            Edge::Hard => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Brush {
    pub shape: Shape,
    pub edge: Edge,
    /// metres
    pub radius: f32,
    /// 0..1
    pub strength: f32,
    /// Set height's target, metres
    pub level: f32,
    /// Cliff: metres up (or down, negative) from the stroke's start
    pub cliff: f32,
    /// Terrace: metres per step
    pub step: f32,
}

impl Default for Brush {
    fn default() -> Self {
        Brush { shape: Shape::Raise, edge: Edge::Soft, radius: 16.0, strength: 0.5, level: 20.0, cliff: 8.0, step: 4.0 }
    }
}

pub fn pos(i: usize) -> (f32, f32) {
    ((i % SIDE) as f32 * CELL_M - 1200.0, 1200.0 - (i / SIDE) as f32 * CELL_M)
}

/// the sample nearest a point
pub fn nearest(x: f32, z: f32) -> usize {
    let c = ((x + 1200.0) / CELL_M).round().clamp(0.0, (SIDE - 1) as f32) as usize;
    let r = ((1200.0 - z) / CELL_M).round().clamp(0.0, (SIDE - 1) as f32) as usize;
    r * SIDE + c
}

/// the same bilinear height the game's 0x0042b9c0 gives
pub fn height(h: &[f32], x: f32, z: f32) -> f32 {
    let fx = ((x + 1200.0) / CELL_M).clamp(0.0, 598.999);
    let fz = ((1200.0 - z) / CELL_M).clamp(0.0, 598.999);
    let (c, r) = (fx as usize, fz as usize);
    let (u, v) = (fx - c as f32, fz - r as f32);
    let at = |rr: usize, cc: usize| h[rr * SIDE + cc];
    let a = at(r, c) * (1.0 - u) + at(r, c + 1) * u;
    let b = at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u;
    a * (1.0 - v) + b * v
}

/// the samples within `reach` metres of a point, one sample in from the map's edge (the land mesh needs its border)
pub fn around(x: f32, z: f32, reach: f32) -> Vec<usize> {
    let (c0, c1) = (((x - reach + 1200.0) / CELL_M).floor().max(1.0) as usize, ((x + reach + 1200.0) / CELL_M).ceil().min((SIDE - 2) as f32) as usize);
    let (r0, r1) = (((1200.0 - z - reach) / CELL_M).floor().max(1.0) as usize, ((1200.0 - z + reach) / CELL_M).ceil().min((SIDE - 2) as f32) as usize);
    let mut out = Vec::new();
    for r in r0..=r1 {
        for c in c0..=c1 {
            let i = r * SIDE + c;
            let (px, pz) = pos(i);
            if (px - x).hypot(pz - z) <= reach {
                out.push(i);
            }
        }
    }
    out
}

/// value noise, 0 centred, about -1..1, the same everywhere for the same place
fn noise(x: f32, z: f32) -> f32 {
    fn hash(a: i32, b: i32) -> f32 {
        let mut n = (a as u32).wrapping_mul(0x8da6_b343) ^ (b as u32).wrapping_mul(0xd816_3841);
        n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
        n ^= n >> 15;
        (n & 0xFFFF) as f32 / 32767.5 - 1.0
    }
    fn layer(x: f32, z: f32) -> f32 {
        let (xi, zi) = (x.floor(), z.floor());
        let (u, v) = (x - xi, z - zi);
        let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
        let (a, b) = (xi as i32, zi as i32);
        let top = hash(a, b) * (1.0 - u) + hash(a + 1, b) * u;
        let bot = hash(a, b + 1) * (1.0 - u) + hash(a + 1, b + 1) * u;
        top * (1.0 - v) + bot * v
    }
    layer(x / 24.0, z / 24.0) * 0.6 + layer(x / 9.0, z / 9.0) * 0.3 + layer(x / 4.0, z / 4.0) * 0.1
}

/// the rest angle for Erode, as a height step between neighbours 4 m apart (about 35 degrees)
const REST_STEP: f32 = 2.8;

/// One dab of a brush held down for `dt` seconds. `start` = the ground under the cursor when the stroke began (Flatten, Cliff).
/// `top` = height_limit. Returns the changes and whether the limit stopped any sample.
pub fn dab(h: &[f32], b: &Brush, x: f32, z: f32, start: f32, dt: f32, top: f32, guard: &dyn Fn(usize) -> f32) -> (Vec<(usize, f32)>, bool) {
    let mut out = Vec::new();
    let mut capped = false;
    let rate = (b.strength.clamp(0.0, 1.0) * dt * 4.0).min(1.0); // share of the way to a target per dab
    for i in around(x, z, b.radius) {
        let (px, pz) = pos(i);
        let w = b.edge.weight((px - x).hypot(pz - z) / b.radius.max(0.1)) * guard(i);
        if w <= 0.0 {
            continue;
        }
        let old = h[i];
        let toward = |t: f32, k: f32| old + (t - old) * (k * w).min(1.0);
        let new = match b.shape {
            Shape::Raise => old + b.strength * 8.0 * dt * w,
            Shape::Lower => old - b.strength * 8.0 * dt * w,
            Shape::Smooth => {
                let (r, c) = (i / SIDE, i % SIDE);
                let mut s = 0.0;
                for (dr, dc) in [(-1i32, -1i32), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                    s += h[(r as i32 + dr) as usize * SIDE + (c as i32 + dc) as usize];
                }
                toward(s / 8.0, rate * 2.0)
            }
            Shape::Flatten => toward(start, rate),
            Shape::SetHeight => toward(b.level, rate),
            Shape::Cliff => toward(start + b.cliff, 1.0),
            Shape::Terrace => {
                let s = b.step.max(0.5);
                toward((old / s).round() * s, rate)
            }
            Shape::Roughen => old + noise(px, pz) * b.strength * 3.0 * dt * w,
            Shape::Erode => {
                let (r, c) = (i / SIDE, i % SIDE);
                let mut give = 0.0;
                let mut take = 0.0;
                for (dr, dc) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let n = h[(r as i32 + dr) as usize * SIDE + (c as i32 + dc) as usize];
                    let d = old - n;
                    if d > REST_STEP {
                        give += (d - REST_STEP) * 0.25;
                    } else if -d > REST_STEP {
                        take += (-d - REST_STEP) * 0.25;
                    }
                }
                old + (take - give) * rate * w
            }
            Shape::Ramp | Shape::Path | Shape::LevelRoad => old,
        };
        let (new, hit) = cap(old, new, top);
        capped |= hit;
        if (new - old).abs() > 1e-5 {
            out.push((i, new));
        }
    }
    (out, capped)
}

/// nearest point on a segment: (distance, share along it 0..1)
fn to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dz * dz;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dz * t), t)
}

#[cfg(test)]
thread_local! {
    /// tests only: the ends as they were before 2026-11-27 (round flat pads), to measure the difference on the player's roads
    pub static OLD_ENDS: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// the nearest piece of a line to a point: (distance, height there, foot point)
fn nearest_on(p: (f32, f32), pts: &[(f32, f32, f32)]) -> (f32, f32, (f32, f32)) {
    let mut best = (f32::INFINITY, 0.0f32, (0.0f32, 0.0f32));
    for w in pts.windows(2) {
        let (d, t) = to_segment(p, (w[0].0, w[0].1), (w[1].0, w[1].1));
        if d < best.0 {
            best = (d, w[0].2 + (w[1].2 - w[0].2) * t, (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t));
        }
    }
    best
}

/// Where a point stands against a line: inside its span (0, the point itself), or past its first or last point by `back` metres
/// along that end's own direction, with the point straight across from it on the end's cross-section
fn past_end(p: (f32, f32), pts: &[(f32, f32, f32)]) -> (f32, (f32, f32)) {
    #[cfg(test)]
    if OLD_ENDS.with(|o| o.get()) {
        return (0.0, p);
    }
    let n = pts.len();
    let mut best = (f32::INFINITY, 0usize, 0.0f32);
    for (k, w) in pts.windows(2).enumerate() {
        let (d, t) = to_segment(p, (w[0].0, w[0].1), (w[1].0, w[1].1));
        if d < best.0 {
            best = (d, k, t);
        }
    }
    let (_, k, t) = best;
    let out = |e: (f32, f32, f32), nb: (f32, f32, f32)| -> Option<(f32, (f32, f32))> {
        let (dx, dz) = (e.0 - nb.0, e.1 - nb.1);
        let l = dx.hypot(dz);
        if l < 1e-4 {
            return None;
        }
        let dir = (dx / l, dz / l); // outward, past the end
        let back = (p.0 - e.0) * dir.0 + (p.1 - e.1) * dir.1;
        (back > 0.0).then_some((back, (p.0 - dir.0 * back, p.1 - dir.1 * back)))
    };
    if k == 0 && t <= 0.0 {
        if let Some(r) = out(pts[0], pts[1]) {
            return r;
        }
    }
    if k + 2 == n && t >= 1.0 {
        if let Some(r) = out(pts[n - 1], pts[n - 2]) {
            return r;
        }
    }
    (0.0, p)
}

/// The samples round a line, each moved by what `rule` makes of it (its new height, given the point and the land there; None:
/// out of reach). Past the line's first and last point there is no rule of its own (player 2026-11-27: the ends used to be round
/// flat pads at the end's height - "ruin my road if I try to continue a road ... uphill or downhill"): the change the rule makes
/// on the end's cross-section straight across is carried on, fading out over `end_fade` metres along the road. So the land past
/// an end keeps its own slope (a road going on climbing goes on climbing) and the band still blends into it.
fn sweep(h: &[f32], pts: &[(f32, f32, f32)], reach: f32, end_fade: f32, top: f32, guard: &dyn Fn(usize) -> f32, rule: &dyn Fn((f32, f32), f32) -> Option<f32>) -> (Vec<(usize, f32)>, bool) {
    let mut out = Vec::new();
    let mut capped = false;
    if pts.len() < 2 {
        return (out, capped);
    }
    let mut seen = std::collections::BTreeSet::new();
    for w in pts.windows(2) {
        let mid = ((w[0].0 + w[1].0) * 0.5, (w[0].1 + w[1].1) * 0.5);
        for i in around(mid.0, mid.1, (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) * 0.5 + reach) {
            seen.insert(i);
        }
    }
    for i in seen {
        let g = guard(i);
        if g <= 0.0 {
            continue;
        }
        let p = pos(i);
        let old = h[i];
        let (back, at) = past_end(p, pts);
        let change = if back <= 0.0 {
            match rule(p, old) {
                Some(v) => v - old,
                None => continue,
            }
        } else {
            let fade = Edge::Soft.weight(back / end_fade.max(0.1));
            if fade <= 0.0 {
                continue;
            }
            let o = height(h, at.0, at.1);
            match rule(at, o) {
                Some(v) => (v - o) * fade,
                None => continue,
            }
        };
        let (new, hit) = cap(old, old + change * g, top);
        capped |= hit;
        if (new - old).abs() > 1e-5 {
            out.push((i, new));
        }
    }
    (out, capped)
}

/// A band along a line of points (x, z, height): flat across, an even grade along each piece between points, `half` metres each side
/// at full strength, then fading over `fade` metres into the land as it was; past its ends fading out along it (sweep). Ramp is this
/// with two points. `top` as for dab.
pub fn band(h: &[f32], pts: &[(f32, f32, f32)], half: f32, fade: f32, edge: Edge, top: f32, guard: &dyn Fn(usize) -> f32) -> (Vec<(usize, f32)>, bool) {
    let reach = half + fade;
    let rule = |p: (f32, f32), old: f32| -> Option<f32> {
        let (d, target, _) = nearest_on(p, pts);
        if d > reach {
            return None;
        }
        let w = if d <= half { 1.0 } else { edge.weight((d - half) / fade.max(0.1)) };
        Some(old + (target - old) * w)
    };
    sweep(h, pts, reach, fade, top, guard, &rule)
}

// ---- Road bed (player 2026-11-22, list items 5 + 8; modal: "Level road" = 2 clicks on a road, side blend slider from 8 m) ----------
// Tool 1 "Ground: Flatten" makes this bed before a new road is laid; tool 8 "Level road" makes it under a stretch of an existing road.
// The road's height along it is the land under its centre, smoothed ALONG the road (bumps go, hills stay); ACROSS the road the land is
// level, so a road on a cliff side no longer leans toward the drop; beside it the bed blends back into the land as it was.

/// the land is level this far past the road's edge too (the shoulder: wheels running wide must not drop off)
pub const BED_SHOULDER_M: f32 = 1.0;
/// side blend slider (metres from the shoulder to the land as it was)
pub const BED_FADE_MIN: f32 = 2.0;
pub const BED_FADE_MAX: f32 = 30.0;
pub const BED_FADE_DEFAULT: f32 = 8.0;
/// smooth-along slider: about the length of the bumps that go (0 = none: the land under the centre as it is, only levelled across)
pub const BED_ALONG_MIN: f32 = 0.0;
pub const BED_ALONG_MAX: f32 = 120.0;
pub const BED_ALONG_DEFAULT: f32 = 40.0;
/// a bed never lowers land to within this of the water (a bank is never cut open), and never touches land under the water
pub const BED_SHORE_CLEAR_M: f32 = 1.0;

/// The bed's height at each point of a road's centre line: the land there, smoothed along the road over about `along` metres. The two
/// ends keep their own land height exactly, so the road still meets what it joins. (Gaussian of sigma along / 3 on what the land does
/// beyond the straight grade between the ends, mirrored with its sign turned at each end: that is what keeps the ends where they are.)
pub fn bed_profile(h: &[f32], line: &[(f32, f32)], along: f32) -> Vec<f32> {
    let raw: Vec<f32> = line.iter().map(|p| height(h, p.0, p.1)).collect();
    let n = raw.len();
    if n < 3 || along <= 0.0 {
        return raw;
    }
    let mut s = vec![0.0f32; n];
    for i in 1..n {
        s[i] = s[i - 1] + (line[i].0 - line[i - 1].0).hypot(line[i].1 - line[i - 1].1);
    }
    let len = s[n - 1].max(1e-3);
    let base = |d: f32| raw[0] + (raw[n - 1] - raw[0]) * d / len;
    let res: Vec<f32> = (0..n).map(|i| raw[i] - base(s[i])).collect();
    let sigma = along / 3.0;
    let k = |d: f32| (-(d * d) / (2.0 * sigma * sigma)).exp();
    (0..n)
        .map(|i| {
            if i == 0 || i == n - 1 {
                return raw[i];
            }
            let (mut sum, mut wsum) = (0.0f32, 0.0f32);
            for j in 0..n {
                // the sample, and its mirrors past each end (sign turned: what the road does is held to 0 at the ends)
                for (at, v) in [(s[j], res[j]), (-s[j], -res[j]), (2.0 * len - s[j], -res[j])] {
                    let w = k(s[i] - at);
                    sum += w * v;
                    wsum += w;
                }
            }
            base(s[i]) + if wsum > 0.0 { sum / wsum } else { 0.0 }
        })
        .collect()
}

/// The bed under a road: centre line `line` (any spacing, a few metres is right), the road's half width `half` (the shoulder is added
/// here), side blend `fade`, smooth-along `along`. Land under `water` is never touched, and land is never lowered to within
/// BED_SHORE_CLEAR_M of it. `top` and `guard` as for band. Returns the changes and whether the height limit stopped any.
pub fn road_bed(h: &[f32], line: &[(f32, f32)], half: f32, fade: f32, along: f32, water: f32, top: f32, guard: &dyn Fn(usize) -> f32) -> (Vec<(usize, f32)>, bool) {
    road_bed_side(h, line, half, fade, along, water, top, guard, BedSide::Pull)
}

/// what the side blend does to the land beside the road
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BedSide {
    /// pulled toward the road's height, fading out: cut and fill banks (a cliff beside the road moves back by the blend width)
    Pull,
    /// the change made at the road's edge carried outward, fading out: the land keeps its shape (a cliff stays a cliff), only
    /// lifted or lowered by what the road's edge needed
    Carry,
}

pub fn road_bed_side(h: &[f32], line: &[(f32, f32)], half: f32, fade: f32, along: f32, water: f32, top: f32, guard: &dyn Fn(usize) -> f32, side: BedSide) -> (Vec<(usize, f32)>, bool) {
    if line.len() < 2 {
        return (Vec::new(), false);
    }
    let prof = bed_profile(h, line, along);
    let pts: Vec<(f32, f32, f32)> = line.iter().zip(&prof).map(|(p, y)| (p.0, p.1, *y)).collect();
    let flat = half + BED_SHOULDER_M;
    let fade = fade.max(0.1);
    let (ch, capped) = match side {
        BedSide::Pull => band(h, &pts, flat, fade, Edge::Soft, top, guard),
        BedSide::Carry => carry_band(h, &pts, flat, fade, top, guard),
    };
    let out = ch
        .into_iter()
        .filter_map(|(i, new)| {
            let old = h[i];
            if old < water {
                return None;
            }
            // lowered: never nearer the water than the clearance (land already nearer stays where it is)
            let new = if new < old { new.max(old.min(water + BED_SHORE_CLEAR_M)) } else { new };
            ((new - old).abs() > 1e-5).then_some((i, new))
        })
        .collect();
    (out, capped)
}

/// band() for BedSide::Carry: flat to the line's height within `flat` of it; beyond, out to `flat + fade`, each sample moves by the
/// change the bed made at the band's edge straight between it and the line (that edge point's land against the line's height there),
/// times the Soft weight. Continuous at the edge; a cliff beside the road keeps its shape.
fn carry_band(h: &[f32], pts: &[(f32, f32, f32)], flat: f32, fade: f32, top: f32, guard: &dyn Fn(usize) -> f32) -> (Vec<(usize, f32)>, bool) {
    let reach = flat + fade;
    let rule = |p: (f32, f32), old: f32| -> Option<f32> {
        // the nearest piece of the line: distance, height there, and the foot point on the line
        let (d, target, foot) = nearest_on(p, pts);
        if d > reach {
            return None;
        }
        if d <= flat {
            return Some(target);
        }
        let k = flat / d.max(1e-3);
        let edge = (foot.0 + (p.0 - foot.0) * k, foot.1 + (p.1 - foot.1) * k);
        Some(old + (target - height(h, edge.0, edge.1)) * Edge::Soft.weight((d - flat) / fade))
    };
    sweep(h, pts, reach, fade, top, guard, &rule)
}

/// Weights for `guard`: 0 on protected samples, rising evenly to 1 at GUARD_M metres from the nearest one. Worked out once for a box
/// of samples (a two-pass distance sweep), so a dab costs nothing extra. Samples outside the box are free (1).
pub struct Guard {
    c0: usize,
    r0: usize,
    w: usize,
    hgt: usize,
    d: Vec<f32>,
}

impl Guard {
    pub fn new(x: f32, z: f32, reach: f32, protected: &dyn Fn(usize) -> bool) -> Guard {
        let reach = reach + GUARD_M + CELL_M;
        let c0 = ((x - reach + 1200.0) / CELL_M).floor().clamp(0.0, (SIDE - 1) as f32) as usize;
        let c1 = ((x + reach + 1200.0) / CELL_M).ceil().clamp(0.0, (SIDE - 1) as f32) as usize;
        let r0 = ((1200.0 - z - reach) / CELL_M).floor().clamp(0.0, (SIDE - 1) as f32) as usize;
        let r1 = ((1200.0 - z + reach) / CELL_M).ceil().clamp(0.0, (SIDE - 1) as f32) as usize;
        let (w, hgt) = (c1 - c0 + 1, r1 - r0 + 1);
        let big: f32 = 1e6;
        let mut d: Vec<f32> = vec![big; w * hgt];
        for r in 0..hgt {
            for c in 0..w {
                if protected((r0 + r) * SIDE + c0 + c) {
                    d[r * w + c] = 0.0;
                }
            }
        }
        let (s, g) = (CELL_M, CELL_M * std::f32::consts::SQRT_2);
        for r in 0..hgt {
            for c in 0..w {
                let mut v = d[r * w + c];
                if c > 0 {
                    v = v.min(d[r * w + c - 1] + s);
                }
                if r > 0 {
                    v = v.min(d[(r - 1) * w + c] + s);
                    if c > 0 {
                        v = v.min(d[(r - 1) * w + c - 1] + g);
                    }
                    if c + 1 < w {
                        v = v.min(d[(r - 1) * w + c + 1] + g);
                    }
                }
                d[r * w + c] = v;
            }
        }
        for r in (0..hgt).rev() {
            for c in (0..w).rev() {
                let mut v = d[r * w + c];
                if c + 1 < w {
                    v = v.min(d[r * w + c + 1] + s);
                }
                if r + 1 < hgt {
                    v = v.min(d[(r + 1) * w + c] + s);
                    if c + 1 < w {
                        v = v.min(d[(r + 1) * w + c + 1] + g);
                    }
                    if c > 0 {
                        v = v.min(d[(r + 1) * w + c - 1] + g);
                    }
                }
                d[r * w + c] = v;
            }
        }
        Guard { c0, r0, w, hgt, d }
    }

    /// no protection anywhere
    pub fn none() -> Guard {
        Guard { c0: 0, r0: 0, w: 0, hgt: 0, d: Vec::new() }
    }

    pub fn weight(&self, i: usize) -> f32 {
        let (r, c) = (i / SIDE, i % SIDE);
        if c < self.c0 || r < self.r0 || c >= self.c0 + self.w || r >= self.r0 + self.hgt {
            return 1.0;
        }
        let d = self.d[(r - self.r0) * self.w + c - self.c0];
        if d <= 0.0 {
            0.0
        } else {
            // the first ring past a road stays put too: the road's own edge vertices sit there
            ((d - CELL_M) / GUARD_M).clamp(0.0, 1.0)
        }
    }

    pub fn covers(&self, x: f32, z: f32, reach: f32) -> bool {
        if self.w == 0 {
            return false;
        }
        let (c, r) = (((x + 1200.0) / CELL_M) as isize, ((1200.0 - z) / CELL_M) as isize);
        let m = ((reach + GUARD_M) / CELL_M).ceil() as isize + 1;
        c - m >= self.c0 as isize && r - m >= self.r0 as isize && c + m < (self.c0 + self.w) as isize && r + m < (self.r0 + self.hgt) as isize
    }
}

// ---- Smooth beside roads (player 2026-11-27: "if I have a cliff next to it, make it so the smooth brush won't affect the road by
// smoothing the road with the cliffs, making the road turned to the sides and making the car roll over") -------------------------
// Plain Smooth pulls each sample toward its 8 neighbours: a road sample beside a cliff is pulled up the cliff, so the road leans.
// With "Roads kept level" (C, on by default) a sample under a road (or within ROAD_PAST_M of its edge) looks only along its road,
// through the road's crown: toward the crown's height here and a cell ahead and behind. So the road comes level across and loses its
// bumps along, whatever is beside it; the land beside it is smoothed as before (a cliff can soften, it never drags the road).

/// land this far past a road's edge counts as the road's. One cell and a bit: the land between samples is blended from the four
/// round it, so the road's edge takes its height from samples up to a cell outside the road (measured on the player's world
/// 2026-11-27: with 1 m a 31 m cliff beside (538, -541) still leaned the road 12.5 %)
pub const ROAD_PAST_M: f32 = CELL_M + 0.5;

/// a land sample's road: which way it runs (unit) and the point of its crown straight across from the sample
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnRoad {
    pub along: (f32, f32),
    pub crown: (f32, f32),
}

/// the samples round a brush that lie under roads, worked out once for a box (like Guard), so a dab costs nothing extra
pub struct RoadSamples {
    c0: usize,
    r0: usize,
    w: usize,
    hgt: usize,
    on: Vec<Option<OnRoad>>,
}

impl RoadSamples {
    /// `probe` says for a sample whether it is a road's and which (game side: junction::Field::on_road)
    pub fn new(x: f32, z: f32, reach: f32, probe: &dyn Fn(usize) -> Option<OnRoad>) -> RoadSamples {
        let reach = reach + CELL_M;
        let c0 = ((x - reach + 1200.0) / CELL_M).floor().clamp(0.0, (SIDE - 1) as f32) as usize;
        let c1 = ((x + reach + 1200.0) / CELL_M).ceil().clamp(0.0, (SIDE - 1) as f32) as usize;
        let r0 = ((1200.0 - z - reach) / CELL_M).floor().clamp(0.0, (SIDE - 1) as f32) as usize;
        let r1 = ((1200.0 - z + reach) / CELL_M).ceil().clamp(0.0, (SIDE - 1) as f32) as usize;
        let (w, hgt) = (c1 - c0 + 1, r1 - r0 + 1);
        let mut on = Vec::with_capacity(w * hgt);
        for r in 0..hgt {
            for c in 0..w {
                on.push(probe((r0 + r) * SIDE + c0 + c));
            }
        }
        RoadSamples { c0, r0, w, hgt, on }
    }

    pub fn get(&self, i: usize) -> Option<OnRoad> {
        let (r, c) = (i / SIDE, i % SIDE);
        if c < self.c0 || r < self.r0 || c >= self.c0 + self.w || r >= self.r0 + self.hgt {
            return None;
        }
        self.on[(r - self.r0) * self.w + c - self.c0]
    }

    /// the box holds a brush of `reach` at (x, z) with a cell to spare
    pub fn covers(&self, x: f32, z: f32, reach: f32) -> bool {
        if self.w == 0 {
            return false;
        }
        let (c, r) = (((x + 1200.0) / CELL_M) as isize, ((1200.0 - z) / CELL_M) as isize);
        let m = (reach / CELL_M).ceil() as isize + 1;
        c - m >= self.c0 as isize && r - m >= self.r0 as isize && c + m < (self.c0 + self.w) as isize && r + m < (self.r0 + self.hgt) as isize
    }

    /// how many samples of the box are a road's
    pub fn count(&self) -> usize {
        self.on.iter().filter(|o| o.is_some()).count()
    }
}

/// dab() where `road` names the samples under roads: Smooth keeps those level across (see above); every other shape as dab()
pub fn dab_roads(h: &[f32], b: &Brush, x: f32, z: f32, start: f32, dt: f32, top: f32, guard: &dyn Fn(usize) -> f32, road: &dyn Fn(usize) -> Option<OnRoad>) -> (Vec<(usize, f32)>, bool) {
    if b.shape != Shape::Smooth {
        return dab(h, b, x, z, start, dt, top, guard);
    }
    let mut out = Vec::new();
    let mut capped = false;
    let rate = (b.strength.clamp(0.0, 1.0) * dt * 4.0).min(1.0);
    for i in around(x, z, b.radius) {
        let (px, pz) = pos(i);
        let w = b.edge.weight((px - x).hypot(pz - z) / b.radius.max(0.1)) * guard(i);
        if w <= 0.0 {
            continue;
        }
        let old = h[i];
        let target = match road(i) {
            Some(o) => {
                let ((cx, cz), (ax, az)) = (o.crown, o.along);
                (height(h, cx + ax * CELL_M, cz + az * CELL_M) + height(h, cx, cz) + height(h, cx - ax * CELL_M, cz - az * CELL_M)) / 3.0
            }
            None => {
                let (r, c) = (i / SIDE, i % SIDE);
                let mut s = 0.0;
                for (dr, dc) in [(-1i32, -1i32), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                    s += h[(r as i32 + dr) as usize * SIDE + (c as i32 + dc) as usize];
                }
                s / 8.0
            }
        };
        let new = old + (target - old) * (rate * 2.0 * w).min(1.0);
        let (new, hit) = cap(old, new, top);
        capped |= hit;
        if (new - old).abs() > 1e-5 {
            out.push((i, new));
        }
    }
    (out, capped)
}

/// height change at a point between two versions of the map: what an object standing there must follow
pub fn lift_at(old: &[f32], new: &[f32], x: f32, z: f32) -> f32 {
    height(new, x, z) - height(old, x, z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(y: f32) -> Vec<f32> {
        vec![y; SIDE * SIDE]
    }

    fn apply(h: &mut [f32], ch: &[(usize, f32)]) {
        for &(i, v) in ch {
            h[i] = v;
        }
    }

    const FREE: &dyn Fn(usize) -> f32 = &|_| 1.0;
    /// far over anything a test makes: the limit itself has its own tests
    const TOP: f32 = 1000.0;

    #[test]
    fn samples_sit_where_the_game_puts_them() {
        assert_eq!(pos(0), (-1200.0, 1200.0));
        assert_eq!(pos(SIDE + 1), (-1196.0, 1196.0));
        assert_eq!(nearest(-1196.4, 1195.7), SIDE + 1);
        let mut h = flat(0.0);
        h[300 * SIDE + 300] = 8.0;
        let (x, z) = pos(300 * SIDE + 300);
        assert!((height(&h, x, z) - 8.0).abs() < 1e-4);
        assert!((height(&h, x + 2.0, z) - 4.0).abs() < 1e-4);
    }

    #[test]
    fn raise_and_lower_mirror_each_other_and_stay_in_the_brush() {
        let h = flat(10.0);
        let b = Brush { radius: 20.0, ..Brush::default() };
        let up = dab(&h, &b, 0.0, 0.0, 10.0, 0.1, TOP, FREE).0;
        let down = dab(&h, &Brush { shape: Shape::Lower, ..b }, 0.0, 0.0, 10.0, 0.1, TOP, FREE).0;
        assert_eq!(up.len(), down.len());
        for (a, c) in up.iter().zip(&down) {
            assert_eq!(a.0, c.0);
            assert!(((a.1 - 10.0) + (c.1 - 10.0)).abs() < 1e-4);
            let (x, z) = pos(a.0);
            assert!(x.hypot(z) < 20.0);
        }
        let centre = up.iter().find(|c| c.0 == nearest(0.0, 0.0)).unwrap().1;
        assert!((centre - 10.4).abs() < 1e-3, "{centre}");
    }

    #[test]
    fn soft_fades_linear_is_straight_hard_is_a_wall() {
        assert_eq!(Edge::Soft.weight(0.0), 1.0);
        assert!(Edge::Soft.weight(0.9) < 0.05);
        assert!((Edge::Linear.weight(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(Edge::Hard.weight(0.99), 1.0);
        assert_eq!(Edge::Hard.weight(1.0), 0.0);
    }

    #[test]
    fn a_cliff_is_a_flat_top_with_a_wall_one_sample_wide() {
        let h = flat(5.0);
        let b = Brush { shape: Shape::Cliff, edge: Edge::Hard, radius: 24.0, cliff: 10.0, ..Brush::default() };
        let mut m = h.clone();
        apply(&mut m, &dab(&h, &b, 0.0, 0.0, 5.0, 0.016, TOP, FREE).0);
        assert_eq!(m[nearest(0.0, 0.0)], 15.0);
        assert_eq!(m[nearest(20.0, 0.0)], 15.0);
        assert_eq!(m[nearest(28.0, 0.0)], 5.0);
        // a pit the other way
        let mut p = h.clone();
        apply(&mut p, &dab(&h, &Brush { cliff: -6.0, ..b }, 0.0, 0.0, 5.0, 0.016, TOP, FREE).0);
        assert_eq!(p[nearest(0.0, 0.0)], -1.0);
    }

    #[test]
    fn flatten_and_set_height_go_to_their_target_and_not_past_it() {
        let mut h = flat(0.0);
        for (k, v) in h.iter_mut().enumerate() {
            *v = (k % SIDE) as f32 * 0.1;
        }
        let b = Brush { shape: Shape::Flatten, strength: 1.0, radius: 12.0, edge: Edge::Hard, ..Brush::default() };
        let mut m = h.clone();
        for _ in 0..40 {
            let ch = dab(&m, &b, 0.0, 0.0, 30.0, 0.1, TOP, FREE).0;
            apply(&mut m, &ch);
        }
        assert!((m[nearest(0.0, 0.0)] - 30.0).abs() < 1e-3);
        let s = Brush { shape: Shape::SetHeight, level: 42.0, ..b };
        for _ in 0..40 {
            let ch = dab(&m, &s, 0.0, 0.0, 0.0, 0.1, TOP, FREE).0;
            apply(&mut m, &ch);
        }
        assert!((m[nearest(4.0, 4.0)] - 42.0).abs() < 1e-3);
    }

    /// a road along x at z 0, half width 6: the samples within 6 + ROAD_PAST_M of its centre are its own
    fn road_x(i: usize) -> Option<OnRoad> {
        let (x, z) = pos(i);
        (z.abs() <= 6.0 + ROAD_PAST_M).then_some(OnRoad { along: (1.0, 0.0), crown: (x, 0.0) })
    }

    /// how much the road leans: its land 4 m each side of the crown, worst over a stretch
    fn lean(h: &[f32]) -> f32 {
        (-6..=6).map(|k| (height(h, k as f32 * 4.0, 4.0) - height(h, k as f32 * 4.0, -4.0)).abs() / 8.0).fold(0.0, f32::max)
    }

    /// player 2026-11-27: Smooth next to a cliff must not lean the road (the car rolls over). Plain smoothing does (the cliff pulls
    /// the road's near side up); with the road named it stays level across, while the cliff beside it is still smoothed
    #[test]
    fn smooth_beside_a_cliff_keeps_the_road_level_across() {
        // level road land at 10 m, a 20 m cliff from 12 m north of its centre
        let mut h = flat(10.0);
        for (i, v) in h.iter_mut().enumerate() {
            if pos(i).1 >= 12.0 {
                *v = 30.0;
            }
        }
        let b = Brush { shape: Shape::Smooth, strength: 1.0, radius: 24.0, ..Brush::default() };
        let (mut plain, mut kept) = (h.clone(), h.clone());
        for _ in 0..60 {
            let ch = dab(&plain, &b, 0.0, 8.0, 0.0, 0.1, TOP, FREE).0;
            apply(&mut plain, &ch);
            let ch = dab_roads(&kept, &b, 0.0, 8.0, 0.0, 0.1, TOP, FREE, &road_x).0;
            apply(&mut kept, &ch);
        }
        assert!(lean(&plain) > 0.15, "plain Smooth leans the road (the bug): {}", lean(&plain));
        assert!(lean(&kept) < 0.01, "kept level: {}", lean(&kept));
        // the cliff's foot beside the road was smoothed all the same
        let foot = nearest(0.0, 12.0);
        assert!(kept[foot] < 29.0, "cliff foot {}", kept[foot]);
        // the road's own land: where it was (nothing beside it lifted it)
        assert!((height(&kept, 0.0, 0.0) - 10.0).abs() < 0.05);
    }

    /// on a road the smooth takes bumps out along it, and a road already leaning comes level toward its crown
    #[test]
    fn smooth_on_a_road_takes_bumps_out_along_and_levels_across() {
        let mut h = flat(10.0);
        for (i, v) in h.iter_mut().enumerate() {
            let (x, z) = pos(i);
            *v += 0.08 * z + if (x / 4.0).round() as i32 % 2 == 0 { 0.6 } else { 0.0 }; // 8 % across, bumps every 8 m along
        }
        let bump = |h: &[f32]| (-4..4).map(|k| (height(h, k as f32 * 4.0, 0.0) - height(h, k as f32 * 4.0 + 4.0, 0.0)).abs()).fold(0.0, f32::max);
        let b = Brush { shape: Shape::Smooth, strength: 1.0, radius: 40.0, edge: Edge::Hard, ..Brush::default() };
        let mut m = h.clone();
        for _ in 0..80 {
            let ch = dab_roads(&m, &b, 0.0, 0.0, 0.0, 0.1, TOP, FREE, &road_x).0;
            apply(&mut m, &ch);
        }
        assert!(bump(&m) < bump(&h) * 0.2, "bumps {} -> {}", bump(&h), bump(&m));
        assert!(lean(&m) < lean(&h) * 0.2, "lean {} -> {}", lean(&h), lean(&m));
        // the other shapes do what they always did
        let r = Brush { shape: Shape::Raise, ..b };
        assert_eq!(dab_roads(&h, &r, 0.0, 0.0, 0.0, 0.1, TOP, FREE, &road_x), dab(&h, &r, 0.0, 0.0, 0.0, 0.1, TOP, FREE));
        // with no road named Smooth is the plain one, byte for byte
        let s = Brush { shape: Shape::Smooth, edge: Edge::Soft, ..b };
        assert_eq!(dab_roads(&h, &s, 3.0, 5.0, 0.0, 0.1, TOP, FREE, &|_| None), dab(&h, &s, 3.0, 5.0, 0.0, 0.1, TOP, FREE));
        // the samples' box
        let rs = RoadSamples::new(0.0, 0.0, 20.0, &road_x);
        assert!(rs.covers(0.0, 0.0, 16.0) && !rs.covers(0.0, 0.0, 40.0));
        assert_eq!(rs.get(nearest(0.0, 4.0)), road_x(nearest(0.0, 4.0)));
        assert_eq!(rs.get(nearest(0.0, 16.0)), None);
        assert_eq!(rs.get(nearest(500.0, 0.0)), None, "outside the box: no road known");
        assert!(rs.count() > 0);
    }

    #[test]
    fn smooth_takes_a_spike_down_and_roughen_and_erode_behave() {
        let mut h = flat(10.0);
        let c = nearest(0.0, 0.0);
        h[c] = 30.0;
        let b = Brush { shape: Shape::Smooth, strength: 1.0, radius: 12.0, ..Brush::default() };
        let mut m = h.clone();
        apply(&mut m, &dab(&h, &b, 0.0, 0.0, 0.0, 0.1, TOP, FREE).0);
        assert!(m[c] < 25.0);
        // roughen: the same place gets the same bumps, and they average out near zero
        let r = Brush { shape: Shape::Roughen, strength: 1.0, radius: 60.0, ..Brush::default() };
        let a = dab(&flat(10.0), &r, 0.0, 0.0, 0.0, 0.1, TOP, FREE).0;
        assert_eq!(a, dab(&flat(10.0), &r, 0.0, 0.0, 0.0, 0.1, TOP, FREE).0);
        let mean: f32 = a.iter().map(|c| c.1 - 10.0).sum::<f32>() / a.len() as f32;
        assert!(mean.abs() < 0.05 && a.iter().any(|c| (c.1 - 10.0).abs() > 0.02), "{mean}");
        // erode: a wall leans over, and the soil is kept, not lost
        let mut w = flat(0.0);
        for (k, v) in w.iter_mut().enumerate() {
            if k % SIDE >= 300 {
                *v = 20.0;
            }
        }
        let before: f32 = w.iter().sum();
        let e = Brush { shape: Shape::Erode, strength: 1.0, radius: 30.0, edge: Edge::Hard, ..Brush::default() };
        let (x, _) = pos(300);
        let ch = dab(&w, &e, x - 2.0, 0.0, 0.0, 0.25, TOP, FREE).0;
        let mut w2 = w.clone();
        apply(&mut w2, &ch);
        let after: f32 = w2.iter().sum();
        assert!(w2[nearest(x, 0.0)] < 20.0 && w2[nearest(x - 4.0, 0.0)] > 0.0);
        assert!((after - before).abs() < 1.0, "{before} {after}");
    }

    #[test]
    fn terrace_makes_steps() {
        let mut h = flat(0.0);
        for (k, v) in h.iter_mut().enumerate() {
            *v = (k % SIDE) as f32 * 0.37;
        }
        let b = Brush { shape: Shape::Terrace, step: 4.0, strength: 1.0, edge: Edge::Hard, radius: 40.0, ..Brush::default() };
        let mut m = h.clone();
        for _ in 0..30 {
            let ch = dab(&m, &b, 0.0, 0.0, 0.0, 0.1, TOP, FREE).0;
            apply(&mut m, &ch);
        }
        for i in around(0.0, 0.0, 36.0) {
            assert!((m[i] / 4.0 - (m[i] / 4.0).round()).abs() < 0.01, "{}", m[i]);
        }
    }

    #[test]
    fn a_ramp_is_an_even_slope_and_fades_out_at_its_sides() {
        let h = flat(0.0);
        let ch = band(&h, &[(0.0, 0.0, 0.0), (100.0, 0.0, 20.0)], 6.0, 10.0, Edge::Soft, TOP, FREE).0;
        let mut m = h.clone();
        apply(&mut m, &ch);
        for k in 0..=25 {
            let x = k as f32 * 4.0;
            assert!((m[nearest(x, 0.0)] - x * 0.2).abs() < 1e-3, "{x}");
        }
        assert!((m[nearest(52.0, 4.0)] - 10.4).abs() < 1e-3);
        let side = m[nearest(52.0, 12.0)];
        assert!(side > 0.0 && side < 10.4);
        assert_eq!(m[nearest(52.0, 20.0)], 0.0);
    }

    #[test]
    fn a_path_follows_every_point() {
        let h = flat(0.0);
        let pts = [(0.0, 0.0, 0.0), (40.0, 40.0, 10.0), (80.0, 0.0, 0.0)];
        let mut m = h.clone();
        apply(&mut m, &band(&h, &pts, 4.0, 6.0, Edge::Linear, TOP, FREE).0);
        assert!((m[nearest(40.0, 40.0)] - 10.0).abs() < 0.5);
        assert!((m[nearest(20.0, 20.0)] - 5.0).abs() < 0.5);
        assert_eq!(m[nearest(40.0, 0.0)], 0.0); // between the arms, far from both
    }

    #[test]
    fn a_guarded_strip_is_left_alone_and_the_land_blends_round_it() {
        // tool 8 guards only bridge decks now (roads follow the land); the guard itself works the same for any strip
        let h = flat(10.0);
        let deck = |i: usize| (pos(i).1).abs() < 6.0; // a deck along x, 12 m wide
        let g = Guard::new(0.0, 0.0, 40.0, &deck);
        let b = Brush { radius: 40.0, edge: Edge::Hard, strength: 1.0, ..Brush::default() };
        let ch = dab(&h, &b, 0.0, 0.0, 10.0, 0.5, TOP, &|i| g.weight(i)).0;
        let mut m = h.clone();
        apply(&mut m, &ch);
        assert_eq!(m[nearest(0.0, 0.0)], 10.0);
        assert_eq!(m[nearest(0.0, 8.0)], 10.0); // the road's own edge ring
        let near = m[nearest(0.0, 12.0)] - 10.0;
        let far = m[nearest(0.0, 24.0)] - 10.0;
        assert!(near > 0.0 && near < far, "{near} {far}");
        assert!((far - 4.0).abs() < 1e-3);
        assert!(g.covers(0.0, 0.0, 40.0) && !g.covers(300.0, 0.0, 40.0));
        assert_eq!(Guard::none().weight(5), 1.0);
    }

    #[test]
    fn nothing_leaves_the_allowed_heights_or_the_map() {
        let top = height_limit(80.0, 2.0);
        let h = flat(top - 0.1);
        let b = Brush { radius: 30.0, strength: 1.0, ..Brush::default() };
        let (ch, capped) = dab(&h, &b, -1198.0, 1198.0, 0.0, 1.0, top, FREE);
        assert!(capped && !ch.is_empty());
        for (i, v) in ch {
            assert!(v <= top);
            assert!(i % SIDE >= 1 && i / SIDE >= 1);
        }
    }

    #[test]
    fn the_height_limit_is_the_games_own() {
        // factory: collision box to 80 * 2 / 2 + 1 = 81, ray from 160: one metre under the lower = 80
        assert_eq!(height_limit(80.0, 2.0), 80.0);
        // tallland K 6: box to 241, ray from 480 -> 240
        assert_eq!(height_limit(80.0, 6.0), 240.0);
        // a small MaxAlt would make the ray the lower one: MaxAlt 1, K 2 -> min(2, 2) - 1 = 1
        assert_eq!(height_limit(1.0, 2.0), 1.0);
        // nonsense read from memory falls back to the shipped numbers
        assert_eq!(height_limit(f32::NAN, 2.0), 80.0);
        assert_eq!(height_limit(-5.0, f32::INFINITY), 80.0);
        assert_eq!(limit_message(240.0, true), "Height limit reached (240 m)");
        assert_eq!(limit_message(80.0, false), "Height limit reached (80 m) - tick 'Tall land' in RE Control Panel and Apply to go higher");
    }

    #[test]
    fn every_shape_stops_at_the_limit_and_says_so() {
        let top = height_limit(80.0, 2.0);
        // a raise that would pass the limit stops exactly on it and says so
        let mut m = flat(78.0);
        let b = Brush { radius: 12.0, strength: 1.0, edge: Edge::Hard, ..Brush::default() };
        let mut hit = false;
        for _ in 0..20 {
            let (ch, c) = dab(&m, &b, 0.0, 0.0, 78.0, 0.1, top, FREE);
            hit |= c;
            apply(&mut m, &ch);
        }
        assert!(hit && m[nearest(0.0, 0.0)] == top);
        // set height and a cliff aimed over it, a ramp up a wall over it
        for s in [Brush { shape: Shape::SetHeight, level: 300.0, ..b }, Brush { shape: Shape::Cliff, cliff: 60.0, ..b }] {
            let (ch, c) = dab(&flat(50.0), &s, 0.0, 0.0, 50.0, 0.1, top, FREE);
            assert!(c && ch.iter().all(|&(_, v)| v <= top), "{:?}", s.shape);
        }
        let (ch, c) = band(&flat(0.0), &[(0.0, 0.0, 0.0), (100.0, 0.0, 120.0)], 6.0, 6.0, Edge::Soft, top, FREE);
        assert!(c && ch.iter().all(|&(_, v)| v <= top) && ch.iter().any(|&(_, v)| v == top));
        // under the limit nothing is said
        let (_, c) = dab(&flat(10.0), &b, 0.0, 0.0, 10.0, 0.1, top, FREE);
        assert!(!c);
        // land already over the limit (the player's 89 m cliffs on a factory game) is never pushed down by it, only kept from rising
        let mut tall = flat(89.0);
        let (ch, c) = dab(&tall, &b, 0.0, 0.0, 89.0, 0.1, top, FREE);
        assert!(c && ch.is_empty());
        let (ch, c) = dab(&tall, &Brush { shape: Shape::Lower, ..b }, 0.0, 0.0, 89.0, 0.1, top, FREE);
        assert!(!c && ch.iter().all(|&(_, v)| v < 89.0 && v > top));
        apply(&mut tall, &ch);
        assert_eq!(cap(89.0, 95.0, top), (89.0, true));
        assert_eq!(cap(89.0, 85.0, top), (85.0, false));
        assert_eq!(cap(10.0, -30.0, top), (H_MIN, false));
    }

    /// a road along x at z = 0, centre points every 4 m from x0 to x1
    fn road_line(x0: f32, x1: f32) -> Vec<(f32, f32)> {
        let n = ((x1 - x0) / 4.0).round() as usize;
        (0..=n).map(|k| (x0 + k as f32 * 4.0, 0.0)).collect()
    }

    #[test]
    fn a_road_bed_on_a_bumpy_cliff_side_is_level_across_smooth_along_and_keeps_its_ends() {
        // the player's cliff-side road (2026-11-19 list item 8): land falls 0.5 m per m across the road (+z = up the hill), and
        // bumps 1.5 m high every 38 m along it
        let mut h = flat(0.0);
        for (i, v) in h.iter_mut().enumerate() {
            let (x, z) = pos(i);
            *v = 40.0 + 0.5 * z + 1.5 * (x / 6.0).sin();
        }
        let line = road_line(-100.0, 100.0);
        let (ch, capped) = road_bed(&h, &line, 7.0, 8.0, 40.0, -100.0, TOP, FREE);
        assert!(!capped && !ch.is_empty());
        let mut m = h.clone();
        apply(&mut m, &ch);
        // level across: every sample over the road and its shoulder (8 m each side) has the height of the road's centre there
        for k in -24..=24 {
            let x = k as f32 * 4.0;
            let c = m[nearest(x, 0.0)];
            for z in [-8.0, -4.0, 4.0, 8.0] {
                assert!((m[nearest(x, z)] - c).abs() < 1e-3, "tilted at x {x}, z {z}: {} vs {c}", m[nearest(x, z)]);
            }
        }
        // smooth along: bumpiness = how sharply the height bends from one 4 m step to the next (a slow lean is not a bump: the
        // land's own trend stays). The 1.5 m bumps bend 0.66 m per step; the bed keeps under 10 % of that
        let bend = |g: &[f32], ks: &mut dyn Iterator<Item = i32>| ks.map(|k| {
            let y = |j: i32| g[nearest(j as f32 * 4.0, 0.0)];
            (y(k + 1) - 2.0 * y(k) + y(k - 1)).abs()
        }).fold(0.0f32, f32::max);
        let before = bend(&h, &mut (-23..=23));
        let inner = bend(&m, &mut (-19..=19));
        // the last 16 m bend a little more: there the bed comes back to the land the road meets (measured 0.100 of 0.642)
        let ends = bend(&m, &mut (-23..=23));
        assert!(before > 0.6 && inner < before * 0.1 && ends < before * 0.2, "bumpiness {before} -> {inner} inside, {ends} at the ends");
        // the ends meet the land as it was
        for x in [-100.0, 100.0] {
            assert!((m[nearest(x, 0.0)] - h[nearest(x, 0.0)]).abs() < 0.05, "end at {x} moved");
        }
        // the hill side is cut, the drop side filled, and past shoulder + blend nothing moved
        assert!(m[nearest(0.0, 12.0)] < h[nearest(0.0, 12.0)] && m[nearest(0.0, -12.0)] > h[nearest(0.0, -12.0)]);
        for z in [20.0, -20.0] {
            assert_eq!(m[nearest(0.0, z)], h[nearest(0.0, z)]);
        }
        // no smoothing asked: the land under the centre as it is, only levelled across
        let raw = bed_profile(&h, &line, 0.0);
        assert!(line.iter().zip(&raw).all(|(p, y)| (height(&h, p.0, p.1) - y).abs() < 1e-5));
    }

    /// Player 2026-11-27: "Curve Path and Level Road make the start and the end ... Flat, and ruin my road if I try to continue a
    /// road ... uphill or downhill". A road already on an even 10 % climb and level across is a perfect bed: Level road (both sides)
    /// and a Curve path clicked on it must leave it as it is - past their ends too, where the road goes on climbing
    #[test]
    fn a_road_on_an_even_climb_is_left_as_it_is_past_both_ends() {
        let mut h = flat(0.0);
        for (i, v) in h.iter_mut().enumerate() {
            *v = 20.0 + 0.1 * pos(i).0;
        }
        let line = road_line(0.0, 60.0);
        let worst = |ch: &[(usize, f32)]| ch.iter().map(|&(i, v)| ((v - h[i]).abs(), pos(i))).fold((0.0f32, (0.0, 0.0)), |a, b| if b.0 > a.0 { b } else { a });
        for side in [BedSide::Carry, BedSide::Pull] {
            let (ch, _) = road_bed_side(&h, &line, 7.0, 8.0, 40.0, -100.0, TOP, FREE, side);
            let (d, at) = worst(&ch);
            assert!(d < 0.01, "Level road {side:?} moved the land {d} m at {at:?}");
        }
        let path: Vec<(f32, f32, f32)> = [0.0f32, 30.0, 60.0].iter().map(|&x| (x, 0.0, 20.0 + 0.1 * x)).collect();
        let (ch, _) = band(&h, &path, 8.0, 6.0, Edge::Soft, TOP, FREE);
        let (d, at) = worst(&ch);
        assert!(d < 0.01, "Curve path moved the land {d} m at {at:?}");
    }

    /// the same climb leaning across (30 % up to +z): inside the stretch the road is made level across; past its ends the road's
    /// own climb along its centre is kept exactly, the levelling fades out over the blend, and further on nothing moves
    #[test]
    fn past_the_ends_the_climb_is_kept_and_the_levelling_fades_out() {
        let mut h = flat(0.0);
        for (i, v) in h.iter_mut().enumerate() {
            let (x, z) = pos(i);
            *v = 20.0 + 0.1 * x + 0.3 * z;
        }
        let line = road_line(0.0, 60.0);
        for side in [BedSide::Carry, BedSide::Pull] {
            let mut m = h.clone();
            apply(&mut m, &road_bed_side(&h, &line, 7.0, 8.0, 40.0, -100.0, TOP, FREE, side).0);
            for x in [8.0f32, 32.0, 52.0] {
                assert!((m[nearest(x, 4.0)] - m[nearest(x, -4.0)]).abs() < 1e-3, "{side:?}: not level across at {x}");
            }
            for x in [-24.0f32, -12.0, -4.0, 64.0, 72.0, 84.0] {
                assert!((m[nearest(x, 0.0)] - h[nearest(x, 0.0)]).abs() < 1e-3, "{side:?}: the climb past the end moved at {x}");
            }
            for x in [-12.0f32, 72.0] {
                for z in [-16.0f32, -8.0, 8.0, 16.0] {
                    assert_eq!(m[nearest(x, z)], h[nearest(x, z)], "{side:?}: moved past the end's blend at ({x}, {z})");
                }
            }
            // just past an end the levelling is still partly there (it fades, it does not stop dead)
            let lean = |g: &[f32], x: f32| (g[nearest(x, 4.0)] - g[nearest(x, -4.0)]).abs();
            assert!(lean(&m, 64.0) < lean(&h, 64.0) && lean(&m, 64.0) > 0.0, "{side:?}: {} vs {}", lean(&m, 64.0), lean(&h, 64.0));
        }
    }

    #[test]
    fn carry_keeps_a_cliff_beside_the_road_and_pull_cuts_it_back() {
        // a road along x at z = 0 on gently leaning land (5 % across), a 30 m wall standing 12 m from its centre (+z)
        let mut h = flat(0.0);
        for (i, v) in h.iter_mut().enumerate() {
            let (_, z) = pos(i);
            *v = 20.0 + 0.05 * z + if z >= 12.0 { 30.0 } else { 0.0 };
        }
        let line = road_line(-60.0, 60.0);
        let run = |side| {
            let mut m = h.clone();
            apply(&mut m, &road_bed_side(&h, &line, 6.0, 8.0, 40.0, -100.0, TOP, FREE, side).0);
            m
        };
        let (pull, carry) = (run(BedSide::Pull), run(BedSide::Carry));
        for m in [&pull, &carry] {
            // both: level across the road and its shoulder
            for z in [-4.0, 4.0] {
                assert!((m[nearest(0.0, z)] - m[nearest(0.0, 0.0)]).abs() < 1e-3);
            }
        }
        let top_of_wall = nearest(0.0, 12.0);
        // pull: the wall's foot ring is dragged toward the road's height (cut back by tens of metres)
        assert!(h[top_of_wall] - pull[top_of_wall] > 10.0, "pull {} -> {}", h[top_of_wall], pull[top_of_wall]);
        // carry: the wall keeps its height, give or take what the road's edge needed (the lean across 7 m: 0.35 m)
        assert!((h[top_of_wall] - carry[top_of_wall]).abs() < 0.5, "carry {} -> {}", h[top_of_wall], carry[top_of_wall]);
        // carry is continuous at the shoulder's edge: no step between the last flat sample and the first blended one
        assert!((carry[nearest(0.0, 8.0)] - carry[nearest(0.0, 4.0)]).abs() < 0.5);
    }

    #[test]
    fn a_road_bed_never_fills_the_water_nor_cuts_a_bank_open() {
        // a road along a shore: its land dips under the water (0) between bumps
        let water = 0.0;
        let mut h = flat(0.0);
        for (i, v) in h.iter_mut().enumerate() {
            let (x, _) = pos(i);
            *v = 1.2 + 2.0 * (x / 6.0).sin();
        }
        let (ch, _) = road_bed(&h, &road_line(-60.0, 60.0), 6.0, 8.0, 40.0, water, TOP, FREE);
        assert!(!ch.is_empty());
        for &(i, new) in &ch {
            let old = h[i];
            assert!(old >= water, "land under the water was touched at {:?}", pos(i));
            if new < old {
                assert!(new >= water + BED_SHORE_CLEAR_M - 1e-4, "lowered to {new} by the water at {:?}", pos(i));
            }
        }
        // the profile's own maths: a flat road stays flat, and two ends at different heights make an even grade
        let mut slope = flat(0.0);
        for (i, v) in slope.iter_mut().enumerate() {
            *v = 10.0 + pos(i).0 * 0.05;
        }
        let p = bed_profile(&slope, &road_line(-40.0, 40.0), 60.0);
        for (k, y) in p.iter().enumerate() {
            assert!((y - (10.0 + (-40.0 + k as f32 * 4.0) * 0.05)).abs() < 1e-3, "{k}: {y}");
        }
    }

    #[test]
    fn the_real_map_is_untouched_by_a_brush_that_does_nothing() {
        let Ok(b) = std::fs::read(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data\World.hdr") else { return };
        let Some((s, o)) = crate::pak::find(&b, "Data/Landscape/AltitudeMap.dat") else { panic!("no map") };
        let Ok(p) = std::fs::read(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data\World.pak") else { return };
        let h: Vec<f32> = p[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        assert_eq!(h.len(), SIDE * SIDE);
        let b = Brush { shape: Shape::Raise, strength: 0.0, ..Brush::default() };
        assert!(dab(&h, &b, 178.0, -402.0, 0.0, 0.1, TOP, FREE).0.is_empty());
        // and the bilinear height agrees with the shipped heights at sample points
        let i = nearest(178.0, -402.0);
        let (x, z) = pos(i);
        assert!((height(&h, x, z) - h[i]).abs() < 1e-4);
    }
}
