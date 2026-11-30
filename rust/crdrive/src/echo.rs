//! Real echoes for the engine sounds (player 2026-11-08: "the distant vehicle will sound echo like, true to real
//! life, and the sound bouncing on them terrains and buildings"; options modal: engines heard to 100 m, a "Real
//! echoes" box + a strength slider; engine sounds, static buildings and terrain for now).
//!
//! An echo is the same sound arriving later from the wall's direction - as if a mirrored copy of the car stood
//! behind the wall (the IMAGE SOURCE). Each engine voice (racemod `engineloop`: our own DirectSound 3D buffer)
//! gets two echo voices, DUPLICATES of a dull (low-passed) copy of its engine sample: a wall gives back less of the
//! highs. Each echo voice stands at the image of the car in its wall and plays the car's pitch and volume of
//! `delay` seconds ago (extra path / 343 m/s), so a rev echoes back late, from the wall's side; DirectSound's own 3D
//! code does the distance fall-off and the left / right. Why not DirectSound's echo effect: effects run on the
//! buffer's data BEFORE the pitch and volume are applied, and the engine data is one steady loop - the revs would
//! never echo. A building between the car and the listener: the direct sound drops and the car's own dull copy
//! (the "twin") takes over - heard round the building, muffled.
//!
//! Pure maths here (unit tests); the x86 glue at the bottom reads the game (the engine voice table, the camera, the
//! land parts' buildings, the height map) and drives the DirectSound buffers through their vtables (no imports).

pub type V3 = [f32; 3];

/// speed of sound, m/s (air at ~20 C)
pub const C_SOUND: f32 = 343.0;
/// reflections closer than this behind the direct sound are the direct sound (a car right by a wall), skipped.
/// Between this and LATE_DELAY a reflection is not heard as a repeat but as the street round the car (fuller, wider)
pub const MIN_DELAY: f32 = 0.002;
/// from this late an echo is heard as a repeat: the second echo voice prefers one (a far facade, a hill), the first
/// takes the loudest reflection of any kind
pub const LATE_DELAY: f32 = 0.050;
/// a second echo this close in time to the first AND from the same side is the same echo twice (one wall of two
/// boxes): skipped. From the other side (a street's two walls) it is kept.
pub const SEP_DELAY: f32 = 0.030;
/// longest reflection path followed (delay up to ~1.1 s)
pub const MAX_PATH: f32 = 400.0;
/// a facade gives back nearly all: concrete absorbs 1-2 % at every pitch (125 Hz - 4 kHz); windows, ledges and an
/// uneven front scatter a little: -1 dB, mB (DirectSound volume = 1/100 dB). Was -3 dB with a DULL copy until the
/// player could not hear the echoes on a laptop (2026-11-08): a building's echo keeps its highs
pub const LOSS_BUILDING_MB: f32 = -400.0; // 2026-11-13 modal "Natural city sound": -1 dB sounded like a second car
/// a slope of grass, rock and trees scatters more: -6 dB
pub const LOSS_TERRAIN_MB: f32 = -800.0;
/// air (and a facade's roughness) takes the highs and some level over a long path: -0.5 dB per 100 m of EXTRA path
/// (2026-11-13; air at 1 kHz ~0.5 dB / 100 m); the late echo voice also plays the dull copy (a far facade booms)
pub const AIR_MB_PER_M: f32 = -0.5;
/// the street's wash (2026-11-13 "Natural city sound"): the many weak late reflections between the walls, heard
/// from all round (the twin, at the listener), this far under the loudest echo and this much after it
pub const WASH_MB: f32 = -1000.0;
pub const WASH_LATE: f32 = 0.04;
/// the direct sound through a building is gone but for what bends round it: -18 dB on the bright voice ...
pub const OCC_MAIN_MB: f32 = -1800.0;
/// ... and the car's dull twin takes over at -3 dB: muffled, as heard round a corner
pub const TWIN_MB: f32 = -300.0;
/// an echo voice fades in / out over this when its wall changes (no click, no jump)
pub const FADE_S: f32 = 0.08;
/// blocked / clear eases over this
pub const OCC_TAU: f32 = 0.12;
/// a reflection point may lie this far past a box face's edge
pub const FACE_MARGIN: f32 = 0.5;
/// terrain: rays round the listener, step, reach; a cell this high over the ears is a wall
pub const TERRAIN_RAYS: usize = 32;
pub const TERRAIN_STEP: f32 = 4.0;
pub const TERRAIN_REACH: f32 = 300.0;
pub const TERRAIN_RISE: f32 = 1.5;
/// a hill face counts this far left and right of where the ray met it
pub const TERRAIN_HALF: f32 = 20.0;
/// the best reflections are checked for a clear way there and back (other buildings, hills) - this many at most
pub const LEG_CHECKS: usize = 8;
pub const MAX_BOXES: usize = 256;
pub const MAX_CANDS: usize = 24;
/// pitch / volume / place history per voice: 160 samples at most 120 a second = 1.33 s, past the longest delay
pub const HIST_N: usize = 160;
pub const HIST_DT: f64 = 1.0 / 120.0;
/// DirectSound's silence
pub const VOL_MIN: f32 = -10000.0;

// ---- vectors (no_std: no f32::sqrt / abs in core)
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn len(a: V3) -> f32 {
    crate::water::libm_sqrt(dot(a, a))
}
pub fn fabs(x: f32) -> f32 {
    if x < 0.0 { -x } else { x }
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-6 { mul(a, 1.0 / l) } else { [0.0, 0.0, 0.0] }
}

/// natural log (no_std): the exponent, then 2 atanh((m - 1) / (m + 1)) for the mantissa in [1, 2)
pub fn ln(x: f32) -> f32 {
    if x <= 0.0 {
        return -100.0;
    }
    let b = x.to_bits();
    let e = ((b >> 23) & 0xff) as i32 - 127;
    let m = f32::from_bits((b & 0x007f_ffff) | 0x3f80_0000);
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let s = z * (1.0 + z2 * (1.0 / 3.0 + z2 * (1.0 / 5.0 + z2 * (1.0 / 7.0 + z2 * (1.0 / 9.0)))));
    e as f32 * core::f32::consts::LN_2 + 2.0 * s
}

/// a linear gain as DirectSound volume (mB): 0 = full, -10000 = silent
pub fn mb(g: f32) -> f32 {
    if g <= 1e-5 {
        return VOL_MIN;
    }
    (2000.0 / core::f32::consts::LN_10 * ln(g)).max(VOL_MIN)
}

/// e^-x for x >= 0 (as drive.rs)
pub fn exp_neg(x: f32) -> f32 {
    let mut y = 1.0 - x / 256.0;
    if y <= 0.0 {
        return 0.0;
    }
    for _ in 0..8 {
        y *= y;
    }
    y
}

// ---- geometry

/// a building's box: centre, its three unit axes (1 = up), half sizes, and who it is (the object, stable across
/// refreshes)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obb {
    pub c: V3,
    pub ax: [V3; 3],
    pub h: [f32; 3],
    pub id: u32,
}

impl Obb {
    pub const NONE: Obb = Obb { c: [0.0; 3], ax: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], h: [0.0; 3], id: 0 };

    pub fn local(&self, p: V3) -> V3 {
        let d = sub(p, self.c);
        [dot(d, self.ax[0]), dot(d, self.ax[1]), dot(d, self.ax[2])]
    }

    pub fn contains(&self, p: V3) -> bool {
        let q = self.local(p);
        (0..3).all(|k| fabs(q[k]) <= self.h[k])
    }

    /// the segment a -> b passes through the box (a point inside it does not count: a camera in a wall)
    pub fn cuts(&self, a: V3, b: V3) -> bool {
        if self.contains(a) || self.contains(b) {
            return false;
        }
        let (o, e) = (self.local(a), self.local(b));
        let d = sub(e, o);
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        for k in 0..3 {
            if fabs(d[k]) < 1e-7 {
                if fabs(o[k]) > self.h[k] {
                    return false;
                }
                continue;
            }
            let (u, v) = ((-self.h[k] - o[k]) / d[k], (self.h[k] - o[k]) / d[k]);
            let (u, v) = if u < v { (u, v) } else { (v, u) };
            t0 = t0.max(u);
            t1 = t1.min(v);
            if t0 > t1 {
                return false;
            }
        }
        true
    }

    /// one of its 4 walls (face 0..3: +x, -x, +z, -z of its own axes) as a reflecting plane
    pub fn wall(&self, face: u32, own: u16) -> Plane {
        let k = if face < 2 { 0 } else { 2 };
        let s = if face % 2 == 0 { 1.0 } else { -1.0 };
        let n = mul(self.ax[k], s);
        let along = 2 - k;
        let tall = self.h[0] * fabs(self.ax[0][1]) + self.h[1] * fabs(self.ax[1][1]) + self.h[2] * fabs(self.ax[2][1]);
        Plane {
            p: add(self.c, mul(n, self.h[k])),
            n,
            u: self.ax[along],
            half_u: self.h[along],
            y0: self.c[1] - tall,
            y1: self.c[1] + tall,
            loss_mb: LOSS_BUILDING_MB,
            id: self.id,
            face: face as u16,
            terrain: false,
            own,
        }
    }
}

/// a reflecting surface: a point on it, its outward normal, the along-face axis with its half length, its height
/// span, how much it gives back; who it is (an object + face, or a terrain cell) and the box it belongs to (index + 1,
/// 0 = terrain), skipped when checking the way to it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub p: V3,
    pub n: V3,
    pub u: V3,
    pub half_u: f32,
    pub y0: f32,
    pub y1: f32,
    pub loss_mb: f32,
    pub id: u32,
    /// box faces 0..3; a real wall (walls.rs, Stage 1 2026-11-22): its face within its mesh
    pub face: u16,
    pub terrain: bool,
    pub own: u16,
}

impl Plane {
    pub const NONE: Plane = Plane { p: [0.0; 3], n: [0.0, 0.0, 1.0], u: [1.0, 0.0, 0.0], half_u: 0.0, y0: 0.0, y1: 0.0,
                                    loss_mb: 0.0, id: 0, face: 0, terrain: false, own: 0 };

    /// the same wall (a refreshed plane of it compares equal)
    pub fn same(&self, o: &Plane) -> bool {
        self.id == o.id && self.face == o.face && self.terrain == o.terrain
    }
}

/// the image of a point in a plane
pub fn image(s: V3, pl: &Plane) -> V3 {
    let d = dot(sub(s, pl.p), pl.n);
    sub(s, mul(pl.n, 2.0 * d))
}

/// a velocity seen in the mirror
pub fn mirror(v: V3, pl: &Plane) -> V3 {
    sub(v, mul(pl.n, 2.0 * dot(v, pl.n)))
}

/// the reflection of source s at the listener l off this plane, if it really happens: both in front of it, the
/// reflection point on the face (a hill: the ground is there at that height). Returns the point and the path length.
pub fn reflection(s: V3, l: V3, pl: &Plane, height: &dyn Fn(f32, f32) -> f32) -> Option<(V3, f32)> {
    let ds = dot(sub(s, pl.p), pl.n);
    let dl = dot(sub(l, pl.p), pl.n);
    if ds < 0.3 || dl < 0.3 {
        return None;
    }
    let si = image(s, pl);
    let r = add(l, mul(sub(si, l), dl / (dl + ds)));
    if fabs(dot(sub(r, pl.p), pl.u)) > pl.half_u + FACE_MARGIN || r[1] < pl.y0 - FACE_MARGIN || r[1] > pl.y1 + FACE_MARGIN {
        return None;
    }
    if pl.terrain && height(r[0], r[2]) < r[1] - 0.5 {
        return None;
    }
    let path = len(sub(si, l));
    if path > MAX_PATH {
        return None;
    }
    Some((r, path))
}

/// the ground rises over the line a -> b (its first and last `skip` metres not counted)
pub fn terrain_blocks(a: V3, b: V3, skip: f32, height: &dyn Fn(f32, f32) -> f32) -> bool {
    let d = sub(b, a);
    let l = len(d);
    if l < 2.0 * skip + 0.5 {
        return false;
    }
    let steps = ((l - 2.0 * skip) / 2.0) as i32 + 1;
    for k in 0..=steps.min(400) {
        let t = (skip + (l - 2.0 * skip) * k as f32 / steps as f32) / l;
        let p = add(a, mul(d, t));
        if height(p[0], p[2]) > p[1] + 0.2 {
            return true;
        }
    }
    false
}

/// what the listener has round it: building boxes (the old model), hill faces, the ground - and since Stage 1
/// (2026-11-22) the buildings' REAL triangles (`tri`, walls.rs): when present they block and mirror instead of boxes
pub struct Scene<'a> {
    pub boxes: &'a [Obb],
    pub walls: &'a [Plane],
    pub height: &'a dyn Fn(f32, f32) -> f32,
    pub tri: Option<&'a crate::walls::Walls>,
}

impl Scene<'_> {
    /// a building (but `skip`, its index + 1) or the ground between a and b
    fn blocked(&self, a: V3, b: V3, skip: u16, ground_skip: f32) -> bool {
        for (i, bx) in self.boxes.iter().enumerate() {
            if i + 1 != skip as usize && bx.cuts(a, b) {
                return true;
            }
        }
        if let Some(w) = self.tri {
            if w.blocked(a, b) {
                return true;
            }
        }
        terrain_blocks(a, b, ground_skip, self.height)
    }

    /// is the straight way from the car to the listener blocked
    pub fn occluded(&self, s: V3, l: V3) -> bool {
        self.blocked(s, l, 0, 1.0)
    }

    /// the two echoes of s at l: the loudest real reflection (at least MIN_DELAY late, the way there and back clear),
    /// then the loudest LATE one (heard as a repeat) - or, without one, the loudest other that is not the same echo
    /// again (see SEP_DELAY)
    pub fn best(&self, s: V3, l: V3) -> [Option<(Plane, f32)>; 2] {
        let first = self.pick(s, l, None, 0.0);
        let Some(a) = first else { return [None, None] };
        let late = self.pick(s, l, Some(a), LATE_DELAY);
        [first, late.or_else(|| self.pick(s, l, Some(a), 0.0))]
    }

    /// the loudest clear reflection at least `min_late` late (and not `not` again)
    fn pick(&self, s: V3, l: V3, not: Option<(Plane, f32)>, min_late: f32) -> Option<(Plane, f32)> {
        let d = len(sub(s, l));
        // candidates, loudest first (inverse distance x what the surface gives back)
        let mut c = [(Plane::NONE, 0.0f32, 0.0f32, [0.0f32; 3]); MAX_CANDS];
        let mut n = 0usize;
        let consider = |pl: Plane, c: &mut [(Plane, f32, f32, V3); MAX_CANDS], n: &mut usize| {
            if let Some((r, path)) = reflection(s, l, &pl, self.height) {
                push_cand(pl, r, path, d, not, min_late, c, n);
            }
        };
        for (i, bx) in self.boxes.iter().enumerate() {
            for face in 0..4 {
                consider(bx.wall(face, (i + 1) as u16), &mut c, &mut n);
            }
        }
        for w in self.walls {
            consider(*w, &mut c, &mut n);
        }
        // the REAL faces (Stage 1): nearest the listener first, so the list fills with loud ones early and a face
        // whose shortest possible path cannot beat the quietest kept one is passed over at the cost of two lengths
        if let Some(w) = self.tri {
            let top = db_gain(LOSS_BUILDING_MB);
            for wf in &w.wfaces[..w.nwface] {
                // (only once the list is full: the bound costs two square roots, most faces never get that far)
                if n == MAX_CANDS {
                    let lb = (crate::walls::sqrt(dot(sub(s, wf.c), sub(s, wf.c))) - wf.r).max(0.0)
                        + (crate::walls::sqrt(dot(sub(l, wf.c), sub(l, wf.c))) - wf.r).max(0.0);
                    if top / lb.max(1e-3) <= c[n - 1].1 {
                        continue;
                    }
                }
                if let Some((nrm, p, r, path)) = w.reflect(wf, s, l) {
                    if path > MAX_PATH {
                        continue;
                    }
                    let pl = Plane { p, n: nrm, u: [1.0, 0.0, 0.0], half_u: 1e9, y0: -1e9, y1: 1e9,
                                     loss_mb: LOSS_BUILDING_MB, id: w.inst[wf.inst as usize].id, face: wf.face,
                                     terrain: false, own: 0 };
                    push_cand(pl, r, path, d, not, min_late, &mut c, &mut n);
                }
            }
        }
        // the loudest whose way there and back is clear: other buildings, and the ground (not the last metres at a
        // hill face)
        for (pl, _, delay, r) in c.iter().take(n.min(LEG_CHECKS)) {
            let back = sub(*r, mul(norm(sub(*r, s)), 0.3));
            let fwd = sub(*r, mul(norm(sub(*r, l)), 0.3));
            let ground_skip = if pl.terrain { 4.0 } else { 1.0 };
            if !self.blocked(s, back, pl.own, ground_skip) && !self.blocked(fwd, l, pl.own, ground_skip) {
                return Some((*pl, *delay));
            }
        }
        None
    }
}

/// one candidate reflection into the loudest-first list (keeps MAX_CANDS): late enough, not the `not` echo again
#[allow(clippy::too_many_arguments)]
fn push_cand(pl: Plane, r: V3, path: f32, d: f32, not: Option<(Plane, f32)>, min_late: f32,
             c: &mut [(Plane, f32, f32, V3); MAX_CANDS], n: &mut usize) {
    let delay = (path - d) / C_SOUND;
    if delay < MIN_DELAY.max(min_late) {
        return;
    }
    if let Some((p0, d0)) = not {
        // the same echo again (one wall built of two boxes): as late AND from the same side. Two walls of a street
        // answer nearly together from both sides - that pair is the street's sound, kept
        if p0.same(&pl) || (fabs(delay - d0) < SEP_DELAY && dot(p0.n, pl.n) > 0.5) {
            return;
        }
    }
    let score = db_gain(pl.loss_mb) / path;
    // insert, keep the MAX_CANDS loudest
    let mut at = *n;
    while at > 0 && c[at - 1].1 < score {
        at -= 1;
    }
    if at >= MAX_CANDS {
        return;
    }
    let last = (*n).min(MAX_CANDS - 1);
    let mut k = last;
    while k > at {
        c[k] = c[k - 1];
        k -= 1;
    }
    c[at] = (pl, score, delay, r);
    *n = (*n + 1).min(MAX_CANDS);
}

/// a gain in mB as linear
pub fn db_gain(mbv: f32) -> f32 {
    // 10^(mB / 2000) = e^(mB / 868.589); mB <= 0 here
    exp_neg(-mbv / 868.589)
}

/// the 32 directions round the listener (no sin / cos in core): 11.25 degree steps by rotation
fn ray_dirs() -> [[f32; 2]; TERRAIN_RAYS] {
    const C: f32 = 0.980_785_3;
    const S: f32 = 0.195_090_32;
    let mut d = [[0.0f32; 2]; TERRAIN_RAYS];
    let (mut x, mut z) = (1.0f32, 0.0f32);
    for v in d.iter_mut() {
        *v = [x, z];
        let (nx, nz) = (x * C - z * S, x * S + z * C);
        let k = 1.0 / crate::water::libm_sqrt(nx * nx + nz * nz);
        x = nx * k;
        z = nz * k;
    }
    d
}

/// the hill faces round the listener: along 32 rays the first ground that rises TERRAIN_RISE over the ears, as a
/// wall facing back down its slope (towards the listener). Returns how many were written.
pub fn terrain_walls(l: V3, height: &dyn Fn(f32, f32) -> f32, out: &mut [Plane; TERRAIN_RAYS]) -> usize {
    let mut n = 0;
    for dir in ray_dirs() {
        let mut t = 8.0;
        while t <= TERRAIN_REACH {
            let (x, z) = (l[0] + dir[0] * t, l[2] + dir[1] * t);
            if height(x, z) > l[1] + TERRAIN_RISE {
                let g = [height(x + 2.0, z) - height(x - 2.0, z), height(x, z + 2.0) - height(x, z - 2.0)];
                let gl = crate::water::libm_sqrt(g[0] * g[0] + g[1] * g[1]);
                let mut nrm = if gl > 1e-3 { [-g[0] / gl, 0.0, -g[1] / gl] } else { [-dir[0], 0.0, -dir[1]] };
                if dot(nrm, sub(l, [x, 0.0, z])) < 0.0 {
                    nrm = [-dir[0], 0.0, -dir[1]];
                }
                let col = ((x + 1200.0) * 0.25).clamp(0.0, 599.0) as u32;
                let row = ((1200.0 - z) * 0.25).clamp(0.0, 599.0) as u32;
                let id = row * 600 + col;
                if !out.iter().take(n).any(|w| w.id == id) && n < TERRAIN_RAYS {
                    out[n] = Plane { p: [x, height(x, z), z], n: nrm, u: [-nrm[2], 0.0, nrm[0]], half_u: TERRAIN_HALF,
                                     y0: -1e9, y1: 1e9, loss_mb: LOSS_TERRAIN_MB, id, face: 0, terrain: true, own: 0 };
                    n += 1;
                }
                break;
            }
            t += TERRAIN_STEP;
        }
    }
    n
}

// ---- time: what each voice sounded like a moment ago

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub freq: f32,
    pub vol: f32,
    pub pos: V3,
    pub vel: V3,
}

impl Sample {
    pub const ZERO: Sample = Sample { t: 0.0, freq: 0.0, vol: VOL_MIN, pos: [0.0; 3], vel: [0.0; 3] };
}

#[derive(Clone, Copy)]
pub struct History {
    s: [Sample; HIST_N],
    head: usize, // the newest
    n: usize,
}

impl History {
    pub const NEW: History = History { s: [Sample::ZERO; HIST_N], head: 0, n: 0 };

    pub fn clear(&mut self) {
        self.n = 0;
    }

    /// keep this frame's values. The kept samples lie at least HIST_DT apart (at most 120 a second, so HIST_N of
    /// them span 1.33 s at any frame rate); the newest is always this frame's: a quicker frame overwrites it until
    /// it lies HIST_DT after the one before it
    pub fn push(&mut self, x: Sample) {
        // the newest is still provisional (too close after the last kept one): this frame replaces it
        if self.n >= 2 && self.s[self.head % HIST_N].t - self.s[(self.head + HIST_N - 1) % HIST_N].t < HIST_DT {
            self.s[self.head % HIST_N] = x;
            return;
        }
        self.head = (self.head + 1) % HIST_N;
        self.s[self.head] = x;
        self.n = (self.n + 1).min(HIST_N);
    }

    /// the values at time t (between two samples: blended; older than kept: the oldest)
    pub fn at(&self, t: f64) -> Sample {
        if self.n == 0 {
            return Sample::ZERO;
        }
        let newest = self.s[self.head % HIST_N];
        if t >= newest.t {
            return newest;
        }
        let mut newer = newest;
        for k in 1..self.n {
            let x = self.s[(self.head + HIST_N - k) % HIST_N];
            if x.t <= t {
                let span = newer.t - x.t;
                let w = if span > 1e-9 { ((t - x.t) / span) as f32 } else { 0.0 };
                let lerp = |a: f32, b: f32| a + (b - a) * w;
                return Sample {
                    t,
                    freq: lerp(x.freq, newer.freq),
                    vol: lerp(x.vol, newer.vol),
                    pos: [lerp(x.pos[0], newer.pos[0]), lerp(x.pos[1], newer.pos[1]), lerp(x.pos[2], newer.pos[2])],
                    vel: [lerp(x.vel[0], newer.vel[0]), lerp(x.vel[1], newer.vel[1]), lerp(x.vel[2], newer.vel[2])],
                };
            }
            newer = x;
        }
        newer
    }
}

// ---- echo voices: which wall each one plays, fading over when that changes

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub plane: Option<Plane>,
    pub target: Option<Plane>,
    pub gain: f32,
}

impl Slot {
    pub const NEW: Slot = Slot { plane: None, target: None, gain: 0.0 };
}

fn same(a: &Option<Plane>, b: &Option<Plane>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.same(y),
        (None, None) => true,
        _ => false,
    }
}

/// the walls picked this pass go to the slots: a slot already on one of them keeps it (fresh plane); the others
/// fade to the remaining picks, or out
pub fn assign(slots: &mut [Slot; 2], picks: [Option<Plane>; 2]) {
    let mut used = [false; 2];
    let mut kept = [false; 2];
    for (si, s) in slots.iter_mut().enumerate() {
        for (pi, p) in picks.iter().enumerate() {
            if !used[pi] && p.is_some() && same(&s.target, p) {
                used[pi] = true;
                kept[si] = true;
                s.target = *p;
                if same(&s.plane, p) {
                    s.plane = *p;
                }
            }
        }
    }
    for (si, s) in slots.iter_mut().enumerate() {
        if kept[si] {
            continue;
        }
        s.target = None;
        for (pi, p) in picks.iter().enumerate() {
            if !used[pi] && p.is_some() {
                used[pi] = true;
                s.target = *p;
                break;
            }
        }
    }
}

/// a frame: towards the target wall (full), or fade out and change over
pub fn tick(s: &mut Slot, dt: f32) {
    let step = dt / FADE_S;
    if same(&s.plane, &s.target) {
        s.gain = if s.plane.is_some() { (s.gain + step).min(1.0) } else { 0.0 };
    } else {
        s.gain -= step;
        if s.gain <= 0.0 {
            s.gain = 0.0;
            s.plane = s.target;
        }
    }
}

// ---- one voice, one frame

/// what to set on a DirectSound voice: place, motion, pitch (Hz), volume (mB), and (echoes) how late
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub pos: V3,
    pub vel: V3,
    pub freq: f32,
    pub vol: f32,
    pub delay: f32,
    /// x the voice's 3D min distance (the strength slider; 1 for the twin)
    pub min_k: f32,
}

impl Params {
    pub const SILENT: Params = Params { pos: [0.0; 3], vel: [0.0; 3], freq: 0.0, vol: VOL_MIN, delay: 0.0, min_k: 1.0 };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceOut {
    /// added to the game's own volume of the bright voice (0 = untouched)
    pub main_mb: f32,
    pub twin: Params,
    pub echo: [Params; 2],
}

#[derive(Clone, Copy)]
pub struct VoiceState {
    pub hist: History,
    pub slots: [Slot; 2],
    pub occl: f32,
    pub occl_target: f32,
}

impl VoiceState {
    pub const NEW: VoiceState = VoiceState { hist: History::NEW, slots: [Slot::NEW; 2], occl: 0.0, occl_target: 0.0 };

    pub fn reset(&mut self) {
        *self = VoiceState::NEW;
    }
}

/// one voice's GEOMETRY pass: is the straight way blocked, and its two echoes (Scene::best). The costly part of a
/// voice (16 us in a dense city, 2026-11-22 bench); since 2026-11-22 it may run on the echo worker thread (EchoMail)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub occluded: bool,
    pub best: [Option<(Plane, f32)>; 2],
}

impl Geo {
    pub const NONE: Geo = Geo { occluded: false, best: [None, None] };
}

impl Scene<'_> {
    pub fn geo(&self, s: V3, l: V3) -> Geo {
        Geo { occluded: self.occluded(s, l), best: self.best(s, l) }
    }
}

/// one frame of one engine voice: `now` its values (the game set them this frame), `scene` on the passes that look
/// for walls again (about 15 a second), `strength` the panel's slider (1 = the physics)
pub fn voice_frame(st: &mut VoiceState, now: Sample, dt: f32, l: V3, scene: Option<&Scene>, strength: f32) -> VoiceOut {
    let geo = scene.map(|sc| sc.geo(now.pos, l));
    voice_frame_geo(st, now, dt, l, geo, strength)
}

/// voice_frame with the pass's geometry already worked out (here, or on the worker thread a frame ago)
pub fn voice_frame_geo(st: &mut VoiceState, now: Sample, dt: f32, l: V3, geo: Option<Geo>, strength: f32) -> VoiceOut {
    st.hist.push(now);
    let s = now.pos;
    if let Some(g) = geo {
        st.occl_target = if g.occluded { 1.0 } else { 0.0 };
        assign(&mut st.slots, [g.best[0].map(|x| x.0), g.best[1].map(|x| x.0)]);
    }
    st.occl += (st.occl_target - st.occl) * (1.0 - exp_neg(dt / OCC_TAU));
    for sl in st.slots.iter_mut() {
        tick(sl, dt);
    }
    let occl = st.occl;
    let twin = Params { pos: s, vel: now.vel, freq: now.freq, vol: (now.vol + TWIN_MB + mb(occl)).max(VOL_MIN), delay: 0.0,
                        min_k: 1.0 };
    let d = len(sub(s, l));
    let mut echo = [Params::SILENT; 2];
    for (k, sl) in st.slots.iter().enumerate() {
        let Some(pl) = sl.plane else { continue };
        if sl.gain <= 0.0 || strength <= 0.0 {
            continue;
        }
        let path = len(sub(image(s, &pl), l));
        let delay = ((path - d) / C_SOUND).max(0.0);
        let h = st.hist.at(now.t - delay as f64);
        echo[k] = Params {
            pos: image(h.pos, &pl),
            vel: mirror(h.vel, &pl),
            freq: h.freq,
            vol: (h.vol + pl.loss_mb + mb(sl.gain) + AIR_MB_PER_M * (path - d)).clamp(VOL_MIN, 0.0),
            delay,
            min_k: strength.min(STRENGTH_MAX),
        };
    }
    // the street's wash: when the way is clear the dull twin is the soft wash of late reflections round the listener
    // (no direction: it stands at the ears), WASH_MB under the loudest echo, WASH_LATE after it; behind a building
    // the twin stays the muffled car round the corner, whichever is louder
    let mut twin = twin;
    if let Some(top) = echo.iter().filter(|e| e.vol > VOL_MIN).max_by(|a, b| a.vol.partial_cmp(&b.vol).unwrap()) {
        let late = top.delay + WASH_LATE;
        let h = st.hist.at(now.t - late as f64);
        let wash = (top.vol + WASH_MB).clamp(VOL_MIN, 0.0);
        if wash > twin.vol {
            twin = Params { pos: l, vel: [0.0; 3], freq: h.freq, vol: wash, delay: late, min_k: 1.0 };
        }
    }
    VoiceOut { main_mb: occl * OCC_MAIN_MB, twin, echo }
}

// ---- the ECHO WORKER's mailbox (2026-11-22; player: "try to make the second CPU for the audio thing"). The geometry
// passes (Scene::geo) of the voices due this frame go to a worker thread on another core; the result comes back the
// next frame. DirectSound is only ever called on the game's thread (its thread safety is not documented). Steam Audio
// splits the same way (reflections "typically run in a separate thread", results read on the main update thread).
// One job at a time: the main thread writes a job only while the box is IDLE and then posts it (Release); the worker
// takes it (Acquire), writes the answers, marks it DONE (Release); the main thread reads them (Acquire) and frees the
// box. No lock, no shared write at any moment.

pub const MAIL_ITEMS: usize = 80;
pub const MAIL_IDLE: u32 = 0;
pub const MAIL_POSTED: u32 = 1;
pub const MAIL_BUSY: u32 = 2;
pub const MAIL_DONE: u32 = 3;

/// one voice's pass: which voice slot, its car then (a slot may change car before the answer comes), where the car
/// was, and the answer
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MailItem {
    pub idx: u16,
    pub car: u32,
    pub s: V3,
    pub geo: Geo,
}

impl MailItem {
    pub const NONE: MailItem = MailItem { idx: 0, car: 0, s: [0.0; 3], geo: Geo::NONE };
}

pub struct EchoMail {
    pub state: core::sync::atomic::AtomicU32,
    pub l: V3,
    pub n: usize,
    pub items: [MailItem; MAIL_ITEMS],
    pub nbox: usize,
    pub boxes: [Obb; MAX_BOXES],
    pub nwall: usize,
    pub walls: [Plane; TERRAIN_RAYS],
    /// jobs done by the worker (tools)
    pub done_jobs: core::sync::atomic::AtomicU32,
    /// Stage 1: this job also uses the REAL walls (the shared walls.rs snapshot - the main thread rewrites it only
    /// while every mailbox is IDLE, so no worker ever reads it half-written)
    pub tri: bool,
    /// Stage 2: also estimate the ROOM round these ears (reverb.rs, the walls + the ground under them)
    pub env_req: bool,
    pub env_l: V3,
    pub env_out: Option<crate::reverb::Room>,
}

impl EchoMail {
    pub const NEW: EchoMail = EchoMail { state: core::sync::atomic::AtomicU32::new(MAIL_IDLE), l: [0.0; 3], n: 0,
                                         items: [MailItem::NONE; MAIL_ITEMS], nbox: 0, boxes: [Obb::NONE; MAX_BOXES],
                                         nwall: 0, walls: [Plane::NONE; TERRAIN_RAYS],
                                         done_jobs: core::sync::atomic::AtomicU32::new(0), tri: false,
                                         env_req: false, env_l: [0.0; 3], env_out: None };

    /// nobody is working on it and nothing waits in it: the main thread may rewrite what jobs read
    pub fn idle(&self) -> bool {
        self.state.load(core::sync::atomic::Ordering::Acquire) == MAIL_IDLE
    }
}

/// main thread: post a job (only while the box is idle). False: the worker still has the last one
///
/// # Safety
/// `m` is the one mailbox; only the main thread calls mail_post / mail_take
pub unsafe fn mail_post(m: *mut EchoMail, l: V3, items: &[MailItem], boxes: &[Obb], walls: &[Plane]) -> bool {
    mail_post_tri(m, l, items, boxes, walls, false)
}

/// mail_post, the job also using the real walls snapshot when `tri`
///
/// # Safety
/// as mail_post
pub unsafe fn mail_post_tri(m: *mut EchoMail, l: V3, items: &[MailItem], boxes: &[Obb], walls: &[Plane], tri: bool)
                            -> bool {
    mail_post_env(m, l, items, boxes, walls, tri, None)
}

/// mail_post_tri, the job also estimating the room round `env` (Stage 2; needs `tri`)
///
/// # Safety
/// as mail_post
pub unsafe fn mail_post_env(m: *mut EchoMail, l: V3, items: &[MailItem], boxes: &[Obb], walls: &[Plane], tri: bool,
                            env: Option<V3>) -> bool {
    use core::sync::atomic::Ordering::{Acquire, Release};
    if (*m).state.load(Acquire) != MAIL_IDLE {
        return false;
    }
    let mm = &mut *m;
    mm.tri = tri;
    mm.env_req = env.is_some();
    mm.env_l = env.unwrap_or([0.0; 3]);
    mm.env_out = None;
    mm.l = l;
    mm.n = items.len().min(MAIL_ITEMS);
    mm.items[..mm.n].copy_from_slice(&items[..mm.n]);
    mm.nbox = boxes.len().min(MAX_BOXES);
    mm.boxes[..mm.nbox].copy_from_slice(&boxes[..mm.nbox]);
    mm.nwall = walls.len().min(TERRAIN_RAYS);
    mm.walls[..mm.nwall].copy_from_slice(&walls[..mm.nwall]);
    mm.state.store(MAIL_POSTED, Release);
    true
}

/// main thread: the finished job's answers (copied out; the box is idle again), or None (nothing finished)
///
/// # Safety
/// as mail_post
pub unsafe fn mail_take(m: *mut EchoMail, out: &mut [MailItem; MAIL_ITEMS]) -> Option<usize> {
    mail_take_env(m, out).map(|x| x.0)
}

/// mail_take, with the job's room estimate (Stage 2) when it asked for one
///
/// # Safety
/// as mail_post
pub unsafe fn mail_take_env(m: *mut EchoMail, out: &mut [MailItem; MAIL_ITEMS])
                            -> Option<(usize, Option<crate::reverb::Room>)> {
    use core::sync::atomic::Ordering::{Acquire, Release};
    if (*m).state.load(Acquire) != MAIL_DONE {
        return None;
    }
    let mm = &*m; // DONE: the worker no longer touches the box
    let n = mm.n.min(MAIL_ITEMS);
    out[..n].copy_from_slice(&mm.items[..n]);
    let env = if mm.env_req { mm.env_out } else { None };
    mm.state.store(MAIL_IDLE, Release);
    Some((n, env))
}

/// the worker: take a posted job, work out every item's geometry, hand it back. True if it did one
///
/// # Safety
/// only the worker thread calls this
pub unsafe fn mail_work(m: *mut EchoMail, height: &dyn Fn(f32, f32) -> f32) -> bool {
    mail_work_with(m, height, None)
}

/// mail_work with the real walls snapshot (used when the job says `tri`)
///
/// # Safety
/// only the worker thread calls this; `tri` is not written while this box is POSTED or BUSY
pub unsafe fn mail_work_with(m: *mut EchoMail, height: &dyn Fn(f32, f32) -> f32, tri: Option<&crate::walls::Walls>)
                             -> bool {
    use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
    if (*m).state.compare_exchange(MAIL_POSTED, MAIL_BUSY, Acquire, Relaxed).is_err() {
        return false;
    }
    let mm = &mut *m;
    let l = mm.l;
    let (nbox, nwall, n) = (mm.nbox.min(MAX_BOXES), mm.nwall.min(TERRAIN_RAYS), mm.n.min(MAIL_ITEMS));
    let tri = if mm.tri { tri } else { None };
    let scene = Scene { boxes: &mm.boxes[..nbox], walls: &mm.walls[..nwall], height, tri };
    for it in mm.items[..n].iter_mut() {
        it.geo = scene.geo(it.s, l);
    }
    // Stage 2: the room (only with the real walls: the boxes know no roofs)
    if mm.env_req {
        mm.env_out = tri.map(|w| crate::reverb::estimate(w, mm.env_l, height(mm.env_l[0], mm.env_l[2])));
    }
    mm.done_jobs.fetch_add(1, Relaxed);
    mm.state.store(MAIL_DONE, Release);
    true
}

/// the dull copy of an engine sample: two one-pole low-passes at `fc` Hz (12 dB per octave), run once round the loop
/// first so the filter's state wraps and the loop stays seamless
pub fn lowpass(input: &[i16], out: &mut [i16], rate: u32, fc: f32) {
    let a = exp_neg(2.0 * core::f32::consts::PI * fc / rate.max(1) as f32);
    let k = 1.0 - a;
    let (mut y1, mut y2) = (0.0f32, 0.0f32);
    for pass in 0..2 {
        for (i, x) in input.iter().enumerate() {
            y1 += k * (*x as f32 - y1);
            y2 += k * (y1 - y2);
            if pass == 1 {
                if let Some(o) = out.get_mut(i) {
                    *o = y2.clamp(-32768.0, 32767.0) as i16;
                }
            }
        }
    }
}

/// the dull copy's corner frequency (in the sample's own pitch: a revving engine plays it up to ~1.9 x higher): what
/// bends ROUND a building (the twin) loses the highs
pub const DULL_HZ: f32 = 1500.0;
/// the echoes' copy: only a gentle roll-off (air over a few hundred metres, a facade's scatter) - a reflection off a
/// hard wall is nearly as bright as the sound itself
pub const BRIGHT_HZ: f32 = 6000.0;
/// DirectMusic plays a sample ~4 dB quieter than a plain DirectSound buffer at the same volume (measured for
/// engineloop): our copies of its crash / screech sounds are put this much down to match
pub const DMUSIC_MB: f32 = -400.0;
/// the panel's strength slider at most (player 2026-11-08 options modal: "Up to 400 %"). The strength is NOT a volume
/// (DirectSound volume only attenuates: 0 mB is its ceiling, a +12 dB echo of a sound at -7 dB would clip there) but the
/// echo voice's 3D min distance x strength: DirectSound's loudness is min distance / distance, so x4 = +12 dB, up to
/// the sound's own full level
pub const STRENGTH_MAX: f32 = 4.0;

/// one low-pass pole pair in place (a decoded one-shot: no loop to wrap)
pub fn lowpass_in_place(buf: &mut [i16], rate: u32, fc: f32) {
    let a = exp_neg(2.0 * core::f32::consts::PI * fc / rate.max(1) as f32);
    let k = 1.0 - a;
    let (mut y1, mut y2) = (0.0f32, 0.0f32);
    for x in buf.iter_mut() {
        y1 += k * (*x as f32 - y1);
        y2 += k * (y1 - y2);
        *x = y2.clamp(-32768.0, 32767.0) as i16;
    }
}

/// a screech echo follows its source (player 2026-11-13: "it plays the whole tire screech sound instead of stopping
/// when the tires are now gripping"): the game stops a car's screech the moment its tyres grip again; the wall's copy
/// of the last of it arrives `delay` later, so the echo stops then - not at the end of its sample. Returns the stop
/// time (0 = still following) and whether to stop now. `same` = the car still has that screech voice.
pub fn screech_follow(stop_at: f64, same: bool, now: f64, delay: f32) -> (f64, bool) {
    let stop_at = if stop_at == 0.0 && !same { now + delay as f64 } else { stop_at };
    (stop_at, stop_at > 0.0 && now >= stop_at)
}

/// one echo of a one-shot sound (a crash, a tyre screech): when it starts after the sound, where it stands, how loud
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub delay: f32,
    pub pos: V3,
    pub vol: f32,
    /// x the sound's 3D min distance (the strength)
    pub min_k: f32,
}

/// the echoes of a one-shot sound at s (`vol` its DirectSound volume, mB) heard at l: the same two reflections the
/// engines get, each the sound again `delay` later from the image of s in its wall
pub fn shots(scene: &Scene, s: V3, l: V3, vol: f32, strength: f32) -> [Option<Shot>; 2] {
    if strength <= 0.0 {
        return [None, None];
    }
    let picks = scene.best(s, l);
    picks.map(|p| {
        p.map(|(pl, delay)| Shot {
            delay,
            pos: image(s, &pl),
            vol: (vol + pl.loss_mb).clamp(VOL_MIN, 0.0),
            min_k: strength.min(STRENGTH_MAX),
        })
    })
}

#[cfg(all(not(test), target_arch = "x86"))]
pub use glue::{debug, frame, pause, probe, tri_info, watchdog, worker_info};

/// floats per engine voice in debug / probe
pub const DEBUG_N: usize = 30;

#[cfg(any(test, not(target_arch = "x86")))]
pub fn watchdog() {}

// ------------------------------------------------------------------ the game side (32-bit DLL only)
#[cfg(all(not(test), target_arch = "x86"))]
mod glue {
    use super::*;
    use crate::{rf, ru};

    // game addresses
    const SETTINGS: u32 = 0x0270_6300;
    const SETTINGS_MAGIC: u32 = u32::from_le_bytes(*b"CRDV");
    const S_ECHO_ON: u32 = SETTINGS + 32;
    const S_ECHO_K: u32 = SETTINGS + 36;
    const SOUND_ON: u32 = 0x012D_041C;
    const FRAME_DT: u32 = 0x012D_04A8;
    const CAMERA: u32 = 0x0261_0010; // -> camera object, its eye at +0x70 (the game's sound distances use it)
    const CAM_EYE: u32 = 0x70;
    const TABLE: u32 = 0x4204; // CAudioManager: 8 engines x 10 voices of {voice, car}
    const ROWS: usize = 8;
    const PER_ROW: usize = 10;
    const VOICES: usize = ROWS * PER_ROW;
    const V_MAGIC: u32 = 0xfc; // "DSLP": racemod engineloop made this voice a DirectSound buffer of its own
    const DSLP: u32 = 0x504C_5344;
    const V_BUF: u32 = 0x138; // IDirectSoundBuffer8
    const V_MIN: u32 = 0x11c; // min distance (float)
    const CAR_POS: u32 = 0xa18; // the sound's place (the game's SetPosition reads it)
    const CAR_VEL: u32 = 0xc20;
    // the world (memory city-racing-world-editor / crworld objtool.rs)
    const MAP: u32 = 0x012D_0CE0;
    const HEIGHTS: u32 = MAP + 0x215C; // 600 x 600 f32, x = -1200 + 4 col, z = 1200 - 4 row
    const PART_N: u32 = MAP + 0x10C;
    const PART_TABLE: u32 = MAP + 0x158;
    const PART_M: f32 = 120.0;
    const P_ON: u32 = 0x114;
    const P_LIST: u32 = 0x324;
    const P_COUNT: u32 = 0x5324;
    const LIST_CAP: u32 = 0x1400;
    const O_MODEL: u32 = 0x8a4;
    const O_TYPE: u32 = 0x9d0;
    const O_ACTIVE: u32 = 0xa34;
    const T_BUILDING: u32 = 0x100;
    const M_MIN: u32 = 0x25c;
    const M_SIZE: u32 = 0x29c;
    /// buildings this near the listener are walls (box centre)
    const GEO_RADIUS: f32 = 200.0;
    const GEO_EVERY: f64 = 0.25;
    const GEO_MOVE: f32 = 8.0;
    /// each voice looks for walls again about this often a second
    const PASS_HZ: f32 = 15.0;
    const ECHO_MAX_DIST: f32 = 1000.0;
    const QUIET_MS: u32 = 150;
    // one-shot sounds (CAudioManager): crashes = Imp01..20 (player 0x0046d180: voices +0x409c, cars +0x40a0, next
    // +0x4488), tyre screech = WhS01..14 (player 0x0046d310: +0x413c, +0x4140, next +0x448c). Each play: the next
    // voice in turn is placed at the car, given its volume (and a crash a random pitch) and played once.
    const IMP_TABLE: u32 = 0x409c;
    const IMP_N: usize = 20;
    const IMP_NEXT: u32 = 0x4488;
    const WHS_TABLE: u32 = 0x413c;
    const WHS_N: usize = 14;
    const WHS_NEXT: u32 = 0x448c;
    const V_WAV: u32 = 0x124; // the voice's file in memory: {bytes, size, refs}
    const V_BASE_HZ: u32 = 0x114; // its buffer's own frequency at load (the pitch factor's 1.0)
    const CAR_SCREECH: u32 = 0x7ff4; // the car's playing screech voice (0 = none)
    const SHOTS: usize = 48; // live 2026-11-08: 23 at once in 60 s of traffic (screech repeats), 24 was the cap
    // the game's import table (kernel32): how a DLL without imports reaches msacm32 (MP3 decoding)
    const IAT_LOADLIBRARYA: u32 = 0x0056_805C;
    const IAT_GETPROCADDRESS: u32 = 0x0056_8060;

    // DirectSound vtable slots
    const DS_CREATE: u32 = 3;
    const DS_DUPLICATE: u32 = 5;
    const B_QI: u32 = 0;
    const B_GET_CAPS: u32 = 3;
    const B_GET_FORMAT: u32 = 5;
    const B_GET_VOLUME: u32 = 6;
    const B_GET_FREQ: u32 = 8;
    const B_GET_STATUS: u32 = 9;
    const B_LOCK: u32 = 11;
    const B_PLAY: u32 = 12;
    const B_SET_CURSOR: u32 = 13;
    const B_SET_VOLUME: u32 = 15;
    const B_SET_FREQ: u32 = 17;
    const B_STOP: u32 = 18;
    const B_UNLOCK: u32 = 19;
    const D3_SET_MAX: u32 = 16;
    const D3_SET_MIN: u32 = 17;
    const D3_SET_POS: u32 = 19;
    const D3_SET_VEL: u32 = 20;
    const DEFERRED: u32 = 1;
    const IMMEDIATE: u32 = 0;
    static IID_DS3DBUFFER: [u32; 4] = [0x279A_FA86, 0x11CE_4981, 0x2000_21A5, 0x60E5_0BAF];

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
    fn call_i(obj: u32, slot: u32, a: i32) -> i32 {
        let f: extern "system" fn(u32, i32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, a)
    }
    fn call_f(obj: u32, slot: u32, a: f32, flag: u32) -> i32 {
        let f: extern "system" fn(u32, f32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, a, flag)
    }
    fn call_v3(obj: u32, slot: u32, v: V3, flag: u32) -> i32 {
        let f: extern "system" fn(u32, f32, f32, f32, u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, v[0], v[1], v[2], flag)
    }
    fn call_out(obj: u32, slot: u32, out: *mut u32) -> i32 {
        let f: extern "system" fn(u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(obj, slot)) };
        f(obj, out)
    }
    fn release(obj: u32) {
        if obj != 0 {
            call1(obj, 2);
        }
    }

    fn rv3(a: u32) -> V3 {
        [rf(a), rf(a + 4), rf(a + 8)]
    }
    /// a pointer worth following
    fn ok(p: u32) -> bool {
        p >= 0x10000 && p < 0xFFFF_0000 && p & 3 == 0
    }

    /// is `car` still one of the game's cars? The traffic manager's list (0x02649368: list +0x28 or, with carlimit,
    /// its copy in .crhl; count +0x128). A car address kept ACROSS frames is read only while it is in that list:
    /// the game's remove-all at quit (0x00442c40: while count > 0, remove list[0]) frees the cars, and the screech
    /// follow below read a freed one - an access violation in crdrive.dll on exit (2026-11-16 00:45, offset 0x12c00).
    /// The list and count change inside the game's own remove call, and this runs on the same (only) game thread.
    fn car_alive(car: u32) -> bool {
        const MGR: u32 = 0x0264_9368;
        const CL_LIST_VA: u32 = 0x0271_1000 + 0x15_3000;
        if !ok(car) {
            return false;
        }
        let list = if ru(CL_LIST_VA) != 0 { CL_LIST_VA } else { MGR + 0x28 };
        let n = ru(MGR + 0x128).min(1024);
        (0..n).any(|i| ru(list + 4 * i) == car)
    }
    fn now_ms() -> u32 {
        ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32
    }

    /// the ground under a point (the height map, as the wheels read it)
    fn height(x: f32, z: f32) -> f32 {
        let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.999);
        let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.999);
        let (c, r) = (fx as u32, fz as u32);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: u32, cc: u32| rf(HEIGHTS + 4 * (rr * 600 + cc));
        let a = at(r, c) * (1.0 - u) + at(r, c + 1) * u;
        let b = at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u;
        a * (1.0 - v) + b * v
    }

    #[derive(Clone, Copy)]
    struct Voice {
        voice: u32,
        car: u32,
        main: u32,
        /// twin, echo 1, echo 2: buffers and their 3D interfaces
        b: [u32; 3],
        b3: [u32; 3],
        made: bool,
        failed: bool,
        playing: bool,
        game_vol: i32,
        /// what we set the bright voice to last frame (i32::MIN = untouched): if it still reads that, the game did
        /// not set it this frame
        set_vol: i32,
        /// the 3D min distance each of b[] has now
        min_set: [f32; 3],
        st: VoiceState,
        out: VoiceOut,
    }

    impl Voice {
        const NEW: Voice = Voice { voice: 0, car: 0, main: 0, b: [0; 3], b3: [0; 3], made: false, failed: false,
                                   playing: false, game_vol: 0, set_vol: i32::MIN, min_set: [0.0; 3], st: VoiceState::NEW,
                                   out: VoiceOut { main_mb: 0.0, twin: Params::SILENT, echo: [Params::SILENT; 2] } };
    }

    struct Echoes {
        ds: u32,
        masters: [u32; ROWS],
        master_failed: [bool; ROWS],
        bright: [u32; ROWS],
        bright_failed: [bool; ROWS],
        v: [Voice; VOICES],
        boxes: [Obb; MAX_BOXES],
        nbox: usize,
        walls: [Plane; TERRAIN_RAYS],
        nwall: usize,
        geo_t: f64,
        geo_l: V3,
        now: f64,
        frame: u32,
        last_ms: u32,
        any_playing: bool,
        /// a voice whose geometry pass is due but not yet handed to the worker (its box was busy)
        due: [bool; VOICES],
        /// the worker's buffers (kept here, not on the stack: over 4 KB of locals would need __chkstk, which this
        /// DLL - linked against nothing - does not have): last frame's answers per voice (car, geometry), this
        /// frame's job, the answers taken out of the box
        answers: [Option<(u32, Geo)>; VOICES],
        jobs: [MailItem; MAIL_ITEMS],
        got: [MailItem; MAIL_ITEMS],
    }

    static mut E: Echoes = Echoes { ds: 0, masters: [0; ROWS], master_failed: [false; ROWS], bright: [0; ROWS],
                                    bright_failed: [false; ROWS], v: [Voice::NEW; VOICES],
                                    boxes: [Obb::NONE; MAX_BOXES], nbox: 0, walls: [Plane::NONE; TERRAIN_RAYS],
                                    nwall: 0, geo_t: -1.0, geo_l: [0.0; 3], now: 0.0, frame: 0, last_ms: 0,
                                    any_playing: false, due: [false; VOICES], answers: [None; VOICES],
                                    jobs: [MailItem::NONE; MAIL_ITEMS], got: [MailItem::NONE; MAIL_ITEMS] };

    // ---- the ECHO WORKER thread (2026-11-22, player: "try to make the second CPU for the audio thing"): the voices'
    // geometry passes (Scene::geo) run on another core through the mailbox (echo.rs EchoMail); everything else -
    // DirectSound, the game's lists, the voices' state - stays on the game's thread. No thread (an old Windows, the
    // Unicorn harnesses' stub LoadLibraryA / GetProcAddress) or a worker that stops answering: the game's thread does
    // the passes itself, exactly as before.
    /// Stage 1 (2026-11-22, player: "maybe if you can make it 2 threads"): TWO workers, one mailbox each
    const NW: usize = 2;
    static mut MAIL: [EchoMail; NW] = [EchoMail::NEW, EchoMail::NEW];
    /// 0 not tried yet, 1 running, 2 off
    static mut W_STATE: u32 = 0;
    /// workers actually started (1..=NW when running)
    static mut W_COUNT: usize = 0;
    static mut W_EVENT: [u32; NW] = [0; NW];
    static mut W_SET_EVENT: usize = 0;
    static mut W_WAIT: usize = 0;
    /// when the job now in each box was posted (game time, s; < 0 = none)
    static mut W_POSTED_AT: [f64; NW] = [-1.0; NW];
    /// a worker stopped answering: it may still be stuck INSIDE a job, so the walls snapshot is never written again
    static mut W_DIED: bool = false;

    // ---- the REAL walls snapshot (Stage 1, 2026-11-22): the buildings' collision meshes (walls.rs). Written ONLY on
    // the game's thread, in gather(), and only while every mailbox is IDLE (no worker inside a job); the workers read
    // it during their jobs. After a worker died it is off for good (boxes, exactly as before Stage 1).
    static mut WALLS: crate::walls::Walls = crate::walls::Walls::EMPTY;
    /// 0 = none yet, 1 = a snapshot is ready (jobs may use it), 2 = off for good
    static mut TRI: u32 = 0;
    /// the mesh store filled up: start it again at the next refresh
    static mut TRI_CLEAR: bool = false;
    /// the model's btBvhTriangleMeshShape (made at 0x00407360, stored at 0x00407373), its vtable, and its mesh
    /// (btTriangleIndexVertexArray: vtable, scaling +4, indexed meshes {size +0x18, capacity, data +0x20};
    /// btIndexedMesh = triangles, index base, index stride 12, vertices, vertex base, vertex stride)
    const M_SHAPE: u32 = 0x410;
    const VT_BVH: u32 = 0x0058_05FC;
    const VT_TIVA: u32 = 0x0058_0684;
    const SH_MESH: u32 = 0x30;
    /// triangles copied + built per refresh on the game's thread (~1 ms at most); the rest stay boxes until next time
    const NEW_TRI_BUDGET: usize = 1500;
    /// the game object's matrix: rows R_j with world = O + sum l_j R_j (D3D) -> walls' a[k][j] = R_j[k]
    /// (re-tools\walllink.py checks it against Bullet's own transform of the same building)
    const MATRIX_TRANSPOSED: bool = true;

    #[allow(static_mut_refs)]
    fn walls() -> &'static mut crate::walls::Walls {
        unsafe { &mut *core::ptr::addr_of_mut!(WALLS) }
    }

    /// for a READ-ONLY tool outside the game (re-tools\wallstat.py finds it by its two tag words in crdrive.dll's
    /// memory): tag, tag, frames, snapshot state, buildings as meshes, buildings as boxes, meshes kept, mirroring
    /// faces, workers running, worker jobs done, refreshes, mesh triangles kept
    /// ... Stage 2 adds (from +12): reverb bus 0 none / 1 playing / 2 failed, frames streamed, sounds fed last frame,
    /// settings set, decay (ms, the I3DL2 setting), wet level (dB x 10, signed), the room's closed share (x 1000)
    #[used]
    static mut LIVE: [u32; 19] = [0x4C57_5243, 0x3145_5649, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]; // "CRWL" "IVE1"
    static mut REFRESHES: u32 = 0;

    #[allow(static_mut_refs)]
    fn live_update(nbox: usize) {
        let w = walls();
        let (state, jobs) = worker_info();
        let b = bus();
        let closed = b.room.map_or(0.0, |r| r.closed());
        unsafe {
            let p = core::ptr::addr_of_mut!(LIVE) as *mut u32;
            let v = [LIVE[2].wrapping_add(1), TRI, w.ninst as u32, nbox as u32, w.nmesh as u32, w.nwface as u32,
                     if state == 1 { W_COUNT as u32 } else { 0 }, jobs, REFRESHES, w.ntri as u32,
                     if b.failed { 2 } else if b.playing { 1 } else { 0 }, b.mixed, b.fed, b.sets,
                     (b.decay * 1000.0) as u32, (b.wet_db * 10.0) as i32 as u32, (closed * 1000.0) as u32];
            for (k, x) in v.iter().enumerate() {
                core::ptr::write_volatile(p.add(2 + k), *x);
            }
        }
    }

    /// tools: (snapshot state, buildings placed, meshes kept, mirroring faces, workers running)
    pub fn tri_info() -> (u32, u32, u32, u32, u32) {
        let w = walls();
        (unsafe { TRI }, w.ninst as u32, w.nmesh as u32, w.nwface as u32, unsafe { W_COUNT } as u32)
    }

    /// kernel32 VirtualQuery (through the game's own LoadLibraryA / GetProcAddress, once); 0 = none (a harness stub:
    /// then nothing is "readable" and every building stays a box)
    static mut VQ: usize = 0;
    static mut VQ_TRIED: bool = false;

    /// the whole span [a, a + n) is committed, readable memory (one region). Stage 1 follows a pointer chain the echo
    /// system never read before (model +0x410 -> shape -> mesh -> its arrays): a wrong guess must not crash the game
    fn readable(a: u32, n: u32) -> bool {
        if unsafe { !VQ_TRIED } {
            unsafe { VQ_TRIED = true };
            let (ll, gpa) = (ru(IAT_LOADLIBRARYA), ru(IAT_GETPROCADDRESS));
            if ok(ll) && ok(gpa) {
                let load: extern "system" fn(*const u8) -> u32 = unsafe { core::mem::transmute(ll as usize) };
                let get: extern "system" fn(u32, *const u8) -> usize = unsafe { core::mem::transmute(gpa as usize) };
                let k = load(b"kernel32.dll\0".as_ptr());
                if ok(k) && ru(k) & 0xffff == 0x5a4d {
                    let f = get(k, b"VirtualQuery\0".as_ptr());
                    if fn_ok(f) {
                        unsafe { VQ = f };
                    }
                }
            }
        }
        let f = unsafe { VQ };
        if f == 0 || a < 0x10000 || n == 0 || a.checked_add(n).is_none() {
            return false;
        }
        // MEMORY_BASIC_INFORMATION (32-bit): base, allocation base, allocation protect, region size, state, protect, type
        let mut mbi = [0u32; 7];
        let q: extern "system" fn(u32, *mut u32, u32) -> u32 = unsafe { core::mem::transmute(f) };
        if q(a, mbi.as_mut_ptr(), 28) < 28 {
            return false;
        }
        const MEM_COMMIT: u32 = 0x1000;
        const READ: u32 = 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80;
        let (base, size, state, prot) = (mbi[0], mbi[3], mbi[4], mbi[5]);
        state == MEM_COMMIT && prot & READ != 0 && prot & 0x100 == 0 && a + n <= base.wrapping_add(size)
            && base.wrapping_add(size) > base
    }

    /// a building model's collision mesh in the game, after every check: (fingerprint, triangles, index base,
    /// vertex base, vertex stride, scale). None: it stays a box
    fn game_mesh(m: u32) -> Option<(u32, usize, u32, u32, u32, V3)> {
        if !readable(m + M_SHAPE, 4) {
            return None;
        }
        let sh = ru(m + M_SHAPE);
        if !ok(sh) || !readable(sh, SH_MESH + 4) || ru(sh) != VT_BVH {
            return None;
        }
        let mi = ru(sh + SH_MESH);
        if !ok(mi) || !readable(mi, 0x24) || ru(mi) != VT_TIVA || ru(mi + 0x18) != 1 {
            return None;
        }
        let im = ru(mi + 0x20);
        if !ok(im) || !readable(im, 24) {
            return None;
        }
        let (nt, ib, is, nv, vb, vs) = (ru(im), ru(im + 4), ru(im + 8), ru(im + 12), ru(im + 16), ru(im + 20));
        if nt == 0 || nt as usize > crate::walls::MAX_MESH_TRIS || is != 12 || !(12..=64).contains(&vs) || nv == 0
            || nv > 65536 || !ok(ib) || !ok(vb) || !readable(ib, nt * 12) || !readable(vb, nv * vs) {
            return None;
        }
        let sc = rv3(mi + 4);
        if !(0..3).all(|k| (0.01..100.0).contains(&sc[k])) {
            return None;
        }
        for k in 0..nt * 3 {
            if ru(ib + 4 * k) >= nv {
                return None;
            }
        }
        Some((vb ^ ib.rotate_left(7) ^ (nt << 16), nt as usize, ib, vb, vs, sc))
    }

    /// models already checked (VirtualQuery is a system call: not ~6 per building per refresh on the game's thread):
    /// (model, its shape, the mesh fingerprint, the mesh's index in the store). Emptied with the store
    const MCACHE: usize = 512;
    static mut MC: [(u32, u32, u32, u32); MCACHE] = [(0, 0, 0, 0); MCACHE];
    static mut MC_N: usize = 0;

    /// a model seen before: still the same shape AND the same mesh data (plain reads: a live object's model and its
    /// shape are alive) -> its mesh in the store
    #[allow(static_mut_refs)]
    fn cached_mesh(w: &crate::walls::Walls, m: u32) -> Option<usize> {
        let n = unsafe { MC_N };
        let e = unsafe { MC[..n].iter().find(|e| e.0 == m) }?;
        let sh = ru(m + M_SHAPE);
        if sh != e.1 {
            return None;
        }
        let im = ru(ru(sh + SH_MESH) + 0x20);
        let (nt, ib, vb) = (ru(im), ru(im + 4), ru(im + 16));
        let fp = vb ^ ib.rotate_left(7) ^ (nt << 16);
        let i = e.3 as usize;
        if fp == e.2 && i < w.nmesh && w.meshes[i].key == sh && w.meshes[i].fp == fp { Some(i) } else { None }
    }

    #[allow(static_mut_refs)]
    fn cache_mesh(m: u32, sh: u32, fp: u32, i: usize) {
        unsafe {
            if let Some(e) = MC[..MC_N].iter_mut().find(|e| e.0 == m) {
                *e = (m, sh, fp, i as u32);
            } else if MC_N < MCACHE {
                MC[MC_N] = (m, sh, fp, i as u32);
                MC_N += 1;
            }
        }
    }

    /// building `o` (model `m`) as its real mesh into the snapshot (copied once per model, within the budget). False:
    /// no usable mesh / not yet / full - it stays a box this time
    fn place_mesh(w: &mut crate::walls::Walls, o: u32, m: u32, budget: &mut usize) -> bool {
        let mesh = if let Some(i) = cached_mesh(w, m) {
            i
        } else {
        let Some((fp, nt, ib, vb, vs, sc)) = game_mesh(m) else { return false };
        let sh = ru(m + M_SHAPE);
        let i = match w.find_mesh(sh, fp) {
            Some(i) => i,
            None => {
                if nt > *budget {
                    return false;
                }
                if !w.has_room(nt) {
                    unsafe { TRI_CLEAR = true };
                    return false;
                }
                *budget -= nt;
                let vert = |t: usize, k: usize| -> V3 {
                    let idx = ru(ib + 12 * t as u32 + 4 * k as u32);
                    let p = rv3(vb + idx * vs);
                    [p[0] * sc[0], p[1] * sc[1], p[2] * sc[2]]
                };
                match w.add_mesh(sh, fp, nt, &vert) {
                    Some(i) => i,
                    None => return false,
                }
            }
        };
        cache_mesh(m, sh, fp, i);
        i
        };
        let (r0, r1, r2, org) = (rv3(o), rv3(o + 0x10), rv3(o + 0x20), rv3(o + 0x30));
        let a = if MATRIX_TRANSPOSED {
            [[r0[0], r1[0], r2[0]], [r0[1], r1[1], r2[1]], [r0[2], r1[2], r2[2]]]
        } else {
            [r0, r1, r2]
        };
        w.place(mesh, o, a, org)
    }
    /// a worker that has not answered a job within this much game time is given up (s)
    const WORKER_DEAD_S: f64 = 0.5;
    const WORKER_STACK: u32 = 256 * 1024;
    /// the worker wakes at least this often (ms) even when nobody signals it
    const WORKER_NAP_MS: u32 = 50;

    fn mail(i: usize) -> *mut EchoMail {
        unsafe { core::ptr::addr_of_mut!(MAIL[i.min(NW - 1)]) }
    }

    /// no worker is inside a job and no answer waits: the walls snapshot may be rewritten
    fn all_idle() -> bool {
        (0..NW).all(|i| unsafe { (*mail(i)).idle() })
    }

    /// a function address from GetProcAddress: plausible (no alignment rule, unlike data)
    fn fn_ok(f: usize) -> bool {
        (0x10000..0xFFFF_0000).contains(&f)
    }

    extern "system" fn worker_main(param: u32) -> u32 {
        let i = (param as usize).min(NW - 1);
        let wait: extern "system" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(W_WAIT) };
        let hfn: &dyn Fn(f32, f32) -> f32 = &height;
        loop {
            wait(unsafe { W_EVENT[i] }, WORKER_NAP_MS);
            // the snapshot is only read inside a job (POSTED -> BUSY -> DONE); the game's thread writes it only while
            // every box is IDLE
            let w: &crate::walls::Walls = walls();
            unsafe { mail_work_with(mail(i), hfn, Some(w)) };
        }
    }

    /// the worker thread, made ONCE and lazily (from the first audio frame - never from DllMain, whose loader lock a
    /// new thread's start would wait on) through the game's own LoadLibraryA / GetProcAddress
    fn worker_start() -> bool {
        let (ll, gpa) = (ru(IAT_LOADLIBRARYA), ru(IAT_GETPROCADDRESS));
        if !ok(ll) || !ok(gpa) {
            return false;
        }
        let load: extern "system" fn(*const u8) -> u32 = unsafe { core::mem::transmute(ll as usize) };
        let get: extern "system" fn(u32, *const u8) -> usize = unsafe { core::mem::transmute(gpa as usize) };
        let k = load(b"kernel32.dll\0".as_ptr());
        if !ok(k) || ru(k) & 0xffff != 0x5a4d {
            return false; // not a real module ("MZ"): a harness stub
        }
        let ct = get(k, b"CreateThread\0".as_ptr());
        let ce = get(k, b"CreateEventA\0".as_ptr());
        let se = get(k, b"SetEvent\0".as_ptr());
        let wf = get(k, b"WaitForSingleObject\0".as_ptr());
        if !(fn_ok(ct) && fn_ok(ce) && fn_ok(se) && fn_ok(wf)) {
            return false;
        }
        let create_event: extern "system" fn(u32, i32, i32, u32) -> u32 = unsafe { core::mem::transmute(ce) };
        unsafe {
            W_SET_EVENT = se;
            W_WAIT = wf;
        }
        type Start = extern "system" fn(u32) -> u32;
        let create_thread: extern "system" fn(u32, u32, Start, u32, u32, *mut u32) -> u32 =
            unsafe { core::mem::transmute(ct) };
        for i in 0..NW {
            let ev = create_event(0, 0, 0, 0); // auto-reset, not signalled
            if ev == 0 {
                break;
            }
            unsafe { W_EVENT[i] = ev };
            if create_thread(0, WORKER_STACK, worker_main, i as u32, 0, core::ptr::null_mut()) == 0 {
                break;
            }
            unsafe { W_COUNT = i + 1 };
        }
        unsafe { W_COUNT > 0 }
    }

    fn worker_wake(i: usize) {
        let set: extern "system" fn(u32) -> i32 = unsafe { core::mem::transmute(W_SET_EVENT) };
        set(unsafe { W_EVENT[i.min(NW - 1)] });
    }

    /// tools (debug / probe): 0 untried, 1 running, 2 off; jobs the workers finished (all of them)
    pub fn worker_info() -> (u32, u32) {
        let done: u32 = (0..NW).map(|i| unsafe { (*mail(i)).done_jobs.load(core::sync::atomic::Ordering::Relaxed) }).sum();
        (unsafe { W_STATE }, done)
    }

    #[allow(static_mut_refs)]
    fn e() -> &'static mut Echoes {
        unsafe { &mut *core::ptr::addr_of_mut!(E) }
    }

    /// the buildings near the listener, from the streamed-in land parts (nearest kept when there are too many)
    /// ... and (Stage 1) each one as its REAL mesh into `tri` when it can be; only the rest stay boxes
    fn gather(l: V3, boxes: &mut [Obb; MAX_BOXES], tri: Option<&mut crate::walls::Walls>) -> usize {
        let mut nbox = 0usize;
        let mut tri = tri;
        let mut budget = NEW_TRI_BUDGET;
        if let Some(w) = tri.as_deref_mut() {
            if unsafe { TRI_CLEAR } {
                w.clear();
                unsafe {
                    TRI_CLEAR = false;
                    MC_N = 0; // the cached models point into the store just emptied
                }
            }
            w.begin();
        }
        let parts = ru(PART_N);
        if parts == 0 || parts > 64 {
            if let Some(w) = tri {
                w.finish(l);
            }
            return 0;
        }
        let px = ((l[0] + 1200.0) / PART_M) as i32;
        let pz = ((1200.0 - l[2]) / PART_M) as i32;
        let reach = (GEO_RADIUS / PART_M) as i32 + 1;
        let mut far = [0.0f32; MAX_BOXES];
        for zz in (pz - reach).max(0)..=(pz + reach).min(parts as i32 - 1) {
            for xx in (px - reach).max(0)..=(px + reach).min(parts as i32 - 1) {
                let part = ru(PART_TABLE + 4 * (zz as u32 * parts + xx as u32));
                if !ok(part) || ru(part + P_ON) == 0 {
                    continue;
                }
                let count = ru(part + P_COUNT).min(LIST_CAP);
                for k in 0..count {
                    let o = ru(part + P_LIST + 4 * k);
                    if !ok(o) || ru(o + O_TYPE) != T_BUILDING || ru(o + O_ACTIVE) == 0 {
                        continue;
                    }
                    let m = ru(o + O_MODEL);
                    if !ok(m) {
                        continue;
                    }
                    let (pa, ps) = (ru(m + M_MIN), ru(m + M_SIZE));
                    if !ok(pa) || !ok(ps) {
                        continue;
                    }
                    let (mn, sz) = (rv3(pa), rv3(ps));
                    let ax = [rv3(o), rv3(o + 0x10), rv3(o + 0x20)];
                    let mut bx = Obb { c: rv3(o + 0x30), ax, h: [0.0; 3], id: o };
                    let mut good = true;
                    for i in 0..3 {
                        let al = len(ax[i]);
                        if !(0.01..100.0).contains(&al) || !(0.0..2000.0).contains(&sz[i]) {
                            good = false;
                            break;
                        }
                        bx.ax[i] = mul(ax[i], 1.0 / al);
                        bx.h[i] = 0.5 * sz[i] * al;
                        // the box centre in the world: origin + the local centre along each (scaled) axis
                        bx.c = add(bx.c, mul(ax[i], mn[i] + 0.5 * sz[i]));
                    }
                    if !good {
                        continue;
                    }
                    let dist = len(sub(bx.c, l)) - len([bx.h[0], 0.0, bx.h[2]]);
                    if dist > GEO_RADIUS {
                        continue;
                    }
                    // its real mesh (any tilt, any size); else the old box (upright, at least 2 m tall only)
                    if let Some(w) = tri.as_deref_mut() {
                        if place_mesh(w, o, m, &mut budget) {
                            continue;
                        }
                    }
                    if fabs(bx.ax[1][1]) < 0.9 || bx.h[1] < 1.0 {
                        continue;
                    }
                    if nbox < MAX_BOXES {
                        boxes[nbox] = bx;
                        far[nbox] = dist;
                        nbox += 1;
                    } else {
                        let mut w = 0;
                        for (i, f) in far.iter().enumerate() {
                            if *f > far[w] {
                                w = i;
                            }
                        }
                        if dist < far[w] {
                            boxes[w] = bx;
                            far[w] = dist;
                        }
                    }
                }
            }
        }
        if let Some(w) = tri {
            w.finish(l);
        }
        nbox
    }

    /// a copy of engine row `row`'s sample through a low-pass at `fc`, made once from one of its voices (0 = cannot)
    fn master(ds: u32, src: u32, fc: f32, slot: &mut u32, failed: &mut bool) -> u32 {
        if *slot != 0 || *failed {
            return *slot;
        }
        *failed = true;
        // its format (mono 16-bit, as engineloop demands) and size
        let mut wfx = [0u8; 20];
        let mut got = 0u32;
        let getf: extern "system" fn(u32, *mut u8, u32, *mut u32) -> i32 =
            unsafe { core::mem::transmute(method(src, B_GET_FORMAT)) };
        if getf(src, wfx.as_mut_ptr(), 18, &mut got) < 0 {
            return 0;
        }
        let rd16 = |o: usize| u16::from_le_bytes([wfx[o], wfx[o + 1]]);
        let rate = u32::from_le_bytes([wfx[4], wfx[5], wfx[6], wfx[7]]);
        if rd16(0) != 1 || rd16(2) != 1 || rd16(14) != 16 {
            return 0;
        }
        wfx[16] = 0;
        wfx[17] = 0;
        let mut caps = [0u32; 5];
        caps[0] = 20;
        if call_out(src, B_GET_CAPS, caps.as_mut_ptr()) < 0 || caps[2] < 64 {
            return 0;
        }
        let bytes = caps[2] & !1;
        #[repr(C)]
        struct Desc {
            size: u32,
            flags: u32,
            bytes: u32,
            res: u32,
            fmt: *const u8,
            alg: [u32; 4],
        }
        let desc = Desc { size: 36, flags: 0x0003_80B0, bytes, res: 0, fmt: wfx.as_ptr(), alg: [0; 4] };
        let create: extern "system" fn(u32, *const Desc, *mut u32, u32) -> i32 =
            unsafe { core::mem::transmute(method(ds, DS_CREATE)) };
        let mut dst = 0u32;
        if create(ds, &desc, &mut dst, 0) < 0 || dst == 0 {
            return 0;
        }
        type Lock = extern "system" fn(u32, u32, u32, *mut *mut u8, *mut u32, *mut *mut u8, *mut u32, u32) -> i32;
        type Unlock = extern "system" fn(u32, *mut u8, u32, *mut u8, u32) -> i32;
        let (lk_s, ul_s): (Lock, Unlock) =
            unsafe { (core::mem::transmute(method(src, B_LOCK)), core::mem::transmute(method(src, B_UNLOCK))) };
        let (lk_d, ul_d): (Lock, Unlock) =
            unsafe { (core::mem::transmute(method(dst, B_LOCK)), core::mem::transmute(method(dst, B_UNLOCK))) };
        let (mut a1, mut n1, mut a2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        let (mut b1, mut m1, mut b2, mut m2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if lk_s(src, 0, bytes, &mut a1, &mut n1, &mut a2, &mut n2, 0) < 0 || a1.is_null() {
            release(dst);
            return 0;
        }
        if lk_d(dst, 0, bytes, &mut b1, &mut m1, &mut b2, &mut m2, 0) < 0 || b1.is_null() {
            ul_s(src, a1, n1, a2, n2);
            release(dst);
            return 0;
        }
        let n = (n1.min(m1) / 2) as usize;
        let input = unsafe { core::slice::from_raw_parts(a1 as *const i16, n) };
        let out = unsafe { core::slice::from_raw_parts_mut(b1 as *mut i16, n) };
        lowpass(input, out, rate, fc);
        ul_d(dst, b1, m1, b2, m2);
        ul_s(src, a1, n1, a2, n2);
        *slot = dst;
        *failed = false;
        dst
    }

    /// the voice's twin (a duplicate of its row's dull copy) and two echo voices (of the bright copy)
    fn make(v: &mut Voice, ds: u32, dull: u32, bright: u32) -> bool {
        if v.made {
            return true;
        }
        if v.failed || dull == 0 || bright == 0 {
            return false;
        }
        v.failed = true;
        let dup: extern "system" fn(u32, u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(ds, DS_DUPLICATE)) };
        let min_d = rf(v.voice + V_MIN).clamp(0.5, 50.0);
        for k in 0..3 {
            let mut b = 0u32;
            // twin and the late echo from the dull copy (a far wall booms), the first echo bright (a near slap)
            if dup(ds, if k == 1 { bright } else { dull }, &mut b) < 0 || b == 0 {
                return false;
            }
            let qi: extern "system" fn(u32, *const u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(b, B_QI)) };
            let mut b3 = 0u32;
            if qi(b, IID_DS3DBUFFER.as_ptr(), &mut b3) < 0 || b3 == 0 {
                release(b);
                return false;
            }
            call_f(b3, D3_SET_MIN, min_d, IMMEDIATE);
            call_f(b3, D3_SET_MAX, ECHO_MAX_DIST, IMMEDIATE);
            call_i(b, B_SET_VOLUME, VOL_MIN as i32);
            v.b[k] = b;
            v.b3[k] = b3;
            v.min_set[k] = min_d;
        }
        v.made = true;
        v.failed = false;
        true
    }

    fn stop(v: &mut Voice) {
        if v.playing {
            for b in v.b {
                if b != 0 {
                    call1(b, B_STOP);
                }
            }
            v.playing = false;
        }
    }

    fn apply(b: u32, b3: u32, p: &Params, min_d: f32, set_min: &mut f32) {
        call_i(b, B_SET_VOLUME, p.vol.clamp(VOL_MIN, 0.0) as i32);
        if p.vol > VOL_MIN + 1.0 {
            call_u(b, B_SET_FREQ, (p.freq as u32).clamp(100, 200_000));
            call_v3(b3, D3_SET_POS, p.pos, DEFERRED);
            call_v3(b3, D3_SET_VEL, p.vel, DEFERRED);
            let want = (min_d * p.min_k).clamp(0.05, 500.0);
            if fabs(want - *set_min) > 1e-3 {
                call_f(b3, D3_SET_MIN, want, DEFERRED);
                *set_min = want;
            }
        }
    }

    /// stop every echo voice (the game paused its sounds, or stopped calling)
    pub fn pause() {
        let s = e();
        for v in s.v.iter_mut() {
            stop(v);
        }
        shots_off();
        bus_stop();
        s.any_playing = false;
    }

    /// from the draw doors: the audio frame has not run for a while (menus, loading) = quiet
    pub fn watchdog() {
        let s = e();
        if s.any_playing && now_ms().wrapping_sub(s.last_ms) > QUIET_MS {
            pause();
        }
    }

    /// a new sound device (or the first frame): everything made on the old one went with it - forget it in place
    fn reset(s: &mut Echoes, ds: u32) {
        s.ds = ds;
        s.masters = [0; ROWS];
        s.master_failed = [false; ROWS];
        s.bright = [0; ROWS];
        s.bright_failed = [false; ROWS];
        let o = one();
        o.imp = [0; IMP_N];
        o.imp_failed = [false; IMP_N];
        o.whs = [0; WHS_N];
        o.whs_failed = [false; WHS_N];
        o.shots = [ShotSlot::FREE; SHOTS];
        o.imp_next = u32::MAX;
        o.whs_next = u32::MAX;
        for v in s.v.iter_mut() {
            *v = Voice::NEW;
        }
        s.nbox = 0;
        s.due = [false; VOICES];
        s.nwall = 0;
        s.geo_t = -1.0;
        s.any_playing = false;
    }

    // ---- the REVERB BUS (audio Stage 2, 2026-11-22): ONE 2D stereo 44.1 kHz stream buffer carrying DirectSound's I3DL2
    // reverb; every engine near the ears is mixed into it here (reverb.rs mix_into: its own pitch, game volume,
    // distance, muffling, and the room's wet level). The stream runs on: a sound that stops leaves its tail ringing
    // (silence goes in, the room's decay comes out). The room (decay, level, delays) comes from the walls (the echo
    // worker's reverb::estimate). A step that fails (no effects, a refused buffer): the bus stays off, the rest of the
    // sound plays exactly as before.
    const BUS_LEAD: u32 = 6 * 4 * crate::reverb::BUS_RATE / 50; // 120 ms ahead of the play cursor (bytes)
    const BUS_GUARD: u32 = 12 * 4 * crate::reverb::BUS_RATE / 50; // then 240 ms of silence (a stalled frame: quiet)
    const BUS_BYTES: u32 = 4 * crate::reverb::BUS_RATE; // a 1 s ring
    const BUS_FLAGS: u32 = 0x0001_0000 | 0x8000 | 0x80 | 0x200; // GETCURRENTPOSITION2 | GLOBALFOCUS | VOLUME | CTRLFX
    const BUS_MAX_FRAMES: usize = 8192;
    /// the engine rows' samples (E01..E08: 1.2..7.7 s at 22050 Hz), copied once per row from one of its voices
    const PCM_CAP: usize = ROWS * 180_000;
    const B_SET_FX: u32 = 21;
    const B_GET_OBJ_IN_PATH: u32 = 23;
    const B_GET_POS: u32 = 4;
    const FX_SET_ALL: u32 = 3;
    static IID_DSB8: [u32; 4] = [0x6825_A449, 0x4D82_7524, 0xE350_0F92, 0x1EAB_B36A];
    static GUID_I3DL2: [u32; 4] = [0xEF98_5E71, 0x42D4_D5C7, 0x072D_4DBA, 0xF496_2E3E];
    static IID_I3DL2_8: [u32; 4] = [0x4B16_6A6A, 0x43F3_0D66, 0x62EE_E380, 0xA4E1_DE80];
    /// the room is asked again this often (s): it changes as fast as the player drives into a tunnel
    const ENV_EVERY: f64 = 0.25;
    /// smoothing (s): the decay eases over to a new room, the level a bit quicker
    const TAU_DECAY: f32 = 0.6;
    const TAU_WET: f32 = 0.3;
    /// the reverb's settings are set again at most this often (s), and only when the decay moved this much (share)
    const SET_EVERY: f64 = 0.1;
    const SET_STEP: f32 = 0.03;
    /// settings +40 = 1: the panel set +44 = the reverb's strength (0..4); else 1 (the panel has no slider yet)
    const S_REV_SET: u32 = SETTINGS + 40;
    const S_REV_K: u32 = SETTINGS + 44;

    #[derive(Clone, Copy)]
    struct Bus {
        ds: u32,
        buf: u32,
        fx: u32,
        failed: bool,
        playing: bool,
        wpos: u32,
        rows: [(u32, u32, u32); ROWS], // (offset, samples, rate) in PCM
        row_tried: [bool; ROWS],
        pcm_used: usize,
        phase: [f64; VOICES],
        gain: [f32; VOICES],
        room: Option<crate::reverb::Room>,
        decay: f32,
        wet_db: f32,
        refl: f32,
        rev: f32,
        mfp: f32,
        set_decay: f32,
        set_t: f64,
        env_t: f64,
        /// tools: frames mixed, sounds fed last frame, settings set
        mixed: u32,
        fed: u32,
        sets: u32,
    }

    static mut BUS: Bus = Bus { ds: 0, buf: 0, fx: 0, failed: false, playing: false, wpos: 0, rows: [(0, 0, 0); ROWS],
                                row_tried: [false; ROWS], pcm_used: 0, phase: [0.0; VOICES], gain: [0.0; VOICES],
                                room: None, decay: 1.0, wet_db: -100.0, refl: 0.01, rev: 0.02, mfp: 10.0,
                                set_decay: -1.0, set_t: -1.0, env_t: -1.0, mixed: 0, fed: 0, sets: 0 };
    static mut PCM: [i16; PCM_CAP] = [0; PCM_CAP];
    static mut ACC: [f32; BUS_MAX_FRAMES] = [0.0; BUS_MAX_FRAMES];
    static mut OUT: [i16; 2 * BUS_MAX_FRAMES] = [0; 2 * BUS_MAX_FRAMES];

    #[allow(static_mut_refs)]
    fn bus() -> &'static mut Bus {
        unsafe { &mut *core::ptr::addr_of_mut!(BUS) }
    }

    /// one engine into the bus this frame (filled by frame()'s voice loop)
    #[derive(Clone, Copy)]
    struct BusIn {
        idx: u16,
        row: u8,
        freq: f32,
        vol_mb: f32,
        dist: f32,
        occl: f32,
        min_d: f32,
    }
    static mut BUS_IN: [BusIn; VOICES] = [BusIn { idx: 0, row: 0, freq: 0.0, vol_mb: -10000.0, dist: 0.0, occl: 0.0,
                                                  min_d: 5.0 }; VOICES];
    static mut BUS_N: usize = 0;

    /// a crash / tyre screech into the bus (its decoded copy `master`, mono 16-bit, `n` samples): played through once
    /// (a crash: then the room rings it out) or, a screech, looped while the game still holds it and ramped out when it
    /// stops (no ghost screech in a tunnel)
    #[derive(Clone, Copy)]
    struct BusShot {
        master: u32,
        n: u32,
        pos: f64,
        step: f64,
        vol_mb: f32,
        src: V3,
        min_d: f32,
        follow: bool,
        car: u32,
        voice: u32,
        gain: f32,
        live: bool,
    }
    const BUS_SHOTS: usize = 16;
    static mut BSHOT: [BusShot; BUS_SHOTS] = [BusShot { master: 0, n: 0, pos: 0.0, step: 0.0, vol_mb: -10000.0,
                                                        src: [0.0; 3], min_d: 5.0, follow: false, car: 0, voice: 0,
                                                        gain: 0.0, live: false }; BUS_SHOTS];

    /// schedule(): the game just played a one-shot (its decoded copy, its pitch on that copy's rate, its volume)
    #[allow(clippy::too_many_arguments, static_mut_refs)]
    fn bus_shot(master: u32, freq: u32, vol_mb: f32, src: V3, min_d: f32, follow: bool, car: u32, voice: u32) {
        if master == 0 {
            return;
        }
        let mut caps = [0u32; 5];
        caps[0] = 20;
        if call_out(master, B_GET_CAPS, caps.as_mut_ptr()) < 0 || caps[2] < 4 {
            return;
        }
        let slots = unsafe { &mut BSHOT };
        // a free slot, else the quietest one (a fresh crash matters more than an old tail's input)
        let mut at = slots.iter().position(|x| !x.live);
        if at.is_none() {
            let mut q = 0;
            for (k, x) in slots.iter().enumerate() {
                if x.vol_mb < slots[q].vol_mb {
                    q = k;
                }
            }
            at = Some(q);
        }
        let k = at.unwrap_or(0);
        slots[k] = BusShot { master, n: caps[2] / 2, pos: 0.0, step: freq as f64 / crate::reverb::BUS_RATE as f64,
                             vol_mb, src, min_d, follow, car, voice, gain: 0.0, live: true };
    }

    #[allow(static_mut_refs)]
    fn bus_feed(x: BusIn) {
        unsafe {
            if BUS_N < VOICES {
                BUS_IN[BUS_N] = x;
                BUS_N += 1;
            }
        }
    }

    type LockFn = extern "system" fn(u32, u32, u32, *mut *mut u8, *mut u32, *mut *mut u8, *mut u32, u32) -> i32;
    type UnlockFn = extern "system" fn(u32, *mut u8, u32, *mut u8, u32) -> i32;

    /// the stream buffer with its reverb, made once on this sound device
    fn bus_make(ds: u32) -> bool {
        let b = bus();
        if b.ds != ds {
            // a new device: whatever was made went with the old one (its rows' samples are copied again too)
            *b = Bus { ds, ..BUS_NEW };
        }
        if b.buf != 0 {
            return true;
        }
        if b.failed {
            return false;
        }
        b.failed = true;
        let rate = crate::reverb::BUS_RATE;
        let mut wfx = [0u8; 18];
        wfx[0..2].copy_from_slice(&1u16.to_le_bytes());
        wfx[2..4].copy_from_slice(&2u16.to_le_bytes());
        wfx[4..8].copy_from_slice(&rate.to_le_bytes());
        wfx[8..12].copy_from_slice(&(rate * 4).to_le_bytes());
        wfx[12..14].copy_from_slice(&4u16.to_le_bytes());
        wfx[14..16].copy_from_slice(&16u16.to_le_bytes());
        #[repr(C)]
        struct Desc {
            size: u32,
            flags: u32,
            bytes: u32,
            res: u32,
            fmt: *const u8,
            alg: [u32; 4],
        }
        let desc = Desc { size: 36, flags: BUS_FLAGS, bytes: BUS_BYTES, res: 0, fmt: wfx.as_ptr(), alg: [0; 4] };
        let create: extern "system" fn(u32, *const Desc, *mut u32, u32) -> i32 =
            unsafe { core::mem::transmute(method(ds, DS_CREATE)) };
        let mut b1 = 0u32;
        if create(ds, &desc, &mut b1, 0) < 0 || b1 == 0 {
            return false;
        }
        let qi: extern "system" fn(u32, *const u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(b1, B_QI)) };
        let mut b8 = 0u32;
        let ok8 = qi(b1, IID_DSB8.as_ptr(), &mut b8) >= 0 && b8 != 0;
        release(b1);
        if !ok8 {
            return false;
        }
        // the effect: DSEFFECTDESC {size 32, flags 0, guid, 0, 0}
        let mut eff = [0u32; 8];
        eff[0] = 32;
        eff[2..6].copy_from_slice(&GUID_I3DL2);
        let mut result = 0u32;
        let set_fx: extern "system" fn(u32, u32, *const u32, *mut u32) -> i32 =
            unsafe { core::mem::transmute(method(b8, B_SET_FX)) };
        if set_fx(b8, 1, eff.as_ptr(), &mut result) < 0 {
            release(b8);
            return false;
        }
        let get_obj: extern "system" fn(u32, *const u32, u32, *const u32, *mut u32) -> i32 =
            unsafe { core::mem::transmute(method(b8, B_GET_OBJ_IN_PATH)) };
        let mut fx = 0u32;
        if get_obj(b8, GUID_I3DL2.as_ptr(), 0, IID_I3DL2_8.as_ptr(), &mut fx) < 0 || fx == 0 {
            release(b8);
            return false;
        }
        // silence in it, then playing (looped) from the start
        let lk: LockFn = unsafe { core::mem::transmute(method(b8, B_LOCK)) };
        let ul: UnlockFn = unsafe { core::mem::transmute(method(b8, B_UNLOCK)) };
        let (mut p1, mut n1, mut p2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if lk(b8, 0, BUS_BYTES, &mut p1, &mut n1, &mut p2, &mut n2, 0) >= 0 && !p1.is_null() {
            unsafe { core::ptr::write_bytes(p1, 0, n1 as usize) };
            ul(b8, p1, n1, p2, n2);
        }
        b.buf = b8;
        b.fx = fx;
        b.failed = false;
        b.set_decay = -1.0;
        bus_settings(b);
        true
    }

    static BUS_NEW: Bus = Bus { ds: 0, buf: 0, fx: 0, failed: false, playing: false, wpos: 0, rows: [(0, 0, 0); ROWS],
                                row_tried: [false; ROWS], pcm_used: 0, phase: [0.0; VOICES], gain: [0.0; VOICES],
                                room: None, decay: 1.0, wet_db: -100.0, refl: 0.01, rev: 0.02, mfp: 10.0,
                                set_decay: -1.0, set_t: -1.0, env_t: -1.0, mixed: 0, fed: 0, sets: 0 };

    /// the reverb's I3DL2 settings now (the fixed ones the player approved + this room's decay and delays)
    fn bus_settings(b: &mut Bus) {
        use crate::reverb::*;
        let mut p = [0u32; 12];
        p[0] = BUS_ROOM_MB as u32;
        p[1] = BUS_ROOM_HF_MB as u32;
        p[2] = 0f32.to_bits();
        p[3] = b.decay.clamp(DECAY_MIN, 20.0).to_bits();
        p[4] = BUS_HF_RATIO.to_bits();
        p[5] = BUS_REFL_MB as u32;
        p[6] = b.refl.clamp(0.0, 0.3).to_bits();
        p[7] = BUS_REVERB_MB as u32;
        p[8] = b.rev.clamp(0.0, 0.1).to_bits();
        p[9] = 100f32.to_bits();
        p[10] = 100f32.to_bits();
        p[11] = 5000f32.to_bits();
        let set: extern "system" fn(u32, *const u32) -> i32 = unsafe { core::mem::transmute(method(b.fx, FX_SET_ALL)) };
        if set(b.fx, p.as_ptr()) >= 0 {
            b.set_decay = b.decay;
            b.sets = b.sets.wrapping_add(1);
        }
    }

    /// engine row `row`'s samples into PCM (once), from one of its playing voices `src` (mono 16-bit)
    #[allow(static_mut_refs)]
    fn row_pcm(b: &mut Bus, row: usize, src: u32) -> Option<(usize, usize, u32)> {
        if row >= ROWS {
            return None;
        }
        let (off, n, rate) = b.rows[row];
        if n > 0 {
            return Some((off as usize, n as usize, rate));
        }
        if b.row_tried[row] {
            return None;
        }
        b.row_tried[row] = true;
        let mut wfx = [0u8; 20];
        let mut got = 0u32;
        let getf: extern "system" fn(u32, *mut u8, u32, *mut u32) -> i32 =
            unsafe { core::mem::transmute(method(src, B_GET_FORMAT)) };
        if getf(src, wfx.as_mut_ptr(), 18, &mut got) < 0 {
            return None;
        }
        let rd16 = |o: usize| u16::from_le_bytes([wfx[o], wfx[o + 1]]);
        let rate = u32::from_le_bytes([wfx[4], wfx[5], wfx[6], wfx[7]]);
        if rd16(0) != 1 || rd16(2) != 1 || rd16(14) != 16 || !(8000..=48000).contains(&rate) {
            return None;
        }
        let mut caps = [0u32; 5];
        caps[0] = 20;
        if call_out(src, B_GET_CAPS, caps.as_mut_ptr()) < 0 || caps[2] < 64 {
            return None;
        }
        let want = (caps[2] / 2) as usize;
        if b.pcm_used + want > PCM_CAP {
            return None;
        }
        let lk: LockFn = unsafe { core::mem::transmute(method(src, B_LOCK)) };
        let ul: UnlockFn = unsafe { core::mem::transmute(method(src, B_UNLOCK)) };
        let (mut a1, mut n1, mut a2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if lk(src, 0, caps[2] & !1, &mut a1, &mut n1, &mut a2, &mut n2, 0) < 0 || a1.is_null() {
            return None;
        }
        let n = ((n1 / 2) as usize).min(want);
        let at = b.pcm_used;
        unsafe {
            let dst = core::ptr::addr_of_mut!(PCM) as *mut i16;
            core::ptr::copy_nonoverlapping(a1 as *const i16, dst.add(at), n);
        }
        ul(src, a1, n1, a2, n2);
        b.pcm_used += n;
        b.rows[row] = (at as u32, n as u32, rate);
        Some((at, n, rate))
    }

    /// the voice loop's engine voices -> the bus, once a frame. `room` = a fresh estimate from the worker (or None)
    #[allow(static_mut_refs)]
    fn bus_frame(ds: u32, now: f64, dt: f32, l: V3, room: Option<crate::reverb::Room>, voices: &[Voice]) {
        use crate::reverb::*;
        let n_in = unsafe { core::mem::replace(&mut BUS_N, 0) };
        if !bus_make(ds) {
            return;
        }
        let b = bus();
        // the room: a fresh estimate, unless the ears were inside a mesh (a camera through a wall: keep the last)
        if let Some(r) = room {
            if !r.inside() {
                b.room = Some(r);
            }
        }
        let (want_decay, want_wet, want_refl, want_rev, mfp) = match b.room {
            Some(r) => {
                let t = tune(&r);
                (t.decay, t.wet_db, t.refl_delay, t.rev_delay, r.mfp)
            }
            None => (1.0, -100.0, 0.01, 0.02, 10.0),
        };
        let kd = 1.0 - exp_neg(dt / TAU_DECAY);
        let kw = 1.0 - exp_neg(dt / TAU_WET);
        b.decay += (want_decay - b.decay) * kd;
        // the level eases in dB, floored at -60 (= off: no feed at all)
        b.wet_db = b.wet_db.max(-60.0) + (want_wet.max(-60.0) - b.wet_db.max(-60.0)) * kw;
        b.refl += (want_refl - b.refl) * kd;
        b.rev += (want_rev - b.rev) * kd;
        b.mfp += (mfp - b.mfp) * kd;
        if now - b.set_t >= SET_EVERY && (b.set_decay < 0.0 || fabs(b.decay - b.set_decay) > SET_STEP * b.set_decay) {
            bus_settings(b);
            b.set_t = now;
        }
        let strength = if ru(S_REV_SET) == 1 { rf(S_REV_K).clamp(0.0, 4.0) } else { 1.0 };
        // where to write: up to LEAD past the play cursor
        let mut play = 0u32;
        let mut write = 0u32;
        let getpos: extern "system" fn(u32, *mut u32, *mut u32) -> i32 =
            unsafe { core::mem::transmute(method(b.buf, B_GET_POS)) };
        if !b.playing {
            call_u(b.buf, B_SET_CURSOR, 0);
            b.wpos = 0;
            let p: extern "system" fn(u32, u32, u32, u32) -> i32 = unsafe { core::mem::transmute(method(b.buf, B_PLAY)) };
            if p(b.buf, 0, 0, 1) < 0 {
                return;
            }
            b.playing = true;
        }
        if getpos(b.buf, &mut play, &mut write) < 0 {
            return;
        }
        let ring = BUS_BYTES;
        let ahead = (b.wpos + ring - play) % ring; // how far our writing is past the play cursor
        if ahead > BUS_LEAD + BUS_GUARD {
            b.wpos = write; // we fell behind (or the first frame): start again at the write cursor
        }
        let target = (play + BUS_LEAD) % ring;
        let bytes = (target + ring - b.wpos) % ring;
        if bytes == 0 || bytes > ring / 2 {
            return;
        }
        let frames = ((bytes / 4) as usize).min(BUS_MAX_FRAMES);
        let acc = unsafe { &mut ACC[..frames] };
        acc.iter_mut().for_each(|a| *a = 0.0);
        let wet_in = if b.wet_db <= -59.0 { 0.0 } else { db_lin(bus_in_db(b.wet_db)) * strength };
        let room_r = b.mfp.clamp(5.0, 40.0);
        let pcm = unsafe { &*core::ptr::addr_of!(PCM) };
        let mut fed = 0u32;
        let mut used = [false; VOICES];
        for k in 0..n_in {
            let x = unsafe { BUS_IN[k] };
            let i = x.idx as usize;
            if i >= VOICES {
                continue;
            }
            let main = voices[i].main;
            let Some((off, n, rate)) = row_pcm(b, x.row as usize, main) else { continue };
            // the reverb hears a sound in the same room at full, one farther off falling 1/d past the room's size; a
            // sound behind a building (another space) at half
            let att = (room_r / x.dist.max(x.min_d).max(0.1)).min(1.0);
            let occ = 1.0 - 0.5 * x.occl.clamp(0.0, 1.0);
            let g1 = db_lin(x.vol_mb / 100.0) * att * occ * wet_in;
            let mut f = Feed { pcm: &pcm[off..off + n], pos: b.phase[i], step: x.freq as f64 / BUS_RATE as f64,
                               g0: b.gain[i], g1, looping: true };
            if g1 > 0.0 || b.gain[i] > 0.0 {
                mix_into(&mut f, acc);
                fed += 1;
            }
            let _ = rate;
            b.phase[i] = f.pos;
            b.gain[i] = g1;
            used[i] = true;
        }
        // a voice gone this frame: its feed is ramped out next time from 0 (no click: it was quiet or the tail rings)
        for (i, u) in used.iter().enumerate() {
            if !u {
                b.gain[i] = 0.0;
            }
        }
        // the crashes and screeches (their decoded copies, read in place: a copy the game never writes)
        for sh in unsafe { (*core::ptr::addr_of_mut!(BSHOT)).iter_mut() } {
            if !sh.live {
                continue;
            }
            let stopping = sh.follow && !(car_alive(sh.car) && ru(sh.car + CAR_SCREECH) == sh.voice);
            if sh.follow && !stopping {
                sh.src = rv3(sh.car + CAR_POS);
            }
            let att = (room_r / len(sub(sh.src, l)).max(sh.min_d).max(0.1)).min(1.0);
            let g1 = if stopping { 0.0 } else { db_lin(sh.vol_mb / 100.0) * att * wet_in };
            let lk: LockFn = unsafe { core::mem::transmute(method(sh.master, B_LOCK)) };
            let ul: UnlockFn = unsafe { core::mem::transmute(method(sh.master, B_UNLOCK)) };
            let (mut a1, mut n1, mut a2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
            if lk(sh.master, 0, sh.n * 2, &mut a1, &mut n1, &mut a2, &mut n2, 0) < 0 || a1.is_null() {
                sh.live = false;
                continue;
            }
            let pcm = unsafe { core::slice::from_raw_parts(a1 as *const i16, ((n1 / 2) as usize).min(sh.n as usize)) };
            let mut f = Feed { pcm, pos: sh.pos, step: sh.step, g0: sh.gain, g1, looping: sh.follow && !stopping };
            let more = mix_into(&mut f, acc);
            ul(sh.master, a1, n1, a2, n2);
            sh.pos = f.pos;
            sh.gain = g1;
            fed += 1;
            if !more || stopping {
                sh.live = false;
            }
        }
        let out = unsafe { &mut OUT[..2 * frames] };
        to_stereo(acc, out);
        // write the mix, then silence after it (a stall plays silence and the room rings out)
        let lk: LockFn = unsafe { core::mem::transmute(method(b.buf, B_LOCK)) };
        let ul: UnlockFn = unsafe { core::mem::transmute(method(b.buf, B_UNLOCK)) };
        let span = (frames as u32 * 4 + BUS_GUARD).min(ring - 4);
        let (mut p1, mut n1, mut p2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if lk(b.buf, b.wpos, span, &mut p1, &mut n1, &mut p2, &mut n2, 0) < 0 || p1.is_null() {
            return;
        }
        let src = out.as_ptr() as *const u8;
        let mix_bytes = frames * 4;
        unsafe {
            // part 1 then part 2 (the ring wraps), the mix first, zeros after
            let mut done = 0usize;
            for (p, nb) in [(p1, n1 as usize), (p2, n2 as usize)] {
                if p.is_null() || nb == 0 {
                    continue;
                }
                let take = mix_bytes.saturating_sub(done).min(nb);
                if take > 0 {
                    core::ptr::copy_nonoverlapping(src.add(done), p, take);
                }
                if nb > take {
                    core::ptr::write_bytes(p.add(take), 0, nb - take);
                }
                done += nb;
            }
        }
        ul(b.buf, p1, n1, p2, n2);
        b.wpos = (b.wpos + mix_bytes as u32) % ring;
        b.mixed = b.mixed.wrapping_add(frames as u32);
        b.fed = fed;
    }

    /// the game paused its sounds: the bus too (its next frame starts the stream again); the one-shots in it end
    #[allow(static_mut_refs)]
    fn bus_stop() {
        let b = bus();
        if b.playing && b.buf != 0 {
            call1(b.buf, B_STOP);
        }
        b.playing = false;
        for sh in unsafe { BSHOT.iter_mut() } {
            sh.live = false;
        }
    }

    /// door after the game's engine-sound update (0x0046e709), once a frame while the sound runs
    pub fn frame(mgr: u32) {
        if ru(SETTINGS) != SETTINGS_MAGIC || ru(S_ECHO_ON) != 1 || ru(SOUND_ON) == 0 || !ok(mgr) {
            pause();
            return;
        }
        let dsdev = ru(mgr);
        let cam = ru(CAMERA);
        if !ok(dsdev) || !ok(cam) {
            pause();
            return;
        }
        let s = e();
        if dsdev != s.ds {
            reset(s, dsdev);
        }
        let l = rv3(cam + CAM_EYE);
        let dt = rf(FRAME_DT).clamp(0.0, 0.25);
        s.now += dt as f64;
        s.last_ms = now_ms();
        s.frame = s.frame.wrapping_add(1);
        let strength = rf(S_ECHO_K).clamp(0.0, STRENGTH_MAX);
        let every = ((1.0 / (PASS_HZ * dt.max(1e-3))) as u32).clamp(1, 32);
        // the workers: started on the first frame; last frame's answers taken (each kept for its voice slot AND car)
        if unsafe { W_STATE } == 0 {
            unsafe { W_STATE = if worker_start() { 1 } else { 2 } };
        }
        let mut threaded = unsafe { W_STATE } == 1;
        s.answers = [None; VOICES];
        let mut env_room: Option<crate::reverb::Room> = None;
        if threaded {
            for wi in 0..unsafe { W_COUNT } {
                if let Some((n, env)) = unsafe { mail_take_env(mail(wi), &mut s.got) } {
                    unsafe { W_POSTED_AT[wi] = -1.0 };
                    if env.is_some() {
                        env_room = env;
                    }
                    for k in 0..n {
                        let it = s.got[k];
                        if (it.idx as usize) < VOICES {
                            s.answers[it.idx as usize] = Some((it.car, it.geo));
                        }
                    }
                } else if unsafe { W_POSTED_AT[wi] } >= 0.0 && s.now - unsafe { W_POSTED_AT[wi] } > WORKER_DEAD_S {
                    // a worker stopped answering: the game's thread does the passes again (for good). It may still be
                    // stuck inside a job, reading the walls: those are never written again (boxes, as before Stage 1)
                    unsafe {
                        W_STATE = 2;
                        W_DIED = true;
                        TRI = 2;
                    }
                    threaded = false;
                }
            }
        }
        // the walls round the listener again (every GEO_EVERY s or GEO_MOVE m) - the real meshes only while no worker
        // is inside a job (else next frame)
        let due_geo = s.geo_t < 0.0 || s.now - s.geo_t > GEO_EVERY || len(sub(l, s.geo_l)) > GEO_MOVE;
        let use_tri = unsafe { TRI } != 2 && !unsafe { W_DIED };
        if due_geo && (!use_tri || all_idle()) {
            s.nbox = gather(l, &mut s.boxes, if use_tri { Some(walls()) } else { None });
            if use_tri {
                unsafe { TRI = 1 };
            }
            unsafe { REFRESHES = REFRESHES.wrapping_add(1) };
            s.nwall = terrain_walls(l, &height, &mut s.walls);
            s.geo_t = s.now;
            s.geo_l = l;
        }
        let tri_now = unsafe { TRI } == 1 && !unsafe { W_DIED };
        live_update(s.nbox);
        // Stage 2: the room round the ears is due again (the worker casts its rays; without one, here, half as often)
        let env_due = tri_now && (bus().env_t < 0.0 || s.now - bus().env_t >= ENV_EVERY);
        if env_due && !threaded && s.now - bus().env_t >= 2.0 * ENV_EVERY {
            env_room = Some(crate::reverb::estimate(walls(), l, height(l[0], l[2])));
            bus().env_t = s.now;
        }
        let mut njob = 0usize;
        let Echoes { ds, masters, master_failed, bright, bright_failed, v: voices, boxes, nbox, walls, nwall, now, frame,
                     any_playing, due, answers, jobs, .. } = s;
        let hfn: &dyn Fn(f32, f32) -> f32 = &height;
        let wref: &crate::walls::Walls = self::walls();
        let scene = Scene { boxes: &boxes[..(*nbox).min(MAX_BOXES)], walls: &walls[..(*nwall).min(TERRAIN_RAYS)],
                            height: hfn, tri: if tri_now { Some(wref) } else { None } };
        let mut any = false;
        for (idx, v) in voices.iter_mut().enumerate() {
            let ent = mgr + TABLE + 8 * idx as u32;
            let (voice, car) = (ru(ent), ru(ent + 4));
            if !ok(voice) || ru(voice + V_MAGIC) != DSLP {
                stop(v);
                continue;
            }
            let main = ru(voice + V_BUF);
            if !ok(main) {
                stop(v);
                continue;
            }
            if v.voice != 0 && (v.voice != voice || v.main != main) {
                // not the same voice any more (a new buffer): start over
                stop(v);
                *v = Voice::NEW;
            }
            v.voice = voice;
            v.main = main;
            let mut status = 0u32;
            if !ok(car) || call_out(main, B_GET_STATUS, &mut status) < 0 || status & 1 == 0 {
                stop(v);
                v.car = 0;
                continue;
            }
            if car != v.car {
                v.st.reset();
                v.car = car;
                v.set_vol = i32::MIN;
            }
            let row = (idx / PER_ROW).min(ROWS - 1);
            let dull = master(*ds, main, DULL_HZ, &mut masters[row], &mut master_failed[row]);
            let clear = master(*ds, main, BRIGHT_HZ, &mut bright[row], &mut bright_failed[row]);
            if !make(v, *ds, dull, clear) {
                continue;
            }
            let mut freq = 0u32;
            let mut vol = 0i32;
            call_out(main, B_GET_FREQ, &mut freq);
            call_out(main, B_GET_VOLUME, &mut vol as *mut i32 as *mut u32);
            if vol != v.set_vol {
                v.game_vol = vol; // the game set it this frame
            }
            let smp = Sample { t: *now, freq: freq as f32, vol: v.game_vol as f32, pos: rv3(car + CAR_POS), vel: rv3(car + CAR_VEL) };
            let pass = frame.wrapping_add(idx as u32) % every == 0 || !v.playing;
            // its geometry: here when there is no worker, or on its first frame (its echoes start at once); else the
            // worker's answer to last frame's job (for this voice AND this car), and a new job when it is due
            let geo = if pass && (!threaded || !v.playing) {
                due[idx] = false;
                Some(scene.geo(smp.pos, l))
            } else {
                if (pass || due[idx]) && njob < MAIL_ITEMS {
                    jobs[njob] = MailItem { idx: idx as u16, car, s: smp.pos, geo: Geo::NONE };
                    njob += 1;
                }
                match answers[idx] {
                    Some((c, g)) if c == car => Some(g),
                    _ => None,
                }
            };
            let out = voice_frame_geo(&mut v.st, smp, dt, l, geo, strength);
            // the bright voice: quieter while a building is in the way (only then touched)
            if out.main_mb < -1.0 {
                let to = (v.game_vol as f32 + out.main_mb).clamp(VOL_MIN, 0.0) as i32;
                call_i(main, B_SET_VOLUME, to);
                v.set_vol = to;
            } else {
                if v.set_vol != i32::MIN {
                    call_i(main, B_SET_VOLUME, v.game_vol);
                }
                v.set_vol = i32::MIN;
            }
            let min_d = rf(voice + V_MIN).clamp(0.5, 50.0);
            for k in 0..3 {
                let p = if k == 0 { &out.twin } else { &out.echo[k - 1] };
                apply(v.b[k], v.b3[k], p, min_d, &mut v.min_set[k]);
            }
            v.out = out;
            // Stage 2: this engine into the reverb bus (its pitch, the game's volume, how far, how muffled)
            bus_feed(BusIn { idx: idx as u16, row: row as u8, freq: freq as f32, vol_mb: v.game_vol as f32,
                             dist: len(sub(smp.pos, l)), occl: v.st.occl, min_d });
            if !v.playing {
                // each starts somewhere else in the loop (not in step with the bright voice)
                let mut caps = [0u32; 5];
                caps[0] = 20;
                call_out(v.b[0], B_GET_CAPS, caps.as_mut_ptr());
                let size = caps[2].max(2);
                for (k, b) in v.b.iter().enumerate() {
                    let at = ((size / 7) * (2 * k as u32 + 1 + idx as u32 % 3)) % size & !1;
                    call_u(*b, B_SET_CURSOR, at);
                    let play: extern "system" fn(u32, u32, u32, u32) -> i32 =
                        unsafe { core::mem::transmute(method(*b, B_PLAY)) };
                    play(*b, 0, 0, 1);
                }
                v.playing = true;
            }
            any = true;
        }
        // this frame's due passes to the workers, split in halves (a busy box: its half stays due, goes next frame);
        // worker 0 also gets the room when it is due (Stage 2) - alone in its job if no voice is due this frame
        if threaded && (njob > 0 || env_due) {
            let nw = unsafe { W_COUNT }.clamp(1, NW);
            let per = njob.div_ceil(nw).max(1);
            for wi in 0..nw {
                let (lo, hi) = ((wi * per).min(njob), ((wi + 1) * per).min(njob));
                let env = if wi == 0 && env_due { Some(l) } else { None };
                if lo >= hi && env.is_none() {
                    continue;
                }
                let posted = unsafe {
                    mail_post_env(mail(wi), l, &jobs[lo..hi], &boxes[..(*nbox).min(MAX_BOXES)],
                                  &walls[..(*nwall).min(TERRAIN_RAYS)], tri_now, env)
                };
                for it in jobs[lo..hi].iter() {
                    due[it.idx as usize] = !posted;
                }
                if posted {
                    if env.is_some() {
                        bus().env_t = *now;
                    }
                    unsafe { W_POSTED_AT[wi] = *now };
                    worker_wake(wi);
                }
            }
        }
        bus_frame(*ds, *now, dt, l, env_room, &voices[..]);
        oneshots(mgr, *ds, *now, l, &scene, strength);
        *any_playing = any || one().shots.iter().any(|x| x.state != 0);
    }

    // ---- one-shot sounds: crashes, tyre screech

    #[derive(Clone, Copy)]
    struct ShotSlot {
        /// 0 free, 1 waiting for its time, 2 playing
        state: u8,
        master: u32,
        buf: u32,
        b3: u32,
        at: f64,
        freq: u32,
        vol: f32,
        pos: V3,
        min_d: f32,
        /// a screech: its car, the game's voice it copies, its delay, when it stops (0 = still following)
        follow: bool,
        car: u32,
        voice: u32,
        delay: f32,
        stop_at: f64,
    }

    impl ShotSlot {
        const FREE: ShotSlot = ShotSlot { state: 0, master: 0, buf: 0, b3: 0, at: 0.0, freq: 0, vol: 0.0, pos: [0.0; 3],
                                          min_d: 5.0, follow: false, car: 0, voice: 0, delay: 0.0, stop_at: 0.0 };
    }

    struct OneShots {
        imp: [u32; IMP_N],
        imp_failed: [bool; IMP_N],
        whs: [u32; WHS_N],
        whs_failed: [bool; WHS_N],
        imp_next: u32,
        whs_next: u32,
        shots: [ShotSlot; SHOTS],
        acm: [usize; 6],
        acm_tried: bool,
        played: u32,
        /// the last echo started (tools)
        last: ShotSlot,
    }

    static mut O: OneShots = OneShots { imp: [0; IMP_N], imp_failed: [false; IMP_N], whs: [0; WHS_N],
                                        whs_failed: [false; WHS_N], imp_next: u32::MAX, whs_next: u32::MAX,
                                        shots: [ShotSlot::FREE; SHOTS], acm: [0; 6], acm_tried: false, played: 0,
                                        last: ShotSlot::FREE };

    #[allow(static_mut_refs)]
    fn one() -> &'static mut OneShots {
        unsafe { &mut *core::ptr::addr_of_mut!(O) }
    }

    /// msacm32's stream functions, found once through the game's own LoadLibraryA / GetProcAddress
    fn acm() -> Option<[usize; 6]> {
        let o = one();
        if !o.acm_tried {
            o.acm_tried = true;
            let (ll, gpa) = (ru(IAT_LOADLIBRARYA), ru(IAT_GETPROCADDRESS));
            if ok(ll) && ok(gpa) {
                let load: extern "system" fn(*const u8) -> u32 = unsafe { core::mem::transmute(ll as usize) };
                let get: extern "system" fn(u32, *const u8) -> usize = unsafe { core::mem::transmute(gpa as usize) };
                let h = load(b"msacm32.dll\0".as_ptr());
                if h != 0 {
                    let names: [&[u8]; 6] = [b"acmStreamOpen\0", b"acmStreamSize\0", b"acmStreamPrepareHeader\0",
                                             b"acmStreamConvert\0", b"acmStreamUnprepareHeader\0", b"acmStreamClose\0"];
                    for (k, n) in names.iter().enumerate() {
                        o.acm[k] = get(h, n.as_ptr());
                    }
                }
            }
        }
        if o.acm.iter().all(|&f| f != 0) { Some(o.acm) } else { None }
    }

    /// the chunk `id` of a RIFF WAVE in memory: (data, length)
    fn chunk(wav: u32, size: u32, id: &[u8; 4]) -> Option<(u32, u32)> {
        if size < 12 || ru(wav) != u32::from_le_bytes(*b"RIFF") || ru(wav + 8) != u32::from_le_bytes(*b"WAVE") {
            return None;
        }
        let want = u32::from_le_bytes(*id);
        let mut at = 12u32;
        while at + 8 <= size {
            let (cid, len) = (ru(wav + at), ru(wav + at + 4));
            if cid == want {
                return Some((wav + at + 8, len.min(size - at - 8)));
            }
            at = at.saturating_add(8).saturating_add((len + 1) & !1);
        }
        None
    }

    /// a bright copy of a one-shot voice's own sound (its file in memory: PCM copied, MP3 decoded by Windows' ACM
    /// codec - the same one DirectMusic uses), mono 16-bit, as a DirectSound 3D buffer (0 = cannot)
    fn oneshot_master(ds: u32, voice: u32, slot: &mut u32, failed: &mut bool) -> u32 {
        if *slot != 0 || *failed {
            return *slot;
        }
        *failed = true;
        let wav = ru(voice + V_WAV);
        if !ok(wav) || !ok(ru(wav)) {
            return 0;
        }
        let (bytes, size) = (ru(wav), ru(wav + 4));
        let (Some((fmt, flen)), Some((data, dlen))) = (chunk(bytes, size, b"fmt "), chunk(bytes, size, b"data")) else {
            return 0;
        };
        if flen < 16 || dlen < 16 {
            return 0;
        }
        let tag = ru(fmt) & 0xffff;
        let channels = ru(fmt) >> 16;
        let rate = ru(fmt + 4);
        let bits = ru(fmt + 12) >> 16;
        if channels != 1 || !(8000..=48000).contains(&rate) {
            return 0;
        }
        let pcm = [1u16, 1, (rate & 0xffff) as u16, (rate >> 16) as u16, ((rate * 2) & 0xffff) as u16,
                   ((rate * 2) >> 16) as u16, 2, 16, 0];
        // how many bytes of PCM: as is, or what the decoder says
        let acmf = if tag == 1 && bits == 16 { None } else if tag == 85 { acm() } else { return 0 };
        let mut has = 0u32;
        let mut out_len = dlen;
        if let Some(f) = acmf {
            let open: extern "system" fn(*mut u32, u32, u32, *const u16, u32, u32, u32, u32) -> u32 =
                unsafe { core::mem::transmute(f[0]) };
            let sz: extern "system" fn(u32, u32, *mut u32, u32) -> u32 = unsafe { core::mem::transmute(f[1]) };
            if open(&mut has, 0, fmt, pcm.as_ptr(), 0, 0, 0, 4) != 0 || has == 0 {
                return 0;
            }
            if sz(has, dlen, &mut out_len, 0) != 0 {
                let close: extern "system" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(f[5]) };
                close(has, 0);
                return 0;
            }
        }
        let out_len = out_len.clamp(64, 4 << 20) & !1;
        #[repr(C)]
        struct Desc {
            size: u32,
            flags: u32,
            bytes: u32,
            res: u32,
            fmt: *const u16,
            alg: [u32; 4],
        }
        let desc = Desc { size: 36, flags: 0x0003_80B0, bytes: out_len, res: 0, fmt: pcm.as_ptr(), alg: [0; 4] };
        let create: extern "system" fn(u32, *const Desc, *mut u32, u32) -> i32 =
            unsafe { core::mem::transmute(method(ds, DS_CREATE)) };
        let mut dst = 0u32;
        let close_acm = |has: u32| {
            if let Some(f) = acmf {
                let close: extern "system" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(f[5]) };
                close(has, 0);
            }
        };
        if create(ds, &desc, &mut dst, 0) < 0 || dst == 0 {
            close_acm(has);
            return 0;
        }
        type Lock = extern "system" fn(u32, u32, u32, *mut *mut u8, *mut u32, *mut *mut u8, *mut u32, u32) -> i32;
        type Unlock = extern "system" fn(u32, *mut u8, u32, *mut u8, u32) -> i32;
        let (lk, ul): (Lock, Unlock) =
            unsafe { (core::mem::transmute(method(dst, B_LOCK)), core::mem::transmute(method(dst, B_UNLOCK))) };
        let (mut b1, mut m1, mut b2, mut m2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if lk(dst, 0, out_len, &mut b1, &mut m1, &mut b2, &mut m2, 0) < 0 || b1.is_null() {
            close_acm(has);
            release(dst);
            return 0;
        }
        let out = unsafe { core::slice::from_raw_parts_mut(b1 as *mut i16, (m1 / 2) as usize) };
        for x in out.iter_mut() {
            *x = 0;
        }
        let mut good = true;
        let mut used = m1;
        if let Some(f) = acmf {
            // ACMSTREAMHEADER (84 bytes): cbStruct, status, user, src, src len, src used, src user, dst, dst len,
            // dst used, dst user, 10 reserved
            let mut hdr = [0u32; 21];
            hdr[0] = 84;
            hdr[3] = data;
            hdr[4] = dlen;
            hdr[7] = b1 as u32;
            hdr[8] = m1;
            let prep: extern "system" fn(u32, *mut u32, u32) -> u32 = unsafe { core::mem::transmute(f[2]) };
            let conv: extern "system" fn(u32, *mut u32, u32) -> u32 = unsafe { core::mem::transmute(f[3]) };
            let unprep: extern "system" fn(u32, *mut u32, u32) -> u32 = unsafe { core::mem::transmute(f[4]) };
            good = prep(has, hdr.as_mut_ptr(), 0) == 0 && conv(has, hdr.as_mut_ptr(), 0x10 | 0x20) == 0 && hdr[9] >= 64;
            unprep(has, hdr.as_mut_ptr(), 0);
            close_acm(has);
            used = hdr[9].min(m1) & !1;
        } else {
            for (k, x) in out.iter_mut().enumerate() {
                let a = data + 2 * k as u32;
                if a + 2 > data + dlen {
                    break;
                }
                *x = (ru(a & !3) >> (8 * (a & 2))) as u16 as i16;
            }
        }
        lowpass_in_place(&mut out[..(used / 2) as usize], rate, BRIGHT_HZ);
        if !good {
            ul(dst, b1, m1, b2, m2);
            release(dst);
            return 0;
        }
        // the decoder's size is an estimate (Imp01: 0.86 s for a 0.23 s sound): keep only what it made, or every echo
        // would hold its place for the silence after it
        let mut fin = dst;
        if used + 64 < m1 {
            let exact = Desc { size: 36, flags: 0x0003_80B0, bytes: used, res: 0, fmt: pcm.as_ptr(), alg: [0; 4] };
            let mut small = 0u32;
            if create(ds, &exact, &mut small, 0) >= 0 && small != 0 {
                let (lk2, ul2): (Lock, Unlock) =
                    unsafe { (core::mem::transmute(method(small, B_LOCK)), core::mem::transmute(method(small, B_UNLOCK))) };
                let (mut c1, mut n1, mut c2, mut n2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
                if lk2(small, 0, used, &mut c1, &mut n1, &mut c2, &mut n2, 0) >= 0 && !c1.is_null() {
                    let n = (n1.min(used) / 2) as usize;
                    let to = unsafe { core::slice::from_raw_parts_mut(c1 as *mut i16, n) };
                    to.copy_from_slice(&out[..n]);
                    ul2(small, c1, n1, c2, n2);
                    fin = small;
                } else {
                    release(small);
                }
            }
        }
        ul(dst, b1, m1, b2, m2);
        if fin != dst {
            release(dst);
        }
        *slot = fin;
        let dst = fin;
        *failed = false;
        dst
    }

    fn free_shot(x: &mut ShotSlot) {
        if x.buf != 0 {
            call1(x.buf, B_STOP);
            release(x.b3);
            release(x.buf);
        }
        *x = ShotSlot::FREE;
    }

    /// stop every one-shot echo (pause, switched off)
    fn shots_off() {
        for x in one().shots.iter_mut() {
            free_shot(x);
        }
    }

    /// a sound the game just played: queue its echoes
    fn schedule(ds: u32, voice: u32, car: u32, master: u32, now: f64, l: V3, scene: &Scene, strength: f32,
                follow: bool) {
        if master == 0 || !ok(car) {
            return;
        }
        let path = ru(voice + V_BUF);
        if !ok(path) {
            return;
        }
        let _ = ds;
        let mut vol = 0i32;
        let mut hz = 0u32;
        call_out(path, B_GET_VOLUME, &mut vol as *mut i32 as *mut u32);
        call_out(path, B_GET_FREQ, &mut hz);
        let base = ru(voice + V_BASE_HZ).max(1);
        // the pitch factor the game gave it (a crash: 0.75..1.25) on our copy's own rate
        let mut own = [0u8; 20];
        let mut got = 0u32;
        let getf: extern "system" fn(u32, *mut u8, u32, *mut u32) -> i32 =
            unsafe { core::mem::transmute(method(master, B_GET_FORMAT)) };
        getf(master, own.as_mut_ptr(), 18, &mut got);
        let rate = u32::from_le_bytes([own[4], own[5], own[6], own[7]]).max(1);
        let freq = ((rate as f32 * hz as f32 / base as f32 + 0.5) as u32).clamp(100, 200_000);
        let s = rv3(car + CAR_POS);
        let min_d = rf(voice + V_MIN).clamp(0.5, 50.0);
        // Stage 2: the sound itself into the reverb bus (once per play, whatever its echoes)
        bus_shot(master, freq, vol as f32 + DMUSIC_MB, s, min_d, follow, car, voice);
        for sh in shots(scene, s, l, vol as f32 + DMUSIC_MB, strength).iter().flatten() {
            if let Some(x) = one().shots.iter_mut().find(|x| x.state == 0) {
                *x = ShotSlot { state: 1, master, buf: 0, b3: 0, at: now + sh.delay as f64, freq, vol: sh.vol, pos: sh.pos,
                                min_d: (min_d * sh.min_k).clamp(0.05, 500.0), follow, car, voice, delay: sh.delay,
                                stop_at: 0.0 };
            }
        }
    }

    /// every frame: notice the crashes / screeches the game played since, start the echoes whose time came, let go of
    /// the finished ones
    fn oneshots(mgr: u32, ds: u32, now: f64, l: V3, scene: &Scene, strength: f32) {
        for (table, n, next) in [(IMP_TABLE, IMP_N, IMP_NEXT), (WHS_TABLE, WHS_N, WHS_NEXT)] {
            let cur = ru(mgr + next);
            if cur as usize >= n {
                continue;
            }
            let last = if table == IMP_TABLE { one().imp_next } else { one().whs_next };
            if last != u32::MAX && last != cur {
                // the voices from `last` up to before `cur` were played (each play moves the turn on by one)
                let mut j = last as usize;
                for _ in 0..n {
                    if j == cur as usize {
                        break;
                    }
                    let voice = ru(mgr + table + 8 * j as u32);
                    let car = ru(mgr + table + 4 + 8 * j as u32);
                    if ok(voice) {
                        let o = one();
                        let m = if table == IMP_TABLE {
                            oneshot_master(ds, voice, &mut o.imp[j], &mut o.imp_failed[j])
                        } else {
                            oneshot_master(ds, voice, &mut o.whs[j], &mut o.whs_failed[j])
                        };
                        schedule(ds, voice, car, m, now, l, scene, strength, table == WHS_TABLE);
                        one().played = one().played.wrapping_add(1);
                    }
                    j = (j + 1) % n;
                }
            }
            if table == IMP_TABLE {
                one().imp_next = cur;
            } else {
                one().whs_next = cur;
            }
        }
        let dup: extern "system" fn(u32, u32, *mut u32) -> i32 = unsafe { core::mem::transmute(method(ds, DS_DUPLICATE)) };
        for x in one().shots.iter_mut() {
            if x.state != 0 && x.follow {
                // the game still plays this car's screech while [car+0x7ff4] holds that voice (0x00439bce)
                // (only while the car still exists: a despawned / quit-freed car = its screech is over)
                let same = car_alive(x.car) && ru(x.car + CAR_SCREECH) == x.voice;
                let (stop_at, stop) = screech_follow(x.stop_at, same, now, x.delay);
                x.stop_at = stop_at;
                if stop {
                    free_shot(x);
                    continue;
                }
            }
            match x.state {
                1 if now >= x.at => {
                    let mut b = 0u32;
                    if dup(ds, x.master, &mut b) < 0 || b == 0 {
                        *x = ShotSlot::FREE;
                        continue;
                    }
                    let qi: extern "system" fn(u32, *const u32, *mut u32) -> i32 =
                        unsafe { core::mem::transmute(method(b, B_QI)) };
                    let mut b3 = 0u32;
                    if qi(b, IID_DS3DBUFFER.as_ptr(), &mut b3) < 0 || b3 == 0 {
                        release(b);
                        *x = ShotSlot::FREE;
                        continue;
                    }
                    x.buf = b;
                    x.b3 = b3;
                    call_f(b3, D3_SET_MIN, x.min_d, IMMEDIATE);
                    call_f(b3, D3_SET_MAX, ECHO_MAX_DIST, IMMEDIATE);
                    call_v3(b3, D3_SET_POS, x.pos, IMMEDIATE);
                    call_v3(b3, D3_SET_VEL, [0.0; 3], IMMEDIATE);
                    call_u(b, B_SET_FREQ, x.freq);
                    call_i(b, B_SET_VOLUME, x.vol as i32);
                    call_u(b, B_SET_CURSOR, 0);
                    let play: extern "system" fn(u32, u32, u32, u32) -> i32 =
                        unsafe { core::mem::transmute(method(b, B_PLAY)) };
                    play(b, 0, 0, 0);
                    x.state = 2;
                    let started = *x;
                    one().last = started;
                }
                2 => {
                    let mut st = 0u32;
                    if call_out(x.buf, B_GET_STATUS, &mut st) < 0 || st & 1 == 0 {
                        free_shot(x);
                    }
                }
                _ => {}
            }
        }
    }

    /// tools: a decoded copy's size in bytes / its loudest sample (0 = none)
    fn master_bytes(b: u32) -> f32 {
        if b == 0 {
            return 0.0;
        }
        let mut caps = [0u32; 5];
        caps[0] = 20;
        call_out(b, B_GET_CAPS, caps.as_mut_ptr());
        caps[2] as f32
    }
    fn master_peak(b: u32) -> f32 {
        let n = master_bytes(b) as u32;
        if n < 2 {
            return 0.0;
        }
        type Lock = extern "system" fn(u32, u32, u32, *mut *mut u8, *mut u32, *mut *mut u8, *mut u32, u32) -> i32;
        type Unlock = extern "system" fn(u32, *mut u8, u32, *mut u8, u32) -> i32;
        let (lk, ul): (Lock, Unlock) =
            unsafe { (core::mem::transmute(method(b, B_LOCK)), core::mem::transmute(method(b, B_UNLOCK))) };
        let (mut b1, mut m1, mut b2, mut m2) = (core::ptr::null_mut(), 0u32, core::ptr::null_mut(), 0u32);
        if lk(b, 0, n, &mut b1, &mut m1, &mut b2, &mut m2, 0) < 0 || b1.is_null() {
            return -1.0;
        }
        let s = unsafe { core::slice::from_raw_parts(b1 as *const i16, (m1 / 2) as usize) };
        let peak = s.iter().map(|&x| (x as i32).abs()).max().unwrap_or(0);
        ul(b, b1, m1, b2, m2);
        peak as f32
    }

    /// tools (a remote thread in a live test): every engine voice's debug() into out[80 x DEBUG_N]; returns how many
    /// play echo voices
    pub fn probe(out: *mut f32) -> u32 {
        if out.is_null() {
            return 0;
        }
        for i in 0..VOICES {
            debug(i as u32, unsafe { out.add(i * DEBUG_N) });
        }
        // then: one-shot sounds noticed, echoes waiting, playing, crash copies made, screech copies made
        let o = one();
        let tail = [o.played as f32, o.shots.iter().filter(|x| x.state == 1).count() as f32,
                    o.shots.iter().filter(|x| x.state == 2).count() as f32,
                    o.imp.iter().filter(|&&b| b != 0).count() as f32, o.whs.iter().filter(|&&b| b != 0).count() as f32,
                    master_bytes(o.imp[0]), master_peak(o.imp[0]), o.last.freq as f32, o.last.vol, o.last.pos[0],
                    o.last.pos[1], o.last.pos[2], o.last.min_d];
        for (k, x) in tail.iter().enumerate() {
            unsafe { *out.add(VOICES * DEBUG_N + k) = *x };
        }
        e().v.iter().filter(|v| v.playing).count() as u32
    }

    /// tools: entry `idx` of the engine table: [playing, occl, twin vol, echo 1 vol, freq, x, y, z, delay, gain,
    /// echo 2 vol, freq, x, y, z, delay, gain, main_mb, game vol, boxes, hill faces, frames] (22 floats), then what
    /// DirectSound itself holds: [status twin, echo 1, echo 2, echo 1 frequency, echo 1 volume, twin volume, the
    /// bright voice's volume, echo 1's 3D min distance] (30 floats in all)
    pub fn debug(idx: u32, out: *mut f32) {
        let s = e();
        let Some(v) = s.v.get(idx as usize) else { return };
        let o = &v.out;
        let read = |b: u32, slot: u32| -> f32 {
            if b == 0 {
                return -1.0;
            }
            let mut x = 0u32;
            call_out(b, slot, &mut x);
            if slot == B_GET_VOLUME { x as i32 as f32 } else { x as f32 }
        };
        let vals = [
            v.playing as u32 as f32, v.st.occl, o.twin.vol,
            o.echo[0].vol, o.echo[0].freq, o.echo[0].pos[0], o.echo[0].pos[1], o.echo[0].pos[2], o.echo[0].delay, v.st.slots[0].gain,
            o.echo[1].vol, o.echo[1].freq, o.echo[1].pos[0], o.echo[1].pos[1], o.echo[1].pos[2], o.echo[1].delay, v.st.slots[1].gain,
            o.main_mb, v.game_vol as f32, s.nbox as f32, s.nwall as f32, s.frame as f32,
            read(v.b[0], B_GET_STATUS), read(v.b[1], B_GET_STATUS), read(v.b[2], B_GET_STATUS),
            read(v.b[1], B_GET_FREQ), read(v.b[1], B_GET_VOLUME), read(v.b[0], B_GET_VOLUME), read(v.main, B_GET_VOLUME),
            v.min_set[1],
        ];
        if !out.is_null() {
            for (k, x) in vals.iter().enumerate() {
                unsafe { *out.add(k) = *x };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_x: f32, _z: f32) -> f32 {
        0.0
    }
    fn near(a: f32, b: f32, e: f32) -> bool {
        fabs(a - b) <= e
    }
    /// an upright building: centre, half sizes (x, y, z), no turn
    fn house(c: V3, h: [f32; 3], id: u32) -> Obb {
        Obb { c, ax: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], h, id }
    }

    #[test]
    fn the_maths_helpers() {
        for x in [0.001f32, 0.37, 1.0, 2.5, 1000.0] {
            assert!(near(ln(x), x.ln(), 1e-4), "ln {x}: {} vs {}", ln(x), x.ln());
        }
        assert_eq!(mb(1.0), 0.0);
        assert!(near(mb(0.5), -602.06, 0.5), "{}", mb(0.5));
        assert_eq!(mb(0.0), VOL_MIN);
        assert!(near(db_gain(-600.0), 0.501, 0.002), "{}", db_gain(-600.0));
        assert!(near(exp_neg(1.0), (-1.0f32).exp(), 2e-3));
    }

    /// a wall 10 m to the side of a straight line car -> listener: the textbook image source
    #[test]
    fn a_wall_beside_the_road_echoes_like_a_mirror() {
        let wall = house([5.0, 5.0, 15.0], [50.0, 5.0, 5.0], 1); // its near face is the plane z = 10
        let (s, l) = ([0.0, 1.0, 0.0], [10.0, 1.0, 0.0]);
        let pl = wall.wall(3, 1); // -z face
        assert_eq!(pl.n, [0.0, 0.0, -1.0]);
        let (r, path) = reflection(s, l, &pl, &flat).expect("a real reflection");
        assert!(near(r[0], 5.0, 1e-4) && near(r[2], 10.0, 1e-4), "{r:?}");
        assert!(near(path, (100.0f32 + 400.0).sqrt(), 1e-3), "{path}");
        assert_eq!(image(s, &pl), [0.0, 1.0, 20.0]);
        // the far face (z = 20) and the side faces do not reflect towards a listener in front of the near one
        for face in [0, 1, 2] {
            assert!(reflection(s, l, &wall.wall(face, 1), &flat).is_none(), "face {face}");
        }
        let scene = Scene { boxes: &[wall], walls: &[], height: &flat, tri: None };
        let [a, b] = scene.best(s, l);
        let (p, delay) = a.expect("echo");
        assert!(p.same(&pl));
        assert!(near(delay, ((500.0f32).sqrt() - 10.0) / C_SOUND, 1e-5), "36 ms: {delay}");
        assert!(b.is_none());
    }

    #[test]
    fn a_reflection_must_land_on_the_wall() {
        // a short wall far along: the mirror point would be past its end
        let wall = house([60.0, 5.0, 15.0], [5.0, 5.0, 5.0], 1);
        let (s, l) = ([0.0, 1.0, 0.0], [10.0, 1.0, 0.0]);
        assert!(reflection(s, l, &wall.wall(3, 1), &flat).is_none());
        // a low wall: the path passes over it
        let low = house([5.0, 0.25, 15.0], [50.0, 0.25, 5.0], 2);
        assert!(reflection([0.0, 3.0, 0.0], [10.0, 3.0, 0.0], &low.wall(3, 1), &flat).is_none());
    }

    #[test]
    fn a_building_between_blocks_the_direct_sound() {
        let block = house([5.0, 5.0, 0.0], [2.0, 5.0, 2.0], 1);
        let scene = Scene { boxes: &[block], walls: &[], height: &flat, tri: None };
        assert!(scene.occluded([0.0, 1.0, 0.0], [10.0, 1.0, 0.0]));
        assert!(!scene.occluded([0.0, 1.0, 5.0], [10.0, 1.0, 5.0]), "beside it");
        assert!(!scene.occluded([0.0, 12.0, 0.0], [10.0, 12.0, 0.0]), "over its roof");
        // a camera inside the box does not count as blocked
        assert!(!scene.occluded([5.0, 1.0, 0.0], [20.0, 1.0, 0.0]));
        // a ridge between
        let ridge = |x: f32, _z: f32| if (4.0..6.0).contains(&x) { 5.0 } else { 0.0 };
        let hill = Scene { boxes: &[], walls: &[], height: &ridge, tri: None };
        assert!(hill.occluded([0.0, 1.0, 0.0], [10.0, 1.0, 0.0]));
        assert!(!hill.occluded([0.0, 8.0, 0.0], [10.0, 8.0, 0.0]));
    }

    #[test]
    fn an_echo_needs_a_clear_way_there_and_back() {
        let wall = house([5.0, 5.0, 15.0], [50.0, 5.0, 5.0], 1);
        // a kiosk on the way from the reflection point (5, 10) to the listener (10, 0)
        let kiosk = house([7.5, 2.0, 5.0], [0.6, 2.0, 0.6], 2);
        let scene = Scene { boxes: &[wall, kiosk], walls: &[], height: &flat, tri: None };
        let [a, _] = scene.best([0.0, 1.0, 0.0], [10.0, 1.0, 0.0]);
        // the wall's echo is blocked; only a reflection off the kiosk itself may be left
        if let Some((p, _)) = a {
            assert!(p.id == 2, "the wall's echo must be blocked, got {p:?}");
        }
    }

    /// a car right by a wall, and a facade 40 m behind the camera: the near wall is louder, but the far one is the
    /// echo you hear as a repeat - the second voice takes it
    #[test]
    fn a_far_facade_gets_the_second_voice() {
        let near = house([0.0, 5.0, 4.0], [60.0, 5.0, 1.0], 1); // face z = 3, the car at z = 0
        let far = house([-55.0, 8.0, 0.0], [5.0, 8.0, 40.0], 2); // face x = -50, 40 m behind the camera
        let scene = Scene { boxes: &[near, far], walls: &[], height: &flat, tri: None };
        let (s, l) = ([0.0, 1.0, 0.0], [-10.0, 3.0, 0.0]);
        let [a, b] = scene.best(s, l);
        let (pa, da) = a.expect("the loudest");
        let (pb, db) = b.expect("the late one");
        println!("NEAR + FAR: {:.1} ms (wall {}) and {:.0} ms (wall {})", da * 1000.0, pa.id, db * 1000.0, pb.id);
        assert!(pa.id == 1 && da < LATE_DELAY && pb.id == 2 && db > 0.2, "{pa:?} {pb:?}");
    }

    /// a street between two rows of buildings, 20 m apart, you 10 m behind a car in the middle: the slap-backs
    #[test]
    fn a_street_canyon_gives_two_echoes() {
        let left = house([0.0, 8.0, -15.0], [100.0, 8.0, 5.0], 1); // face z = -10
        let right = house([0.0, 8.0, 15.0], [100.0, 8.0, 5.0], 2); // face z = +10
        let scene = Scene { boxes: &[left, right], walls: &[], height: &flat, tri: None };
        let (s, l) = ([0.0, 0.8, 1.0], [-10.0, 3.0, -2.0]);
        let [a, b] = scene.best(s, l);
        let (pa, da) = a.expect("first echo");
        let (pb, db) = b.expect("second echo");
        assert!(!pa.same(&pb));
        println!("STREET: echoes {:.0} ms and {:.0} ms late", da * 1000.0, db * 1000.0);
        assert!(da > 0.01 && da < 0.08 && db > 0.01 && db < 0.12, "{da} {db}");
    }

    #[test]
    fn hills_round_the_listener_become_walls() {
        // a long ridge 60 m north (z > 60 rises to 20 m), flat elsewhere
        let ridge = |_x: f32, z: f32| if z > 60.0 { ((z - 60.0) * 2.0).min(20.0) } else { 0.0 };
        let l = [0.0, 2.0, 0.0];
        let mut walls = [Plane::NONE; TERRAIN_RAYS];
        let n = terrain_walls(l, &ridge, &mut walls);
        assert!(n >= 5, "rays north hit the ridge: {n}");
        for w in walls.iter().take(n) {
            assert!(w.terrain && w.n[2] < -0.9, "faces back south: {:?}", w.n);
        }
        // a car beside the listener: its echo off the ridge comes back ~0.35 s later
        let scene = Scene { boxes: &[], walls: &walls[..n], height: &ridge, tri: None };
        let [a, _] = scene.best([8.0, 1.0, 0.0], l);
        let (p, d) = a.expect("echo off the hill");
        assert!(p.terrain && p.loss_mb == LOSS_TERRAIN_MB);
        println!("HILL 60 m away: echo {:.0} ms late", d * 1000.0);
        assert!(d > 0.30 && d < 0.40, "{d}");
    }

    #[test]
    fn the_history_gives_what_it_sounded_like_back_then() {
        let mut h = History::NEW;
        for k in 0..400 {
            let t = k as f64 / 144.0;
            h.push(Sample { t, freq: 1000.0 + k as f32, vol: -k as f32, pos: [k as f32, 0.0, 0.0], vel: [0.0; 3] });
        }
        let now = 399.0 / 144.0;
        // kept at most 120 a second, HIST_N of them: 1.33 s back
        let back = h.at(now - 1.0);
        assert!(near(back.t as f32, (now - 1.0) as f32, 1e-6));
        assert!(near(back.freq, 1000.0 + 399.0 - 144.0, 2.0), "{}", back.freq);
        assert_eq!(h.at(now + 1.0).freq, 1399.0);
        // at least 1.33 s kept at any frame rate (here 144: every 2nd frame kept, 2.2 s)
        let oldest = h.at(now - 100.0);
        assert!(oldest.freq <= 1399.0 - 1.33 * 144.0, "the oldest kept: {}", oldest.freq);
        let mut slow = History::NEW;
        for k in 0..400 {
            slow.push(Sample { t: k as f64 / 30.0, freq: k as f32, vol: 0.0, pos: [0.0; 3], vel: [0.0; 3] });
        }
        assert!(near(slow.at(399.0 / 30.0 - 1.2).freq, 399.0 - 36.0, 0.01), "30 FPS: every frame kept");
    }

    #[test]
    fn a_new_wall_fades_over_instead_of_jumping() {
        let w1 = house([0.0, 5.0, 10.0], [10.0, 5.0, 1.0], 1).wall(3, 1);
        let w2 = house([0.0, 5.0, -10.0], [10.0, 5.0, 1.0], 2).wall(2, 2);
        let mut slots = [Slot::NEW; 2];
        assign(&mut slots, [Some(w1), None]);
        let dt = 1.0 / 144.0;
        for _ in 0..30 {
            for s in slots.iter_mut() {
                tick(s, dt);
            }
        }
        assert!(slots[0].plane.unwrap().same(&w1) && slots[0].gain == 1.0);
        // the same wall again: kept, no fade
        assign(&mut slots, [Some(w1), None]);
        tick(&mut slots[0], dt);
        assert_eq!(slots[0].gain, 1.0);
        // a different wall: out, then in - over ~2 x FADE_S, never both at once
        assign(&mut slots, [Some(w2), None]);
        let mut t = 0.0;
        let mut was_silent = false;
        while !(slots.iter().any(|s| s.plane.map_or(false, |p| p.same(&w2)) && s.gain == 1.0)) {
            for s in slots.iter_mut() {
                tick(s, dt);
                if s.plane.map_or(false, |p| p.same(&w2)) && s.gain == 0.0 {
                    was_silent = true;
                }
            }
            t += dt;
            assert!(t < 1.0);
        }
        assert!(was_silent && t > 1.5 * FADE_S && t < 2.5 * FADE_S, "{t}");
    }

    /// the whole voice: a car revving beside a wall - the echo plays the pitch of 36 ms ago, from the mirror image
    #[test]
    fn the_echo_plays_the_revs_late_from_the_wall() {
        let wall = house([5.0, 5.0, 15.0], [50.0, 5.0, 5.0], 1);
        let scene = Scene { boxes: &[wall], walls: &[], height: &flat, tri: None };
        let l = [10.0, 1.0, 0.0];
        let mut st = VoiceState::NEW;
        let dt = 1.0 / 144.0;
        let mut out = None;
        for k in 0..288 {
            let t = k as f64 * dt as f64;
            let freq = 20000.0 + 10000.0 * t as f32; // revving up
            let now = Sample { t, freq, vol: -500.0, pos: [0.0, 1.0, 0.0], vel: [0.0; 3] };
            out = Some(voice_frame(&mut st, now, dt, l, Some(&scene), 1.0));
        }
        let o = out.unwrap();
        let e = o.echo[0];
        let delay = ((500.0f32).sqrt() - 10.0) / C_SOUND;
        assert!(near(e.delay, delay, 1e-4));
        let t = 287.0 * dt;
        let then = 20000.0 + 10000.0 * (t - delay);
        assert!(near(e.freq, then, 15.0), "pitch of back then {then}: {}", e.freq);
        assert_eq!(e.pos, [0.0, 1.0, 20.0], "from the mirror image");
        let extra = (500.0f32).sqrt() - 10.0;
        assert!(near(e.vol, -500.0 + LOSS_BUILDING_MB + AIR_MB_PER_M * extra, 1.0), "{}", e.vol);
        assert_eq!(o.echo[1].vol, VOL_MIN);
        assert_eq!(o.main_mb, 0.0, "nothing in the way");
        // 2026-11-13 "Natural city sound": while the way is clear the dull twin is the street's wash - at the ears,
        // WASH_MB under the echo, WASH_LATE after it
        assert!(near(o.twin.vol, e.vol + WASH_MB, 1.0), "the wash: {}", o.twin.vol);
        assert_eq!(o.twin.pos, l, "the wash has no direction");
        assert!(near(o.twin.delay, e.delay + WASH_LATE, 1e-4));
        // the slider
        let half = voice_frame(&mut st, Sample { t: 2.0, freq: 40000.0, vol: -500.0, pos: [0.0, 1.0, 0.0], vel: [0.0; 3] },
                               dt, l, None, 0.5);
        // the slider works through the 3D min distance: the volume keeps the wall's loss (and the air) only
        assert!(near(half.echo[0].vol, -500.0 + LOSS_BUILDING_MB + AIR_MB_PER_M * extra, 1.0) && half.echo[0].min_k == 0.5,
                "{:?}", half.echo[0]);
        let off = voice_frame(&mut st, Sample { t: 2.01, freq: 40000.0, vol: -500.0, pos: [0.0, 1.0, 0.0], vel: [0.0; 3] },
                              dt, l, None, 0.0);
        assert_eq!(off.echo[0].vol, VOL_MIN);
    }

    #[test]
    fn behind_a_building_the_car_sounds_muffled() {
        let block = house([5.0, 5.0, 0.0], [2.0, 5.0, 2.0], 1);
        let scene = Scene { boxes: &[block], walls: &[], height: &flat, tri: None };
        let mut st = VoiceState::NEW;
        let dt = 1.0 / 144.0;
        let mut o = None;
        let mut t_half = None;
        for k in 0..144 {
            let now = Sample { t: k as f64 * dt as f64, freq: 30000.0, vol: -400.0, pos: [0.0, 1.0, 0.0], vel: [0.0; 3] };
            let r = voice_frame(&mut st, now, dt, [10.0, 1.0, 0.0], Some(&scene), 1.0);
            if t_half.is_none() && st.occl >= 0.5 {
                t_half = Some(k as f32 * dt);
            }
            o = Some(r);
        }
        let o = o.unwrap();
        assert!(near(o.main_mb, OCC_MAIN_MB, 5.0), "bright voice down: {}", o.main_mb);
        assert!(near(o.twin.vol, -400.0 + TWIN_MB, 5.0), "dull twin up: {}", o.twin.vol);
        let th = t_half.unwrap();
        assert!(th > 0.04 && th < 0.15, "eases over ~0.1 s: {th}");
    }

    #[test]
    fn the_dull_copy_loses_the_highs_and_loops_seamlessly() {
        let rate = 22050u32;
        let n = 22050usize;
        let tone = |f: f32| -> Vec<i16> {
            (0..n).map(|i| ((i as f32 * f * 6.283_185 / rate as f32).sin() * 10000.0) as i16).collect()
        };
        let rms = |a: &[i16]| (a.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / a.len() as f64).sqrt();
        let lo = tone(100.0);
        let hi = tone(5000.0);
        let (mut lo_o, mut hi_o) = (vec![0i16; n], vec![0i16; n]);
        lowpass(&lo, &mut lo_o, rate, DULL_HZ);
        lowpass(&hi, &mut hi_o, rate, DULL_HZ);
        let keep_lo = 20.0 * (rms(&lo_o) / rms(&lo)).log10();
        let keep_hi = 20.0 * (rms(&hi_o) / rms(&hi)).log10();
        println!("DULL COPY: 100 Hz {keep_lo:.1} dB, 5 kHz {keep_hi:.1} dB");
        assert!(keep_lo > -0.5 && keep_hi < -15.0, "{keep_lo} {keep_hi}");
        // the loop point: the last sample flows into the first as smoothly as any other step
        let step = |a: i16, b: i16| (a as i32 - b as i32).abs();
        let max_step = (1..n).map(|i| step(lo_o[i], lo_o[i - 1])).max().unwrap();
        assert!(step(lo_o[0], lo_o[n - 1]) <= max_step + 2, "seam {} vs {max_step}", step(lo_o[0], lo_o[n - 1]));
    }
    /// player 2026-11-08: "I don't hear the echoes" (laptop speakers) - the echoes' copy keeps the highs now, only the
    /// sound heard round a building is dull
    #[test]
    fn echoes_keep_the_highs_only_the_round_the_corner_sound_is_dull() {
        let rate = 22050u32;
        let n = 22050usize;
        let tone = |f: f32| -> Vec<i16> {
            (0..n).map(|i| ((i as f32 * f * 6.283_185 / rate as f32).sin() * 10000.0) as i16).collect()
        };
        let rms = |a: &[i16]| (a.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / a.len() as f64).sqrt();
        let keep = |f: f32, fc: f32| {
            let x = tone(f);
            let mut y = vec![0i16; n];
            lowpass(&x, &mut y, rate, fc);
            20.0 * (rms(&y) / rms(&x)).log10()
        };
        let (b2, b4, d4) = (keep(2000.0, BRIGHT_HZ), keep(4000.0, BRIGHT_HZ), keep(4000.0, DULL_HZ));
        println!("BRIGHT COPY: 2 kHz {b2:.1} dB, 4 kHz {b4:.1} dB (the dull twin at 4 kHz: {d4:.1} dB)");
        assert!(b2 > -2.0 && b4 > -4.5 && d4 < -12.0, "{b2} {b4} {d4}");
        // the one-shot filter is the same filter
        let mut a = tone(4000.0);
        let x = a.clone();
        lowpass_in_place(&mut a, rate, BRIGHT_HZ);
        let k = 20.0 * (rms(&a[2000..]) / rms(&x[2000..])).log10();
        assert!((k - b4).abs() < 0.3, "{k} vs {b4}");
    }

    /// a crash by a wall: the bang comes back from the wall's side, as late as the mirror says, a dB under
    #[test]
    fn a_crash_echoes_off_the_wall() {
        let wall = house([5.0, 5.0, 15.0], [50.0, 5.0, 5.0], 1);
        let scene = Scene { boxes: &[wall], walls: &[], height: &flat, tri: None };
        let (s, l) = ([0.0, 1.0, 0.0], [10.0, 1.0, 0.0]);
        let [a, b] = shots(&scene, s, l, -800.0, 1.0);
        let a = a.expect("an echo");
        assert!(near(a.delay, ((500.0f32).sqrt() - 10.0) / C_SOUND, 1e-5));
        assert_eq!(a.pos, [0.0, 1.0, 20.0]);
        assert!(near(a.vol, -800.0 + LOSS_BUILDING_MB, 0.5) && a.min_k == 1.0, "{}", a.vol);
        assert!(b.is_none());
        // the slider: 400 % = 4 x the min distance = +12 dB (DirectSound loudness = min distance / distance), 0 % = none
        let [loud, _] = shots(&scene, s, l, -800.0, 4.0);
        let loud = loud.unwrap();
        assert!(near(loud.vol, -800.0 + LOSS_BUILDING_MB, 0.5) && loud.min_k == 4.0, "{loud:?}");
        assert_eq!(shots(&scene, s, l, -800.0, 0.0), [None, None]);
        assert_eq!(shots(&scene, s, l, -800.0, 9.0)[0].unwrap().min_k, 4.0, "capped at 400 %");
    }

    #[test]
    fn screech_echo_stops_its_delay_after_the_screech() {
        // still screeching: keeps playing, no stop time
        assert_eq!(screech_follow(0.0, true, 5.0, 0.12), (0.0, false));
        // grip at t = 5.0: the echo (0.12 s late) still plays the last 0.12 s, then stops
        let (at, now) = screech_follow(0.0, false, 5.0, 0.12);
        assert!((at - 5.12).abs() < 1e-6 && !now);
        assert_eq!(screech_follow(at, false, 5.1, 0.12), (at, false));
        assert_eq!(screech_follow(at, false, 5.12, 0.12), (at, true));
        // the car screeches again later with a new voice: this echo's stop time stays
        assert_eq!(screech_follow(at, true, 5.05, 0.12), (at, false));
    }
}

/// 2026-11-22 overnight: what one voice's geometry pass costs (Scene::occluded + Scene::best), in a DENSE city - 256
/// buildings (MAX_BOXES, what gather keeps) on a 16 x 16 grid of 14 m blocks, 26 m apart (12 m streets), 10..40 m
/// tall - on the player's real height map (REPLAY_ALT or the 11-22 export), plus its 32 hill-face rays. Cars and
/// listener at random street points. Native x64 here; the DLL is x86 (similar maths, fewer registers).
#[cfg(test)]
mod bench {
    use super::*;

    fn alt() -> Vec<f32> {
        let p = std::env::var("REPLAY_ALT").unwrap_or_else(|_| {
            r"D:\Projects Overflow\City Racing Work\investigations\drivelogs\altitude_RE_20261122.bin".into()
        });
        let raw = std::fs::read(p).expect("height map");
        raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    }

    pub(crate) fn city(origin: [f32; 2], ground: &dyn Fn(f32, f32) -> f32) -> Vec<Obb> {
        let mut v = Vec::new();
        let mut seed = 12345u32;
        for i in 0..16 {
            for j in 0..16 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let tall = 10.0 + (seed >> 16) as f32 / 65535.0 * 30.0;
                let (x, z) = (origin[0] + i as f32 * 26.0, origin[1] + j as f32 * 26.0);
                let g = ground(x, z);
                v.push(Obb { c: [x, g + tall * 0.5, z], ax: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                             h: [7.0, tall * 0.5, 7.0], id: (i * 16 + j + 1) as u32 });
            }
        }
        v
    }

    #[test]
    #[ignore]
    fn bench_geometry_pass() {
        let a = alt();
        let height = |x: f32, z: f32| -> f32 {
            let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.99);
            let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.99);
            let (c, r) = (fx as usize, fz as usize);
            let (u, v) = (fx - c as f32, fz - r as f32);
            let at = |rr: usize, cc: usize| a[rr * 600 + cc];
            (at(r, c) * (1.0 - u) + at(r, c + 1) * u) * (1.0 - v) + (at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u) * v
        };
        let hfn: &dyn Fn(f32, f32) -> f32 = &height;
        let origin = [-200.0f32, -200.0];
        let boxes = city(origin, hfn);
        let mut seed = 777u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.0
        };
        // street points: on the 13 m lines between blocks
        let mut street = || {
            let (i, t) = ((rnd() * 15.0) as i32, rnd() * 390.0);
            let (x, z) = if rnd() < 0.5 { (origin[0] + 13.0 + i as f32 * 26.0, origin[1] + t) } else { (origin[0] + t, origin[1] + 13.0 + i as f32 * 26.0) };
            [x, height(x, z) + 1.0, z]
        };
        let l = street();
        let mut walls = [Plane::NONE; TERRAIN_RAYS];
        let t0 = std::time::Instant::now();
        let mut nw = 0;
        for _ in 0..100 {
            nw = terrain_walls(l, hfn, &mut walls);
        }
        let terrain_us = t0.elapsed().as_secs_f64() * 1e6 / 100.0;
        let scene = Scene { boxes: &boxes, walls: &walls[..nw], height: hfn, tri: None };
        let pts: Vec<V3> = (0..2000).map(|_| street()).collect();
        let t0 = std::time::Instant::now();
        let mut found = 0;
        for s in pts.iter() {
            if scene.occluded(*s, l) {
                found += 1;
            }
            let b = scene.best(*s, l);
            found += b.iter().filter(|x| x.is_some()).count();
        }
        let pass_us = t0.elapsed().as_secs_f64() * 1e6 / pts.len() as f64;
        println!("dense city: {} boxes, {} hill faces; terrain_walls {:.1} us (every 0.25 s); one voice pass {:.1} us \
                  ({} echoes / occlusions found)", boxes.len(), nw, terrain_us, pass_us, found);
        for voices in [8usize, 16, 24, 40] {
            let per_s = voices as f64 * 15.0;
            println!("  {voices:2} playing voices x 15 passes/s = {per_s:4.0} passes/s = {:.2} ms of CPU per second \
                      = {:.3} ms per frame at 60 fps / {:.3} at 144 fps", per_s * pass_us / 1000.0,
                     per_s * pass_us / 1000.0 / 60.0, per_s * pass_us / 1000.0 / 144.0);
        }
    }
}
