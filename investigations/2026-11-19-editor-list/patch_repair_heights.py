r"""patch_repair_heights.py (2026-11-20): tool 8 strokes follow with the factory (stateless), and tool 1 gets 'Repair road heights'
(250 m round the aim / whole map). Exact replacements, each must match once."""
root = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"


def edit(name, pairs):
    p = root + "\\" + name
    s = open(p, encoding="utf-8").read()
    for a, b in pairs:
        assert s.count(a) == 1, (name, s.count(a), a[:90])
        s = s.replace(a, b)
    open(p, "w", encoding="utf-8").write(s)


edit("roadtool.rs", [
    # the factory land shared, not copied
    ("    /// the factory land, for the same\n    factory_land: Vec<f32>,",
     "    /// the factory land, for the same (shared: tool 8 reads it about ten times a second while the mouse is held)\n"
     "    factory_land: std::rc::Rc<Vec<f32>>,"),
    ("            factory_land: Vec::new(),", "            factory_land: std::rc::Rc::new(Vec::new()),"),
    ("    fn factory_parts(&mut self, parts: &[usize]) -> Result<(BTreeMap<junction::Key, Mesh>, Vec<f32>), String> {",
     "    fn factory_parts(&mut self, parts: &[usize]) -> Result<(BTreeMap<junction::Key, Mesh>, std::rc::Rc<Vec<f32>>), String> {"),
    ("                self.r.factory_land = b.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();",
     "                self.r.factory_land = std::rc::Rc::new(b.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());"),
    # tool 8: every part follows from the factory
    ("            let first = |layer: usize| &base[&(part, layer)].0;\n            let (laid, roads, _) = roadmesh::roads_follow(first(ROADS), c);",
     "            let fac = self.factory_parts(&[part]).ok();\n"
     "            let first = |layer: usize| &base[&(part, layer)].0;\n"
     "            let (laid, roads, _) = roadmesh::roads_follow_from(first(ROADS), c, fac.as_ref().map(|(m, l)| (&m[&(part, ROADS)], l.as_slice())));"),
    # the repair command
    ("    /// the tool 3 brush in its lane paint mode: paint of every road (shipped too) cut away inside the circle, exactly at its rim,",
     "    /// Repair road heights (tool 1, the buttons; player 2026-11-19: road surfaces floating up to 15 m over the land): every road\n"
     "    /// mesh 250 m round `centre` (None: the whole map) laid again from the land as it is now (roadmesh::roads_follow_from with\n"
     "    /// no land change), its lane paint riding on it. One undo step; far parts the game has not built yet show it after a restart.\n"
     "    pub fn repair_heights(&mut self, centre: Option<(f32, f32)>) -> Option<RoadOp> {\n"
     "        let r = junction::FIX_REACH_M;\n"
     "        let parts: Vec<usize> = match centre {\n"
     "            Some(c) => parts_in((c.0 - r, c.1 - r, c.0 + r, c.1 + r)),\n"
     "            None => (0..PARTS * PARTS).collect(),\n"
     "        };\n"
     "        let land: Vec<f32> = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) }.to_vec();\n"
     "        let area = match centre {\n"
     "            Some(c) => (c.0 - r, c.1 - r, c.0 + r, c.1 + r),\n"
     "            None => (-1300.0, -1300.0, 1300.0, 1300.0),\n"
     "        };\n"
     "        let fixed = |x: f32, y: f32, z: f32| bridgetool::on_deck_at(x, y, z);\n"
     "        let c = roadmesh::LandChange { old: &land, new: &land, water: water(), fixed: &fixed, area };\n"
     "        let mut op = RoadOp::default();\n"
     "        let mut moved = 0;\n"
     "        for part in parts {\n"
     "            let (Ok(roads), Ok(paint)) = (self.mesh((part, ROADS)).map(|m| m.clone()), self.mesh((part, PAINT)).map(|m| m.clone())) else {\n"
     "                self.say(\"Repair road heights: nothing changed, a part of the map could not be read\".into(), RED);\n"
     "                return None;\n"
     "            };\n"
     "            if roads.t.is_empty() {\n"
     "                continue;\n"
     "            }\n"
     "            let fac = self.factory_parts(&[part]).ok();\n"
     "            let (laid, after, n) = roadmesh::roads_follow_from(&roads, &c, fac.as_ref().map(|(m, l)| (&m[&(part, ROADS)], l.as_slice())));\n"
     "            if n == 0 {\n"
     "                continue;\n"
     "            }\n"
     "            moved += n;\n"
     "            let (p, pn) = roadmesh::paint_follow(&paint, &roads, &laid, &after, &c);\n"
     "            op.changes.push(((part, ROADS), roads, after));\n"
     "            if pn > 0 {\n"
     "                op.changes.push(((part, PAINT), paint, p));\n"
     "            }\n"
     "        }\n"
     "        let where_ = if centre.is_some() { format!(\"within {r:.0} m of the aim\") } else { \"on the map\".to_string() };\n"
     "        if op.changes.is_empty() {\n"
     "            self.say(format!(\"Repair road heights: every road {where_} already lies on its land\"), GREY);\n"
     "            return None;\n"
     "        }\n"
     "        let mut later = 0;\n"
     "        for (key, _, after) in &op.changes {\n"
     "            self.r.cache.insert(*key, after.clone());\n"
     "            if !self.upload(*key) {\n"
     "                later += 1;\n"
     "            }\n"
     "            self.r.dirty.insert(*key);\n"
     "        }\n"
     "        let mut s = format!(\"Road heights repaired {where_} (one undo): {moved} road points laid on the land again in {} meshes\", op.changes.len());\n"
     "        if later > 0 {\n"
     "            s += &format!(\". {later} far parts show it after a save and restart\");\n"
     "        }\n"
     "        self.say(s, if later > 0 { ORANGE } else { GREEN });\n"
     "        Some(op)\n"
     "    }\n\n"
     "    /// the tool 3 brush in its lane paint mode: paint of every road (shipped too) cut away inside the circle, exactly at its rim,"),
])
edit("ui.rs", [
    ("    RestoreLines(bool),\n}", "    RestoreLines(bool),\n    /// tool 1: every road laid on its land again (floating road surfaces): false = 250 m round the aim, true = the map\n    RepairHeights(bool),\n}"),
    ("        Act::RestoreLines(whole) => 7 + whole as u32,", "        Act::RestoreLines(whole) => 7 + whole as u32,\n        Act::RepairHeights(whole) => 9 + whole as u32,"),
])
edit("game.rs", [
    ("            Act::RestoreLines(whole) => self.restore_lines_here(whole),",
     "            Act::RestoreLines(whole) => self.restore_lines_here(whole),\n            Act::RepairHeights(whole) => self.repair_heights_here(whole),"),
    ("                f.push(\"Restore lines: whole map\", Act::RestoreLines(true), false);",
     "                f.push(\"Restore lines: whole map\", Act::RestoreLines(true), false);\n"
     "                f.push(\"Repair road heights\", Act::RepairHeights(false), false);\n"
     "                f.push(\"Repair heights: whole map\", Act::RepairHeights(true), false);"),
    ("    fn erase_step(&mut self) {",
     "    /// the buttons in tool 1: floating road surfaces laid on their land again, round the aim or on the whole map, one undo step\n"
     "    fn repair_heights_here(&mut self, whole: bool) {\n"
     "        if !self.pts.is_empty() {\n"
     "            self.say(\"Finish or cancel the line first (Enter / Esc)\".into(), GREY);\n"
     "            return;\n"
     "        }\n"
     "        let c = self.hit.unwrap_or(self.view.eye);\n"
     "        if let Some(op) = self.repair_heights(if whole { None } else { Some((c.x, c.z)) }) {\n"
     "            self.undo.push(Step::Road(op));\n"
     "            self.redo.clear();\n"
     "        }\n"
     "    }\n\n"
     "    fn erase_step(&mut self) {"),
])
print("ok")
