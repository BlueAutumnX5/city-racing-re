"""New bridges land level with the ground they meet: each end at the highest ground across the deck's width, at the end and up to
4 m past it, + 0.2 m (the lift placed roads have). Shipped bridges are untouched (only placement changes)."""
import io
p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\bridgetool.rs"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b, n=1):
    global t
    assert t.count(a) == n, (a[:70], t.count(a))
    t = t.replace(a, b)


rep("const EDGE_M: f32 = 3.0; // a road may run this far onto a deck end, or a gap would show\n",
    "const EDGE_M: f32 = 3.0; // a road may run this far onto a deck end, or a gap would show\n"
    "/// a new bridge's ends sit this far over the highest ground they meet: a placed road's own lift (roadmesh LIFT), so a car\n"
    "/// rolls off the deck onto the land or the road instead of hitting the bank with its bumper (player 2026-11-12)\n"
    "const END_LIFT: f32 = 0.2;\n"
    "/// and the ground is read this far past each end, over the deck's whole width\n"
    "const END_REACH_M: f32 = 4.0;\n")
rep("        let (ya, yb) = (surface(a.0, a.1), surface(b.0, b.1));\n", "        let (ya, yb) = self.bridge_ends(a, b);\n", 2)
rep("        let (pa, pb) = ([a.0, surface(a.0, a.1), a.1], [b.0, surface(b.0, b.1), b.1]);\n",
    "        let (ya, yb) = self.bridge_ends(a, b);\n        let (pa, pb) = ([a.0, ya, a.1], [b.0, yb, b.1]);\n")
rep("    /// the sag a bridge keeps between two banks\n",
    "    /// the heights of a new bridge's two ends: the highest ground (or water) across the deck's width at each end and up to\n"
    "    /// END_REACH_M past it, + END_LIFT. Before, the end took the ground at the clicked point only, so a bank rising beside it or\n"
    "    /// just past it stood over the deck and a car leaving the bridge struck it\n"
    "    pub fn bridge_ends(&mut self, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {\n"
    "        let rough = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2) + (surface(b.0, b.1) - surface(a.0, a.1)).powi(2)).sqrt();\n"
    "        let half = if rough >= SPAN_MIN { self.fit(rough).map_or(5.0, |f| f.1.half) } else { 5.0 };\n"
    "        let l = (b.0 - a.0).hypot(b.1 - a.1).max(0.01);\n"
    "        let (dx, dz) = ((b.0 - a.0) / l, (b.1 - a.1) / l);\n"
    "        let end = |p: (f32, f32), out: (f32, f32)| {\n"
    "            let mut y = f32::MIN;\n"
    "            let steps = (half.ceil() as i32).max(1);\n"
    "            for k in 0..=END_REACH_M as i32 {\n"
    "                for s in -steps..=steps {\n"
    "                    let side = s as f32 / steps as f32 * half;\n"
    "                    let (x, z) = (p.0 + out.0 * k as f32 - out.1 * side, p.1 + out.1 * k as f32 + out.0 * side);\n"
    "                    y = y.max(surface(x, z));\n"
    "                }\n"
    "            }\n"
    "            y + END_LIFT\n"
    "        };\n"
    "        (end(a, (-dx, -dz)), end(b, (dx, dz)))\n"
    "    }\n\n"
    "    /// the sag a bridge keeps between two banks\n")
if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("bridge ends done")
