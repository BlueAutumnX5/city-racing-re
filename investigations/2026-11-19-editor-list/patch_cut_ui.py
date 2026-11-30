r"""patch_cut_ui.py (2026-11-20): tool 3 mode 'Cut road' (2 clicks), wired to junction::cut_road + restore_paint."""
root = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"


def edit(name, pairs):
    p = root + "\\" + name
    s = open(p, encoding="utf-8").read()
    for a, b in pairs:
        assert s.count(a) == 1, (name, s.count(a), a[:90])
        s = s.replace(a, b)
    open(p, "w", encoding="utf-8").write(s)


edit("roadtool.rs", [
    ("    /// lane paint only (white and yellow lines, shipped ones too), cut exactly at the brush's rim: junctions cleaned by hand\n    Paint,\n}",
     "    /// lane paint only (white and yellow lines, shipped ones too), cut exactly at the brush's rim: junctions cleaned by hand\n    Paint,\n"
     "    /// Cut road (player 2026-11-19): click a road, click further along: only that road's piece between goes, cut straight\n"
     "    Cut,\n}"),
    ("            EraseMode::Paint => EraseMode::Lines,\n        }", "            EraseMode::Paint => EraseMode::Cut,\n            EraseMode::Cut => EraseMode::Lines,\n        }"),
    ("            EraseMode::Paint => \"Eraser takes lane paint only: white and yellow lines, the road and AI lines stay\",\n        }",
     "            EraseMode::Paint => \"Eraser takes lane paint only: white and yellow lines, the road and AI lines stay\",\n"
     "            EraseMode::Cut => \"Cut road: click a road where the cut goes, then where the piece ends\",\n        }"),
    ("            EraseMode::Paint => \"Erases: lane paint only (shipped roads' too)    R change\",\n        }",
     "            EraseMode::Paint => \"Erases: lane paint only (shipped roads' too)    R change\",\n"
     "            EraseMode::Cut => \"Cut road: click, click further along - the piece between goes    R change\",\n        }"),
    # the command
    ("    /// the tool 3 brush in its lane paint mode: paint of every road (shipped too) cut away inside the circle, exactly at its rim,",
     "    /// Cut road (tool 3): the piece of the road under `a` up to `b` taken out (junction::cut_road), then the shipped lines that a\n"
     "    /// junction with it had cut put back round where it was (junction::restore_paint). One undo step.\n"
     "    pub fn cut_road_between(&mut self, a: (f32, f32, f32), b: (f32, f32, f32)) -> Option<RoadOp> {\n"
     "        let g = 400.0;\n"
     "        let parts = parts_in((a.0.min(b.0) - g, a.2.min(b.2) - g, a.0.max(b.0) + g, a.2.max(b.2) + g));\n"
     "        let mut meshes = match self.junction_meshes(&parts) {\n"
     "            Ok(m) => m,\n"
     "            Err(s) => {\n"
     "                self.say(format!(\"Cut road: nothing changed, {s}\"), RED);\n"
     "                return None;\n"
     "            }\n"
     "        };\n"
     "        let before = meshes.clone();\n"
     "        let done = match junction::cut_road(&mut meshes, a, b) {\n"
     "            Ok(d) => d,\n"
     "            Err(s) => {\n"
     "                self.say(format!(\"Cut road: {s}\"), ORANGE);\n"
     "                return None;\n"
     "            }\n"
     "        };\n"
     "        // where road went: the shipped lines a junction with it had cut come back there\n"
     "        let mut gone = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);\n"
     "        for (k, m) in before.iter().filter(|(k, _)| k.1 == ROADS) {\n"
     "            let now = &meshes[k];\n"
     "            if now == m {\n"
     "                continue;\n"
     "            }\n"
     "            let keep: std::collections::BTreeSet<(i32, i32)> = now.v.iter().map(|v| ((v.p[0] * 100.0) as i32, (v.p[2] * 100.0) as i32)).collect();\n"
     "            for v in m.v.iter().filter(|v| !keep.contains(&((v.p[0] * 100.0) as i32, (v.p[2] * 100.0) as i32))) {\n"
     "                gone = (gone.0.min(v.p[0]), gone.1.min(v.p[2]), gone.2.max(v.p[0]), gone.3.max(v.p[2]));\n"
     "            }\n"
     "        }\n"
     "        let mut back = junction::Restored::default();\n"
     "        if gone.0 <= gone.2 {\n"
     "            let m = 20.0;\n"
     "            let within = |x: f32, z: f32| x >= gone.0 - m && x <= gone.2 + m && z >= gone.1 - m && z <= gone.3 + m;\n"
     "            if let Ok((factory, fland)) = self.factory_parts(&parts) {\n"
     "                let land = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) };\n"
     "                back = junction::restore_paint(&mut meshes, &factory, &within, &|x, z| roadmesh::land_at(land, x, z), &|x, z| roadmesh::land_at(&fland, x, z));\n"
     "            }\n"
     "        }\n"
     "        let op = self.junction_commit(meshes);\n"
     "        let mut later = 0;\n"
     "        for (key, _, _) in &op.changes {\n"
     "            if !self.upload(*key) {\n"
     "                later += 1;\n"
     "            }\n"
     "            self.r.dirty.insert(*key);\n"
     "        }\n"
     "        let mut s = format!(\"Road cut (one undo): {} road pieces, {} line pieces{}\", done.tris, done.paint, if done.snapped > 0 { \", cut at the edge of the road it meets\" } else { \"\" });\n"
     "        if back.tris > 0 {\n"
     "            s += &format!(\", {} shipped lines back\", back.tris);\n"
     "        }\n"
     "        s += \". Its AI line stays: erase it with Lines only\";\n"
     "        if later > 0 {\n"
     "            s += &format!(\". {later} far parts show it after a save and restart\");\n"
     "        }\n"
     "        self.say(s, if later > 0 { ORANGE } else { GREEN });\n"
     "        Some(op)\n"
     "    }\n\n"
     "    /// the tool 3 brush in its lane paint mode: paint of every road (shipped too) cut away inside the circle, exactly at its rim,"),
])
edit("game.rs", [
    ("    /// the physics land check was reported\n    phys_said: bool,\n}",
     "    /// the physics land check was reported\n    phys_said: bool,\n    /// tool 3 Cut road: the first click, waiting for the second\n    cut_a: Option<V3>,\n}"),
    ("        phys_said: false,\n    };", "        phys_said: false,\n        cut_a: None,\n    };"),
    ("            } else if e.tool == Tool::Erase {\n                e.held = true;\n                e.erase_step();",
     "            } else if e.tool == Tool::Erase && e.r.erase_mode == EraseMode::Cut {\n                e.cut_click();\n"
     "            } else if e.tool == Tool::Erase {\n                e.held = true;\n                e.erase_step();"),
    ("                self.r.erase_mode = [EraseMode::Lines, EraseMode::Surfaces, EraseMode::Reread, EraseMode::Paint][i.min(3)];",
     "                self.r.erase_mode = [EraseMode::Lines, EraseMode::Surfaces, EraseMode::Reread, EraseMode::Paint, EraseMode::Cut][i.min(4)];\n"
     "                self.cut_a = None;"),
    ("                f.push(\"Lane paint only\", Act::Erase(3), self.r.erase_mode == EraseMode::Paint);",
     "                f.push(\"Lane paint only\", Act::Erase(3), self.r.erase_mode == EraseMode::Paint);\n"
     "                f.push(\"Cut road (2 clicks)\", Act::Erase(4), self.r.erase_mode == EraseMode::Cut);"),
    ("    if e.tool == Tool::Erase && vk == 0x52 && !repeat {\n        e.r.erase_mode = e.r.erase_mode.next();",
     "    if e.tool == Tool::Erase && vk == 0x52 && !repeat {\n        e.cut_a = None;\n        e.r.erase_mode = e.r.erase_mode.next();"),
    ("            if !e.pts.is_empty() {\n                e.pts.clear();\n                e.snapped.clear();\n                e.say(\"Line cancelled\".into(), GREY);\n                return 1;\n            }",
     "            if !e.pts.is_empty() {\n                e.pts.clear();\n                e.snapped.clear();\n                e.say(\"Line cancelled\".into(), GREY);\n                return 1;\n            }\n"
     "            if e.cut_a.take().is_some() {\n                e.say(\"Cut cancelled\".into(), GREY);\n                return 1;\n            }"),
    ("    if e.tool == Tool::Erase {\n        ring(t, e.brush, ORANGE);\n        return;\n    }",
     "    if e.tool == Tool::Erase && e.r.erase_mode == EraseMode::Cut {\n"
     "        // the first cut and the way to the second\n"
     "        if let Some(a) = e.cut_a {\n"
     "            ring((a.x, a.z), 1.5, RED);\n"
     "            ground_line((a.x, a.z), t, ORANGE);\n"
     "        }\n"
     "        ring(t, 1.5, ORANGE);\n"
     "        return;\n"
     "    }\n"
     "    if e.tool == Tool::Erase {\n        ring(t, e.brush, ORANGE);\n        return;\n    }"),
    ("    fn erase_step(&mut self) {",
     "    /// tool 3 Cut road: the first click marks where the cut goes, the second where the piece ends; then the cut, one undo step\n"
     "    fn cut_click(&mut self) {\n"
     "        let Some(p) = self.hit else { return };\n"
     "        match self.cut_a.take() {\n"
     "            None => {\n"
     "                self.cut_a = Some(p);\n"
     "                self.say(\"Cut road: now click where the piece ends (past the road's end: to its end). Esc cancels\".into(), YELLOW);\n"
     "            }\n"
     "            Some(a) => {\n"
     "                if let Some(op) = self.cut_road_between((a.x, a.y, a.z), (p.x, p.y, p.z)) {\n"
     "                    self.undo.push(Step::Road(op));\n"
     "                    self.redo.clear();\n"
     "                }\n"
     "            }\n"
     "        }\n"
     "    }\n\n"
     "    fn erase_step(&mut self) {"),
])
print("ok")
