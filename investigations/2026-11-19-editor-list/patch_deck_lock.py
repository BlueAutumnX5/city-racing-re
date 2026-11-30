r"""patch_deck_lock.py (2026-11-20): LandChange.fixed takes the point's height too (x, y, z): only road points ON a deck stay put
(the player's fence bridges are buried / rolled; with tool 8's B off the land moves under them and the roads beside must follow).
Exact replacements, each must match the expected number of times."""
root = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"


def edit(name, pairs):
    p = root + "\\" + name
    s = open(p, encoding="utf-8").read()
    for a, b, n in pairs:
        assert s.count(a) == n, (name, s.count(a), a[:90])
        s = s.replace(a, b)
    open(p, "w", encoding="utf-8").write(s)


edit("roadmesh.rs", [
    ("    /// a bridge deck: nothing there moves\n    pub fixed: &'a dyn Fn(f32, f32) -> bool,",
     "    /// a bridge deck: a road point lying on one (x, y, z) does not move\n    pub fixed: &'a dyn Fn(f32, f32, f32) -> bool,", 1),
    ("        self.inside(p[0], p[2]) && !(self.fixed)(p[0], p[2])", "        self.inside(p[0], p[2]) && !(self.fixed)(p[0], p[1], p[2])", 1),
    ("    let lock: Vec<bool> = m.v.iter().map(|v| (c.fixed)(v.p[0], v.p[2])).collect();",
     "    let lock: Vec<bool> = m.v.iter().map(|v| (c.fixed)(v.p[0], v.p[1], v.p[2])).collect();", 2),
    ("    fn none(_: f32, _: f32) -> bool {\n        false\n    }\n\n    const ALL:", "    fn none(_: f32, _: f32, _: f32) -> bool {\n        false\n    }\n\n    const ALL:", 1),
    ("    fn change<'a>(old: &'a [f32], new: &'a [f32], water: f32, fixed: &'a dyn Fn(f32, f32) -> bool) -> LandChange<'a> {",
     "    fn change<'a>(old: &'a [f32], new: &'a [f32], water: f32, fixed: &'a dyn Fn(f32, f32, f32) -> bool) -> LandChange<'a> {", 1),
    ("        let none = |_: f32, _: f32| false;", "        let none = |_: f32, _: f32, _: f32| false;", 2),
])
edit("terraintool.rs", [
    ("        let fixed = |x: f32, z: f32| bridgetool::on_deck(x, z);", "        let fixed = |x: f32, y: f32, z: f32| bridgetool::on_deck_at(x, y, z);", 1),
])
edit("bridgetool.rs", [
    ("pub fn on_deck(x: f32, z: f32) -> bool {\n    floors().iter().any(|f| f.over(x, z, EDGE_M).is_some())\n}",
     "pub fn on_deck(x: f32, z: f32) -> bool {\n    floors().iter().any(|f| f.over(x, z, EDGE_M).is_some())\n}\n\n"
     "/// a road point lying ON a deck (within DECK_LOCK_M of its surface), not one beside or under it (2026-11-20: the player's fence\n"
     "/// bridges are buried and rolled; the roads along them must follow the land)\n"
     "pub fn on_deck_at(x: f32, y: f32, z: f32) -> bool {\n    floors().iter().any(|f| f.over(x, z, EDGE_M).is_some_and(|d| (y - d).abs() <= DECK_LOCK_M))\n}\n\n"
     "/// how near a deck's surface a road point must be to stay with the deck\npub const DECK_LOCK_M: f32 = 1.0;", 1),
])
print("ok")
