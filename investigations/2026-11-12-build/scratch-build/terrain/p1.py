PAIRS = [
("""        self.seat_each(land, clear, &|_| min, keep)
    }""", """        self.seat_each(land, clear, &|_| min, keep, &|_| false)
    }"""),
("""    /// seat with a tolerance of its own for each triangle: deficits up to `min(k)` are left
    pub fn seat_each(&mut self, land: &dyn Fn(f32, f32) -> f32, clear: f32, min: &dyn Fn(usize) -> f32, keep: &dyn Fn(usize) -> bool) -> usize {""",
"""    /// seat with a tolerance of its own for each triangle: deficits up to `min(k)` are left. Vertices `lock` names never move (a
    /// corner on a bridge deck): the rest of their triangle is lifted alone.
    pub fn seat_each(&mut self, land: &dyn Fn(f32, f32) -> f32, clear: f32, min: &dyn Fn(usize) -> f32, keep: &dyn Fn(usize) -> bool, lock: &dyn Fn(usize) -> bool) -> usize {"""),
("""            for (k, d) in need.iter().enumerate() {
                if *d > 0.0 {""", """            for (k, d) in need.iter().enumerate() {
                if *d > 0.0 && !lock(k) {"""),
("""    m.seat_tris(&land, SEAT_CLEAR, 0.0, &|k| touched[k] && placed[k]);
    // a shipped""", """    let lock: Vec<bool> = m.v.iter().map(|v| (c.fixed)(v.p[0], v.p[2])).collect();
    m.seat_each(&land, SEAT_CLEAR, &|_| 0.0, &|k| touched[k] && placed[k], &|i| lock[i]);
    // a shipped"""),
]
