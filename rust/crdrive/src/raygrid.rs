//! Faster raycast (racemod `fastrays`, player 2026-11-15: the main core is ~94% busy; "faster raycast" chosen).
//!
//! The game's only ray entry, castRay 0x00538400 (wheels and our AI rays), calls Bullet 2.6x
//! btCollisionWorld::rayTest 0x0051e8f0, which loops over EVERY collision object (785..1144 seen live) per ray:
//! filter group, getAabb, ray-vs-box, and only then the exact rayTestSingle. That loop alone was 24.9% of the main
//! thread (exclusive; cpuprofile_20261114_222949). The result is ClosestRayResultCallback: the nearest hit wins, an
//! exact tie goes to the first object in list order.
//!
//! So: the boxes of QUIET objects (static, or asleep - they cannot move until a physics step wakes them) live in this
//! 2-D grid (x, z; Bullet's y is up); a ray collects the quiet objects in the cells its path crosses, plus every LIVE
//! object, in LIST ORDER, and the ORIGINAL rayTest runs on just those (lib.rs: a fake world). Same code, same order,
//! fewer objects: the same answer, as long as the list holds every object whose box the ray touches - which is what
//! the tests here prove. Extra objects are harmless (the original still tests each one exactly).
//!
//! Pure: no game memory. lib.rs fills the boxes and calls the original.

/// grid cell size (m)
pub const CELL: f32 = 16.0;
/// hash buckets (a power of two); cells that share a bucket just add candidates
pub const NB: usize = 4096;
/// the most objects handled (the world held up to 1144 live, its array capacity 2048); more -> the original loop
pub const MAX_OBJ: usize = 8192;
/// the most (object, cell) entries; more -> not ok (the original loop)
pub const MAX_ENT: usize = 65536;
/// an object over more cells than this (a 250 m ground body) is tested on every ray instead
pub const BIG_CELLS: i32 = 64;
/// a ray whose path box covers more cells than this is not worth the grid (the original loop)
pub const MAX_RAY_CELLS: i32 = 1024;
/// a cell counts as crossed when the path passes within this of it (m): float edges never drop a cell
pub const EDGE: f32 = 0.05;
/// coordinates beyond this (m) are not a city: the object is always tested / the ray takes the original loop
pub const FAR: f32 = 1.0e6;

/// a quiet object: its index in the world's list and its box (min x, min z, max x, max z)
pub type Quiet = (u16, [f32; 4]);

pub struct Grid {
    /// built and usable
    pub ok: bool,
    /// bucket b holds ent[start[b] .. start[b + 1]]
    start: [u32; NB + 1],
    ent: [u16; MAX_ENT],
    /// objects tested on every ray (too big, or not a finite box), list order
    always: [u16; MAX_OBJ],
    pub n_always: usize,
    /// per object: the last ray that took it (no duplicates from several cells)
    stamp: [u32; MAX_OBJ],
    ray: u32,
}

fn floor_i(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}

fn bucket(cx: i32, cz: i32) -> usize {
    ((cx as u32).wrapping_mul(0x9E37_79B1) ^ (cz as u32).wrapping_mul(0x85EB_CA77)).rotate_left(13) as usize & (NB - 1)
}

/// a finite box well inside the world, as cell ranges (x0, z0, x1, z1)
fn cells_of(b: &[f32; 4]) -> Option<(i32, i32, i32, i32)> {
    for &v in b.iter() {
        if !(v > -FAR && v < FAR) {
            return None; // NaN or absurd
        }
    }
    if b[0] > b[2] || b[1] > b[3] {
        return None;
    }
    Some((floor_i(b[0] / CELL), floor_i(b[1] / CELL), floor_i(b[2] / CELL), floor_i(b[3] / CELL)))
}

/// does the 2-D segment a -> b pass within EDGE of the rectangle lo..hi?
fn seg_hits_rect(a: [f32; 2], b: [f32; 2], lo: [f32; 2], hi: [f32; 2]) -> bool {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for k in 0..2 {
        let (l, h) = (lo[k] - EDGE, hi[k] + EDGE);
        let d = b[k] - a[k];
        if d == 0.0 {
            if a[k] < l || a[k] > h {
                return false;
            }
        } else {
            let (mut u, mut v) = ((l - a[k]) / d, (h - a[k]) / d);
            if u > v {
                core::mem::swap(&mut u, &mut v);
            }
            if u > t0 {
                t0 = u;
            }
            if v < t1 {
                t1 = v;
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

impl Grid {
    pub const EMPTY: Grid = Grid {
        ok: false,
        start: [0; NB + 1],
        ent: [0; MAX_ENT],
        always: [0; MAX_OBJ],
        n_always: 0,
        stamp: [0; MAX_OBJ],
        ray: 0,
    };

    /// (re)build from the quiet objects (any order; indices < MAX_OBJ). Sets ok = false when it does not fit.
    pub fn build(&mut self, quiet: &[Quiet]) {
        self.ok = false;
        self.n_always = 0;
        for s in self.start.iter_mut() {
            *s = 0;
        }
        // pass 1: count per bucket (start[b + 1]), the big / odd ones to `always`
        let mut total: usize = 0;
        for &(i, ref bx) in quiet.iter() {
            if i as usize >= MAX_OBJ {
                return;
            }
            match cells_of(bx) {
                Some((x0, z0, x1, z1)) if (x1 - x0 + 1) * (z1 - z0 + 1) <= BIG_CELLS => {
                    for cx in x0..=x1 {
                        for cz in z0..=z1 {
                            self.start[bucket(cx, cz) + 1] += 1;
                            total += 1;
                        }
                    }
                }
                _ => {
                    self.always[self.n_always] = i;
                    self.n_always += 1;
                }
            }
        }
        if total > MAX_ENT {
            return;
        }
        for b in 0..NB {
            self.start[b + 1] += self.start[b];
        }
        // pass 2: fill (start[b] used as the cursor, then restored)
        for &(i, ref bx) in quiet.iter() {
            if let Some((x0, z0, x1, z1)) = cells_of(bx) {
                if (x1 - x0 + 1) * (z1 - z0 + 1) <= BIG_CELLS {
                    for cx in x0..=x1 {
                        for cz in z0..=z1 {
                            let b = bucket(cx, cz);
                            self.ent[self.start[b] as usize] = i;
                            self.start[b] += 1;
                        }
                    }
                }
            }
        }
        for b in (1..=NB).rev() {
            self.start[b] = self.start[b - 1];
        }
        self.start[0] = 0;
        // the always list in list order
        let n = self.n_always;
        sort(&mut self.always[..n]);
        self.ok = true;
    }

    /// the quiet objects a ray from -> to (x, z) may touch, in list order, into `out`; None: use the original loop
    /// (not built, an odd ray, or `out` too small)
    pub fn query(&mut self, from: [f32; 2], to: [f32; 2], out: &mut [u16]) -> Option<usize> {
        if !self.ok {
            return None;
        }
        // a NaN would vanish in the min / max below (every compare with it is false): check the ends first
        for &v in [from[0], from[1], to[0], to[1]].iter() {
            if !(v > -FAR && v < FAR) {
                return None;
            }
        }
        let bx = [
            if from[0] < to[0] { from[0] } else { to[0] },
            if from[1] < to[1] { from[1] } else { to[1] },
            if from[0] > to[0] { from[0] } else { to[0] },
            if from[1] > to[1] { from[1] } else { to[1] },
        ];
        let (x0, z0, x1, z1) = cells_of(&[bx[0] - EDGE, bx[1] - EDGE, bx[2] + EDGE, bx[3] + EDGE])?;
        let span = (x1 - x0 + 1) * (z1 - z0 + 1);
        if span > MAX_RAY_CELLS {
            return None;
        }
        self.ray = self.ray.wrapping_add(1);
        if self.ray == 0 {
            for s in self.stamp.iter_mut() {
                *s = 0;
            }
            self.ray = 1;
        }
        let mut n = 0usize;
        for cx in x0..=x1 {
            for cz in z0..=z1 {
                if span > 4 {
                    let lo = [cx as f32 * CELL, cz as f32 * CELL];
                    if !seg_hits_rect(from, to, lo, [lo[0] + CELL, lo[1] + CELL]) {
                        continue;
                    }
                }
                let b = bucket(cx, cz);
                for k in self.start[b] as usize..self.start[b + 1] as usize {
                    let i = self.ent[k];
                    if self.stamp[i as usize] != self.ray {
                        self.stamp[i as usize] = self.ray;
                        if n >= out.len() {
                            return None;
                        }
                        out[n] = i;
                        n += 1;
                    }
                }
            }
        }
        sort(&mut out[..n]);
        Some(n)
    }

    pub fn always(&self) -> &[u16] {
        &self.always[..self.n_always]
    }
}

/// insertion sort (short lists; no allocation)
pub fn sort(v: &mut [u16]) {
    for i in 1..v.len() {
        let x = v[i];
        let mut j = i;
        while j > 0 && v[j - 1] > x {
            v[j] = v[j - 1];
            j -= 1;
        }
        v[j] = x;
    }
}

/// merge sorted lists a and b (no shared items) into out, list order; None if out is too small
pub fn merge(a: &[u16], b: &[u16], out: &mut [u16]) -> Option<usize> {
    if a.len() + b.len() > out.len() {
        return None;
    }
    let (mut i, mut j, mut k) = (0, 0, 0);
    while i < a.len() || j < b.len() {
        if j >= b.len() || (i < a.len() && a[i] < b[j]) {
            out[k] = a[i];
            i += 1;
        } else {
            out[k] = b[j];
            j += 1;
        }
        k += 1;
    }
    Some(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a tiny deterministic random source
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
        fn range(&mut self, a: f32, b: f32) -> f32 {
            a + (b - a) * self.next()
        }
    }

    fn touches(from: [f32; 2], to: [f32; 2], b: &[f32; 4]) -> bool {
        // exact segment vs box (no EDGE): what the original's ray-vs-box can pass, seen from above
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        for k in 0..2 {
            let (l, h) = (b[k], b[k + 2]);
            let d = to[k] - from[k];
            if d == 0.0 {
                if from[k] < l || from[k] > h {
                    return false;
                }
            } else {
                let (mut u, mut v) = ((l - from[k]) / d, (h - from[k]) / d);
                if u > v {
                    std::mem::swap(&mut u, &mut v);
                }
                t0 = t0.max(u);
                t1 = t1.min(v);
                if t0 > t1 {
                    return false;
                }
            }
        }
        true
    }

    /// THE property: every quiet object whose box a ray's path crosses is in the list (random cities, random rays:
    /// short wheel rays, long AI rays, rays along cell edges and through corners, huge ground boxes)
    #[test]
    fn every_touched_object_is_a_candidate() {
        let mut g = Box::new(Grid::EMPTY);
        let mut rng = Rng(0x1234_5678_9abc_def1);
        let (mut rays, mut cands, mut touched, mut worst) = (0usize, 0usize, 0usize, 0usize);
        for city in 0..40 {
            let n = 300 + city * 40;
            let mut q: Vec<Quiet> = Vec::new();
            for i in 0..n {
                let (cx, cz) = (rng.range(-500.0, 900.0), rng.range(-1200.0, 50.0));
                let big = rng.next() < 0.01;
                let (hx, hz) = if big { (125.0, 125.0) } else { (rng.range(0.1, 12.0), rng.range(0.1, 12.0)) };
                // some boxes exactly on cell edges
                let (cx, cz) = if rng.next() < 0.2 { ((cx / CELL).round() * CELL, (cz / CELL).round() * CELL) } else { (cx, cz) };
                q.push((i as u16, [cx - hx, cz - hz, cx + hx, cz + hz]));
            }
            g.build(&q);
            assert!(g.ok);
            let mut out = vec![0u16; MAX_OBJ];
            for r in 0..400 {
                let a = [rng.range(-520.0, 920.0), rng.range(-1220.0, 70.0)];
                let b = match r % 4 {
                    0 => [a[0] + rng.range(-0.3, 0.3), a[1] + rng.range(-0.3, 0.3)], // wheel ray
                    1 => [a[0] + rng.range(-110.0, 110.0), a[1] + rng.range(-110.0, 110.0)], // AI ray
                    2 => [a[0], a[1] + rng.range(-110.0, 110.0)], // along an axis
                    _ => {
                        // corner to corner through cell corners
                        let s = (a[0] / CELL).round() * CELL;
                        let t = (a[1] / CELL).round() * CELL;
                        let k = rng.range(1.0, 6.0).round() * CELL;
                        [s + k, t + k]
                    }
                };
                let a = if r % 4 == 3 { [(a[0] / CELL).round() * CELL, (a[1] / CELL).round() * CELL] } else { a };
                let k = g.query(a, b, &mut out).expect("a city ray takes the grid");
                let list = &out[..k];
                for w in list.windows(2) {
                    assert!(w[0] < w[1], "not in list order / duplicate");
                }
                let mut all: Vec<u16> = list.to_vec();
                all.extend_from_slice(g.always());
                for &(i, ref bx) in q.iter() {
                    if touches(a, b, bx) {
                        touched += 1;
                        assert!(all.contains(&i), "city {city} ray {r}: object {i} {bx:?} touched by {a:?}->{b:?} but missing");
                    }
                }
                rays += 1;
                cands += all.len();
                worst = worst.max(all.len());
            }
        }
        println!("{rays} rays: {:.1} candidates per ray (worst {worst}), {:.1} touched per ray; the original tests ~{} per ray",
                 cands as f32 / rays as f32, touched as f32 / rays as f32, 300 + 20 * 40);
    }

    #[test]
    fn odd_boxes_and_rays_fall_back_safely() {
        let mut g = Box::new(Grid::EMPTY);
        let q = vec![(0u16, [f32::NAN, 0.0, 1.0, 1.0]), (1, [0.0, 0.0, 1.0, 1.0]), (2, [5.0, 5.0, 2.0, 2.0]),
                     (3, [-2.0e6, 0.0, 1.0, 1.0])];
        g.build(&q);
        assert!(g.ok);
        assert_eq!(g.always(), &[0, 2, 3]); // NaN, inverted, absurd -> tested on every ray
        let mut out = [0u16; 16];
        assert_eq!(g.query([0.5, 0.5], [0.5, 0.6], &mut out), Some(1));
        assert_eq!(g.query([f32::NAN, 0.0], [1.0, 1.0], &mut out), None);
        assert_eq!(g.query([-1.0e5, 0.0], [1.0e5, 0.0], &mut out), None); // too many cells
        let mut tiny = [0u16; 0];
        assert_eq!(g.query([0.5, 0.5], [0.5, 0.6], &mut tiny), None); // no room
        let mut never = Box::new(Grid::EMPTY);
        assert_eq!(never.query([0.0, 0.0], [1.0, 1.0], &mut out), None); // not built
    }

    #[test]
    fn merge_keeps_list_order() {
        let mut out = [0u16; 8];
        let n = merge(&[1, 4, 9], &[0, 2, 3, 10], &mut out).unwrap();
        assert_eq!(&out[..n], &[0, 1, 2, 3, 4, 9, 10]);
        assert_eq!(merge(&[1, 2], &[3], &mut [0u16; 2]), None);
    }
}
