PAIRS = [
("""    /// the newest of these triangles under a point seen from above, and the surface's height there (as y_at)
    fn tri_at(&self, list: &[usize], x: f32, z: f32) -> Option<(usize, f32)> {
        let mut out = None;
        for &k in list {
            if let Some(y) = self.y_on(k, x, z) {
                out = Some((k, y));
            }
        }
        out
    }
""", """    /// the newest of these triangles under a point seen from above, and the surface's height there (as y_at)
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
"""),
("""/// One part's lane paint after its Roads followed the land""", """const BUCKET_M: f32 = 8.0;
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

/// One part's lane paint after its Roads followed the land"""),
("""    let mut m = base.clone();
    let list = before.tris_in(c.area);
    let lift = LIFT + PAINT_LIFT;""", """    let mut m = base.clone();
    let grid = before.buckets(c.area);
    let lift = LIFT + PAINT_LIFT;"""),
("""        match before.tri_at(&list, x, z) {""", """        match before.tri_at(grid.at(x, z), x, z) {"""),
]
