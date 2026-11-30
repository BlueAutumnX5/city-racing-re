"""Bridge package: chained bridges by default (up to 1200 m), one stretched piece up to 840 m on a key. Edits bridge.rs,
bridgetool.rs, game.rs. Every replacement must match exactly once."""
import io
S = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"


def patch(name, reps):
    p = S + "\\" + name
    t = io.open(p, encoding="utf-8", newline="").read()
    crlf = "\r\n" in t
    t = t.replace("\r\n", "\n")
    for a, b in reps:
        assert t.count(a) == 1, (name, a[:70], t.count(a))
        t = t.replace(a, b)
    if crlf:
        t = t.replace("\n", "\r\n")
    io.open(p, "w", encoding="utf-8", newline="").write(t)
    print(name, "ok", len(reps))


patch("bridge.rs", [
    ("pub const SPAN_MAX: f32 = 420.0;\n",
     "/// one stretched piece: the most. Past twice a shipped bridge the texture smears and the game's \"near a bridge\" ball (half the\n"
     "/// length) grows with it, so the tool warns from SPAN_PLAIN on\n"
     "pub const SPAN_MAX: f32 = 840.0;\n"
     "pub const SPAN_PLAIN: f32 = 420.0;\n"
     "/// a chain of pieces: the most, the same as the cursor's reach\n"
     "pub const CHAIN_MAX: f32 = 1200.0;\n"),
    ("/// a change this small is the shipped bridge itself\n",
     "/// A long bridge as a chain: (which shipped length, how many pieces, the stretch of each). Every piece is the same, so one mesh\n"
     "/// serves them all; the count is the one that leaves each piece nearest its shipped length.\n"
     "pub fn chain(lengths: &[f32], span: f32) -> (usize, usize, f32) {\n"
     "    let mut best = (0, 1, f32::MAX);\n"
     "    for (i, &l) in lengths.iter().enumerate() {\n"
     "        let near = (span / l).round().max(1.0) as usize;\n"
     "        for n in [near.saturating_sub(1).max(1), near, near + 1] {\n"
     "            let s = span / (n as f32 * l);\n"
     "            // fewer pieces win a tie: fewer joints\n"
     "            if s.ln().abs() < best.2.ln().abs() - 1e-4 || best.2 == f32::MAX {\n"
     "                best = (i, n, s);\n"
     "            }\n"
     "        }\n"
     "    }\n"
     "    best\n"
     "}\n\n"
     "/// the two ends of piece `i` of `n` on the straight line from bank to bank\n"
     "pub fn piece(a: [f32; 3], b: [f32; 3], i: usize, n: usize) -> ([f32; 3], [f32; 3]) {\n"
     "    let at = |k: usize| {\n"
     "        let t = k as f32 / n as f32;\n"
     "        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]\n"
     "    };\n"
     "    // the outer ends are the clicked points themselves, bit for bit\n"
     "    (if i == 0 { a } else { at(i) }, if i + 1 == n { b } else { at(i + 1) })\n"
     "}\n\n"
     "/// a change this small is the shipped bridge itself\n"),
    ("    #[test]\n    fn a_pose_puts_the_deck_ends_on_the_two_points() {\n",
     "    #[test]\n"
     "    fn a_long_bridge_is_a_chain_of_equal_pieces_near_their_shipped_length() {\n"
     "        let l = [60.0, 74.0, 157.0, 208.5];\n"
     "        // short spans stay one piece, as before\n"
     "        for span in [30.0, 90.0, 120.0, 200.0, 240.0] {\n"
     "            let (i, n, s) = chain(&l, span);\n"
     "            assert_eq!(n, 1, \"{span}\");\n"
     "            assert_eq!(i, nearest(&l, span), \"{span}\");\n"
     "            assert!((s - span / l[i]).abs() < 1e-6);\n"
     "        }\n"
     "        for span in [300.0f32, 420.0, 500.0, 777.0, 1000.0, 1200.0] {\n"
     "            let (i, n, s) = chain(&l, span);\n"
     "            assert!(n >= 2, \"{span}: {n}\");\n"
     "            assert!((n as f32 * l[i] * s - span).abs() < 0.01, \"{span}\");\n"
     "            assert!((0.8..=1.25).contains(&s), \"{span}: pieces stretched {s}\");\n"
     "        }\n"
     "        // one shipped length only: still within a quarter of it from two pieces on\n"
     "        for span in [420.0f32, 640.0, 1200.0] {\n"
     "            let (_, n, s) = chain(&[208.5], span);\n"
     "            assert!(n >= 2 && (0.8..=1.25).contains(&s), \"{span}: {n} x {s}\");\n"
     "        }\n"
     "    }\n\n"
     "    #[test]\n"
     "    fn chain_pieces_join_end_to_end_and_start_and_stop_on_the_banks() {\n"
     "        let (a, b) = ([10.0, 12.0, 20.0], [910.0, 86.0, -480.0]);\n"
     "        let n = 5;\n"
     "        let d = Deck { z0: 0.25, z1: 208.75, half: 6.0, y: vec![0.0, 3.0, 6.0, 3.0, 0.0] };\n"
     "        let mut last = a;\n"
     "        let mut stretch = None;\n"
     "        for i in 0..n {\n"
     "            let (p, q) = piece(a, b, i, n);\n"
     "            assert_eq!(p, last, \"piece {i} starts where the one before ended\");\n"
     "            let (pos, look, s) = pose(p, q, &d);\n"
     "            // every piece has the same stretch (one shared mesh) and the same heading\n"
     "            assert!((s - *stretch.get_or_insert(s)).abs() < 1e-4);\n"
     "            let fw = [(look[0] - pos[0]) / 100.0, (look[1] - pos[1]) / 100.0, (look[2] - pos[2]) / 100.0];\n"
     "            for k in 0..3 {\n"
     "                assert!((pos[k] + fw[k] * d.z0 * s - p[k]).abs() < 0.01);\n"
     "                assert!((pos[k] + fw[k] * d.z1 * s - q[k]).abs() < 0.01);\n"
     "            }\n"
     "            last = q;\n"
     "        }\n"
     "        assert_eq!(last, b);\n"
     "        assert_eq!(piece(a, b, 0, 1), (a, b));\n"
     "    }\n\n"
     "    #[test]\n    fn a_pose_puts_the_deck_ends_on_the_two_points() {\n"),
])

patch("bridgetool.rs", [
    ("use crate::bridge::{self, Deck, ROUTE_LIFT, SPAN_MAX, SPAN_MIN, STYLES, WATER_CLEAR};",
     "use crate::bridge::{self, Deck, CHAIN_MAX, ROUTE_LIFT, SPAN_MAX, SPAN_MIN, SPAN_PLAIN, STYLES, WATER_CLEAR};"),
    ("    pub style: usize,\n    pub line: bool,\n",
     "    pub style: usize,\n    pub line: bool,\n"
     "    /// one stretched piece instead of a chain of pieces (player 2026-11-12: chain by default, a key for the single one)\n"
     "    pub single: bool,\n"),
    ("BridgeTool { style: 0, line: false, decks:", "BridgeTool { style: 0, line: false, single: false, decks:"),
    # fit: also the piece count
    ("    /// (shipped object, its deck, stretch to fit, a 3D span) for two points, the shortest stretch of the chosen style\n"
     "    fn fit(&mut self, span: f32) -> Option<(&'static str, Rc<Deck>, f32)> {\n"
     "        let items = STYLES[self.b.style].1;\n"
     "        let decks: Vec<Rc<Deck>> = items.iter().filter_map(|i| self.deck_of(&object_name(i))).collect();\n"
     "        if decks.len() != items.len() {\n"
     "            return None;\n"
     "        }\n"
     "        let lengths: Vec<f32> = decks.iter().map(|d| d.length()).collect();\n"
     "        let i = bridge::nearest(&lengths, span);\n"
     "        Some((items[i], decks[i].clone(), span / lengths[i]))\n"
     "    }\n",
     "    /// (shipped object, its deck, stretch of a piece, pieces) for a 3D span in the chosen style: one piece with the shortest\n"
     "    /// stretch, or a chain of equal pieces each near its shipped length\n"
     "    fn fit(&mut self, span: f32) -> Option<(&'static str, Rc<Deck>, f32, usize)> {\n"
     "        let items = STYLES[self.b.style].1;\n"
     "        let decks: Vec<Rc<Deck>> = items.iter().filter_map(|i| self.deck_of(&object_name(i))).collect();\n"
     "        if decks.len() != items.len() {\n"
     "            return None;\n"
     "        }\n"
     "        let lengths: Vec<f32> = decks.iter().map(|d| d.length()).collect();\n"
     "        if self.b.single {\n"
     "            let i = bridge::nearest(&lengths, span);\n"
     "            return Some((items[i], decks[i].clone(), span / lengths[i], 1));\n"
     "        }\n"
     "        let (i, n, s) = bridge::chain(&lengths, span);\n"
     "        Some((items[i], decks[i].clone(), s, n))\n"
     "    }\n\n"
     "    /// the longest bridge the tool places in its mode\n"
     "    fn span_max(&self) -> f32 {\n"
     "        if self.b.single { SPAN_MAX } else { CHAIN_MAX }\n"
     "    }\n\n"
     "    /// the sag every piece of a chain keeps: the least any of them may, so they all share one mesh\n"
     "    fn chain_sag(d: &Deck, s: f32, pa: [f32; 3], pb: [f32; 3], n: usize) -> f32 {\n"
     "        (0..n).map(|i| bridge::piece(pa, pb, i, n)).map(|(p, q)| Self::sag(d, s, p[1], q[1])).fold(1.0, f32::min)\n"
     "    }\n"),
    ("        if span > SPAN_MAX {\n            return (format!(\"{span:.0} m: too long, {SPAN_MAX:.0} m is the most\"), RED);\n        }\n",
     "        let most = self.span_max();\n"
     "        if span > most {\n"
     "            let hint = if self.b.single { \" for one piece (C: chain of pieces)\" } else { \"\" };\n"
     "            return (format!(\"{span:.0} m: too long, {most:.0} m is the most{hint}\"), RED);\n"
     "        }\n"),
    ("        let Some((item, d, s)) = self.fit(span) else { return (\"That bridge cannot be read\".into(), RED) };\n"
     "        let k = Self::sag(&d, s, ya, yb);\n"
     "        let flat = if k < 1.0 { \", flattened to clear the water\" } else { \"\" };\n"
     "        (format!(\"{span:.0} m: {} stretched {s:.2} times{flat}\", item.rsplit('/').next().unwrap_or(item)), GREEN)\n",
     "        let Some((item, d, s, n)) = self.fit(span) else { return (\"That bridge cannot be read\".into(), RED) };\n"
     "        let k = Self::chain_sag(&d, s, [a.0, ya, a.1], [b.0, yb, b.1], n);\n"
     "        let flat = if k < 1.0 { \", flattened to clear the water\" } else { \"\" };\n"
     "        let item = item.rsplit('/').next().unwrap_or(item);\n"
     "        if n > 1 {\n"
     "            return (format!(\"{span:.0} m: chain of {n} x {item}, each {:.0} m (stretched {s:.2} times){flat}\", span / n as f32), GREEN);\n"
     "        }\n"
     "        if span > SPAN_PLAIN {\n"
     "            // the game's \"near a bridge\" ball is half the object's length: no race boards within it + 60 m, AI looks less far ahead\n"
     "            return (format!(\"{span:.0} m in ONE piece: {item} stretched {s:.2} times{flat}. Texture smears; no race boards within {:.0} m of its middle\", span / 2.0 + 60.0), ORANGE);\n"
     "        }\n"
     "        (format!(\"{span:.0} m: {item} stretched {s:.2} times{flat}\"), GREEN)\n"),
    ("        let Some((item, d, _)) = self.fit(span) else { return };\n"
     "        let (pos, look, s) = bridge::pose(pa, pb, &d);\n"
     "        let k = Self::sag(&d, s, pa[1], pb[1]);\n"
     "        let name = match self.bridge_object(item, span, s, k) {\n"
     "            Ok(n) => n,\n"
     "            Err(e) => {\n"
     "                self.say(format!(\"No bridge: {e}\"), RED);\n"
     "                return;\n"
     "            }\n"
     "        };\n"
     "        let part = objtool::part_index(pos[0], pos[2]);\n"
     "        let Some(id) = self.add_item(name, Pose::at(pos, look, part)) else { return };\n"
     "        self.scan_decks();\n"
     "        let mut steps = vec![Step::Obj(ObjOp::Added(id))];\n",
     "        let Some((item, d, _, n)) = self.fit(span) else { return };\n"
     "        // every piece of a chain is the same length, so its stretch comes from the first one and one mesh serves them all\n"
     "        let (p0, q0) = bridge::piece(pa, pb, 0, n);\n"
     "        let s = bridge::pose(p0, q0, &d).2;\n"
     "        let k = Self::chain_sag(&d, s, pa, pb, n);\n"
     "        let name = match self.bridge_object(item, span / n as f32, s, k) {\n"
     "            Ok(n) => n,\n"
     "            Err(e) => {\n"
     "                self.say(format!(\"No bridge: {e}\"), RED);\n"
     "                return;\n"
     "            }\n"
     "        };\n"
     "        let mut steps = Vec::new();\n"
     "        for i in 0..n {\n"
     "            let (p, q) = bridge::piece(pa, pb, i, n);\n"
     "            let (pos, look, _) = bridge::pose(p, q, &d);\n"
     "            let part = objtool::part_index(pos[0], pos[2]);\n"
     "            match self.add_item(name.clone(), Pose::at(pos, look, part)) {\n"
     "                Some(id) => steps.push(Step::Obj(ObjOp::Added(id))),\n"
     "                None => break,\n"
     "            }\n"
     "        }\n"
     "        if steps.len() != n {\n"
     "            // a piece would not go in (a full part list): the pieces placed so far come out again, nothing half built stays\n"
     "            let placed = steps.len();\n"
     "            if placed > 0 {\n"
     "                self.undo.push(Step::Group(steps));\n"
     "                self.undo_step();\n"
     "                self.redo.clear();\n"
     "            }\n"
     "            self.scan_decks();\n"
     "            self.say(format!(\"No bridge: piece {} of {n} could not be placed\", placed + 1), RED);\n"
     "            return;\n"
     "        }\n"
     "        self.scan_decks();\n"),
    ("            0x52 if !repeat => {\n                self.b.line = !self.b.line;",
     "            0x43 if !repeat => {\n"
     "                self.b.single = !self.b.single;\n"
     "                self.say(\n"
     "                    if self.b.single {\n"
     "                        format!(\"Bridges in ONE stretched piece, up to {SPAN_MAX:.0} m (past {SPAN_PLAIN:.0} m the texture smears and race boards stay far away)\")\n"
     "                    } else {\n"
     "                        format!(\"Long bridges as a chain of pieces, up to {CHAIN_MAX:.0} m\")\n"
     "                    },\n"
     "                    YELLOW,\n"
     "                );\n"
     "                true\n"
     "            }\n"
     "            0x52 if !repeat => {\n                self.b.line = !self.b.line;"),
    ("        text(hud, x, y, &format!(\"{}    Z X change    R traffic line {}\", STYLES[self.b.style].0, if self.b.line { \"on\" } else { \"off\" }), YELLOW);\n",
     "        text(\n"
     "            hud,\n"
     "            x,\n"
     "            y,\n"
     "            &format!(\n"
     "                \"{}    Z X change    R traffic line {}    C long bridges: {}\",\n"
     "                STYLES[self.b.style].0,\n"
     "                if self.b.line { \"on\" } else { \"off\" },\n"
     "                if self.b.single { \"one stretched piece\" } else { \"chain of pieces\" }\n"
     "            ),\n"
     "            YELLOW,\n"
     "        );\n"),
    ("        if !(SPAN_MIN..=SPAN_MAX).contains(&span) {\n"
     "            return;\n"
     "        }\n"
     "        let Some((_, d, s)) = self.fit(span) else { return };\n"
     "        let d = d.stretched(s, Self::sag(&d, s, ya, yb));\n",
     "        if !(SPAN_MIN..=self.span_max()).contains(&span) {\n"
     "            return;\n"
     "        }\n"
     "        let Some((_, d, s, pieces)) = self.fit(span) else { return };\n"
     "        let d = d.stretched(s, Self::chain_sag(&d, s, [a.0, ya, a.1], [b.0, yb, b.1], pieces));\n"),
    ("        let at = |i: usize, side: f32| {\n"
     "            let t = i as f32 / n as f32;\n"
     "            v3(a.0 + (b.0 - a.0) * t + nx * side, ya + (yb - ya) * t + d.at(d.z0 + d.length() * t) + 0.3, a.1 + (b.1 - a.1) * t + nz * side)\n"
     "        };\n",
     "        let at = |i: usize, side: f32| {\n"
     "            let t = i as f32 / n as f32;\n"
     "            // along its own piece: every piece of a chain has the whole deck shape\n"
     "            let own = if i == n { 1.0 } else { (t * pieces as f32).fract() };\n"
     "            v3(a.0 + (b.0 - a.0) * t + nx * side, ya + (yb - ya) * t + d.at(d.z0 + d.length() * own) + 0.3, a.1 + (b.1 - a.1) * t + nz * side)\n"
     "        };\n"),
    ("        line3(at(0, -1.0), at(0, 1.0), YELLOW);\n        line3(at(n, -1.0), at(n, 1.0), YELLOW);\n",
     "        line3(at(0, -1.0), at(0, 1.0), YELLOW);\n        line3(at(n, -1.0), at(n, 1.0), YELLOW);\n"
     "        // the joints of a chain\n"
     "        for j in 1..pieces {\n"
     "            let t = j as f32 / pieces as f32;\n"
     "            let y = ya + (yb - ya) * t + 0.3;\n"
     "            let (x, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);\n"
     "            line3(v3(x - nx, y, z - nz), v3(x + nx, y, z + nz), ORANGE);\n"
     "        }\n"),
])

patch("game.rs", [
    ("                f.push(\"Traffic line\", Act::Key(R), self.b.line);\n            }\n            Tool::Path => {",
     "                f.push(\"Traffic line\", Act::Key(R), self.b.line);\n"
     "                f.push(if self.b.single { \"One piece  C\" } else { \"Chain  C\" }, Act::Key(0x43), self.b.single);\n"
     "            }\n            Tool::Path => {"),
])
