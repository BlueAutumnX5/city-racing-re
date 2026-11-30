//! Road junctions (inv_junction 2026-11-11; the player's choice 2026-11-12: "like the stock city").
//!
//! Shipped junctions: the lane paint of every road stops short of the junction (white about 4 m past the crossing road's edge, yellow
//! about 7 m), and the road surfaces overlap with no special patch. Placed roads used to run their paint into the middle of the road
//! they joined, and two placed roads chained end to end both faded to nothing at the same spot (a hole: opacity 0.011 at the
//! player's Cliff A joint). Here:
//! - a road end ON another road (a T) is built again finer over the stretch that still lies on that road, every vertex taking the
//!   complement of the other roads' opacity there: the sum is the road's own opacity everywhere (no hole, no darker double dirt),
//!   and the road being joined owns the junction, as on shipped T junctions;
//! - a road that goes on from a placed road's end is spliced to it: one mitred row, no fade, no wedge (up to SPLICE_MAX_DEG);
//!   a sharper corner claims the old end (its fade stays) and lets the new road reach back over it (Corner);
//! - a road crossing another one mid-stroke is cut there into two T ends;
//! - lane paint of both roads, shipped paint too, is cut back from the junction centre (Mesh::clip_disc).
//! Everything here is pure: it works on a map of (part, layer) -> mesh, and roadtool.rs turns the meshes that changed into one undo
//! step. Shipped Roads meshes are never changed, only shipped RoadsSectoring (paint) is cut.

use crate::objfile;
use crate::roadmesh::{self, alpha_of, centre_line, half_width, lerp_vtx, placed_look, placed_mix, smooth, with_alpha, End, Ends, Join, Mesh, Style, Tee, Vtx, SHOULDER};
use std::collections::{BTreeMap, BTreeSet};

pub type Key = (usize, usize);
pub const ROADS: usize = 0;
pub const PAINT: usize = 1;

/// rows and columns of a junction stretch are at most this far apart (1.0 left -0.043 / +0.034 against the wanted opacity where a
/// road meets another's shoulder at a slant; 0.7 keeps every measured case inside 0.03)
pub const DENSE_M: f32 = 0.7;
/// a stroke end this close to a placed road's end continues that road
pub const JOIN_SNAP_M: f32 = 0.5;
/// the sharpest bend a splice makes; sharper is a corner
pub const SPLICE_MAX_DEG: f32 = 60.0;
/// where lane paint stops, past the crossing road's half width (shipped: white >= 10.0 m from the centre, median 12.5; yellow >=
/// 13.3, median 15.8; their roads' half width is about 8.2)
pub const WHITE_BACK_M: f32 = 4.0;
pub const YELLOW_BACK_M: f32 = 7.0;
/// a crossing flatter than this is no crossing (two roads running together)
pub const CROSS_MIN_DEG: f32 = 30.0;
/// Fix junctions works this far round the aim (as tool 9's Fill gaps)
pub const FIX_REACH_M: f32 = 250.0;
/// how much of the world round a stroke the junction pass reads
pub const LOAD_MARGIN_M: f32 = 80.0;
/// a junction stretch is never longer than this
const ZONE_MAX_M: f32 = 60.0;
/// a row whose every vertex sees less than this of other roads is clear of them
const OFF_ROAD: f32 = 0.01;
/// an end over at least this much of other roads' opacity is a T
const ON_ROAD: f32 = 0.1;
/// the shipped road half width the measurements found (fallback when a road's width cannot be read at a point)
const HW_SHIPPED: f32 = 8.2;
const LEVEL_M: f32 = crate::grid::LEVEL_M;

// ---- the map's parts ----------------------------------------------------------------------------------------------------------

pub fn part_index(x: f32, z: f32) -> usize {
    let (xx, zz) = objfile::part_of(x, z);
    (zz * objfile::PARTS + xx) as usize
}

/// the map parts a box (x0, z0, x1, z1) reaches into
pub fn parts_in(area: (f32, f32, f32, f32)) -> Vec<usize> {
    let (c0, r0) = objfile::part_of(area.0, area.3);
    let (c1, r1) = objfile::part_of(area.2, area.1);
    (r0..=r1).flat_map(|zz| (c0..=c1).map(move |xx| (zz * objfile::PARTS + xx) as usize)).collect()
}

/// the parts within `r` of a line of points
pub fn parts_near_line(pts: &[(f32, f32)], r: f32) -> Vec<usize> {
    let mut out = BTreeSet::new();
    if pts.is_empty() {
        return Vec::new();
    }
    let line = if pts.len() > 1 { roadmesh::resample(pts, 10.0) } else { pts.to_vec() };
    for p in line {
        out.extend(parts_in((p.0 - r, p.1 - r, p.0 + r, p.1 + r)));
    }
    out.into_iter().collect()
}

fn bbox(pts: &[(f32, f32)], grow: f32) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
    }
    (b.0 - grow, b.1 - grow, b.2 + grow, b.3 + grow)
}

fn unit(x: f32, z: f32) -> (f32, f32) {
    let l = x.hypot(z).max(1e-6);
    (x / l, z / l)
}

/// the side of a direction, as road() lays its columns (roadmesh::normals)
fn perp(d: (f32, f32)) -> (f32, f32) {
    (d.1, -d.0)
}

fn dot(a: (f32, f32), b: (f32, f32)) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

fn xz(p: [f32; 3]) -> (f32, f32) {
    (p[0], p[2])
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

// ---- what is already there: the roads' opacity, height and cross-section at any point --------------------------------------------

#[derive(Clone, Copy)]
struct FTri {
    x: [f32; 3],
    y: [f32; 3],
    z: [f32; 3],
    a: [f32; 3],
    u: [f32; 3],
    det: f32,
}

impl FTri {
    fn bary(&self, x: f32, z: f32) -> Option<[f32; 3]> {
        let (ax, az) = (self.x[1] - self.x[0], self.z[1] - self.z[0]);
        let (bx, bz) = (self.x[2] - self.x[0], self.z[2] - self.z[0]);
        let (px, pz) = (x - self.x[0], z - self.z[0]);
        let s = (px * bz - bx * pz) / self.det;
        let u = (ax * pz - px * az) / self.det;
        (s >= 0.0 && u >= 0.0 && s + u <= 1.0).then(|| [1.0 - s - u, s, u])
    }

    fn at(w: [f32; 3], f: [f32; 3]) -> f32 {
        w[0] * f[0] + w[1] * f[1] + w[2] * f[2]
    }

    /// d f / d (x, z) over the triangle
    fn grad(&self, f: [f32; 3]) -> (f32, f32) {
        let (ax, az) = (self.x[1] - self.x[0], self.z[1] - self.z[0]);
        let (bx, bz) = (self.x[2] - self.x[0], self.z[2] - self.z[0]);
        let (d1, d2) = (f[1] - f[0], f[2] - f[0]);
        ((d1 * bz - d2 * az) / self.det, (-d1 * bx + d2 * ax) / self.det)
    }
}

/// a road's cross-section at a point: u -1..1 (0 the crown), which way u grows, and how solid the road is there
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    pub u: f32,
    pub grad: (f32, f32),
    pub alpha: f32,
}

/// The Roads triangles of an area, filed in FIELD_CELL squares: the opacity the game composes there (each triangle over the last:
/// 1 - product of (1 - alpha), the vertex alpha blended across the triangle), the height and the cross-section. Roads drawn with
/// z-writes off (0x430e4d) never hide each other, so the order does not change the opacity.
pub struct Field {
    tris: Vec<FTri>,
    x0: f32,
    z0: f32,
    w: usize,
    h: usize,
    cells: Vec<Vec<u32>>,
}

const FIELD_CELL: f32 = 8.0;
const FIELD_CELLS_MAX: usize = 400;
const JITTER: (f32, f32) = (3.1e-4, 1.7e-4);

impl Field {
    /// the Roads meshes of `meshes` inside `area` (x0, z0, x1, z1), less the triangles `skip` names (key, triangle)
    pub fn new(meshes: &BTreeMap<Key, Mesh>, area: (f32, f32, f32, f32), skip: &dyn Fn(Key, usize) -> bool) -> Field {
        let mut tris = Vec::new();
        for (&key, m) in meshes.iter().filter(|(k, _)| k.1 == ROADS) {
            for (k, t) in m.t.iter().enumerate() {
                let v = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
                let xs = v.map(|v| v.p[0]);
                let zs = v.map(|v| v.p[2]);
                if xs.iter().cloned().fold(f32::MIN, f32::max) < area.0
                    || xs.iter().cloned().fold(f32::MAX, f32::min) > area.2
                    || zs.iter().cloned().fold(f32::MIN, f32::max) < area.1
                    || zs.iter().cloned().fold(f32::MAX, f32::min) > area.3
                {
                    continue;
                }
                let a = v.map(|v| alpha_of(&v) as f32 / 255.0);
                if a == [0.0; 3] || skip(key, k) {
                    continue;
                }
                let det = (xs[1] - xs[0]) * (zs[2] - zs[0]) - (xs[2] - xs[0]) * (zs[1] - zs[0]);
                if det.abs() < 1e-6 {
                    continue;
                }
                tris.push(FTri { x: xs, y: v.map(|v| v.p[1]), z: zs, a, u: v.map(|v| v.uv0[0]), det });
            }
        }
        let side = |a: f32, b: f32| (((b - a) / FIELD_CELL).ceil().max(1.0) as usize).min(FIELD_CELLS_MAX);
        let (w, h) = (side(area.0, area.2), side(area.1, area.3));
        let mut cells = vec![Vec::new(); w * h];
        let at = |v: f32, a: f32, n: usize| (((v - a) / FIELD_CELL).floor().max(0.0) as usize).min(n - 1);
        for (k, t) in tris.iter().enumerate() {
            let (c0, c1) = (at(t.x.iter().cloned().fold(f32::MAX, f32::min), area.0, w), at(t.x.iter().cloned().fold(f32::MIN, f32::max), area.0, w));
            let (r0, r1) = (at(t.z.iter().cloned().fold(f32::MAX, f32::min), area.1, h), at(t.z.iter().cloned().fold(f32::MIN, f32::max), area.1, h));
            for r in r0..=r1 {
                for c in c0..=c1 {
                    cells[r * w + c].push(k as u32);
                }
            }
        }
        Field { tris, x0: area.0, z0: area.1, w, h, cells }
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    fn hits(&self, x: f32, z: f32, yref: f32) -> impl Iterator<Item = (&FTri, [f32; 3])> + '_ {
        // a point exactly on an edge two triangles share (a crown line, a row line) would count in both; the game's rasterizer
        // draws such a pixel once. Looking a hair to one side (more than a float step anywhere on the 2400 m map, in a slant no
        // road is built along) puts it in one of them.
        let (x, z) = (x + JITTER.0, z + JITTER.1);
        let c = (((x - self.x0) / FIELD_CELL).floor().max(0.0) as usize).min(self.w - 1);
        let r = (((z - self.z0) / FIELD_CELL).floor().max(0.0) as usize).min(self.h - 1);
        let inside = x >= self.x0 - FIELD_CELL && z >= self.z0 - FIELD_CELL;
        let list: &[u32] = if inside { &self.cells[r * self.w + c] } else { &[] };
        list.iter().filter_map(move |&k| {
            let t = &self.tris[k as usize];
            let w = t.bary(x, z)?;
            // a road more than LEVEL_M above or below is another level (a street under a deck)
            (!yref.is_finite() || (FTri::at(w, t.y) - yref).abs() <= LEVEL_M).then_some((t, w))
        })
    }

    /// how solid the roads are at a point, 0..1
    pub fn alpha(&self, x: f32, z: f32, yref: f32) -> f32 {
        1.0 - self.hits(x, z, yref).fold(1.0, |t, (tri, w)| t * (1.0 - FTri::at(w, tri.a).clamp(0.0, 1.0)))
    }

    /// the least opacity at the point and round it at `r`
    pub fn alpha_min(&self, x: f32, z: f32, yref: f32, r: f32) -> f32 {
        let mut a = self.alpha(x, z, yref);
        for k in 0..8 {
            let ang = k as f32 * core::f32::consts::FRAC_PI_4;
            a = a.min(self.alpha(x + r * ang.cos(), z + r * ang.sin(), yref));
        }
        a
    }

    /// the highest road surface at the point that shows at all
    pub fn y(&self, x: f32, z: f32, yref: f32) -> Option<f32> {
        self.hits(x, z, yref).filter(|(t, w)| FTri::at(*w, t.a) > 0.004).map(|(t, w)| FTri::at(w, t.y)).reduce(f32::max)
    }

    fn best(&self, x: f32, z: f32, yref: f32) -> Option<(&FTri, [f32; 3])> {
        let mut best: Option<(&FTri, [f32; 3], f32)> = None;
        for (t, w) in self.hits(x, z, yref) {
            let a = FTri::at(w, t.a);
            if best.map_or(true, |b| a >= b.2) {
                best = Some((t, w, a));
            }
        }
        best.map(|b| (b.0, b.1))
    }

    /// the cross-section of the most solid road at the point
    pub fn crown(&self, x: f32, z: f32, yref: f32) -> Option<Crown> {
        let (t, w) = self.best(x, z, yref)?;
        Some(Crown { u: FTri::at(w, t.u), grad: t.grad(t.u), alpha: FTri::at(w, t.a) })
    }

    /// the half width of the road at a point: u climbs 0.7 from the crown to a shoulder, and the shoulder lies SHOULDER inside the
    /// edge, on shipped roads as on placed ones. Looked for towards the crown if the point is out on a shoulder strip.
    pub fn half_width(&self, x: f32, z: f32, yref: f32) -> f32 {
        let (mut px, mut pz) = (x, z);
        for _ in 0..6 {
            let Some((t, w)) = self.best(px, pz, yref) else { break };
            let g = t.grad(t.u);
            let gl = g.0.hypot(g.1);
            if gl < 1e-4 {
                break;
            }
            if t.u.iter().all(|u| u.abs() <= 0.7001) {
                return (0.7 / gl + SHOULDER).clamp(roadmesh::WIDTH_MIN * 0.5, roadmesh::WIDTH_MAX * 0.5);
            }
            let u = FTri::at(w, t.u);
            let s = -u.signum();
            px += s * g.0 / gl;
            pz += s * g.1 / gl;
        }
        HW_SHIPPED
    }

    /// the way the road at a point runs (unit, either sense), from its cross-section
    pub fn direction(&self, x: f32, z: f32, yref: f32) -> Option<(f32, f32)> {
        let c = self.crown(x, z, yref)?;
        let gl = c.grad.0.hypot(c.grad.1);
        (gl > 1e-4).then(|| perp((c.grad.0 / gl, c.grad.1 / gl)))
    }

    /// A land sample's road for tool 8's Smooth (terrain::OnRoad, player 2026-11-27): the road over the point, or within `past`
    /// metres of it (eight looks round it); which way it runs, and its crown straight across: u is even across the middle strips
    /// (0 at the crown, 0.7 at a shoulder), so from there the crown is u / |grad u| away; from a shoulder strip a metre at a time
    /// toward the crown first. None: no road, or a cross-section that does not read (a shipped junction square)
    pub fn on_road(&self, x: f32, z: f32, yref: f32, past: f32) -> Option<crate::terrain::OnRoad> {
        let mut q = self.best(x, z, yref).map(|_| (x, z));
        for k in 0..8 {
            if q.is_some() {
                break;
            }
            let a = k as f32 * core::f32::consts::FRAC_PI_4;
            let (px, pz) = (x + past * a.cos(), z + past * a.sin());
            q = self.best(px, pz, yref).map(|_| (px, pz));
        }
        let (mut px, mut pz) = q?;
        for _ in 0..8 {
            let (t, w) = self.best(px, pz, yref)?;
            let g = t.grad(t.u);
            let gl = g.0.hypot(g.1);
            if gl < 1e-4 {
                return None;
            }
            let gn = (g.0 / gl, g.1 / gl);
            let u = FTri::at(w, t.u);
            if t.u.iter().all(|u| u.abs() <= 0.7001) {
                let d = u / gl;
                let (a, c) = (perp(gn), (px - gn.0 * d, pz - gn.1 * d));
                // straight across from the sample itself (a look round it may have found the road a little along it)
                let k = dot((x - c.0, z - c.1), a);
                return Some(crate::terrain::OnRoad { along: a, crown: (c.0 + a.0 * k, c.1 + a.1 * k) });
            }
            let s = -u.signum();
            px += s * gn.0;
            pz += s * gn.1;
        }
        None
    }
}

// ---- the junction stretch: finer rows and columns, each vertex the complement of what is under it -----------------------------

/// Rows of a road (far from the end first, the same number of vertices each) over the stretch that lies on other roads, built again
/// with rows and columns at most DENSE_M apart. `base` is each row's own opacity (a faded end row stands for the solid road it
/// ends), `zero` the rows that stay see-through (the very end). Every other vertex gets alpha b = (A - a) / (1 - a), A its own
/// opacity and a the other roads' (the least within BIAS_M), so 1 - (1 - a)(1 - b) = A: no hole and no double alpha. A vertex over
/// another road is lifted to that road's surface if it lay under it.
pub fn tee_rows(rows: &[Vec<Vtx>], base: &[u32], zero: &[bool], field: &Field) -> Vec<Vec<Vtx>> {
    let n = rows.first().map_or(0, |r| r.len());
    if rows.len() < 2 || n < 2 || rows.iter().any(|r| r.len() != n) {
        return rows.to_vec();
    }
    let edge = |v: &Vtx| v.uv0[0].abs() > 0.99;
    let solid: Vec<Vec<Vtx>> = rows.iter().zip(base).map(|(r, &a)| r.iter().map(|v| with_alpha(v, if edge(v) { 0 } else { a })).collect()).collect();
    let gaps: Vec<usize> = (0..n - 1)
        .map(|c| {
            let w = solid.iter().map(|r| dist(xz(r[c].p), xz(r[c + 1].p))).fold(0.0, f32::max);
            ((w / DENSE_M).ceil() as usize).max(1)
        })
        .collect();
    let widen = |r: &[Vtx]| -> Vec<Vtx> {
        let mut o = vec![r[0]];
        for c in 0..n - 1 {
            for k in 1..=gaps[c] {
                o.push(lerp_vtx(&r[c], &r[c + 1], k as f32 / gaps[c] as f32));
            }
        }
        o
    };
    let mid = n / 2;
    let mut out: Vec<(Vec<Vtx>, bool)> = vec![(widen(&solid[0]), zero[0])];
    for i in 0..rows.len() - 1 {
        let len = dist(xz(solid[i][mid].p), xz(solid[i + 1][mid].p));
        let m = ((len / DENSE_M).ceil() as usize).max(1);
        let (a, b) = (widen(&solid[i]), widen(&solid[i + 1]));
        for k in 1..=m {
            let t = k as f32 / m as f32;
            out.push((a.iter().zip(&b).map(|(p, q)| lerp_vtx(p, q, t)).collect(), k == m && zero[i + 1]));
        }
    }
    let (nr, nc) = (out.len(), out[0].0.len());
    // what each vertex stands for: its own opacity (0 for the see-through edge columns and end rows, which stay so) and where it is
    let own: Vec<Vec<f32>> = out.iter().map(|(row, z)| row.iter().map(|v| if *z { 0.0 } else { alpha_of(v) as f32 / 255.0 }).collect()).collect();
    let at: Vec<Vec<[f32; 3]>> = out.iter().map(|(row, _)| row.iter().map(|v| v.p).collect()).collect();
    // (the complement wanted at a point, how much an error there shows: through 1 - a of the other roads)
    let want = |own: f32, x: f32, z: f32, y: f32| {
        let a = field.alpha(x, z, y).clamp(0.0, 1.0);
        let w = if a >= 0.999 { 0.0 } else { ((own - a) / (1.0 - a)).clamp(0.0, own) };
        (w, (1.0 - a) * (1.0 - a))
    };
    let anchor: Vec<Vec<(f32, f32)>> = (0..nr).map(|r| (0..nc).map(|c| want(own[r][c], at[r][c][0], at[r][c][2], at[r][c][1])).collect()).collect();
    let mut b: Vec<Vec<f32>> = anchor.iter().map(|r| r.iter().map(|a| a.0).collect()).collect();
    // A straight line between two vertices cannot follow the complement's curve (or the other road's own creases), so each vertex
    // is fitted to the halfway points to its eight neighbours as well: every one of them should come out at its wanted opacity.
    // The wanted value there is fixed; only the vertices move, a few rounds, never past 0 or their own opacity.
    let nbrs = |r: usize, c: usize| {
        let mut o = Vec::with_capacity(8);
        for dr in -1i32..=1 {
            for dc in -1i32..=1 {
                let (rr, cc) = (r as i32 + dr, c as i32 + dc);
                if (dr, dc) != (0, 0) && rr >= 0 && cc >= 0 && (rr as usize) < nr && (cc as usize) < nc {
                    o.push((rr as usize, cc as usize));
                }
            }
        }
        o
    };
    let mid: Vec<Vec<Vec<(usize, usize, (f32, f32))>>> = (0..nr)
        .map(|r| {
            (0..nc)
                .map(|c| {
                    if own[r][c] == 0.0 {
                        return Vec::new();
                    }
                    nbrs(r, c)
                        .into_iter()
                        .map(|(rr, cc)| {
                            let (p, q) = (at[r][c], at[rr][cc]);
                            (rr, cc, want((own[r][c] + own[rr][cc]) * 0.5, (p[0] + q[0]) * 0.5, (p[2] + q[2]) * 0.5, (p[1] + q[1]) * 0.5))
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    for _ in 0..FIT_ROUNDS {
        let last = b.clone();
        for r in 0..nr {
            for c in 0..nc {
                if own[r][c] == 0.0 || mid[r][c].is_empty() {
                    continue;
                }
                let (mut num, mut den) = (anchor[r][c].1 * (anchor[r][c].0 - last[r][c]), anchor[r][c].1);
                for &(rr, cc, (w, k)) in &mid[r][c] {
                    num += k * (w - (last[r][c] + last[rr][cc]) * 0.5);
                    den += k;
                }
                let err = if den > 1e-9 { num / den } else { 0.0 };
                b[r][c] = (last[r][c] + err).clamp(0.0, own[r][c]);
            }
        }
    }
    out.into_iter()
        .enumerate()
        .map(|(r, (mut row, _))| {
            for (c, v) in row.iter_mut().enumerate() {
                let (x, y, zz) = (v.p[0], v.p[1], v.p[2]);
                if field.alpha(x, zz, y) > 0.004 {
                    if let Some(yo) = field.y(x, zz, y) {
                        v.p[1] = v.p[1].max(yo);
                    }
                }
                *v = with_alpha(v, if own[r][c] == 0.0 { 0 } else { (b[r][c] * 255.0).round() as u32 });
            }
            row
        })
        .collect()
}

/// rounds of tee_rows' fit
const FIT_ROUNDS: usize = 6;

// ---- placed road strips in a mesh: segments, ends, chains ---------------------------------------------------------------------

/// which triangles of a mesh hang together by shared vertices. road() pushes both rows of every 4 m segment anew, so each segment of
/// a placed road is one piece of its own.
#[derive(Clone)]
pub struct Topo {
    pub comp: Vec<u32>,
    pub vtri: Vec<u32>,
    pub members: BTreeMap<u32, Vec<u32>>,
}

pub fn topo(m: &Mesh) -> Topo {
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
            let b = find(&mut parent, k as u32);
            if a != b {
                parent[b as usize] = a;
            }
        }
    }
    let comp: Vec<u32> = m.t.iter().map(|t| find(&mut parent, t[0] as u32)).collect();
    let mut vtri = vec![u32::MAX; n];
    let mut members: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (k, t) in m.t.iter().enumerate() {
        for &i in t {
            if vtri[i as usize] == u32::MAX {
                vtri[i as usize] = k as u32;
            }
        }
        members.entry(comp[k]).or_default().push(k as u32);
    }
    Topo { comp, vtri, members }
}

/// one segment of a placed road: its two rows (vertex numbers by u), `near` the one towards the end being looked at
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub key: Key,
    pub comp: u32,
    pub near: Vec<usize>,
    pub far: Vec<usize>,
    pub len: f32,
}

fn seg_of(m: &Mesh, key: Key, tp: &Topo, comp: u32, near_v: f32) -> Option<Seg> {
    let tris = tp.members.get(&comp)?;
    let vs: BTreeSet<usize> = tris.iter().flat_map(|&k| m.t[k as usize].iter().map(|&i| i as usize)).collect();
    let (mut near, mut far) = (Vec::new(), Vec::new());
    let mut far_v: Option<f32> = None;
    for i in vs {
        let v = m.v[i].uv0[1];
        if (v - near_v).abs() < 1e-4 {
            near.push(i);
        } else {
            match far_v {
                None => far_v = Some(v),
                Some(f) if (f - v).abs() < 1e-4 => {}
                _ => return None,
            }
            far.push(i);
        }
    }
    if near.len() < 3 || near.len() != far.len() {
        return None;
    }
    let by_u = |a: &usize, b: &usize| m.v[*a].uv0[0].total_cmp(&m.v[*b].uv0[0]);
    near.sort_by(by_u);
    far.sort_by(by_u);
    let (nc, fc) = (m.v[near[near.len() / 2]], m.v[far[far.len() / 2]]);
    if nc.uv0[0].abs() > 1e-3 || fc.uv0[0].abs() > 1e-3 || !placed_look(nc.uv1) {
        return None;
    }
    Some(Seg { key, comp, len: dist(xz(nc.p), xz(fc.p)), near, far })
}

/// a placed road's end: the see-through last row of a stroke (or of a stretch cut by a gap)
#[derive(Clone, Debug)]
pub struct EndRow {
    pub seg: Seg,
    /// the crown of the end row
    pub at: [f32; 3],
    /// the way the road runs into the end
    pub dir: (f32, f32),
    pub hw: f32,
    /// v of the end row
    pub v: f32,
    /// how much asphalt the road shows there, 0 dirt .. 255 asphalt (where its crown looks in the mask)
    pub look: f32,
}

impl EndRow {
    fn of(m: &Mesh, seg: Seg) -> Option<EndRow> {
        let (c, f) = (m.v[seg.near[seg.near.len() / 2]], m.v[seg.far[seg.far.len() / 2]]);
        if alpha_of(&c) != 0 || alpha_of(&f) == 0 || seg.len < 1e-3 {
            return None;
        }
        let dir = unit(c.p[0] - f.p[0], c.p[2] - f.p[2]);
        let n = perp(dir);
        let hw = seg.near.iter().map(|&i| dot((m.v[i].p[0] - c.p[0], m.v[i].p[2] - c.p[2]), n).abs()).fold(0.0, f32::max);
        Some(EndRow { at: c.p, dir, hw, v: c.uv0[1], look: placed_mix(c.uv1), seg })
    }
}

/// every placed road end in the Roads meshes whose crown passes `keep`
pub fn end_rows(meshes: &BTreeMap<Key, Mesh>, keep: &dyn Fn(f32, f32) -> bool) -> Vec<EndRow> {
    end_rows_in(meshes, &|_| true, keep)
}

fn end_rows_in(meshes: &BTreeMap<Key, Mesh>, part: &dyn Fn(usize) -> bool, keep: &dyn Fn(f32, f32) -> bool) -> Vec<EndRow> {
    let mut out = Vec::new();
    for (&key, m) in meshes.iter().filter(|(k, _)| k.1 == ROADS && part(k.0)) {
        let cand: Vec<usize> = (0..m.v.len())
            .filter(|&i| {
                let v = &m.v[i];
                alpha_of(v) == 0 && v.uv0[0].abs() < 1e-3 && placed_look(v.uv1) && keep(v.p[0], v.p[2])
            })
            .collect();
        if cand.is_empty() {
            continue;
        }
        let tp = topo(m);
        for i in cand {
            let k = tp.vtri[i];
            if k == u32::MAX {
                continue;
            }
            if let Some(e) = seg_of(m, key, &tp, tp.comp[k as usize], m.v[i].uv0[1]).and_then(|s| EndRow::of(m, s)) {
                out.push(e);
            }
        }
    }
    out
}

/// the placed road ends within `r` of a point
pub fn ends_at(meshes: &BTreeMap<Key, Mesh>, p: (f32, f32), r: f32) -> Vec<EndRow> {
    let parts: BTreeSet<usize> = parts_in((p.0 - r - 1.0, p.1 - r - 1.0, p.0 + r + 1.0, p.1 + r + 1.0)).into_iter().collect();
    end_rows_in(meshes, &|part| parts.contains(&part), &|x, z| dist((x, z), p) <= r)
}

/// the lane paint of an end row: its see-through vertices along that row (white and yellow lines)
fn end_paint(meshes: &BTreeMap<Key, Mesh>, e: &EndRow) -> Vec<(Key, usize)> {
    let key = (e.seg.key.0, PAINT);
    let Some(m) = meshes.get(&key) else { return Vec::new() };
    let n = perp(e.dir);
    (0..m.v.len())
        .filter(|&i| {
            let v = &m.v[i];
            let d = (v.p[0] - e.at[0], v.p[2] - e.at[2]);
            alpha_of(v) == 0 && dot(d, e.dir).abs() < 0.05 && dot(d, n).abs() <= e.hw + 0.5
        })
        .map(|i| (key, i))
        .collect()
}

/// the centre dash phase of an old end row: a yellow dash ends there when the row's number in its stroke is odd
fn end_phase(meshes: &BTreeMap<Key, Mesh>, e: &EndRow) -> usize {
    end_paint(meshes, e).iter().any(|(k, i)| meshes[k].v[*i].uv0[0] > 0.5) as usize
}

/// a point moved along its own road's direction onto the mitre line through `at` (`n` that road's side, `m` the mitre's)
fn mitre_to(p: [f32; 3], at: (f32, f32), n: (f32, f32), m: (f32, f32)) -> [f32; 3] {
    let l = dot((p[0] - at.0, p[2] - at.1), n);
    let q = l / dot(m, n);
    [at.0 + m.0 * q, p[1], at.1 + m.1 * q]
}

/// The splice: an old end row moved onto the mitre line and made as solid as the row before it; its lane paint the same, at the
/// paint's own opacity. Returns the row as it now is (by u).
fn splice_end(meshes: &mut BTreeMap<Key, Mesh>, e: &EndRow, at: (f32, f32), m: (f32, f32)) -> Vec<Vtx> {
    let n = perp(e.dir);
    let paint = end_paint(meshes, e);
    let Some(mesh) = meshes.get_mut(&e.seg.key) else { return Vec::new() };
    for (k, &i) in e.seg.near.iter().enumerate() {
        let solid = alpha_of(&mesh.v[e.seg.far[k]]);
        let v = mesh.v[i];
        let edge = v.uv0[0].abs() > 0.99;
        mesh.v[i] = Vtx { p: mitre_to(v.p, at, n, m), ..with_alpha(&v, if edge { 0 } else { solid }) };
    }
    mesh.foot = None;
    let row = e.seg.near.iter().map(|&i| mesh.v[i]).collect();
    for (key, i) in paint {
        let pm = meshes.get_mut(&key).unwrap();
        let v = pm.v[i];
        pm.v[i] = Vtx { p: mitre_to(v.p, at, n, m), ..with_alpha(&v, roadmesh::ALPHA_PAINT) };
        pm.foot = None;
    }
    row
}

/// the alpha that marks a claimed end: as good as see-through (the road still fades out as before, so the road reaching back over it
/// can take the complement of a gentle ramp), but no longer an open end for the next junction pass or Fix junctions
pub const CLAIMED: u32 = 1;

/// a corner's old end: claimed, its fade kept (the new road reaches back over it). A hard square end would put a step in the
/// opacity that 1 m columns cannot follow (measured: +0.16 darker dirt along it).
fn claim_end(meshes: &mut BTreeMap<Key, Mesh>, e: &EndRow) {
    if let Some(mesh) = meshes.get_mut(&e.seg.key) {
        for &i in &e.seg.near {
            let v = mesh.v[i];
            if v.uv0[0].abs() <= 0.99 {
                mesh.v[i] = with_alpha(&v, CLAIMED);
            }
        }
        mesh.foot = None;
    }
}

/// the segments of a placed road from an end back, as far as `max_m`: each next one shares the last one's far row (same spot, same
/// v; a splice shares it too, so a spliced chain is one road)
fn chain(meshes: &BTreeMap<Key, Mesh>, e: &EndRow, max_m: f32) -> Vec<Seg> {
    let mut segs = vec![e.seg.clone()];
    let mut run = e.seg.len;
    let mut topos: BTreeMap<Key, Topo> = BTreeMap::new();
    while run < max_m {
        let last = segs.last().unwrap();
        let fc = meshes[&last.key].v[last.far[last.far.len() / 2]];
        if alpha_of(&fc) == 0 {
            break; // the stroke's other end, or a gap
        }
        let mut found: Vec<(Key, u32)> = Vec::new();
        for part in parts_in((fc.p[0] - 1.0, fc.p[2] - 1.0, fc.p[0] + 1.0, fc.p[2] + 1.0)) {
            let key = (part, ROADS);
            let Some(m) = meshes.get(&key) else { continue };
            for (i, v) in m.v.iter().enumerate() {
                if v.uv0[0].abs() < 1e-3 && (v.p[0] - fc.p[0]).abs() < 1e-3 && (v.p[2] - fc.p[2]).abs() < 1e-3 && (v.uv0[1] - fc.uv0[1]).abs() < 1e-4 && placed_look(v.uv1) {
                    let tp = topos.entry(key).or_insert_with(|| topo(m));
                    let k = tp.vtri[i];
                    if k == u32::MAX {
                        continue;
                    }
                    let c = tp.comp[k as usize];
                    if (key, c) != (last.key, last.comp) && !segs.iter().any(|s| (s.key, s.comp) == (key, c)) && !found.contains(&(key, c)) {
                        found.push((key, c));
                    }
                }
            }
        }
        if found.len() != 1 {
            break;
        }
        let (key, c) = found[0];
        let Some(seg) = seg_of(&meshes[&key], key, &topos[&key], c, fc.uv0[1]) else { break };
        run += seg.len;
        segs.push(seg);
    }
    segs
}

/// The last stretch of a placed road, from an end back to where it leaves the other roads, built again as a junction stretch
/// (tee_rows) in place of its old segments. `ext` > 0 (a corner): the stretch goes on that far past the end, over the road it
/// meets. `need_road`: only if the end really lies on another road. Returns the other road's half width and direction at the end.
fn reemit(meshes: &mut BTreeMap<Key, Mesh>, e: &EndRow, ext: f32, need_road: bool, unseen: Option<&EndRow>) -> Result<Option<(f32, Option<(f32, f32)>)>, ()> {
    let segs = chain(meshes, e, ZONE_MAX_M);
    let mut topos: BTreeMap<Key, Topo> = BTreeMap::new();
    for s in &segs {
        topos.entry(s.key).or_insert_with(|| topo(&meshes[&s.key]));
    }
    let mut own: BTreeSet<(Key, u32)> = segs.iter().map(|s| (s.key, s.comp)).collect();
    // unseen: another placed end whose last stretch the field leaves out too (it is built again on this one next)
    let hidden: Vec<Seg> = unseen.map_or(Vec::new(), |u| chain(meshes, u, ZONE_MAX_M));
    for s in &hidden {
        topos.entry(s.key).or_insert_with(|| topo(&meshes[&s.key]));
        own.insert((s.key, s.comp));
    }
    let at = xz(e.at);
    let reach = ZONE_MAX_M + ext + LOAD_MARGIN_M * 0.5;
    let area = (at.0 - reach, at.1 - reach, at.0 + reach, at.1 + reach);
    let field = Field::new(meshes, area, &|key, k| topos.get(&key).is_some_and(|tp| own.contains(&(key, tp.comp[k]))));
    let yref = e.at[1];
    // an end on the other road's faded shoulder (or just past its edge) reaches on into its solid band (reach_in), built as a
    // junction stretch over it like a corner's; an end already inside gets no more (Fix junctions twice = once)
    let mut ext = ext;
    let mut probe = at;
    if need_road {
        if let Some(d) = reach_in(&field, at, e.dir, yref) {
            ext = d;
            probe = (at.0 + e.dir.0 * d, at.1 + e.dir.1 * d);
        } else if field.alpha(at.0, at.1, yref) < 0.5 {
            return Ok(None);
        }
    }
    let hw_o = field.half_width(probe.0, probe.1, yref);
    let dir_o = field.direction(probe.0, probe.1, yref);
    // rows from the end back: the end row, then each segment's far row
    let row = |key: Key, idx: &[usize]| -> Vec<Vtx> { idx.iter().map(|&i| meshes[&key].v[i]).collect() };
    let mut rows: Vec<Vec<Vtx>> = vec![row(segs[0].key, &segs[0].near)];
    let mut run = vec![0.0f32];
    for s in &segs {
        rows.push(row(s.key, &s.far));
        run.push(run.last().unwrap() + s.len);
    }
    // the stretch ends at the first row (2 m back at least) clear of every other road
    let clear = |r: &[Vtx]| r.iter().all(|v| field.alpha(v.p[0], v.p[2], v.p[1]) < OFF_ROAD);
    let k = (1..rows.len()).find(|&k| run[k] >= 2.0 && clear(&rows[k])).unwrap_or(rows.len() - 1);
    rows.truncate(k + 1);
    let mut used: Vec<Seg> = segs[..k].to_vec();
    let solid = |r: &[Vtx]| r.iter().map(alpha_of).max().unwrap_or(0);
    let mut base: Vec<u32> = rows.iter().map(|r| solid(r)).collect();
    if base.len() > 1 {
        base[0] = base[1];
    }
    rows.reverse();
    base.reverse();
    let mut zero = vec![false; rows.len()];
    if ext > 0.0 {
        let last = rows.last().unwrap().clone();
        rows.push(last.iter().map(|v| Vtx { p: [v.p[0] + e.dir.0 * ext, v.p[1], v.p[2] + e.dir.1 * ext], uv0: [v.uv0[0], v.uv0[1] + ext * roadmesh::V_PER_M], ..*v }).collect());
        base.push(*base.last().unwrap());
        zero.push(true);
    } else {
        *zero.last_mut().unwrap() = true;
    }
    let fine = tee_rows(&rows, &base, &zero, &field);
    let mut pieces: BTreeMap<usize, Mesh> = BTreeMap::new();
    for w in fine.windows(2) {
        let (a, b) = (w[0][w[0].len() / 2].p, w[1][w[1].len() / 2].p);
        roadmesh::strip_tee(pieces.entry(part_index((a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5)).or_default(), &w[0], &w[1]);
    }
    // the plain segment beyond the stretch is laid again too, joined to the stretch's fine row vertex for vertex (no T-junction)
    if let (Some(s), Some(first)) = (segs.get(k), fine.first()) {
        if first.len() > s.far.len() {
            let few = row(s.key, &s.far);
            let (a, b) = (few[few.len() / 2].p, first[first.len() / 2].p);
            roadmesh::strip_seam(pieces.entry(part_index((a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5)).or_default(), &few, first);
            used.push(s.clone());
        }
    }
    // everything this end changes, to put back if a part is full or was not read
    let touched: BTreeSet<Key> = topos.keys().copied().chain(pieces.keys().map(|&p| (p, ROADS))).collect();
    if touched.iter().any(|k| !meshes.contains_key(k)) {
        return Err(());
    }
    let keep: Vec<(Key, Mesh)> = touched.iter().map(|k| (*k, meshes[k].clone())).collect();
    for (key, tp) in &topos {
        let gone: BTreeSet<u32> = used.iter().filter(|s| s.key == *key).map(|s| s.comp).collect();
        if !gone.is_empty() {
            meshes.get_mut(key).unwrap().drop_tris(&|k| gone.contains(&tp.comp[k]));
        }
    }
    for (part, mut m) in pieces {
        m.compact();
        if !meshes.get_mut(&(part, ROADS)).unwrap().append(&m) {
            for (k, m) in keep {
                meshes.insert(k, m);
            }
            return Err(());
        }
    }
    Ok(Some((hw_o, dir_o)))
}

// ---- a new stroke: what its ends meet, where it crosses roads, and how it is laid -------------------------------------------------

#[derive(Clone, Debug)]
pub enum Meet {
    Free,
    /// on another road of this half width, running this way there
    Tee { hw: f32, dir: Option<(f32, f32)> },
    /// goes on from this placed end (start of the line only)
    Join(EndRow),
    /// meets this placed end at more than SPLICE_MAX_DEG
    Corner(EndRow),
}

/// a crossing of another road mid-stroke: the stroke is cut there into two T ends
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub at: (f32, f32),
    /// the crossed road's half width
    pub hw: f32,
    /// metres along the line
    pub along: f32,
    /// which way the crossed road runs, and the line
    pub dir: Option<(f32, f32)>,
    pub line_dir: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct Plan {
    /// the smoothed line, turned round if its last point was the one continuing a road (a splice starts a stroke)
    pub line: Vec<(f32, f32)>,
    pub start: Meet,
    pub end: Meet,
    pub cuts: Vec<Cut>,
    pub reversed: bool,
}

impl Plan {
    /// the look (0 dirt .. 255 asphalt) of the placed road this stroke continues, if it splices
    pub fn join_mix(&self) -> Option<f32> {
        match &self.start {
            Meet::Join(e) => Some(e.look),
            _ => None,
        }
    }

    pub fn anything(&self) -> bool {
        !matches!(self.start, Meet::Free) || !matches!(self.end, Meet::Free) || !self.cuts.is_empty()
    }
}

// ---- an end on another road's shoulder reaches on into its solid band (player's list item 3, 2026-11-22) -------------------------
// An end left on the faded outer shoulder of another road (or just past its edge) was a free end fading in, or a T whose see-through
// end row sat where the other road fades too: bare ground between two dirt roads (0.01 where 0.80 was meant on the player's world).

/// inside a road's solid band: the most solid road there at |u| <= this (its shoulder line is at 0.7) and at least half opaque
const SOLID_U: f32 = 0.6;
/// an end within this of another road (or on it) touches it
const TOUCH_M: f32 = 1.5;
/// how far an end may reach on to get inside the other road's solid band
const REACH_IN_MAX_M: f32 = 12.0;
/// and how far past the band's edge it goes, so its see-through end row lies under solid road
const REACH_IN_PAST_M: f32 = 1.0;

/// An end at `p` going on along `out`: if it touches another road but is not inside that road's solid band, how far on along `out`
/// it must reach to be (REACH_IN_PAST_M inside). None: already inside, touching nothing, or the band is not ahead (a road alongside)
fn reach_in(field: &Field, p: (f32, f32), out: (f32, f32), yref: f32) -> Option<f32> {
    let inside = |q: (f32, f32)| field.crown(q.0, q.1, yref).is_some_and(|c| c.u.abs() <= SOLID_U && c.alpha >= 0.5);
    if inside(p) {
        return None;
    }
    let touch = (0..=8).any(|k| {
        let q = if k == 8 {
            p
        } else {
            let a = k as f32 * core::f32::consts::FRAC_PI_4;
            (p.0 + TOUCH_M * a.cos(), p.1 + TOUCH_M * a.sin())
        };
        field.alpha(q.0, q.1, yref) > 0.004
    });
    if !touch {
        return None;
    }
    let mut d = 0.25;
    while d <= REACH_IN_MAX_M {
        if inside((p.0 + out.0 * d, p.1 + out.1 * d)) {
            return Some(d + REACH_IN_PAST_M);
        }
        d += 0.25;
    }
    None
}

fn meet(meshes: &BTreeMap<Key, Mesh>, field: &Field, p: (f32, f32), leave: (f32, f32), yref: f32) -> Meet {
    // a stretch already rebuilt for a junction (more than 5 columns) lies on another road: that road is the one met
    let ends: Vec<EndRow> = ends_at(meshes, p, JOIN_SNAP_M).into_iter().filter(|e| e.seg.near.len() == 5).collect();
    if ends.len() == 1 {
        let e = ends.into_iter().next().unwrap();
        return if dot(e.dir, leave) >= SPLICE_MAX_DEG.to_radians().cos() { Meet::Join(e) } else { Meet::Corner(e) };
    }
    if field.alpha(p.0, p.1, yref) > ON_ROAD {
        return Meet::Tee { hw: field.half_width(p.0, p.1, yref), dir: field.direction(p.0, p.1, yref) };
    }
    Meet::Free
}

/// where a line crosses the crown of another road at CROSS_MIN_DEG or more, away from its own ends
fn crossings(line: &[(f32, f32)], field: &Field, ground: &mut dyn FnMut(f32, f32) -> f32) -> Vec<Cut> {
    let s = roadmesh::resample(line, 1.0);
    let mut run = vec![0.0f32; s.len()];
    for i in 1..s.len() {
        run[i] = run[i - 1] + dist(s[i - 1], s[i]);
    }
    let total = *run.last().unwrap_or(&0.0);
    let mut out: Vec<Cut> = Vec::new();
    let mut prev: Option<(f32, usize)> = None;
    for (k, &p) in s.iter().enumerate() {
        let y = ground(p.0, p.1);
        let c = field.crown(p.0, p.1, y).filter(|c| c.u.abs() <= 0.7 && c.alpha > 0.5);
        if let (Some((u0, k0)), Some(c)) = (prev, c) {
            if k0 + 1 == k && (u0 < 0.0) != (c.u < 0.0) && u0 != c.u {
                let t = u0 / (u0 - c.u);
                let at = (s[k0].0 + (p.0 - s[k0].0) * t, s[k0].1 + (p.1 - s[k0].1) * t);
                let along = run[k0] + (run[k] - run[k0]) * t;
                let d = unit(p.0 - s[k0].0, p.1 - s[k0].1);
                let yc = ground(at.0, at.1);
                if let Some(cc) = field.crown(at.0, at.1, yc) {
                    let gl = cc.grad.0.hypot(cc.grad.1);
                    let steep = gl > 1e-4 && dot(d, (cc.grad.0 / gl, cc.grad.1 / gl)).abs() >= CROSS_MIN_DEG.to_radians().sin();
                    let hw = field.half_width(at.0, at.1, yc);
                    let room = along >= hw + 6.0 && total - along >= hw + 6.0;
                    let apart = out.last().map_or(true, |o| along - o.along >= 2.0 * (o.hw.max(hw) + WHITE_BACK_M));
                    if steep && room && apart {
                        out.push(Cut { at, hw, along, dir: Some(perp((cc.grad.0 / gl, cc.grad.1 / gl))), line_dir: d });
                    }
                }
            }
        }
        prev = c.map(|c| (c.u, k));
    }
    out
}

/// What a new stroke meets, read from the meshes before it is laid. The line is the smoothed stroke (road() smooths too).
pub fn plan(pts: &[(f32, f32)], meshes: &BTreeMap<Key, Mesh>, ground: &mut dyn FnMut(f32, f32) -> f32) -> Plan {
    let mut line = smooth(pts);
    let free = Plan { line: line.clone(), start: Meet::Free, end: Meet::Free, cuts: Vec::new(), reversed: false };
    if line.len() < 2 || dist(line[0], *line.last().unwrap()) < 1e-3 && line.len() == 2 {
        return free;
    }
    let field = Field::new(meshes, bbox(&line, LOAD_MARGIN_M * 0.5), &|_, _| false);
    let ends_of = |line: &[(f32, f32)], ground: &mut dyn FnMut(f32, f32) -> f32| {
        let s = centre_line(line);
        let n = s.len();
        let (a, b) = (s[0], s[n - 1]);
        let leave_a = unit(s[1].0 - a.0, s[1].1 - a.1);
        let leave_b = unit(s[n - 2].0 - b.0, s[n - 2].1 - b.1);
        let (ya, yb) = (ground(a.0, a.1), ground(b.0, b.1));
        (meet(meshes, &field, a, leave_a, ya), meet(meshes, &field, b, leave_b, yb))
    };
    let (mut start, mut end) = ends_of(&line, ground);
    // an end on another road's shoulder (or just past its edge) reaches on into its solid band: then it is a T like any other
    // (never an end that continues or meets a placed end)
    {
        let s = centre_line(&line);
        let n = s.len();
        let (a, b) = (s[0], s[n - 1]);
        let out_a = unit(a.0 - s[1].0, a.1 - s[1].1);
        let out_b = unit(b.0 - s[n - 2].0, b.1 - s[n - 2].1);
        let mut grew = false;
        if matches!(end, Meet::Free | Meet::Tee { .. }) {
            if let Some(d) = reach_in(&field, b, out_b, ground(b.0, b.1)) {
                line.push((b.0 + out_b.0 * d, b.1 + out_b.1 * d));
                grew = true;
            }
        }
        if matches!(start, Meet::Free | Meet::Tee { .. }) {
            if let Some(d) = reach_in(&field, a, out_a, ground(a.0, a.1)) {
                line.insert(0, (a.0 + out_a.0 * d, a.1 + out_a.1 * d));
                grew = true;
            }
        }
        if grew {
            (start, end) = ends_of(&line, ground);
        }
    }
    let mut reversed = false;
    if matches!(end, Meet::Join(_)) && !matches!(start, Meet::Join(_)) {
        line.reverse();
        core::mem::swap(&mut start, &mut end);
        reversed = true;
    }
    if let Meet::Join(e) = end {
        end = Meet::Corner(e); // a splice only starts a stroke: the other end meets its road as a corner
    }
    // a placed end met by both ends of the same stroke is not two junctions
    if let (Meet::Join(a) | Meet::Corner(a), Meet::Corner(b)) = (&start, &end) {
        if a.seg == b.seg {
            end = Meet::Free;
        }
    }
    let cuts = crossings(&line, &field, ground);
    Plan { line, start, end, cuts, reversed }
}

/// A new road meeting a placed road's end at more than SPLICE_MAX_DEG. The old road is built on across the new road's width (its
/// last stretch a junction stretch going `hw_new` past its end), and the new road then ends on it as a T: the old road owns the
/// corner, as shipped arms overlap. (Letting the new road reach back over the old road's fade instead left a lighter strip where
/// the old fade met the new road's shoulder on roads narrower than 13.6 m: -0.056 measured on asphalt 12 m.) If the old stretch
/// cannot be built again (a part full), the old end is claimed and the new road reaches back over it, `out` the point it reaches
/// back to (`away`: the way from the corner along the new road's line, outwards).
fn corner(meshes: &mut BTreeMap<Key, Mesh>, e: &EndRow, hw_new: f32, out: &mut Option<(f32, f32)>, at: (f32, f32), away: (f32, f32)) {
    if let Ok(Some(_)) = reemit(meshes, e, hw_new, false, None) {
        return;
    }
    claim_end(meshes, e);
    *out = Some((at.0 + away.0 * (e.hw + 1.0), at.1 + away.1 * (e.hw + 1.0)));
}

/// what lay() did
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub full: bool,
    pub missing: bool,
    pub joins: usize,
    pub corners: usize,
    pub tees: usize,
    pub crossings: usize,
    /// lane paint meshes cut back (other roads', shipped ones too)
    pub paint_cut: usize,
}

impl Laid {
    pub fn summary(&self) -> String {
        let mut s = Vec::new();
        if self.joins > 0 {
            s.push(format!("spliced to the road it continues"));
        }
        if self.corners > 0 {
            s.push(format!("{} corner{}", self.corners, if self.corners == 1 { "" } else { "s" }));
        }
        if self.tees > 0 {
            s.push(format!("{} T junction{}", self.tees, if self.tees == 1 { "" } else { "s" }));
        }
        if self.crossings > 0 {
            s.push(format!("{} crossing{}", self.crossings, if self.crossings == 1 { "" } else { "s" }));
        }
        if self.paint_cut > 0 {
            s.push("lane paint cut back".to_string());
        }
        s.join(", ")
    }
}

/// how far back from an end (`from_start`: the line's first point) a road of half width `hw` still lies on other roads
fn reach_of(line: &[(f32, f32)], from_start: bool, hw: f32, field: &Field, ground: &mut dyn FnMut(f32, f32) -> f32) -> f32 {
    let mut s = roadmesh::resample(line, 1.0);
    if !from_start {
        s.reverse();
    }
    let mut run = 0.0;
    for k in 0..s.len() {
        if k > 0 {
            run += dist(s[k - 1], s[k]);
        }
        let d = if k + 1 < s.len() { unit(s[k + 1].0 - s[k].0, s[k + 1].1 - s[k].1) } else { unit(s[k].0 - s[k - 1].0, s[k].1 - s[k - 1].1) };
        let n = perp(d);
        let y = ground(s[k].0, s[k].1);
        let clear = [-hw, SHOULDER - hw, 0.0, hw - SHOULDER, hw].iter().all(|&o| field.alpha(s[k].0 + n.0 * o, s[k].1 + n.1 * o, y) < OFF_ROAD);
        if run >= 2.0 && clear {
            return (run + 1.0).min(ZONE_MAX_M);
        }
        if run >= ZONE_MAX_M {
            break;
        }
    }
    run.min(ZONE_MAX_M) + 1.0
}

/// the paint of every road round a junction centre cut back from it
fn cut_paint(meshes: &mut BTreeMap<Key, Mesh>, at: (f32, f32), radius: &dyn Fn(&[Vtx; 3]) -> f32, cut: &mut BTreeSet<Key>) {
    let parts: BTreeSet<usize> = parts_in((at.0 - 30.0, at.1 - 30.0, at.0 + 30.0, at.1 + 30.0)).into_iter().collect();
    for (key, m) in meshes.iter_mut().filter(|(k, _)| k.1 == PAINT && parts.contains(&k.0)) {
        if m.clip_with(at.0, at.1, radius) > 0 {
            cut.insert(*key);
        }
    }
}

/// How far from a junction centre a triangle of lane paint must stop: past the edge of the road it meets (half width `hw_cross`)
/// by WHITE_BACK_M for a white line, YELLOW_BACK_M for the yellow one, as on the shipped map. `own` is the way the paint's road
/// runs, `cross` the way the road it meets runs (either sense). Square on (or either one not known) that is hw_cross + 4 / + 7 from
/// the centre; at a slant a line beside the crown crosses the other road's edge further out, so it stops at
/// (hw_cross + back + s cos) / sin from the centre, s its distance from its own crown (both sides alike, the slant at most 30 deg
/// counted, so a radius is never more than about twice the square one).
pub fn paint_back(c: (f32, f32), own: Option<(f32, f32)>, cross: Option<(f32, f32)>, hw_cross: f32, t: &[Vtx; 3]) -> f32 {
    let back = if roadmesh::white_paint(t) { WHITE_BACK_M } else { YELLOW_BACK_M };
    let square = hw_cross + back;
    let (Some(o), Some(x)) = (own, cross) else { return square };
    let (o, x) = (unit(o.0, o.1), unit(x.0, x.1));
    let sin = dot(o, perp(x)).abs().max(0.5);
    let cos = dot(o, x).abs().min(0.866_025_4);
    let g = ((t[0].p[0] + t[1].p[0] + t[2].p[0]) / 3.0, (t[0].p[2] + t[1].p[2] + t[2].p[2]) / 3.0);
    let s = dot((g.0 - c.0, g.1 - c.1), perp(o)).abs();
    // 2026-11-19 (the player's volcano: a whole part's shipped lines gone): s is meant to be the line's distance from its OWN
    // road's crown, at most a half width. Paint of some third road beside the junction gave s = the distance to that road (136 m
    // at the player's T at (703.7, -544.9)) and a 256 m radius. Paint that far from this road's crown is not on it: it gets the
    // square radius only, like paint whose way is not known
    if s > PAINT_ON_ROAD_M {
        return square;
    }
    ((hw_cross + back + s * cos) / sin).max(square)
}

/// a line further than this from a road's crown is not that road's paint (the widest road the editor builds is 24 m: half 12, plus
/// the shoulder's edge line)
const PAINT_ON_ROAD_M: f32 = 14.0;

fn split_style(style: Style, f0: f32, f1: f32, first: bool, last: bool) -> Style {
    match style {
        Style::Match(a, b) => {
            let at = |f: f32| (a as f32 + (b as f32 - a as f32) * f).round().clamp(0.0, 255.0) as u8;
            Style::Match(at(f0), at(f1))
        }
        Style::Fade(base, a, b) => Style::Fade(base, if first { a } else { None }, if last { b } else { None }),
        s => s,
    }
}

/// Lay a planned stroke into the meshes: splice / claim the old ends it meets, cut other roads' paint back at every junction, and
/// append the new road's pieces (seated on `land` like any new road, its paint riding on it). `meshes` holds Roads and paint of
/// every part within LOAD_MARGIN_M of the line (parts_near_line).
#[allow(clippy::too_many_arguments)]
pub fn lay(plan: &Plan, style: Style, width: f32, height: &mut dyn FnMut(f32, f32) -> f32, gap: &dyn Fn(f32, f32) -> bool, exact: &dyn Fn(f32, f32) -> bool, land: &dyn Fn(f32, f32) -> f32, meshes: &mut BTreeMap<Key, Mesh>) -> Laid {
    let mut laid = Laid::default();
    if plan.line.len() < 2 {
        return laid;
    }
    let hw_new = half_width(width);
    let s = centre_line(&plan.line);
    let n = s.len();
    let (p0, p1) = (s[0], s[n - 1]);
    let leave0 = unit(s[1].0 - p0.0, s[1].1 - p0.1);
    let into1 = unit(p1.0 - s[n - 2].0, p1.1 - s[n - 2].1);
    let tee = |at: (f32, f32), hw: f32, cross: Option<(f32, f32)>, along: (f32, f32)| Tee { reach: 0.0, clip_at: at, hw_cross: hw, cross, along: Some(along) };
    // the ends first: an old end spliced or claimed is what the junction stretches below must see
    let mut start_end = End::Free;
    let mut lead: Option<(f32, f32)> = None;
    let mut tail: Option<(f32, f32)> = None;
    // (junction centre, which way the road met runs there, which way the new road runs)
    let mut centres: Vec<((f32, f32), Option<(f32, f32)>, (f32, f32))> = Vec::new();
    match &plan.start {
        Meet::Join(e) => {
            let m = unit(perp(e.dir).0 + perp(leave0).0, perp(e.dir).1 + perp(leave0).1);
            let phase = end_phase(meshes, e);
            let row = splice_end(meshes, e, xz(e.at), m);
            if row.len() == 5 {
                start_end = End::Join(Join { row, along: e.v / roadmesh::V_PER_M, phase, hw: e.hw });
                laid.joins += 1;
            }
        }
        Meet::Corner(e) => {
            corner(meshes, e, hw_new, &mut lead, p0, (-leave0.0, -leave0.1));
            start_end = End::Tee(tee(p0, e.hw, Some(e.dir), leave0));
            centres.push((p0, Some(e.dir), leave0));
            laid.corners += 1;
        }
        Meet::Tee { hw, dir } => {
            start_end = End::Tee(tee(p0, *hw, *dir, leave0));
            centres.push((p0, *dir, leave0));
            laid.tees += 1;
        }
        Meet::Free => {}
    }
    let mut end_end = End::Free;
    match &plan.end {
        Meet::Corner(e) => {
            corner(meshes, e, hw_new, &mut tail, p1, into1);
            end_end = End::Tee(tee(p1, e.hw, Some(e.dir), into1));
            centres.push((p1, Some(e.dir), into1));
            laid.corners += 1;
        }
        Meet::Tee { hw, dir } => {
            end_end = End::Tee(tee(p1, *hw, *dir, into1));
            centres.push((p1, *dir, into1));
            laid.tees += 1;
        }
        _ => {}
    }
    for c in &plan.cuts {
        centres.push((c.at, c.dir, c.line_dir));
    }
    laid.crossings = plan.cuts.len();
    let field = Field::new(meshes, bbox(&plan.line, LOAD_MARGIN_M * 0.5), &|_, _| false);
    // every road's paint round each junction stops short of the new road, as shipped paint does
    let mut cut = BTreeSet::new();
    for &(c, dir_o, along) in &centres {
        cut_paint(meshes, c, &|t| paint_back(c, dir_o, Some(along), hw_new, t), &mut cut);
    }
    laid.paint_cut = cut.len();
    // the pieces between crossings
    let total: f32 = plan.line.windows(2).map(|w| dist(w[0], w[1])).sum();
    let mut pieces: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = vec![plan.line[0]];
    let mut run = 0.0;
    let mut cuts = plan.cuts.iter().peekable();
    for w in plan.line.windows(2) {
        let len = dist(w[0], w[1]);
        while let Some(c) = cuts.peek() {
            if c.along > run + len {
                break;
            }
            let t = ((c.along - run) / len.max(1e-6)).clamp(0.0, 1.0);
            let p = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
            cur.push(p);
            pieces.push(core::mem::replace(&mut cur, vec![p]));
            cuts.next();
        }
        cur.push(w[1]);
        run += len;
    }
    pieces.push(cur);
    for p in &mut pieces {
        p.dedup_by(|a, b| dist(*a, *b) < 1e-4);
    }
    let count = pieces.len();
    let mut along = 0.0;
    for (k, mut piece) in pieces.into_iter().enumerate() {
        let len: f32 = piece.windows(2).map(|w| dist(w[0], w[1])).sum();
        let (first, last) = (k == 0, k + 1 == count);
        let mut ends = Ends { start: End::Free, end: End::Free, field: Some(&field) };
        ends.start = if first { start_end.clone() } else { End::Tee(tee(piece[0], plan.cuts[k - 1].hw, plan.cuts[k - 1].dir, plan.cuts[k - 1].line_dir)) };
        ends.end = if last { end_end.clone() } else { End::Tee(tee(*piece.last().unwrap(), plan.cuts[k].hw, plan.cuts[k].dir, plan.cuts[k].line_dir)) };
        if first {
            if let Some(p) = lead {
                piece.insert(0, p);
            }
        }
        if last {
            if let Some(p) = tail {
                piece.push(p);
            }
        }
        if piece.len() < 2 {
            along += len;
            continue;
        }
        if let End::Tee(t) = &mut ends.start {
            t.reach = reach_of(&piece, true, hw_new, &field, height);
        }
        if let End::Tee(t) = &mut ends.end {
            t.reach = reach_of(&piece, false, hw_new, &field, height);
        }
        let st = split_style(style, along / total.max(1e-6), (along + len) / total.max(1e-6), first, last);
        along += len;
        for (xx, zz, mut road, mut paint) in roadmesh::road_with(&piece, st, width, height, gap, exact, &ends) {
            let flat = road.clone();
            road.seat(land, roadmesh::SEAT_CLEAR, 0.0);
            paint.follow(&flat, &road);
            let part = (zz * objfile::PARTS + xx) as usize;
            for (layer, add) in [(ROADS, road), (PAINT, paint)] {
                if add.t.is_empty() {
                    continue;
                }
                match meshes.get_mut(&(part, layer)) {
                    Some(m) => {
                        if !m.append(&add) {
                            laid.full = true;
                        }
                    }
                    None => laid.missing = true,
                }
            }
        }
    }
    laid
}

// ---- Fix junctions: the junctions already in the world --------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fixed {
    /// placed end pairs spliced into one road
    pub joins: usize,
    /// placed end pairs meeting at more than SPLICE_MAX_DEG
    pub corners: usize,
    /// placed ends on another road, built again as junction stretches
    pub tees: usize,
    /// lane paint meshes cut back
    pub paint_cut: usize,
    /// ends that already are junction stretches (or were rebuilt with the other end of a short road lying on roads all along)
    pub done_before: usize,
    /// ends that could not be redone (a part full, or not read)
    pub refused: usize,
}

impl Fixed {
    pub fn anything(&self) -> bool {
        self.joins + self.corners + self.tees + self.paint_cut > 0
    }

    pub fn summary(&self) -> String {
        let n = |k: usize, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
        let mut s = Vec::new();
        if self.joins > 0 {
            s.push(n(self.joins, "joint spliced", "joints spliced"));
        }
        if self.corners > 0 {
            s.push(n(self.corners, "corner", "corners"));
        }
        if self.tees > 0 {
            s.push(n(self.tees, "T end", "T ends"));
        }
        if self.paint_cut > 0 {
            s.push(format!("lane paint cut back in {}", n(self.paint_cut, "mesh", "meshes")));
        }
        if s.is_empty() {
            s.push("nothing".to_string());
        }
        s.join(", ")
    }
}

/// a shipped road triangle as bytes: its three vertices in order
fn tri_bytes(m: &Mesh, t: &[u16; 3]) -> Vec<u8> {
    Mesh { v: t.iter().map(|&i| m.v[i as usize]).collect(), t: vec![[0, 1, 2]], foot: None }.verts_bytes()
}

/// the triangles of a Roads mesh that are shipped (any corner looking where no placed road looks), each as its bytes, sorted
pub fn shipped_tris(m: &Mesh) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = m.t.iter().filter(|t| t.iter().any(|&i| !placed_look(m.v[i as usize].uv1))).map(|t| tri_bytes(m, t)).collect();
    out.sort();
    out
}

/// did every shipped road triangle of `before` come through into `after` with the very same bytes (and no new one appear)?
pub fn shipped_kept(before: &Mesh, after: &Mesh) -> bool {
    shipped_tris(before) == shipped_tris(after)
}

/// Repair the junctions of placed roads within `r` of `centre`: end pairs at one spot are spliced (or made a corner), ends on another
/// road become junction stretches, and every road's paint round them is cut back. Shipped Roads meshes are never changed. Running
/// it again changes nothing more.
pub fn fix(meshes: &mut BTreeMap<Key, Mesh>, centre: (f32, f32), r: f32) -> Fixed {
    let mut out = Fixed::default();
    let ends = end_rows(meshes, &|x, z| dist((x, z), centre) <= r);
    let mut paired = vec![false; ends.len()];
    // (end crown, its direction, ext, a T of its own, the end it is built across)
    let mut redo: Vec<((f32, f32), (f32, f32), f32, bool, Option<((f32, f32), (f32, f32))>)> = Vec::new();
    // 1. end pairs (values only: no vertex numbers change here)
    for i in 0..ends.len() {
        if paired[i] {
            continue;
        }
        let partners = |i: usize| -> Vec<usize> { (0..ends.len()).filter(|&j| j != i && (ends[j].seg.key, ends[j].seg.comp) != (ends[i].seg.key, ends[i].seg.comp) && dist(xz(ends[j].at), xz(ends[i].at)) <= JOIN_SNAP_M).collect() };
        let pi = partners(i);
        // two plain ends (5 columns each) at one spot, and nobody else's
        if pi.len() != 1 || partners(pi[0]) != [i] || ends[i].seg.near.len() != 5 || ends[pi[0]].seg.near.len() != 5 {
            continue;
        }
        let j = pi[0];
        paired[i] = true;
        paired[j] = true;
        let (e, f) = (&ends[i], &ends[j]);
        let on = (-f.dir.0, -f.dir.1); // the way the road goes on from the joint
        if dot(e.dir, on) >= SPLICE_MAX_DEG.to_radians().cos() {
            let m = unit(perp(e.dir).0 + perp(on).0, perp(e.dir).1 + perp(on).1);
            let at = xz(e.at);
            splice_end(meshes, e, at, m);
            splice_end(meshes, f, at, m);
            out.joins += 1;
        } else {
            // as a new road meeting an end (corner()): the wider road is built on across the other, which then ends on it as a T
            let (own, other) = if e.hw >= f.hw { (e, f) } else { (f, e) };
            redo.push((xz(own.at), own.dir, other.hw, false, Some((xz(other.at), other.dir))));
            redo.push((xz(other.at), other.dir, 0.0, false, None));
            out.corners += 1;
        }
    }
    // 2. single ends: those on another road become junction stretches
    for (i, e) in ends.iter().enumerate() {
        if paired[i] {
            continue;
        }
        if e.seg.len < 2.0 {
            out.done_before += 1;
            continue;
        }
        redo.push((xz(e.at), e.dir, 0.0, true, None));
    }
    // 3. rebuild them one by one (each changes vertex numbers, so each end is found again)
    let find = |meshes: &BTreeMap<Key, Mesh>, at: (f32, f32), dir: (f32, f32)| ends_at(meshes, at, 0.05).into_iter().find(|e| dot(e.dir, dir) > 0.999);
    for (at, dir, ext, tee, across) in redo {
        let Some(e) = find(meshes, at, dir) else {
            // a short road lying on other roads all along: the junction stretch of its other end took this end in too
            out.done_before += 1;
            continue;
        };
        let unseen = across.and_then(|(a, d)| find(meshes, a, d));
        match reemit(meshes, &e, ext, ext == 0.0, unseen.as_ref()) {
            Ok(Some((hw_o, dir_o))) => {
                if tee {
                    out.tees += 1;
                }
                paint_at(meshes, at, e.dir, e.hw, dir_o, hw_o, &mut out);
            }
            Ok(None) => {} // a free end on bare ground: nothing to do
            Err(()) => out.refused += 1,
        }
    }
    out
}

/// The paint cut of every placed road end that lies on another road (a T), exactly as Fix junctions cuts it (the other road's way
/// and half width from the Field without the end's own stretch, as reemit reads them) but with no road built again, and only on
/// the paint triangles `only` names. Ends whose crown fails `keep` are left out. Returns the paint meshes cut.
pub fn recut_paint(meshes: &mut BTreeMap<Key, Mesh>, keep: &dyn Fn(f32, f32) -> bool, only: &dyn Fn(&[Vtx; 3]) -> bool) -> usize {
    let mut out = Fixed::default();
    for e in end_rows(meshes, keep) {
        if e.seg.len < 2.0 {
            continue; // as fix(): a short end piece is part of the junction stretch of its other end
        }
        let segs = chain(meshes, &e, ZONE_MAX_M);
        let mut topos: BTreeMap<Key, Topo> = BTreeMap::new();
        for s in &segs {
            topos.entry(s.key).or_insert_with(|| topo(&meshes[&s.key]));
        }
        let own: BTreeSet<(Key, u32)> = segs.iter().map(|s| (s.key, s.comp)).collect();
        let at = xz(e.at);
        let reach = ZONE_MAX_M + LOAD_MARGIN_M * 0.5;
        let field = Field::new(meshes, (at.0 - reach, at.1 - reach, at.0 + reach, at.1 + reach), &|key, k| topos.get(&key).is_some_and(|tp| own.contains(&(key, tp.comp[k]))));
        if field.alpha(at.0, at.1, e.at[1]) < 0.5 {
            continue; // a free end on bare ground
        }
        let (hw_o, dir_o) = (field.half_width(at.0, at.1, e.at[1]), field.direction(at.0, at.1, e.at[1]));
        paint_at_only(meshes, at, e.dir, e.hw, dir_o, hw_o, only, &mut out);
    }
    out.paint_cut
}

/// what restore_paint did
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Restored {
    /// shipped paint triangles put back
    pub tris: usize,
    /// cut pieces of them taken away first (so no line is painted twice)
    pub pieces: usize,
    /// paint meshes that changed
    pub meshes: usize,
    /// left out: one of the player's roads lies over them (paint is drawn over every road, it would show on top)
    pub under_placed: usize,
    /// left out: the shipped road under them is gone
    pub no_road: usize,
    /// parts left as they were: the paint would not fit in one mesh
    pub full: usize,
    /// paint meshes cut back again at the player's junctions
    pub recut: usize,
}

impl Restored {
    pub fn summary(&self) -> String {
        let mut s = format!("{} pieces of shipped lines back in {} meshes", self.tris, self.meshes);
        if self.under_placed > 0 {
            s += &format!(", {} left off under your roads", self.under_placed);
        }
        if self.no_road > 0 {
            s += &format!(", {} where the shipped road is gone", self.no_road);
        }
        if self.full > 0 {
            s += &format!(", {} parts full", self.full);
        }
        s
    }
}

fn tri_key(v: &[Vtx; 3]) -> [(i32, i32); 3] {
    let mut k = v.map(|v| ((v.p[0] * 100.0).round() as i32, (v.p[2] * 100.0).round() as i32));
    k.sort();
    k
}

fn bary(t: &[Vtx; 3], x: f32, z: f32) -> Option<[f32; 3]> {
    let (a, b, c) = (t[0].p, t[1].p, t[2].p);
    let det = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
    if det.abs() < 1e-8 {
        return None;
    }
    let s = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / det;
    let u = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / det;
    Some([1.0 - s - u, s, u])
}

/// Shipped lane paint put back where it is missing (player 2026-11-19: the lines round the volcano went with a junction bug, see
/// paint_back): every factory paint triangle (`factory`: the factory Roads + RoadsSectoring of the same parts) whose middle passes
/// `within` and that the paint now lacks comes back, on the shipped road as it lies now (each corner moved by what the shipped road
/// under it moved since the factory: the land follows of tool 8), if a shipped road is still under it and none of the player's own
/// roads lies over it. Pieces of it left by an old cut go first. Then the restored triangles alone are cut back at every junction
/// of the player's roads (recut_paint), so they stop short of them like shipped paint; everything else keeps every byte.
/// `land_now` / `land_fac` (the land then and now) only pick which road level a point means (a street under a deck).
pub fn restore_paint(meshes: &mut BTreeMap<Key, Mesh>, factory: &BTreeMap<Key, Mesh>, within: &dyn Fn(f32, f32) -> bool, land_now: &dyn Fn(f32, f32) -> f32, land_fac: &dyn Fn(f32, f32) -> f32) -> Restored {
    let mut out = Restored::default();
    let area = (-1200.0, -1200.0, 1200.0, 1200.0);
    let placed_tri = |m: &Mesh, k: usize| m.t[k].iter().all(|&i| placed_look(m.v[i as usize].uv1));
    let shipped = Field::new(meshes, area, &|key, k| placed_tri(&meshes[&key], k));
    let placed = Field::new(meshes, area, &|key, k| !placed_tri(&meshes[&key], k));
    let fac_roads = Field::new(factory, area, &|_, _| false);
    let mut restored: BTreeSet<[(i32, i32); 3]> = BTreeSet::new();
    let keys: Vec<Key> = factory.keys().filter(|k| k.1 == PAINT).copied().collect();
    for key in keys {
        let fp = &factory[&key];
        let Some(cur) = meshes.get(&key) else { continue };
        let present: BTreeSet<[(i32, i32); 3]> = cur.t.iter().map(|t| tri_key(&[cur.v[t[0] as usize], cur.v[t[1] as usize], cur.v[t[2] as usize]])).collect();
        let yref = |x: f32, z: f32, y: f32| y + land_now(x, z) - land_fac(x, z);
        // the factory triangles that come back, by factory vertex number (shared corners stay shared)
        let mut back: Vec<[u16; 3]> = Vec::new();
        for t in &fp.t {
            let vs = [fp.v[t[0] as usize], fp.v[t[1] as usize], fp.v[t[2] as usize]];
            let g = ((vs[0].p[0] + vs[1].p[0] + vs[2].p[0]) / 3.0, (vs[0].p[2] + vs[1].p[2] + vs[2].p[2]) / 3.0);
            if !within(g.0, g.1) || present.contains(&tri_key(&vs)) {
                continue;
            }
            let gy = (vs[0].p[1] + vs[1].p[1] + vs[2].p[1]) / 3.0;
            // the shipped road is still there if it is at least half as solid here as it was in the factory (white edge lines lie on
            // the see-through shoulders, and roads fade out at their ends: a fixed opacity would call those gone)
            if shipped.alpha(g.0, g.1, yref(g.0, g.1, gy)) < 0.5 * fac_roads.alpha(g.0, g.1, gy) {
                out.no_road += 1;
                continue;
            }
            let pts = [(g.0, g.1, gy), (vs[0].p[0], vs[0].p[2], vs[0].p[1]), (vs[1].p[0], vs[1].p[2], vs[1].p[1]), (vs[2].p[0], vs[2].p[2], vs[2].p[1])];
            if pts.iter().any(|&(x, z, y)| placed.alpha(x, z, yref(x, z, y)) > 0.1) {
                out.under_placed += 1;
                continue;
            }
            back.push(*t);
        }
        if back.is_empty() {
            continue;
        }
        // each corner on the shipped road as it lies now
        let mut moved: BTreeMap<u16, Vtx> = BTreeMap::new();
        for &i in back.iter().flatten() {
            moved.entry(i).or_insert_with(|| {
                let mut v = fp.v[i as usize];
                let (x, z, y) = (v.p[0], v.p[2], v.p[1]);
                let lift = match (shipped.y(x, z, yref(x, z, y)), fac_roads.y(x, z, y)) {
                    (Some(now), Some(was)) => now - was,
                    _ => land_now(x, z) - land_fac(x, z),
                };
                v.p[1] = y + lift;
                v
            });
        }
        let add: Vec<[Vtx; 3]> = back.iter().map(|t| t.map(|i| moved[&i])).collect();
        let mut m = cur.clone();
        // the pieces an old cut left of a triangle that now comes back whole
        let white = |t: &[Vtx; 3]| roadmesh::white_paint(t);
        let mut gone = 0;
        let vv = m.v.clone();
        m.t.retain(|t| {
            let p = [vv[t[0] as usize], vv[t[1] as usize], vv[t[2] as usize]];
            let piece = add.iter().any(|a| white(a) == white(&p) && p.iter().all(|q| bary(a, q.p[0], q.p[2]).is_some_and(|w| w.iter().all(|&c| c >= -1e-3))));
            gone += piece as usize;
            !piece
        });
        let base = m.v.len();
        let order: Vec<u16> = moved.keys().copied().collect();
        let slot: BTreeMap<u16, usize> = order.iter().enumerate().map(|(k, &i)| (i, base + k)).collect();
        m.v.extend(order.iter().map(|i| moved[i]));
        if m.v.len() > roadmesh::MAX_VERTS || m.v.len() > u16::MAX as usize {
            out.full += 1;
            continue;
        }
        m.t.extend(back.iter().map(|t| t.map(|i| slot[&i] as u16)));
        m.compact();
        if m.v.len() > roadmesh::MAX_VERTS {
            out.full += 1;
            continue;
        }
        m.foot = None;
        for a in &add {
            restored.insert(tri_key(a));
        }
        out.tris += add.len();
        out.pieces += gone;
        out.meshes += 1;
        meshes.insert(key, m);
    }
    if !restored.is_empty() {
        out.recut = recut_paint(meshes, &|_, _| true, &|t| restored.contains(&tri_key(t)));
    }
    out
}

// ---- Cut road (tool 3; player 2026-11-19, modal "Smooth eraser + straight cut": click a road, click further along, only that
// road's piece between goes, cut straight across with clean ends; at a junction the cut sits at the edge of the road it meets) --

/// the soft end a cut leaves
pub const CUT_FADE_M: f32 = 1.0;
const CUT_STEP_M: f32 = 0.25;
const CUT_SNAP_MAX_M: f32 = 40.0;
/// a second click off the road takes the piece to the road's end only within this of that end
const CUT_PAST_END_M: f32 = 25.0;

/// a road under a point: its mesh, its strip (component), the road's v there and the way v grows (unit, x / z)
#[derive(Clone, Copy, Debug)]
pub struct RoadHit {
    pub key: Key,
    pub comp: u32,
    pub v: f32,
    pub dir: (f32, f32),
    pub y: f32,
}

/// what cut_road did
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutDone {
    /// road strips cut or taken away
    pub strips: usize,
    /// road triangles dropped or cut
    pub tris: usize,
    /// lane paint triangles dropped or cut
    pub paint: usize,
    /// cuts moved out of a junction to the edge of the road met there
    pub snapped: usize,
    /// where the two cuts lie (crowns)
    pub at: Vec<(f32, f32)>,
}

/// a triangle's v, height and opacity at a point, and the way v grows there (None: the point is not on it)
fn v_on(t: &[Vtx; 3], x: f32, z: f32) -> Option<(f32, (f32, f32), f32, f32)> {
    let w = bary(t, x, z)?;
    if w.iter().any(|&c| c < -1e-4) {
        return None;
    }
    let v = w[0] * t[0].uv0[1] + w[1] * t[1].uv0[1] + w[2] * t[2].uv0[1];
    let y = w[0] * t[0].p[1] + w[1] * t[1].p[1] + w[2] * t[2].p[1];
    let a = (w[0] * alpha_of(&t[0]) as f32 + w[1] * alpha_of(&t[1]) as f32 + w[2] * alpha_of(&t[2]) as f32) / 255.0;
    let (x1, z1, x2, z2) = (t[1].p[0] - t[0].p[0], t[1].p[2] - t[0].p[2], t[2].p[0] - t[0].p[0], t[2].p[2] - t[0].p[2]);
    let (d1, d2) = (t[1].uv0[1] - t[0].uv0[1], t[2].uv0[1] - t[0].uv0[1]);
    let det = x1 * z2 - x2 * z1;
    if det.abs() < 1e-9 {
        return None;
    }
    let g = ((d1 * z2 - d2 * z1) / det, (x1 * d2 - x2 * d1) / det);
    let gl = g.0.hypot(g.1);
    if gl < 1e-9 {
        return None;
    }
    Some((v, (g.0 / gl, g.1 / gl), y, a))
}

fn tri3(m: &Mesh, k: usize) -> [Vtx; 3] {
    [m.v[m.t[k][0] as usize], m.v[m.t[k][1] as usize], m.v[m.t[k][2] as usize]]
}

/// the most solid road under a point on its level (y: the point's height; NaN = any level). With `toward`, the road that runs
/// most nearly that way wins among the solid ones (inside a junction two roads lie under the click: the one cut is the one
/// that runs towards the second click)
pub fn road_at(meshes: &BTreeMap<Key, Mesh>, x: f32, y: f32, z: f32) -> Option<RoadHit> {
    road_toward(meshes, x, y, z, None)
}

pub fn road_toward(meshes: &BTreeMap<Key, Mesh>, x: f32, y: f32, z: f32, toward: Option<(f32, f32)>) -> Option<RoadHit> {
    let parts: BTreeSet<usize> = parts_in((x - 1.0, z - 1.0, x + 1.0, z + 1.0)).into_iter().collect();
    let mut best: Option<(f32, Key, usize, f32, (f32, f32), f32)> = None;
    for (&key, m) in meshes.iter().filter(|(k, _)| k.1 == ROADS && parts.contains(&k.0)) {
        for k in 0..m.t.len() {
            let t = tri3(m, k);
            let Some((v, dir, ty, a)) = v_on(&t, x, z) else { continue };
            if y.is_finite() && (ty - y).abs() > LEVEL_M {
                continue;
            }
            // any road really there counts: a road's junction stretch over another road can be nearly see-through (it takes the
            // complement of the other road's opacity), and it is still the road the player clicked (2026-11-20 live test)
            // (inside a fully solid asphalt arm the stretch is at 1.2 % opacity: any triangle under the click counts)
            let score = match toward {
                Some(w) => 10.0 + dot(dir, unit(w.0 - x, w.1 - z)).abs() + 0.001 * a,
                None => a,
            };
            if best.is_none_or(|b| score >= b.0) {
                best = Some((score, key, k, v, dir, ty));
            }
        }
    }
    let (_, key, k, v, dir, ty) = best?;
    let comp = topo(&meshes[&key]).comp[k];
    Some(RoadHit { key, comp, v, dir, y: ty })
}

/// one piece of a road: its mesh, its strip, and the v it runs from and to
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    key: Key,
    comp: u32,
    lo: f32,
    hi: f32,
}

/// the road a strip belongs to: the strip, then the strips that go on from its ends (the editor keeps one small strip per row
/// pair of a road, and each next one starts at the same points with the same v where the last one stops; across a map part's
/// border too), up and down v, as far as `reach` in v. A strip that only touches at a point with another v, or meets with its
/// v running the other way (two roads from one spot), is another road.
fn road_chain(meshes: &BTreeMap<Key, Mesh>, key: Key, comp: u32, reach: f32) -> Vec<Piece> {
    let mut topos: BTreeMap<Key, Topo> = BTreeMap::new();
    let piece_of = |meshes: &BTreeMap<Key, Mesh>, topos: &mut BTreeMap<Key, Topo>, key: Key, comp: u32| -> Option<Piece> {
        let m = meshes.get(&key)?;
        let tp = topos.entry(key).or_insert_with(|| topo(m));
        let (lo, hi) = (0..m.t.len()).filter(|&k| tp.comp[k] == comp).flat_map(|k| m.t[k]).map(|i| m.v[i as usize].uv0[1]).fold((f32::MAX, f32::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        (lo <= hi).then_some(Piece { key, comp, lo, hi })
    };
    let Some(first) = piece_of(meshes, &mut topos, key, comp) else { return Vec::new() };
    let mut out = vec![first];
    for up in [true, false] {
        let mut cur = first;
        for _ in 0..4096 {
            if (if up { cur.hi - first.hi } else { first.lo - cur.lo }) > reach {
                break;
            }
            let joint = if up { cur.hi } else { cur.lo };
            let m = &meshes[&cur.key];
            let tp = topos.entry(cur.key).or_insert_with(|| topo(m)).clone();
            let row: Vec<[f32; 3]> = (0..m.v.len()).filter(|&i| tp.vtri[i] != u32::MAX && tp.comp[tp.vtri[i] as usize] == cur.comp && (m.v[i].uv0[1] - joint).abs() < 1e-4).map(|i| m.v[i].p).collect();
            let Some(&r0) = row.first() else { break };
            let mut next: Option<Piece> = None;
            'find: for part in parts_in((r0[0] - 1.0, r0[2] - 1.0, r0[0] + 1.0, r0[2] + 1.0)) {
                let k2 = (part, ROADS);
                let Some(m2) = meshes.get(&k2) else { continue };
                let tp2 = topos.entry(k2).or_insert_with(|| topo(m2)).clone();
                for (i, w) in m2.v.iter().enumerate() {
                    let t = tp2.vtri[i];
                    if t == u32::MAX || (w.uv0[1] - joint).abs() > 1e-4 {
                        continue;
                    }
                    let c2 = tp2.comp[t as usize];
                    if out.iter().any(|q| q.key == k2 && q.comp == c2) || !row.iter().any(|p| (p[0] - w.p[0]).abs() < 0.02 && (p[2] - w.p[2]).abs() < 0.02 && (p[1] - w.p[1]).abs() < 0.5) {
                        continue;
                    }
                    let Some(q) = piece_of(meshes, &mut topos, k2, c2) else { continue };
                    // it goes on the same way: starts where this one stops
                    if (if up { (q.lo - joint).abs() } else { (q.hi - joint).abs() }) < 1e-3 {
                        next = Some(q);
                        break 'find;
                    }
                }
            }
            let Some(q) = next else { break };
            out.push(q);
            cur = q;
        }
    }
    out
}

/// the road's v, its way and height at a point on any piece of the chain
fn on_chain(meshes: &BTreeMap<Key, Mesh>, chain: &[Piece], topos: &BTreeMap<Key, Topo>, x: f32, z: f32) -> Option<(f32, (f32, f32), f32)> {
    for q in chain {
        let m = &meshes[&q.key];
        let tp = &topos[&q.key];
        if let Some(r) = (0..m.t.len()).filter(|&k| tp.comp[k] == q.comp).find_map(|k| v_on(&tri3(m, k), x, z).map(|(v, d, y, _)| (v, d, y))) {
            return Some(r);
        }
    }
    None
}

/// Cut road: the piece of the road under `a` between the clicks `a` and `b` (x, y, z) goes. The road is the chain of strips it is
/// stored as (road_chain). Both cuts run across it along its v (straight across, whatever the curve); a cut inside a junction
/// (another road under it) moves along the road to where the other road ends, so the road met there keeps every byte; `b` off
/// this road: the piece goes on to the road's end. Its lane paint goes the same way (hard), the road's cut ends fade over
/// CUT_FADE_M. Nothing else changes.
pub fn cut_road(meshes: &mut BTreeMap<Key, Mesh>, a: (f32, f32, f32), b: (f32, f32, f32)) -> Result<CutDone, String> {
    let ha = road_toward(meshes, a.0, a.1, a.2, Some((b.0, b.2))).ok_or("no road under the first cut")?;
    if dot(ha.dir, unit(b.0 - a.0, b.2 - a.2)).abs() < 0.3 {
        return Err("click the second cut further ALONG the road, not beside it".into());
    }
    let reach = (dist((a.0, a.2), (b.0, b.2)) + 2.0 * CUT_SNAP_MAX_M) * roadmesh::V_PER_M * 4.0 + 1.0;
    let chain = road_chain(meshes, ha.key, ha.comp, reach);
    let topos: BTreeMap<Key, Topo> = chain.iter().map(|q| q.key).collect::<BTreeSet<_>>().into_iter().map(|k| (k, topo(&meshes[&k]))).collect();
    let hb = on_chain(meshes, &chain, &topos, b.0, b.2);
    let s = match hb {
        Some((vb, _, _)) => (vb - ha.v).signum(),
        None => dot((b.0 - a.0, b.2 - a.2), ha.dir).signum(),
    };
    if s == 0.0 {
        return Err("click the second cut further along the road".into());
    }
    let mut done = CutDone::default();
    // the other roads (everything but this road's chain), to see a junction
    let area = (a.0.min(b.0) - 80.0, a.2.min(b.2) - 80.0, a.0.max(b.0) + 80.0, a.2.max(b.2) + 80.0);
    let mine = |key: Key, k: usize| chain.iter().any(|q| q.key == key && topos[&key].comp[k] == q.comp);
    let others = Field::new(meshes, area, &|key, k| mine(key, k));
    // a cut inside a junction walks along the road (towards the other cut) to where the other roads end
    let snap = |p: (f32, f32), v: f32, y: f32, way: f32, done: &mut CutDone| -> (f32, (f32, f32)) {
        if others.alpha(p.0, p.1, y) < 0.5 {
            return (v, p);
        }
        let mut q = p;
        let mut run = 0.0;
        while run < CUT_SNAP_MAX_M {
            let Some((vq, dq, yq)) = on_chain(meshes, &chain, &topos, q.0, q.1) else { break };
            if others.alpha(q.0, q.1, yq) < 0.05 {
                done.snapped += 1;
                return (vq, q);
            }
            q = (q.0 + dq.0 * way * CUT_STEP_M, q.1 + dq.1 * way * CUT_STEP_M);
            run += CUT_STEP_M;
        }
        (v, p)
    };
    let (va, pa) = snap((a.0, a.2), ha.v, ha.y, s, &mut done);
    done.at.push(pa);
    let (lo, hi) = match hb {
        Some((vb, _, yb)) => {
            let (vb, pb) = snap((b.0, b.2), vb, yb, -s, &mut done);
            done.at.push(pb);
            if (vb - va) * s <= 0.0 {
                return Err("the piece between the cuts lies inside a junction: nothing to take".into());
            }
            (va.min(vb), va.max(vb))
        }
        None => {
            // "to the road's end" only if the second click is near that end: a click somewhere else is not on this road (the live
            // test of 2026-11-20 took 60 m of the wrong road this way)
            let end_v = chain.iter().map(|q| if s > 0.0 { q.hi } else { q.lo }).fold(if s > 0.0 { f32::MIN } else { f32::MAX }, |r, v| if s > 0.0 { r.max(v) } else { r.min(v) });
            let mut ends: Vec<(f32, f32)> = Vec::new();
            for q in &chain {
                let m = &meshes[&q.key];
                let tp = &topos[&q.key];
                for k in (0..m.t.len()).filter(|&k| tp.comp[k] == q.comp) {
                    for &i in &m.t[k] {
                        let v = m.v[i as usize];
                        if (v.uv0[1] - end_v).abs() < 1e-4 {
                            ends.push((v.p[0], v.p[2]));
                        }
                    }
                }
            }
            let near_end = ends.iter().map(|&e| dist(e, (b.0, b.2))).fold(f32::MAX, f32::min);
            if near_end > CUT_PAST_END_M {
                return Err(format!("the second click is not on this road, nor near its end ({near_end:.0} m away): click on the same road"));
            }
            if s > 0.0 { (va, f32::INFINITY) } else { (f32::NEG_INFINITY, va) }
        }
    };
    // each mesh once: its lane paint first (it reads the road's v under it), then the road's pieces in it
    let fade = CUT_FADE_M * roadmesh::V_PER_M;
    let keys: BTreeSet<Key> = chain.iter().filter(|q| q.hi > lo - fade && q.lo < hi + fade).map(|q| q.key).collect();
    for key in keys {
        let m = meshes[&key].clone();
        let tp = &topos[&key];
        let comps: BTreeSet<u32> = chain.iter().filter(|q| q.key == key && q.hi > lo - fade && q.lo < hi + fade).map(|q| q.comp).collect();
        let here: Vec<Piece> = chain.iter().filter(|q| q.key == key).copied().collect();
        let f: Option<Vec<f32>> = meshes.get(&(key.0, PAINT)).map(|p| p.v.iter().map(|w| on_chain(meshes, &here, &topos, w.p[0], w.p[2]).map_or(f32::NAN, |r| r.0)).collect());
        if let (Some(p), Some(f)) = (meshes.get_mut(&(key.0, PAINT)), f) {
            done.paint += p.cut_band(&|_| true, &f, lo, hi, 0.0);
        }
        let f: Vec<f32> = m.v.iter().map(|w| w.uv0[1]).collect();
        let road = meshes.get_mut(&key).unwrap();
        let n = road.cut_band(&|k| comps.contains(&tp.comp[k]), &f, lo, hi, fade);
        if n > 0 {
            done.strips += comps.len();
            done.tris += n;
        }
    }
    if done.tris == 0 {
        return Err("nothing of the road lay between the cuts".into());
    }
    Ok(done)
}

// ---- stripes placed by hand (tool 1, player 2026-11-27 list item 4, modal "stripe tool + automatic stripes stay") ----------------

/// a dashed stripe: this long on, the same off (the shipped centre line)
pub const STRIPE_DASH_M: f32 = 4.0;
pub const STRIPE_W_MIN: f32 = 0.1;
pub const STRIPE_W_MAX: f32 = 0.8;
const STRIPE_STEP_M: f32 = 1.0;
/// a stripe goes only where a road is at least this solid
const STRIPE_ON_ROAD: f32 = 0.3;

/// what stripe() made: lane paint pieces by map part, and how much of the line was road and how much not
#[derive(Clone, Debug, Default)]
pub struct Striped {
    pub pieces: BTreeMap<usize, Mesh>,
    pub laid_m: f32,
    pub off_road_m: f32,
}

/// A stripe along the clicked points: lane paint (the RoadsSectoring band of its colour), `width` wide, solid or dashed, laid on the
/// road surface under it (the highest road there, + PAINT_LIFT) and only where a road is: a stretch with no road under it is left
/// out (it would float over the land, and paint is drawn over every road surface). Pieces go into the part their middle is in.
pub fn stripe(meshes: &BTreeMap<Key, Mesh>, pts: &[(f32, f32)], width: f32, yellow: bool, dashed: bool) -> Striped {
    let mut out = Striped::default();
    let line = roadmesh::resample(&smooth(pts), STRIPE_STEP_M);
    if line.len() < 2 {
        return out;
    }
    let field = Field::new(meshes, bbox(&line, 20.0), &|_, _| false);
    let (u0, u1) = if yellow { roadmesh::U_YELLOW } else { roadmesh::U_WHITE };
    let hw = width.clamp(STRIPE_W_MIN, STRIPE_W_MAX) * 0.5;
    let n = line.len();
    let mut along = vec![0.0f32; n];
    for k in 1..n {
        along[k] = along[k - 1] + dist(line[k - 1], line[k]);
    }
    let on: Vec<bool> = (0..n).map(|k| field.alpha(line[k].0, line[k].1, f32::NAN) >= STRIPE_ON_ROAD).collect();
    let dash_on = |s: f32| !dashed || (s % (2.0 * STRIPE_DASH_M)) < STRIPE_DASH_M;
    let row = |k: usize| -> Option<[Vtx; 2]> {
        let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(n - 1)]);
        let d = unit(b.0 - a.0, b.1 - a.1);
        let nrm = perp(d);
        let cy = field.y(line[k].0, line[k].1, f32::NAN)?;
        let side = |o: f32, u: f32| {
            let (x, z) = (line[k].0 + nrm.0 * o, line[k].1 + nrm.1 * o);
            let y = field.y(x, z, cy).unwrap_or(cy);
            let uv = [u, along[k] * 0.5];
            Vtx { p: [x, y + roadmesh::PAINT_LIFT, z], n: [0.0, 1.0, 0.0], col: (roadmesh::ALPHA_PAINT << 24) | roadmesh::WHITE_RGB, uv0: uv, uv1: uv }
        };
        Some([side(-hw, u0), side(hw, u1)])
    };
    let rows: Vec<Option<[Vtx; 2]>> = (0..n).map(row).collect();
    for k in 0..n - 1 {
        let len = along[k + 1] - along[k];
        if !(on[k] && on[k + 1]) {
            out.off_road_m += len;
            continue;
        }
        if !dash_on((along[k] + along[k + 1]) * 0.5) {
            continue;
        }
        let (Some(a), Some(b)) = (rows[k], rows[k + 1]) else { continue };
        let mid = ((line[k].0 + line[k + 1].0) * 0.5, (line[k].1 + line[k + 1].1) * 0.5);
        roadmesh::strip(out.pieces.entry(part_index(mid.0, mid.1)).or_default(), &a, &b);
        out.laid_m += len;
    }
    for m in out.pieces.values_mut() {
        m.compact();
    }
    out
}

/// Level road (tool 8, player 2026-11-22 modal "2 clicks on the road"): the road under `a`, from `a` to `b` (x, y, z), read from the
/// road itself: its centre line, one point per row of its strips in the order the road runs (the crown vertex, u 0), and its widest
/// half width there. Round bends and across map parts as Cut road finds them (road_chain); `b` off the road: to the road's end, only
/// if `b` is within CUT_PAST_END_M of that end.
pub fn road_line(meshes: &BTreeMap<Key, Mesh>, a: (f32, f32, f32), b: (f32, f32, f32)) -> Result<(Vec<(f32, f32)>, f32), String> {
    let ha = road_toward(meshes, a.0, a.1, a.2, Some((b.0, b.2))).ok_or("no road under the first click")?;
    if dot(ha.dir, unit(b.0 - a.0, b.2 - a.2)).abs() < 0.3 {
        return Err("click the second point further ALONG the road, not beside it".into());
    }
    let reach = (dist((a.0, a.2), (b.0, b.2)) + 2.0 * CUT_SNAP_MAX_M) * roadmesh::V_PER_M * 4.0 + 1.0;
    let chain = road_chain(meshes, ha.key, ha.comp, reach);
    let topos: BTreeMap<Key, Topo> = chain.iter().map(|q| q.key).collect::<BTreeSet<_>>().into_iter().map(|k| (k, topo(&meshes[&k]))).collect();
    let (lo, hi) = match on_chain(meshes, &chain, &topos, b.0, b.2) {
        Some((vb, _, _)) => (ha.v.min(vb), ha.v.max(vb)),
        None => {
            let s = dot((b.0 - a.0, b.2 - a.2), ha.dir).signum();
            let end_v = chain.iter().map(|q| if s > 0.0 { q.hi } else { q.lo }).fold(if s > 0.0 { f32::MIN } else { f32::MAX }, |r, v| if s > 0.0 { r.max(v) } else { r.min(v) });
            let mut near_end = f32::MAX;
            for q in &chain {
                let m = &meshes[&q.key];
                for k in (0..m.t.len()).filter(|&k| topos[&q.key].comp[k] == q.comp) {
                    for &i in &m.t[k] {
                        let v = m.v[i as usize];
                        if (v.uv0[1] - end_v).abs() < 1e-4 {
                            near_end = near_end.min(dist((v.p[0], v.p[2]), (b.0, b.2)));
                        }
                    }
                }
            }
            if near_end > CUT_PAST_END_M {
                return Err(format!("the second click is not on this road, nor near its end ({near_end:.0} m away): click on the same road"));
            }
            if s > 0.0 { (ha.v, end_v) } else { (end_v, ha.v) }
        }
    };
    let (line, half) = chain_line(meshes, &chain, &topos, lo, hi);
    if line.len() < 2 {
        return Err("too little of the road between the clicks: click further apart".into());
    }
    Ok((line, half))
}

/// a road chain's centre line between v `lo` and `hi` (one point per row, by v: the crown, u 0) and its widest half width
fn chain_line(meshes: &BTreeMap<Key, Mesh>, chain: &[Piece], topos: &BTreeMap<Key, Topo>, lo: f32, hi: f32) -> (Vec<(f32, f32)>, f32) {
    // the rows of the road between the clicks, by v: (crown, every point of the row)
    let mut rows: BTreeMap<i64, (Option<(f32, f32)>, Vec<(f32, f32)>)> = BTreeMap::new();
    for q in chain {
        let m = &meshes[&q.key];
        let tp = &topos[&q.key];
        let mut used = vec![false; m.v.len()];
        for k in (0..m.t.len()).filter(|&k| tp.comp[k] == q.comp) {
            for &i in &m.t[k] {
                used[i as usize] = true;
            }
        }
        for (_, v) in m.v.iter().enumerate().filter(|(i, _)| used[*i]) {
            if v.uv0[1] < lo - 1e-4 || v.uv0[1] > hi + 1e-4 {
                continue;
            }
            let row = rows.entry((v.uv0[1] as f64 * 1e4).round() as i64).or_default();
            if v.uv0[0].abs() < 1e-3 {
                row.0 = Some((v.p[0], v.p[2]));
            }
            row.1.push((v.p[0], v.p[2]));
        }
    }
    let mut line = Vec::with_capacity(rows.len());
    let mut half: f32 = 0.0;
    for (_, (crown, pts)) in rows {
        // no crown in the row (not a road cross-section): the middle of its two farthest points
        let c = crown.unwrap_or_else(|| {
            let mut best = (0.0, pts[0], pts[0]);
            for &p in &pts {
                for &q in &pts {
                    if dist(p, q) > best.0 {
                        best = (dist(p, q), p, q);
                    }
                }
            }
            ((best.1 .0 + best.2 .0) * 0.5, (best.1 .1 + best.2 .1) * 0.5)
        });
        half = half.max(pts.iter().map(|&p| dist(p, c)).fold(0.0, f32::max));
        // one point per spot: a strip's last row is the next strip's first
        if line.last().is_none_or(|&l| dist(l, c) > 0.05) {
            line.push(c);
        }
    }
    (line, half)
}

#[cfg(test)]
thread_local! {
    /// every Fix junctions paint cut: (centre, placed end's way, its half width, the other road's way, its half width)
    pub static PAINT_AT_LOG: std::cell::RefCell<Vec<((f32, f32), (f32, f32), f32, Option<(f32, f32)>, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Fix junctions' paint cut at one junction: paint running with the placed end's road stops `hw_o` + 4 / 7 from the centre, paint
/// running with the other road `hw_e` + 4 / 7 (each road's paint stops past the other road's edge)
fn paint_at(meshes: &mut BTreeMap<Key, Mesh>, at: (f32, f32), d_e: (f32, f32), hw_e: f32, d_o: Option<(f32, f32)>, hw_o: f32, out: &mut Fixed) {
    paint_at_only(meshes, at, d_e, hw_e, d_o, hw_o, &|_| true, out)
}

/// paint_at for the paint triangles `only` names; the rest is left alone byte for byte
#[allow(clippy::too_many_arguments)]
fn paint_at_only(meshes: &mut BTreeMap<Key, Mesh>, at: (f32, f32), d_e: (f32, f32), hw_e: f32, d_o: Option<(f32, f32)>, hw_o: f32, only: &dyn Fn(&[Vtx; 3]) -> bool, out: &mut Fixed) {
    #[cfg(test)]
    PAINT_AT_LOG.with(|l| l.borrow_mut().push((at, d_e, hw_e, d_o, hw_o)));
    let mut cut = BTreeSet::new();
    let radius = |t: &[Vtx; 3]| {
        if !only(t) {
            return 0.0;
        }
        let e = [(0, 1), (1, 2), (2, 0)].iter().map(|&(a, b)| (t[b].p[0] - t[a].p[0], t[b].p[2] - t[a].p[2])).max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))).unwrap();
        let d = unit(e.0, e.1);
        match d_o {
            // paint running with the placed end's road stops past the other road, and the other way round
            Some(o) if dot(d, d_e).abs() >= dot(d, o).abs() => paint_back(at, Some(d_e), Some(o), hw_o, t),
            Some(o) => paint_back(at, Some(o), Some(d_e), hw_e, t),
            None => paint_back(at, None, None, hw_e.max(hw_o), t),
        }
    };
    cut_paint(meshes, at, &radius, &mut cut);
    out.paint_cut += cut.len();
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::roadmesh::{road, SEAT_CLEAR};

    /// a free spot in part (10, 10), away from its borders
    const P: (f32, f32) = (60.0, -60.0);
    const EDITOR: &str = r"D:\Projects Overflow\City Racing Editor\Data";

    fn flat(_: f32, _: f32) -> f32 {
        10.0
    }

    fn no(_: f32, _: f32) -> bool {
        false
    }

    fn land(_: f32, _: f32) -> f32 {
        10.0
    }

    fn solid(style: Style) -> f32 {
        roadmesh::road_alpha(if style == Style::Dirt { 0.0 } else { 255.0 }) as f32 / 255.0
    }

    /// empty Roads and paint for every part near these points (what the editor reads round a stroke)
    fn world(around: &[(f32, f32)]) -> BTreeMap<Key, Mesh> {
        let mut m = BTreeMap::new();
        for part in parts_near_line(around, LOAD_MARGIN_M) {
            for layer in [ROADS, PAINT] {
                m.insert((part, layer), Mesh::default());
            }
        }
        m
    }

    /// a placed road as add_road laid it before there were junctions
    fn put(m: &mut BTreeMap<Key, Mesh>, pts: &[(f32, f32)], style: Style, width: f32) {
        for (xx, zz, mut r, mut p) in road(pts, style, width, &mut flat, &no, &no) {
            let f = r.clone();
            r.seat(&land, SEAT_CLEAR, 0.0);
            p.follow(&f, &r);
            let part = (zz * objfile::PARTS + xx) as usize;
            assert!(m.entry((part, ROADS)).or_default().append(&r));
            assert!(m.entry((part, PAINT)).or_default().append(&p));
        }
    }

    /// tool 8 Smooth (player 2026-11-27): a land sample finds its road and that road's crown straight across it, anywhere on the
    /// road and up to ROAD_PAST_M past its edge; not further out, not a road on another level; round a bend too
    #[test]
    fn a_land_sample_finds_its_road_and_its_crown() {
        let past = crate::terrain::ROAD_PAST_M;
        let mut m = world(&[P]);
        put(&mut m, &[(P.0 - 40.0, P.1), (P.0 + 40.0, P.1)], Style::Asphalt, 14.0);
        let f = Field::new(&m, (P.0 - 80.0, P.1 - 80.0, P.0 + 80.0, P.1 + 80.0), &|_, _| false);
        let hw = roadmesh::half_width(14.0);
        for dz in [-hw - 0.6, -5.0, -2.0, 0.0, 3.0, hw - 0.5, hw + 0.8] {
            let o = f.on_road(P.0 + 1.3, P.1 + dz, 10.0, past).unwrap_or_else(|| panic!("no road at {dz}"));
            assert!((o.crown.0 - (P.0 + 1.3)).abs() < 0.05 && (o.crown.1 - P.1).abs() < 0.05, "{dz}: crown {:?}", o.crown);
            assert!(o.along.1.abs() < 1e-3 && (o.along.0.abs() - 1.0).abs() < 1e-3, "{dz}: along {:?}", o.along);
        }
        assert!(f.on_road(P.0, P.1 + hw + past + 1.5, 10.0, past).is_none());
        assert!(f.on_road(P.0, P.1, 25.0, past).is_none(), "a road 15 m below is another level");
        // a bend: the crown found is on the road's centre (within the 4 m rows' chords)
        let mut b = world(&[P]);
        let arc: Vec<(f32, f32)> = (0..=12).map(|k| {
            let a = k as f32 * 0.13;
            (P.0 - 40.0 + 40.0 * a.sin(), P.1 - 40.0 + 40.0 * a.cos())
        }).collect();
        put(&mut b, &arc, Style::Dirt, 12.0);
        let fb = Field::new(&b, (P.0 - 100.0, P.1 - 100.0, P.0 + 100.0, P.1 + 100.0), &|_, _| false);
        let o = fb.on_road(P.0 - 40.0 + 40.0 * 0.78f32.sin() * 1.08, P.1 - 40.0 + 40.0 * 0.78f32.cos() * 1.08, 10.0, past).unwrap();
        let r = (o.crown.0 - (P.0 - 40.0)).hypot(o.crown.1 - (P.1 - 40.0));
        assert!((r - 40.0).abs() < 0.6, "crown {r} m from the bend's centre");
    }

    /// READ ONLY (the player's Editor world, or SM_DATA): Smooth over real roads with steep land beside them, plain against "roads
    /// kept level" (40 dabs, brush 16 m, full strength): how much the road leans across before and after, at the spot and 8 m
    /// either way along it. Prints the spots (for the live test) and checks kept never leans a road more than it was
    #[test]
    #[ignore]
    fn smooth_on_the_players_steep_roads() {
        use crate::terrain::{self, Brush, Shape};
        let d = std::env::var("SM_DATA").unwrap_or(EDITOR.into());
        let Ok(hdr) = std::fs::read(format!(r"{d}\World.hdr")) else { return };
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h0: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let mut meshes = BTreeMap::new();
        for zz in 0..20usize {
            for xx in 0..20usize {
                let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh")) else { continue };
                if let Some(m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) {
                    meshes.insert((zz * 20 + xx, ROADS), m);
                }
            }
        }
        let field = Field::new(&meshes, (-1200.0, -1200.0, 1200.0, 1200.0), &|_, _| false);
        let mut cand: Vec<(f32, (f32, f32), (f32, f32))> = Vec::new();
        for m in meshes.values() {
            for v in m.v.iter().filter(|v| v.uv0[0].abs() < 1e-4 && alpha_of(v) > 100).step_by(3) {
                let Some(dir) = field.direction(v.p[0], v.p[2], v.p[1]) else { continue };
                let n = perp(dir);
                let side = (terrain::height(&h0, v.p[0] + n.0 * 12.0, v.p[2] + n.1 * 12.0) - terrain::height(&h0, v.p[0] - n.0 * 12.0, v.p[2] - n.1 * 12.0)).abs();
                if side > 6.0 {
                    cand.push((side, (v.p[0], v.p[2]), n));
                }
            }
        }
        cand.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut spots: Vec<(f32, (f32, f32), (f32, f32))> = Vec::new();
        for c in cand {
            if spots.len() < 10 && spots.iter().all(|s| dist(s.1, c.1) > 60.0) {
                spots.push(c);
            }
        }
        assert!(!spots.is_empty(), "no steep road found");
        let b = Brush { shape: Shape::Smooth, strength: 1.0, radius: 16.0, ..Brush::default() };
        let lean = |h: &[f32], c: (f32, f32), n: (f32, f32)| {
            let d = perp(n);
            [-8.0f32, 0.0, 8.0]
                .iter()
                .map(|k| {
                    let p = (c.0 + d.0 * k, c.1 + d.1 * k);
                    (terrain::height(h, p.0 + n.0 * 4.0, p.1 + n.1 * 4.0) - terrain::height(h, p.0 - n.0 * 4.0, p.1 - n.1 * 4.0)).abs() / 8.0
                })
                .fold(0.0, f32::max)
        };
        let (mut sum_plain, mut sum_kept) = (0.0, 0.0);
        for (side, c, n) in &spots {
            let rs = terrain::RoadSamples::new(c.0, c.1, b.radius + 8.0, &|i| {
                let (px, pz) = terrain::pos(i);
                field.on_road(px, pz, h0[i], terrain::ROAD_PAST_M)
            });
            let (mut plain, mut kept) = (h0.clone(), h0.clone());
            for _ in 0..40 {
                for (i, v) in terrain::dab(&plain, &b, c.0, c.1, 0.0, 0.1, 1000.0, &|_| 1.0).0 {
                    plain[i] = v;
                }
                for (i, v) in terrain::dab_roads(&kept, &b, c.0, c.1, 0.0, 0.1, 1000.0, &|_| 1.0, &|i| rs.get(i)).0 {
                    kept[i] = v;
                }
            }
            let (l0, lp, lk) = (lean(&h0, *c, *n), lean(&plain, *c, *n), lean(&kept, *c, *n));
            println!("SM ({:.0},{:.0}) across ({:.3},{:.3}) land beside {side:.1} m over 24 m | road samples {} | lean before {:.1} % plain {:.1} % kept {:.1} %", c.0, c.1, n.0, n.1, rs.count(), l0 * 100.0, lp * 100.0, lk * 100.0);
            sum_plain += lp;
            sum_kept += lk;
            assert!(lk <= l0 + 0.01, "kept leaned the road at {c:?}: {l0} -> {lk}");
        }
        assert!(sum_kept < sum_plain, "kept {sum_kept} vs plain {sum_plain}");
    }

    /// READ ONLY (the player's Editor world, or SM_DATA): Level road twice in a row up a real volcano road (stretch a -> b, then
    /// b -> c, as the player continues a road), both sides. The climb along the crown is printed before and after; past the outer
    /// ends it must not move, and at the joint b no shelf (player 2026-11-27: the ends were flat pads that ruined a continued road)
    #[test]
    #[ignore]
    fn level_road_chained_up_the_players_volcano_road() {
        use crate::terrain::{self, BedSide};
        let d = std::env::var("SM_DATA").unwrap_or(EDITOR.into());
        let Ok(hdr) = std::fs::read(format!(r"{d}\World.hdr")) else { return };
        let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h0: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let mut meshes = BTreeMap::new();
        for zz in 0..20usize {
            for xx in 0..20usize {
                let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/Roads.msh")) else { continue };
                if let Some(m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) {
                    meshes.insert((zz * 20 + xx, ROADS), m);
                }
            }
        }
        let field = Field::new(&meshes, (-1200.0, -1200.0, 1200.0, 1200.0), &|_, _| false);
        for start in [(683.0f32, -545.0f32), (538.0, -541.0), (594.0, -656.0)] {
            // walk the crown 2 m at a time: 30 m back (to see past the start), then the two stretches of 48 m, then 30 m on
            let y0 = field.y(start.0, start.1, f32::NAN).unwrap();
            let mut p = field.on_road(start.0, start.1, y0, 0.0).unwrap().crown;
            let mut dir = field.direction(p.0, p.1, y0).unwrap();
            let mut walk = |p: &mut (f32, f32), dir: &mut (f32, f32), sign: f32| -> Option<(f32, f32)> {
                let y = field.y(p.0, p.1, f32::NAN)?;
                let q = (p.0 + dir.0 * 2.0 * sign, p.1 + dir.1 * 2.0 * sign);
                let o = field.on_road(q.0, q.1, y, 0.0)?;
                let nd = o.along;
                *dir = if dot(nd, *dir) < 0.0 { (-nd.0, -nd.1) } else { nd };
                *p = o.crown;
                Some(*p)
            };
            let mut back = vec![p];
            let (mut pb, mut db) = (p, dir);
            for _ in 0..15 {
                match walk(&mut pb, &mut db, -1.0) {
                    Some(q) => back.push(q),
                    None => break,
                }
            }
            back.reverse();
            let mut path = back;
            let mut ok = true;
            for _ in 0..(24 + 24 + 15) {
                match walk(&mut p, &mut dir, 1.0) {
                    Some(q) => path.push(q),
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || path.len() < 70 {
                println!("CH {start:?}: the road could not be walked far enough ({} points), skipped", path.len());
                continue;
            }
            let i0 = path.len() - 1 - 15 - 48; // a
            let (a, b, c) = (path[i0], path[i0 + 24], path[i0 + 48]);
            let pr = |k: usize| format!("({:.2},{:.2})", path[k].0, path[k].1);
            println!("CHPTS {start:?} a {} b {} c {} | before a: {} | after c: {}", pr(i0), pr(i0 + 24), pr(i0 + 48), (i0 - 8..i0).map(pr).collect::<Vec<_>>().join(" "), (i0 + 49..(i0 + 57).min(path.len())).map(pr).collect::<Vec<_>>().join(" "));
            let y = |q: (f32, f32)| field.y(q.0, q.1, f32::NAN).unwrap();
            for (side, old) in [(BedSide::Carry, false), (BedSide::Carry, true), (BedSide::Pull, false), (BedSide::Pull, true)] {
                terrain::OLD_ENDS.with(|o| o.set(old));
                let mut h = h0.clone();
                let mut read = true;
                for (u, v) in [(a, b), (b, c)] {
                    let Ok((line, half)) = road_line(&meshes, (u.0, y(u), u.1), (v.0, y(v), v.1)) else {
                        read = false;
                        break;
                    };
                    let (ch, _) = terrain::road_bed_side(&h, &line, half, terrain::BED_FADE_DEFAULT, terrain::BED_ALONG_DEFAULT, -100.0, 240.0, &|_| 1.0, side);
                    for (i, v) in ch {
                        h[i] = v;
                    }
                }
                if !read {
                    println!("CH {start:?}: Level road could not read this stretch (as in the editor: it says so and changes nothing), skipped");
                    terrain::OLD_ENDS.with(|o| o.set(false));
                    break;
                }
                let prof = |g: &[f32]| path.iter().map(|q| terrain::height(g, q.0, q.1)).collect::<Vec<f32>>();
                let (p0, p1) = (prof(&h0), prof(&h));
                let outside = (0..i0.saturating_sub(5)).chain(i0 + 48 + 5..path.len()).map(|k| (p1[k] - p0[k]).abs()).fold(0.0f32, f32::max);
                // right past the ends (the first 10 m) too: there the old pads did the most
                let near = (i0.saturating_sub(5)..i0).chain(i0 + 49..(i0 + 48 + 5).min(path.len())).map(|k| (p1[k] - p0[k]).abs()).fold(0.0f32, f32::max);
                let bend = |p: &[f32], ks: std::ops::Range<usize>| ks.map(|k| (p[k + 1] - 2.0 * p[k] + p[k - 1]).abs()).fold(0.0f32, f32::max);
                let joint = bend(&p1, i0 + 21..i0 + 27);
                let ends = bend(&p1, i0 - 3..i0 + 3).max(bend(&p1, i0 + 45..i0 + 51));
                let grade = (p0[i0 + 48] - p0[i0]) / 96.0;
                // the blend: the levelling fades out over BED_FADE_DEFAULT along, read through land samples 4 m apart (+ a bend)
                let far = (0..i0.saturating_sub(8)).chain(i0 + 48 + 8..path.len()).map(|k| (p1[k] - p0[k]).abs()).fold(0.0f32, f32::max);
                println!(
                    "CH {start:?} {side:?}{}: climb {:.1} % | road moved past the ends: 0-10 m {:.3} m, 10-16 m {:.3} m, beyond {:.3} m | bend per 2 m at the joint {:.3}, at the ends {:.3} (land before: {:.3})",
                    if old { " OLD ENDS" } else { "" },
                    grade * 100.0,
                    near,
                    outside,
                    far,
                    joint,
                    ends,
                    bend(&p0, 1..path.len() - 1)
                );
                terrain::OLD_ENDS.with(|o| o.set(false));
                if old {
                    continue;
                }
                // (a road bending past the end runs beside the stretch: Carry's side blend reaches it by a centimetre or two, Pull's
                // by more - it pulls the land beside the road to the road's height; the old flat pads moved it by metres here)
                assert!(outside < 0.25 && far < 0.06, "{start:?} {side:?}: the road past the ends moved {outside} / {far} m");
            }
        }
    }

    /// a new road through the junction pass, as add_road lays it now
    fn draw(m: &mut BTreeMap<Key, Mesh>, pts: &[(f32, f32)], style: Style, width: f32) -> (Plan, Laid) {
        for part in parts_near_line(pts, LOAD_MARGIN_M) {
            for layer in [ROADS, PAINT] {
                m.entry((part, layer)).or_default();
            }
        }
        let plan = plan(pts, m, &mut flat);
        let laid = lay(&plan, style, width, &mut flat, &no, &no, &land, m);
        assert!(!laid.full && !laid.missing);
        (plan, laid)
    }

    fn all(m: &BTreeMap<Key, Mesh>) -> Field {
        Field::new(m, (-1300.0, -1300.0, 1300.0, 1300.0), &|_, _| false)
    }

    /// inside the shoulders of the straight stretch a -> b (half width hw)
    fn band(p: (f32, f32), a: (f32, f32), b: (f32, f32), hw: f32) -> bool {
        let d = unit(b.0 - a.0, b.1 - a.1);
        let q = (p.0 - a.0, p.1 - a.1);
        let t = dot(q, d);
        t >= 0.0 && t <= dist(a, b) && dot(q, perp(d)).abs() <= hw - SHOULDER
    }

    /// the opacity the game shows, every 10 cm within r of a centre where `inside` says: (least, most, how many points)
    fn scan(f: &Field, c: (f32, f32), r: f32, inside: &dyn Fn((f32, f32)) -> bool, want: &dyn Fn((f32, f32)) -> f32) -> (f32, f32, usize) {
        let (mut lo, mut hi, mut n) = (f32::MAX, f32::MIN, 0);
        let (mut at_lo, mut at_hi) = ((0.0, 0.0), (0.0, 0.0));
        let k = (r / 0.1) as i32;
        for i in -k..=k {
            for j in -k..=k {
                let p = (c.0 + i as f32 * 0.1 + 0.013, c.1 + j as f32 * 0.1 + 0.017);
                if dist(p, c) > r || !inside(p) {
                    continue;
                }
                let e = f.alpha(p.0, p.1, f32::NAN) - want(p);
                if e < lo {
                    (lo, at_lo) = (e, p);
                }
                if e > hi {
                    (hi, at_hi) = (e, p);
                }
                n += 1;
            }
        }
        println!("    least at ({:.2}, {:.2}), most at ({:.2}, {:.2})", at_lo.0, at_lo.1, at_hi.0, at_hi.1);
        (lo, hi, n)
    }

    fn load(data: &str, parts: &[usize]) -> Option<BTreeMap<Key, Mesh>> {
        let h = std::fs::read(format!(r"{data}\World.hdr")).ok()?;
        let p = std::fs::read(format!(r"{data}\World.pak")).ok()?;
        let mut out = BTreeMap::new();
        for &part in parts {
            for (layer, name) in [(ROADS, "Roads.msh"), (PAINT, "RoadsSectoring.msh")] {
                let file = format!("Data/Landscape/{:02}_{:02}/{}", part % 20, part / 20, name);
                let m = match crate::pak::find(&h, &file) {
                    Some((s, o)) => Mesh::parse(&p[o as usize..(o + s) as usize]).expect(&file),
                    None => Mesh::default(),
                };
                out.insert((part, layer), m);
            }
        }
        Some(out)
    }

    /// a placed road made to look shipped (its mask points where no placed road looks), as (roads, paint) maps by part
    fn shipped_road(pts: &[(f32, f32)], lift: f32) -> BTreeMap<Key, Mesh> {
        let mut out = BTreeMap::new();
        let mut h = |_: f32, _: f32| 10.0 + lift;
        for (xx, zz, mut r, mut p) in road(pts, Style::Asphalt, 17.0, &mut h, &no, &no) {
            for v in r.v.iter_mut().chain(p.v.iter_mut()) {
                v.uv1 = [0.3, 0.6];
            }
            r.foot = None;
            p.foot = None;
            let part = (zz * 20 + xx) as usize;
            out.entry((part, ROADS)).or_insert_with(Mesh::default).append(&r);
            out.entry((part, PAINT)).or_insert_with(Mesh::default).append(&p);
        }
        assert!(out.keys().all(|k| !out[k].t.is_empty() || k.1 == PAINT));
        out
    }

    fn keys_of(m: &Mesh) -> BTreeSet<[(i32, i32); 3]> {
        m.t.iter().map(|t| tri_key(&[m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]])).collect()
    }

    fn lost_lines(f: &BTreeMap<Key, Mesh>) -> BTreeMap<Key, Mesh> {
        f.iter().map(|(k, m)| (*k, if k.1 == PAINT { Mesh::default() } else { m.clone() })).collect()
    }

    const EW: [(f32, f32); 2] = [(10.0, -60.0), (110.0, -60.0)];

    /// the factory lines of a shipped road all come back, exactly, and a second press changes nothing
    #[test]
    fn restore_puts_lost_shipped_lines_back_exactly_once() {
        let fac = shipped_road(&EW, 0.0);
        let mut now = lost_lines(&fac);
        let r = restore_paint(&mut now, &fac, &|_, _| true, &flat, &flat);
        let n: usize = fac.iter().filter(|(k, _)| k.1 == PAINT).map(|(_, m)| m.t.len()).sum();
        assert_eq!((r.tris, r.under_placed, r.no_road, r.full, r.recut), (n, 0, 0, 0, 0), "{r:?}");
        for (k, m) in fac.iter().filter(|(k, _)| k.1 == PAINT) {
            assert_eq!(keys_of(&now[k]), keys_of(m));
            assert_eq!(now[k].t.len(), m.t.len());
            for t in &now[k].t {
                for &i in t {
                    let v = now[k].v[i as usize];
                    assert!(m.v.iter().any(|w| w.p == v.p && w.uv0 == v.uv0 && w.col == v.col), "a corner not as shipped");
                }
            }
        }
        let again = now.clone();
        let r2 = restore_paint(&mut now, &fac, &|_, _| true, &flat, &flat);
        assert_eq!(r2.tris, 0);
        assert_eq!(now, again, "a second restore changes nothing");
    }

    /// land raised 3 m under the shipped road (tool 8): its lines come back 3 m up, on it
    #[test]
    fn restored_lines_ride_the_shipped_road_where_the_land_moved_it() {
        let fac = shipped_road(&EW, 0.0);
        let raised = shipped_road(&EW, 3.0);
        let mut now = lost_lines(&raised);
        let up = |_: f32, _: f32| 13.0;
        let r = restore_paint(&mut now, &fac, &|_, _| true, &up, &flat);
        assert!(r.tris > 0);
        for (k, m) in fac.iter().filter(|(k, _)| k.1 == PAINT) {
            for v in &now[k].v {
                let w = m.v.iter().find(|w| w.p[0] == v.p[0] && w.p[2] == v.p[2]).expect("a shipped corner");
                assert!((v.p[1] - (w.p[1] + 3.0)).abs() < 1e-4, "{} vs {}", v.p[1], w.p[1]);
            }
        }
    }

    /// the player's own road ending ON the shipped road (a T): no line comes back under it, the lines stop short of it as shipped
    /// lines do, and another road's lines elsewhere keep every byte
    #[test]
    fn restored_lines_stay_off_the_players_roads_and_stop_short_of_their_junctions() {
        let fac = shipped_road(&EW, 0.0);
        let other = shipped_road(&[(10.0, -100.0), (110.0, -100.0)], 0.0);
        let mut now = lost_lines(&fac);
        // the second shipped road keeps its lines
        for (k, m) in &other {
            now.entry(*k).or_insert_with(Mesh::default).append(m);
        }
        let mut fac_all = fac.clone();
        for (k, m) in &other {
            fac_all.entry(*k).or_insert_with(Mesh::default).append(m);
        }
        // a placed road from the north ends on the shipped road's crown at x 60
        for (xx, zz, r, p) in road(&[(60.0, -20.0), (60.0, -60.0)], Style::Dirt, 12.0, &mut flat, &no, &no) {
            let part = (zz * 20 + xx) as usize;
            now.entry((part, ROADS)).or_insert_with(Mesh::default).append(&r);
            now.entry((part, PAINT)).or_insert_with(Mesh::default).append(&p);
        }
        let others_before: Vec<Mesh> = now.iter().filter(|(k, _)| k.1 == PAINT).map(|(_, m)| m.clone()).collect();
        let r = restore_paint(&mut now, &fac_all, &|_, _| true, &flat, &flat);
        assert!(r.tris > 0 && r.under_placed > 0, "{r:?}");
        let placed: Vec<&Mesh> = now.iter().filter(|(k, _)| k.1 == ROADS).map(|(_, m)| m).collect();
        let field = Field::new(&now, (-1200.0, -1200.0, 1200.0, 1200.0), &|key, k| !now[&key].t[k].iter().all(|&i| placed_look(now[&key].v[i as usize].uv1)));
        let _ = placed;
        for (k, m) in now.iter().filter(|(k, _)| k.1 == PAINT) {
            for t in &m.t {
                let vs = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
                if vs.iter().all(|v| (v.p[2] + 60.0).abs() < 9.0) && !vs.iter().all(|v| placed_look(v.uv1)) {
                    // restored shipped paint: never under the placed road, never inside the junction
                    let g = ((vs[0].p[0] + vs[1].p[0] + vs[2].p[0]) / 3.0, (vs[0].p[2] + vs[1].p[2] + vs[2].p[2]) / 3.0);
                    assert!(field.alpha(g.0, g.1, 10.0) <= 0.1, "a line under the player's road at {g:?} ({k:?})");
                    assert!(vs.iter().all(|v| dist(xz(v.p), (60.0, -60.0)) >= 6.0 + WHITE_BACK_M - 0.05), "a line inside the junction at {g:?}");
                }
            }
        }
        // the far road's lines: untouched
        for (k, m) in other.iter().filter(|(k, _)| k.1 == PAINT) {
            let now_keys = keys_of(&now[k]);
            assert!(keys_of(m).is_subset(&now_keys));
        }
        let _ = others_before;
    }

    /// what an old cut left of a line is replaced by the whole line, never painted twice
    #[test]
    fn restore_replaces_the_pieces_an_old_cut_left() {
        let fac = shipped_road(&EW, 0.0);
        let mut now = fac.clone();
        for (k, m) in now.iter_mut().filter(|(k, _)| k.1 == PAINT) {
            let _ = k;
            m.clip_disc(60.3, -59.2, 31.0, 33.0);
        }
        let r = restore_paint(&mut now, &fac, &|_, _| true, &flat, &flat);
        assert!(r.tris > 0 && r.pieces > 0, "{r:?}");
        for (k, m) in fac.iter().filter(|(k, _)| k.1 == PAINT) {
            assert_eq!(keys_of(&now[k]), keys_of(m));
            assert_eq!(now[k].t.len(), m.t.len(), "every factory piece once, no leftover piece");
        }
    }

    /// a shipped road the player erased gets no lines back; the rest of it does. Only the area asked for changes
    #[test]
    fn no_lines_where_the_shipped_road_is_gone_and_only_inside_the_area() {
        let fac = shipped_road(&EW, 0.0);
        let mut now = lost_lines(&fac);
        for (_, m) in now.iter_mut().filter(|(k, _)| k.1 == ROADS) {
            m.erase(30.0, -60.0, 14.0);
        }
        let r = restore_paint(&mut now, &fac, &|x, _| x < 80.0, &flat, &flat);
        assert!(r.tris > 0 && r.no_road > 0, "{r:?}");
        for (_, m) in now.iter().filter(|(k, _)| k.1 == PAINT) {
            for t in &m.t {
                let g = (m.v[t[0] as usize].p[0] + m.v[t[1] as usize].p[0] + m.v[t[2] as usize].p[0]) / 3.0;
                assert!(g < 80.0, "a line outside the area came back at x {g}");
                assert!((g - 30.0).abs() > 6.0, "a line came back where the road was erased (x {g})");
            }
        }
    }

    fn placed_road(pts: &[(f32, f32)], width: f32) -> BTreeMap<Key, Mesh> {
        let mut out = BTreeMap::new();
        for (xx, zz, r, p) in road(pts, Style::Asphalt, width, &mut flat, &no, &no) {
            let part = (zz * 20 + xx) as usize;
            out.entry((part, ROADS)).or_insert_with(Mesh::default).append(&r);
            out.entry((part, PAINT)).or_insert_with(Mesh::default).append(&p);
        }
        out
    }

    fn all_verts(m: &BTreeMap<Key, Mesh>, layer: usize) -> Vec<Vtx> {
        m.iter().filter(|(k, _)| k.1 == layer).flat_map(|(_, m)| m.t.iter().flat_map(|t| t.map(|i| m.v[i as usize]))).collect()
    }

    /// the piece between two clicks goes, cut straight across, both ends fading in over CUT_FADE_M, its lane paint with it
    #[test]
    fn cut_road_takes_the_piece_between_the_clicks_straight_across() {
        let before = placed_road(&[(10.0, -60.0), (110.0, -60.0)], 14.0);
        let mut m = before.clone();
        let done = cut_road(&mut m, (40.0, 10.0, -60.0), (80.0, 10.0, -61.0)).expect("cut");
        assert!(done.strips >= 1 && done.tris > 0 && done.paint > 0 && done.snapped == 0, "{done:?}");
        for v in all_verts(&m, ROADS) {
            assert!(v.p[0] <= 40.0 + 2e-3 || v.p[0] >= 80.0 - 2e-3, "road left between the cuts at x {}", v.p[0]);
            if (v.p[0] - 40.0).abs() < 2e-3 || (v.p[0] - 80.0).abs() < 2e-3 {
                assert!(alpha_of(&v) <= 1, "a cut end is see-through ({})", alpha_of(&v));
            }
        }
        for v in all_verts(&m, PAINT) {
            assert!(v.p[0] <= 40.0 + 2e-3 || v.p[0] >= 80.0 - 2e-3, "a line left between the cuts at x {}", v.p[0]);
        }
        // well away from the cuts, every vertex as it was
        let far: Vec<Vtx> = all_verts(&before, ROADS).into_iter().filter(|v| v.p[0] < 38.0 || v.p[0] > 82.0).collect();
        let now = all_verts(&m, ROADS);
        assert!(far.iter().all(|v| now.contains(v)), "the road away from the cuts changed");
    }

    /// a T: the player's arm ends on a shipped road. A click inside the junction and one past the arm's far end: the arm goes from
    /// the shipped road's edge to its end, the shipped road keeps every byte, the arm's stub over the junction stays
    #[test]
    fn cut_road_at_a_junction_cuts_at_the_edge_of_the_road_met_and_leaves_it_whole() {
        let mut m = shipped_road(&EW, 0.0);
        for (k, p) in placed_road(&[(60.0, -20.0), (60.0, -60.0)], 12.0) {
            m.entry(k).or_insert_with(Mesh::default).append(&p);
        }
        let before = m.clone();
        let done = cut_road(&mut m, (60.0, 10.0, -58.0), (60.0, 10.0, -10.0)).expect("cut");
        assert_eq!(done.snapped, 1, "{done:?}");
        for (k, b) in before.iter().filter(|(k, _)| k.1 == ROADS) {
            assert!(shipped_kept(b, &m[k]), "the shipped road was touched in {k:?}");
        }
        let arm: Vec<Vtx> = all_verts(&m, ROADS).into_iter().filter(|v| placed_look(v.uv1)).collect();
        assert!(!arm.is_empty(), "the stub over the junction stays");
        let edge = -60.0 + half_width(17.0);
        assert!(arm.iter().all(|v| v.p[2] <= edge + 0.6), "arm left north of the shipped road's edge ({:.2})", arm.iter().map(|v| v.p[2]).fold(f32::MIN, f32::max));
    }

    /// a piece across a map part's border: the strips that continue the road in the next part go too, as far as the second click
    #[test]
    fn cut_road_follows_the_road_into_the_next_part() {
        let before = placed_road(&[(90.0, -60.0), (160.0, -60.0)], 14.0);
        assert!(before.keys().filter(|k| k.1 == ROADS).count() >= 2, "the test road crosses a part border");
        let mut m = before.clone();
        let done = cut_road(&mut m, (100.0, 10.0, -60.0), (145.0, 10.0, -60.0)).expect("cut");
        assert!(done.strips >= 2, "{done:?}");
        for v in all_verts(&m, ROADS) {
            assert!(v.p[0] <= 100.0 + 2e-3 || v.p[0] >= 145.0 - 0.05, "road left between the cuts at x {}", v.p[0]);
        }
    }

    /// Level road reads the road's own centre and width between the clicks, across a part border, round a bend, and refuses clicks
    /// beside the road or far off its end
    #[test]
    fn level_road_reads_the_roads_own_centre_line_and_width() {
        // straight, over a part border (x 120): the line runs on z -60 from the first click to the second, half width 7
        let m = placed_road(&[(90.0, -60.0), (160.0, -60.0)], 14.0);
        let (line, half) = road_line(&m, (100.0, 10.0, -61.0), (145.0, 10.0, -58.0)).expect("line");
        assert!((half - 7.0).abs() < 0.3, "half width {half}");
        assert!(line.iter().all(|p| (p.1 + 60.0).abs() < 0.05), "off the crown: {line:?}");
        let (x0, x1) = (line.first().unwrap().0.min(line.last().unwrap().0), line.first().unwrap().0.max(line.last().unwrap().0));
        assert!((x0 - 100.0).abs() < 4.5 && (x1 - 145.0).abs() < 4.5, "{x0}..{x1}");
        assert!(line.windows(2).all(|w| dist(w[0], w[1]) < 6.0), "gaps in the line");
        // a bend: every point of the line is on the road's crown (the road is smoothed, so: within its half width of the clicked
        // corner line, and the line turns)
        let bend = placed_road(&[(20.0, -20.0), (60.0, -20.0), (60.0, -80.0)], 12.0);
        let (line, half) = road_line(&bend, (30.0, 10.0, -20.0), (60.0, 10.0, -70.0)).expect("bend");
        assert!((half - 6.0).abs() < 0.4, "half width {half}");
        let (a, z) = (line.first().unwrap(), line.last().unwrap());
        assert!((a.1 + 20.0).abs() < 1.0 && (z.0 - 60.0).abs() < 1.0, "the line runs from the first arm to the second: {a:?} .. {z:?}");
        // second click to past the end (within 25 m): to the end; beside the road: refused
        assert!(road_line(&m, (100.0, 10.0, -60.0), (175.0, 10.0, -60.0)).is_ok());
        assert!(road_line(&m, (100.0, 10.0, -60.0), (100.0, 10.0, -20.0)).is_err());
        assert!(road_line(&m, (100.0, 10.0, -60.0), (260.0, 10.0, -60.0)).is_err());
        // a shipped road works the same way
        let s = shipped_road(&EW, 0.0);
        let (line, half) = road_line(&s, (40.0, 0.2, -60.0), (90.0, 0.2, -60.0)).expect("shipped");
        assert!(line.len() >= 5 && half > 5.0, "{} points, half {half}", line.len());
    }

    /// READ ONLY (2026-11-22, list item 3: "a new dirt road joined to another dirt road leaves gaps in the dirt decal"): wherever two
    /// different roads overlap (a join), every 0.5 m: how solid the surface should be (the most solid road's design there: its look's
    /// opacity inside its shoulders, fading to 0 at its edge) against how solid all the road surfaces there are together. Flags points
    /// at under 60 % of the design, grouped in 4 m squares. GAP_DATA = another Data folder.
    #[test]
    #[ignore]
    fn dirtgaps_at_the_players_joins() {
        let ed = std::env::var("GAP_DATA").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
        let (Ok(hdr), Ok(pak)) = (std::fs::read(format!(r"{ed}\World.hdr")), std::fs::read(format!(r"{ed}\World.pak"))) else { return };
        let mut world: BTreeMap<Key, Mesh> = BTreeMap::new();
        for part in 0..400usize {
            for (layer, file) in [(ROADS, "Roads.msh"), (PAINT, "RoadsSectoring.msh")] {
                if let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{:02}_{:02}/{file}", part % 20, part / 20)) {
                    if let Some(m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) {
                        world.insert((part, layer), m);
                    }
                }
            }
        }
        // GAP_VS = "x,z,r": every road surface of this world against the factory over that disc (what the game shows), 0.25 m grid
        if let Ok(spec) = std::env::var("GAP_VS") {
            let v: Vec<f32> = spec.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            let (x, z, r) = (v[0], v[1], v[2]);
            let Some(fac) = load(crate::grid::FACTORY_DATA, &parts_in((x - r, z - r, x + r, z + r))) else { return };
            let area = (x - r - 20.0, z - r - 20.0, x + r + 20.0, z + r + 20.0);
            let (now, ff) = (Field::new(&world, area, &|_, _| false), Field::new(&fac, area, &|_, _| false));
            let (mut worst, mut sum, mut n, mut at) = (0.0f32, 0.0f32, 0usize, (0.0, 0.0));
            let k = (r / 0.25) as i32;
            for i in -k..=k {
                for j in -k..=k {
                    let (px, pz) = (x + i as f32 * 0.25 + 0.013, z + j as f32 * 0.25 + 0.017);
                    if (px - x).hypot(pz - z) > r {
                        continue;
                    }
                    let d = (now.alpha(px, pz, f32::NAN) - ff.alpha(px, pz, f32::NAN)).abs();
                    if d > worst {
                        (worst, at) = (d, (px, pz));
                    }
                    sum += d;
                    n += 1;
                }
            }
            println!("VS FACTORY over ({x}, {z}) r {r}: {n} points, mean difference {:.4}, worst {worst:.4} at ({:.2}, {:.2}): shows {:.3}, factory {:.3}", sum / n as f32, at.0, at.1, now.alpha(at.0, at.1, f32::NAN), ff.alpha(at.0, at.1, f32::NAN));
            // how many points are off by more than 0.05, and how far they lie from the disc's centre line along x (the strokes)
            let mut off: Vec<f32> = Vec::new();
            for i in -k..=k {
                for j in -k..=k {
                    let (px, pz) = (x + i as f32 * 0.25 + 0.013, z + j as f32 * 0.25 + 0.017);
                    if (px - x).hypot(pz - z) <= r && (now.alpha(px, pz, f32::NAN) - ff.alpha(px, pz, f32::NAN)).abs() > 0.05 {
                        off.push(pz);
                    }
                }
            }
            if !off.is_empty() {
                println!("   {} points off by > 0.05, z from {:.2} to {:.2}", off.len(), off.iter().cloned().fold(f32::MAX, f32::min), off.iter().cloned().fold(f32::MIN, f32::max));
            }
        }
        // GAP_LINES=1: how many shipped lane paint pieces Restore lines (whole map) would put back here (a dry run in memory)
        if std::env::var("GAP_LINES").is_ok() {
            let Some(fac) = load(crate::grid::FACTORY_DATA, &(0..400).collect::<Vec<_>>()) else { return };
            let alt = |d: &str| -> Vec<f32> {
                let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
                let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
                let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
                pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
            };
            let (h_now, h_fac) = (alt(&ed), alt(crate::grid::FACTORY_DATA));
            let mut w = world.clone();
            let res = restore_paint(&mut w, &fac, &|_, _| true, &|x, z| roadmesh::land_at(&h_now, x, z), &|x, z| roadmesh::land_at(&h_fac, x, z));
            println!("LINES: Restore lines (whole map) would put back {} shipped paint pieces in {} meshes ({} stay off under placed roads, {} where the shipped road is gone)", res.tris, res.meshes, res.under_placed, res.no_road);
            for (k, m) in w.iter().filter(|(k, m)| k.1 == PAINT && world.get(*k) != Some(*m)) {
                let old: BTreeSet<(i32, i32)> = world[k].v.iter().map(|v| ((v.p[0] * 10.0) as i32, (v.p[2] * 10.0) as i32)).collect();
                let new: Vec<(f32, f32)> = m.v.iter().filter(|v| !old.contains(&((v.p[0] * 10.0) as i32, (v.p[2] * 10.0) as i32))).map(|v| (v.p[0], v.p[2])).collect();
                let (x0, x1) = (new.iter().map(|p| p.0).fold(f32::MAX, f32::min), new.iter().map(|p| p.0).fold(f32::MIN, f32::max));
                let (z0, z1) = (new.iter().map(|p| p.1).fold(f32::MAX, f32::min), new.iter().map(|p| p.1).fold(f32::MIN, f32::max));
                println!("   part {:02}_{:02}: {} new paint vertices, x {x0:.0}..{x1:.0}, z {z0:.0}..{z1:.0}", k.0 % 20, k.0 / 20, new.len());
            }
        }
        let gaps = gap_scan(&world);
        // GAP_RESTORE = "x,z,r;...": the tool 3 restore brush there, in memory (roads, then lane paint, as restore_surface_step)
        if let Ok(spec) = std::env::var("GAP_RESTORE") {
            let Some(fac) = load(crate::grid::FACTORY_DATA, &(0..400).collect::<Vec<_>>()) else { return };
            let alt = |d: &str| -> Vec<f32> {
                let hdr = std::fs::read(format!(r"{d}\World.hdr")).unwrap();
                let pak = std::fs::read(format!(r"{d}\World.pak")).unwrap();
                let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
                pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
            };
            let (h_now, h_fac) = (alt(&ed), alt(crate::grid::FACTORY_DATA));
            let mut w = world.clone();
            for p in spec.split(';') {
                let v: Vec<f32> = p.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                let (x, z, r) = (v[0], v[1], v[2]);
                let mut n = 0;
                for part in parts_in((x - r, z - r, x + r, z + r)) {
                    let key = (part, ROADS);
                    if let (Some(m), Some(fm)) = (w.get_mut(&key), fac.get(&key)) {
                        n += roadmesh::restore_shipped(m, fm, &h_now, &h_fac, x, z, r);
                    }
                }
                let res = restore_paint(&mut w, &fac, &|px, pz| (px - x).hypot(pz - z) <= r, &|px, pz| roadmesh::land_at(&h_now, px, pz), &|px, pz| roadmesh::land_at(&h_fac, px, pz));
                let sh = |m: &BTreeMap<Key, Mesh>| Field::new(m, (x - 30.0, z - 30.0, x + 30.0, z + 30.0), &|key, k| key.1 == ROADS && placed_look(m[&key].v[m[&key].t[k][0] as usize].uv1));
                let (before, after, ff) = (sh(&world), sh(&w), Field::new(&fac, (x - 30.0, z - 30.0, x + 30.0, z + 30.0), &|_, _| false));
                let mut worst: f32 = 0.0;
                for i in -16..=16 {
                    for j in -16..=16 {
                        let (px, pz) = (x + i as f32 * 0.25, z + j as f32 * 0.25);
                        if (px - x).hypot(pz - z) <= r * 0.8 {
                            worst = worst.max((after.alpha(px, pz, f32::NAN) - ff.alpha(px, pz, f32::NAN)).abs());
                        }
                    }
                }
                println!("RESTORE ({x}, {z}) r {r}: {n} factory road triangles, {} line pieces; shipped opacity at the centre {:.2} -> {:.2} (factory {:.2}); worst off the factory inside the brush {worst:.4}", res.tris, before.alpha(x, z, f32::NAN), after.alpha(x, z, f32::NAN), ff.alpha(x, z, f32::NAN));
            }
            let placed_kept = world.iter().filter(|(k, _)| k.1 == ROADS).all(|(k, m)| {
                let p = |m: &Mesh| m.t.iter().map(|t| t.map(|i| m.v[i as usize])).filter(|t| t.iter().all(|v| placed_look(v.uv1))).collect::<Vec<_>>();
                p(m) == p(&w[k])
            });
            println!("AFTER the restore brush (every placed road triangle kept byte for byte: {placed_kept}):");
            gap_scan(&w);
        }
        // GAP_FIX=1: Fix junctions (F) round every gap, in memory, as the player would press it there; then the scan again, and
        // every shipped road triangle checked byte for byte
        if std::env::var("GAP_FIX").is_ok() {
            let mut fixed = world.clone();
            let r: f32 = std::env::var("GAP_FIXR").ok().and_then(|s| s.parse().ok()).unwrap_or(30.0);
            for &(at, ..) in &gaps {
                let was = fixed.clone();
                let f = fix(&mut fixed, at, r);
                println!("  Fix junctions round ({:.0}, {:.0}): {}", at.0, at.1, f.summary());
                // where the changed road vertices are
                for (k, m) in fixed.iter().filter(|(k, m)| k.1 == ROADS && was.get(*k) != Some(*m)) {
                    let old: BTreeSet<(i32, i32)> = was[k].v.iter().map(|v| ((v.p[0] * 10.0) as i32, (v.p[2] * 10.0) as i32)).collect();
                    let new: Vec<(f32, f32)> = m.v.iter().filter(|v| !old.contains(&((v.p[0] * 10.0) as i32, (v.p[2] * 10.0) as i32))).map(|v| (v.p[0], v.p[2])).collect();
                    if let (Some(lo), Some(hi)) = (new.iter().map(|p| p.0).reduce(f32::min), new.iter().map(|p| p.0).reduce(f32::max)) {
                        let (zl, zh) = (new.iter().map(|p| p.1).fold(f32::MAX, f32::min), new.iter().map(|p| p.1).fold(f32::MIN, f32::max));
                        println!("      part {:02}_{:02}: new vertices x {lo:.0}..{hi:.0}, z {zl:.0}..{zh:.0}", k.0 % 20, k.0 / 20);
                    }
                }
            }
            let kept = world.iter().filter(|(k, _)| k.1 == ROADS).all(|(k, m)| shipped_kept(m, &fixed[k]));
            println!("AFTER Fix junctions (shipped road surfaces kept byte for byte: {kept}):");
            let fac = load(crate::grid::FACTORY_DATA, &(0..400).collect::<Vec<_>>());
            for (at, ..) in gap_scan(&fixed) {
                if let Some(fac) = &fac {
                    let ff = Field::new(fac, (at.0 - 20.0, at.1 - 20.0, at.0 + 20.0, at.1 + 20.0), &|_, _| false);
                    let fy = ff.y(at.0, at.1, f32::NAN).unwrap_or(f32::NAN);
                    let shipped_now = Field::new(&fixed, (at.0 - 20.0, at.1 - 20.0, at.0 + 20.0, at.1 + 20.0), &|key, k| placed_look(fixed[&key].v[fixed[&key].t[k][0] as usize].uv1));
                    println!("      at ({:.2}, {:.2}): FACTORY opacity {:.2}, shipped surfaces now {:.2}, all surfaces now {:.2}", at.0, at.1, ff.alpha(at.0, at.1, fy), shipped_now.alpha(at.0, at.1, fy), all(&fixed).alpha(at.0, at.1, fy));
                }
                for e in ends_at(&fixed, at, 12.0) {
                    println!("      end at ({:.2}, {:.2}) {:.1} m away, runs ({:+.2}, {:+.2}), half {:.1}, {} columns, v {:.2}, look {:.0}", e.at[0], e.at[2], dist(xz(e.at), at), e.dir.0, e.dir.1, e.hw, e.seg.near.len(), e.v, e.look);
                    // the other roads (without this end's own stretch): the angle between them, and how far on the end would have to go
                    let segs = chain(&fixed, &e, ZONE_MAX_M);
                    let own: BTreeSet<(Key, u32)> = segs.iter().map(|s| (s.key, s.comp)).collect();
                    let topos: BTreeMap<Key, Topo> = own.iter().map(|o| o.0).collect::<BTreeSet<_>>().into_iter().map(|k| (k, topo(&fixed[&k]))).collect();
                    let a = xz(e.at);
                    let field = Field::new(&fixed, (a.0 - 80.0, a.1 - 80.0, a.0 + 80.0, a.1 + 80.0), &|key, k| topos.get(&key).is_some_and(|tp| own.contains(&(key, tp.comp[k]))));
                    let y = e.at[1];
                    let mut walk = String::new();
                    for d in [0.0f32, 2.0, 4.0, 8.0, 12.0, 20.0, 30.0] {
                        let q = (a.0 + e.dir.0 * d, a.1 + e.dir.1 * d);
                        let c = field.crown(q.0, q.1, y);
                        walk += &format!(" [{d:.0} m: a {:.2} u {}]", field.alpha(q.0, q.1, y), c.map_or("-".into(), |c| format!("{:+.2}", c.u)));
                    }
                    let ang = field.direction(a.0, a.1, y).or_else(|| field.direction(at.0, at.1, y)).map(|o| dot(o, e.dir).abs().min(1.0).acos().to_degrees());
                    println!("        other road at the end: alpha {:.2}, angle to it {:?} deg; on along the road:{walk}", field.alpha(a.0, a.1, y), ang);
                }
            }
        }
    }

    /// dirtgaps' scan: prints and returns the 4 m squares with a gap (worst point, points, worst opacity, meant)
    fn gap_scan(world: &BTreeMap<Key, Mesh>) -> Vec<((f32, f32), usize, f32, f32)> {
        let meshes: BTreeMap<Key, Mesh> = world.iter().filter(|(k, _)| k.1 == ROADS).map(|(k, m)| (*k, m.clone())).collect();
        // which road each strip belongs to: placed strips by their chain, shipped strips each their own
        let mut road_of: BTreeMap<(Key, u32), usize> = BTreeMap::new();
        let mut placed_road: Vec<bool> = Vec::new();
        let keys: Vec<Key> = meshes.keys().copied().collect();
        for &key in &keys {
            let m = &meshes[&key];
            let tp = topo(m);
            for k in 0..m.t.len() {
                let c = tp.comp[k];
                if road_of.contains_key(&(key, c)) {
                    continue;
                }
                let placed = m.t[k].iter().all(|&i| placed_look(m.v[i as usize].uv1));
                let id = placed_road.len();
                placed_road.push(placed);
                if placed {
                    for q in road_chain(&meshes, key, c, 1e6) {
                        road_of.entry((q.key, q.comp)).or_insert(id);
                    }
                }
                road_of.entry((key, c)).or_insert(id);
            }
        }
        // every road triangle with its road, bucketed by 4 m squares
        struct T3 {
            v: [Vtx; 3],
            road: usize,
            placed: bool,
        }
        let mut tris: Vec<T3> = Vec::new();
        let mut grid: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
        for (&key, m) in &meshes {
            let tp = topo(m);
            for (k, t) in m.t.iter().enumerate() {
                let v = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
                let road = road_of[&(key, tp.comp[k])];
                let (x0, x1) = (v.iter().map(|v| v.p[0]).fold(f32::MAX, f32::min), v.iter().map(|v| v.p[0]).fold(f32::MIN, f32::max));
                let (z0, z1) = (v.iter().map(|v| v.p[2]).fold(f32::MAX, f32::min), v.iter().map(|v| v.p[2]).fold(f32::MIN, f32::max));
                let i = tris.len();
                tris.push(T3 { v, road, placed: placed_road[road] });
                for gx in (x0 / 4.0).floor() as i32..=(x1 / 4.0).floor() as i32 {
                    for gz in (z0 / 4.0).floor() as i32..=(z1 / 4.0).floor() as i32 {
                        grid.entry((gx, gz)).or_default().push(i);
                    }
                }
            }
        }
        // the squares where two roads meet, and in them every 0.5 m
        let mut flagged: BTreeMap<(i32, i32), (usize, f32, f32, BTreeSet<usize>, bool, (f32, f32))> = BTreeMap::new();
        let mut joins = 0usize;
        for (&(gx, gz), list) in &grid {
            let roads: BTreeSet<usize> = list.iter().map(|&i| tris[i].road).collect();
            if roads.len() < 2 || !list.iter().any(|&i| tris[i].placed) {
                continue;
            }
            joins += 1;
            for sx in 0..8 {
                for sz in 0..8 {
                    let (x, z) = (gx as f32 * 4.0 + 0.25 + sx as f32 * 0.5, gz as f32 * 4.0 + 0.25 + sz as f32 * 0.5);
                    let mut hits: Vec<(f32, f32, f32, &T3)> = Vec::new(); // (actual alpha, design, y)
                    for &i in list {
                        let t = &tris[i];
                        let Some(w) = bary(&t.v, x, z) else { continue };
                        if w.iter().any(|&c| c < -1e-4) {
                            continue;
                        }
                        let a = (w[0] * alpha_of(&t.v[0]) as f32 + w[1] * alpha_of(&t.v[1]) as f32 + w[2] * alpha_of(&t.v[2]) as f32) / 255.0;
                        let u = (w[0] * t.v[0].uv0[0] + w[1] * t.v[1].uv0[0] + w[2] * t.v[2].uv0[0]).abs();
                        let y = w[0] * t.v[0].p[1] + w[1] * t.v[1].p[1] + w[2] * t.v[2].p[1];
                        // a placed triangle see-through at every corner (erased, cut, a claimed end) is meant to show nothing
                        let own = if t.placed && t.v.iter().all(|v| alpha_of(v) <= CLAIMED) {
                            0.0
                        } else if t.placed {
                            roadmesh::road_alpha(placed_mix(t.v[0].uv1)) as f32 / 255.0
                        } else {
                            t.v.iter().map(|v| alpha_of(v)).max().unwrap_or(0) as f32 / 255.0
                        };
                        let design = own * ((1.0 - u) / 0.3).clamp(0.0, 1.0);
                        hits.push((a, design, y, t));
                    }
                    if hits.is_empty() {
                        continue;
                    }
                    // one level: the highest surface's (a deck over a street is another level)
                    let top = hits.iter().map(|h| h.2).fold(f32::MIN, f32::max);
                    // a road that shows nothing here and is meant to show nothing is not there
                    let lvl: Vec<&(f32, f32, f32, &T3)> = hits.iter().filter(|h| h.2 > top - LEVEL_M && (h.0 > 0.004 || h.1 > 0.0)).collect();
                    let design = lvl.iter().map(|h| h.1).fold(0.0, f32::max);
                    let got = 1.0 - lvl.iter().fold(1.0, |r, h| r * (1.0 - h.0.clamp(0.0, 1.0)));
                    let here: BTreeSet<usize> = lvl.iter().map(|h| h.3.road).collect();
                    if design >= 0.6 && got < 0.6 * design && here.len() >= 2 {
                        let dirt = lvl.iter().any(|h| h.3.placed && placed_mix(h.3.v[0].uv1) < 128.0);
                        let e = flagged.entry((gx, gz)).or_insert((0, f32::MAX, 0.0, BTreeSet::new(), false, (x, z)));
                        e.0 += 1;
                        if got < e.1 {
                            e.1 = got;
                            e.5 = (x, z);
                        }
                        e.2 = f32::max(e.2, design);
                        e.3.extend(here);
                        e.4 |= dirt;
                    }
                }
            }
        }
        // GAP_AT = "x,z;x,z": every surface within 1.5 m of those points, at 0.5 m steps along x
        if let Ok(s) = std::env::var("GAP_AT") {
            for p in s.split(';') {
                let v: Vec<f32> = p.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                println!("AT ({}, {})", v[0], v[1]);
                for dx in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
                    for dz in [-1.0f32, 0.0, 1.0] {
                        let (x, z) = (v[0] + dx, v[1] + dz);
                        let Some(list) = grid.get(&((x / 4.0).floor() as i32, (z / 4.0).floor() as i32)) else { continue };
                        let mut row = format!("  ({x:7.2}, {z:7.2}):");
                        for &i in list {
                            let t = &tris[i];
                            let Some(w) = bary(&t.v, x, z) else { continue };
                            if w.iter().any(|&c| c < -1e-4) {
                                continue;
                            }
                            let a = (w[0] * alpha_of(&t.v[0]) as f32 + w[1] * alpha_of(&t.v[1]) as f32 + w[2] * alpha_of(&t.v[2]) as f32) / 255.0;
                            let u = w[0] * t.v[0].uv0[0] + w[1] * t.v[1].uv0[0] + w[2] * t.v[2].uv0[0];
                            let vv = w[0] * t.v[0].uv0[1] + w[1] * t.v[1].uv0[1] + w[2] * t.v[2].uv0[1];
                            let y = w[0] * t.v[0].p[1] + w[1] * t.v[1].p[1] + w[2] * t.v[2].p[1];
                            let corner_a: Vec<u32> = t.v.iter().map(|q| alpha_of(q)).collect();
                            row += &format!("  [road {} {} u {:+.2} v {:.2} a {:.2} {:?} y {:.2}]", t.road, if t.placed { "P" } else { "S" }, u, vv, a, corner_a, y);
                        }
                        println!("{row}");
                    }
                }
            }
        }
        println!("{joins} 4 m squares where a placed road meets another road; {} with a gap", flagged.len());
        let mut out = Vec::new();
        for (_, (n, worst, design, roads, dirt, at)) in &flagged {
            let kinds: Vec<&str> = roads.iter().map(|&r| if placed_road[r] { "placed" } else { "shipped" }).collect();
            println!("  GAP ({:7.1}, {:7.1}): {n:2} of 64 points, worst {:.2} where {:.2} was meant, roads {:?} {}", at.0, at.1, worst, design, kinds, if *dirt { "DIRT" } else { "" });
            out.push((*at, *n, *worst, *design));
        }
        out
    }

    /// READ ONLY (2026-11-22, list items 5 + 8): every road the player placed, as Level road would take it end to end: how much the
    /// land under it leans across the road and how bumpy it is along it, before and after the bed (made in memory, default sliders,
    /// the Editor exe's water 6.4 m). cargo test --release --lib bedcheck -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bedcheck_the_players_placed_roads() {
        let ed = std::env::var("BED_DATA").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
        let (Ok(hdr), Ok(pak)) = (std::fs::read(format!(r"{ed}\World.hdr")), std::fs::read(format!(r"{ed}\World.pak"))) else { return };
        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat").unwrap();
        let h: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let mut meshes: BTreeMap<Key, Mesh> = BTreeMap::new();
        for part in 0..400usize {
            for (layer, file) in [(ROADS, "Roads.msh"), (PAINT, "RoadsSectoring.msh")] {
                if let Some((s, o)) = crate::pak::find(&hdr, &format!("Data/Landscape/{:02}_{:02}/{file}", part % 20, part / 20)) {
                    if let Some(m) = Mesh::parse(&pak[o as usize..(o + s) as usize]) {
                        meshes.insert((part, layer), m);
                    }
                }
            }
        }
        let water = 80.0 * 0.08;
        let mut seen: BTreeSet<(Key, u32)> = BTreeSet::new();
        let mut rows = Vec::new();
        let keys: Vec<Key> = meshes.keys().filter(|k| k.1 == ROADS).copied().collect();
        for key in keys {
            let m = &meshes[&key];
            let tp = topo(m);
            for k in 0..m.t.len() {
                let c = tp.comp[k];
                if seen.contains(&(key, c)) || !m.t[k].iter().all(|&i| placed_look(m.v[i as usize].uv1)) {
                    continue;
                }
                let chain = road_chain(&meshes, key, c, 1e6);
                for q in &chain {
                    seen.insert((q.key, q.comp));
                }
                let topos: BTreeMap<Key, Topo> = chain.iter().map(|q| q.key).collect::<BTreeSet<_>>().into_iter().map(|k| (k, topo(&meshes[&k]))).collect();
                let (lo, hi) = chain.iter().fold((f32::MAX, f32::MIN), |r, q| (r.0.min(q.lo), r.1.max(q.hi)));
                let (line, half) = chain_line(&meshes, &chain, &topos, lo, hi);
                if line.len() < 4 {
                    continue;
                }
                // BED_SPAN = "x0,z0,x1,z1" (a live test's two clicks): every row of the road between them, on its own centre line,
                // lean in this world and in the player's (BED_BASE, default the Editor copy)
                if let Ok(span) = std::env::var("BED_SPAN") {
                    let v: Vec<f32> = span.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    let (a, b) = ((v[0], v[1]), (v[2], v[3]));
                    let base = std::env::var("BED_BASE").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
                    let bh: Vec<f32> = (|| {
                        let hdr = std::fs::read(format!(r"{base}\World.hdr")).ok()?;
                        let pak = std::fs::read(format!(r"{base}\World.pak")).ok()?;
                        let (s, o) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat")?;
                        Some(pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
                    })()
                    .unwrap_or_default();
                    let near = |p: (f32, f32)| dist(p, a) < 3.0 || dist(p, b) < 3.0;
                    if bh.len() == h.len() && line.iter().any(|&p| near(p)) {
                        let ia = line.iter().enumerate().min_by(|x, y| dist(*x.1, a).total_cmp(&dist(*y.1, a))).unwrap().0;
                        let ib = line.iter().enumerate().min_by(|x, y| dist(*x.1, b).total_cmp(&dist(*y.1, b))).unwrap().0;
                        let (i0, i1) = (ia.min(ib), ia.max(ib));
                        println!("  SPAN road from ({:.0}, {:.0}), rows {i0}..{i1} of {}, half {half:.1}", line[0].0, line[0].1, line.len());
                        for i in i0.max(1)..=i1.min(line.len() - 2) {
                            let d = unit(line[i + 1].0 - line[i - 1].0, line[i + 1].1 - line[i - 1].1);
                            let n = (d.1, -d.0);
                            let p = line[i];
                            let t = |g: &[f32], s: f32| crate::terrain::height(g, p.0 + n.0 * s, p.1 + n.1 * s);
                            let l = |g: &[f32], s: f32| (t(g, s) - t(g, -s)).abs() / (2.0 * s);
                            println!("    ({:7.1}, {:6.1}) lean at the edges {:4.1} % -> {:4.1} %   at 3 m {:4.1} % -> {:4.1} %   centre {:6.2} -> {:6.2}", p.0, p.1, l(&bh, half) * 100.0, l(&h, half) * 100.0, l(&bh, 3.0) * 100.0, l(&h, 3.0) * 100.0, t(&bh, 0.0), t(&h, 0.0));
                        }
                    }
                }
                // lean: the land's height difference from one edge to the other, per metre across; bumps: the sharpest bend of
                // the land under the centre per 4 m step
                let lean = |g: &[f32]| {
                    let mut worst: f32 = 0.0;
                    for i in 1..line.len() - 1 {
                        let (a, b) = (line[i - 1], line[i + 1]);
                        let d = unit(b.0 - a.0, b.1 - a.1);
                        let n = (d.1, -d.0);
                        let p = line[i];
                        let (l, r) = (crate::terrain::height(g, p.0 + n.0 * half, p.1 + n.1 * half), crate::terrain::height(g, p.0 - n.0 * half, p.1 - n.1 * half));
                        if crate::terrain::height(g, p.0, p.1) >= water {
                            worst = worst.max((l - r).abs() / (2.0 * half));
                        }
                    }
                    worst
                };
                let bumps = |g: &[f32]| {
                    let y: Vec<f32> = line.iter().map(|p| crate::terrain::height(g, p.0, p.1)).collect();
                    (1..y.len() - 1).map(|i| (y[i + 1] - 2.0 * y[i] + y[i - 1]).abs()).fold(0.0f32, f32::max)
                };
                let (ch, _) = crate::terrain::road_bed(&h, &line, half, crate::terrain::BED_FADE_DEFAULT, crate::terrain::BED_ALONG_DEFAULT, water, 240.0, &|_| 1.0);
                let mut after = h.clone();
                for &(i, v) in &ch {
                    after[i] = v;
                }
                let moved = ch.iter().map(|&(i, v)| (v - h[i]).abs()).fold(0.0f32, f32::max);
                // the same with BedSide::Carry
                {
                    let (cc, _) = crate::terrain::road_bed_side(&h, &line, half, crate::terrain::BED_FADE_DEFAULT, crate::terrain::BED_ALONG_DEFAULT, water, 240.0, &|_| 1.0, crate::terrain::BedSide::Carry);
                    let mut ca = h.clone();
                    for &(i, v) in &cc {
                        ca[i] = v;
                    }
                    let cm = cc.iter().map(|&(i, v)| (v - h[i]).abs()).fold(0.0f32, f32::max);
                    let big = |c: &[(usize, f32)]| c.iter().filter(|&&(i, v)| (v - h[i]).abs() > 5.0).count();
                    println!("  COMPARE lean {:5.1} % -> pull {:4.1} % / carry {:4.1} %   bumps {:4.2} -> {:4.2} / {:4.2}   most moved {:5.2} / {:5.2} m   over 5 m: {} / {} samples   ({:.0}, {:.0})", lean(&h) * 100.0, lean(&after) * 100.0, lean(&ca) * 100.0, bumps(&h), bumps(&after), bumps(&ca), moved, cm, big(&ch), big(&cc), line[0].0, line[0].1);
                }
                if moved > 5.0 {
                    // the biggest moves: where they are against the road (beside it, or past an end), and the land round them
                    let mut big: Vec<(usize, f32)> = ch.iter().filter(|&&(i, v)| (v - h[i]).abs() > 5.0).copied().collect();
                    big.sort_by(|a, b| (b.1 - h[b.0]).abs().total_cmp(&(a.1 - h[a.0]).abs()));
                    for &(i, v) in big.iter().take(4) {
                        let p = crate::terrain::pos(i);
                        let (k, d) = line.iter().enumerate().map(|(k, q)| (k, dist(*q, p))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                        let (r, c) = (i / 600, i % 600);
                        let nb: Vec<f32> = [(r - 1, c), (r + 1, c), (r, c - 1), (r, c + 1)].iter().map(|&(rr, cc)| h[rr * 600 + cc]).collect();
                        println!("    BIG {:+6.2} m at ({:.0}, {:.0}): {:.2} -> {:.2}, {d:.1} m from the line (point {k} of {}), neighbours {:?}", v - h[i], p.0, p.1, h[i], v, line.len(), nb.iter().map(|x| (x * 10.0).round() / 10.0).collect::<Vec<_>>());
                    }
                    println!("    ^ road ({:.0}, {:.0}) .. ({:.0}, {:.0}), {} samples move over 5 m", line[0].0, line[0].1, line[line.len() - 1].0, line[line.len() - 1].1, big.len());
                }
                let len: f32 = line.windows(2).map(|w| dist(w[0], w[1])).sum();
                // spots for a live Level road test: a quarter and three quarters along, on the crown, with the road's height there
                if len > 60.0 {
                    let mut run = 0.0;
                    let mut spots = Vec::new();
                    for w in line.windows(2) {
                        let next = run + dist(w[0], w[1]);
                        for f in [0.25f32, 0.75] {
                            if run <= f * len && f * len < next {
                                spots.push(w[0]);
                            }
                        }
                        run = next;
                    }
                    if spots.len() == 2 {
                        println!("  SPOTS {:.2} {:.2} {:.2} {:.2} land {:.2} {:.2} (road {:.0} m from ({:.0}, {:.0}))", spots[0].0, spots[0].1, spots[1].0, spots[1].1, crate::terrain::height(&h, spots[0].0, spots[0].1), crate::terrain::height(&h, spots[1].0, spots[1].1), len, line[0].0, line[0].1);
                    }
                }
                if len > 500.0 {
                    // where the lean is left: each row over 5 % after, with the nearest OTHER stretch of this road (a hairpin's
                    // other leg) and the land at the centre
                    let mut along = 0.0;
                    for i in 1..line.len() - 1 {
                        along += dist(line[i - 1], line[i]);
                        let (a, b) = (line[i - 1], line[i + 1]);
                        let d = unit(b.0 - a.0, b.1 - a.1);
                        let n = (d.1, -d.0);
                        let p = line[i];
                        let tilt = |g: &[f32]| (crate::terrain::height(g, p.0 + n.0 * half, p.1 + n.1 * half) - crate::terrain::height(g, p.0 - n.0 * half, p.1 - n.1 * half)).abs() / (2.0 * half);
                        let mut other = f32::MAX;
                        let mut run = 0.0;
                        for j in 1..line.len() {
                            run += dist(line[j - 1], line[j]);
                            if (run - along).abs() > 40.0 {
                                other = other.min(dist(line[j], p));
                            }
                        }
                        if tilt(&after) > 0.05 {
                            println!("    at {along:4.0} m ({:.0}, {:.0}) land {:5.1}: lean {:4.1} % -> {:4.1} %, other leg {:4.1} m away", p.0, p.1, crate::terrain::height(&h, p.0, p.1), tilt(&h) * 100.0, tilt(&after) * 100.0, other);
                        }
                    }
                }
                rows.push((lean(&h), lean(&after), bumps(&h), bumps(&after), ch.len(), moved, len, half, line[0], line[line.len() - 1]));
            }
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("{} placed roads", rows.len());
        for r in &rows {
            println!(
                "lean {:5.1} % -> {:4.1} %   bumps {:5.2} -> {:4.2} m/step   {:5} land samples, most {:5.2} m   {:4.0} m long, half {:4.1}   ({:.0}, {:.0}) .. ({:.0}, {:.0})",
                r.0 * 100.0, r.1 * 100.0, r.2, r.3, r.4, r.5, r.6, r.7, r.8 .0, r.8 .1, r.9 .0, r.9 .1
            );
        }
    }

    /// stripes by hand: on the road surface, only where road is, in their colour's band, dashes half the length
    #[test]
    fn a_hand_stripe_lies_on_the_road_and_only_there() {
        let m = placed_road(&[(20.0, -60.0), (100.0, -60.0)], 14.0);
        let road_y = all(&m).y(60.0, -60.0, f32::NAN).unwrap();
        // a white line 3 m off the crown, running on 30 m past the road's end
        let s = stripe(&m, &[(30.0, -57.0), (130.0, -57.0)], 0.3, false, false);
        assert!(s.laid_m > 60.0 && s.laid_m < 72.0, "laid {}", s.laid_m);
        assert!(s.off_road_m > 25.0, "off road {}", s.off_road_m);
        let paint: Vec<Vtx> = s.pieces.values().flat_map(|p| p.t.iter().flat_map(|t| t.map(|i| p.v[i as usize]))).collect();
        assert!(!paint.is_empty());
        for v in &paint {
            assert!(v.p[0] <= 101.0, "paint past the road's end at x {}", v.p[0]);
            assert!((v.p[1] - (road_y + roadmesh::PAINT_LIFT)).abs() < 0.02, "paint at {} over a road at {road_y}", v.p[1]);
            assert!((v.p[2] + 57.0).abs() <= 0.16, "width");
            assert!(v.uv0[0] < 0.5 && alpha_of(v) == roadmesh::ALPHA_PAINT);
        }
        let tri: [Vtx; 3] = [paint[0], paint[1], paint[2]];
        assert!(roadmesh::white_paint(&tri));
        // every piece faces up (drawn from above, like the shipped paint)
        for p in s.pieces.values() {
            for t in &p.t {
                let (a, b, c) = (p.v[t[0] as usize].p, p.v[t[1] as usize].p, p.v[t[2] as usize].p);
                let up = (b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]);
                assert!(up > 0.0, "a stripe triangle wound the other way");
            }
        }
        // dashed yellow: about half of it, in the yellow band
        let d = stripe(&m, &[(30.0, -60.0), (90.0, -60.0)], 0.3, true, true);
        assert!((d.laid_m - 30.0).abs() < 5.0, "dashed laid {}", d.laid_m);
        assert!(d.pieces.values().flat_map(|p| p.v.iter()).all(|v| v.uv0[0] > 0.5));
        // nowhere near a road: nothing
        assert!(stripe(&m, &[(300.0, 300.0), (340.0, 300.0)], 0.3, false, false).pieces.is_empty());
    }

    /// the player's volcano, 2026-11-18: a T of two roads running nearly the same way at (703.7, -544.9), a shipped road beside it
    /// running across them, its lines 16..136 m away. The slant formula took that distance for the line's offset from its own crown
    /// and cut every line of part 16_14 (313 vertices). Paint of a road that is not one of the junction's keeps the square radius
    #[test]
    fn a_third_roads_lines_beside_a_slanted_t_are_not_wiped() {
        let c = (60.0, -60.0);
        let (d_e, d_o) = (unit(0.13, 0.99), unit(-0.17, -0.99));
        let (hw_e, hw_o) = (6.0, 6.0);
        let out = road(&[(c.0 + 16.0, c.1 + 3.0), (c.0 + 136.0, c.1 + 3.0)], Style::Asphalt, 17.0, &mut flat, &no, &no);
        let paint = out[0].3.clone();
        assert!(!paint.t.is_empty());
        let radius = |t: &[Vtx; 3]| {
            let e = [(0, 1), (1, 2), (2, 0)].iter().map(|&(a, b)| (t[b].p[0] - t[a].p[0], t[b].p[2] - t[a].p[2])).max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))).unwrap();
            let d = unit(e.0, e.1);
            if dot(d, d_e).abs() >= dot(d, d_o).abs() { paint_back(c, Some(d_e), Some(d_o), hw_o, t) } else { paint_back(c, Some(d_o), Some(d_e), hw_e, t) }
        };
        let worst = paint.t.iter().map(|t| radius(&[paint.v[t[0] as usize], paint.v[t[1] as usize], paint.v[t[2] as usize]])).fold(0.0f32, f32::max);
        assert!(worst <= 6.0 + YELLOW_BACK_M + 1e-4, "a line of another road got a {worst:.1} m radius");
        let mut m = paint.clone();
        m.clip_with(c.0, c.1, &radius);
        assert_eq!(m, paint, "the third road's lines all stay (none within 13 m of the junction)");
        // the junction's own road still has its lines cut back the slanted way (unchanged rule)
        let own = road(&[(c.0 - 1.0, c.1 - 40.0), (c.0 + 1.0, c.1 + 40.0)], Style::Asphalt, 12.0, &mut flat, &no, &no)[0].3.clone();
        let mut o = own.clone();
        assert!(o.clip_with(c.0, c.1, &radius) > 0);
    }

    #[test]
    fn clip_disc_cuts_paint_back_to_its_radius_and_keeps_the_rest_byte_for_byte() {
        let out = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Asphalt, 17.0, &mut flat, &no, &no);
        let paint = out[0].3.clone();
        let (cx, cz, rw, ry) = (50.3, 1.1, 12.2, 15.2);
        let mut m = paint.clone();
        let cut = m.clip_disc(cx, cz, rw, ry);
        assert!(cut > 0);
        let d = |v: &Vtx| (v.p[0] - cx).hypot(v.p[2] - cz);
        for t in &m.t {
            let vs = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
            let r = if roadmesh::white_paint(&vs) { rw } else { ry };
            assert!(vs.iter().all(|v| d(v) >= r - 2e-3), "a corner inside the disc");
            // a hard cut, as shipped paint ends: full paint opacity right up to the circle (the road's own ends are 50 m away)
            assert!(vs.iter().filter(|v| d(v) < 30.0).all(|v| alpha_of(v) == roadmesh::ALPHA_PAINT), "a hard cut keeps the paint's opacity");
        }
        assert!(m.t.iter().flatten().all(|&i| (i as usize) < m.v.len()));
        // every triangle clear of the disc is there with the very same bytes, and the clear vertices keep their order
        let clear: Vec<[Vtx; 3]> = paint
            .t
            .iter()
            .map(|t| [paint.v[t[0] as usize], paint.v[t[1] as usize], paint.v[t[2] as usize]])
            .filter(|vs| vs.iter().all(|v| d(v) >= if roadmesh::white_paint(vs) { rw } else { ry }))
            .collect();
        let now: Vec<[Vtx; 3]> = m.t.iter().map(|t| [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]]).collect();
        assert!(clear.iter().all(|c| now.contains(c)));
        assert!(now.len() > clear.len(), "the cut triangles leave pieces outside the disc");
        let kept: Vec<Vtx> = paint.v.iter().filter(|v| m.v.contains(v)).copied().collect();
        assert_eq!(&m.v[..kept.len()], &kept[..]);
        // paint on the far side of the map is not touched at all, footer included
        let mut far = paint.clone();
        far.foot = Some([7; 40]);
        assert_eq!(far.clip_disc(900.0, 900.0, 15.0, 18.0), 0);
        assert_eq!(far.foot, Some([7; 40]));
        assert_eq!(far, Mesh { foot: Some([7; 40]), ..paint.clone() });
        // and the result is a mesh the game reads
        assert_eq!(Mesh::parse(&m.write()).unwrap().t, m.t);
    }

    #[test]
    fn a_field_reads_opacity_width_direction_and_level() {
        let mut m = world(&[P]);
        put(&mut m, &[(10.0, -60.0), (110.0, -60.0)], Style::Asphalt, 17.0);
        let f = all(&m);
        assert!((f.alpha(60.0, -60.0, 10.2) - solid(Style::Asphalt)).abs() < 1e-3);
        assert_eq!(f.alpha(60.0, -40.0, 10.2), 0.0);
        // half way out on the shoulder ramp (2.8 m from alpha 0 to solid)
        assert!((f.alpha(60.0, -60.0 + 8.5 - 1.4, 10.2) - solid(Style::Asphalt) * 0.5).abs() < 0.01);
        let hw = f.half_width(60.0, -60.0, 10.2);
        assert!((hw - 8.5).abs() < 0.05, "{hw}");
        assert!((f.half_width(60.0, -66.5, 10.2) - 8.5).abs() < 0.05, "found from out on the shoulder too");
        let d = f.direction(60.0, -61.0, 10.2).unwrap();
        assert!(d.0.abs() > 0.999, "{d:?}");
        assert_eq!(f.alpha(60.0, -60.0, 30.0), 0.0, "a road 20 m below is another level");
        assert!(f.y(60.0, -60.0, 10.2).is_some_and(|y| (y - 10.2).abs() < 1e-4));
    }

    #[test]
    fn a_road_drawn_on_from_a_placed_end_leaves_no_hole_and_no_double_dirt() {
        for style in [Style::Asphalt, Style::Dirt] {
            let a = solid(style);
            for deg in [20.0f32, 45.0, 90.0] {
                let mut m = world(&[(10.0, -60.0), (110.0, -10.0)]);
                let old = [(10.0, -60.0), P];
                put(&mut m, &old, style, 12.0);
                let t = deg.to_radians();
                let q = (P.0 + 45.0 * t.cos(), P.1 + 45.0 * t.sin());
                let before = m.clone();
                // before the junction pass (two fades at one spot) the joint was a hole
                let mut plain = m.clone();
                put(&mut plain, &[P, q], style, 12.0);
                let hole = all(&plain).alpha(P.0 + 0.01, P.1 + 0.01, f32::NAN);
                assert!(hole < 0.3, "{hole}");
                let (plan, laid) = draw(&mut m, &[P, q], style, 12.0);
                let hw = half_width(12.0);
                if deg <= SPLICE_MAX_DEG {
                    assert!(matches!(plan.start, Meet::Join(_)), "{deg}");
                    assert_eq!(laid.joins, 1);
                } else {
                    assert!(matches!(plan.start, Meet::Corner(_)), "{deg}");
                    assert_eq!(laid.corners, 1);
                }
                let f = all(&m);
                let (lo, hi, n) = scan(&f, P, 10.0, &|p| band(p, old[0], P, hw) || band(p, P, q, hw), &|_| a);
                println!("{style:?} {deg} deg: opacity - own {lo:+.3} .. {hi:+.3} over {n} points");
                assert!(n > 3000);
                assert!(lo >= -0.03, "{style:?} {deg}: a hole {lo}");
                if deg <= SPLICE_MAX_DEG {
                    assert!(hi <= 0.03, "{style:?} {deg}: double alpha {hi}");
                } else {
                    assert!(hi <= if style == Style::Dirt { 0.12 } else { 0.03 }, "{style:?} {deg}: {hi}");
                }
                // undo: every changed mesh goes back to its bytes
                let changed: Vec<Key> = m.iter().filter(|(k, v)| before.get(k) != Some(v)).map(|(k, _)| *k).collect();
                assert!(!changed.is_empty());
                let mut undone = m.clone();
                for k in &changed {
                    undone.insert(*k, before[k].clone());
                }
                assert!(undone.iter().all(|(k, v)| v.write() == before[k].write()));
                for k in &changed {
                    let w = m[k].write();
                    assert_eq!(Mesh::parse(&w).unwrap().write(), w);
                }
            }
        }
    }

    #[test]
    fn a_splice_runs_the_texture_and_the_dashes_on() {
        let mut m = world(&[(10.0, -60.0), (110.0, -10.0)]);
        put(&mut m, &[(10.0, -60.0), P], Style::Asphalt, 17.0);
        let e = ends_at(&m, P, JOIN_SNAP_M).remove(0);
        let phase = end_phase(&m, &e);
        let q = (P.0 + 45.0, P.1 + 16.4);
        draw(&mut m, &[P, q], Style::Asphalt, 17.0);
        let r = &m[&(e.seg.key.0, ROADS)];
        // the old end row is solid now, and the new road's first row sits exactly on it with the same v
        let row: Vec<Vtx> = e.seg.near.iter().map(|&i| r.v[i]).collect();
        assert!(row.iter().all(|v| (v.uv0[0].abs() > 0.99) == (alpha_of(v) == 0)));
        for v in &row {
            let twins = r.v.iter().filter(|w| w.p == v.p && w.uv0 == v.uv0).count();
            assert_eq!(twins, 2, "the new road's first row shares the old end row");
        }
        // the centre dashes: 4 m on, 4 m off, straight through the joint
        let p = &m[&(e.seg.key.0, PAINT)];
        let mut dashes: Vec<(f32, f32)> = Vec::new();
        for t in &p.t {
            let vs = [p.v[t[0] as usize], p.v[t[1] as usize], p.v[t[2] as usize]];
            if roadmesh::white_paint(&vs) {
                continue;
            }
            let along = |v: &Vtx| {
                let d = (v.p[0] - P.0, v.p[2] - P.1);
                if d.0 < 0.0 { d.0 } else { d.0.hypot(d.1) }
            };
            let (a, b) = (vs.iter().map(along).fold(f32::MAX, f32::min), vs.iter().map(along).fold(f32::MIN, f32::max));
            if !dashes.iter().any(|d| (d.0 - a).abs() < 0.3) {
                dashes.push((a, b));
            }
        }
        dashes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let near: Vec<&(f32, f32)> = dashes.iter().filter(|d| d.0.abs() < 14.0).collect();
        assert!(near.len() >= 3, "{dashes:?}");
        for w in near.windows(2) {
            let gap = w[1].0 - w[0].1;
            assert!((3.0..5.0).contains(&gap), "dash gap {gap} in {dashes:?} (phase {phase})");
        }
    }

    #[test]
    fn a_crossing_becomes_two_t_ends_with_the_paint_cut_back() {
        let mut m = world(&[(10.0, -60.0), (110.0, -60.0), (60.0, -115.0), (60.0, -5.0)]);
        put(&mut m, &[(10.0, -60.0), (110.0, -60.0)], Style::Asphalt, 17.0);
        let before = all(&m);
        let (plan, laid) = draw(&mut m, &[(60.0, -115.0), (60.0, -5.0)], Style::Asphalt, 14.0);
        assert_eq!(plan.cuts.len(), 1);
        let c = plan.cuts[0];
        assert!(dist(c.at, P) < 0.2 && (c.hw - 8.5).abs() < 0.1, "{c:?}");
        assert_eq!(laid.crossings, 1);
        assert!(laid.paint_cut >= 1);
        let a = solid(Style::Asphalt);
        let f = all(&m);
        let (lo, hi, n) = scan(&f, P, 14.0, &|p| band(p, (10.0, -60.0), (110.0, -60.0), 8.5) || band(p, (60.0, -115.0), (60.0, -5.0), 7.0), &|p| before.alpha(p.0, p.1, f32::NAN).max(a));
        println!("crossing: opacity - wanted {lo:+.3} .. {hi:+.3} over {n} points");
        assert!(lo >= -0.03 && hi <= 0.03);
        for (k, p) in m.iter().filter(|(k, _)| k.1 == PAINT) {
            for v in &p.v {
                let d = (v.p[0] - c.at.0).hypot(v.p[2] - c.at.1);
                assert!(d >= 7.0 + WHITE_BACK_M - 2e-3, "{k:?} paint {d} m from the crossing");
            }
        }
    }

    /// the live test's lesson (2026-11-20): a road laid by the editor ending on a shipped arm (its last stretch over the arm takes
    /// the complement of the arm's opacity, nearly see-through). Click inside the junction and further along the new road: the
    /// NEW road is cut, at the arm's edge, the arm keeps every byte. A second click beside the road far from its end cuts nothing
    #[test]
    fn cut_road_takes_the_new_road_at_a_real_t_never_the_shipped_arm() {
        let pts = [(210.0, -290.0), (178.0, -290.0)];
        let Some(fac) = load(crate::grid::FACTORY_DATA, &parts_near_line(&pts, LOAD_MARGIN_M)) else { return };
        let mut m = fac.clone();
        let (plan, _) = draw(&mut m, &pts, Style::Dirt, 12.0);
        assert!(matches!(plan.end, Meet::Tee { .. }));
        let laid = m.clone();
        // the editor ends a T road over the arm's shoulder (its end row at x 184 here): click on it there, inside the junction
        let y = all(&m).y(185.0, -290.0, f32::NAN).unwrap();
        let done = cut_road(&mut m, (185.0, y, -290.0), (200.0, y, -290.0)).expect("cut");
        assert!(done.snapped <= 1 && done.tris > 0, "{done:?}");
        for (k, old) in laid.iter().filter(|(k, _)| k.1 == ROADS) {
            assert!(shipped_kept(old, &m[k]), "a shipped road was touched in {k:?}");
        }
        let new_road: Vec<Vtx> = m.iter().filter(|(k, _)| k.1 == ROADS).flat_map(|(_, mm)| mm.t.iter().flat_map(|t| t.map(|i| mm.v[i as usize]))).filter(|v| placed_look(v.uv1)).collect();
        assert!(new_road.iter().all(|v| v.p[0] < 189.0 || v.p[0] > 199.9), "the new road between the arm's edge and the second click must be gone");
        assert!(new_road.iter().any(|v| v.p[0] > 205.0), "the new road beyond the second click stays");
        // a second click beside the road, far from its end: refused, nothing changed
        let mut m2 = laid.clone();
        let r = cut_road(&mut m2, (200.0, y, -290.0), (240.0, y, -250.0));
        assert!(r.is_err() && m2 == laid, "{r:?}");
    }

    #[test]
    fn a_t_on_a_shipped_arm_keeps_one_opacity_and_cuts_the_shipped_paint_back() {
        // part 11_12: the arm of the 4-way at (178.1, -326.2) running north along x = 178
        let pts = [(210.0, -290.0), (178.0, -290.0)];
        let Some(fac) = load(crate::grid::FACTORY_DATA, &parts_near_line(&pts, LOAD_MARGIN_M)) else { return };
        for (style, width) in [(Style::Asphalt, 17.0), (Style::Dirt, 12.0)] {
            let mut m = fac.clone();
            let before = all(&m);
            let hw_o = before.half_width(178.0, -290.0, f32::NAN);
            let (plan, laid) = draw(&mut m, &pts, style, width);
            assert!(matches!(plan.end, Meet::Tee { .. }), "{:?}", plan.end);
            assert_eq!((laid.tees, laid.joins, laid.crossings), (1, 0, 0));
            assert!(laid.paint_cut >= 1);
            // the shipped Roads meshes keep every byte: the new road is only appended
            for (k, old) in fac.iter().filter(|(k, _)| k.1 == ROADS) {
                let now = &m[k];
                assert_eq!(&now.v[..old.v.len()], &old.v[..], "{k:?}");
                assert_eq!(&now.t[..old.t.len()], &old.t[..], "{k:?}");
            }
            let a = solid(style);
            let hw = half_width(width);
            let f = all(&m);
            let inside = |p: (f32, f32)| band(p, pts[0], pts[1], hw) || band(p, (178.0, -310.0), (178.0, -270.0), hw_o);
            let (lo, hi, n) = scan(&f, pts[1], 15.0, &inside, &|p| before.alpha(p.0, p.1, f32::NAN).max(a));
            println!("{style:?} T on the shipped arm (its half width {hw_o:.2}): opacity - wanted {lo:+.3} .. {hi:+.3} over {n} points");
            assert!(n > 5000);
            assert!(lo >= -0.03, "{style:?}: {lo}");
            assert!(hi <= 0.03, "{style:?}: {hi}");
            if style == Style::Asphalt {
                // the spec's own words: inside the shoulders nothing above A + 0.03 or below A - 0.03
                let (lo, hi, _) = scan(&f, pts[1], 15.0, &inside, &|_| a);
                assert!(lo >= -0.03 && hi <= 0.03, "{lo} {hi}");
            }
            // white paint keeps its distance from the junction (the new road's past the arm, the arm's past the new road)
            let near = hw.min(hw_o) + WHITE_BACK_M - 2e-3;
            for (k, p) in m.iter().filter(|(k, _)| k.1 == PAINT) {
                for v in &p.v {
                    let d = (v.p[0] - pts[1].0).hypot(v.p[2] - pts[1].1);
                    assert!(d >= near, "{k:?} paint {d:.2} m from the T");
                }
            }
        }
    }

    /// the player's list item 3 (2026-11-22): a dirt road ended on another dirt road's outer shoulder (where that road has faded) or
    /// just past its edge left bare ground between them (measured on their world: 0.01 where 0.80 was meant at (-108, 74)). The end
    /// now reaches on into the other road's solid band and becomes a T: one opacity all over, as a laid road and as an old road that
    /// Fix junctions repairs (twice = once)
    #[test]
    fn a_dirt_road_ending_on_another_ones_shoulder_leaves_no_gap() {
        let (a0, a1) = ((10.0, -60.0), (110.0, -60.0));
        let w = 12.0;
        let hw = half_width(w);
        let d = solid(Style::Dirt);
        for (label, end_z) in [("on the outer shoulder", -60.0 + hw - 0.5), ("just past the edge", -60.0 + hw + 0.8)] {
            for old in [false, true] {
                let mut m = world(&[a0, a1, (60.0, 0.0)]);
                put(&mut m, &[a0, a1], Style::Dirt, w);
                let b = [(60.0, -10.0), (60.0, end_z)];
                if old {
                    put(&mut m, &b, Style::Dirt, w);
                    let fixed = fix(&mut m, (60.0, -60.0), 60.0);
                    assert!(fixed.tees >= 1, "{label}: Fix junctions made no T: {fixed:?}");
                    let again = m.clone();
                    fix(&mut m, (60.0, -60.0), 60.0);
                    assert!(m == again, "{label}: a second Fix junctions changed the roads again");
                } else {
                    let (plan, laid) = draw(&mut m, &b, Style::Dirt, w);
                    assert!(matches!(plan.end, Meet::Tee { .. }) && laid.tees == 1, "{label}: {:?}", plan.end);
                }
                let f = all(&m);
                let inside = |p: (f32, f32)| band(p, a0, a1, hw) || band(p, (60.0, -10.0), (60.0, -60.0), hw);
                let (lo, hi, n) = scan(&f, (60.0, -60.0 + hw), 14.0, &inside, &|_| d);
                println!("dirt end {label} ({}): opacity - wanted {lo:+.3} .. {hi:+.3} over {n} points", if old { "old road + Fix junctions" } else { "new road" });
                assert!(n > 3000);
                assert!(lo >= -0.05 && hi <= 0.05, "{label}, old {old}: {lo:+.3} .. {hi:+.3}");
            }
        }
    }

    #[test]
    fn fix_junctions_repairs_old_joints_corners_and_t_ends_once() {
        let mut m = world(&[(10.0, -60.0), (200.0, -10.0)]);
        let b_end = (100.0, -60.0 + 40.0 * 20f32.to_radians().tan());
        let on_b = (80.0, -60.0 + 20.0 * 20f32.to_radians().tan());
        put(&mut m, &[(10.0, -60.0), P], Style::Asphalt, 14.0); // A, then B going on at 20 deg
        put(&mut m, &[P, b_end], Style::Asphalt, 14.0);
        put(&mut m, &[(80.0, -15.0), on_b], Style::Asphalt, 14.0); // C ends on B's crown
        put(&mut m, &[(130.0, -60.0), (180.0, -60.0)], Style::Asphalt, 14.0); // D1, D2 at 90 deg
        put(&mut m, &[(180.0, -60.0), (180.0, -15.0)], Style::Asphalt, 14.0);
        let a = solid(Style::Asphalt);
        let hw = half_width(14.0);
        let before = m.clone();
        let fixed = fix(&mut m, (100.0, -50.0), FIX_REACH_M);
        println!("{fixed:?}");
        assert_eq!((fixed.joins, fixed.corners, fixed.tees, fixed.refused), (1, 1, 1, 0));
        assert!(fixed.paint_cut >= 1);
        let f = all(&m);
        let (lo, hi, n) = scan(&f, P, 10.0, &|p| band(p, (10.0, -60.0), P, hw) || band(p, P, b_end, hw), &|_| a);
        println!("splice: {lo:+.3} .. {hi:+.3} ({n})");
        assert!(lo >= -0.03 && hi <= 0.03);
        let (lo, hi, n) = scan(&f, (180.0, -60.0), 10.0, &|p| band(p, (130.0, -60.0), (180.0, -60.0), hw) || band(p, (180.0, -60.0), (180.0, -15.0), hw), &|_| a);
        println!("corner: {lo:+.3} .. {hi:+.3} ({n})");
        assert!(lo >= -0.03 && hi <= 0.03);
        let (lo, hi, n) = scan(&f, on_b, 10.0, &|p| band(p, (80.0, -15.0), on_b, hw) || band(p, P, b_end, hw), &|_| a);
        println!("T: {lo:+.3} .. {hi:+.3} ({n})");
        assert!(lo >= -0.03 && hi <= 0.03);
        for p in m.iter().filter(|(k, _)| k.1 == PAINT).flat_map(|(_, p)| &p.v) {
            assert!(dist(xz(p.p), on_b) >= hw + WHITE_BACK_M - 2e-3);
        }
        // the plain old version had a hole at the joint
        assert!(all(&before).alpha(P.0 + 0.01, P.1 + 0.01, f32::NAN) < 0.3);
        // a second press finds nothing more to do
        let again = m.clone();
        let second = fix(&mut m, (100.0, -50.0), FIX_REACH_M);
        println!("{second:?}");
        assert!(!second.anything(), "{second:?}");
        assert_eq!(m, again);
    }

    #[test]
    fn at_a_slant_both_roads_lines_still_stop_past_the_other_roads_edge() {
        for deg in [90.0f32, 60.0, 40.0] {
            let mut m = world(&[(10.0, -60.0), (110.0, -10.0)]);
            put(&mut m, &[(0.0, -60.0), (120.0, -60.0)], Style::Asphalt, 17.0);
            let t = deg.to_radians();
            let away = (t.cos(), t.sin());
            let q = (P.0 + 45.0 * away.0, P.1 + 45.0 * away.1);
            let (plan, laid) = draw(&mut m, &[q, P], Style::Asphalt, 14.0);
            assert!(matches!(plan.end, Meet::Tee { .. }) && laid.tees == 1, "{deg}");
            let (hw_o, hw_n) = (8.5, 7.0);
            let mut seen = 0;
            for p in m.iter().filter(|(k, _)| k.1 == PAINT).map(|(_, p)| p) {
                for v in &p.v {
                    let r = (v.p[0] - P.0, v.p[2] - P.1);
                    // no line inside both roads (crossing stripes), counting a metre past each road's edge
                    let in_old = (v.p[2] + 60.0).abs() < hw_o + 1.0;
                    let in_new = dot(r, away) > -hw_o && dot(r, perp(away)).abs() < hw_n + 1.0;
                    assert!(!(in_old && in_new), "{deg} deg: paint at ({:.2}, {:.2}) lies on both roads", v.p[0], v.p[2]);
                    // and nothing nearer the centre than the square-on cut
                    assert!(r.0.hypot(r.1) >= hw_n + WHITE_BACK_M - 0.05, "{deg} deg: paint {:.2} m from the centre", r.0.hypot(r.1));
                    seen += 1;
                }
            }
            assert!(seen > 100);
        }
    }

    #[test]
    fn a_road_meeting_nothing_comes_out_byte_for_byte_as_add_road_laid_it_before() {
        let strokes: [&[(f32, f32)]; 3] = [&[(10.0, -60.0), (110.0, -60.0)], &[(10.0, -100.0), (60.0, -70.0), (100.0, -110.0), (150.0, -60.0)], &[(-30.0, -30.0), (130.0, 25.0)]];
        for style in [Style::Asphalt, Style::Dirt, Style::Match(0, 255), Style::Fade(255, Some(0), None), Style::Fade(0, None, Some(255))] {
            for pts in strokes {
                let (mut a, mut b) = (world(pts), world(pts));
                put(&mut a, pts, style, 15.0);
                let (plan, laid) = draw(&mut b, pts, style, 15.0);
                assert!(!plan.anything() && laid == Laid::default(), "{style:?}");
                assert!(a.iter().all(|(k, m)| b[k].write() == m.write()), "{style:?} {pts:?}");
            }
        }
    }

    #[test]
    fn a_road_drawn_towards_a_placed_end_is_turned_round_and_spliced() {
        let mut m = world(&[(10.0, -60.0), (110.0, -10.0)]);
        put(&mut m, &[(10.0, -60.0), P], Style::Asphalt, 14.0);
        let q = (P.0 + 40.0, P.1 + 14.6);
        let plan = plan(&[q, P], &m, &mut flat);
        assert!(plan.reversed && matches!(plan.start, Meet::Join(_)) && matches!(plan.end, Meet::Free));
        assert!(dist(plan.line[0], P) < 1e-3);
        // the style is turned with it (roadtool::add_road): Match(a, b) drawn q -> P is Match(b, a) drawn P -> q
        assert_eq!(roadmesh::turned(Style::Match(10, 200)), Style::Match(200, 10));
        assert_eq!(roadmesh::turned(Style::Fade(0, Some(255), None)), Style::Fade(0, None, Some(255)));
        let laid = lay(&plan, Style::Asphalt, 14.0, &mut flat, &no, &no, &land, &mut m);
        assert_eq!(laid.joins, 1);
        let f = all(&m);
        let (lo, hi, _) = scan(&f, P, 8.0, &|p| band(p, (10.0, -60.0), P, half_width(14.0)) || band(p, P, q, half_width(14.0)), &|_| solid(Style::Asphalt));
        assert!(lo >= -0.03 && hi <= 0.03, "{lo} {hi}");
        // going on from a dirt road, an asphalt road starts in the dirt look and turns into asphalt
        assert_eq!(roadmesh::starting_from(Style::Asphalt, 0.0), Some(Style::Fade(255, Some(0), None)));
        assert_eq!(roadmesh::starting_from(Style::Asphalt, 255.0), None);
        assert_eq!(roadmesh::starting_from(Style::Match(100, 30), 0.4), Some(Style::Match(0, 30)));
        assert_eq!(roadmesh::starting_from(Style::Fade(0, None, Some(255)), 255.0), Some(Style::Fade(0, Some(255), Some(255))));
    }

    #[test]
    fn the_paint_eraser_cuts_only_the_level_it_is_on() {
        // tool 3's lane paint mode (roadtool::erase_paint_step): clip_with at the brush radius, triangles more than LEVEL_M from the
        // brush's height left alone
        let mut street = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Asphalt, 17.0, &mut flat, &no, &no)[0].3.clone();
        let mut deck = road(&[(0.0, 0.0), (100.0, 0.0)], Style::Asphalt, 17.0, &mut |_, _| 40.0, &no, &no)[0].3.clone();
        let y = 40.3;
        let level = |t: &[Vtx; 3]| if t.iter().any(|v| (v.p[1] - y).abs() <= LEVEL_M) { 8.0 } else { 0.0 };
        assert!(deck.clip_with(50.0, 0.0, &level) > 0);
        assert_eq!(street.clip_with(50.0, 0.0, &level), 0);
        assert!(deck.v.iter().all(|v| (v.p[0] - 50.0).hypot(v.p[2]) >= 8.0 - 2e-3));
    }

    /// edges of the triangles `after` has and `before` had not, with a vertex of those new triangles lying inside them (a T-junction)
    fn t_junctions(before: &Mesh, m: &Mesh) -> usize {
        let old: BTreeSet<Vec<u8>> = before.t.iter().map(|t| tri_bytes(before, t)).collect();
        let placed: Vec<&[u16; 3]> = m.t.iter().filter(|t| !old.contains(&tri_bytes(m, t))).collect();
        let pts: Vec<(f32, f32)> = placed.iter().flat_map(|t| t.iter().map(|&i| xz(m.v[i as usize].p))).collect();
        let mut bad = 0;
        for t in &placed {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (p, q) = (xz(m.v[a as usize].p), xz(m.v[b as usize].p));
                let l = dist(p, q);
                if l < 1e-3 {
                    continue;
                }
                let d = ((q.0 - p.0) / l, (q.1 - p.1) / l);
                bad += pts
                    .iter()
                    .filter(|&&v| {
                        let w = (v.0 - p.0, v.1 - p.1);
                        let s = dot(w, d);
                        s > 0.01 && s < l - 0.01 && dot(w, perp(d)).abs() < 1e-3
                    })
                    .count()
                    .min(1);
            }
        }
        bad
    }

    #[test]
    fn junction_stretches_meet_the_plain_road_vertex_for_vertex() {
        // a T laid by the junction pass, and an old T end rebuilt by Fix junctions
        let mut m = world(&[(10.0, -60.0), (110.0, -10.0)]);
        put(&mut m, &[(10.0, -60.0), (110.0, -60.0)], Style::Asphalt, 17.0);
        draw(&mut m, &[(60.0, -10.0), (60.0, -60.0)], Style::Asphalt, 12.0);
        let m0 = { let mut w = world(&[(10.0, -60.0), (110.0, -10.0)]); put(&mut w, &[(10.0, -60.0), (110.0, -60.0)], Style::Asphalt, 17.0); w };
        let mut f = world(&[(10.0, -60.0), (110.0, -10.0)]);
        put(&mut f, &[(10.0, -60.0), (110.0, -60.0)], Style::Asphalt, 17.0);
        put(&mut f, &[(60.0, -10.0), (60.0, -60.0)], Style::Asphalt, 12.0);
        let f0 = f.clone();
        let fixed = fix(&mut f, P, FIX_REACH_M);
        assert_eq!(fixed.tees, 1);
        for (what, w, w0) in [("laid", &m, &m0), ("fixed", &f, &f0)] {
            let n: usize = w.iter().filter(|(k, _)| k.1 == ROADS).map(|(k, m)| t_junctions(w0.get(k).unwrap_or(&Mesh::default()), m)).sum();
            assert_eq!(n, 0, "{what}: {n} T-junction edges");
        }
        // and the check does find one: a fine row against a plain one
        let r = road(&[(0.0, 0.0), (8.0, 0.0)], Style::Asphalt, 12.0, &mut flat, &no, &no);
        let rows: Vec<Vtx> = r[0].2.v[..5].to_vec();
        let fine = tee_rows(&[rows.clone(), rows.iter().map(|v| Vtx { p: [v.p[0] + 4.0, v.p[1], v.p[2]], ..*v }).collect()], &[251, 251], &[false, false], &Field::new(&BTreeMap::new(), (0.0, 0.0, 1.0, 1.0), &|_, _| false));
        let mut bad = Mesh::default();
        roadmesh::strip_tee(&mut bad, &fine[0], &fine[1]);
        let back: Vec<Vtx> = rows.iter().map(|v| Vtx { p: [v.p[0] - 4.0, v.p[1], v.p[2]], ..*v }).collect();
        let first = bad.v.len();
        bad.v.extend_from_slice(&back);
        bad.v.extend_from_slice(&rows);
        for c in 0..4u16 {
            let (p, q, r, s) = (first as u16 + c, first as u16 + c + 1, first as u16 + 5 + c, first as u16 + 6 + c);
            bad.t.push([p, r, q]);
            bad.t.push([q, r, s]);
        }
        assert!(t_junctions(&Mesh::default(), &bad) > 0);
    }

    /// the player's world (read only): Fix junctions round each of the surveyed junction spots never changes a shipped road
    /// surface, and a second run changes nothing
    #[test]
    fn fix_junctions_on_the_players_world_never_touches_a_shipped_road() {
        for c in SPOTS {
            let Some(mut m) = load(EDITOR, &parts_in((c.0 - 330.0, c.1 - 330.0, c.0 + 330.0, c.1 + 330.0))) else { return };
            let before = m.clone();
            let fixed = fix(&mut m, *c, FIX_REACH_M);
            let changed = m.iter().filter(|(k, v)| before[k] != **v).count();
            println!("Fix junctions round ({:.0}, {:.0}): {fixed:?}, {changed} meshes changed", c.0, c.1);
            for (k, old) in before.iter().filter(|(k, _)| k.1 == ROADS) {
                assert_eq!(shipped_tris(old), shipped_tris(&m[k]), "shipped road triangles changed in {k:?}");
            }
            let again = m.clone();
            let second = fix(&mut m, *c, FIX_REACH_M);
            assert!(!second.anything(), "{second:?}");
            assert_eq!(m, again);
        }
    }

    /// the player's junction spots (inv_junction survey), and the 250 m runs that cover them
    const SPOTS: &[(f32, f32)] = &[(902.3, 812.1), (731.0, -411.0), (204.0, -143.0), (969.0, 356.0), (-67.0, 579.0), (-846.0, -1000.0), (714.0, 1058.0)];

    /// pictures for the lead: the meshes Fix junctions changes round the player's spots, written to the scratchpad (never to a game
    /// folder) for render.py. cargo test --lib junction_pictures -- --ignored
    #[test]
    #[ignore]
    fn junction_pictures() {
        let out = std::path::Path::new(r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\build\junction\after");
        std::fs::create_dir_all(out).unwrap();
        let parts: BTreeSet<usize> = SPOTS.iter().flat_map(|c| parts_in((c.0 - 330.0, c.1 - 330.0, c.0 + 330.0, c.1 + 330.0))).collect();
        let parts: Vec<usize> = parts.into_iter().collect();
        let mut m = load(EDITOR, &parts).expect("the Editor copy");
        let before = m.clone();
        for c in SPOTS {
            println!("({:.0}, {:.0}): {:?}", c.0, c.1, fix(&mut m, *c, FIX_REACH_M));
        }
        let save = |dir: &std::path::Path, m: &BTreeMap<Key, Mesh>, before: &BTreeMap<Key, Mesh>| {
            std::fs::create_dir_all(dir).unwrap();
            for (k, v) in m {
                if before.get(k) != Some(v) {
                    let name = format!("{:02}_{:02}_{}.msh", k.0 % 20, k.0 / 20, if k.1 == ROADS { "Roads" } else { "RoadsSectoring" });
                    std::fs::write(dir.join(name), v.write()).unwrap();
                }
            }
        };
        save(out, &m, &before);
        // new strokes on the factory map, through the junction pass as tool 1 lays them: a T on the 4-way's north arm (asphalt), a
        // dirt T on the same arm, an asphalt road across the arm, and a chain going on from a placed end at 40 degrees
        let new = out.parent().unwrap().join("new");
        let cases: [(&str, Style, f32, Vec<Vec<(f32, f32)>>); 4] = [
            ("tee_asphalt", Style::Asphalt, 17.0, vec![vec![(210.0, -290.0), (178.0, -290.0)]]),
            ("tee_dirt", Style::Dirt, 12.0, vec![vec![(210.0, -290.0), (178.0, -290.0)]]),
            ("cross", Style::Asphalt, 14.0, vec![vec![(140.0, -300.0), (220.0, -284.0)]]),
            ("chain", Style::Asphalt, 14.0, vec![vec![(250.0, -200.0), (290.0, -200.0)], vec![(290.0, -200.0), (290.0 + 40.0 * 40f32.to_radians().cos(), -200.0 + 40.0 * 40f32.to_radians().sin())]]),
        ];
        for (name, style, width, strokes) in cases {
            let mut m = load(crate::grid::FACTORY_DATA, &parts_in((100.0, -400.0, 360.0, -120.0))).expect("factory data");
            let before = m.clone();
            for (k, pts) in strokes.iter().enumerate() {
                if name == "chain" && k == 0 {
                    put(&mut m, pts, style, width); // the old road, laid as before the junction work
                } else {
                    println!("{name}: {:?}", draw(&mut m, pts, style, width).1);
                }
            }
            save(&new.join(name), &m, &before);
        }
    }
}
#[cfg(test)]
mod restore_on_real_world {
    use super::*;

    /// READ ONLY: the whole-map restore on the player's world (the Editor copy's files, in memory): what comes back per part, and
    /// is every restored line on its shipped road (the factory's gap over it) and off the player's roads?
    #[test]
    #[ignore]
    fn restore_the_whole_map_of_the_players_world() {
        let ed = std::env::var("AUDIT_DATA").unwrap_or(r"D:\Projects Overflow\City Racing Editor\Data".into());
        let load = |d: &str| -> Option<(Vec<u8>, Vec<u8>)> { Some((std::fs::read(format!(r"{d}\World.hdr")).ok()?, std::fs::read(format!(r"{d}\World.pak")).ok()?)) };
        let (Some(p), Some(f)) = (load(&ed), load(crate::grid::FACTORY_DATA)) else { return };
        let mesh = |d: &(Vec<u8>, Vec<u8>), part: usize, file: &str| crate::pak::find(&d.0, &format!("Data/Landscape/{:02}_{:02}/{file}", part % 20, part / 20)).and_then(|(s, o)| Mesh::parse(&d.1[o as usize..(o + s) as usize]));
        let alt = |d: &(Vec<u8>, Vec<u8>)| -> Vec<f32> { let (s, o) = crate::pak::find(&d.0, "Data/Landscape/AltitudeMap.dat").unwrap(); d.1[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() };
        let (hn, hf) = (alt(&p), alt(&f));
        let mut now: BTreeMap<Key, Mesh> = BTreeMap::new();
        let mut fac: BTreeMap<Key, Mesh> = BTreeMap::new();
        for part in 0..400 {
            for (layer, file) in [(ROADS, "Roads.msh"), (PAINT, "RoadsSectoring.msh")] {
                now.insert((part, layer), mesh(&p, part, file).unwrap_or_default());
                if let Some(m) = mesh(&f, part, file) {
                    fac.insert((part, layer), m);
                }
            }
        }
        let before = now.clone();
        let t = std::time::Instant::now();
        let ln = |x: f32, z: f32| roadmesh::land_at(&hn, x, z);
        let lf = |x: f32, z: f32| roadmesh::land_at(&hf, x, z);
        let r = restore_paint(&mut now, &fac, &|_, _| true, &ln, &lf);
        println!("whole map: {} ({:?}) in {:.2} s", r.summary(), r, t.elapsed().as_secs_f64());
        for part in 0..400 {
            let k = (part, PAINT);
            let (b, a) = (before[&k].v.len(), now[&k].v.len());
            if a != b {
                println!("  {:02}_{:02}: paint verts {b} -> {a} (factory {})", part % 20, part / 20, fac.get(&k).map_or(0, |m| m.v.len()));
            }
        }
        // every restored triangle: off the player's roads, on its shipped road at the factory's gap
        let area = (-1200.0, -1200.0, 1200.0, 1200.0);
        let placed = Field::new(&now, area, &|key, k| !now[&key].t[k].iter().all(|&i| placed_look(now[&key].v[i as usize].uv1)));
        let shipped = Field::new(&now, area, &|key, k| now[&key].t[k].iter().all(|&i| placed_look(now[&key].v[i as usize].uv1)));
        let (mut n, mut on_placed, mut gaps) = (0, 0, Vec::new());
        for part in 0..400 {
            let k = (part, PAINT);
            let old = keys_set(&before[&k]);
            let m = &now[&k];
            for t in &m.t {
                let vs = [m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]];
                if old.contains(&tri_key(&vs)) {
                    continue;
                }
                n += 1;
                for v in &vs {
                    if placed.alpha(v.p[0], v.p[2], v.p[1]) > 0.1 {
                        on_placed += 1;
                    }
                    if let Some(y) = shipped.y(v.p[0], v.p[2], v.p[1]) {
                        gaps.push(v.p[1] - y);
                    }
                }
            }
        }
        gaps.sort_by(|a, b| a.total_cmp(b));
        let q = |x: f32| gaps.get(((gaps.len().max(1) - 1) as f32 * x) as usize).copied().unwrap_or(f32::NAN);
        println!("restored or cut-again triangles {n}: corners on the player's roads {on_placed}; corner over the shipped road under it p1 {:+.3} p50 {:+.3} p99 {:+.3} (factory paint p50 -0.046)", q(0.01), q(0.5), q(0.99));
    }

    fn keys_set(m: &Mesh) -> BTreeSet<[(i32, i32); 3]> {
        m.t.iter().map(|t| tri_key(&[m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]])).collect()
    }
}

#[cfg(test)]
mod paintloss_replay {
    use super::*;

    /// READ ONLY replay (2026-11-19): the volcano parts' paint went between two saves of 2026-11-18 (22:18 has it, 23:25 not),
    /// mostly over SHIPPED road that is still there. Does Fix junctions (F) on today's roads take it? Today's Roads + the 22:18
    /// paint, fix() at a few aims, paint vertices per part before / after.
    #[test]
    #[ignore]
    fn does_fix_junctions_take_the_volcano_paint() {
        let ed = r"D:\Projects Overflow\City Racing Editor";
        let Ok(pak) = std::fs::read(format!(r"{ed}\Data\World.pak")) else { return };
        let now = std::fs::read(format!(r"{ed}\Data\World.hdr")).unwrap();
        let Ok(old) = std::fs::read(format!(r"{ed}\Edits\world-index-4.hdr")) else { return };
        let get = |hdr: &[u8], xx: usize, zz: usize, f: &str| crate::pak::find(hdr, &format!("Data/Landscape/{xx:02}_{zz:02}/{f}")).and_then(|(s, o)| pak.get(o as usize..(o + s) as usize).and_then(Mesh::parse));
        let mut base: BTreeMap<Key, Mesh> = BTreeMap::new();
        for zz in 9..19 {
            for xx in 10..20 {
                let part = zz * 20 + xx;
                base.insert((part, ROADS), get(&now, xx, zz, "Roads.msh").unwrap_or_default());
                base.insert((part, PAINT), get(&old, xx, zz, "RoadsSectoring.msh").unwrap_or_default());
            }
        }
        let count = |m: &BTreeMap<Key, Mesh>, xx: usize, zz: usize| m.get(&(zz * 20 + xx, PAINT)).map_or(0, |p| p.v.len());
        let watch = [(16usize, 14usize), (14, 15), (14, 13), (14, 14), (13, 14), (13, 15), (16, 15)];
        let show = |m: &BTreeMap<Key, Mesh>| watch.iter().map(|&(x, z)| format!("{x:02}_{z:02} {:3}", count(m, x, z))).collect::<Vec<_>>().join(" | ");
        println!("22:18 paint on today's roads: {}", show(&base));
        for aim in [(600.0f32, -530.0f32), (780.0, -560.0), (480.0, -600.0), (540.0, -420.0), (420.0, -500.0)] {
            let mut m = base.clone();
            PAINT_AT_LOG.with(|l| l.borrow_mut().clear());
            let f = fix(&mut m, aim, FIX_REACH_M);
            println!("F at ({:.0}, {:.0}): {} -> {}", aim.0, aim.1, f.summary(), show(&m));
            PAINT_AT_LOG.with(|l| {
                for (at, de, hwe, d_o, hwo) in l.borrow().iter() {
                    println!("    cut at ({:.1}, {:.1}): placed end way ({:.2}, {:.2}) hw {hwe:.2}; other road way {:?} hw {hwo:.2}", at.0, at.1, de.0, de.1, d_o.map(|d| (format!("{:.2}", d.0), format!("{:.2}", d.1))));
                }
            });
        }
    }
}
