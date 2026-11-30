//! The road meshes of one map part: Roads.msh, RoadsSectoring.msh (lane paint), SideWalks.msh. Plain form: u32 vertices, u32
//! triangles, vertices of 44 bytes, u16 indices, a 40-byte footer (min, max, centre, radius) the game never reads.
//! A road's cross-section is five columns: the outer two carry alpha 0, which is how a road melts into the ground. uv0 tiles the
//! road texture (u -1 at one edge, -0.7 and 0.7 at the shoulders, 0 at the crown, 1 at the other edge, v 0.2 per 4 m: two tiles
//! side by side, measured on all 227 shipped meshes). uv1 looks up RoadsAlpha.jpg, the mask that
//! blends dirt (Roads01, black) into asphalt (Roads02, white): shipped roads use their map position. A placed road points every
//! vertex at one spot of the mask instead, so it is exactly asphalt or exactly dirt whatever is painted around it, and a constant
//! uv also means the top mip level, so it stays that way far away.

use crate::objfile;
use std::collections::BTreeMap;

pub const STRIDE: usize = 44;
const FOOTER: usize = 40;
const STEP_M: f32 = 4.0;
pub const V_PER_M: f32 = 0.05;
const LIFT: f32 = 0.2;
pub const PAINT_LIFT: f32 = 0.04;
pub const SHOULDER: f32 = 2.8;
const U_EDGE: f32 = 1.0;
const U_SHOULDER: f32 = 0.7;
const ALPHA_ROAD: u32 = 0xFB;
pub const ALPHA_PAINT: u32 = 0xB9;
pub const WHITE_RGB: u32 = 0x00FF_FFFF;
const DIRT_RGB: u32 = WHITE_RGB;
pub const LINE_WHITE: f32 = 0.4;
pub const LINE_YELLOW: f32 = 0.3;
const WHITE_V_PER_M: f32 = 0.5;
const YELLOW_V_PER_M: f32 = 1.0;
const YELLOW_DASH_V: f32 = 4.0;
const YELLOW_LINE: usize = 1;
pub const U_WHITE: (f32, f32) = (0.05, 0.45);
pub const U_YELLOW: (f32, f32) = (0.55, 0.95);
const SMOOTH: usize = 2;
const CLEAR: f32 = 1.0;
const NORMAL_M: f32 = 3.0;
const BLEND: f32 = 10.0;
/// the G option: the most one cell of ground may move for a road, and how far above the water a cell must stay if it is lowered at all
pub const GENTLE_MAX_M: f32 = 0.5;
const SHORE_CLEAR_M: f32 = 1.0;
const PROFILE_PASSES: usize = 8;
pub const WIDTH_MIN: f32 = 7.0;
pub const WIDTH_MAX: f32 = 24.0;
pub const MAX_VERTS: usize = 65000;

/// the mask pixel the placed roads look at, corners of the map where no road goes: 0 there already, and the white one is reserved
pub const DIRT_UV: [f32; 2] = [0.012, 0.988];
pub const ASPHALT_UV: [f32; 2] = [0.988, 0.012];
/// a strip of the mask no shipped road looks at (their lowest row is 15): black to white from left to right, so a road can have any
/// mix of dirt and asphalt, and two ends of a road can have different ones
pub const RAMP: (usize, usize, usize, usize) = (16, 2, 64, 8);
const MASK: f32 = 256.0;
const PAINTED_FROM: f32 = 200.0; // shipped lane paint is on the asphalt, not on the worn country roads
/// how far over the water a road floats, and what a car stands on under it
pub const FLOAT: f32 = 0.15;
const SLAB_BELOW: f32 = 0.06;
pub const WALK_MIN: f32 = 2.0;
pub const WALK_MAX: f32 = 8.0;
const WALK_FADE: f32 = 1.5;
const WALK_LIFT: f32 = 0.1;
const WALK_KERB: f32 = 0.2;
const WALK_UV1: f32 = 0.1;
const WALK_U_LEFT: f32 = 0.25;
const WALK_U_RIGHT: f32 = 0.5;
const WALK_U_KERB: f32 = 0.045;
const WALK_U_FADE: f32 = 0.755;
const WALK_U_EDGE: f32 = 0.995;
const WALK_V_HIGH: f32 = 0.75;
const WALK_V_LOW: f32 = 0.5;
const WALK_FADE_HIGH: f32 = 0.625;
const WALK_FADE_LOW: f32 = 0.375;
const WALK_EDGE_HIGH: f32 = 0.677;
const WALK_EDGE_LOW: f32 = 0.323;
const ALPHA_SOLID: u32 = 0xFF;
const KERB_NX: f32 = 0.28;
const KERB_NY: f32 = 0.96;
const SLAB_DEPTH: f32 = 1.5;
const RAMP_PER_ROW: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vtx {
    pub p: [f32; 3],
    pub n: [f32; 3],
    pub col: u32,
    pub uv0: [f32; 2],
    pub uv1: [f32; 2],
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Mesh {
    pub v: Vec<Vtx>,
    pub t: Vec<[u16; 3]>,
    pub foot: Option<[u8; FOOTER]>, // kept as shipped while the mesh is untouched
}

impl Mesh {
    /// Lift vertices until no solid part of the mesh (vertex alpha half or more) lies under `land` + `clear`. Between its vertices a
    /// road is flat while the land's triangles can bulge: so each triangle is sampled, and a triangle short of the land lifts all
    /// three of its corners by what it lacks, which lifts every point inside it by at least that. Deficits under `min` are left
    /// (shipped roads touch the land by a few centimetres here and there). Returns the vertices moved.
    pub fn seat(&mut self, land: &dyn Fn(f32, f32) -> f32, clear: f32, min: f32) -> usize {
        self.seat_where(land, clear, min, &|_| true)
    }

    /// seat only the triangles whose three corners pass `keep` (the repair: roads the editor placed, never shipped ones)
    pub fn seat_where(&mut self, land: &dyn Fn(f32, f32) -> f32, clear: f32, min: f32, keep: &dyn Fn(&Vtx) -> bool) -> usize {
        // what `keep` looks at never changes while seating (colour, uv), so the choice can be made once
        let pass: Vec<bool> = self.t.iter().map(|t| t.iter().all(|&k| keep(&self.v[k as usize]))).collect();
        self.seat_tris(land, clear, min, &|k| pass[k])
    }

    /// seat only the triangles (by index) that `keep` names
    pub fn seat_tris(&mut self, land: &dyn Fn(f32, f32) -> f32, clear: f32, min: f32, keep: &dyn Fn(usize) -> bool) -> usize {
        self.seat_each(land, clear, &|_| min, keep, &|_| false)
    }

    /// how far the solid part of triangle `k` lies under `land` + `clear` at its worst (0 if nowhere)
    pub fn lack(&self, k: usize, land: &dyn Fn(f32, f32) -> f32, clear: f32) -> f32 {
        let t = self.t[k];
        let [a, b, c] = [self.v[t[0] as usize], self.v[t[1] as usize], self.v[t[2] as usize]];
        let mut lack = 0.0f32;
        for i in 0..=6 {
            for j in 0..=(6 - i) {
                let (s1, s2) = (i as f32 / 6.0, j as f32 / 6.0);
                let s0 = 1.0 - s1 - s2;
                let alpha = ((a.col >> 24) as f32 * s0 + (b.col >> 24) as f32 * s1 + (c.col >> 24) as f32 * s2) / 255.0;
                if alpha < 0.5 {
                    continue;
                }
                let p = |k: usize| a.p[k] * s0 + b.p[k] * s1 + c.p[k] * s2;
                lack = lack.max(land(p(0), p(2)) + clear - p(1));
            }
        }
        lack
    }

    /// seat with a tolerance of its own for each triangle: deficits up to `min(k)` are left. Vertices `lock` names never move (a
    /// corner on a bridge deck): the rest of their triangle is lifted alone.
    pub fn seat_each(&mut self, land: &dyn Fn(f32, f32) -> f32, clear: f32, min: &dyn Fn(usize) -> f32, keep: &dyn Fn(usize) -> bool, lock: &dyn Fn(usize) -> bool) -> usize {
        let mut moved = std::collections::BTreeSet::new();
        for _ in 0..6 {
            let mut need = vec![0.0f32; self.v.len()];
            let mut any = false;
            for k in 0..self.t.len() {
                if !keep(k) {
                    continue;
                }
                let lack = self.lack(k, land, clear);
                if lack > min(k) {
                    any = true;
                    for &i in &self.t[k] {
                        need[i as usize] = need[i as usize].max(lack);
                    }
                }
            }
            if !any {
                break;
            }
            for (k, d) in need.iter().enumerate() {
                if *d > 0.0 && !lock(k) {
                    self.v[k].p[1] += d + 0.002;
                    moved.insert(k);
                }
            }
            if moved.len() == self.v.len() && self.v.len() > 0 {
                break;
            }
        }
        if !moved.is_empty() {
            self.foot = None;
        }
        moved.len()
    }

    /// the height grid's samples (crate::terrain) under the mesh, seen from above
    pub fn samples_under(&self) -> Vec<usize> {
        use crate::terrain::{pos, CELL_M, SIDE};
        let mut out = Vec::new();
        for t in &self.t {
            let [a, b, c] = [self.v[t[0] as usize].p, self.v[t[1] as usize].p, self.v[t[2] as usize].p];
            let (x0, x1) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
            let (z0, z1) = (a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
            let (c0, c1) = (((x0 + 1200.0) / CELL_M).floor().max(0.0) as usize, (((x1 + 1200.0) / CELL_M).ceil() as usize).min(SIDE - 1));
            let (r0, r1) = (((1200.0 - z1) / CELL_M).floor().max(0.0) as usize, (((1200.0 - z0) / CELL_M).ceil() as usize).min(SIDE - 1));
            let (ax, az, bx, bz) = (b[0] - a[0], b[2] - a[2], c[0] - a[0], c[2] - a[2]);
            let det = ax * bz - bx * az;
            if det.abs() < 1e-6 {
                continue;
            }
            for r in r0..=r1 {
                for col in c0..=c1 {
                    let i = r * SIDE + col;
                    let (x, z) = pos(i);
                    let (px, pz) = (x - a[0], z - a[2]);
                    let (s, u) = ((px * bz - bx * pz) / det, (ax * pz - px * az) / det);
                    if s >= -1e-4 && u >= -1e-4 && s + u <= 1.0001 {
                        out.push(i);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// the height of the mesh's surface at a point seen from above (the newest triangle there)
    pub fn y_at(&self, x: f32, z: f32) -> Option<f32> {
        let mut y = None;
        for t in &self.t {
            let [a, b, c] = [self.v[t[0] as usize].p, self.v[t[1] as usize].p, self.v[t[2] as usize].p];
            let (ax, az, bx, bz) = (b[0] - a[0], b[2] - a[2], c[0] - a[0], c[2] - a[2]);
            let det = ax * bz - bx * az;
            if det.abs() < 1e-6 {
                continue;
            }
            let (px, pz) = (x - a[0], z - a[2]);
            let (s, u) = ((px * bz - bx * pz) / det, (ax * pz - px * az) / det);
            if s >= -1e-4 && u >= -1e-4 && s + u <= 1.0001 {
                y = Some(a[1] + (b[1] - a[1]) * s + (c[1] - a[1]) * u);
            }
        }
        y
    }

    /// Where the land comes up through a shipped road (no corner looks where placed roads look), the height samples under those
    /// triangles go back down to SHIPPED_GAP under the road, the gap shipped roads keep over their land. The road is left as shipped.
    /// Returns (sample, new height), the lowest wanted per sample.
    pub fn sink_land(&self, h: &[f32], factory: Option<&[f32]>) -> Vec<(usize, f32)> {
        use crate::terrain::SIDE;
        let mut hh = h.to_vec();
        for _ in 0..4 {
            let mut any = false;
            for t in &self.t {
                let vs = [self.v[t[0] as usize], self.v[t[1] as usize], self.v[t[2] as usize]];
                if vs.iter().any(|v| placed_look(v.uv1)) {
                    continue;
                }
                for i in 0..=6 {
                    for j in 0..=(6 - i) {
                        let (s1, s2) = (i as f32 / 6.0, j as f32 / 6.0);
                        let s0 = 1.0 - s1 - s2;
                        let al = ((vs[0].col >> 24) as f32 * s0 + (vs[1].col >> 24) as f32 * s1 + (vs[2].col >> 24) as f32 * s2) / 255.0;
                        if al < 0.5 {
                            continue;
                        }
                        let p = |k: usize| vs[0].p[k] * s0 + vs[1].p[k] * s1 + vs[2].p[k] * s2;
                        let (x, y, z) = (p(0), p(1), p(2));
                        if land_at(&hh, x, z) - y <= SINK_MIN {
                            continue;
                        }
                        // the corners of the land triangle that came through here go down to the shipped gap under the road
                        let (fx, fz) = (((x + 1200.0) / 4.0).clamp(0.0, 598.999), ((1200.0 - z) / 4.0).clamp(0.0, 598.999));
                        let (c, r) = (fx.floor() as usize, fz.floor() as usize);
                        let corners = if (fx - c as f32) + (fz - r as f32) <= 1.0 { [(r, c), (r, c + 1), (r + 1, c)] } else { [(r + 1, c + 1), (r + 1, c), (r, c + 1)] };
                        for (rr, cc) in corners {
                            let k = rr.min(SIDE - 1) * SIDE + cc.min(SIDE - 1);
                            // with the factory heights: back to them, never under them. Without: the gap shipped roads keep
                            let target = factory.map_or(y - SHIPPED_GAP, |f| f[k]);
                            if hh[k] > target + 1e-4 {
                                hh[k] = target;
                                any = true;
                            }
                        }
                    }
                }
            }
            if !any {
                break;
            }
        }
        hh.iter().zip(h).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, _))| (i, *a)).collect()
    }

    /// lane paint over a road that moved keeps its place on it: each paint vertex rises or sinks as much as the road under it did
    pub fn follow(&mut self, before: &Mesh, after: &Mesh) -> usize {
        let mut n = 0;
        for v in &mut self.v {
            if let (Some(a), Some(b)) = (before.y_at(v.p[0], v.p[2]), after.y_at(v.p[0], v.p[2])) {
                if (b - a).abs() > 1e-4 {
                    v.p[1] += b - a;
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.foot = None;
        }
        n
    }

    /// placed dirt from before 2026-11-07 was nearly opaque (251): give every placed vertex the shipped opacity for its look
    pub fn placed_opacity(&mut self) -> usize {
        let mut n = 0;
        for v in &mut self.v {
            let a = v.col >> 24;
            if a == 0 || !placed_look(v.uv1) {
                continue;
            }
            let want = road_alpha(placed_mix(v.uv1));
            if a != want {
                v.col = (v.col & 0x00FF_FFFF) | (want << 24);
                n += 1;
            }
        }
        if n > 0 {
            self.foot = None;
        }
        n
    }

    /// the road at a point seen from above: its mask coordinates, and how far the nearest road edge is.
    /// The newest triangle wins, the one drawn last.
    pub fn under(&self, x: f32, z: f32) -> Option<([f32; 2], f32)> {
        let mut uv = None;
        for t in &self.t {
            let [a, b, c] = [self.v[t[0] as usize], self.v[t[1] as usize], self.v[t[2] as usize]];
            let (ax, az, bx, bz) = (b.p[0] - a.p[0], b.p[2] - a.p[2], c.p[0] - a.p[0], c.p[2] - a.p[2]);
            let det = ax * bz - bx * az;
            if det.abs() < 1e-6 {
                continue;
            }
            let (px, pz) = (x - a.p[0], z - a.p[2]);
            let (s, u) = ((px * bz - bx * pz) / det, (ax * pz - px * az) / det);
            if s >= 0.0 && u >= 0.0 && s + u <= 1.0 {
                let r = 1.0 - s - u;
                uv = Some([a.uv1[0] * r + b.uv1[0] * s + c.uv1[0] * u, a.uv1[1] * r + b.uv1[1] * s + c.uv1[1] * u]);
            }
        }
        let edge = self.v.iter().filter(|v| v.uv0[0].abs() > 0.99).map(|v| (v.p[0] - x).hypot(v.p[2] - z)).fold(f32::INFINITY, f32::min);
        uv.map(|uv| (uv, edge.min(WIDTH_MAX * 0.5)))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Asphalt,
    Dirt,
    /// the mask's value at the two ends: looks like the shipped roads it meets
    Match(u8, u8),
    /// one look (0 dirt, 255 asphalt) that turns into the road an end lands on over FADE_M, as shipped roads meet each other
    Fade(u8, Option<u8>, Option<u8>),
}

/// how far a road end fades into the road it meets (RoadsAlpha's own blends run 2 to 3 of its 9.4 m pixels)
pub const FADE_M: f32 = 24.0;
/// a seated road stays this far over the land
pub const SEAT_CLEAR: f32 = 0.05;
/// shipped roads sit about this far over their land (0.15 to 0.2): land pushed up through one goes back to this
pub const SHIPPED_GAP: f32 = 0.15;
/// shipped roads touch their own land by up to 4 cm in places: that is left as shipped
const SINK_MIN: f32 = 0.05;

/// the land as the game draws it: two triangles per 4 m square, split from (r+1, c) to (r, c+1)
pub fn land_at(h: &[f32], x: f32, z: f32) -> f32 {
    let (fx, fz) = (((x + 1200.0) / 4.0).clamp(0.0, 598.999), ((1200.0 - z) / 4.0).clamp(0.0, 598.999));
    let (c, r) = (fx.floor() as usize, fz.floor() as usize);
    let (u, v) = (fx - c as f32, fz - r as f32);
    let at = |rr: usize, cc: usize| h[rr.min(599) * 600 + cc.min(599)];
    let (y00, y01, y10, y11) = (at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1));
    if u + v <= 1.0 {
        y00 + (y01 - y00) * u + (y10 - y00) * v
    } else {
        y11 + (y10 - y11) * (1.0 - u) + (y01 - y11) * (1.0 - v)
    }
}

/// where in the mask a road of this mix looks
/// a vertex of a road the editor placed: it looks into the dirt corner, the asphalt corner or the ramp strip of the mask, all out
/// at sea where no shipped road is (proven on all shipped vertices: roadmesh::ourscheck)
pub fn placed_look(uv1: [f32; 2]) -> bool {
    let (x, y) = (uv1[0] * MASK, uv1[1] * MASK);
    let spot = 8.0;
    let (rx, ry, rw, rh) = RAMP;
    (x < spot && y >= MASK - spot) || (x >= MASK - spot && y < spot) || (x >= rx as f32 && x < (rx + rw) as f32 && y >= ry as f32 && y < (ry + rh) as f32)
}

/// how much asphalt a placed vertex shows, 0..255, from where it looks in the mask
pub fn placed_mix(uv1: [f32; 2]) -> f32 {
    let (x, y) = (uv1[0] * MASK, uv1[1] * MASK);
    let (rx, _, rw, _) = RAMP;
    if x < 8.0 && y >= MASK - 8.0 {
        0.0
    } else if x >= MASK - 8.0 && y < 8.0 {
        255.0
    } else {
        ((x - rx as f32 - 0.5) / (rw - 1) as f32 * 255.0).clamp(0.0, 255.0)
    }
}

/// Shipped road opacity, measured at the crown and shoulders of every shipped road (2026-11-07): dirt 202 (the ground shows a little
/// through: darker, worn into the land), asphalt 252. Placed dirt at 251 looked too bright beside shipped dirt (player).
pub const ALPHA_DIRT: u32 = 202;

pub fn road_alpha(mix: f32) -> u32 {
    (ALPHA_DIRT as f32 + (ALPHA_ROAD - ALPHA_DIRT) as f32 * (mix / 255.0).clamp(0.0, 1.0)).round() as u32
}

pub fn ramp_uv(v: f32) -> [f32; 2] {
    let (x, y, w, h) = RAMP;
    [(x as f32 + 0.5 + (v / 255.0).clamp(0.0, 1.0) * (w - 1) as f32) / MASK, (y as f32 + h as f32 * 0.5) / MASK]
}

fn f(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

impl Mesh {
    pub fn parse(b: &[u8]) -> Option<Mesh> {
        if b.len() < 8 {
            return None;
        }
        let nv = u32::from_le_bytes(b[0..4].try_into().ok()?) as usize;
        let nt = u32::from_le_bytes(b[4..8].try_into().ok()?) as usize;
        let ix = 8 + nv * STRIDE;
        if b.len() != ix + nt * 6 + FOOTER {
            return None;
        }
        let v = (0..nv)
            .map(|i| {
                let o = 8 + i * STRIDE;
                Vtx {
                    p: [f(b, o), f(b, o + 4), f(b, o + 8)],
                    n: [f(b, o + 12), f(b, o + 16), f(b, o + 20)],
                    col: u32::from_le_bytes([b[o + 24], b[o + 25], b[o + 26], b[o + 27]]),
                    uv0: [f(b, o + 28), f(b, o + 32)],
                    uv1: [f(b, o + 36), f(b, o + 40)],
                }
            })
            .collect();
        let at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let t = (0..nt).map(|i| [at(ix + i * 6), at(ix + i * 6 + 2), at(ix + i * 6 + 4)]).collect();
        let mut foot = [0; FOOTER];
        foot.copy_from_slice(&b[ix + nt * 6..]);
        Some(Mesh { v, t, foot: Some(foot) })
    }

    pub fn verts_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(self.v.len() * STRIDE);
        for v in &self.v {
            for x in v.p.iter().chain(&v.n) {
                b.extend_from_slice(&x.to_le_bytes());
            }
            b.extend_from_slice(&v.col.to_le_bytes());
            for x in v.uv0.iter().chain(&v.uv1) {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b
    }

    pub fn index_bytes(&self) -> Vec<u8> {
        self.t.iter().flatten().flat_map(|i| i.to_le_bytes()).collect()
    }

    fn footer(&self) -> [u8; FOOTER] {
        if let Some(k) = self.foot {
            return k;
        }
        let (mut lo, mut hi, mut sum) = ([f32::MAX; 3], [f32::MIN; 3], [0f32; 3]);
        for v in &self.v {
            for k in 0..3 {
                lo[k] = lo[k].min(v.p[k]);
                hi[k] = hi[k].max(v.p[k]);
                sum[k] += v.p[k];
            }
        }
        let n = self.v.len().max(1) as f32;
        let c = [sum[0] / n, sum[1] / n, sum[2] / n];
        let r = self.v.iter().map(|v| (0..3).map(|k| (v.p[k] - c[k]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
        let mut o = [0; FOOTER];
        for (i, x) in lo.iter().chain(&hi).chain(&c).chain(&[r]).enumerate() {
            o[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
        }
        o
    }

    pub fn write(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(8 + self.v.len() * STRIDE + self.t.len() * 6 + FOOTER);
        b.extend_from_slice(&(self.v.len() as u32).to_le_bytes());
        b.extend_from_slice(&(self.t.len() as u32).to_le_bytes());
        b.extend(self.verts_bytes());
        b.extend(self.index_bytes());
        b.extend_from_slice(&self.footer());
        b
    }

    /// add `o`'s triangles. False if the part's 16-bit indices would not hold them: nothing changes then.
    pub fn append(&mut self, o: &Mesh) -> bool {
        if self.v.len() + o.v.len() > MAX_VERTS {
            return false;
        }
        let base = self.v.len() as u16;
        self.v.extend_from_slice(&o.v);
        self.t.extend(o.t.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
        self.foot = None;
        true
    }

    /// take out every triangle whose middle is within `r` of a point. Returns how many went.
    pub fn erase(&mut self, x: f32, z: f32, r: f32) -> usize {
        let v = &self.v;
        let before = self.t.len();
        self.t.retain(|t| {
            let c = |k: usize| (v[t[0] as usize].p[k] + v[t[1] as usize].p[k] + v[t[2] as usize].p[k]) / 3.0;
            (c(0) - x).hypot(c(2) - z) > r
        });
        let gone = before - self.t.len();
        if gone > 0 {
            let mut map = vec![u16::MAX; self.v.len()];
            let mut keep = Vec::with_capacity(self.v.len());
            for t in self.t.iter_mut() {
                for i in t.iter_mut() {
                    if map[*i as usize] == u16::MAX {
                        map[*i as usize] = keep.len() as u16;
                        keep.push(self.v[*i as usize]);
                    }
                    *i = map[*i as usize];
                }
            }
            self.v = keep;
            self.foot = None;
        }
        gone
    }
}

/// corner cutting: a line of clicks becomes a road with bends instead of kinks
pub fn smooth(pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut p = pts.to_vec();
    for _ in 0..SMOOTH {
        if p.len() < 3 {
            break;
        }
        let mut q = vec![p[0]];
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            q.push((a.0 * 0.75 + b.0 * 0.25, a.1 * 0.75 + b.1 * 0.25));
            q.push((a.0 * 0.25 + b.0 * 0.75, a.1 * 0.25 + b.1 * 0.75));
        }
        q.push(*p.last().unwrap());
        p = q;
    }
    p
}

/// evenly spaced samples along a polyline
pub fn resample(p: &[(f32, f32)], step: f32) -> Vec<(f32, f32)> {
    let total: f32 = p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
    let n = ((total / step).ceil() as usize).max(1);
    let d = total / n as f32;
    let mut out = vec![p[0]];
    let (mut left, mut i, mut at) = (d, 0, p[0]);
    while out.len() < n && i + 1 < p.len() {
        let b = p[i + 1];
        let len = (b.0 - at.0).hypot(b.1 - at.1);
        if len >= left && len > 0.0 {
            let t = left / len;
            at = (at.0 + (b.0 - at.0) * t, at.1 + (b.1 - at.1) * t);
            out.push(at);
            left = d;
        } else {
            left -= len;
            at = b;
            i += 1;
        }
    }
    out.push(*p.last().unwrap());
    out
}

/// a line beside a centre line, `off` metres to one side: how the editor shows a road before it exists
pub fn parallel(s: &[(f32, f32)], off: f32) -> Vec<(f32, f32)> {
    s.iter().zip(normals(s)).map(|(p, n)| (p.0 + n.0 * off, p.1 + n.1 * off)).collect()
}

fn normals(s: &[(f32, f32)]) -> Vec<(f32, f32)> {
    (0..s.len())
        .map(|i| {
            let (a, b) = (s[i.saturating_sub(1)], s[(i + 1).min(s.len() - 1)]);
            let (dx, dz) = (b.0 - a.0, b.1 - a.1);
            let l = dx.hypot(dz).max(1e-4);
            (dz / l, -dx / l)
        })
        .collect()
}

/// triangles between two rows of a strip, turned the way the shipped roads are
pub(crate) fn strip(m: &mut Mesh, a: &[Vtx], b: &[Vtx]) {
    let base = m.v.len() as u16;
    m.v.extend_from_slice(a);
    m.v.extend_from_slice(b);
    let n = a.len() as u16;
    for c in 0..n - 1 {
        let (p, q, r, s) = (base + c, base + c + 1, base + n + c, base + n + c + 1);
        for t in [[p, r, q], [q, r, s]] {
            let (u, v, w) = (m.v[t[0] as usize].p, m.v[t[1] as usize].p, m.v[t[2] as usize].p);
            let up = (v[0] - u[0]) * (w[2] - u[2]) - (v[2] - u[2]) * (w[0] - u[0]);
            m.t.push(if up > 0.0 { t } else { [t[0], t[2], t[1]] });
        }
    }
}

/// the 4 m cells within `r` of a line
pub fn cells_near(pts: &[(f32, f32)], r: f32) -> Vec<u32> {
    let mut out = std::collections::BTreeSet::new();
    for p in resample(&smooth(pts), STEP_M) {
        let (c0, c1) = (((p.0 - r + 1200.0) * 0.25) as i32, ((p.0 + r + 1200.0) * 0.25) as i32);
        let (r0, r1) = (((1200.0 - p.1 - r) * 0.25) as i32, ((1200.0 - p.1 + r) * 0.25) as i32);
        for row in r0.max(0)..=r1.min(599) {
            for col in c0.max(0)..=c1.min(599) {
                out.insert((row * 600 + col) as u32);
            }
        }
    }
    out.into_iter().collect()
}

/// What placing a road does to the ground: a graded bed, as the shipped map has under its roads. The height along the road is the
/// ground smoothed. Within the road the ground takes that height, over BLEND m beyond it it melts back. `keep` protects cells of
/// existing roads and pavements, whose meshes would not follow. Nothing here ever fills water: stretches where `gap` says there is
/// no road (water, a bridge deck) grade nothing, and a cell under `water` stays as it is whatever is beside it. No cell moves more than
/// `cap`, and none is lowered to within SHORE_CLEAR_M of the water, so a bank can never be cut open and flood.
/// Returns (height cell, old, new); the road ends stay at their own ground level so a road joins what it meets.
pub fn grade(pts: &[(f32, f32)], heights: &[f32], width: f32, water: f32, cap: f32, keep: &dyn Fn(usize) -> bool, gap: &dyn Fn(f32, f32) -> bool) -> Vec<(u32, f32, f32)> {
    const N: usize = 600;
    const WORLD: f32 = 1200.0;
    let at = |x: f32, z: f32| {
        let (fx, fz) = (((x + WORLD) * 0.25).clamp(0.0, 598.999), ((WORLD - z) * 0.25).clamp(0.0, 598.999));
        let (c, r) = (fx as usize, fz as usize);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let h = |r: usize, c: usize| heights[r * N + c];
        (h(r, c) * (1.0 - u) + h(r, c + 1) * u) * (1.0 - v) + (h(r + 1, c) * (1.0 - u) + h(r + 1, c + 1) * u) * v
    };
    let s = resample(&smooth(pts), STEP_M);
    let open: Vec<bool> = s.iter().map(|p| gap(p.0, p.1)).collect();
    let mut prof: Vec<f32> = s.iter().map(|p| at(p.0, p.1)).collect();
    for _ in 0..PROFILE_PASSES {
        let last = prof.clone();
        for i in 1..prof.len().saturating_sub(1) {
            // a sample at the end of a stretch of road keeps its height: the water beyond it says nothing about the road
            if !open[i] && !open[i - 1] && !open[i + 1] {
                prof[i] = (last[i - 1] + last[i] * 2.0 + last[i + 1]) * 0.25;
            }
        }
    }
    let hw = width * 0.5;
    let reach = hw + BLEND;
    let mut best: std::collections::BTreeMap<u32, (f32, f32)> = Default::default();
    for ((p, &h), _) in s.iter().zip(&prof).zip(&open).filter(|(_, &o)| !o) {
        let (c0, c1) = (((p.0 - reach + WORLD) * 0.25).floor() as i32, ((p.0 + reach + WORLD) * 0.25).ceil() as i32);
        let (r0, r1) = (((WORLD - p.1 - reach) * 0.25).floor() as i32, ((WORLD - p.1 + reach) * 0.25).ceil() as i32);
        for r in r0.max(1)..r1.min(N as i32 - 1) {
            for c in c0.max(1)..c1.min(N as i32 - 1) {
                let (x, z) = (-WORLD + c as f32 * 4.0, WORLD - r as f32 * 4.0);
                let d = (x - p.0).hypot(z - p.1);
                if d < reach {
                    let e = best.entry((r * N as i32 + c) as u32).or_insert((d, h));
                    if d < e.0 {
                        *e = (d, h);
                    }
                }
            }
        }
    }
    let mut out = Vec::with_capacity(best.len());
    for (cell, (d, h)) in best {
        if keep(cell as usize) {
            continue;
        }
        let t = if d <= hw { 1.0 } else { 1.0 - (d - hw) / BLEND };
        let t = t * t * (3.0 - 2.0 * t);
        let old = heights[cell as usize];
        if old < water {
            continue;
        }
        let new = (old + (h - old) * t).clamp(old - cap, old + cap);
        if new < old && new < water + SHORE_CLEAR_M {
            continue;
        }
        if (new - old).abs() > 0.005 {
            out.push((cell, old, new));
        }
    }
    out
}

/// The land mesh is 601 x 601 vertices, but the list the game feeds its normal sum (0x0042b660, built in 0x0042faa0) steps 600 per row, so
/// its triangles are sheared by a vertex per row. Shipped lighting comes from those triangles, so a vertex put back must use them too.
pub const LAND_SIDE: usize = 601;
const LAND_STEP: usize = 600;

/// the triangles of that list that hold a vertex, in the game's order of corners
pub fn land_faces(i: usize) -> Vec<[usize; 3]> {
    let w = LAND_STEP;
    let a = |j: usize| [j, j + w, j + 1];
    let b = |j: usize| [j + w + 1, j + 1, j + w];
    let quad = |j: usize| j / w < w;
    let mut out = Vec::with_capacity(6);
    if quad(i) {
        out.push(a(i));
    }
    if i >= w && quad(i - w) {
        out.push(a(i - w));
        out.push(b(i - w));
    }
    if i >= 1 && quad(i - 1) {
        out.push(a(i - 1));
        out.push(b(i - 1));
    }
    if i > w && quad(i - w - 1) {
        out.push(b(i - w - 1));
    }
    out
}

/// a land vertex: height from the grid, the last row and column repeat the one before
pub fn land_y(heights: &[f32], i: usize) -> f32 {
    let (r, c) = (i / LAND_SIDE, i % LAND_SIDE);
    heights[r.min(599) * 600 + c.min(599)]
}

fn land_pos(heights: &[f32], i: usize) -> [f32; 3] {
    let (r, c) = (i / LAND_SIDE, i % LAND_SIDE);
    [c as f32 * 4.0 - 1200.0, land_y(heights, i), 1200.0 - r as f32 * 4.0]
}

/// the normal the game gives a vertex: the sum of its faces' unit normals, normalised
pub fn land_normal(heights: &[f32], i: usize) -> [f32; 3] {
    let mut n = [0.0f32; 3];
    for t in land_faces(i) {
        let (p, q, s) = (land_pos(heights, t[0]), land_pos(heights, t[1]), land_pos(heights, t[2]));
        let (e, f) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [s[0] - p[0], s[1] - p[1], s[2] - p[2]]);
        let m = [e[2] * f[1] - e[1] * f[2], e[0] * f[2] - e[2] * f[0], e[1] * f[0] - e[0] * f[1]];
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        if l > 0.0 {
            n = [n[0] + m[0] / l, n[1] + m[1] / l, n[2] + m[2] / l];
        }
    }
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
    [n[0] / l, n[1] / l, n[2] / l]
}

/// after these height cells moved: the vertices that take a new height, and every vertex whose normal can change. Nothing else is touched.
pub fn land_touched(cells: &[u32]) -> (Vec<usize>, Vec<usize>) {
    let mut moved = std::collections::BTreeSet::new();
    for &c in cells {
        let (r, col) = (c as usize / 600, c as usize % 600);
        moved.insert(r * LAND_SIDE + col);
        if col == 599 {
            moved.insert(r * LAND_SIDE + 600);
        }
        if r == 599 {
            moved.insert(600 * LAND_SIDE + col);
        }
    }
    let mut lit = std::collections::BTreeSet::new();
    for &v in &moved {
        for t in land_faces(v) {
            lit.extend(t);
        }
    }
    (moved.into_iter().collect(), lit.into_iter().filter(|&v| v < LAND_SIDE * LAND_SIDE).collect())
}

/// A stretch of road over water, as a solid thing. A painted road has no collision, and the game draws its water after roads and before
/// objects, so a painted road on water would be under the water's picture: out there the road IS this object, with the road's own
/// cross-section, tiling and texture. A row counts as water if ANY of its columns is: where a shore slopes across the road the middle
/// is on land long before the low lane is, and a car in that lane would sink beside the road. Every column stands on its own bed, and
/// ramps from the bank at most RAMP_PER_ROW, so a shore leaves no lip. Rows of the five top columns + how far along the road the row is.
pub fn slabs(pts: &[(f32, f32)], width: f32, height: &mut dyn FnMut(f32, f32) -> f32, wet: &dyn Fn(f32, f32) -> bool) -> Vec<Vec<([[f32; 3]; 5], f32)>> {
    let mut out = Vec::new();
    if pts.len() < 2 {
        return out;
    }
    let s = resample(&smooth(pts), STEP_M);
    let n = normals(&s);
    let hw = (width * 0.5).max(SHOULDER + 0.5);
    let offs = [-hw, SHOULDER - hw, 0.0, hw - SHOULDER, hw];
    let at = |k: usize, c: usize| (s[k].0 + n[k].0 * offs[c], s[k].1 + n[k].1 * offs[c]);
    let open: Vec<bool> = (0..s.len()).map(|k| (0..5).any(|c| wet(at(k, c).0, at(k, c).1))).collect();
    let mut along = vec![0.0; s.len()];
    for i in 1..s.len() {
        along[i] = along[i - 1] + (s[i].0 - s[i - 1].0).hypot(s[i].1 - s[i - 1].1);
    }
    let mut i = 0;
    while i < s.len() {
        if !open[i] {
            i += 1;
            continue;
        }
        let first = i.saturating_sub(1);
        while i < s.len() && open[i] {
            i += 1;
        }
        let last = i.min(s.len() - 1);
        let mut y: Vec<[f32; 5]> = (first..=last)
            .map(|k| {
                let mut row = [0.0; 5];
                for (c, v) in row.iter_mut().enumerate() {
                    let (x, z) = at(k, c);
                    *v = height(x, z) + LIFT - SLAB_BELOW;
                }
                row
            })
            .collect();
        let m = y.len();
        for c in 0..5 {
            for k in 1..m {
                y[k][c] = y[k][c].max(y[k - 1][c] - RAMP_PER_ROW);
            }
            for k in (0..m - 1).rev() {
                y[k][c] = y[k][c].max(y[k + 1][c] - RAMP_PER_ROW);
            }
        }
        out.push(
            (first..=last)
                .zip(&y)
                .map(|(k, row)| {
                    let mut cols = [[0.0; 3]; 5];
                    for c in 0..5 {
                        let (x, z) = at(k, c);
                        cols[c] = [x, row[c], z];
                    }
                    (cols, along[k])
                })
                .collect(),
        );
    }
    out
}

/// the slab's triangles, in coordinates from `o`: (position, normal, uv) and index triples
pub fn slab_mesh(rows: &[([[f32; 3]; 5], f32)], o: [f32; 3]) -> (Vec<[f32; 8]>, Vec<[u16; 3]>) {
    const U: [f32; 5] = [-U_EDGE, -U_SHOULDER, 0.0, U_SHOULDER, U_EDGE];
    const COLS: u16 = 9;
    let (mut v, mut t) = (Vec::new(), Vec::new());
    for (cols, along) in rows {
        let (a, b) = (cols[0], cols[4]);
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let l = dx.hypot(dz).max(0.01);
        let (nx, nz) = (dx / l, dz / l);
        let vv = along * V_PER_M;
        let at = |p: [f32; 3], d: f32, n: [f32; 3], u: f32| [p[0] - o[0], p[1] - o[1] - d, p[2] - o[2], n[0], n[1], n[2], u, vv];
        v.push(at(a, SLAB_DEPTH, [-nx, 0.0, -nz], -U_EDGE));
        v.push(at(a, 0.0, [-nx, 0.0, -nz], -U_EDGE));
        for (p, u) in cols.iter().zip(U) {
            v.push(at(*p, 0.0, [0.0, 1.0, 0.0], u));
        }
        v.push(at(b, 0.0, [nx, 0.0, nz], U_EDGE));
        v.push(at(b, SLAB_DEPTH, [nx, 0.0, nz], U_EDGE));
    }
    for k in 0..rows.len().saturating_sub(1) as u16 {
        for col in [0, 2, 3, 4, 5, 7] {
            let (p, q, r, s) = (k * COLS + col, k * COLS + col + 1, (k + 1) * COLS + col, (k + 1) * COLS + col + 1);
            t.push([p, q, r]);
            t.push([q, s, r]);
        }
    }
    (v, t)
}

/// A sidewalk along a line of points, cut by map part: (xx, zz, mesh). The shipped cross-section, read off SideWalks.msh: a tiled band
/// (u .25 to .5), a kerb wall down at each edge, and beyond each edge a fade strip (u .755, solid, to u .995, alpha 0) level with the
/// band's top, which is why a shipped sidewalk shows no step. v turns back at every row. uv1 tiles the street dirt by map position.
pub fn walk(pts: &[(f32, f32)], width: f32, height: &mut dyn FnMut(f32, f32) -> f32, gap: &dyn Fn(f32, f32) -> bool, exact: &dyn Fn(f32, f32) -> bool) -> Vec<(i32, i32, Mesh)> {
    let mut out: Vec<(i32, i32, Mesh)> = Vec::new();
    if pts.len() < 2 {
        return out;
    }
    let s = resample(&smooth(pts), STEP_M);
    let nrm = normals(&s);
    let open: Vec<bool> = s.iter().map(|p| gap(p.0, p.1)).collect();
    let hw = width.clamp(WALK_MIN, WALK_MAX) * 0.5;
    let mut rows: Vec<[Vec<Vtx>; 5]> = Vec::with_capacity(s.len());
    for (i, (&c, &n)) in s.iter().zip(&nrm).enumerate() {
        let end = i == 0 || i + 1 == s.len() || open[i - 1] || open[i + 1];
        let odd = i % 2 == 1;
        let top = |d: f32, height: &mut dyn FnMut(f32, f32) -> f32| {
            let (x, z) = (c.0 + n.0 * d, c.1 + n.1 * d);
            let h = if exact(x, z) { height(x, z) } else { [(0.0, 0.0), (CLEAR, 0.0), (-CLEAR, 0.0), (0.0, CLEAR), (0.0, -CLEAR)].iter().fold(f32::MIN, |m, o| m.max(height(x + o.0, z + o.1))) };
            [x, h + WALK_LIFT, z]
        };
        let v = |p: [f32; 3], nv: [f32; 3], a: u32, u: f32, tv: f32| Vtx { p, n: nv, col: (if end { 0 } else { a }) << 24 | WHITE_RGB, uv0: [u, tv], uv1: [p[0] * WALK_UV1, p[2] * WALK_UV1] };
        let up = [0.0, 1.0, 0.0];
        let (band, fade, edge) = if odd { (WALK_V_LOW, WALK_FADE_LOW, WALK_EDGE_LOW) } else { (WALK_V_HIGH, WALK_FADE_HIGH, WALK_EDGE_HIGH) };
        let (pa, pb, pc, pd) = (top(-(hw + WALK_FADE), height), top(-hw, height), top(hw, height), top(hw + WALK_FADE, height));
        let low = |p: [f32; 3]| [p[0], p[1] - WALK_KERB, p[2]];
        let (ln, rn) = ([-n.0 * KERB_NX, KERB_NY, -n.1 * KERB_NX], [n.0 * KERB_NX, KERB_NY, n.1 * KERB_NX]);
        rows.push([
            vec![v(pa, up, 0, WALK_U_EDGE, edge), v(pb, up, ALPHA_SOLID, WALK_U_FADE, fade)],
            vec![v(pb, ln, ALPHA_SOLID, WALK_U_LEFT, band), v(pc, rn, ALPHA_SOLID, WALK_U_RIGHT, band)],
            vec![v(pc, up, ALPHA_SOLID, WALK_U_FADE, fade), v(pd, up, 0, WALK_U_EDGE, edge)],
            vec![v(low(pb), [-n.0, 0.0, -n.1], ALPHA_SOLID, WALK_U_LEFT + WALK_U_KERB, band), v(pb, ln, ALPHA_SOLID, WALK_U_LEFT, band)],
            vec![v(pc, rn, ALPHA_SOLID, WALK_U_RIGHT, band), v(low(pc), [n.0, 0.0, n.1], ALPHA_SOLID, WALK_U_RIGHT - WALK_U_KERB, band)],
        ]);
    }
    for i in 0..s.len() - 1 {
        if open[i] || open[i + 1] {
            continue;
        }
        let (xx, zz) = part_key((s[i].0 + s[i + 1].0) * 0.5, (s[i].1 + s[i + 1].1) * 0.5);
        let slot = match out.iter().position(|o| o.0 == xx && o.1 == zz) {
            Some(k) => k,
            None => {
                out.push((xx, zz, Mesh::default()));
                out.len() - 1
            }
        };
        for k in 0..5 {
            strip(&mut out[slot].2, &rows[i][k], &rows[i + 1][k]);
        }
    }
    for o in &mut out {
        o.2.foot = None;
    }
    out
}

fn part_key(x: f32, z: f32) -> (i32, i32) {
    objfile::part_of(x, z)
}

/// A road along a line of points, cut by map part: (xx, zz, road mesh, lane paint mesh). Where `gap` says there is no road (water, a
/// bridge deck) no piece is made, and the road fades out at each end of the gap the way it fades at its own ends.
pub fn road(pts: &[(f32, f32)], style: Style, width: f32, height: &mut dyn FnMut(f32, f32) -> f32, gap: &dyn Fn(f32, f32) -> bool, exact: &dyn Fn(f32, f32) -> bool) -> Vec<(i32, i32, Mesh, Mesh)> {
    if pts.len() < 2 {
        return Vec::new();
    }
    road_with(&smooth(pts), style, width, height, gap, exact, &Ends::default())
}

// ---- junctions (inv_junction 2026-11-11, player's choice "like the stock city") -----------------------------------------------
// crate::junction decides what each end of a stroke meets; road_with builds it. A free end fades over its last 4 m as always.

/// how a road end meets the roads already there
#[derive(Clone, Default, Debug)]
pub enum End {
    #[default]
    Free,
    /// the end lies on another road: the stretch still over other roads gets rows and columns every junction::DENSE_M, each vertex
    /// the complement of the other roads' opacity (no hole, no double alpha), and the lane paint is cut back like shipped paint
    Tee(Tee),
    /// the stroke goes on from a placed road's end: its first row is that end row, mitred (start only)
    Join(Join),
}

#[derive(Clone, Copy, Debug)]
pub struct Tee {
    /// how far back from the end the road may still lie over other roads
    pub reach: f32,
    /// the junction centre: this stroke's paint is cut back from there (crate::junction::paint_back)
    pub clip_at: (f32, f32),
    /// the half width of the road met, and which way it runs there (None: not known)
    pub hw_cross: f32,
    pub cross: Option<(f32, f32)>,
    /// which way this stroke runs at the junction
    pub along: Option<(f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct Join {
    /// the old road's end row as it now is (mitred, solid), by u -1, -0.7, 0, 0.7, 1
    pub row: Vec<Vtx>,
    /// road metres at that row (its v / V_PER_M), so the texture runs on
    pub along: f32,
    /// that row's number in its stroke, odd or even: the centre dashes keep their 4 m on, 4 m off
    pub phase: usize,
    /// the old road's half width: the new one tapers from it over TAPER_M
    pub hw: f32,
}

#[derive(Default)]
pub struct Ends<'a> {
    pub start: End,
    pub end: End,
    /// the roads that were there before this stroke (Tee ends read their opacity and height)
    pub field: Option<&'a crate::junction::Field>,
}

/// a spliced road's width changes from the old road's to its own over this many metres
pub const TAPER_M: f32 = 8.0;

/// the half width road() gives a road of this width
pub fn half_width(width: f32) -> f32 {
    (width * 0.5).max(SHOULDER + 0.5)
}

/// the same style for the stroke drawn the other way round (its first end is now its last)
pub fn turned(style: Style) -> Style {
    match style {
        Style::Match(a, b) => Style::Match(b, a),
        Style::Fade(base, a, b) => Style::Fade(base, b, a),
        s => s,
    }
}

/// the style starting in `look` (0 dirt .. 255 asphalt: a road it goes on from) and turning into its own over FADE_M; None when it
/// starts in that look already
pub fn starting_from(style: Style, look: f32) -> Option<Style> {
    let l = look.round().clamp(0.0, 255.0) as u8;
    let start = match style {
        Style::Asphalt => 255,
        Style::Dirt => 0,
        Style::Match(a, _) => a,
        Style::Fade(base, a, _) => a.unwrap_or(base),
    };
    if start == l {
        return None;
    }
    Some(match style {
        Style::Asphalt => Style::Fade(255, Some(l), None),
        Style::Dirt => Style::Fade(0, Some(l), None),
        Style::Match(_, b) => Style::Match(l, b),
        Style::Fade(base, _, b) => Style::Fade(base, Some(l), b),
    })
}

/// the centre line road() lays a stroke along: corners rounded, one row every 4 m at most
pub fn centre_line(line: &[(f32, f32)]) -> Vec<(f32, f32)> {
    resample(line, STEP_M)
}

/// a vertex part of the way from `a` to `b` (t 0..1): position, normal, colour channels and both uv
pub fn lerp_vtx(a: &Vtx, b: &Vtx, t: f32) -> Vtx {
    if t <= 0.0 {
        return *a;
    }
    if t >= 1.0 {
        return *b;
    }
    let l = |x: f32, y: f32| x + (y - x) * t;
    let mut n = [l(a.n[0], b.n[0]), l(a.n[1], b.n[1]), l(a.n[2], b.n[2])];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 1e-6 {
        n = [n[0] / len, n[1] / len, n[2] / len];
    }
    let ch = |s: u32| (l(((a.col >> s) & 0xFF) as f32, ((b.col >> s) & 0xFF) as f32).round().clamp(0.0, 255.0) as u32) << s;
    // two placed vertices looking into different reserved spots (a dirt or asphalt corner and the ramp strip, after the look brush):
    // halfway between them in the picture is open map, so the look is blended and looked up in the ramp strip
    let uv1 = if a.uv1 != b.uv1 && placed_look(a.uv1) && placed_look(b.uv1) && (in_corner(a.uv1) || in_corner(b.uv1)) {
        ramp_uv(l(placed_mix(a.uv1), placed_mix(b.uv1)))
    } else {
        [l(a.uv1[0], b.uv1[0]), l(a.uv1[1], b.uv1[1])]
    };
    Vtx {
        p: [l(a.p[0], b.p[0]), l(a.p[1], b.p[1]), l(a.p[2], b.p[2])],
        n,
        col: ch(24) | ch(16) | ch(8) | ch(0),
        uv0: [l(a.uv0[0], b.uv0[0]), l(a.uv0[1], b.uv0[1])],
        uv1,
    }
}

/// a placed vertex looking into the dirt or the asphalt corner of the mask (not the ramp strip)
fn in_corner(uv1: [f32; 2]) -> bool {
    let (x, y) = (uv1[0] * MASK, uv1[1] * MASK);
    (x < 8.0 && y >= MASK - 8.0) || (x >= MASK - 8.0 && y < 8.0)
}

/// where the edge from `out` (outside the circle) to `inp` (inside) crosses the circle, as a share of the way from `out`
fn circle_cross(out: [f32; 3], inp: [f32; 3], cx: f32, cz: f32, r: f64) -> f32 {
    let (fx, fz) = ((out[0] - cx) as f64, (out[2] - cz) as f64);
    let (dx, dz) = ((inp[0] - out[0]) as f64, (inp[2] - out[2]) as f64);
    let qa = dx * dx + dz * dz;
    let qb = 2.0 * (fx * dx + fz * dz);
    let qc = fx * fx + fz * fz - r * r;
    let disc = (qb * qb - 4.0 * qa * qc).max(0.0).sqrt();
    // the way in: the smaller root
    (((-qb - disc) / (2.0 * qa)).clamp(0.0, 1.0)) as f32
}

/// the road surface eraser's soft rim (player 2026-11-19: erasing "just turned into a sawtooth"): the road fades in over this
/// far outside the cut
pub const ERASE_FADE_M: f32 = 1.5;

fn pos_key(p: [f32; 3]) -> (i32, i32, i32) {
    ((p[0] * 1000.0).round() as i32, (p[1] * 1000.0).round() as i32, (p[2] * 1000.0).round() as i32)
}

/// One dab of the road surface eraser, the last of `dabs` (every dab of this stroke so far, centres): everything inside `r` goes,
/// cut exactly along the circle (no sawtooth); with `fade` > 0 a ring of vertices is added at r + fade and every vertex between
/// fades in from the rim, by its distance to the NEAREST dab of the stroke (so a long stroke does not fade an edge again and
/// again). `orig` keeps each vertex's opacity from before this stroke faded it (by position). A faded vertex that had any opacity
/// keeps at least 1: an opacity of 0 on a placed road's crown marks an open road end for the junction code. Returns the
/// triangles cut.
pub fn erase_soft(m: &mut Mesh, dabs: &[(f32, f32)], r: f32, fade: f32, orig: &mut BTreeMap<(i32, i32, i32), u32>) -> usize {
    let Some(&(x, z)) = dabs.last() else { return 0 };
    let n = m.clip_with(x, z, &|_| r);
    if fade <= 0.0 {
        return n;
    }
    let reach = r + fade;
    if !m.v.iter().any(|v| (v.p[0] - x).hypot(v.p[2] - z) < reach) {
        return n;
    }
    m.split_circle(x, z, reach);
    let mut faded = false;
    for v in m.v.iter_mut() {
        if (v.p[0] - x).hypot(v.p[2] - z) >= reach - 1e-4 {
            continue;
        }
        let o = *orig.entry(pos_key(v.p)).or_insert_with(|| alpha_of(v));
        let dmin = dabs.iter().map(|d| (v.p[0] - d.0).hypot(v.p[2] - d.1)).fold(f32::MAX, f32::min);
        let s = ((dmin - r) / fade).clamp(0.0, 1.0);
        let s = s * s * (3.0 - 2.0 * s);
        let mut a = (o as f32 * s).round() as u32;
        if o > 0 {
            a = a.max(1);
        }
        if a != alpha_of(v) {
            *v = with_alpha(v, a);
            faded = true;
        }
    }
    if faded {
        m.foot = None;
    }
    n.max(faded as usize)
}

/// Restore brush (tool 3, player 2026-11-22: shipped asphalt erased by an earlier eraser stroke, "restore shipped road surface"):
/// every FACTORY road triangle the circle (x, z, r) touches comes back whole, and every shipped piece there now that came from one
/// of them goes (erased remnants, the eraser's faded rim, an earlier restore). A piece's parent is the factory triangle it lies in
/// with the texture place it would have there (the eraser makes pieces by blending its parent's corners). Whole triangles, so the
/// restored patch meets the shipped road round it vertex for vertex (a cut along the brush circle left slivers: each side crosses
/// the circle at other points). Every vertex sits at its factory gap over the land as it is now (`h_now` against `h_fac`, the rule
/// shipped roads follow the land by). Placed roads keep every byte. Returns the factory triangles put back (0: no shipped road
/// there, or the part is full; nothing changes then). `roads`: a Roads mesh, where a placed triangle (placed_look) is never
/// taken; SideWalks keep world x/10, z/10 in uv1, which placed_look misreads (a shipped sidewalk at z < 0 "looks placed": the
/// 2026-11-22 test doubled one), so there only the parent test decides: a walkway the player laid never has a factory parent's
/// texture place at all three corners.
pub fn restore_shipped(now: &mut Mesh, fac: &Mesh, h_now: &[f32], h_fac: &[f32], x: f32, z: f32, r: f32) -> usize {
    restore_layer(now, fac, h_now, h_fac, x, z, r, true)
}

/// restore_shipped for a SideWalks mesh
pub fn restore_walks(now: &mut Mesh, fac: &Mesh, h_now: &[f32], h_fac: &[f32], x: f32, z: f32, r: f32) -> usize {
    restore_layer(now, fac, h_now, h_fac, x, z, r, false)
}

#[allow(clippy::too_many_arguments)]
fn restore_layer(now: &mut Mesh, fac: &Mesh, h_now: &[f32], h_fac: &[f32], x: f32, z: f32, r: f32, roads: bool) -> usize {
    let tri = |m: &Mesh, t: &[u16; 3]| [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
    // (barycentric weights of (px, pz) in a triangle, by x / z)
    let bary = |t: &[Vtx; 3], px: f32, pz: f32| -> Option<[f32; 3]> {
        let det = (t[1].p[0] - t[0].p[0]) * (t[2].p[2] - t[0].p[2]) - (t[2].p[0] - t[0].p[0]) * (t[1].p[2] - t[0].p[2]);
        if det.abs() < 1e-9 {
            return None;
        }
        let s = ((px - t[0].p[0]) * (t[2].p[2] - t[0].p[2]) - (t[2].p[0] - t[0].p[0]) * (pz - t[0].p[2])) / det;
        let u = ((t[1].p[0] - t[0].p[0]) * (pz - t[0].p[2]) - (px - t[0].p[0]) * (t[1].p[2] - t[0].p[2])) / det;
        Some([1.0 - s - u, s, u])
    };
    // how far the brush centre is from a triangle (0 inside it)
    let reach = |t: &[Vtx; 3]| -> f32 {
        if bary(t, x, z).is_some_and(|w| w.iter().all(|&c| c >= 0.0)) {
            return 0.0;
        }
        (0..3)
            .map(|k| {
                let (a, b) = (t[k].p, t[(k + 1) % 3].p);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let l2 = dx * dx + dz * dz;
                let s = if l2 > 0.0 { (((x - a[0]) * dx + (z - a[2]) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
                (x - a[0] - dx * s).hypot(z - a[2] - dz * s)
            })
            .fold(f32::MAX, f32::min)
    };
    let picked: Vec<[Vtx; 3]> = fac.t.iter().map(|t| tri(fac, t)).filter(|t| reach(t) < r).collect();
    if picked.is_empty() {
        return 0;
    }
    // is this piece (all three corners) inside that factory triangle, at the texture place the triangle has there?
    let child_of = |piece: &[Vtx; 3], parent: &[Vtx; 3]| {
        piece.iter().all(|v| {
            bary(parent, v.p[0], v.p[2]).is_some_and(|w| {
                w.iter().all(|&c| c >= -1e-3) && (0..2).all(|k| ((0..3).map(|j| w[j] * parent[j].uv0[k]).sum::<f32>() - v.uv0[k]).abs() < 2e-3)
            })
        })
    };
    let gone: Vec<bool> = now
        .t
        .iter()
        .map(|t| {
            let p = tri(now, t);
            !(roads && p.iter().all(|v| placed_look(v.uv1))) && picked.iter().any(|f| child_of(&p, f))
        })
        .collect();
    let mut back = Mesh::default();
    for t in &picked {
        let base = back.v.len() as u16;
        back.v.extend_from_slice(t);
        back.t.push([base, base + 1, base + 2]);
    }
    for v in back.v.iter_mut() {
        let (vx, vz) = (v.p[0], v.p[2]);
        v.p[1] = land_at(h_now, vx, vz) + (v.p[1] - land_at(h_fac, vx, vz));
        v.n = bend(v.n, drape_normal(h_fac, vx, vz, f32::NEG_INFINITY, false), drape_normal(h_now, vx, vz, f32::NEG_INFINITY, false));
    }
    let was = now.clone();
    now.drop_tris(&|k| gone[k]);
    if !now.append(&back) {
        *now = was;
        return 0;
    }
    back.t.len()
}

// ---- the road brush (tool 5, player 2026-11-27 list item 4, modal: look brush + opacity brush + preset tints) --------------------
// Every amount is a TARGET: a dab moves each vertex under it toward it by the brush's weight there (1 in the middle, soft to 0 at the
// rim), so holding still never overshoots and "40 % asphalt" paints exactly 40 %.

/// what a dab does to the road vertices under it
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RoadBrush {
    /// placed roads' look: 0 dirt .. 255 asphalt (shipped roads take the mask picture instead: texpaint)
    Look(f32),
    /// how solid the road is: alpha 1 ..= 255 (a vertex that had any opacity keeps at least 1: 0 on a placed crown marks a road end)
    Opacity(u32),
    /// the vertex colour the road texture is multiplied by: RGB (white = as shipped)
    Tint([u8; 3]),
}

/// the tint presets (name, colour); Original = white, as every shipped road is
pub const TINTS: [(&str, [u8; 3]); 6] = [
    ("Original", [255, 255, 255]),
    ("Dusty", [232, 216, 186]),
    ("Grey", [192, 192, 198]),
    ("Red clay", [214, 152, 118]),
    ("Dark / wet", [138, 136, 140]),
    ("Sandy", [242, 226, 168]),
];

/// the brush's weight at a distance, 1 inside half the radius, smooth to 0 at the rim
pub fn brush_weight(d: f32, r: f32) -> f32 {
    if r <= 0.0 || d >= r {
        return 0.0;
    }
    let t = ((r - d) / (r * 0.5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One dab on a Roads mesh at (x, z), radius r, on the level `y` (vertices more than LEVEL_M above or below are another level: a
/// deck over a street). Look changes only placed vertices (their mix in the ramp strip; their opacity scaled with the look, so an
/// opacity painted before keeps its share); Opacity and Tint change every road vertex. Placed road segments the dab changes are cut
/// into rows BRUSH_ROW_M apart first (refine_under), so a patch fades out softly. Returns the vertices changed (rows added count).
pub fn brush_road(m: &mut Mesh, b: RoadBrush, x: f32, y: f32, z: f32, r: f32) -> usize {
    let added = refine_under(m, b, x, y, z, r);
    added + brush_vertices(m, b, x, y, z, r)
}

/// the dab on the vertices as they are (no rows added). Returns the vertices changed.
pub fn brush_vertices(m: &mut Mesh, b: RoadBrush, x: f32, y: f32, z: f32, r: f32) -> usize {
    let mut n = 0;
    for v in m.v.iter_mut() {
        let w = dab_weight(v, x, y, z, r);
        if w <= 0.0 {
            continue;
        }
        let new = brushed(b, v, w);
        if new != *v {
            *v = new;
            n += 1;
        }
    }
    if n > 0 {
        m.foot = None;
    }
    n
}

/// the dab's weight on a vertex: 0 off the brush or on another level
fn dab_weight(v: &Vtx, x: f32, y: f32, z: f32, r: f32) -> f32 {
    if y.is_finite() && (v.p[1] - y).abs() > crate::grid::LEVEL_M {
        return 0.0;
    }
    brush_weight((v.p[0] - x).hypot(v.p[2] - z), r)
}

/// a vertex after one dab of weight w (the same vertex if the dab does nothing to it)
fn brushed(b: RoadBrush, v: &Vtx, w: f32) -> Vtx {
    let mut v = *v;
    match b {
        RoadBrush::Look(target) => {
            if !placed_look(v.uv1) {
                return v;
            }
            let m0 = placed_mix(v.uv1);
            let m1 = m0 + (target.clamp(0.0, 255.0) - m0) * w;
            if (m1 - m0).abs() < 0.5 {
                return v;
            }
            v.uv1 = ramp_uv(m1);
            let a0 = alpha_of(&v);
            if a0 > 0 {
                let a1 = (a0 as f32 * road_alpha(m1) as f32 / road_alpha(m0) as f32).round().clamp(1.0, 255.0) as u32;
                v = with_alpha(&v, a1);
            }
        }
        RoadBrush::Opacity(target) => {
            let a0 = alpha_of(&v);
            if a0 == 0 {
                return v; // an edge or a road end: stays see-through
            }
            let a1 = (a0 as f32 + (target.clamp(1, 255) as f32 - a0 as f32) * w).round().clamp(1.0, 255.0) as u32;
            v = with_alpha(&v, a1);
        }
        RoadBrush::Tint(c) => {
            let ch = |s: u32, t: u8| {
                let o = ((v.col >> s) & 0xFF) as f32;
                ((o + (t as f32 - o) * w).round().clamp(0.0, 255.0) as u32) << s
            };
            v.col = (v.col & 0xFF00_0000) | ch(16, c[0]) | ch(8, c[1]) | ch(0, c[2]);
        }
    }
    v
}

/// rows at most this far apart where the road brush changes a placed road (player 2026-11-27, modal "Softer look-patch edges": a
/// painted patch fades out over a metre or two instead of in the zig-zag of the road's 4 m rows)
pub const BRUSH_ROW_M: f32 = 1.0;

/// Placed road segments the dab would change are cut into rows BRUSH_ROW_M apart. A plain segment (one strip() call: two rows of the
/// five columns u -1, -0.7, 0, 0.7, 1, eight triangles, sharing no vertex with anything else) becomes several, each again its own
/// two rows and own vertices, so the junction code reads it exactly as before (junction::seg_of: one piece, two rows by v, same
/// columns). Columns are never added (an end row must keep five). Left as they are: segments holding a see-through end row (the
/// junction splice moves end rows by metres: a 1 m segment could fold), junction stretches (finer already), shipped roads, segments
/// the dab does not change. Returns the rows added.
pub fn refine_under(m: &mut Mesh, b: RoadBrush, x: f32, y: f32, z: f32, r: f32) -> usize {
    if m.t.is_empty() {
        return 0;
    }
    let n = m.v.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    for t in &m.t {
        let a = find(&mut parent, t[0] as u32);
        for &k in &t[1..] {
            let c = find(&mut parent, k as u32);
            if a != c {
                parent[c as usize] = a;
            }
        }
    }
    let mut pieces: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (k, t) in m.t.iter().enumerate() {
        pieces.entry(find(&mut parent, t[0] as u32)).or_default().push(k);
    }
    let mut drop = vec![false; m.t.len()];
    let mut add: Vec<(Vec<Vtx>, Vec<Vtx>)> = Vec::new();
    let mut room = MAX_VERTS.saturating_sub(n);
    let mut rows_added = 0;
    for tris in pieces.values() {
        if tris.len() != 8 {
            continue;
        }
        let vs: std::collections::BTreeSet<usize> = tris.iter().flat_map(|&k| m.t[k].iter().map(|&i| i as usize)).collect();
        if vs.len() != 10 {
            continue;
        }
        let v0 = m.v[*vs.iter().next().unwrap()].uv0[1];
        let (mut ra, mut rb): (Vec<usize>, Vec<usize>) = vs.iter().partition(|&&i| (m.v[i].uv0[1] - v0).abs() < 1e-5);
        if ra.len() != 5 || rb.len() != 5 {
            continue;
        }
        // the row strip() was given first (its vertices come first), so the new triangles cut each quad the same way
        if ra[0] > rb[0] {
            core::mem::swap(&mut ra, &mut rb);
        }
        let by_u = |a: &usize, c: &usize| m.v[*a].uv0[0].total_cmp(&m.v[*c].uv0[0]);
        ra.sort_by(by_u);
        rb.sort_by(by_u);
        let (a, c): (Vec<Vtx>, Vec<Vtx>) = (ra.iter().map(|&i| m.v[i]).collect(), rb.iter().map(|&i| m.v[i]).collect());
        if a.iter().zip(&c).any(|(p, q)| (p.uv0[0] - q.uv0[0]).abs() > 1e-4) || a[2].uv0[0].abs() > 1e-4 || !placed_look(a[2].uv1) || !placed_look(c[2].uv1) {
            continue;
        }
        if alpha_of(&a[2]) == 0 || alpha_of(&c[2]) == 0 {
            continue;
        }
        let len = (a[2].p[0] - c[2].p[0]).hypot(a[2].p[2] - c[2].p[2]);
        let k = (len / BRUSH_ROW_M).ceil() as usize;
        if k < 2 || 10 * k > room + 10 {
            continue;
        }
        let rows: Vec<Vec<Vtx>> = (0..=k).map(|j| a.iter().zip(&c).map(|(p, q)| lerp_vtx(p, q, j as f32 / k as f32)).collect()).collect();
        let changes = rows.iter().flatten().any(|v| {
            let w = dab_weight(v, x, y, z, r);
            w > 0.0 && brushed(b, v, w) != *v
        });
        if !changes {
            continue;
        }
        room -= 10 * k - 10;
        for &t in tris {
            drop[t] = true;
        }
        for w in rows.windows(2) {
            add.push((w[0].clone(), w[1].clone()));
        }
        rows_added += k - 1;
    }
    if rows_added == 0 {
        return 0;
    }
    let mut k = 0;
    m.t.retain(|_| {
        let keep = !drop[k];
        k += 1;
        keep
    });
    for (a, c) in &add {
        strip(m, a, c);
    }
    m.compact();
    m.foot = None;
    rows_added
}

/// a vertex's alpha, 0..255
pub fn alpha_of(v: &Vtx) -> u32 {
    v.col >> 24
}

pub fn with_alpha(v: &Vtx, a: u32) -> Vtx {
    Vtx { col: (v.col & 0x00FF_FFFF) | (a.min(255) << 24), ..*v }
}

/// lane paint: is this triangle part of a white line (u 0.05..0.45) or the yellow centre line (0.55..0.95)?
pub fn white_paint(t: &[Vtx; 3]) -> bool {
    (t[0].uv0[0] + t[1].uv0[0] + t[2].uv0[0]) / 3.0 < 0.5
}

impl Mesh {
    /// drop vertices no triangle uses, keeping the order of the rest (so untouched vertices keep their bytes and order)
    pub fn compact(&mut self) -> usize {
        let mut used = vec![false; self.v.len()];
        for t in &self.t {
            for &i in t {
                used[i as usize] = true;
            }
        }
        let gone = used.iter().filter(|u| !**u).count();
        if gone == 0 {
            return 0;
        }
        let mut map = vec![u16::MAX; self.v.len()];
        let mut keep = Vec::with_capacity(self.v.len() - gone);
        for (i, v) in self.v.iter().enumerate() {
            if used[i] {
                map[i] = keep.len() as u16;
                keep.push(*v);
            }
        }
        for t in &mut self.t {
            for i in t.iter_mut() {
                *i = map[*i as usize];
            }
        }
        self.v = keep;
        self.foot = None;
        gone
    }

    /// Lane paint cut back from a junction centre the way shipped paint is: nothing of a white line closer than `r_white`, nothing of
    /// the yellow line closer than `r_yellow`. A triangle across the circle is cut exactly where its edges cross it (a hard cut, as
    /// shipped paint ends); triangles clear of it keep every byte. Returns how many triangles were dropped or cut.
    pub fn clip_disc(&mut self, cx: f32, cz: f32, r_white: f32, r_yellow: f32) -> usize {
        self.clip_with(cx, cz, &|t| if white_paint(t) { r_white } else { r_yellow })
    }

    /// Every triangle crossing the circle split along it into its inside and outside pieces, both kept: a vertex is added exactly
    /// where each edge crosses the circle (shared by both pieces). Triangles clear of it keep every byte. Returns triangles split.
    pub fn split_circle(&mut self, cx: f32, cz: f32, r: f32) -> usize {
        self.split_circle_where(cx, cz, r, &|_| true)
    }

    /// split_circle on the triangles `sel` names (by index) only; the others keep every byte
    pub fn split_circle_where(&mut self, cx: f32, cz: f32, r: f32, sel: &dyn Fn(usize) -> bool) -> usize {
        let r = r as f64;
        let d = |p: [f32; 3]| ((p[0] - cx) as f64).hypot((p[2] - cz) as f64);
        let mut changed = 0;
        let mut tris = Vec::with_capacity(self.t.len() + 8);
        let mut extra: Vec<Vtx> = Vec::new();
        let mut on_edge: BTreeMap<(u16, u16), u32> = BTreeMap::new();
        let base = self.v.len();
        for (k, t) in self.t.iter().enumerate() {
            let vs = [self.v[t[0] as usize], self.v[t[1] as usize], self.v[t[2] as usize]];
            let inside: Vec<bool> = vs.iter().map(|v| d(v.p) < r).collect();
            let n_in = inside.iter().filter(|b| **b).count();
            if n_in == 0 || n_in == 3 || !sel(k) {
                tris.push(*t);
                continue;
            }
            changed += 1;
            let (mut pin, mut pout): (Vec<u32>, Vec<u32>) = (Vec::with_capacity(4), Vec::with_capacity(4));
            for k in 0..3 {
                let (a, b) = (k, (k + 1) % 3);
                if inside[a] { pin.push(t[a] as u32) } else { pout.push(t[a] as u32) }
                if inside[a] != inside[b] {
                    // one vertex per edge, shared by the triangles on both sides of it (worked out from the edge's outside end)
                    let (o, i) = if inside[a] { (b, a) } else { (a, b) };
                    let id = *on_edge.entry((t[o], t[i])).or_insert_with(|| {
                        let s = circle_cross(vs[o].p, vs[i].p, cx, cz, r);
                        extra.push(lerp_vtx(&vs[o], &vs[i], s));
                        (base + extra.len() - 1) as u32
                    });
                    pin.push(id);
                    pout.push(id);
                }
            }
            for poly in [&pin, &pout] {
                for k in 1..poly.len().saturating_sub(1) {
                    tris.push([poly[0] as u16, poly[k] as u16, poly[k + 1] as u16]);
                }
            }
        }
        if changed == 0 || base + extra.len() > MAX_VERTS {
            return 0;
        }
        self.v.extend(extra);
        self.t = tris;
        self.foot = None;
        changed
    }

    /// The triangles `sel` names cut along level lines of a value the vertices carry (`fval`, one per vertex, linear across each
    /// triangle like a road's v; NaN = not on it, that triangle is left alone): every piece with lo < value < hi goes (an infinite
    /// lo / hi: everything on that side goes). With `fade` > 0 each kept side is split again `fade` from its cut and fades out
    /// towards the cut (opacity 1 at it if it had any: 0 marks road ends). Crossing vertices are shared by the triangles on both
    /// sides of an edge; pieces keep their triangle's place in the drawing order; other triangles keep every byte. Returns the
    /// triangles dropped or cut.
    pub fn cut_band(&mut self, sel: &dyn Fn(usize) -> bool, fval: &[f32], lo: f32, hi: f32, fade: f32) -> usize {
        #[derive(Clone, Copy, PartialEq)]
        enum P {
            Orig(u16),
            Edge(u16, u16, u32), // on the original edge (a, b), at the level with these bits
        }
        let base = self.v.len();
        let mut extra: Vec<Vtx> = Vec::new();
        let mut fx: Vec<f32> = Vec::new();
        let mut made: BTreeMap<(u16, u16, u32), u32> = BTreeMap::new();
        let mut tris: Vec<[u16; 3]> = Vec::with_capacity(self.t.len() + 16);
        let mut changed = 0;
        let mut touched: Vec<u32> = Vec::new();
        let v = self.v.clone();
        for (k, t) in self.t.iter().enumerate() {
            let f = [fval[t[0] as usize], fval[t[1] as usize], fval[t[2] as usize]];
            if !sel(k) || f.iter().any(|x| x.is_nan()) || (f.iter().all(|&x| x <= lo) || f.iter().all(|&x| x >= hi)) && (fade <= 0.0 || f.iter().all(|&x| x <= lo - fade || x >= hi + fade)) {
                tris.push(*t);
                continue;
            }
            changed += 1;
            // the value at a polygon point, and the point's vertex number (made once per edge and level)
            let mut id_of = |p: P, extra: &mut Vec<Vtx>, fx: &mut Vec<f32>| -> (u32, f32) {
                match p {
                    P::Orig(i) => (i as u32, fval[i as usize]),
                    P::Edge(a, b, bits) => {
                        let lvl = f32::from_bits(bits);
                        let key = (a.min(b), a.max(b), bits);
                        let id = *made.entry(key).or_insert_with(|| {
                            let (fa, fb) = (fval[key.0 as usize], fval[key.1 as usize]);
                            let s = if (fb - fa).abs() < 1e-12 { 0.0 } else { ((lvl - fa) / (fb - fa)).clamp(0.0, 1.0) };
                            extra.push(lerp_vtx(&v[key.0 as usize], &v[key.1 as usize], s));
                            fx.push(lvl);
                            (base + extra.len() - 1) as u32
                        });
                        (id, lvl)
                    }
                }
            };
            // the original edge under a polygon edge (None: the edge lies along a cut line)
            let under = |p: P, q: P| -> Option<(u16, u16)> {
                match (p, q) {
                    (P::Orig(a), P::Orig(b)) => Some((a, b)),
                    (P::Orig(i), P::Edge(a, b, _)) | (P::Edge(a, b, _), P::Orig(i)) if a == i || b == i => Some((a, b)),
                    (P::Edge(a, b, _), P::Edge(c, d, _)) if (a.min(b), a.max(b)) == (c.min(d), c.max(d)) => Some((a, b)),
                    _ => None,
                }
            };
            let level_of = |p: P| -> f32 {
                match p {
                    P::Orig(i) => fval[i as usize],
                    P::Edge(_, _, bits) => f32::from_bits(bits),
                }
            };
            // keep the part of a polygon with value <= lvl (keep_low) or >= lvl
            let clip = |poly: &[P], lvl: f32, keep_low: bool| -> Vec<P> {
                let inside = |p: P| if keep_low { level_of(p) <= lvl } else { level_of(p) >= lvl };
                let mut out = Vec::with_capacity(poly.len() + 2);
                for i in 0..poly.len() {
                    let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
                    if inside(p) {
                        out.push(p);
                    }
                    if inside(p) != inside(q) {
                        if let Some((a, b)) = under(p, q) {
                            out.push(P::Edge(a, b, lvl.to_bits()));
                        }
                    }
                }
                out
            };
            let tri = [P::Orig(t[0]), P::Orig(t[1]), P::Orig(t[2])];
            let mut pieces: Vec<Vec<P>> = Vec::new();
            if lo.is_finite() {
                let low = clip(&tri, lo, true);
                if fade > 0.0 && low.len() >= 3 {
                    pieces.push(clip(&low, lo - fade, true));
                    pieces.push(clip(&low, lo - fade, false));
                } else {
                    pieces.push(low);
                }
            }
            if hi.is_finite() {
                let high = clip(&tri, hi, false);
                if fade > 0.0 && high.len() >= 3 {
                    pieces.push(clip(&high, hi + fade, true));
                    pieces.push(clip(&high, hi + fade, false));
                } else {
                    pieces.push(high);
                }
            }
            for poly in pieces.into_iter().filter(|p| p.len() >= 3) {
                let ids: Vec<(u32, f32)> = poly.iter().map(|&p| id_of(p, &mut extra, &mut fx)).collect();
                for i in 1..ids.len() - 1 {
                    let (a, b, c) = (ids[0].0, ids[i].0, ids[i + 1].0);
                    if a != b && b != c && a != c {
                        tris.push([a as u16, b as u16, c as u16]);
                    }
                }
                touched.extend(ids.iter().map(|x| x.0));
            }
        }
        if changed == 0 || base + extra.len() > MAX_VERTS {
            return 0;
        }
        self.v.extend(extra);
        let mut all_f: Vec<f32> = fval.to_vec();
        all_f.extend(fx);
        // the fade towards each cut, once per vertex
        if fade > 0.0 {
            touched.sort_unstable();
            touched.dedup();
            for &i in &touched {
                let f = all_f[i as usize];
                let s = if lo.is_finite() && f < lo && f >= lo - fade {
                    Some((lo - f) / fade)
                } else if hi.is_finite() && f > hi && f <= hi + fade {
                    Some((f - hi) / fade)
                } else if (lo.is_finite() && (f - lo).abs() < 1e-6) || (hi.is_finite() && (f - hi).abs() < 1e-6) {
                    Some(0.0)
                } else {
                    None
                };
                if let Some(s) = s {
                    let s = s.clamp(0.0, 1.0);
                    let s = s * s * (3.0 - 2.0 * s);
                    let vtx = &mut self.v[i as usize];
                    let o = alpha_of(vtx);
                    let a = if o > 0 { ((o as f32 * s).round() as u32).max(1) } else { 0 };
                    *vtx = with_alpha(vtx, a);
                }
            }
        }
        self.t = tris;
        self.compact();
        self.foot = None;
        changed
    }

    /// clip_with with a radius of its own for each triangle (0 or less: left alone)
    pub fn clip_with(&mut self, cx: f32, cz: f32, radius: &dyn Fn(&[Vtx; 3]) -> f32) -> usize {
        let d = |p: [f32; 3]| ((p[0] - cx) as f64).hypot((p[2] - cz) as f64);
        let mut changed = 0;
        let mut tris = Vec::with_capacity(self.t.len());
        let mut extra: Vec<Vtx> = Vec::new();
        let mut on_edge: BTreeMap<(u16, u16, u32), u32> = BTreeMap::new();
        let base = self.v.len();
        for t in &self.t {
            let vs = [self.v[t[0] as usize], self.v[t[1] as usize], self.v[t[2] as usize]];
            let r = radius(&vs) as f64;
            if r <= 0.0 {
                tris.push(*t);
                continue;
            }
            let inside: Vec<bool> = vs.iter().map(|v| d(v.p) < r).collect();
            match inside.iter().filter(|b| **b).count() {
                0 => tris.push(*t),
                3 => changed += 1,
                _ => {
                    changed += 1;
                    // Sutherland-Hodgman against the circle: keep the corners outside, add the exact crossings of the cut edges
                    // (one vertex per edge and radius, shared by the triangles on both sides of it)
                    let mut poly: Vec<u32> = Vec::with_capacity(4);
                    for k in 0..3 {
                        let (a, b) = (k, (k + 1) % 3);
                        if !inside[a] {
                            poly.push(t[a] as u32);
                        }
                        if inside[a] != inside[b] {
                            let (o, i) = if inside[a] { (b, a) } else { (a, b) };
                            let id = *on_edge.entry((t[o], t[i], (r as f32).to_bits())).or_insert_with(|| {
                                let s = circle_cross(vs[o].p, vs[i].p, cx, cz, r);
                                extra.push(lerp_vtx(&vs[o], &vs[i], s));
                                (base + extra.len() - 1) as u32
                            });
                            poly.push(id);
                        }
                    }
                    for k in 1..poly.len().saturating_sub(1) {
                        tris.push([poly[0] as u16, poly[k] as u16, poly[k + 1] as u16]);
                    }
                }
            }
        }
        if changed == 0 {
            return 0;
        }
        if base + extra.len() > u16::MAX as usize {
            return 0; // the cut corners would not fit in 16-bit indices: left as it was
        }
        let keep = (self.v.clone(), self.t.clone(), self.foot);
        self.v.extend(extra);
        self.t = tris;
        self.compact();
        if self.v.len() > MAX_VERTS {
            (self.v, self.t, self.foot) = keep;
            return 0;
        }
        self.foot = None;
        changed
    }

    /// take out the triangles `drop` names (by index), and the vertices only they used
    pub fn drop_tris(&mut self, drop: &dyn Fn(usize) -> bool) -> usize {
        let before = self.t.len();
        let mut k = 0;
        self.t.retain(|_| {
            let d = drop(k);
            k += 1;
            !d
        });
        let gone = before - self.t.len();
        if gone > 0 {
            self.compact();
            self.foot = None;
        }
        gone
    }
}

/// strip() for a junction stretch: a triangle whose three corners are all see-through is left out (the other road owns that spot)
pub fn strip_tee(m: &mut Mesh, a: &[Vtx], b: &[Vtx]) {
    let first = m.t.len();
    strip(m, a, b);
    let v = &m.v;
    let mut k = 0;
    m.t.retain(|t| {
        let keep = k < first || t.iter().any(|&i| alpha_of(&v[i as usize]) != 0);
        k += 1;
        keep
    });
}

/// One segment between a plain row (`few`, the five columns u -1, -0.7, 0, 0.7, 1) and a junction stretch's fine row (many: the
/// same columns with more vertices between them, each column of `few` found again in it by its u). Each span is a fan from the
/// plain row, so every vertex of the fine row is a corner of this segment's triangles too. Rows that do not match make a plain strip.
pub fn strip_seam(m: &mut Mesh, few: &[Vtx], many: &[Vtx]) {
    let at: Vec<Option<usize>> = few.iter().map(|f| many.iter().position(|v| v.uv0[0] == f.uv0[0])).collect();
    let ok = at.iter().all(|a| a.is_some()) && at.windows(2).all(|w| w[0] < w[1]) && at.first() == Some(&Some(0)) && at.last() == Some(&Some(many.len() - 1));
    if !ok || few.len() < 2 {
        if few.len() == many.len() {
            strip(m, few, many);
        }
        return;
    }
    let base = m.v.len() as u16;
    m.v.extend_from_slice(few);
    m.v.extend_from_slice(many);
    let (fb, mb) = (base, base + few.len() as u16);
    for c in 0..few.len() - 1 {
        let (i, j) = (at[c].unwrap() as u16, at[c + 1].unwrap() as u16);
        let mut tris: Vec<[u16; 3]> = (i..j).map(|k| [fb + c as u16, mb + k, mb + k + 1]).collect();
        tris.push([fb + c as u16, mb + j, fb + c as u16 + 1]);
        for t in tris {
            let (u, v, w) = (m.v[t[0] as usize].p, m.v[t[1] as usize].p, m.v[t[2] as usize].p);
            let up = (v[0] - u[0]) * (w[2] - u[2]) - (v[2] - u[2]) * (w[0] - u[0]);
            if up.abs() < 1e-9 {
                continue;
            }
            m.t.push(if up > 0.0 { t } else { [t[0], t[2], t[1]] });
        }
    }
}

fn slot_of(out: &mut Vec<(i32, i32, Mesh, Mesh)>, (xx, zz): (i32, i32)) -> usize {
    match out.iter().position(|o| o.0 == xx && o.1 == zz) {
        Some(k) => k,
        None => {
            out.push((xx, zz, Mesh::default(), Mesh::default()));
            out.len() - 1
        }
    }
}

/// road() along a line that is already smoothed (crate::junction cuts a stroke at crossings and calls this for each piece), with
/// what each end meets. Ends::default() is exactly road().
pub fn road_with(line: &[(f32, f32)], style: Style, width: f32, height: &mut dyn FnMut(f32, f32) -> f32, gap: &dyn Fn(f32, f32) -> bool, exact: &dyn Fn(f32, f32) -> bool, ends: &Ends) -> Vec<(i32, i32, Mesh, Mesh)> {
    let mut out: Vec<(i32, i32, Mesh, Mesh)> = Vec::new();
    if line.len() < 2 {
        return out;
    }
    let s = resample(line, STEP_M);
    let mut nrm = normals(&s);
    let join = match &ends.start {
        End::Join(j) if j.row.len() == 5 && j.hw > 0.0 => Some(j),
        _ => None,
    };
    if let Some(j) = join {
        // the mitre: the first row runs along the old end row, so paint offsets scale with it as the road's columns do
        let (c, e) = (j.row[2].p, j.row[4].p);
        nrm[0] = ((e[0] - c[0]) / j.hw, (e[2] - c[2]) / j.hw);
    }
    let height = core::cell::RefCell::new(height);
    let ground = |x: f32, z: f32| (height.borrow_mut())(x, z);
    let hw_new = half_width(width);
    let mut dist = vec![0.0f32; s.len()];
    for i in 1..s.len() {
        dist[i] = dist[i - 1] + (s[i].0 - s[i - 1].0).hypot(s[i].1 - s[i - 1].1);
    }
    let total = dist.last().copied().unwrap_or(0.0);
    let mix = |i: usize| -> Option<f32> {
        match style {
            Style::Match(a, b) => Some(a as f32 + (b as f32 - a as f32) * i as f32 / (s.len() - 1).max(1) as f32),
            Style::Fade(base, a, b) => {
                let ease = |d: f32| {
                    let t = (d / FADE_M).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                let mut m = base as f32;
                if let Some(a) = a {
                    m = a as f32 + (m - a as f32) * ease(dist[i]);
                }
                if let Some(b) = b {
                    m = b as f32 + (m - b as f32) * ease(total - dist[i]);
                }
                Some(m)
            }
            _ => None,
        }
    };
    let row_alpha = |i: usize| match style {
        Style::Asphalt => road_alpha(255.0),
        Style::Dirt => road_alpha(0.0),
        Style::Match(..) | Style::Fade(..) => road_alpha(mix(i).unwrap_or(255.0)),
    };
    let uv1_of = |i: usize| match style {
        Style::Asphalt => ASPHALT_UV,
        Style::Dirt => DIRT_UV,
        Style::Match(..) | Style::Fade(..) => ramp_uv(mix(i).unwrap_or(0.0)),
    };
    let hw_at = |i: usize| match join {
        None => hw_new,
        Some(j) => {
            let t = (dist[i] / TAPER_M).clamp(0.0, 1.0);
            j.hw + (hw_new - j.hw) * (t * t * (3.0 - 2.0 * t))
        }
    };
    let open: Vec<bool> = s.iter().map(|p| gap(p.0, p.1)).collect();
    let mut along = join.map_or(0.0, |j| j.along);
    let phase = join.map_or(0, |j| j.phase);
    let mut rows: Vec<Vec<Vtx>> = Vec::with_capacity(s.len());
    let mut paint: Vec<[Vec<Vtx>; 3]> = Vec::with_capacity(s.len());
    let mut zero: Vec<bool> = Vec::with_capacity(s.len());
    let rgb = if style == Style::Dirt { DIRT_RGB } else { WHITE_RGB };
    for (i, (&c, &n)) in s.iter().zip(&nrm).enumerate() {
        if i > 0 {
            along += (c.0 - s[i - 1].0).hypot(c.1 - s[i - 1].1);
        }
        let hw = hw_at(i);
        let cols = [(-hw, -U_EDGE, 0), (SHOULDER - hw, -U_SHOULDER, ALPHA_ROAD), (0.0, 0.0, ALPHA_ROAD), (hw - SHOULDER, U_SHOULDER, ALPHA_ROAD), (hw, U_EDGE, 0)];
        let lines = [(SHOULDER - hw, LINE_WHITE, U_WHITE, WHITE_V_PER_M), (0.0, LINE_YELLOW, U_YELLOW, YELLOW_V_PER_M), (hw - SHOULDER, LINE_WHITE, U_WHITE, WHITE_V_PER_M)];
        // a spliced first row is no end: the road goes on from the old one there
        let end = (i == 0 && join.is_none()) || i + 1 == s.len() || (i > 0 && open[i - 1]) || open[i + 1];
        zero.push(end);
        // the highest ground around the vertex: over ground that was not graded (beside a shipped road) a vertex on a low
        // spot would let the bump next to it through
        let lift_y = |d: f32, up: f32| {
            let (x, z) = (c.0 + n.0 * d, c.1 + n.1 * d);
            // under water the road lies on the bottom as it is: nothing there was graded, and the highest ground around would lift it
            let h = if exact(x, z) {
                ground(x, z)
            } else {
                [(0.0, 0.0), (CLEAR, 0.0), (-CLEAR, 0.0), (0.0, CLEAR), (0.0, -CLEAR)].iter().fold(f32::MIN, |m, o| m.max(ground(x + o.0, z + o.1)))
            };
            [x, h + up, z]
        };
        // shipped roads carry the slope of the ground in their normals, and the game lights them with it
        let slope = |d: f32| {
            let (x, z) = (c.0 + n.0 * d, c.1 + n.1 * d);
            let (dx, dz) = (ground(x + NORMAL_M, z) - ground(x - NORMAL_M, z), ground(x, z + NORMAL_M) - ground(x, z - NORMAL_M));
            let l = (dx * dx + dz * dz + 4.0 * NORMAL_M * NORMAL_M).sqrt();
            [-dx / l, 2.0 * NORMAL_M / l, -dz / l]
        };
        match join {
            // the old road's end row itself, as solid as this road's first row
            Some(j) if i == 0 => rows.push(j.row.iter().map(|v| Vtx { col: ((if v.uv0[0].abs() > 0.99 { 0 } else { row_alpha(0) }) << 24) | rgb, uv1: uv1_of(0), ..*v }).collect()),
            _ => rows.push(
                cols.iter()
                    .map(|&(d, u, a)| Vtx {
                        p: lift_y(d, LIFT),
                        n: slope(d),
                        col: ((if end || a == 0 { 0 } else { row_alpha(i) }) << 24) | rgb,
                        uv0: [u, along * V_PER_M],
                        uv1: uv1_of(i),
                    })
                    .collect(),
            ),
        }
        paint.push(lines.map(|(d, w, (u0, u1), rate)| {
            [(d - w * 0.5, u0), (d + w * 0.5, u1)]
                .iter()
                .map(|&(o, u)| {
                    // a yellow dash runs v 0 to 4 over its one piece, like every shipped dash; the white lines just keep going
                    let uv = [u, if d == 0.0 { YELLOW_DASH_V * ((i + phase) % 2) as f32 } else { along * rate }];
                    Vtx { p: lift_y(o, LIFT + PAINT_LIFT), n: slope(o), col: ((if end { 0 } else { ALPHA_PAINT }) << 24) | WHITE_RGB, uv0: uv, uv1: uv }
                })
                .collect()
        }));
    }
    let base: Vec<u32> = (0..s.len()).map(|i| row_alpha(i)).collect();
    let tee = |e: &End| match e {
        End::Tee(t) => Some(*t),
        _ => None,
    };
    let (tee_s, tee_e) = (tee(&ends.start), tee(&ends.end));
    // a segment still over the road an end lies on: it is built again finer, with the complement of that road's opacity
    let zone = |i: usize| ends.field.is_some() && (tee_s.is_some_and(|t| dist[i] < t.reach) || tee_e.is_some_and(|t| total - dist[i + 1] < t.reach));
    // the junction stretches first: (first row, last row, its rows built again)
    let mut runs: Vec<(usize, usize, Vec<Vec<Vtx>>)> = Vec::new();
    let mut i = 0;
    while i + 1 < s.len() {
        if open[i] || open[i + 1] || !zone(i) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j + 1 < s.len() && !open[j] && !open[j + 1] && zone(j) {
            j += 1;
        }
        runs.push((i, j, crate::junction::tee_rows(&rows[i..=j], &base[i..=j], &zero[i..=j], ends.field.unwrap())));
        i = j;
    }
    let dense = !runs.is_empty();
    // the rows where a stretch meets the plain road: the plain segment there is joined to the fine row vertex for vertex (no
    // T-junction in the mesh, which the rasterizer could open into single-pixel cracks)
    let mut seam: std::collections::BTreeMap<usize, &Vec<Vtx>> = std::collections::BTreeMap::new();
    for (i, j, fine) in &runs {
        seam.insert(*i, fine.first().unwrap());
        seam.insert(*j, fine.last().unwrap());
        for w in fine.windows(2) {
            let (a, b) = (w[0][w[0].len() / 2].p, w[1][w[1].len() / 2].p);
            let k = slot_of(&mut out, part_key((a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5));
            strip_tee(&mut out[k].2, &w[0], &w[1]);
        }
    }
    for i in 0..s.len() - 1 {
        if open[i] || open[i + 1] {
            continue;
        }
        let slot = slot_of(&mut out, part_key((s[i].0 + s[i + 1].0) * 0.5, (s[i].1 + s[i + 1].1) * 0.5));
        if !zone(i) {
            match (seam.get(&i), seam.get(&(i + 1))) {
                (Some(d), None) => strip_seam(&mut out[slot].2, &rows[i + 1], d),
                (None, Some(d)) => strip_seam(&mut out[slot].2, &rows[i], d),
                _ => strip(&mut out[slot].2, &rows[i], &rows[i + 1]),
            }
        }
        if style == Style::Asphalt || mix(i).is_some_and(|m| m >= PAINTED_FROM) {
            for l in 0..3 {
                // the shipped centre line is 4 m on, 4 m off: one 4 m row painted, one left out. The white edge lines are unbroken.
                if l != YELLOW_LINE || (i + phase) % 2 == 0 {
                    strip(&mut out[slot].3, &paint[i][l], &paint[i + 1][l]);
                }
            }
        }
    }
    if dense {
        for o in &mut out {
            o.2.compact();
        }
    }
    // the paint stops short of the junction, like shipped paint
    for t in [tee_s, tee_e].into_iter().flatten() {
        for o in &mut out {
            o.3.clip_with(t.clip_at.0, t.clip_at.1, &|tri| crate::junction::paint_back(t.clip_at, t.along, t.cross, t.hw_cross, tri));
        }
    }
    out.retain(|o| !o.2.t.is_empty() || !o.3.t.is_empty());
    for o in &mut out {
        o.2.foot = None;
        o.3.foot = None;
    }
    out
}

// ---- the land moved (tool 8): what lies on it follows -------------------------------------------------------------------------
// Player 2026-11-12: every road follows the land, shipped and placed, its paint and the sidewalks; only bridge decks stay.
// Measured on the shipped map (inv_terrain t8): shipped Roads sit 0..0.2 over the land, RoadsSectoring 0.1..0.2, SideWalks tops
// exactly +0.10 and kerb feet exactly -0.10: a pure offset, so they move by the land's change (the delta rule). A placed road was
// built by road() as the highest ground within 1 m + 0.2 (277 of 277 crown rows): it is laid again by that same rule (the build
// rule), which is what makes it smooth on smoothed land; the delta rule would keep its old bumps (s1_follow).
// Every result is worked out from the stroke's first mesh and first land, so nothing adds up over a stroke.

/// how far round the changed height samples a road vertex can feel them: 4 m of land triangle, plus the 3 m of a placed vertex's
/// normal (its 1 m CLEAR is inside that), plus a metre to spare
pub const FOLLOW_REACH_M: f32 = 8.0;

/// a change of the land, for the road meshes lying on it
pub struct LandChange<'a> {
    /// the heights when the stroke began, and now (crate::terrain layout)
    pub old: &'a [f32],
    pub new: &'a [f32],
    /// the water level: a placed road on a slab over open water stays on the slab
    pub water: f32,
    /// a bridge deck: a road point lying on one (x, y, z) does not move
    pub fixed: &'a dyn Fn(f32, f32, f32) -> bool,
    /// (x0, z0, x1, z1): only vertices inside can feel the change (the changed samples' box grown by FOLLOW_REACH_M)
    pub area: (f32, f32, f32, f32),
}

impl LandChange<'_> {
    fn inside(&self, x: f32, z: f32) -> bool {
        x >= self.area.0 && x <= self.area.2 && z >= self.area.1 && z <= self.area.3
    }

    fn moves(&self, p: [f32; 3]) -> bool {
        self.inside(p[0], p[2]) && !(self.fixed)(p[0], p[1], p[2])
    }

    /// the change of the land as the game draws it, at a point
    fn delta(&self, x: f32, z: f32) -> f32 {
        land_at(self.new, x, z) - land_at(self.old, x, z)
    }
}

/// what road() lays a road on: the ground, or a slab a little over the water ("solid on water", bridgetool::road_bed)
fn bed(h: &[f32], x: f32, z: f32, water: f32, slab: bool) -> f32 {
    let g = crate::terrain::height(h, x, z);
    if slab {
        g.max(water + FLOAT)
    } else {
        g
    }
}

/// the height road() gives a vertex at (x, z) `lift` over its bed: the highest bed at the point and 1 m round it, except on the
/// bottom of open water, where it lies on the bottom as it is (roadtool::add_road's `exact`)
pub fn drape(h: &[f32], x: f32, z: f32, lift: f32, water: f32, slab: bool) -> f32 {
    let g = if !slab && crate::terrain::height(h, x, z) < water {
        bed(h, x, z, water, slab)
    } else {
        [(0.0, 0.0), (CLEAR, 0.0), (-CLEAR, 0.0), (0.0, CLEAR), (0.0, -CLEAR)].iter().fold(f32::MIN, |m, o| m.max(bed(h, x + o.0, z + o.1, water, slab)))
    };
    g + lift
}

/// the normal road() gives a vertex at (x, z): the slope of its bed over NORMAL_M each way
pub fn drape_normal(h: &[f32], x: f32, z: f32, water: f32, slab: bool) -> [f32; 3] {
    let g = |x: f32, z: f32| bed(h, x, z, water, slab);
    let (dx, dz) = (g(x + NORMAL_M, z) - g(x - NORMAL_M, z), g(x, z + NORMAL_M) - g(x, z - NORMAL_M));
    let l = (dx * dx + dz * dz + 4.0 * NORMAL_M * NORMAL_M).sqrt();
    [-dx / l, 2.0 * NORMAL_M / l, -dz / l]
}

/// a placed vertex built on a slab over open water: its height is the slab's, far over the bottom
fn on_slab(old: &[f32], p: [f32; 3], lift: f32, water: f32) -> bool {
    crate::terrain::height(old, p[0], p[2]) < water && p[1] >= water + FLOAT + lift - 0.02
}

/// a shipped normal turns as much as the ground's slope turned under it, and keeps whatever the developer gave it beyond that.
/// Walls (kerbs, normal mostly sideways) keep theirs.
fn bend(n: [f32; 3], was: [f32; 3], now: [f32; 3]) -> [f32; 3] {
    if was == now || n[1] <= 0.5 {
        return n;
    }
    let m = [n[0] + now[0] - was[0], n[1] + now[1] - was[1], n[2] + now[2] - was[2]];
    let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
    if l < 1e-6 {
        n
    } else {
        [m[0] / l, m[1] / l, m[2] / l]
    }
}

impl Mesh {
    /// the triangles that reach into a box, in drawing order
    fn tris_in(&self, area: (f32, f32, f32, f32)) -> Vec<usize> {
        (0..self.t.len())
            .filter(|&k| {
                let t = self.t[k];
                let xs = t.map(|i| self.v[i as usize].p[0]);
                let zs = t.map(|i| self.v[i as usize].p[2]);
                xs.iter().cloned().fold(f32::MIN, f32::max) >= area.0
                    && xs.iter().cloned().fold(f32::MAX, f32::min) <= area.2
                    && zs.iter().cloned().fold(f32::MIN, f32::max) >= area.1
                    && zs.iter().cloned().fold(f32::MAX, f32::min) <= area.3
            })
            .collect()
    }

    /// the newest of these triangles under a point seen from above, and the surface's height there (as y_at)
    fn tri_at(&self, list: &[usize], x: f32, z: f32) -> Option<(usize, f32)> {
        let mut out = None;
        for &k in list {
            if let Some(y) = self.y_on(k, x, z) {
                out = Some((k, y));
            }
        }
        out
    }

    /// the triangles reaching into a box, filed by BUCKET_M squares so a point only looks at its own square's (each list stays in
    /// drawing order, so the newest one still wins)
    fn buckets(&self, area: (f32, f32, f32, f32)) -> Buckets {
        let side = |a: f32, b: f32| (((b - a) / BUCKET_M).ceil().max(1.0) as usize).min(BUCKETS_MAX);
        let (w, h) = (side(area.0, area.2), side(area.1, area.3));
        let mut cells = vec![Vec::new(); w * h];
        let at = |v: f32, a: f32, n: usize| (((v - a) / BUCKET_M).floor().max(0.0) as usize).min(n - 1);
        for k in self.tris_in(area) {
            let t = self.t[k];
            let xs = t.map(|i| self.v[i as usize].p[0]);
            let zs = t.map(|i| self.v[i as usize].p[2]);
            let (c0, c1) = (at(xs.iter().cloned().fold(f32::MAX, f32::min), area.0, w), at(xs.iter().cloned().fold(f32::MIN, f32::max), area.0, w));
            let (r0, r1) = (at(zs.iter().cloned().fold(f32::MAX, f32::min), area.1, h), at(zs.iter().cloned().fold(f32::MIN, f32::max), area.1, h));
            for r in r0..=r1 {
                for c in c0..=c1 {
                    cells[r * w + c].push(k);
                }
            }
        }
        Buckets { x0: area.0, z0: area.1, w, h, cells }
    }

    /// the height of one triangle at a point seen from above, if the point is on it
    fn y_on(&self, k: usize, x: f32, z: f32) -> Option<f32> {
        let t = self.t[k];
        let [a, b, c] = [self.v[t[0] as usize].p, self.v[t[1] as usize].p, self.v[t[2] as usize].p];
        let (ax, az, bx, bz) = (b[0] - a[0], b[2] - a[2], c[0] - a[0], c[2] - a[2]);
        let det = ax * bz - bx * az;
        if det.abs() < 1e-6 {
            return None;
        }
        let (px, pz) = (x - a[0], z - a[2]);
        let (s, u) = ((px * bz - bx * pz) / det, (ax * pz - px * az) / det);
        (s >= -1e-4 && u >= -1e-4 && s + u <= 1.0001).then(|| a[1] + (b[1] - a[1]) * s + (c[1] - a[1]) * u)
    }

    fn placed_tri(&self, k: usize) -> bool {
        self.t[k].iter().all(|&i| placed_look(self.v[i as usize].uv1))
    }
}

/// One part's Roads after the land changed, from the stroke's first mesh `base`: placed vertices laid again exactly as road() lays
/// them (build rule), shipped ones moved with the land so their gap over it stays (delta rule), then the triangles with a moved
/// corner seated on the new land: placed ones SEAT_CLEAR over it like add_road, shipped ones only where the land comes more than
/// SINK_MIN through (shipped roads touch their land by a few cm here and there, and that stays as shipped).
/// Returns (laid, before seating), (seated = the result), vertices moved.
pub fn roads_follow(base: &Mesh, c: &LandChange) -> (Mesh, Mesh, usize) {
    roads_follow_from(base, c, None)
}

/// a shipped road vertex's factory twin: same spot, same texture place
fn twin_key(v: &Vtx) -> (i32, i32, i32, i32) {
    ((v.p[0] * 100.0).round() as i32, (v.p[2] * 100.0).round() as i32, (v.uv0[0] * 1000.0).round() as i32, (v.uv0[1] * 1000.0).round() as i32)
}

/// roads_follow, STATELESS (player 2026-11-19: road surfaces up to 15 m over the land after rough edits, never coming back down -
/// the old rule moved shipped vertices by each stroke's land change and seats only ever lifted, so lifts piled up): every vertex
/// the change reaches is laid again from the land as it is NOW - a placed one by the build rule, a shipped one at its FACTORY gap
/// over the land (`fac`: the part's factory Roads and the factory land; its twin found by spot and texture place, a vertex the
/// eraser made takes the factory surface under it) - and every triangle with such a corner is seated afresh. Without `fac`,
/// shipped vertices keep the delta rule. With old == new it repairs: floating roads come down onto their land.
pub fn roads_follow_from(base: &Mesh, c: &LandChange, fac: Option<(&Mesh, &[f32])>) -> (Mesh, Mesh, usize) {
    let mut m = base.clone();
    let mut redone = vec![false; m.v.len()];
    let twins: BTreeMap<(i32, i32, i32, i32), usize> = fac.map_or_else(BTreeMap::new, |(fm, _)| fm.v.iter().enumerate().map(|(i, v)| (twin_key(v), i)).collect());
    let mut twin_of: Vec<Option<usize>> = vec![None; m.v.len()];
    for (k, v) in m.v.iter_mut().enumerate() {
        if !c.moves(v.p) {
            continue;
        }
        redone[k] = true;
        let (x, z) = (v.p[0], v.p[2]);
        if placed_look(v.uv1) {
            let slab = on_slab(c.old, v.p, LIFT, c.water);
            v.p[1] = drape(c.new, x, z, LIFT, c.water, slab);
            v.n = drape_normal(c.new, x, z, c.water, slab);
            continue;
        }
        let now_slope = drape_normal(c.new, x, z, c.water, false);
        match fac {
            Some((fm, fland)) => {
                let fac_slope = drape_normal(fland, x, z, c.water, false);
                if let Some(&i) = twins.get(&twin_key(v)) {
                    let w = fm.v[i];
                    twin_of[k] = Some(i);
                    v.p[1] = land_at(c.new, x, z) + (w.p[1] - land_at(fland, x, z));
                    v.n = bend(w.n, fac_slope, now_slope);
                } else if let Some(fy) = fm.y_at(x, z) {
                    v.p[1] = land_at(c.new, x, z) + (fy - land_at(fland, x, z));
                    v.n = bend(v.n, drape_normal(c.old, x, z, c.water, false), now_slope);
                } else {
                    v.p[1] += c.delta(x, z);
                    v.n = bend(v.n, drape_normal(c.old, x, z, c.water, false), now_slope);
                }
            }
            None => {
                v.p[1] += c.delta(x, z);
                v.n = bend(v.n, drape_normal(c.old, x, z, c.water, false), now_slope);
            }
        }
    }
    if !redone.iter().any(|&b| b) {
        return (m.clone(), m, 0);
    }
    m.foot = None;
    let laid = m.clone();
    let land = |x: f32, z: f32| land_at(c.new, x, z);
    let touched: Vec<bool> = m.t.iter().map(|t| t.iter().any(|&i| redone[i as usize])).collect();
    let placed: Vec<bool> = (0..m.t.len()).map(|k| m.placed_tri(k)).collect();
    let lock: Vec<bool> = m.v.iter().map(|v| (c.fixed)(v.p[0], v.p[1], v.p[2])).collect();
    m.seat_each(&land, SEAT_CLEAR, &|_| 0.0, &|k| touched[k] && placed[k], &|i| lock[i]);
    // a shipped triangle the land came through in the factory (its few-cm touches) is lifted only if the land now comes through
    // further than that, so land raised evenly under a shipped road keeps every vertex's offset. Measured on the factory triangle
    // when all three corners have twins, else on the stroke's first mesh
    let old_land = |x: f32, z: f32| land_at(c.old, x, z);
    let was: Vec<f32> = (0..m.t.len())
        .map(|k| {
            if !touched[k] || placed[k] {
                return 0.0;
            }
            let t = m.t[k];
            match (fac, t.map(|i| twin_of[i as usize])) {
                (Some((fm, fland)), [Some(a), Some(b), Some(cc)]) => {
                    let tri = Mesh { v: vec![fm.v[a], fm.v[b], fm.v[cc]], t: vec![[0, 1, 2]], foot: None };
                    tri.lack(0, &|x, z| land_at(fland, x, z), 0.0)
                }
                _ => base.lack(k, &old_land, 0.0),
            }
        })
        .collect();
    m.seat_each(&land, 0.0, &|k| SINK_MIN.max(was[k] + SINK_SLACK), &|k| touched[k] && !placed[k], &|i| lock[i]);
    let n = m.v.iter().zip(&base.v).filter(|(a, b)| a.p != b.p || a.n != b.n).count();
    if n == 0 {
        // laid again to the very same values: the mesh as it was, its shipped footer and bytes too
        return (laid, base.clone(), 0);
    }
    (laid, m, n)
}

/// float noise allowed on top of a shipped triangle's old touch before it counts as the land coming through further
const SINK_SLACK: f32 = 0.002;

const BUCKET_M: f32 = 8.0;
/// the map is 2400 m (300 squares); a box wider than this piles the rest into its last square, which still finds them
const BUCKETS_MAX: usize = 400;

struct Buckets {
    x0: f32,
    z0: f32,
    w: usize,
    h: usize,
    cells: Vec<Vec<usize>>,
}

impl Buckets {
    fn at(&self, x: f32, z: f32) -> &[usize] {
        let c = ((x - self.x0) / BUCKET_M).floor();
        let r = ((z - self.z0) / BUCKET_M).floor();
        // a point past the last square (BUCKETS_MAX cut the box short) belongs to the last one, which holds everything there
        let (c, r) = ((c.max(0.0) as usize).min(self.w - 1), (r.max(0.0) as usize).min(self.h - 1));
        &self.cells[r * self.w + c]
    }
}

/// One part's lane paint after its Roads followed the land (`before` = the stroke's first Roads, `laid` and `after` from
/// roads_follow). Paint on a placed road is laid again as road() lays it (PAINT_LIFT over the road's rule) plus whatever the seat
/// lifted the road under it, as add_road does; paint on a shipped road moves with the road under it, up or down; paint with no road
/// under it moves with the land. Returns the paint and the vertices moved.
pub fn paint_follow(base: &Mesh, before: &Mesh, laid: &Mesh, after: &Mesh, c: &LandChange) -> (Mesh, usize) {
    let mut m = base.clone();
    let grid = before.buckets(c.area);
    let lift = LIFT + PAINT_LIFT;
    let mut n = 0;
    for v in m.v.iter_mut() {
        if !c.moves(v.p) {
            continue;
        }
        let (x, z) = (v.p[0], v.p[2]);
        let (s0, s1) = (drape_normal(c.old, x, z, c.water, false), drape_normal(c.new, x, z, c.water, false));
        match before.tri_at(grid.at(x, z), x, z) {
            Some((k, yb)) if before.placed_tri(k) => {
                let ya = after.y_on(k, x, z).unwrap_or(yb);
                let seat = ya - laid.y_on(k, x, z).unwrap_or(ya);
                let slab = on_slab(c.old, v.p, lift, c.water);
                let (y0, y1) = (drape(c.old, x, z, lift, c.water, slab), drape(c.new, x, z, lift, c.water, slab));
                let (n0, n1) = (drape_normal(c.old, x, z, c.water, slab), drape_normal(c.new, x, z, c.water, slab));
                if ya != yb || y0 != y1 || n0 != n1 {
                    v.p[1] = y1 + seat;
                    v.n = n1;
                    n += 1;
                }
            }
            Some((k, yb)) => {
                let d = after.y_on(k, x, z).unwrap_or(yb) - yb;
                if d != 0.0 || s0 != s1 {
                    v.p[1] += d;
                    v.n = bend(v.n, s0, s1);
                    n += 1;
                }
            }
            None => {
                let d = c.delta(x, z);
                if d != 0.0 || s0 != s1 {
                    v.p[1] += d;
                    v.n = bend(v.n, s0, s1);
                    n += 1;
                }
            }
        }
    }
    if n > 0 {
        m.foot = None;
    }
    (m, n)
}

/// One part's sidewalks after the land changed: every vertex keeps its height over the land (tops +0.10, kerb feet -0.10 as
/// shipped). Placed and shipped sidewalks cannot be told apart, so both follow this way. Returns the mesh and the vertices moved.
pub fn walks_follow(base: &Mesh, c: &LandChange) -> (Mesh, usize) {
    let mut m = base.clone();
    let mut moved = vec![false; m.v.len()];
    for (k, v) in m.v.iter_mut().enumerate() {
        if !c.moves(v.p) {
            continue;
        }
        let (x, z) = (v.p[0], v.p[2]);
        let d = c.delta(x, z);
        let (s0, s1) = (drape_normal(c.old, x, z, c.water, false), drape_normal(c.new, x, z, c.water, false));
        if d != 0.0 || s0 != s1 {
            v.p[1] += d;
            v.n = bend(v.n, s0, s1);
            moved[k] = true;
        }
    }
    let n = moved.iter().filter(|&&b| b).count();
    if n == 0 {
        return (m, 0);
    }
    m.foot = None;
    // Live 2026-11-12 (tlive t1_raised): a bump raised between two sidewalk corners (about 4 m apart) came up through the band and
    // its fade strips, a row of jagged notches along the edge. So, as for shipped roads: a flat triangle (tops and fade strips; the
    // kerb faces dip 0.10 into the ground on purpose and are left) with a moved corner is lifted where the land now comes through
    // further than it did at the stroke's start.
    let land = |x: f32, z: f32| land_at(c.new, x, z);
    let old_land = |x: f32, z: f32| land_at(c.old, x, z);
    let flat: Vec<bool> = m.t.iter().map(|t| t.iter().all(|&i| m.v[i as usize].n[1] >= 0.5)).collect();
    let touched: Vec<bool> = m.t.iter().map(|t| t.iter().any(|&i| moved[i as usize])).collect();
    let was: Vec<f32> = (0..m.t.len()).map(|k| if touched[k] && flat[k] { base.lack(k, &old_land, 0.0) } else { 0.0 }).collect();
    let lock: Vec<bool> = m.v.iter().map(|v| (c.fixed)(v.p[0], v.p[1], v.p[2])).collect();
    m.seat_each(&land, 0.0, &|k| SINK_MIN.max(was[k] + SINK_SLACK), &|k| touched[k] && flat[k], &|i| lock[i]);
    (m, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak;

    const DATA: &str = r"D:\Projects Overflow\City Racing Editor\Data";

    fn flat(_: f32, _: f32) -> f32 {
        10.0
    }

    fn no_gap(_: f32, _: f32) -> bool {
        false
    }

    #[test]
    fn a_dirt_road_fades_into_the_asphalt_it_ends_on_and_stays_dirt_between() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Fade(0, None, Some(255)), 12.0, &mut flat, &no_gap, &no_gap);
        let r = &out[0].2;
        let at = |x: f32| r.v.iter().filter(|v| (v.p[0] - x).abs() < 2.1 && v.p[2].abs() < 0.1).map(|v| v.uv1).next().unwrap();
        assert_eq!(at(0.0), ramp_uv(0.0));
        assert_eq!(at(60.0), ramp_uv(0.0));
        assert_eq!(at(100.0), ramp_uv(255.0));
        let mid = at(88.0)[0];
        assert!(mid > ramp_uv(0.0)[0] && mid < ramp_uv(255.0)[0]);
        // paint (lane lines) only where it has become asphalt
        assert!(out[0].3.v.iter().all(|v| v.p[0] > 100.0 - FADE_M));
    }

    #[test]
    fn a_seated_road_has_no_land_over_it_and_flat_land_moves_nothing() {
        // a bump between two vertex rows, under the middle of the road
        let land = |x: f32, z: f32| if (x - 42.0).abs() < 2.0 && z.abs() < 2.0 { 10.6 } else { 10.0 }; // the road lies at 10.2
        let mut r = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Dirt, 12.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        let before = r.clone();
        assert!(r.seat(&|x, z| land(x, z), SEAT_CLEAR, 0.0) > 0);
        for t in &r.t {
            let [a, b, c] = [r.v[t[0] as usize], r.v[t[1] as usize], r.v[t[2] as usize]];
            for (s0, s1, s2) in [(1.0f32 / 3.0, 1.0 / 3.0, 1.0 / 3.0), (1.0, 0.0, 0.0), (0.5, 0.5, 0.0)] {
                let al = ((a.col >> 24) as f32 * s0 + (b.col >> 24) as f32 * s1 + (c.col >> 24) as f32 * s2) / 255.0;
                let p = |k: usize| a.p[k] * s0 + b.p[k] * s1 + c.p[k] * s2;
                assert!(al < 0.5 || p(1) >= land(p(0), p(2)) + SEAT_CLEAR - 1e-3);
            }
        }
        // far from the bump nothing moved
        assert!(r.v.iter().zip(&before.v).filter(|(a, _)| a.p[0] < 20.0).all(|(a, b)| a.p[1] == b.p[1]));
        let mut f = before.clone();
        assert_eq!(f.seat(&|_, _| 10.0, SEAT_CLEAR, 0.0), 0);
        assert_eq!(f, before);
    }

    #[test]
    fn new_dirt_is_as_see_through_as_shipped_dirt_and_asphalt_stays_solid() {
        let d = road(&[(0.0, 0.0), (60.0, 0.0)], Style::Dirt, 12.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        assert!(d.v.iter().all(|v| v.col >> 24 == 0 || v.col >> 24 == ALPHA_DIRT));
        let a = road(&[(0.0, 0.0), (60.0, 0.0)], Style::Asphalt, 12.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        assert!(a.v.iter().all(|v| v.col >> 24 == 0 || v.col >> 24 == road_alpha(255.0)));
        assert_eq!(road_alpha(255.0), ALPHA_ROAD);
        // an old placed dirt road (251) is given 202; a shipped vertex is never touched
        let mut old = d.clone();
        for v in &mut old.v {
            if v.col >> 24 != 0 {
                v.col = (v.col & 0xFF_FFFF) | (ALPHA_ROAD << 24);
            }
        }
        assert!(old.placed_opacity() > 0);
        assert_eq!(old, d);
        let mut shipped = d.clone();
        for v in &mut shipped.v {
            v.uv1 = [0.5, 0.5];
        }
        let keep = shipped.clone();
        assert_eq!(shipped.placed_opacity(), 0);
        assert_eq!(shipped, keep);
        assert!(placed_look(DIRT_UV) && placed_look(ASPHALT_UV) && placed_look(ramp_uv(100.0)) && !placed_look([0.5, 0.5]));
        assert!((placed_mix(ramp_uv(100.0)) - 100.0).abs() < 4.5);
    }

    #[test]
    fn paint_rises_with_the_road_under_it_and_the_repair_skips_shipped_triangles() {
        let land = |x: f32, z: f32| if (x - 42.0).abs() < 2.0 && z.abs() < 2.0 { 10.6 } else { 10.0 };
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Asphalt, 14.0, &mut flat, &no_gap, &no_gap);
        let (before, mut paint) = (out[0].2.clone(), out[0].3.clone());
        let mut after = before.clone();
        after.seat(&|x, z| land(x, z), SEAT_CLEAR, 0.0);
        let p0 = paint.clone();
        assert!(paint.follow(&before, &after) > 0);
        for (v, o) in paint.v.iter().zip(&p0.v) {
            let lift = after.y_at(o.p[0], o.p[2]).unwrap() - before.y_at(o.p[0], o.p[2]).unwrap();
            assert!((v.p[1] - o.p[1] - lift).abs() < 1e-4);
        }
        // the same road as if shipped: the repair's filter leaves it alone
        let mut shipped = before.clone();
        assert_eq!(shipped.seat_where(&|x, z| land(x, z), SEAT_CLEAR, 0.0, &|v| placed_look(v.uv1) && false), 0);
        assert_eq!(shipped, before);
    }

    #[test]
    fn land_pushed_up_through_a_shipped_road_goes_back_under_it() {
        let mut r = road(&[(0.0, 0.0), (60.0, 0.0)], Style::Dirt, 12.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        for v in &mut r.v {
            v.uv1 = [0.5, 0.5]; // as if shipped
        }
        let mut h = vec![10.0f32; 600 * 600];
        let bump = crate::terrain::nearest(32.0, 0.0);
        h[bump] = 10.5; // came up through the road (10.2)
        let ch = r.sink_land(&h, None);
        assert!(ch.iter().any(|&(i, y)| i == bump && (y - (10.2 - SHIPPED_GAP)).abs() < 1e-3), "{ch:?}");
        assert!(ch.iter().all(|&(_, y)| (y - (10.2 - SHIPPED_GAP)).abs() < 1e-3));
        // with the factory map: exactly back to it, nothing under it
        let factory = vec![10.0f32; 600 * 600];
        let back = r.sink_land(&h, Some(&factory));
        assert!(back.iter().any(|&(i, _)| i == bump) && back.iter().all(|&(i, y)| y == factory[i]));
        // land already under the road: nothing
        assert!(r.sink_land(&vec![10.0f32; 600 * 600], None).is_empty());
        // a placed road is never a reason to lower land: it is lifted instead
        let placed = road(&[(0.0, 0.0), (60.0, 0.0)], Style::Dirt, 12.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        assert!(placed.sink_land(&h, None).is_empty());
    }

    #[test]
    fn the_land_is_the_games_two_triangles() {
        let mut h = vec![0.0f32; 600 * 600];
        h[300 * 600 + 301] = 4.0; // (r 300, c 301): on the split
        let (x, z) = (301.0 * 4.0 - 1200.0, 1200.0 - 300.0 * 4.0);
        assert_eq!(land_at(&h, x, z), 4.0);
        // the square's middle lies on the split from (r+1, c) to (r, c+1): half of 4. A bilinear blend would say 1
        assert!((land_at(&h, x - 2.0, z - 2.0) - 2.0).abs() < 1e-4);
        assert!((land_at(&h, x - 2.0, z) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn a_road_covers_the_height_samples_under_it() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Dirt, 16.0, &mut flat, &no_gap, &no_gap);
        let mut all = Vec::new();
        for (_, _, r, _) in &out {
            all.extend(r.samples_under());
        }
        assert!(all.contains(&crate::terrain::nearest(40.0, 0.0)));
        assert!(all.contains(&crate::terrain::nearest(40.0, 4.0)));
        assert!(!all.contains(&crate::terrain::nearest(40.0, 16.0)));
    }

    #[test]
    fn a_point_finds_the_road_under_it() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Dirt, 16.0, &mut flat, &no_gap, &no_gap);
        let mut hit = 0;
        for (_, _, r, _) in &out {
            if let Some((uv, edge)) = r.under(40.0, 0.0) {
                hit += 1;
                assert!((uv[0] - r.v[0].uv1[0]).abs() < 1e-3 && (uv[1] - r.v[0].uv1[1]).abs() < 1e-3);
                assert!((7.9..=8.6).contains(&edge), "{edge}");
            }
            assert!(r.under(40.0, 30.0).is_none(), "bare ground is no road");
        }
        assert_eq!(hit, 1);
    }

    #[test]
    fn every_real_road_mesh_survives_a_round_trip_byte_for_byte() {
        // the factory files hold exactly the shipped meshes; the player's Editor copy gains a mesh with every part they touch, so
        // there every mesh must round trip too, whatever their number
        for (data, want) in [(crate::grid::FACTORY_DATA, Some(227 + 159 + 157)), (DATA, None)] {
            let (Ok(h), Ok(p)) = (std::fs::read(format!(r"{data}\World.hdr")), std::fs::read(format!(r"{data}\World.pak"))) else { continue };
            let mut n = 0;
            for r in pak::index(&h) {
                let name = String::from_utf8_lossy(&r.name).to_string();
                if name.starts_with("Data/Landscape/") && name.ends_with(".msh") {
                    let b = &p[r.off as usize..(r.off + r.size) as usize];
                    let m = Mesh::parse(b).expect(&name);
                    assert_eq!(m.write(), b, "{name}");
                    n += 1;
                }
            }
            if let Some(w) = want {
                assert_eq!(n, w, "{data}");
            }
        }
    }

    #[test]
    fn a_new_road_is_a_valid_mesh_with_soft_edges() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Asphalt, 12.0, &mut flat, &no_gap, &no_gap);
        assert_eq!(out.len(), 1);
        let (_, _, m, paint) = &out[0];
        assert_eq!(m.v.len() % 10, 0);
        assert!(m.t.iter().flatten().all(|&i| (i as usize) < m.v.len()));
        // the road's outer columns are transparent, the middle ones solid, the very ends fade too
        assert!(m.v.iter().all(|v| v.p[2].abs() > 5.99 || v.col >> 24 == ALPHA_ROAD || v.col >> 24 == 0));
        assert!(m.v.iter().filter(|v| v.p[2].abs() < 1.0 && v.p[0] > 10.0 && v.p[0] < 90.0).all(|v| v.col >> 24 == ALPHA_ROAD));
        assert!(m.v.iter().filter(|v| v.p[0] < 0.01).all(|v| v.col >> 24 == 0));
        assert!(m.v.iter().all(|v| v.uv1 == ASPHALT_UV && (v.p[1] - 10.2).abs() < 1e-4));
        assert!(!paint.t.is_empty());
    }

    #[test]
    fn triangles_face_up_like_the_shipped_roads() {
        let out = road(&[(5.0, 5.0), (60.0, 50.0), (10.0, 90.0)], Style::Dirt, 10.0, &mut flat, &no_gap, &no_gap);
        for (_, _, m, _) in &out {
            for t in &m.t {
                let (a, b, c) = (m.v[t[0] as usize].p, m.v[t[1] as usize].p, m.v[t[2] as usize].p);
                assert!((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]) > 0.0);
            }
        }
    }

    #[test]
    fn dirt_has_no_lane_paint_and_looks_at_the_dirt_spot() {
        let out = road(&[(0.0, 0.0), (50.0, 0.0)], Style::Dirt, 9.0, &mut flat, &no_gap, &no_gap);
        assert!(out[0].3.t.is_empty());
        assert!(out[0].2.v.iter().all(|v| v.uv1 == DIRT_UV));
    }

    #[test]
    fn a_road_over_a_part_border_is_cut_there() {
        let out = road(&[(-60.0, 10.0), (60.0, 10.0)], Style::Asphalt, 12.0, &mut flat, &no_gap, &no_gap);
        assert_eq!(out.iter().map(|o| (o.0, o.1)).collect::<Vec<_>>(), [(9, 9), (10, 9)]);
    }

    #[test]
    fn corners_are_rounded_and_the_ends_stay_put() {
        let p = smooth(&[(0.0, 0.0), (40.0, 0.0), (40.0, 40.0)]);
        assert!(p.len() > 3);
        assert_eq!((p[0], *p.last().unwrap()), ((0.0, 0.0), (40.0, 40.0)));
        assert!(!p.contains(&(40.0, 0.0)));
        let s = resample(&p, 4.0);
        for w in s.windows(2) {
            assert!((w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) < 4.6);
        }
    }

    #[test]
    fn append_then_erase_gives_the_mesh_back() {
        let mut a = road(&[(0.0, 0.0), (50.0, 0.0)], Style::Dirt, 9.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        let b = road(&[(0.0, 80.0), (50.0, 80.0)], Style::Dirt, 9.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        let (na, nt) = (a.v.len(), a.t.len());
        assert!(a.append(&b));
        assert!(a.erase(25.0, 80.0, 60.0) > 0 && a.t.len() < nt + b.t.len());
        assert!(a.t.iter().flatten().all(|&i| (i as usize) < a.v.len()));
        assert!(a.v.len() <= na + b.v.len());
        let bytes = a.write();
        assert_eq!(Mesh::parse(&bytes).unwrap().t, a.t);
    }

    fn field(f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        let mut h = vec![0.0; 360_000];
        for r in 0..600 {
            for c in 0..600 {
                h[r * 600 + c] = f(-1200.0 + c as f32 * 4.0, 1200.0 - r as f32 * 4.0);
            }
        }
        h
    }

    fn after(h: &[f32], g: &[(u32, f32, f32)]) -> Vec<f32> {
        let mut o = h.to_vec();
        for &(c, old, new) in g {
            assert_eq!(o[c as usize], old);
            o[c as usize] = new;
        }
        o
    }

    #[test]
    fn a_road_across_a_slope_gets_a_level_bed() {
        let h = field(|x, _| 10.0 + x * 0.2);
        let line = [(0.0, -100.0), (0.0, 100.0)];
        let out = after(&h, &grade(&line, &h, 14.0, 0.0, f32::MAX, &|_| false, &no_gap));
        for c in 299..=301 {
            let v = out[300 * 600 + c];
            assert!((v - 10.0).abs() < 0.05, "column {c}: {v}");
        }
        // and it melts back into the hill by the edge of the blend
        let far = 300 * 600 + 300 + 6;
        assert!((out[far] - h[far]).abs() < 0.01);
    }

    #[test]
    fn a_road_over_water_never_lifts_a_single_cell_of_it() {
        let h = field(|x, _| if x.abs() < 40.0 { 0.0 } else { 12.0 });
        let line = [(-100.0, 0.0), (100.0, 0.0)];
        let wet = |x: f32, _: f32| x.abs() < 44.0;
        let g = grade(&line, &h, 12.0, 6.0, f32::MAX, &|_| false, &wet);
        let out = after(&h, &g);
        assert!(g.iter().all(|e| e.1 >= 6.0), "a wet cell moved");
        for c in 290..=310 {
            assert_eq!(out[300 * 600 + c], h[300 * 600 + c]);
        }
        assert!((out[300 * 600 + 275] - 12.0).abs() < 0.2);
    }

    #[test]
    fn a_road_leaves_a_gap_on_a_deck_and_fades_on_both_ends() {
        let wet = |x: f32, _: f32| x.abs() < 30.0;
        let out = road(&[(-100.0, 0.0), (100.0, 0.0)], Style::Asphalt, 12.0, &mut flat, &wet, &no_gap);
        let all: Vec<&Vtx> = out.iter().flat_map(|o| o.2.v.iter()).collect();
        assert!(!all.is_empty());
        assert!(all.iter().all(|v| v.p[0].abs() >= 26.0), "nothing over the water");
        // the last row before the gap is see-through, the one before it solid
        let edge = all.iter().map(|v| v.p[0].abs()).fold(f32::MAX, f32::min);
        assert!(all.iter().filter(|v| (v.p[0].abs() - edge).abs() < 0.01).all(|v| v.col >> 24 == 0));
        assert!(all.iter().any(|v| v.col >> 24 == ALPHA_ROAD));
        let none = road(&[(-20.0, 0.0), (20.0, 0.0)], Style::Dirt, 9.0, &mut flat, &wet, &no_gap);
        assert!(none.is_empty());
    }

    #[test]
    fn a_slab_runs_under_the_road_from_shore_to_shore() {
        let wet = |x: f32, _: f32| x.abs() < 30.0;
        let mut floor = |_: f32, _: f32| 7.0;
        let all = slabs(&[(-100.0, 0.0), (100.0, 0.0)], 12.0, &mut floor, &wet);
        assert_eq!(all.len(), 1);
        let rows = &all[0];
        assert!(rows.first().unwrap().0[0][0] < -30.0 && rows.last().unwrap().0[0][0] > 30.0, "reaches both shores");
        assert!(rows.iter().all(|r| (r.0[2][1] - (7.0 + LIFT - SLAB_BELOW)).abs() < 1e-4), "just under the road");
        let (v, t) = slab_mesh(rows, [rows[0].0[0][0], 0.0, 0.0]);
        assert_eq!(v.len(), rows.len() * 9);
        assert!(t.iter().flatten().all(|&i| (i as usize) < v.len()));
        // the top faces up the way the shipped roads do, so it is drawn and hit from above
        let top: Vec<_> = t.iter().filter(|q| q.iter().all(|&i| v[i as usize][4] == 1.0)).collect();
        assert_eq!(top.len(), (rows.len() - 1) * 8);
        for q in top {
            let (a, b, e) = (v[q[0] as usize], v[q[1] as usize], v[q[2] as usize]);
            assert!((b[0] - a[0]) * (e[2] - a[2]) - (b[2] - a[2]) * (e[0] - a[0]) > 0.0);
        }
        // and the road's own tiling carries on across it
        assert_eq!(v[2..7].iter().map(|p| p[6]).collect::<Vec<_>>(), [-1.0, -0.7, 0.0, 0.7, 1.0]);
        assert!(slabs(&[(40.0, 0.0), (90.0, 0.0)], 12.0, &mut floor, &wet).is_empty());
    }

    /// the far shore that piled cars up: the middle of the road was on land while the low lane was still over water
    #[test]
    fn a_slab_lasts_until_the_low_lane_is_on_land_too() {
        // water for x < 30 in the low lane (z < 0), for x < 10 in the middle
        let wet = |x: f32, z: f32| x < if z < -3.0 { 30.0 } else { 10.0 };
        let mut floor = |x: f32, _: f32| if x < 10.0 { 6.55 } else { 6.55 + (x - 10.0) * 0.1 };
        let all = slabs(&[(-60.0, 0.0), (80.0, 0.0)], 14.0, &mut floor, &wet);
        assert_eq!(all.len(), 1);
        let end = all[0].last().unwrap().0[0][0];
        assert!(all[0].last().unwrap().0.iter().map(|c| c[0]).fold(f32::MIN, f32::max) >= 30.0, "{end}");
    }

    #[test]
    fn a_steep_bank_becomes_a_ramp_with_no_lip() {
        let wet = |x: f32, _: f32| x > 0.0;
        let mut floor = |x: f32, _: f32| if x > 0.0 { 6.55 } else { 9.0 };
        let all = slabs(&[(-40.0, 0.0), (60.0, 0.0)], 12.0, &mut floor, &wet);
        let rows = &all[0];
        assert!((rows[0].0[2][1] - (9.0 + LIFT - SLAB_BELOW)).abs() < 1e-3, "starts on the bank");
        for w in rows.windows(2) {
            assert!(w[0].0[2][1] - w[1].0[2][1] <= RAMP_PER_ROW + 1e-3);
        }
        assert!((rows.last().unwrap().0[2][1] - (6.55 + LIFT - SLAB_BELOW)).abs() < 1e-3, "ends low");
    }

    #[test]
    fn a_road_follows_the_ground_down_under_the_water_and_up_again() {
        // a river 5 m below its banks: the road goes down, along the bottom, and up, connected all the way
        let mut river = |x: f32, _: f32| if x.abs() < 30.0 { 2.0 } else { 12.0 };
        let wet = |x: f32, _: f32| x.abs() < 30.0;
        let out = road(&[(-80.0, 0.0), (80.0, 0.0)], Style::Dirt, 12.0, &mut river, &no_gap, &wet);
        let v: Vec<&Vtx> = out.iter().flat_map(|o| o.2.v.iter()).collect();
        let centre: Vec<&&Vtx> = v.iter().filter(|p| p.p[0].abs() < 20.0).collect();
        assert!(!centre.is_empty(), "connected across the water");
        assert!(centre.iter().all(|p| (p.p[1] - (2.0 + LIFT)).abs() < 1e-3), "on the bottom, not lifted by the banks");
        assert!(v.iter().filter(|p| p.p[0].abs() > 40.0).all(|p| (p.p[1] - (12.0 + LIFT)).abs() < 1e-3));
    }

    #[test]
    fn a_sidewalk_has_the_shipped_cross_section() {
        let out = walk(&[(0.0, 0.0), (100.0, 0.0)], 3.0, &mut flat, &no_gap, &no_gap);
        assert_eq!(out.len(), 1);
        let m = &out[0].2;
        assert!(m.t.iter().flatten().all(|&i| (i as usize) < m.v.len()));
        // the band, its kerbs and the fades: 1.5 m wide each side of a 3 m band, top 0.1 over the ground, kerb 0.2 down
        let inner: Vec<&Vtx> = m.v.iter().filter(|v| v.p[0] > 8.0 && v.p[0] < 90.0).collect();
        assert!(inner.iter().filter(|v| v.col >> 24 == 0).all(|v| (v.p[2].abs() - 3.0).abs() < 1e-3 && v.uv0[0] == WALK_U_EDGE));
        assert!(inner.iter().filter(|v| v.uv0[0] == WALK_U_LEFT).all(|v| (v.p[2].abs() - 1.5).abs() < 1e-3 && (v.p[1] - 10.1).abs() < 1e-4));
        assert!(inner.iter().any(|v| (v.p[1] - 9.9).abs() < 1e-4), "kerb");
        // up-facing parts face up, the tiles turn back at every row, and the ends fade
        assert!(m.v.iter().filter(|v| v.p[0] < 0.01).all(|v| v.col >> 24 == 0));
        let vs: std::collections::BTreeSet<u32> = inner.iter().filter(|v| v.uv0[0] == WALK_U_LEFT).map(|v| (v.uv0[1] * 100.0) as u32).collect();
        assert_eq!(vs.into_iter().collect::<Vec<_>>(), [50, 75]);
    }

    #[test]
    fn a_sidewalk_stops_at_a_gap_and_is_cut_at_a_part_border() {
        let wet = |x: f32, _: f32| x.abs() < 10.0;
        let out = walk(&[(-60.0, 10.0), (60.0, 10.0)], 3.0, &mut flat, &wet, &no_gap);
        assert_eq!(out.iter().map(|o| (o.0, o.1)).collect::<Vec<_>>(), [(9, 9), (10, 9)]);
        assert!(out.iter().flat_map(|o| o.2.v.iter()).all(|v| v.p[0].abs() >= 8.0));
    }

    #[test]
    fn a_matching_road_runs_from_one_mix_to_the_other_inside_the_ramp() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Match(0, 255), 16.0, &mut flat, &no_gap, &no_gap);
        let u: Vec<f32> = out[0].2.v.iter().map(|v| v.uv1[0]).collect();
        let (lo, hi) = (u.iter().copied().fold(f32::MAX, f32::min), u.iter().copied().fold(f32::MIN, f32::max));
        assert!((lo - ramp_uv(0.0)[0]).abs() < 1e-4 && (hi - ramp_uv(255.0)[0]).abs() < 1e-4);
        assert!(u.windows(2).all(|w| w[1] >= w[0] - 1e-5));
        assert!(!out[0].3.t.is_empty() && out[0].3.t.len() < out[0].2.t.len(), "paint only on the asphalt end");
        let (x, y, w, h) = RAMP;
        assert!(y + h < 15 && x + w < 256, "clear of every shipped road");
    }

    #[test]
    fn the_centre_line_is_dashed_and_the_edge_lines_are_not() {
        let out = road(&[(0.0, 0.0), (80.0, 0.0)], Style::Asphalt, 17.0, &mut flat, &no_gap, &no_gap);
        let m = &out[0].3;
        let (mut yellow, mut white) = (std::collections::BTreeSet::new(), 0);
        for t in &m.t {
            let (a, b, c) = (m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]);
            let lo = a.p[0].min(b.p[0]).min(c.p[0]);
            if a.uv0[0] > 0.5 {
                assert!((a.p[0].max(b.p[0]).max(c.p[0]) - lo - 4.0).abs() < 0.2);
                yellow.insert((lo / 4.0).round() as i32);
            } else {
                white += 1;
            }
        }
        let y: Vec<i32> = yellow.into_iter().collect();
        assert!(y.len() > 8 && y.windows(2).all(|w| w[1] - w[0] == 2), "every second 4 m row: {y:?}");
        assert_eq!(white, 20 * 2 * 2, "two lines, unbroken");
    }

    #[test]
    fn a_placed_road_has_the_shipped_cross_section() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Asphalt, 17.0, &mut flat, &no_gap, &no_gap);
        let m = &out[0].2;
        for row in m.v.chunks(10) {
            assert_eq!(row[..5].iter().map(|v| v.uv0[0]).collect::<Vec<_>>(), [-1.0, -0.7, 0.0, 0.7, 1.0]);
        }
        // white lines on the shoulders, the yellow one on the crown
        let at = |u: f32| out[0].3.v.iter().filter(|v| (v.uv0[0] - u).abs() < 0.001).map(|v| v.p[2].abs()).fold(f32::MAX, f32::min);
        assert!((at(0.05) - 5.7 + 0.2).abs() < 0.3 && at(0.55) < 0.3, "{} {}", at(0.05), at(0.55));
    }

    #[test]
    fn a_road_on_a_slope_leans_with_it() {
        let mut slope = |x: f32, _: f32| x * 0.2;
        let out = road(&[(0.0, 0.0), (0.0, 50.0)], Style::Dirt, 12.0, &mut slope, &no_gap, &no_gap);
        let n = out[0].2.v[12].n;
        assert!(n[0] < -0.15 && n[1] > 0.9, "{n:?}");
    }

    #[test]
    fn gentle_smoothing_never_moves_a_cell_past_its_cap() {
        let h = field(|x, _| 40.0 + x * 0.3);
        let g = grade(&[(0.0, -80.0), (0.0, 80.0)], &h, 14.0, 0.0, GENTLE_MAX_M, &|_| false, &no_gap);
        assert!(!g.is_empty());
        assert!(g.iter().all(|e| (e.2 - e.1).abs() <= GENTLE_MAX_M + 1e-4), "a cell moved too far");
    }

    #[test]
    fn a_bank_is_never_lowered_down_to_the_water() {
        // a bank just above the water, with higher ground each side of it: the road's profile dips and would cut it open
        let water = 6.0;
        let h = field(|x, _| 6.4 + x.abs() * 0.2);
        let g = grade(&[(-90.0, 0.0), (90.0, 0.0)], &h, 14.0, water, f32::MAX, &|_| false, &no_gap);
        let out = after(&h, &g);
        for (i, (&a, &b)) in h.iter().zip(&out).enumerate() {
            assert!(b >= a || b >= water + SHORE_CLEAR_M, "cell {i} lowered from {a} to {b}");
        }
    }

    #[test]
    fn land_faces_are_the_ones_of_the_game_s_list() {
        // every triangle of the list that touches a vertex, found by walking the list itself
        let i = 123 * LAND_SIDE + 77;
        let mut want = Vec::new();
        for j in (i - 700)..=(i + 100) {
            for t in [[j, j + 600, j + 1], [j + 601, j + 1, j + 600]] {
                if t.contains(&i) {
                    want.push(t);
                }
            }
        }
        let mut got = land_faces(i);
        want.sort();
        got.sort();
        assert_eq!(got, want);
        assert_eq!(got.len(), 6);
    }

    #[test]
    fn a_flat_land_vertex_points_straight_up_and_a_slope_leans_away() {
        let h = field(|_, _| 5.0);
        assert!((land_normal(&h, 200 * LAND_SIDE + 200)[1] - 1.0).abs() < 1e-5);
        let h = field(|x, _| x * 0.25);
        let n = land_normal(&h, 200 * LAND_SIDE + 200);
        assert!(n[0] < -0.2 && n[1] > 0.9, "{n:?}");
    }

    #[test]
    fn only_the_vertices_round_a_moved_cell_are_touched() {
        let (moved, lit) = land_touched(&[300 * 600 + 300]);
        assert_eq!(moved, vec![300 * LAND_SIDE + 300]);
        assert!(lit.len() <= 7 && lit.contains(&moved[0]), "{}", lit.len());
    }

    #[test]
    fn a_parallel_line_keeps_its_distance_on_both_sides() {
        let s = resample(&[(0.0, 0.0), (40.0, 0.0)], 8.0);
        for (off, want) in [(3.0, -3.0), (-3.0, 3.0)] {
            assert!(parallel(&s, off).iter().zip(&s).all(|(p, q)| (p.0 - q.0).abs() < 1e-4 && (p.1 - want).abs() < 1e-4));
        }
    }

    #[test]
    fn existing_roads_keep_their_ground() {
        let h = field(|x, _| x * 0.1 + 20.0);
        let keep = |c: usize| c % 600 == 300;
        let g = grade(&[(0.0, -60.0), (0.0, 60.0)], &h, 14.0, 0.0, f32::MAX, &keep, &no_gap);
        assert!(!g.is_empty() && g.iter().all(|e| e.0 as usize % 600 != 300));
    }

    #[test]
    fn a_full_part_refuses_more() {
        let mut a = Mesh { v: vec![road(&[(0.0, 0.0), (9.0, 0.0)], Style::Dirt, 9.0, &mut flat, &no_gap, &no_gap)[0].2.v[0]; MAX_VERTS - 1], t: vec![], foot: None };
        let b = road(&[(0.0, 0.0), (9.0, 0.0)], Style::Dirt, 9.0, &mut flat, &no_gap, &no_gap).remove(0).2;
        assert!(!a.append(&b));
        assert_eq!(a.v.len(), MAX_VERTS - 1);
    }
}

#[cfg(test)]
mod poke {
    use super::*;

    /// the land as the game draws it: two triangles per 4 m square, split from (r+1, c) to (r, c+1)
    fn land(h: &[f32], x: f32, z: f32) -> f32 {
        let (fx, fz) = ((x + 1200.0) / 4.0, (1200.0 - z) / 4.0);
        let (c, r) = (fx.floor() as usize, fz.floor() as usize);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: usize, cc: usize| h[rr.min(599) * 600 + cc.min(599)];
        let (y00, y01, y10, y11) = (at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1));
        if u + v <= 1.0 {
            y00 + (y01 - y00) * u + (y10 - y00) * v
        } else {
            y11 + (y10 - y11) * (1.0 - u) + (y01 - y11) * (1.0 - v)
        }
    }

    #[test]
    #[ignore]
    fn where_the_land_pokes_through_roads() {
        let d = std::env::var("POKE_DATA").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        for (xx, zz) in [(10, 10), (11, 10), (10, 11), (11, 11), (9, 4), (9, 5)] {
            let name = format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh");
            let Some((s, o)) = crate::pak::find(&hdr, &name) else { continue };
            let m = Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap();
            let (mut worst, mut n, mut over, mut at) = (f32::MIN, 0, 0, (0.0, 0.0));
            for t in &m.t {
                let [a, b, c] = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
                for i in 0..=8 {
                    for j in 0..=(8 - i) {
                        let (s1, s2) = (i as f32 / 8.0, j as f32 / 8.0);
                        let s0 = 1.0 - s1 - s2;
                        let p = |k: usize| a.p[k] * s0 + b.p[k] * s1 + c.p[k] * s2;
                        let alpha = ((a.col >> 24) as f32 * s0 + (b.col >> 24) as f32 * s1 + (c.col >> 24) as f32 * s2) / 255.0;
                        if alpha < 0.5 {
                            continue; // the faded edge: land may show there, that is how roads meet the ground
                        }
                        let d = land(&h, p(0), p(2)) - p(1);
                        n += 1;
                        if d > 0.0 {
                            over += 1;
                        }
                        if d > worst {
                            worst = d;
                            at = (p(0), p(2));
                        }
                    }
                }
            }
            println!("{name}: {} tris, {n} samples on the solid road, land above it at {over} ({:.2} %), worst {worst:+.2} m at ({:.0}, {:.0})", m.t.len(), over as f32 * 100.0 / n.max(1) as f32, at.0, at.1);
        }
    }
}

#[cfg(test)]
mod seatscope {
    use super::*;

    #[test]
    #[ignore]
    fn what_a_repair_would_move_on_the_shipped_map() {
        let d = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let land = |x: f32, z: f32| land_at(&h, x, z);
        for (layer, file) in ["Roads.msh", "RoadsSectoring.msh", "SideWalks.msh"].iter().enumerate() {
            let (mut meshes, mut moved, mut verts) = (0, 0, 0);
            for zz in 0..20 {
                for xx in 0..20 {
                    let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{file}")) else { continue };
                    let Some(mut m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) else { continue };
                    verts += m.v.len();
                    let n = if layer == 1 { m.seat(&|x, z| land(x, z) + SEAT_CLEAR, PAINT_LIFT, 0.06) } else { m.seat(&land, SEAT_CLEAR, 0.06) };
                    if n > 0 {
                        meshes += 1;
                        moved += n;
                    }
                }
            }
            println!("{file}: a repair would move {moved} of {verts} shipped vertices in {meshes} meshes");
        }
    }
}

#[cfg(test)]
mod tint {
    use super::*;

    #[test]
    #[ignore]
    fn the_colour_shipped_roads_carry() {
        let d = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/GlobalRoute.dat").unwrap();
        let g = &pak[o as usize..(o + s) as usize];
        let lane = |x: f32, z: f32| -> Option<u8> {
            let (c, r) = (((x + 1200.0) / 4.0) as i32, ((1200.0 - z) / 4.0) as i32);
            let mut best: Option<(f32, u8)> = None;
            for rr in r - 2..=r + 2 {
                for cc in c - 2..=c + 2 {
                    if !(0..600).contains(&rr) || !(0..600).contains(&cc) {
                        continue;
                    }
                    let i = (rr * 600 + cc) as usize * 48;
                    if g[i] == 3 {
                        let (px, pz) = (f32::from_le_bytes(g[i + 4..i + 8].try_into().unwrap()), f32::from_le_bytes(g[i + 12..i + 16].try_into().unwrap()));
                        let dd = (px - x).hypot(pz - z);
                        if best.is_none_or(|b| dd < b.0) {
                            best = Some((dd, g[i + 0x22]));
                        }
                    }
                }
            }
            best.map(|b| b.1)
        };
        let (mut dirt, mut asph) = (Vec::new(), Vec::new());
        for zz in 0..20 {
            for xx in 0..20 {
                let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh")) else { continue };
                let Some(m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) else { continue };
                for v in &m.v {
                    if (v.uv0[0].abs() - 0.7).abs() > 0.05 {
                        continue; // the shoulder columns
                    }
                    let rgb = [v.col >> 24, (v.col >> 8) & 255, v.col & 255];
                    match lane(v.p[0], v.p[2]) {
                        Some(l) if l < 25 => dirt.push((rgb, v.n[1])),
                        Some(l) if l > 90 => asph.push((rgb, v.n[1])),
                        _ => {}
                    }
                }
            }
        }
        for (name, set) in [("dirt", &mut dirt), ("asphalt", &mut asph)] {
            for k in 0..3 {
                let mut c: Vec<u32> = set.iter().map(|s| s.0[k]).collect();
                c.sort();
                let q = |p: f32| c[((c.len() - 1) as f32 * p) as usize];
                println!("{name} channel {k}: n {} p10 {} p50 {} p90 {}", c.len(), q(0.1), q(0.5), q(0.9));
            }
            let flat: Vec<u32> = set.iter().filter(|s| s.1 > 0.99).map(|s| s.0[0]).collect();
            let steep: Vec<u32> = set.iter().filter(|s| s.1 < 0.95).map(|s| s.0[0]).collect();
            let mean = |v: &Vec<u32>| v.iter().sum::<u32>() as f32 / v.len().max(1) as f32;
            println!("{name}: red mean on flat {:.0} ({}), on slopes {:.0} ({})", mean(&flat), flat.len(), mean(&steep), steep.len());
        }
    }
}

#[cfg(test)]
mod ourscheck {
    use super::*;

    #[test]
    #[ignore]
    fn no_shipped_vertex_looks_where_placed_roads_look() {
        let d = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (mut n, mut hit) = (0, 0);
        for zz in 0..20 {
            for xx in 0..20 {
                for file in ["Roads.msh", "RoadsSectoring.msh"] {
                    let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{file}")) else { continue };
                    let Some(m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) else { continue };
                    for v in &m.v {
                        n += 1;
                        if file == "Roads.msh" && placed_look(v.uv1) {
                            hit += 1;
                        }
                    }
                }
            }
        }
        println!("{n} shipped vertices, {hit} look into the placed roads' corners");
        assert_eq!(hit, 0);
    }
}

#[cfg(test)]
mod pokedetail {
    use super::*;

    fn heights(d: &str) -> (Vec<u8>, Vec<u8>, Vec<f32>) {
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        (hdr, pak, h)
    }

    #[test]
    #[ignore]
    fn who_owns_the_poked_triangles_in_11_10() {
        let (hdr, pak, h) = heights(r"D:\Projects Overflow\City Racing Editor\Data");
        let (_, _, f) = heights(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data");
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/11_10/Roads.msh").unwrap();
        let m = Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap();
        let (mut placed, mut shipped, mut mixed) = (0, 0, 0);
        let mut raised = Vec::new();
        for t in &m.t {
            let vs = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
            let mut lack = 0.0f32;
            let mut at = (0.0, 0.0);
            for i in 0..=6 {
                for j in 0..=(6 - i) {
                    let (s1, s2) = (i as f32 / 6.0, j as f32 / 6.0);
                    let s0 = 1.0 - s1 - s2;
                    let al = ((vs[0].col >> 24) as f32 * s0 + (vs[1].col >> 24) as f32 * s1 + (vs[2].col >> 24) as f32 * s2) / 255.0;
                    if al < 0.5 {
                        continue;
                    }
                    let p = |k: usize| vs[0].p[k] * s0 + vs[1].p[k] * s1 + vs[2].p[k] * s2;
                    let l = land_at(&h, p(0), p(2)) - p(1);
                    if l > lack {
                        lack = l;
                        at = (p(0), p(2));
                    }
                }
            }
            if lack > 0.0 {
                let n = vs.iter().filter(|v| placed_look(v.uv1)).count();
                match n {
                    3 => placed += 1,
                    0 => shipped += 1,
                    _ => mixed += 1,
                }
                raised.push((at, lack, land_at(&h, at.0, at.1) - land_at(&f, at.0, at.1), n));
            }
        }
        println!("poked triangles: placed {placed}, shipped {shipped}, mixed {mixed}");
        raised.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        for (at, lack, up, n) in raised.iter().take(12) {
            println!("  at ({:.1}, {:.1}) land {:.2} m over the road, land {:+.2} m against factory, placed corners {n}", at.0, at.1, lack, up);
        }
    }
}

#[cfg(test)]
mod sinkcheck {
    use super::*;

    #[test]
    #[ignore]
    fn the_repair_clears_the_players_junction() {
        let d = r"D:\Projects Overflow\City Racing Editor\Data";
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let mut h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/11_10/Roads.msh").unwrap();
        let m = Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap();
        let count = |h: &[f32]| {
            let (mut n, mut over, mut worst) = (0, 0, f32::MIN);
            for t in &m.t {
                let vs = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
                for i in 0..=8 {
                    for j in 0..=(8 - i) {
                        let (s1, s2) = (i as f32 / 8.0, j as f32 / 8.0);
                        let s0 = 1.0 - s1 - s2;
                        let al = ((vs[0].col >> 24) as f32 * s0 + (vs[1].col >> 24) as f32 * s1 + (vs[2].col >> 24) as f32 * s2) / 255.0;
                        if al < 0.5 {
                            continue;
                        }
                        let p = |k: usize| vs[0].p[k] * s0 + vs[1].p[k] * s1 + vs[2].p[k] * s2;
                        let dd = land_at(h, p(0), p(2)) - p(1);
                        n += 1;
                        over += (dd > 0.0) as u32;
                        worst = worst.max(dd);
                    }
                }
            }
            (n, over, worst)
        };
        let before = count(&h);
        let ch = {
            let fd = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
            let fh = std::fs::read(format!(r"{fd}\World.hdr")).unwrap();
            let fp = std::fs::read(format!(r"{fd}\World.pak")).unwrap();
            let (s2, o2) = crate::pak::find(&fh, "Data/Landscape/AltitudeMap.dat").unwrap();
            let fac: Vec<f32> = fp[o2 as usize..(o2 + s2) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            m.sink_land(&h, Some(&fac))
        };
        let fd = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
        let fh = std::fs::read(format!(r"{fd}\World.hdr")).unwrap();
        let fp = std::fs::read(format!(r"{fd}\World.pak")).unwrap();
        let (s2, o2) = crate::pak::find(&fh, "Data/Landscape/AltitudeMap.dat").unwrap();
        let fac: Vec<f32> = fp[o2 as usize..(o2 + s2) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        for &(i, y) in &ch {
            println!("  point {i}: now {:.2}, repair {:.2}, factory {:.2} ({:+.2} against factory)", h[i], y, fac[i], y - fac[i]);
        }
        let moved: f32 = ch.iter().map(|&(i, y)| h[i] - y).fold(0.0, f32::max);
        for &(i, y) in &ch {
            h[i] = y;
        }
        let after = count(&h);
        println!("before: {} of {} samples under the land, worst {:+.2}; repair lowers {} ground points by up to {moved:.2} m; after: {} under, worst {:+.2}", before.1, before.0, before.2, ch.len(), after.1, after.2);
    }
}

#[cfg(test)]
mod meshdiff {
    use super::*;

    #[test]
    #[ignore]
    fn the_shipped_part_of_11_10_against_the_factory() {
        let get = |d: &str| {
            let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
            let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
            let (s, o) = crate::pak::find(&hdr, "Data/Landscape/11_10/Roads.msh").unwrap();
            Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap()
        };
        let e = get(r"D:\Projects Overflow\City Racing Editor\Data");
        let f = get(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data");
        println!("factory {} verts {} tris, editor {} verts {} tris", f.v.len(), f.t.len(), e.v.len(), e.t.len());
        let n = f.v.len().min(e.v.len());
        let moved: Vec<(usize, f32)> = (0..n).filter(|&i| f.v[i].p != e.v[i].p).map(|i| (i, e.v[i].p[1] - f.v[i].p[1])).collect();
        let same_tris = f.t.iter().zip(&e.t).filter(|(a, b)| a == b).count();
        println!("first {n} vertices: {} moved, {} of {} first triangles the same", moved.len(), same_tris, f.t.len());
        for (i, dy) in moved.iter().take(10) {
            println!("  vertex {i}: {:?} -> {:?} ({dy:+.2})", f.v[*i].p, e.v[*i].p);
        }
        // shipped triangles the editor no longer has (erased?), by their corners' positions
        let key = |m: &Mesh, t: &[u16; 3]| { let mut k: Vec<(i32, i32)> = t.iter().map(|&i| ((m.v[i as usize].p[0] * 10.0) as i32, (m.v[i as usize].p[2] * 10.0) as i32)).collect(); k.sort(); k };
        let have: std::collections::BTreeSet<Vec<(i32, i32)>> = e.t.iter().map(|t| key(&e, t)).collect();
        let gone = f.t.iter().filter(|t| !have.contains(&key(&f, t))).count();
        println!("factory triangles missing in the editor's mesh: {gone}");
    }
}

#[cfg(test)]
mod kerbs {
    use super::*;

    #[test]
    #[ignore]
    fn how_high_sidewalks_roads_and_collision_sit() {
        let d = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let land = |x: f32, z: f32| land_at(&h, x, z);
        let pct = |v: &mut Vec<f32>| {
            if v.is_empty() {
                return "none".to_string();
            }
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let q = |p: f32| v[((v.len() - 1) as f32 * p) as usize];
            format!("n {} p10 {:+.2} p50 {:+.2} p90 {:+.2}", v.len(), q(0.1), q(0.5), q(0.9))
        };
        let (mut walk_top, mut walk_kerb, mut road_up, mut step, mut coll) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for zz in 0..20 {
            for xx in 0..20 {
                let get = |f: &str| crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{f}")).map(|(s, o)| pak[o as usize..(o + s) as usize].to_vec());
                let road = get("Roads.msh").and_then(|b| Mesh::parse(&b));
                if let Some(w) = get("SideWalks.msh").and_then(|b| Mesh::parse(&b)) {
                    for v in &w.v {
                        let up = v.p[1] - land(v.p[0], v.p[2]);
                        if (v.col >> 24) >= 0xF0 {
                            walk_top.push(up);
                            if let Some(r) = road.as_ref().and_then(|r| {
                                // the road beside it: the nearest solid road vertex within 6 m
                                r.v.iter().filter(|q| (q.col >> 24) >= 0x80).map(|q| ((q.p[0] - v.p[0]).hypot(q.p[2] - v.p[2]), q.p[1])).filter(|q| q.0 < 6.0).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
                            }) {
                                step.push(v.p[1] - r.1);
                            }
                        } else {
                            walk_kerb.push(up);
                        }
                    }
                }
                if let Some(r) = &road {
                    for v in r.v.iter().filter(|q| (q.col >> 24) >= 0x80) {
                        road_up.push(v.p[1] - land(v.p[0], v.p[2]));
                    }
                }
                if let Some(b) = get("MeshShape.dat") {
                    let size = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
                    let at = 4 + size;
                    if b.len() >= at + 8 {
                        let nv = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
                        for k in 0..nv {
                            let o = at + 8 + k * 16;
                            if o + 12 > b.len() {
                                break;
                            }
                            let f = |i: usize| f32::from_le_bytes(b[o + i * 4..o + i * 4 + 4].try_into().unwrap());
                            coll.push(f(1) - land(f(0), f(2)));
                        }
                    }
                }
            }
        }
        println!("sidewalk top over the land:        {}", pct(&mut walk_top));
        println!("sidewalk edge (kerb/fade) over it: {}", pct(&mut walk_kerb));
        println!("road surface over the land:        {}", pct(&mut road_up));
        println!("sidewalk top minus the road beside: {}", pct(&mut step));
        println!("collision mesh (MeshShape) over the land: {}", pct(&mut coll));
    }
}

#[cfg(test)]
mod follow {
    use super::*;
    use crate::terrain::{height, SIDE};

    const DRY: f32 = -100.0; // no water anywhere

    fn field(f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        (0..SIDE * SIDE).map(|i| { let (x, z) = crate::terrain::pos(i); f(x, z) }).collect()
    }

    fn none(_: f32, _: f32) -> bool {
        false
    }

    fn on_no_deck(_: f32, _: f32, _: f32) -> bool {
        false
    }

    const ALL: (f32, f32, f32, f32) = (-1300.0, -1300.0, 1300.0, 1300.0);

    fn change<'a>(old: &'a [f32], new: &'a [f32], water: f32, fixed: &'a dyn Fn(f32, f32, f32) -> bool) -> LandChange<'a> {
        LandChange { old, new, water, fixed, area: ALL }
    }

    /// bumps every few metres, like land nobody smoothed
    fn bumpy(x: f32, z: f32) -> f32 {
        10.0 + 0.02 * x + 0.6 * (x * 0.9).sin() * (z * 0.7).cos() + 0.3 * (x * 0.37 + z * 0.5).sin()
    }

    fn smoothed(x: f32, _: f32) -> f32 {
        10.0 + 0.02 * x + 0.5 * (x * 0.02).sin()
    }

    fn build(h: &[f32], style: Style) -> Vec<(i32, i32, Mesh, Mesh)> {
        road(&[(0.0, 0.0), (60.0, 14.0), (130.0, -6.0)], style, 14.0, &mut |x, z| height(h, x, z), &none, &none)
    }

    fn shipped(m: &Mesh) -> Mesh {
        let mut s = m.clone();
        for v in &mut s.v {
            v.uv1 = [0.5, 0.5]; // looks where shipped roads look
        }
        s
    }

    #[test]
    fn a_placed_road_on_smoothed_land_is_the_road_built_there() {
        let (a, b) = (field(bumpy), field(smoothed));
        let (on_a, on_b) = (build(&a, Style::Asphalt), build(&b, Style::Asphalt));
        assert_eq!(on_a.len(), on_b.len());
        let c = change(&a, &b, DRY, &on_no_deck);
        for (pa, pb) in on_a.iter().zip(&on_b) {
            let (laid, after, n) = roads_follow(&pa.2, &c);
            assert!(n > 0 && n == pa.2.v.len(), "every crown vertex sits on changed land");
            assert_eq!(laid, pb.2, "laid again exactly as road() lays it on the smoothed land");
            assert_eq!(after, pb.2, "smooth land: the seat has nothing to lift");
            let (paint, _) = paint_follow(&pa.3, &pa.2, &laid, &after, &c);
            assert_eq!(paint, pb.3, "its lane paint too");
        }
        // and the crown really is smooth there now: second difference along the centre column, before and after
        let crown = |m: &Mesh| m.v.iter().skip(2).step_by(10).map(|v| v.p[1]).collect::<Vec<f32>>(); // strip(): 10 vertices a row pair
        let bump = |y: &[f32]| y.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0f32, f32::max);
        let (ya, yb) = (crown(&on_a[0].2), crown(&roads_follow(&on_a[0].2, &c).1));
        assert!(bump(&yb) < 0.02 && bump(&ya) > 0.2, "{} -> {}", bump(&ya), bump(&yb));
    }

    /// a sharp hump 4 m high under the middle of the road at x 40 (inside its triangles, between their corners)
    fn spike(x: f32, z: f32) -> f32 {
        let d = (x - 41.3).hypot(z - 9.0);
        bumpy(x, z) + if d < 3.0 { 4.0 * (1.0 - d / 3.0) } else { 0.0 }
    }

    /// THE BUG (player 2026-11-19: roads up to 15 m over the land, never coming back down): a hump under a road's triangles lifts
    /// them; the hump smoothed away again. The old rule left the lift (shipped: +delta at the corners, seats only lift); the new
    /// one lays every vertex from the land as it is, so the road is back exactly where it was
    #[test]
    fn a_hump_raised_and_smoothed_away_leaves_the_road_where_it_was() {
        let (a, s) = (field(bumpy), field(spike));
        for o in build(&a, Style::Asphalt) {
            let ship = shipped(&o.2);
            let mut placed = o.2.clone();
            placed.seat(&|x, z| land_at(&a, x, z), SEAT_CLEAR, 0.0);
            for (label, m0, fac) in [("shipped", &ship, Some((&ship, a.as_slice()))), ("placed", &placed, None)] {
                let up = roads_follow_from(m0, &change(&a, &s, DRY, &on_no_deck), fac).1;
                if up == *m0 {
                    continue; // this piece is not over the hump
                }
                let back = roads_follow_from(&up, &change(&s, &a, DRY, &on_no_deck), fac).1;
                let worst = back.v.iter().zip(&m0.v).map(|(p, q)| (p.p[1] - q.p[1]).abs()).fold(0.0f32, f32::max);
                assert!(worst < 1e-4, "{label}: {worst:.3} m left over after the hump went");
                // the old rule, for contrast: the shipped road kept its lift
                if label == "shipped" {
                    let up_old = roads_follow(m0, &change(&a, &s, DRY, &on_no_deck)).1;
                    let back_old = roads_follow(&up_old, &change(&s, &a, DRY, &on_no_deck)).1;
                    let left = back_old.v.iter().zip(&m0.v).map(|(p, q)| (p.p[1] - q.p[1]).abs()).fold(0.0f32, f32::max);
                    assert!(left > 0.3, "the old rule should show the ratchet here ({left:.3})");
                    println!("hump 4 m, raised then smoothed away: old rule leaves {left:.2} m, new rule {worst:.5} m");
                }
            }
        }
    }

    /// a deck 20 m over the road (a bridge above it, or a buried fence's deck far from the road's height) does not lock the road:
    /// only points within DECK_LOCK_M of a deck's surface stay with it
    #[test]
    fn only_road_points_on_a_deck_stay_with_it() {
        let (a, b) = (field(bumpy), field(|x, z| bumpy(x, z) + 2.0));
        let o = build(&a, Style::Asphalt).remove(0);
        let deck_far = |x: f32, y: f32, _: f32| x > 20.0 && (y - 32.0).abs() <= 1.0;
        let deck_on = |x: f32, y: f32, z: f32| x > 20.0 && land_at(&a, x, z) + 1.0 > y;
        let free = roads_follow(&o.2, &change(&a, &b, DRY, &deck_far)).1;
        assert!(free.v.iter().zip(&o.2.v).filter(|(_, v)| v.p[0] > 20.0).all(|(f, v)| f.p[1] > v.p[1] + 1.5), "a deck far above locks nothing");
        let held = roads_follow(&o.2, &change(&a, &b, DRY, &deck_on)).1;
        assert!(held.v.iter().zip(&o.2.v).filter(|(_, v)| v.p[0] > 25.0).all(|(h, v)| h.p[1] == v.p[1]), "points on a deck stay");
    }

    #[test]
    fn flat_land_moves_nothing_and_far_land_moves_nothing() {
        let a = field(bumpy);
        let out = build(&a, Style::Asphalt);
        for o in &out {
            // a placed road as the editor stores it: laid, then seated (junction::lay); a shipped one as shipped (never seated)
            let mut seated = o.2.clone();
            seated.seat(&|x, z| land_at(&a, x, z), SEAT_CLEAR, 0.0);
            for m in [seated, shipped(&o.2)] {
                let (laid, after, n) = roads_follow(&m, &change(&a, &a, DRY, &on_no_deck));
                // (laid is the stage before seating: on bumpy land the road was stored seated, so only the result must match)
                assert_eq!((n, &after), (0, &m));
                let (p, n) = paint_follow(&o.3, &m, &laid, &after, &change(&a, &a, DRY, &on_no_deck));
                assert_eq!((n, &p), (0, &o.3));
                assert_eq!(walks_follow(&m, &change(&a, &a, DRY, &on_no_deck)), (m.clone(), 0));
            }
        }
        // land changed 300 m away: outside the box nothing is even looked at, and inside it the land did not change under the road
        let b = field(|x, z| bumpy(x, z) + if x > 400.0 { 5.0 } else { 0.0 });
        for area in [(380.0, -100.0, 500.0, 100.0), ALL] {
            let c = LandChange { old: &a, new: &b, water: DRY, fixed: &on_no_deck, area };
            for o in &out {
                let mut seated = o.2.clone();
                seated.seat(&|x, z| land_at(&a, x, z), SEAT_CLEAR, 0.0);
                assert_eq!(roads_follow(&seated, &c).2, 0);
                assert_eq!(roads_follow(&shipped(&o.2), &c).2, 0);
            }
        }
    }

    #[test]
    fn a_shipped_road_on_raised_land_keeps_every_offset() {
        let a = field(bumpy);
        let b: Vec<f32> = a.iter().map(|y| y + 7.5).collect();
        let c = change(&a, &b, DRY, &on_no_deck);
        for o in build(&a, Style::Asphalt) {
            let base = shipped(&o.2);
            let (laid, after, n) = roads_follow(&base, &c);
            assert_eq!(n, base.v.len());
            assert_eq!(laid, after, "the land came through nowhere it did not already");
            for (v, w) in base.v.iter().zip(&after.v) {
                let off0 = v.p[1] - land_at(&a, v.p[0], v.p[2]);
                let off1 = w.p[1] - land_at(&b, w.p[0], w.p[2]);
                assert!((off0 - off1).abs() < 1e-4, "{off0} {off1}");
                assert!((0..3).all(|k| (v.n[k] - w.n[k]).abs() < 1e-4));
            }
            // its paint goes with it
            let (paint, _) = paint_follow(&o.3, &base, &laid, &after, &c);
            for (v, w) in o.3.v.iter().zip(&paint.v) {
                assert!((w.p[1] - v.p[1] - 7.5).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn a_shipped_road_and_its_paint_go_down_with_the_land_too() {
        let a = field(bumpy);
        // a soft dip of up to 3 m round (60, 10)
        let b = field(|x, z| bumpy(x, z) - 3.0 * (1.0 - ((x - 60.0).hypot(z - 10.0) / 50.0).min(1.0)));
        let c = change(&a, &b, DRY, &on_no_deck);
        let o = build(&a, Style::Asphalt).remove(0);
        let base = shipped(&o.2);
        let (laid, after, _) = roads_follow(&base, &c);
        let mut down = 0;
        for (v, w) in base.v.iter().zip(&laid.v) {
            let d = land_at(&b, v.p[0], v.p[2]) - land_at(&a, v.p[0], v.p[2]);
            assert!((w.p[1] - v.p[1] - d).abs() < 1e-4);
            down += (d < -1.0) as u32;
        }
        assert!(down > 20);
        let (paint, n) = paint_follow(&o.3, &base, &laid, &after, &c);
        assert!(n > 0);
        for (v, w) in o.3.v.iter().zip(&paint.v) {
            let road = base.y_at(v.p[0], v.p[2]).unwrap();
            let now = after.y_at(v.p[0], v.p[2]).unwrap();
            assert!((w.p[1] - v.p[1] - (now - road)).abs() < 1e-3, "paint keeps its place on the road, both ways");
        }
        // Mesh::follow is two-way as well now
        let mut p2 = o.3.clone();
        p2.follow(&base, &after);
        assert!(p2.v.iter().zip(&o.3.v).any(|(a, b)| a.p[1] < b.p[1] - 0.5));
    }

    #[test]
    fn sidewalks_keep_their_tops_and_kerb_feet_over_the_land() {
        let a = field(bumpy);
        let b = field(|x, z| bumpy(x, z) + 4.0 * (1.0 - ((x - 30.0).hypot(z) / 40.0).min(1.0)));
        let w = walk(&[(0.0, 0.0), (80.0, 0.0)], 3.0, &mut |x, z| height(&a, x, z), &none, &none).remove(0).2;
        let (m, n) = walks_follow(&w, &change(&a, &b, DRY, &on_no_deck));
        assert!(n > 0);
        let mut lifted = 0;
        for (v, u) in w.v.iter().zip(&m.v) {
            let off0 = v.p[1] - land_at(&a, v.p[0], v.p[2]);
            let off1 = u.p[1] - land_at(&b, u.p[0], u.p[2]);
            // each point keeps its height over the land, or is lifted where the land between corners came up through the band
            assert!(off1 >= off0 - 1e-4, "never lower over the land: {off0} -> {off1}");
            lifted += (off1 > off0 + 1e-3) as u32;
            if v.n[1] <= 0.5 {
                assert_eq!(v.n, u.n, "kerb walls keep their normals");
            }
        }
        // the jagged notches seen live: no flat triangle has the new land coming through it more than it did on the old land
        let (new_land, old_land) = (|x: f32, z: f32| land_at(&b, x, z), |x: f32, z: f32| land_at(&a, x, z));
        for k in 0..m.t.len() {
            if m.t[k].iter().all(|&i| m.v[i as usize].n[1] >= 0.5) {
                assert!(m.lack(k, &new_land, 0.0) <= SINK_MIN.max(w.lack(k, &old_land, 0.0) + SINK_SLACK) + 1e-3, "triangle {k} pokes");
            }
        }
        println!("{lifted} sidewalk points lifted over the bump");
    }

    #[test]
    fn a_bridge_deck_never_moves() {
        let a = field(bumpy);
        let b: Vec<f32> = a.iter().map(|y| y + 2.0).collect();
        let deck = |x: f32, _: f32, _: f32| x > 50.0;
        let c = change(&a, &b, DRY, &deck);
        let o = build(&a, Style::Asphalt).remove(0);
        for base in [o.2.clone(), shipped(&o.2)] {
            let (_, after, _) = roads_follow(&base, &c);
            for (v, w) in base.v.iter().zip(&after.v) {
                if v.p[0] > 50.0 {
                    assert_eq!(v, w);
                } else {
                    assert!(w.p[1] > v.p[1] + 1.0);
                }
            }
            assert!(walks_follow(&base, &c).0.v.iter().zip(&base.v).all(|(w, v)| v.p[0] <= 50.0 || v == w));
        }
    }

    #[test]
    fn a_road_on_a_slab_stays_on_the_slab_and_one_on_the_bottom_stays_on_the_bottom() {
        let water = 5.0;
        let sea = field(|_, _| 0.0);
        let deeper = field(|_, _| 2.0);
        let risen = field(|_, _| 8.0);
        let solid = road(&[(0.0, 0.0), (60.0, 0.0)], Style::Asphalt, 12.0, &mut |x, z| height(&sea, x, z).max(water + FLOAT), &none, &none).remove(0).2;
        assert!(solid.v.iter().all(|v| (v.p[1] - (water + FLOAT + LIFT)).abs() < 1e-4));
        let (_, s, n) = roads_follow(&solid, &change(&sea, &deeper, water, &on_no_deck));
        assert_eq!((n, &s), (0, &solid), "the bottom moved under the slab: the slab stays");
        let (_, s, _) = roads_follow(&solid, &change(&sea, &risen, water, &on_no_deck));
        assert!(s.v.iter().all(|v| (v.p[1] - 8.2).abs() < 1e-4), "land over the water: it lies on the land");
        let bottom = road(&[(0.0, 0.0), (60.0, 0.0)], Style::Asphalt, 12.0, &mut |x, z| height(&sea, x, z), &none, &|x, z| height(&sea, x, z) < water).remove(0).2;
        assert!(bottom.v.iter().all(|v| (v.p[1] - 0.2).abs() < 1e-4));
        let (_, s, _) = roads_follow(&bottom, &change(&sea, &deeper, water, &on_no_deck));
        assert!(s.v.iter().all(|v| (v.p[1] - 2.2).abs() < 1e-4));
    }

    #[test]
    fn a_stroke_and_its_undo_are_exact() {
        let (a, b) = (field(bumpy), field(smoothed));
        let o = build(&a, Style::Asphalt).remove(0);
        // undo keeps the stroke's first mesh: it writes back byte for byte, and the followed one round trips through the file form
        let base = shipped(&o.2);
        let bytes = base.write();
        let (_, after, _) = roads_follow(&base, &change(&a, &b, DRY, &on_no_deck));
        assert_ne!(after.write(), bytes);
        assert_eq!(Mesh::parse(&after.write()).unwrap().write(), after.write());
        assert_eq!(base.write(), bytes);
        // following there and back: a placed road (seated when it was placed, as add_road does) is laid and seated again exactly as
        // it was; a shipped one comes back within float noise (before seating: the seat only ever lifts)
        let mut placed = o.2.clone();
        placed.seat(&|x, z| land_at(&a, x, z), SEAT_CLEAR, 0.0);
        let there = roads_follow(&placed, &change(&a, &b, DRY, &on_no_deck)).1;
        assert_eq!(roads_follow(&there, &change(&b, &a, DRY, &on_no_deck)).1, placed);
        let there = roads_follow(&base, &change(&a, &b, DRY, &on_no_deck)).0;
        let back = roads_follow(&there, &change(&b, &a, DRY, &on_no_deck)).0;
        assert!(back.v.iter().zip(&base.v).all(|(x, y)| (x.p[1] - y.p[1]).abs() < 1e-4));
        // a live stroke is worked out from its first mesh every time, so many small steps end where one big one does
        let mid = field(|x, z| (bumpy(x, z) + smoothed(x, z)) * 0.5);
        let _ = roads_follow(&o.2, &change(&a, &mid, DRY, &on_no_deck));
        assert_eq!(roads_follow(&o.2, &change(&a, &b, DRY, &on_no_deck)).1, roads_follow(&o.2, &change(&a, &b, DRY, &on_no_deck)).1);
    }

    fn factory() -> Option<(Vec<u8>, Vec<u8>, Vec<f32>)> {
        let d = crate::grid::FACTORY_DATA;
        let (hdr, pak) = (std::fs::read(format!(r"{d}\World.hdr")).ok()?, std::fs::read(format!(r"{d}\World.pak")).ok()?);
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat")?;
        let h = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Some((hdr, pak, h))
    }

    /// the shipped meshes themselves on the shipped land: raised evenly, every vertex keeps its offset, nothing is seated, no paint
    /// leaves its road; land that did not change moves nothing and writes back byte for byte
    #[test]
    fn the_shipped_meshes_keep_their_offsets_on_raised_land() {
        let Some((hdr, pak, h)) = factory() else { return };
        let up: Vec<f32> = h.iter().map(|y| y + 7.5).collect();
        let (mut parts, mut verts) = (0, 0);
        // the first 10 parts that carry all three meshes, row by row from the middle of the map (the city)
        for (xx, zz) in (180..580).map(|k| ((k % 400) % 20, (k % 400) / 20)) {
            if parts == 10 {
                break;
            }
            let get = |f: &str| {
                let name = format!("Data/Landscape/{xx:02}_{zz:02}/{f}");
                crate::pak::find(&hdr, &name).map(|(s, o)| pak[o as usize..(o + s) as usize].to_vec())
            };
            let (Some(rb), Some(pb), Some(wb)) = (get("Roads.msh"), get("RoadsSectoring.msh"), get("SideWalks.msh")) else { continue };
            let (r, p, w) = (Mesh::parse(&rb).unwrap(), Mesh::parse(&pb).unwrap(), Mesh::parse(&wb).unwrap());
            parts += 1;
            let same = change(&h, &h, DRY, &on_no_deck);
            let (laid, after, n) = roads_follow(&r, &same);
            assert_eq!((n, after.write()), (0, rb.clone()));
            assert_eq!(paint_follow(&p, &r, &laid, &after, &same).0.write(), pb);
            assert_eq!(walks_follow(&w, &same).0.write(), wb);
            let c = change(&h, &up, DRY, &on_no_deck);
            let (laid, after, n) = roads_follow(&r, &c);
            assert_eq!(n, r.v.len());
            assert_eq!(laid, after, "{xx:02}_{zz:02}: seated something");
            let (pf, _) = paint_follow(&p, &r, &laid, &after, &c);
            let (wf, _) = walks_follow(&w, &c);
            for (m0, m1) in [(&r, &after), (&p, &pf), (&w, &wf)] {
                for (v, u) in m0.v.iter().zip(&m1.v) {
                    assert!((u.p[1] - v.p[1] - 7.5).abs() < 2e-3, "{xx:02}_{zz:02}: {} -> {}", v.p[1], u.p[1]);
                    verts += 1;
                }
            }
        }
        assert!(parts == 10 && verts > 10_000, "{parts} {verts}");
    }
}
#[cfg(test)]
mod followcost {
    use super::*;

    /// how long one live update of the busiest shipped part takes (cargo test --release --lib followcost -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn one_live_update_of_the_busiest_part() {
        let d = crate::grid::FACTORY_DATA;
        let (Ok(hdr), Ok(pak)) = (std::fs::read(format!(r"{d}\World.hdr")), std::fs::read(format!(r"{d}\World.pak"))) else { return };
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let get = |xx: i32, zz: i32, f: &str| crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{f}")).and_then(|(s, o)| Mesh::parse(&pak[o as usize..(o + s) as usize]));
        let (mut best, mut at) = (0, (0, 0));
        for k in 0..400 {
            if let Some(m) = get(k % 20, k / 20, "Roads.msh") {
                if m.t.len() > best {
                    best = m.t.len();
                    at = (k % 20, k / 20);
                }
            }
        }
        let (r, p, w) = (get(at.0, at.1, "Roads.msh").unwrap(), get(at.0, at.1, "RoadsSectoring.msh").unwrap_or_default(), get(at.0, at.1, "SideWalks.msh").unwrap_or_default());
        let cx = r.v.iter().map(|v| v.p[0]).sum::<f32>() / r.v.len() as f32;
        let cz = r.v.iter().map(|v| v.p[2]).sum::<f32>() / r.v.len() as f32;
        let new: Vec<f32> = h.iter().enumerate().map(|(i, y)| { let (x, z) = crate::terrain::pos(i); y + 3.0 * (1.0 - ((x - cx).hypot(z - cz) / 60.0).min(1.0)) }).collect();
        let none = |_: f32, _: f32, _: f32| false;
        let c = LandChange { old: &h, new: &new, water: -100.0, fixed: &none, area: (cx - 68.0, cz - 68.0, cx + 68.0, cz + 68.0) };
        let t = std::time::Instant::now();
        let mut moved = 0;
        for _ in 0..10 {
            let (laid, after, n) = roads_follow(&r, &c);
            let (_, pn) = paint_follow(&p, &r, &laid, &after, &c);
            let (_, wn) = walks_follow(&w, &c);
            moved = n + pn + wn;
        }
        println!("part {:02}_{:02}: {} road tris, {} paint verts, {} walk verts; {moved} vertices moved; {:.2} ms per update", at.0, at.1, r.t.len(), p.v.len(), w.v.len(), t.elapsed().as_secs_f64() * 100.0);
    }
}

/// road() exactly as it was before the junction work (pre-build backup 2026-11-12): free strokes must still come out byte for byte
#[cfg(test)]
mod before_junctions {
    use super::*;
    pub(super) fn road_before_junctions(pts: &[(f32, f32)], style: Style, width: f32, height: &mut dyn FnMut(f32, f32) -> f32, gap: &dyn Fn(f32, f32) -> bool, exact: &dyn Fn(f32, f32) -> bool) -> Vec<(i32, i32, Mesh, Mesh)> {
        let mut out: Vec<(i32, i32, Mesh, Mesh)> = Vec::new();
        if pts.len() < 2 {
            return out;
        }
        let s = resample(&smooth(pts), STEP_M);
        let nrm = normals(&s);
        let height = core::cell::RefCell::new(height);
        let ground = |x: f32, z: f32| (height.borrow_mut())(x, z);
        let hw = (width * 0.5).max(SHOULDER + 0.5);
        let mut dist = vec![0.0f32; s.len()];
        for i in 1..s.len() {
            dist[i] = dist[i - 1] + (s[i].0 - s[i - 1].0).hypot(s[i].1 - s[i - 1].1);
        }
        let total = dist.last().copied().unwrap_or(0.0);
        let mix = |i: usize| -> Option<f32> {
            match style {
                Style::Match(a, b) => Some(a as f32 + (b as f32 - a as f32) * i as f32 / (s.len() - 1).max(1) as f32),
                Style::Fade(base, a, b) => {
                    let ease = |d: f32| {
                        let t = (d / FADE_M).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    let mut m = base as f32;
                    if let Some(a) = a {
                        m = a as f32 + (m - a as f32) * ease(dist[i]);
                    }
                    if let Some(b) = b {
                        m = b as f32 + (m - b as f32) * ease(total - dist[i]);
                    }
                    Some(m)
                }
                _ => None,
            }
        };
        let row_alpha = |i: usize| match style {
            Style::Asphalt => road_alpha(255.0),
            Style::Dirt => road_alpha(0.0),
            Style::Match(..) | Style::Fade(..) => road_alpha(mix(i).unwrap_or(255.0)),
        };
        let uv1_of = |i: usize| match style {
            Style::Asphalt => ASPHALT_UV,
            Style::Dirt => DIRT_UV,
            Style::Match(..) | Style::Fade(..) => ramp_uv(mix(i).unwrap_or(0.0)),
        };
        let cols = [(-hw, -U_EDGE, 0), (SHOULDER - hw, -U_SHOULDER, ALPHA_ROAD), (0.0, 0.0, ALPHA_ROAD), (hw - SHOULDER, U_SHOULDER, ALPHA_ROAD), (hw, U_EDGE, 0)];
        let open: Vec<bool> = s.iter().map(|p| gap(p.0, p.1)).collect();
        let mut along = 0.0;
        let mut rows: Vec<Vec<Vtx>> = Vec::with_capacity(s.len());
        let mut paint: Vec<[Vec<Vtx>; 3]> = Vec::with_capacity(s.len());
        let lines = [(SHOULDER - hw, LINE_WHITE, U_WHITE, WHITE_V_PER_M), (0.0, LINE_YELLOW, U_YELLOW, YELLOW_V_PER_M), (hw - SHOULDER, LINE_WHITE, U_WHITE, WHITE_V_PER_M)];
        for (i, (&c, &n)) in s.iter().zip(&nrm).enumerate() {
            if i > 0 {
                along += (c.0 - s[i - 1].0).hypot(c.1 - s[i - 1].1);
            }
            let end = i == 0 || i + 1 == s.len() || open[i - 1] || open[i + 1];
            // the highest ground around the vertex: over ground that was not graded (beside a shipped road) a vertex on a low
            // spot would let the bump next to it through
            let lift_y = |d: f32, up: f32| {
                let (x, z) = (c.0 + n.0 * d, c.1 + n.1 * d);
                // under water the road lies on the bottom as it is: nothing there was graded, and the highest ground around would lift it
                let h = if exact(x, z) {
                    ground(x, z)
                } else {
                    [(0.0, 0.0), (CLEAR, 0.0), (-CLEAR, 0.0), (0.0, CLEAR), (0.0, -CLEAR)].iter().fold(f32::MIN, |m, o| m.max(ground(x + o.0, z + o.1)))
                };
                [x, h + up, z]
            };
            // shipped roads carry the slope of the ground in their normals, and the game lights them with it
            let slope = |d: f32| {
                let (x, z) = (c.0 + n.0 * d, c.1 + n.1 * d);
                let (dx, dz) = (ground(x + NORMAL_M, z) - ground(x - NORMAL_M, z), ground(x, z + NORMAL_M) - ground(x, z - NORMAL_M));
                let l = (dx * dx + dz * dz + 4.0 * NORMAL_M * NORMAL_M).sqrt();
                [-dx / l, 2.0 * NORMAL_M / l, -dz / l]
            };
            rows.push(
                cols.iter()
                    .map(|&(d, u, a)| Vtx {
                        p: lift_y(d, LIFT),
                        n: slope(d),
                        col: ((if end || a == 0 { 0 } else { row_alpha(i) }) << 24) | if style == Style::Dirt { DIRT_RGB } else { WHITE_RGB },
                        uv0: [u, along * V_PER_M],
                        uv1: uv1_of(i),
                    })
                    .collect(),
            );
            paint.push(lines.map(|(d, w, (u0, u1), rate)| {
                [(d - w * 0.5, u0), (d + w * 0.5, u1)]
                    .iter()
                    .map(|&(o, u)| {
                        // a yellow dash runs v 0 to 4 over its one piece, like every shipped dash; the white lines just keep going
                        let uv = [u, if d == 0.0 { YELLOW_DASH_V * (i % 2) as f32 } else { along * rate }];
                        Vtx { p: lift_y(o, LIFT + PAINT_LIFT), n: slope(o), col: ((if end { 0 } else { ALPHA_PAINT }) << 24) | WHITE_RGB, uv0: uv, uv1: uv }
                    })
                    .collect()
            }));
        }
        for i in 0..s.len() - 1 {
            if open[i] || open[i + 1] {
                continue;
            }
            let (xx, zz) = part_key((s[i].0 + s[i + 1].0) * 0.5, (s[i].1 + s[i + 1].1) * 0.5);
            let slot = match out.iter().position(|o| o.0 == xx && o.1 == zz) {
                Some(k) => k,
                None => {
                    out.push((xx, zz, Mesh::default(), Mesh::default()));
                    out.len() - 1
                }
            };
            strip(&mut out[slot].2, &rows[i], &rows[i + 1]);
            if style == Style::Asphalt || mix(i).is_some_and(|m| m >= PAINTED_FROM) {
                for l in 0..3 {
                    // the shipped centre line is 4 m on, 4 m off: one 4 m row painted, one left out. The white edge lines are unbroken.
                    if l != YELLOW_LINE || i % 2 == 0 {
                        strip(&mut out[slot].3, &paint[i][l], &paint[i + 1][l]);
                    }
                }
            }
        }
        for o in &mut out {
            o.2.foot = None;
            o.3.foot = None;
        }
        out
    }

    fn flat(_: f32, _: f32) -> f32 {
        10.0
    }

    #[test]
    fn free_roads_are_built_exactly_as_before_the_junction_work() {
        let bumpy = |x: f32, z: f32| 10.0 + (x * 0.05).sin() * 3.0 + (z * 0.031).cos() * 2.0;
        let gap = |x: f32, _: f32| (x - 150.0).abs() < 10.0;
        let none = |_: f32, _: f32| false;
        let wet = |x: f32, _: f32| x > 170.0;
        let strokes: [&[(f32, f32)]; 4] = [&[(0.0, 0.0), (100.0, 0.0)], &[(5.0, 5.0), (60.0, 50.0), (10.0, 90.0)], &[(-60.0, 10.0), (60.0, 10.0), (200.0, -30.0)], &[(0.0, 0.0), (3.0, 1.0)]];
        let styles = [Style::Asphalt, Style::Dirt, Style::Match(30, 240), Style::Fade(0, None, Some(255)), Style::Fade(255, Some(0), Some(100))];
        let mut n = 0;
        for pts in strokes {
            for style in styles {
                for width in [7.0, 12.0, 17.0, 24.0] {
                    for (g, e) in [(&none as &dyn Fn(f32, f32) -> bool, &none as &dyn Fn(f32, f32) -> bool), (&gap, &wet)] {
                        let mut h1 = |x: f32, z: f32| bumpy(x, z);
                        let mut h2 = |x: f32, z: f32| bumpy(x, z);
                        let a = road_before_junctions(pts, style, width, &mut h1, g, e);
                        let b = road(pts, style, width, &mut h2, g, e);
                        assert_eq!(a, b, "{pts:?} {style:?} {width}");
                        for ((_, _, ra, pa), (_, _, rb, pb)) in a.iter().zip(&b) {
                            assert_eq!(ra.write(), rb.write());
                            assert_eq!(pa.write(), pb.write());
                        }
                        n += 1;
                    }
                }
            }
        }
        let mut f1 = flat;
        assert_eq!(road(&[(0.0, 0.0)], Style::Asphalt, 12.0, &mut f1, &none, &none), Vec::new());
        assert_eq!(n, 4 * 5 * 4 * 2);
    }
}
#[cfg(test)]
mod roadaudit {
    use super::*;

    /// READ ONLY (2026-11-19, player: road surfaces floating over edited land; white lines "broken" on edited chunks):
    /// every part of a data folder against the factory: road vertices over the land, paint vertices against the road under them
    /// (cargo test --release --lib roadaudit -- --ignored --nocapture; AUDIT_DATA = another Data folder)
    #[test]
    #[ignore]
    fn roads_and_paint_against_the_land() {
        let ed = std::env::var("AUDIT_DATA").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
        let fac = crate::grid::FACTORY_DATA;
        let load = |d: &str| -> Option<(Vec<u8>, Vec<u8>, Vec<f32>)> {
            let hdr = std::fs::read(format!(r"{d}\World.hdr")).ok()?;
            let pak = std::fs::read(format!(r"{d}\World.pak")).ok()?;
            let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat")?;
            let h = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            Some((hdr, pak, h))
        };
        let (Some(f), Some(p)) = (load(fac), load(&ed)) else { return };
        let raw = |d: &(Vec<u8>, Vec<u8>, Vec<f32>), xx: usize, zz: usize, file: &str| -> Option<Vec<u8>> {
            crate::pak::find(&d.0, &format!("Data/Landscape/{xx:02}_{zz:02}/{file}")).map(|(s, o)| d.1[o as usize..(o + s) as usize].to_vec())
        };
        for (label, d) in [("FACTORY", &f), ("PLAYER", &p)] {
            let h = &d.2;
            let (mut fl15, mut fl3, mut solid, mut pv, mut under_road, mut under_land, mut off_road) = (0, 0, 0, 0, 0, 0, 0);
            let mut gaps: Vec<f32> = Vec::new();
            let mut worst_float: Vec<(f32, f32, f32, String)> = Vec::new();
            let mut worst_paint: Vec<(f32, f32, f32, String)> = Vec::new();
            let mut edited = Vec::new();
            for zz in 0..20 {
                for xx in 0..20 {
                    let (rb, pb) = (raw(d, xx, zz, "Roads.msh"), raw(d, xx, zz, "RoadsSectoring.msh"));
                    let changed = rb != raw(&f, xx, zz, "Roads.msh") || pb != raw(&f, xx, zz, "RoadsSectoring.msh");
                    let roads = rb.as_deref().and_then(Mesh::parse).unwrap_or_default();
                    let paint = pb.as_deref().and_then(Mesh::parse).unwrap_or_default();
                    let tag = format!("{xx:02}_{zz:02}");
                    let (mut pf15, mut pur, mut pul) = (0, 0, 0);
                    for v in &roads.v {
                        if (v.col >> 24) < 128 {
                            continue;
                        }
                        solid += 1;
                        let over = v.p[1] - land_at(h, v.p[0], v.p[2]);
                        if over > 1.5 {
                            fl15 += 1;
                            pf15 += 1;
                            worst_float.push((over, v.p[0], v.p[2], tag.clone()));
                        }
                        if over > 3.0 {
                            fl3 += 1;
                        }
                    }
                    if !roads.t.is_empty() && !paint.v.is_empty() {
                        let lo = |k: usize| paint.v.iter().map(|v| v.p[k]).fold(f32::MAX, f32::min);
                        let hi = |k: usize| paint.v.iter().map(|v| v.p[k]).fold(f32::MIN, f32::max);
                        let area = (lo(0) - 1.0, lo(2) - 1.0, hi(0) + 1.0, hi(2) + 1.0);
                        let grid = roads.buckets(area);
                        for v in &paint.v {
                            pv += 1;
                            let land = land_at(h, v.p[0], v.p[2]);
                            match roads.tri_at(grid.at(v.p[0], v.p[2]), v.p[0], v.p[2]) {
                                Some((_, ry)) => {
                                    let gap = v.p[1] - ry;
                                    gaps.push(gap);
                                    if gap < -0.02 {
                                        under_road += 1;
                                        pur += 1;
                                        worst_paint.push((gap, v.p[0], v.p[2], tag.clone()));
                                    }
                                }
                                None => off_road += 1,
                            }
                            if v.p[1] < land - 0.02 {
                                under_land += 1;
                                pul += 1;
                            }
                        }
                    }
                    if changed && label == "PLAYER" {
                        let fp = raw(&f, xx, zz, "RoadsSectoring.msh").as_deref().and_then(Mesh::parse).map_or(0, |m| m.v.len());
                        edited.push(format!("  {tag}: road verts {} (factory {}), paint verts {} (factory {fp}); road > 1.5 m over land {pf15}; paint under its road {pur}, under the land {pul}",
                            roads.v.len(), raw(&f, xx, zz, "Roads.msh").as_deref().and_then(Mesh::parse).map_or(0, |m| m.v.len()), paint.v.len()));
                    }
                }
            }
            gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let q = |x: f32| gaps.get(((gaps.len().max(1) - 1) as f32 * x) as usize).copied().unwrap_or(0.0);
            println!("\n=== {label}: solid road verts {solid}: over the land by > 1.5 m {fl15}, > 3 m {fl3}");
            println!("    paint verts {pv}: over the road under it p1 {:+.3} p10 {:+.3} p50 {:+.3} p90 {:+.3}; UNDER its road (> 2 cm) {under_road}, under the land {under_land}, no road under {off_road}", q(0.01), q(0.1), q(0.5), q(0.9));
            for e in &edited {
                println!("{e}");
            }
            worst_float.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            worst_paint.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            for (what, list) in [("floating road", &worst_float), ("paint under the road", &worst_paint)] {
                let mut shown: Vec<(f32, f32)> = Vec::new();
                for (v, x, z, t) in list.iter() {
                    if shown.iter().any(|s| (s.0 - x).hypot(s.1 - z) < 30.0) {
                        continue;
                    }
                    shown.push((*x, *z));
                    println!("    {what}: {v:+.2} m at ({x:.0}, {z:.0}) part {t}");
                    if shown.len() >= 12 {
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod painthistory {
    use super::*;

    /// READ ONLY: the paint of the volcano parts in every saved index the editor kept (Edits\world-index-N.hdr point into the same
    /// appended World.pak), against the factory - when did the lines go, and is a placed road over each lost piece?
    #[test]
    #[ignore]
    fn paint_of_the_volcano_parts_save_by_save() {
        let ed = r"D:\Projects Overflow\City Racing Editor";
        let Ok(pak) = std::fs::read(format!(r"{ed}\Data\World.pak")) else { return };
        let fhdr = std::fs::read(format!(r"{}\World.hdr", crate::grid::FACTORY_DATA)).unwrap();
        let fpak = std::fs::read(format!(r"{}\World.pak", crate::grid::FACTORY_DATA)).unwrap();
        let parts = [(16usize, 14usize), (14, 15), (14, 13), (14, 14), (13, 14), (13, 15), (16, 15)];
        let get = |hdr: &[u8], pak: &[u8], xx: usize, zz: usize, f: &str| crate::pak::find(hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{f}")).and_then(|(s, o)| pak.get(o as usize..(o + s) as usize).and_then(Mesh::parse));
        let mut rows = vec![("factory".to_string(), fhdr.clone(), true)];
        for k in (1..=5).rev() {
            if let Ok(h) = std::fs::read(format!(r"{ed}\Edits\world-index-{k}.hdr")) {
                let t = std::fs::metadata(format!(r"{ed}\Edits\world-index-{k}.hdr")).and_then(|m| m.modified()).ok();
                let secs = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                rows.push((format!("save backup {k} (unix {secs})"), h, false));
            }
        }
        rows.push(("NOW".to_string(), std::fs::read(format!(r"{ed}\Data\World.hdr")).unwrap(), false));
        for (label, hdr, fac) in &rows {
            let pk: &[u8] = if *fac { &fpak } else { &pak };
            let cells: Vec<String> = parts.iter().map(|&(xx, zz)| {
                let p = get(hdr, pk, xx, zz, "RoadsSectoring.msh").map_or(0, |m| m.v.len());
                let r = get(hdr, pk, xx, zz, "Roads.msh").map_or(0, |m| m.v.len());
                format!("{xx:02}_{zz:02} paint {p:4} roads {r:4}")
            }).collect();
            println!("{label:<34} {}", cells.join(" | "));
        }
        // the factory paint now missing, and what lies over it now
        let nhdr = std::fs::read(format!(r"{ed}\Data\World.hdr")).unwrap();
        for &(xx, zz) in &parts {
            let Some(fp) = get(&fhdr, &fpak, xx, zz, "RoadsSectoring.msh") else { continue };
            let now = get(&nhdr, &pak, xx, zz, "RoadsSectoring.msh").unwrap_or_default();
            let roads = get(&nhdr, &pak, xx, zz, "Roads.msh").unwrap_or_default();
            let kept = |v: &Vtx| now.v.iter().any(|w| (w.p[0] - v.p[0]).abs() < 0.05 && (w.p[2] - v.p[2]).abs() < 0.05);
            let (mut lost, mut under_placed, mut under_shipped, mut bare) = (0, 0, 0, 0);
            let mut spots: Vec<(f32, f32)> = Vec::new();
            for v in &fp.v {
                if kept(v) {
                    continue;
                }
                lost += 1;
                match roads.under(v.p[0], v.p[2]) {
                    Some((uv1, _)) if placed_look(uv1) => under_placed += 1,
                    Some(_) => under_shipped += 1,
                    None => bare += 1,
                }
                if !spots.iter().any(|s| (s.0 - v.p[0]).hypot(s.1 - v.p[2]) < 25.0) {
                    spots.push((v.p[0], v.p[2]));
                }
            }
            println!("{xx:02}_{zz:02}: factory paint {} verts, {lost} gone; over the gone ones now: a placed road (newest on top) {under_placed}, a shipped road {under_shipped}, no road {bare}; at {:?}",
                fp.v.len(), spots.iter().take(6).map(|s| (s.0.round(), s.1.round())).collect::<Vec<_>>());
        }
    }
}

#[cfg(test)]
mod softerase {
    use super::*;

    fn flat(_: f32, _: f32) -> f32 {
        10.0
    }

    fn no(_: f32, _: f32) -> bool {
        false
    }

    fn a_road() -> Mesh {
        road(&[(0.0, 0.0), (120.0, 0.0)], Style::Asphalt, 17.0, &mut flat, &no, &no).remove(0).2
    }

    /// edges only one triangle uses (by position): the outline of what is left
    fn outline(m: &Mesh) -> Vec<([f32; 3], [f32; 3])> {
        let mut count: BTreeMap<((i32, i32, i32), (i32, i32, i32)), (u32, [f32; 3], [f32; 3])> = BTreeMap::new();
        for t in &m.t {
            for k in 0..3 {
                let (a, b) = (m.v[t[k] as usize].p, m.v[t[(k + 1) % 3] as usize].p);
                let (ka, kb) = (pos_key(a), pos_key(b));
                count.entry((ka.min(kb), ka.max(kb))).or_insert((0, a, b)).0 += 1;
            }
        }
        count.into_values().filter(|(n, _, _)| *n == 1).map(|(_, a, b)| (a, b)).collect()
    }

    fn d(p: [f32; 3], c: (f32, f32)) -> f32 {
        (p[0] - c.0).hypot(p[2] - c.1)
    }

    /// player 2026-11-19: erasing a road "just turned into a sawtooth". The old eraser's cut edge wanders metres off the brush
    /// circle; the new one lies exactly on it
    #[test]
    fn the_eraser_cuts_along_its_circle_not_in_a_sawtooth() {
        let c = (60.0, 1.0);
        let r = 5.0;
        // the edges the cut made: outline edges that were not the road's own outline before
        let own: Vec<([f32; 3], [f32; 3])> = outline(&a_road());
        let was_own = |a: [f32; 3], b: [f32; 3]| own.iter().any(|(p, q)| (*p == a && *q == b) || (*p == b && *q == a));
        let rim = |m: &Mesh| outline(m).into_iter().filter(|(a, b)| !was_own(*a, *b)).map(|(a, b)| (d(a, c) - r).abs().max((d(b, c) - r).abs())).fold(0.0f32, f32::max);
        let mut old = a_road();
        assert!(old.erase(c.0, c.1, r) > 0);
        let mut new = a_road();
        let mut orig = BTreeMap::new();
        assert!(erase_soft(&mut new, &[c], r, 0.0, &mut orig) > 0);
        let (wo, wn) = (rim(&old), rim(&new));
        println!("cut edge off the circle: old eraser up to {wo:.2} m, new {wn:.4} m");
        assert!(wo > 0.5, "the old sawtooth should show in this measure ({wo})");
        assert!(wn < 2e-3, "the new cut lies on the circle ({wn})");
        assert!(new.v.iter().all(|v| d(v.p, c) >= r - 2e-3), "nothing inside the brush");
    }

    /// the soft rim: opacity 1 at the cut (never 0, which marks road ends), the road's own beyond rim + fade, smoothstep between
    #[test]
    fn the_cut_fades_in_over_the_rim() {
        let base = a_road();
        let mut m = base.clone();
        let (c, r, f) = ((60.0, 1.0), 5.0, ERASE_FADE_M);
        let mut orig = BTreeMap::new();
        erase_soft(&mut m, &[c], r, f, &mut orig);
        let full = |p: [f32; 3]| base.v.iter().find(|w| w.p == p).map(alpha_of);
        for v in &m.v {
            let dd = d(v.p, c);
            if dd >= r + f + 1e-3 {
                if let Some(a) = full(v.p) {
                    assert_eq!(alpha_of(v), a, "beyond the rim nothing changes");
                }
            } else if (dd - r).abs() < 2e-3 && v.uv0[0].abs() < 0.99 {
                assert!(alpha_of(v) <= 1, "the cut itself is see-through ({} at {dd:.3})", alpha_of(v));
            }
        }
        assert!(m.v.iter().any(|v| (d(v.p, c) - (r + f)).abs() < 2e-3), "a ring of vertices where the fade starts");
        assert!(m.v.iter().filter(|v| alpha_of(v) > 0).all(|v| alpha_of(v) >= 1));
    }

    /// a stroke of many dabs fades an edge vertex by its distance to the nearest dab only, however many dabs reached it
    #[test]
    fn a_long_stroke_does_not_fade_the_edge_again_and_again() {
        let mut one = a_road();
        let mut many = a_road();
        let (r, f) = (5.0, ERASE_FADE_M);
        let mut o1 = BTreeMap::new();
        erase_soft(&mut one, &[(40.0, 30.0)], r, f, &mut o1); // nowhere near: nothing
        let mut o2 = BTreeMap::new();
        let mut dabs = Vec::new();
        for k in 0..8 {
            dabs.push((40.0 + 2.0 * k as f32, 0.0));
            erase_soft(&mut many, &dabs, r, f, &mut o2);
        }
        // every vertex in the fade band: opacity = its original x smoothstep of the distance to the nearest dab
        let base = a_road();
        for v in &many.v {
            let dmin = dabs.iter().map(|c| d(v.p, *c)).fold(f32::MAX, f32::min);
            if dmin <= r + 0.05 || dmin >= r + f - 0.05 {
                continue;
            }
            let Some(o) = o2.get(&pos_key(v.p)) else { continue };
            let s = ((dmin - r) / f).clamp(0.0, 1.0);
            let want = (*o as f32 * s * s * (3.0 - 2.0 * s)).round().max(1.0);
            assert!((alpha_of(v) as f32 - want).abs() <= 1.0, "faded {} want {want} at {dmin:.2}", alpha_of(v));
        }
        assert_eq!(one, base, "a dab off the road changes nothing");
    }
}

#[cfg(test)]
mod floatcheck {
    use super::*;

    /// READ ONLY: the player's floating road vertices: placed or shipped, how the land there moved since the factory, and how the
    /// vertex moved (shipped: against its factory twin)
    #[test]
    #[ignore]
    fn where_the_floating_road_vertices_come_from() {
        let ed = r"D:\Projects Overflow\City Racing Editor\Data";
        let fac = crate::grid::FACTORY_DATA;
        let load = |d: &str| -> Option<(Vec<u8>, Vec<u8>)> { Some((std::fs::read(format!(r"{d}\World.hdr")).ok()?, std::fs::read(format!(r"{d}\World.pak")).ok()?)) };
        let (Some(p), Some(f)) = (load(ed), load(fac)) else { return };
        let alt = |d: &(Vec<u8>, Vec<u8>)| -> Vec<f32> { let (s, o) = crate::pak::find(&d.0, "Data/Landscape/AltitudeMap.dat").unwrap(); d.1[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() };
        let (hn, hf) = (alt(&p), alt(&f));
        let mesh = |d: &(Vec<u8>, Vec<u8>), xx: usize, zz: usize| crate::pak::find(&d.0, &format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh")).and_then(|(s, o)| Mesh::parse(&d.1[o as usize..(o + s) as usize]));
        let mut rows = Vec::new();
        for zz in 0..20 {
            for xx in 0..20 {
                let Some(m) = mesh(&p, xx, zz) else { continue };
                let fm = mesh(&f, xx, zz).unwrap_or_default();
                for v in &m.v {
                    if (v.col >> 24) < 128 {
                        continue;
                    }
                    let over = v.p[1] - land_at(&hn, v.p[0], v.p[2]);
                    if over > 1.5 {
                        let twin = fm.v.iter().find(|w| (w.p[0] - v.p[0]).abs() < 0.01 && (w.p[2] - v.p[2]).abs() < 0.01);
                        rows.push((over, v.p, placed_look(v.uv1), land_at(&hn, v.p[0], v.p[2]) - land_at(&hf, v.p[0], v.p[2]), twin.map(|w| v.p[1] - w.p[1])));
                    }
                }
            }
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (over, p, placed, dland, dv) in rows.iter().take(20) {
            println!("{over:+6.2} m over land at ({:.1}, {:.1}, {:.1}) {}: land since factory {dland:+.2}, vertex since factory {}", p[0], p[1], p[2], if *placed { "PLACED " } else { "shipped" }, dv.map_or("(no twin)".to_string(), |d| format!("{d:+.2}")));
        }
        println!("{} vertices over 1.5 m", rows.len());
    }
}

#[cfg(test)]
mod brushcheck {
    use super::*;

    /// a placed asphalt road along x at z 0, 120 m, on flat land at 10 m (all of it in one part's mesh here)
    fn asphalt() -> Mesh {
        let mut m = Mesh::default();
        let mut h = |_: f32, _: f32| 10.0;
        for (_, _, r, _) in road(&[(5.0, -60.0), (115.0, -60.0)], Style::Asphalt, 14.0, &mut h, &|_, _| false, &|_, _| false) {
            assert!(m.append(&r));
        }
        m
    }

    #[test]
    fn the_look_brush_paints_dirt_into_asphalt_under_it_and_only_there() {
        let before = asphalt();
        let mut m = before.clone();
        let n = brush_vertices(&mut m, RoadBrush::Look(0.0), 60.0, 10.2, -60.0, 12.0);
        assert!(n > 0);
        for (a, b) in m.v.iter().zip(&before.v) {
            let d = (a.p[0] - 60.0).hypot(a.p[2] + 60.0);
            if d < 6.0 {
                // the middle: dirt, and as see-through as dirt is (an end / edge vertex stays 0)
                assert!(placed_mix(a.uv1) < 1.0, "mix {} at {d}", placed_mix(a.uv1));
                if alpha_of(b) > 0 {
                    assert!((alpha_of(a) as i32 - ALPHA_DIRT as i32).abs() <= 1, "alpha {}", alpha_of(a));
                } else {
                    assert_eq!(alpha_of(a), 0);
                }
            } else if d >= 12.0 {
                assert_eq!(a, b, "a vertex outside the brush changed");
            }
            assert!(placed_look(a.uv1), "every vertex still looks into the editor's part of the mask");
            assert_eq!((a.p, a.n, a.uv0, a.col & 0xFF_FFFF), (b.p, b.n, b.uv0, b.col & 0xFF_FFFF));
        }
        // half way: half way; painting the same target again changes nothing more in the middle
        let mut h = before.clone();
        brush_vertices(&mut h, RoadBrush::Look(127.5), 60.0, 10.2, -60.0, 12.0);
        let mid = h.v.iter().filter(|v| (v.p[0] - 60.0).hypot(v.p[2] + 60.0) < 6.0).map(|v| placed_mix(v.uv1)).fold(0.0f32, f32::max);
        assert!((mid - 127.5).abs() < 2.5, "{mid}");
        let again = h.clone();
        brush_vertices(&mut h, RoadBrush::Look(127.5), 60.0, 10.2, -60.0, 12.0);
        assert!(h.v.iter().zip(&again.v).filter(|(a, _)| (a.p[0] - 60.0).hypot(a.p[2] + 60.0) < 6.0).all(|(a, b)| a == b));
        // another level (a deck 15 m up) is not touched
        let mut up = before.clone();
        assert_eq!(brush_vertices(&mut up, RoadBrush::Look(0.0), 60.0, 25.0, -60.0, 12.0), 0);
    }

    #[test]
    fn opacity_never_makes_a_road_end_and_tint_keeps_the_opacity() {
        let before = asphalt();
        let mut m = before.clone();
        brush_vertices(&mut m, RoadBrush::Opacity(1), 60.0, f32::NAN, -60.0, 12.0);
        for (a, b) in m.v.iter().zip(&before.v) {
            if alpha_of(b) == 0 {
                assert_eq!(alpha_of(a), 0);
            } else {
                assert!(alpha_of(a) >= 1, "a vertex that showed became 0 (a road end to the junction code)");
            }
        }
        assert!(m.v.iter().any(|v| alpha_of(v) == 1));
        let mut t = before.clone();
        brush_vertices(&mut t, RoadBrush::Tint(TINTS[3].1), 60.0, f32::NAN, -60.0, 12.0);
        let middle: Vec<&Vtx> = t.v.iter().filter(|v| (v.p[0] - 60.0).hypot(v.p[2] + 60.0) < 6.0).collect();
        assert!(middle.iter().all(|v| v.col & 0xFF_FFFF == 0xD6_9876), "{:06X}", middle[0].col & 0xFF_FFFF);
        assert!(t.v.iter().zip(&before.v).all(|(a, b)| alpha_of(a) == alpha_of(b) && a.uv1 == b.uv1));
        // Original takes the tint away again
        brush_vertices(&mut t, RoadBrush::Tint(TINTS[0].1), 60.0, f32::NAN, -60.0, 12.0);
        assert!(t.v.iter().filter(|v| (v.p[0] - 60.0).hypot(v.p[2] + 60.0) < 6.0).all(|v| v.col & 0xFF_FFFF == 0xFF_FFFF));
        // a shipped vertex (it looks elsewhere in the mask) takes opacity and tint, never the placed look
        let mut s = before.clone();
        for v in s.v.iter_mut() {
            v.uv1 = [0.5, 0.5];
        }
        assert_eq!(brush_vertices(&mut s.clone(), RoadBrush::Look(0.0), 60.0, f32::NAN, -60.0, 12.0), 0);
        assert!(brush_vertices(&mut s, RoadBrush::Tint(TINTS[1].1), 60.0, f32::NAN, -60.0, 12.0) > 0);
        assert_eq!(brush_weight(0.0, 10.0), 1.0);
        assert_eq!(brush_weight(10.0, 10.0), 0.0);
        assert!(brush_weight(7.5, 10.0) > 0.0 && brush_weight(7.5, 10.0) < 1.0);
    }

    /// crown vertices (u 0) of the mesh, by x, with their look
    fn crowns(m: &Mesh) -> Vec<(f32, f32)> {
        let mut c: Vec<(f32, f32)> = m.v.iter().filter(|v| v.uv0[0].abs() < 1e-4).map(|v| (v.p[0], placed_mix(v.uv1))).collect();
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        c.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-3);
        c
    }

    fn area_xz(m: &Mesh) -> f32 {
        m.t.iter()
            .map(|t| {
                let (a, b, c) = (m.v[t[0] as usize].p, m.v[t[1] as usize].p, m.v[t[2] as usize].p);
                ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs() * 0.5
            })
            .sum()
    }

    /// player 2026-11-27 (modal "Softer look-patch edges"): a look patch on a placed road fades over rows a metre apart, not the
    /// road's 4 m rows; the road covers the very same ground; only the segments the dab changes are cut; a second dab cuts nothing
    #[test]
    fn a_look_patch_fades_over_rows_a_metre_apart() {
        let before = asphalt();
        let mut m = before.clone();
        assert!(brush_road(&mut m, RoadBrush::Look(0.0), 60.0, 10.2, -60.0, 8.0) > 0);
        let c = crowns(&m);
        // under the brush and round it the crown rows are at most BRUSH_ROW_M apart
        let near: Vec<f32> = c.iter().filter(|p| (p.0 - 60.0).abs() < 8.0).map(|p| p.0).collect();
        assert!(near.windows(2).all(|w| w[1] - w[0] <= BRUSH_ROW_M + 1e-3), "{near:?}");
        // far away the road keeps its 4 m rows (nothing cut there)
        let far: Vec<f32> = c.iter().filter(|p| p.0 > 90.0).map(|p| p.0).collect();
        assert!(far.windows(2).all(|w| w[1] - w[0] > 3.0), "{far:?}");
        // the fade: several rows between dirt and asphalt on each side (was at most one with 4 m rows)
        for side in [-1.0f32, 1.0] {
            let mid = c.iter().filter(|p| (p.0 - 60.0) * side > 0.0 && p.1 > 10.0 && p.1 < 245.0).count();
            assert!(mid >= 3, "side {side}: {mid} rows in the fade, {c:?}");
        }
        assert!(c.iter().filter(|p| (p.0 - 60.0).abs() < 3.0).all(|p| p.1 < 1.0), "dirt in the middle");
        // the same ground covered, no vertex left over, the same opacity rules (edge columns see-through)
        assert!((area_xz(&m) - area_xz(&before)).abs() < area_xz(&before) * 1e-4);
        let mut used = vec![false; m.v.len()];
        m.t.iter().flatten().for_each(|&i| used[i as usize] = true);
        assert!(used.iter().all(|&u| u));
        assert!(m.v.iter().filter(|v| v.uv0[0].abs() > 0.99).all(|v| alpha_of(v) == 0));
        assert!(m.v.iter().all(|v| placed_look(v.uv1)));
        // again on the same spot: no more rows
        let again = m.clone();
        let mut m2 = m.clone();
        refine_under(&mut m2, RoadBrush::Look(255.0), 60.0, 10.2, -60.0, 8.0);
        assert_eq!(m2.v.len(), again.v.len());
        // the same target again: nothing to change, nothing cut
        let mut m3 = before.clone();
        assert_eq!(refine_under(&mut m3, RoadBrush::Look(255.0), 60.0, 10.2, -60.0, 8.0), 0);
        assert_eq!(m3, before);
    }

    /// the junction code reads the cut road as before: the same ends, each a five-column segment, the end segments never cut
    #[test]
    fn cut_rows_keep_every_road_end_the_junction_code_reads() {
        let before = asphalt();
        let mut m = before.clone();
        // over the start of the road: the end segment itself stays whole
        brush_road(&mut m, RoadBrush::Tint(TINTS[3].1), 8.0, 10.2, -60.0, 10.0);
        assert!(m.v.len() > before.v.len(), "rows were added next to the end");
        let ends = |m: &Mesh| {
            let map: BTreeMap<crate::junction::Key, Mesh> = [((0usize, crate::junction::ROADS), m.clone())].into_iter().collect();
            let mut e: Vec<([i32; 3], usize, i32)> = crate::junction::end_rows(&map, &|_, _| true)
                .iter()
                .map(|e| (e.at.map(|v| (v * 100.0).round() as i32), e.seg.near.len(), (e.seg.len * 100.0).round() as i32))
                .collect();
            e.sort();
            e
        };
        let (e0, e1) = (ends(&before), ends(&m));
        assert_eq!(e0.len(), 2);
        assert_eq!(e0, e1, "the road's ends as the junction code sees them");
        // Level road / Cut road read the same centre line and width from the cut road (more points where it was cut)
        let line = |m: &Mesh| {
            // the road lies in map part 10_10 (x 0..120, z 0..-120): part 10 * 20 + 10
            let map: BTreeMap<crate::junction::Key, Mesh> = [((210usize, crate::junction::ROADS), m.clone())].into_iter().collect();
            crate::junction::road_line(&map, (20.0, 10.2, -60.0), (100.0, 10.2, -60.0)).unwrap()
        };
        let (l0, l1) = (line(&before), line(&m));
        assert!((l0.1 - l1.1).abs() < 0.05, "half width {} -> {}", l0.1, l1.1);
        assert!(l1.0.len() >= l0.0.len());
        assert!(l1.0.iter().all(|p| (p.1 + 60.0).abs() < 0.05 && p.0 >= 19.0 && p.0 <= 101.0), "{:?}", l1.0);
        assert!((l1.0.first().unwrap().0 - l0.0.first().unwrap().0).abs() < 4.01 && (l1.0.last().unwrap().0 - l0.0.last().unwrap().0).abs() < 4.01);
        // and with a cut stretch inside the two clicks
        let mut c = before.clone();
        brush_road(&mut c, RoadBrush::Look(0.0), 60.0, 10.2, -60.0, 8.0);
        let l2 = line(&c);
        assert!((l2.1 - l0.1).abs() < 0.05 && l2.0.len() > l0.0.len());
        assert!(l2.0.windows(2).all(|w| w[1].0 > w[0].0), "the line runs one way, point by point: {:?}", l2.0);
    }

    /// a placed vertex in the dirt corner blended with one in the ramp strip looks up the blend in the ramp strip, never open map
    #[test]
    fn a_blend_between_a_corner_and_the_ramp_stays_in_the_ramp() {
        let a = Vtx { p: [0.0; 3], n: [0.0, 1.0, 0.0], col: 0xCA_FF_FF_FF, uv0: [0.0, 0.0], uv1: DIRT_UV };
        let b = Vtx { uv1: ramp_uv(255.0), ..a };
        let h = lerp_vtx(&a, &b, 0.5);
        assert!(placed_look(h.uv1));
        assert!((placed_mix(h.uv1) - 127.5).abs() < 2.5, "{}", placed_mix(h.uv1));
        // two ramp spots: the plain blend, as before
        let c = Vtx { uv1: ramp_uv(51.0), ..a };
        assert_eq!(lerp_vtx(&c, &b, 0.5).uv1, [c.uv1[0] + (b.uv1[0] - c.uv1[0]) * 0.5, c.uv1[1] + (b.uv1[1] - c.uv1[1]) * 0.5]);
    }

    /// READ ONLY (RF_DATA = a Data folder): look dabs all over the player's placed roads, every part. After each part: the same
    /// ground covered, the same road ends for the junction code, no stray vertex, every placed vertex still in a reserved spot
    #[test]
    #[ignore]
    fn refine_on_the_players_roads() {
        let Ok(d) = std::env::var("RF_DATA") else { return };
        let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (mut parts, mut dabs, mut rows) = (0, 0, 0);
        for zz in 0..20 {
            for xx in 0..20 {
                let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh")) else { continue };
                let Some(before) = Mesh::parse(&pak[o as usize..(o + s) as usize]) else { continue };
                let spots: Vec<[f32; 3]> = before.v.iter().filter(|v| v.uv0[0].abs() < 1e-4 && placed_look(v.uv1)).map(|v| v.p).step_by(7).collect();
                if spots.is_empty() {
                    continue;
                }
                parts += 1;
                let mut m = before.clone();
                for (k, p) in spots.iter().enumerate() {
                    let b = match k % 3 {
                        0 => RoadBrush::Look(if k % 2 == 0 { 255.0 } else { 0.0 }),
                        1 => RoadBrush::Opacity(90),
                        _ => RoadBrush::Tint(TINTS[k % TINTS.len()].1),
                    };
                    let n0 = m.v.len();
                    brush_road(&mut m, b, p[0], p[1], p[2], 6.0 + (k % 4) as f32 * 3.0);
                    rows += (m.v.len() - n0) / 10;
                    dabs += 1;
                }
                let key = (xx + zz * 20) as usize;
                let ends = |m: &Mesh| {
                    let map: BTreeMap<crate::junction::Key, Mesh> = [((key, crate::junction::ROADS), m.clone())].into_iter().collect();
                    let mut e: Vec<([i32; 3], usize)> = crate::junction::end_rows(&map, &|_, _| true).iter().map(|e| (e.at.map(|v| (v * 100.0).round() as i32), e.seg.near.len())).collect();
                    e.sort();
                    e
                };
                let (a0, a1) = (area_xz(&before), area_xz(&m));
                assert!((a1 - a0).abs() <= a0 * 1e-4 + 0.01, "{xx:02}_{zz:02}: area {a0} -> {a1}");
                assert_eq!(ends(&before), ends(&m), "{xx:02}_{zz:02}: road ends");
                let mut used = vec![false; m.v.len()];
                m.t.iter().flatten().for_each(|&i| used[i as usize] = true);
                assert!(used.iter().all(|&u| u), "{xx:02}_{zz:02}: a stray vertex");
                let placed = |m: &Mesh| m.v.iter().filter(|v| placed_look(v.uv1)).count();
                assert!(placed(&m) >= placed(&before), "{xx:02}_{zz:02}: a placed vertex looks into open map");
                assert!(m.v.len() <= MAX_VERTS);
            }
        }
        println!("RF {parts} parts with placed roads, {dabs} dabs, about {rows} segments cut");
        assert!(parts > 0);
    }

    /// READ ONLY, for the live test tbrush.py: a saved world against the world it started from, at spots (BR_NOW and BR_WAS Data
    /// folders, BR_SPOTS "x,z,r;x,z,r"). Per spot and file: the vertices within r of it, placed / shipped, the placed look, the
    /// opacity and colour, and the lane paint's white / yellow vertices there
    #[test]
    #[ignore]
    fn brushaudit() {
        let (Ok(now), Ok(was), Ok(spots)) = (std::env::var("BR_NOW"), std::env::var("BR_WAS"), std::env::var("BR_SPOTS")) else { return };
        let load = |dir: &str| (std::fs::read(format!(r"{dir}\World.hdr")).unwrap(), std::fs::read(format!(r"{dir}\World.pak")).unwrap());
        let worlds = [("was", load(&was)), ("now", load(&now))];
        for spot in spots.split(';') {
            let v: Vec<f32> = spot.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            let (x, z, r) = (v[0], v[1], v[2]);
            let (xx, zz) = (((x + 1200.0) / 120.0) as usize, ((1200.0 - z) / 120.0) as usize);
            for file in ["Roads.msh", "RoadsSectoring.msh"] {
                for (label, (hdr, pak)) in &worlds {
                    let m = crate::pak::find(hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{file}"))
                        .and_then(|(s, o)| Mesh::parse(&pak[o as usize..(o + s) as usize]))
                        .unwrap_or_default();
                    let near: Vec<&Vtx> = m.v.iter().filter(|q| (q.p[0] - x).hypot(q.p[2] - z) <= r).collect();
                    let placed: Vec<f32> = near.iter().filter(|q| placed_look(q.uv1)).map(|q| placed_mix(q.uv1)).collect();
                    let shown: Vec<u32> = near.iter().map(|q| alpha_of(q)).filter(|&a| a > 0).collect();
                    let mean = |s: &[f32]| if s.is_empty() { f32::NAN } else { s.iter().sum::<f32>() / s.len() as f32 };
                    let rgb: Vec<[f32; 3]> = near.iter().map(|q| [(q.col >> 16 & 255) as f32, (q.col >> 8 & 255) as f32, (q.col & 255) as f32]).collect();
                    let ch = |k: usize| mean(&rgb.iter().map(|c| c[k]).collect::<Vec<_>>());
                    let (white, yellow) = (near.iter().filter(|q| q.uv0[0] < 0.5).count(), near.iter().filter(|q| q.uv0[0] >= 0.5).count());
                    if file == "Roads.msh" {
                        let map: BTreeMap<crate::junction::Key, Mesh> = [((zz * 20 + xx, crate::junction::ROADS), m.clone())].into_iter().collect();
                        let mut e: Vec<[i32; 3]> = crate::junction::end_rows(&map, &|_, _| true).iter().map(|e| e.at.map(|v| (v * 10.0).round() as i32)).collect();
                        e.sort();
                        let rows = m.v.iter().filter(|q| q.uv0[0].abs() < 1e-4 && (q.p[0] - x).hypot(q.p[2] - z) <= r).count();
                        let placed_ok = m.v.iter().filter(|q| placed_look(q.uv1)).count();
                        println!("BR ({x},{z}) {label}: road ends {} {:?} | crown vertices near {rows} | placed {placed_ok}", e.len(), &e[..e.len().min(4)]);
                    }
                    println!(
                        "BR ({x},{z}) r {r} {xx:02}_{zz:02} {file:<18} {label}: {:>5} verts, {:>4} near | placed {:>4} look {:>5.1} | shipped {:>4} | alpha {:>5.1} (min {:>3}) | rgb {:.0} {:.0} {:.0} | paint u<.5 {white} u>=.5 {yellow}",
                        m.v.len(),
                        near.len(),
                        placed.len(),
                        mean(&placed),
                        near.len() - placed.len(),
                        mean(&shown.iter().map(|&a| a as f32).collect::<Vec<_>>()),
                        shown.iter().min().copied().unwrap_or(0),
                        ch(0),
                        ch(1),
                        ch(2)
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod restorecheck {
    use super::*;

    /// what the game shows at a point: 1 - product of (1 - alpha) of every triangle there, and the highest surface's height
    fn show(m: &Mesh, x: f32, z: f32) -> (f32, f32) {
        let (mut t, mut y) = (1.0f32, f32::MIN);
        for tri in &m.t {
            let v = [m.v[tri[0] as usize], m.v[tri[1] as usize], m.v[tri[2] as usize]];
            let det = (v[1].p[0] - v[0].p[0]) * (v[2].p[2] - v[0].p[2]) - (v[2].p[0] - v[0].p[0]) * (v[1].p[2] - v[0].p[2]);
            if det.abs() < 1e-9 {
                continue;
            }
            let s = ((x - v[0].p[0]) * (v[2].p[2] - v[0].p[2]) - (v[2].p[0] - v[0].p[0]) * (z - v[0].p[2])) / det;
            let u = ((v[1].p[0] - v[0].p[0]) * (z - v[0].p[2]) - (x - v[0].p[0]) * (v[1].p[2] - v[0].p[2])) / det;
            if s < -1e-5 || u < -1e-5 || s + u > 1.0 + 1e-5 {
                continue;
            }
            let w = [1.0 - s - u, s, u];
            let a = (0..3).map(|k| w[k] * alpha_of(&v[k]) as f32).sum::<f32>() / 255.0;
            t *= 1.0 - a.clamp(0.0, 1.0);
            if a > 0.004 {
                y = y.max((0..3).map(|k| w[k] * v[k].p[1]).sum());
            }
        }
        (1.0 - t, y)
    }

    /// READ ONLY: a saved world's Roads AND SideWalks of part 11_13 against the factory over a disc (VS_DATA folder, VS_AT "x,z,r")
    #[test]
    #[ignore]
    fn saved_surfaces_against_the_factory() {
        let (Ok(d), Ok(at)) = (std::env::var("VS_DATA"), std::env::var("VS_AT")) else { return };
        let v: Vec<f32> = at.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        let read = |dir: &str, file: &str| -> Mesh {
            let hdr = std::fs::read(format!(r"{dir}\World.hdr")).unwrap();
            let pak = std::fs::read(format!(r"{dir}\World.pak")).unwrap();
            let (s, o) = crate::pak::find(&hdr, &format!("Data/Landscape/11_13/{file}")).unwrap();
            Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap()
        };
        for file in ["Roads.msh", "SideWalks.msh"] {
            let (now, fac) = (read(&d, file), read(crate::grid::FACTORY_DATA, file));
            let k = (v[2] / 0.25) as i32;
            let (mut worst, mut n) = (0.0f32, 0);
            for i in -k..=k {
                for j in -k..=k {
                    let (x, z) = (v[0] + i as f32 * 0.25 + 0.013, v[1] + j as f32 * 0.25 + 0.017);
                    if (x - v[0]).hypot(z - v[1]) <= v[2] {
                        worst = worst.max((show(&now, x, z).0 - show(&fac, x, z).0).abs());
                        n += 1;
                    }
                }
            }
            println!("VS {file}: {} vertices now, {} factory; {n} points, worst {worst:.4} off the factory", now.v.len(), fac.v.len());
        }
    }

    fn placed_tris(m: &Mesh) -> Vec<[Vtx; 3]> {
        m.t.iter().map(|t| t.map(|i| m.v[i as usize])).filter(|t| t.iter().all(|v| placed_look(v.uv1))).collect()
    }

    /// the player's erased shipped asphalt (2026-11-22, (491.8, -556.2): factory 0.94, now 0.01): erased with the real soft eraser,
    /// then restored. Opacity and height as the factory made them, a placed road beside it untouched, twice = once, and on raised
    /// land the restored piece sits at its factory gap over the new land
    #[test]
    fn restore_brush_puts_the_erased_shipped_road_back_exactly() {
        let d = crate::grid::FACTORY_DATA;
        let (Ok(hdr), Ok(pak)) = (std::fs::read(format!(r"{d}\World.hdr")), std::fs::read(format!(r"{d}\World.pak"))) else { return };
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/11_13/Roads.msh").unwrap();
        let fac = Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap();
        // a placed dirt road 22 m away, in the same part
        let mut base = fac.clone();
        let mut height = |x: f32, z: f32| land_at(&h, x, z);
        for (xx, zz, r, _) in road(&[(160.0, -380.0), (200.0, -380.0)], Style::Dirt, 10.0, &mut height, &|_, _| false, &|_, _| false) {
            if (xx, zz) == (11, 13) {
                assert!(base.append(&r));
            }
        }
        let placed_before = placed_tris(&base);
        assert!(!placed_before.is_empty());
        let (c, r) = ((178.0f32, -402.0f32), 6.0f32);
        let mut m = base.clone();
        let mut orig = BTreeMap::new();
        assert!(erase_soft(&mut m, &[c], r, ERASE_FADE_M, &mut orig) > 0);
        assert!(show(&m, c.0, c.1).0 < 0.01, "the eraser left road at the centre");
        // the brush over the hole and its faded rim
        let rb = r + ERASE_FADE_M + 0.5;
        let n = restore_shipped(&mut m, &fac, &h, &h, c.0, c.1, rb);
        assert!(n > 0);
        let check = |m: &Mesh, lift: f32| {
            let mut worst = (0.0f32, 0.0f32);
            for i in -40..=40 {
                for j in -40..=40 {
                    let (x, z) = (c.0 + i as f32 * 0.25 + 0.013, c.1 + j as f32 * 0.25 + 0.017);
                    if (x - c.0).hypot(z - c.1) > rb + 1.0 {
                        continue;
                    }
                    let (a, y) = show(m, x, z);
                    let (fa, fy) = show(&base, x, z);
                    if (a - fa).abs() > 0.01 && worst.0 <= 0.01 {
                        println!("  first bad point ({x:.2}, {z:.2}), {:.2} m from the centre: shows {a:.3} at y {y}, factory {fa:.3} at y {fy}", (x - c.0).hypot(z - c.1));
                    }
                    worst.0 = worst.0.max((a - fa).abs());
                    if fa > 0.05 {
                        worst.1 = worst.1.max((y - fy - lift).abs());
                    }
                }
            }
            worst
        };
        let (da, dy) = check(&m, 0.0);
        println!("restored {n} factory triangles: opacity off the factory by {da:.4}, height by {dy:.4} m");
        assert!(da < 0.01 && dy < 0.002, "{da} {dy}");
        assert_eq!(placed_tris(&m), placed_before, "the placed road changed");
        // twice = once (same look, no runaway vertices)
        let once = m.clone();
        restore_shipped(&mut m, &fac, &h, &h, c.0, c.1, rb);
        assert!(check(&m, 0.0).0 < 0.01 && m.v.len() <= once.v.len() + 64, "{} -> {}", once.v.len(), m.v.len());
        // land 2 m higher than the factory everywhere: the restored piece sits 2 m higher too, nothing floats or sinks
        let up: Vec<f32> = h.iter().map(|y| y + 2.0).collect();
        let mut hole = base.clone();
        erase_soft(&mut hole, &[c], r, ERASE_FADE_M, &mut BTreeMap::new());
        restore_shipped(&mut hole, &fac, &up, &h, c.0, c.1, rb);
        let inner: Vec<(f32, f32)> = (0..12).map(|k| (c.0 + (k as f32 * 0.5).cos() * 3.0, c.1 + (k as f32 * 0.5).sin() * 3.0)).collect();
        for (x, z) in inner {
            let (a, y) = show(&hole, x, z);
            let (_, fy) = show(&base, x, z);
            if a > 0.05 {
                assert!((y - fy - 2.0).abs() < 0.002, "at ({x}, {z}): {y} vs factory {fy} + 2");
            }
        }
        // nothing of the factory there: nothing changes
        let mut none = base.clone();
        assert_eq!(restore_shipped(&mut none, &fac, &h, &h, 900.0, 900.0, 5.0), 0);
        assert!(none == base);

        // SIDEWALKS (the eraser takes them too): a shipped sidewalk erased, then the player lays a walkway of their own across the
        // hole, then restores: the shipped sidewalk comes back, the player's walkway keeps every triangle
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/11_13/SideWalks.msh").unwrap();
        let fw = Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap();
        let cen = |t: &[u16; 3]| ((0..3).map(|k| fw.v[t[k] as usize].p[0]).sum::<f32>() / 3.0, (0..3).map(|k| fw.v[t[k] as usize].p[2]).sum::<f32>() / 3.0);
        let c = fw.t.iter().filter(|t| t.iter().all(|&i| alpha_of(&fw.v[i as usize]) > 200)).map(cen).min_by(|a, b| (a.0 - 178.0).hypot(a.1 + 402.0).total_cmp(&(b.0 - 178.0).hypot(b.1 + 402.0))).unwrap();
        let mut m = fw.clone();
        erase_soft(&mut m, &[c], 4.0, 0.0, &mut BTreeMap::new());
        assert!(show(&m, c.0, c.1).0 < 0.01, "the sidewalk was not erased at {c:?}");
        let mut mine = Mesh::default();
        let mut height = |x: f32, z: f32| land_at(&h, x, z);
        for (xx, zz, w) in walk(&[(c.0 - 8.0, c.1 + 1.0), (c.0 + 8.0, c.1 - 1.0)], 3.0, &mut height, &|_, _| false, &|_, _| false) {
            if (xx, zz) == (11, 13) {
                assert!(mine.append(&w));
            }
        }
        assert!(!mine.t.is_empty());
        assert!(m.append(&mine));
        let tris = |m: &Mesh| m.t.iter().map(|t| t.map(|i| m.v[i as usize])).collect::<Vec<_>>();
        let my_tris = tris(&mine);
        assert!(restore_walks(&mut m, &fw, &h, &h, c.0, c.1, 4.0 + ERASE_FADE_M) > 0);
        let now = tris(&m);
        assert!(my_tris.iter().all(|t| now.contains(t)), "a triangle of the player's own walkway went");
        let mut want = fw.clone();
        assert!(want.append(&mine));
        let mut worst: f32 = 0.0;
        for i in -24..=24 {
            for j in -24..=24 {
                let (x, z) = (c.0 + i as f32 * 0.25 + 0.013, c.1 + j as f32 * 0.25 + 0.017);
                let d = (show(&m, x, z).0 - show(&want, x, z).0).abs();
                if d > 0.01 && worst <= 0.01 {
                    for (label, mm) in [("now", &m), ("factory", &fw)] {
                        for t in &mm.t {
                            let v = t.map(|i| mm.v[i as usize]);
                            let det = (v[1].p[0] - v[0].p[0]) * (v[2].p[2] - v[0].p[2]) - (v[2].p[0] - v[0].p[0]) * (v[1].p[2] - v[0].p[2]);
                            if det.abs() < 1e-9 {
                                continue;
                            }
                            let s = ((x - v[0].p[0]) * (v[2].p[2] - v[0].p[2]) - (v[2].p[0] - v[0].p[0]) * (z - v[0].p[2])) / det;
                            let u = ((v[1].p[0] - v[0].p[0]) * (z - v[0].p[2]) - (x - v[0].p[0]) * (v[1].p[2] - v[0].p[2])) / det;
                            if s >= -1e-5 && u >= -1e-5 && s + u <= 1.0 + 1e-5 {
                                println!("    {label}: {:?}", v.map(|q| ([(q.p[0] * 100.0).round() / 100.0, (q.p[1] * 100.0).round() / 100.0, (q.p[2] * 100.0).round() / 100.0], q.uv0, alpha_of(&q))));
                            }
                        }
                    }
                    println!("  first bad sidewalk point ({x:.2}, {z:.2}), {:.2} m from the centre: shows {:.3}, wanted {:.3}; factory alone {:.3}, walkway alone {:.3}", (x - c.0).hypot(z - c.1), show(&m, x, z).0, show(&want, x, z).0, show(&fw, x, z).0, show(&mine, x, z).0);
                }
                worst = worst.max(d);
            }
        }
        println!("sidewalk at ({:.1}, {:.1}) restored: off the factory + the player's walkway by {worst:.4}", c.0, c.1);
        assert!(worst < 0.01, "{worst}");
    }
}

#[cfg(test)]
mod repaircheck {
    use super::*;

    /// READ ONLY: 'Repair road heights' on the whole of the player's world, in memory: how many points move, how far, and is
    /// anything still floating afterwards? Shipped vertices against the factory gap, paint against its road
    #[test]
    #[ignore]
    fn repair_the_players_road_heights() {
        let ed = std::env::var("REPAIR_DATA").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
        let load = |d: &str| -> Option<(Vec<u8>, Vec<u8>)> { Some((std::fs::read(format!(r"{d}\World.hdr")).ok()?, std::fs::read(format!(r"{d}\World.pak")).ok()?)) };
        let (Some(p), Some(f)) = (load(&ed), load(crate::grid::FACTORY_DATA)) else { return };
        let alt = |d: &(Vec<u8>, Vec<u8>)| -> Vec<f32> { let (s, o) = crate::pak::find(&d.0, "Data/Landscape/AltitudeMap.dat").unwrap(); d.1[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() };
        let (hn, hf) = (alt(&p), alt(&f));
        let mesh = |d: &(Vec<u8>, Vec<u8>), part: usize, file: &str| crate::pak::find(&d.0, &format!("Data/Landscape/{:02}_{:02}/{file}", part % 20, part / 20)).and_then(|(s, o)| Mesh::parse(&d.1[o as usize..(o + s) as usize]));
        let none = |_: f32, _: f32, _: f32| false;
        let c = LandChange { old: &hn, new: &hn, water: -100.0, fixed: &none, area: (-1300.0, -1300.0, 1300.0, 1300.0) };
        let (mut meshes, mut moved, mut worst_move, mut float_before, mut float_after, mut paint_moved) = (0, 0, 0.0f32, 0, 0, 0);
        let mut down: Vec<(f32, [f32; 3])> = Vec::new();
        for part in 0..400 {
            let Some(r) = mesh(&p, part, "Roads.msh") else { continue };
            let paint = mesh(&p, part, "RoadsSectoring.msh").unwrap_or_default();
            let fr = mesh(&f, part, "Roads.msh").unwrap_or_default();
            let (laid, after, n) = roads_follow_from(&r, &c, Some((&fr, &hf)));
            let over = |m: &Mesh| m.v.iter().filter(|v| (v.col >> 24) >= 128 && v.p[1] - land_at(&hn, v.p[0], v.p[2]) > 1.5).count();
            float_before += over(&r);
            float_after += over(&after);
            if n > 0 {
                meshes += 1;
                moved += n;
                for (a, b) in after.v.iter().zip(&r.v) {
                    let d = a.p[1] - b.p[1];
                    worst_move = worst_move.max(d.abs());
                    if d < -1.0 {
                        down.push((d, b.p));
                    }
                }
                let (_, pn) = paint_follow(&paint, &r, &laid, &after, &c);
                paint_moved += pn;
            }
        }
        down.sort_by(|a, b| a.0.total_cmp(&b.0));
        // every point that moved, by how far and which way, placed or shipped
        let mut bins = [[0usize; 6]; 2];
        let mut ups: Vec<(f32, [f32; 3], bool)> = Vec::new();
        for part in 0..400 {
            let Some(r) = mesh(&p, part, "Roads.msh") else { continue };
            let fr = mesh(&f, part, "Roads.msh").unwrap_or_default();
            let after = roads_follow_from(&r, &c, Some((&fr, &hf))).1;
            for (a, b) in after.v.iter().zip(&r.v) {
                let d = a.p[1] - b.p[1];
                if d == 0.0 {
                    continue;
                }
                let k = placed_look(b.uv1) as usize;
                let bin = match d { d if d < -1.0 => 0, d if d < -0.1 => 1, d if d < 0.0 => 2, d if d <= 0.1 => 3, d if d <= 1.0 => 4, _ => 5 };
                bins[k][bin] += 1;
                if d > 0.1 {
                    ups.push((d, b.p, k == 1));
                }
            }
        }
        for (k, name) in [(0, "shipped"), (1, "placed ")] {
            println!("{name} moves: < -1 m {}, -1..-0.1 {}, -0.1..0 {}, 0..0.1 {}, 0.1..1 {}, > 1 m {}", bins[k][0], bins[k][1], bins[k][2], bins[k][3], bins[k][4], bins[k][5]);
        }
        ups.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (d, q, placed) in ups.iter().take(6) {
            println!("  went UP {d:+.2} m at ({:.0}, {:.1}, {:.0}) {}", q[0], q[1], q[2], if *placed { "placed" } else { "shipped" });
        }
        println!("repair, whole map: {meshes} road meshes, {moved} points moved (worst {worst_move:.2} m), {paint_moved} paint points with them");
        println!("road points over 1.5 m above the land: before {float_before}, after {float_after}");
        for (d, q) in down.iter().take(8) {
            println!("  came down {d:+.2} m at ({:.0}, {:.0})", q[0], q[2]);
        }
    }
}

#[cfg(test)]
mod pickspots {
    use super::*;

    /// READ ONLY: two spots on one of the player's placed roads, 15 m apart along it (for the live Cut road / eraser test), in a
    /// part away from the volcano work
    #[test]
    #[ignore]
    fn placed_road_spots_for_the_live_test() {
        let ed = r"D:\Projects Overflow\City Racing Editor\Data";
        let (Ok(hdr), Ok(pak)) = (std::fs::read(format!(r"{ed}\World.hdr")), std::fs::read(format!(r"{ed}\World.pak"))) else { return };
        for (xx, zz) in [(15usize, 1usize), (16, 1), (17, 3), (7, 9), (9, 9), (18, 7)] {
            let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh")) else { continue };
            let m = Mesh::parse(&pak[o as usize..(o + s) as usize]).unwrap();
            let crown: Vec<&Vtx> = m.v.iter().filter(|v| placed_look(v.uv1) && v.uv0[0].abs() < 1e-3 && alpha_of(v) > 100).collect();
            for a in &crown {
                if let Some(b) = crown.iter().find(|b| (b.uv0[1] - a.uv0[1] - 0.75).abs() < 0.02 && ((b.p[0] - a.p[0]).hypot(b.p[2] - a.p[2]) - 15.0).abs() < 0.5) {
                    println!("part {xx:02}_{zz:02}: A ({:.2}, {:.2}, {:.2}) v {:.3} -> B ({:.2}, {:.2}, {:.2}) v {:.3}", a.p[0], a.p[1], a.p[2], a.uv0[1], b.p[0], b.p[1], b.p[2], b.uv0[1]);
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod livecheck_b2 {
    use super::*;

    /// READ ONLY, after tbatch2.py saved the scratch copy: what the live run changed in the saved files, against the player's copy
    #[test]
    #[ignore]
    fn the_scratch_copy_after_the_batch_2a_live_run() {
        let load = |d: &str| -> Option<(Vec<u8>, Vec<u8>)> { Some((std::fs::read(format!(r"{d}\World.hdr")).ok()?, std::fs::read(format!(r"{d}\World.pak")).ok()?)) };
        let (Some(s), Some(e), Some(f)) = (load(r"D:\Projects Overflow\City Racing EditorTest\Data"), load(r"D:\Projects Overflow\City Racing Editor\Data"), load(crate::grid::FACTORY_DATA)) else { return };
        let alt = |d: &(Vec<u8>, Vec<u8>)| -> Vec<f32> { let (n, o) = crate::pak::find(&d.0, "Data/Landscape/AltitudeMap.dat").unwrap(); d.1[o as usize..(o + n) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() };
        let mesh = |d: &(Vec<u8>, Vec<u8>), xx: usize, zz: usize, file: &str| crate::pak::find(&d.0, &format!("Data/Landscape/{xx:02}_{zz:02}/{file}")).and_then(|(n, o)| Mesh::parse(&d.1[o as usize..(o + n) as usize])).unwrap_or_default();
        let (hs, he, hf) = (alt(&s), alt(&e), alt(&f));
        // H: floating near the repair
        for (label, d, h) in [("player", &e, &he), ("scratch", &s, &hs)] {
            let mut n = 0;
            for (xx, zz) in [(14usize, 12usize), (14, 13), (15, 13), (13, 13), (14, 14)] {
                n += mesh(d, xx, zz, "Roads.msh").v.iter().filter(|v| (v.col >> 24) >= 128 && v.p[1] - land_at(h, v.p[0], v.p[2]) > 1.5).count();
            }
            println!("H  road points > 1.5 m over the land round (555, -468): {label} {n}");
        }
        // L: the paint of 16_14
        println!("L  16_14 lane paint vertices: player {}, scratch {}, factory {}", mesh(&e, 16, 14, "RoadsSectoring.msh").v.len(), mesh(&s, 16, 14, "RoadsSectoring.msh").v.len(), mesh(&f, 16, 14, "RoadsSectoring.msh").v.len());
        // T: the shipped road at (178, -402) after raise + lower: each vertex = its factory twin + the land's change, give or take a seat
        let (xx, zz) = (11usize, 13usize);
        let (rs, rf) = (mesh(&s, xx, zz, "Roads.msh"), mesh(&f, xx, zz, "Roads.msh"));
        let land_moved = (0..360000).filter(|&i| hs[i] != he[i]).count();
        let mut worst: f32 = 0.0;
        let mut n = 0;
        for v in rs.v.iter().filter(|v| !placed_look(v.uv1) && (v.p[0] - 178.0).hypot(v.p[2] + 402.0) < 25.0) {
            if let Some(w) = rf.v.iter().find(|w| (w.p[0] - v.p[0]).abs() < 0.01 && (w.p[2] - v.p[2]).abs() < 0.01 && w.uv0 == v.uv0) {
                let want = w.p[1] + land_at(&hs, v.p[0], v.p[2]) - land_at(&hf, v.p[0], v.p[2]);
                worst = worst.max(v.p[1] - want);
                n += 1;
            }
        }
        println!("T  land samples changed by the run: {land_moved}; {n} shipped road points within 25 m of (178, -402): highest over factory + land change {worst:+.3} m (a seat may lift, never pile up)");
        // C: the cut on the placed road, part 07_09, x -346 .. -331 at z ~54
        let (ce, cs) = (mesh(&e, 7, 9, "Roads.msh"), mesh(&s, 7, 9, "Roads.msh"));
        let on = |m: &Mesh| m.v.iter().filter(|v| placed_look(v.uv1) && v.p[0] > -345.0 && v.p[0] < -332.5 && (v.p[2] - 54.1).abs() < 9.0).count();
        let xs: Vec<f32> = cs.v.iter().filter(|v| placed_look(v.uv1) && (v.p[2] - 54.1).abs() < 9.0 && v.p[0] > -360.0 && v.p[0] < -318.0).map(|v| v.p[0]).collect();
        println!("C  placed road points strictly between the cuts: player {}, scratch {}; scratch road x near the cut: {:?}", on(&ce), on(&cs), {
            let mut x = xs.clone();
            x.sort_by(|a, b| a.total_cmp(b));
            x.dedup_by(|a, b| (*a - *b).abs() < 0.3);
            x.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>()
        });
        println!("C  road vertices in 07_09: player {}, scratch {}", ce.v.len(), cs.v.len());
        let key = |v: &Vtx| ((v.p[0] * 100.0).round() as i32, (v.p[2] * 100.0).round() as i32, (v.uv0[1] * 1000.0).round() as i32);
        let ks: std::collections::BTreeSet<_> = cs.v.iter().map(key).collect();
        let ke: std::collections::BTreeSet<_> = ce.v.iter().map(key).collect();
        let gone: Vec<&Vtx> = ce.v.iter().filter(|v| !ks.contains(&key(v))).collect();
        let new: Vec<&Vtx> = cs.v.iter().filter(|v| !ke.contains(&key(v))).collect();
        let span = |l: &[&Vtx]| l.iter().fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN, f32::MAX, f32::MIN), |r, v| (r.0.min(v.p[0]), r.1.max(v.p[0]), r.2.min(v.p[2]), r.3.max(v.p[2]), r.4.min(v.uv0[1]), r.5.max(v.uv0[1])));
        println!("C  vertices gone {}: x {:?}", gone.len(), span(&gone));
        println!("C  vertices new {} (the cut rows): x {:?}", new.len(), span(&new));
        for v in new.iter().take(12) {
            println!("     new ({:.2}, {:.2}, {:.2}) u {:.2} v {:.3} alpha {}", v.p[0], v.p[1], v.p[2], v.uv0[0], v.uv0[1], alpha_of(v));
        }
        // E: the eraser at (-72, 80), part 09_09
        let (ee, es) = (mesh(&e, 9, 9, "Roads.msh"), mesh(&s, 9, 9, "Roads.msh"));
        let near = |m: &Mesh, r: f32| m.v.iter().filter(|v| (v.p[0] + 72.27).hypot(v.p[2] - 79.64) < r).count();
        println!("E  road points within 6 m of (-72.3, 79.6): player {}, scratch {}; within 12 m: {} / {}", near(&ee, 6.0), near(&es, 6.0), near(&ee, 12.0), near(&es, 12.0));
    }
}
