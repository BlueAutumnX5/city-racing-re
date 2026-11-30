//! Tool 8, Terrain: shape the land live (the shapes themselves are crate::terrain, tested there). Player 2026-11-07: everything on the
//! ground follows it (grass, trees and stones replant, objects keep standing on it, AI lines keep their height above it).
//! Player 2026-11-12: EVERY road follows the land too, shipped and placed, with its lane paint and the sidewalks; nothing is protected
//! except bridge decks (a deck does not follow land), and there is no switch for it. Placed roads are laid again the way they were
//! built, shipped ones keep their offset over the land (crate::roadmesh::roads_follow and co). They follow live while the mouse is
//! held, about ten times a second, and exactly once more when it is let go.
//! Heights live at HEIGHTS (the game's AltitudeMap copy, which the wheels read), the land mesh follows through refresh_terrain, and a
//! save writes AltitudeMap.dat in place and the moved road meshes like the road tool's own. Undo is one step per stroke or per ramp /
//! path, meshes included.
//! The highest land is the game's own limit (crate::terrain::height_limit): 80 m on a factory game, 240 m with racemod `tallland`.

use super::*;
use crate::junction;
use crate::roadmesh::{self, LandChange, Mesh};
use crate::terrain::{self, Brush, Edge, Guard, Shape};
use std::collections::BTreeMap;

const VK_SHIFT: i32 = 0x10;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
pub(super) const SIZE_MIN: f32 = 4.0;
pub(super) const SIZE_MAX: f32 = 80.0;
/// a guard is worked out this far round the brush, so small moves do not need a new one
const GUARD_SPARE_M: f32 = 40.0;
/// a curve path is followed at this spacing
const PATH_STEP_M: f32 = 4.0;
/// while the mouse is held the roads follow at most this often (rebuilding their buffers every frame could stutter)
const FOLLOW_EVERY_MS: u32 = 100;
/// SHARED CONTRACT 1 (racemod / viewerpatch `tallland`): the disp32 of the terrain collision's height multiplier. Factory: it points
/// at 0x00568594 (2.0). Patched: at a private float K (6.0) in the exe's mod section.
const TALL_DISP: u32 = 0x0043_091E;
const K_FACTORY_AT: u32 = 0x0056_8594;
/// where a patched pointer can sit: inside game.exe's image (its mod sections included)
const EXE_LO: u32 = 0x0040_0000;
const EXE_HI: u32 = 0x0400_0000;

pub struct TerrainOp {
    ground: Vec<(u32, f32, f32)>,
    route: Edit,
    objs: Vec<ObjOp>,
    /// road meshes that followed: (part, layer), before, after
    meshes: Vec<((usize, usize), Mesh, Mesh)>,
}

pub struct TerrainTool {
    pub b: Brush,
    held: bool,
    start: f32,
    last_ms: u32,
    stroke: BTreeMap<u32, f32>, // sample, height before the stroke
    guard: Option<Guard>,
    ys: Vec<f32>, // the height of each clicked point of a ramp or path
    /// the stroke's first road meshes, by (part, layer), and whether each was unsaved already
    base: BTreeMap<(usize, usize), (Mesh, bool)>,
    /// the box round every sample the stroke changed (x0, z0, x1, z1)
    area: Option<(f32, f32, f32, f32)>,
    follow_ms: u32,
    /// the height limit stopped part of this stroke
    capped: bool,
    /// meshes the game could not rebuild during this stroke
    failed: usize,
    /// B (player 2026-11-19, modal "Both"): the land under bridge decks is kept (on) or shaped like any other (off: a bridge used
    /// as a fence, its body buried, must not stop the brush). Decks themselves never move either way
    pub keep_bridges: bool,
    /// road bed sliders (tool 8 Level road and tool 1 Flatten share them): side blend, smooth-along, metres
    pub bed_fade: f32,
    pub bed_along: f32,
    /// C: what the land beside the road does (player 2026-11-22 modal: both, as a switch, Carry first)
    pub bed_side: terrain::BedSide,
    /// C with Smooth (player 2026-11-27): roads kept level across - their land smoothed only along them, never toward a cliff
    /// beside them (on by default)
    pub keep_roads: bool,
    /// the samples under roads round the brush (Smooth with keep_roads), worked out once per stroke and area
    roads: Option<terrain::RoadSamples>,
}

impl Default for TerrainTool {
    fn default() -> Self {
        TerrainTool {
            b: Brush::default(),
            held: false,
            start: 0.0,
            last_ms: 0,
            stroke: BTreeMap::new(),
            guard: None,
            ys: Vec::new(),
            base: BTreeMap::new(),
            area: None,
            follow_ms: 0,
            capped: false,
            failed: 0,
            keep_bridges: true,
            bed_fade: terrain::BED_FADE_DEFAULT,
            bed_along: terrain::BED_ALONG_DEFAULT,
            bed_side: terrain::BedSide::Carry,
            keep_roads: true,
            roads: None,
        }
    }
}

fn heights() -> &'static mut [f32] {
    unsafe { core::slice::from_raw_parts_mut(HEIGHTS as usize as *mut f32, terrain::SIDE * terrain::SIDE) }
}

fn shift() -> bool {
    unsafe { GetKeyState(VK_SHIFT) < 0 }
}

/// the game's height limit now, and whether `tallland` is in (SHARED CONTRACT 1, read in this process every time it is needed:
/// the Editor exe and the game can be patched differently)
fn land_limit() -> (f32, bool) {
    let p = unsafe { (TALL_DISP as usize as *const u32).read_unaligned() };
    let tall = p != K_FACTORY_AT && (EXE_LO..EXE_HI).contains(&p);
    let k = if tall { unsafe { (p as usize as *const f32).read_unaligned() } } else { terrain::K_SHIPPED };
    let max_alt = unsafe { (MAX_ALT as usize as *const f32).read_unaligned() };
    (terrain::height_limit(max_alt, k), tall)
}

fn limit_text() -> String {
    let (top, tall) = land_limit();
    terrain::limit_message(top, tall)
}

impl Ed {
    /// only bridge decks are kept: a deck does not follow the land, so the land under its ends must not move either. With B off
    /// nothing is kept (the player's fence bridges)
    fn terrain_guard(&mut self, x: f32, z: f32, reach: f32) -> Guard {
        let keep = self.t.keep_bridges;
        Guard::new(x, z, reach, &|i| {
            let (px, pz) = terrain::pos(i);
            keep && bridgetool::on_deck(px, pz)
        })
    }

    /// the land samples under roads round (x, z) for Smooth: every road mesh there (shipped and placed) read as a Field. If the
    /// meshes cannot be read, no sample is a road's (plain smoothing) and the editor says so
    fn road_samples(&mut self, x: f32, z: f32, reach: f32) -> terrain::RoadSamples {
        let m = reach + 30.0;
        let area = (x - m, z - m, x + m, z + m);
        let parts = junction::parts_in(area);
        let meshes = match self.junction_meshes(&parts) {
            Ok(ms) => ms,
            Err(s) => {
                self.say(format!("Smooth: the roads here could not be read ({s}), they are smoothed like land"), ORANGE);
                return terrain::RoadSamples::new(x, z, reach, &|_| None);
            }
        };
        let field = junction::Field::new(&meshes, area, &|_, _| false);
        let h = heights();
        terrain::RoadSamples::new(x, z, reach, &|i| {
            let (px, pz) = terrain::pos(i);
            field.on_road(px, pz, h[i], terrain::ROAD_PAST_M)
        })
    }

    fn put_heights(&mut self, ch: &[(usize, f32)]) {
        let h = heights();
        let mut cells = Vec::with_capacity(ch.len());
        for &(i, v) in ch {
            self.t.stroke.entry(i as u32).or_insert(h[i]);
            h[i] = v;
            cells.push(i as u32);
            let (x, z) = terrain::pos(i);
            let a = self.t.area.get_or_insert((x, z, x, z));
            *a = (a.0.min(x), a.1.min(z), a.2.max(x), a.3.max(z));
        }
        if !cells.is_empty() {
            roadtool::refresh_terrain(&cells);
            self.r.ground_dirty = true;
        }
    }

    /// may the land in this box move? Every road mesh round it must be able to follow at once
    fn terrain_ready(&mut self, x0: f32, z0: f32, x1: f32, z1: f32) -> bool {
        let r = roadmesh::FOLLOW_REACH_M;
        if self.meshes_ready((x0 - r, z0 - r, x1 + r, z1 + r)) {
            return true;
        }
        self.say("Fly closer: this part of the map is not loaded yet".into(), ORANGE);
        false
    }

    /// the road meshes follow the land as it is now, worked out from the stroke's start
    fn terrain_meshes(&mut self) {
        self.t.follow_ms = unsafe { GetTickCount() };
        let Some(a) = self.t.area else { return };
        let r = roadmesh::FOLLOW_REACH_M;
        let new = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, terrain::SIDE * terrain::SIDE) };
        let mut old = new.to_vec();
        for (&i, &o) in &self.t.stroke {
            old[i as usize] = o;
        }
        let fixed = |x: f32, y: f32, z: f32| bridgetool::on_deck_at(x, y, z);
        let c = LandChange { old: &old, new, water: water(), fixed: &fixed, area: (a.0 - r, a.1 - r, a.2 + r, a.3 + r) };
        let mut base = core::mem::take(&mut self.t.base);
        self.t.failed += self.meshes_follow(&mut base, &c);
        self.t.base = base;
    }

    pub fn terrain_set_shape(&mut self, i: usize) {
        self.t.b.shape = Shape::ALL[i.min(Shape::ALL.len() - 1)];
        self.pts.clear();
        self.t.ys.clear();
        let s = format!("Terrain: {}", self.t.b.shape.name());
        self.say(s, YELLOW);
    }

    pub fn terrain_set_edge(&mut self, i: usize) {
        self.t.b.edge = [Edge::Soft, Edge::Linear, Edge::Hard][i.min(2)];
        let s = format!("Edge: {}", self.t.b.edge.name());
        self.say(s, YELLOW);
    }

    pub fn t_points(&self) -> bool {
        self.t.b.shape.by_points() && !self.pts.is_empty()
    }

    pub fn terrain_press(&mut self) {
        let Some(p) = self.hit else { return };
        let h = heights();
        if self.t.b.shape == Shape::LevelRoad {
            self.level_road_click(p);
            return;
        }
        if self.t.b.shape.by_points() {
            self.t.ys.truncate(self.pts.len());
            self.pts.push((p.x, p.z));
            self.t.ys.push(terrain::height(h, p.x, p.z));
            let n = self.pts.len();
            if self.t.b.shape == Shape::Ramp && n == 2 {
                self.terrain_finish();
            } else if self.t.b.shape == Shape::Ramp {
                self.say("Ramp: click where it ends    PgUp PgDn: this point's height".into(), YELLOW);
            } else {
                self.say(format!("Point {n}: right click or Enter finishes    PgUp PgDn: this point's height"), YELLOW);
            }
            return;
        }
        self.t.held = true;
        self.t.start = terrain::height(h, p.x, p.z);
        self.t.roads = None; // roads may have been laid or moved since the last stroke
        self.t.stroke.clear();
        self.t.base.clear();
        self.t.area = None;
        self.t.capped = false;
        self.t.failed = 0;
        self.t.last_ms = unsafe { GetTickCount() };
        self.t.follow_ms = self.t.last_ms;
        self.terrain_step(1.0 / 60.0);
    }

    pub fn terrain_frame(&mut self) {
        if !self.t.held {
            return;
        }
        let now = unsafe { GetTickCount() };
        let dt = (now.wrapping_sub(self.t.last_ms) as f32 / 1000.0).clamp(0.001, 0.1);
        self.t.last_ms = now;
        self.terrain_step(dt);
    }

    fn terrain_step(&mut self, dt: f32) {
        let Some(p) = self.hit else { return };
        let mut b = self.t.b;
        if shift() {
            b.shape = match b.shape {
                Shape::Raise => Shape::Lower,
                Shape::Lower => Shape::Raise,
                s => s,
            };
            b.cliff = -b.cliff;
        }
        if !self.terrain_ready(p.x - b.radius, p.z - b.radius, p.x + b.radius, p.z + b.radius) {
            return;
        }
        if !self.t.guard.as_ref().is_some_and(|g| g.covers(p.x, p.z, b.radius)) {
            self.t.guard = Some(self.terrain_guard(p.x, p.z, b.radius + GUARD_SPARE_M));
        }
        // Smooth with roads kept level: which samples are a road's, worked out once for the area round the brush
        let level_roads = b.shape == Shape::Smooth && self.t.keep_roads;
        if level_roads && !self.t.roads.as_ref().is_some_and(|r| r.covers(p.x, p.z, b.radius)) {
            self.t.roads = Some(self.road_samples(p.x, p.z, b.radius + GUARD_SPARE_M));
        }
        let (top, _) = land_limit();
        let g = self.t.guard.take().unwrap();
        let rs = if level_roads { self.t.roads.take() } else { None };
        let (ch, capped) = terrain::dab_roads(heights(), &b, p.x, p.z, self.t.start, dt, top, &|i| g.weight(i), &|i| rs.as_ref().and_then(|r| r.get(i)));
        self.t.guard = Some(g);
        if rs.is_some() {
            self.t.roads = rs;
        }
        self.put_heights(&ch);
        if capped {
            self.t.capped = true;
            self.say(limit_text(), ORANGE);
        }
        if unsafe { GetTickCount() }.wrapping_sub(self.t.follow_ms) >= FOLLOW_EVERY_MS {
            self.terrain_meshes();
        }
    }

    pub fn terrain_release(&mut self) {
        if !self.t.held {
            return;
        }
        self.t.held = false;
        self.terrain_commit("Shaped");
    }

    /// Level road (player 2026-11-22, modal "2 clicks on the road"): the first click marks where the stretch starts (kept in pts /
    /// ys, so Esc and a tool change drop it like any line), the second where it ends; then the land under that stretch of the road
    /// becomes a road bed, read from the road's own centre and width (junction::road_line)
    fn level_road_click(&mut self, p: V3) {
        if self.pts.is_empty() {
            self.pts.push((p.x, p.z));
            self.t.ys.clear();
            self.t.ys.push(p.y);
            self.say("Level road: now click further along the same road (past its end: to the end). Esc cancels".into(), YELLOW);
            return;
        }
        let a = (self.pts[0].0, self.t.ys.first().copied().unwrap_or(p.y), self.pts[0].1);
        let b = (p.x, p.y, p.z);
        self.pts.clear();
        self.t.ys.clear();
        self.snapped.clear();
        let g = 400.0;
        let parts = junction::parts_in((a.0.min(b.0) - g, a.2.min(b.2) - g, a.0.max(b.0) + g, a.2.max(b.2) + g));
        let meshes = match self.junction_meshes(&parts) {
            Ok(m) => m,
            Err(s) => {
                self.say(format!("Level road: nothing changed, {s}"), RED);
                return;
            }
        };
        let (line, half) = match junction::road_line(&meshes, a, b) {
            Ok(l) => l,
            Err(s) => {
                self.say(format!("Level road: {s}"), ORANGE);
                return;
            }
        };
        self.bed_under(&line, half, "Road levelled");
    }

    /// The land under a road's centre `line` (half width `half`) becomes a road bed (terrain::road_bed with the two bed sliders), as
    /// ONE terrain step with everything on the land following it (roads, paint, sidewalks, AI lines, objects, plants), like any
    /// stroke. True if a step was pushed (false: nothing to change, or the map round it is not loaded: the message says which)
    pub(super) fn bed_under(&mut self, line: &[(f32, f32)], half: f32, what: &str) -> bool {
        if line.len() < 2 {
            return false;
        }
        let (mut x0, mut z0, mut x1, mut z1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in line {
            x0 = x0.min(p.0);
            z0 = z0.min(p.1);
            x1 = x1.max(p.0);
            z1 = z1.max(p.1);
        }
        let side = half + terrain::BED_SHOULDER_M + self.t.bed_fade;
        if !self.terrain_ready(x0 - side, z0 - side, x1 + side, z1 + side) {
            return false;
        }
        let reach = (x1 - x0).hypot(z1 - z0) * 0.5 + side;
        let g = self.terrain_guard((x0 + x1) * 0.5, (z0 + z1) * 0.5, reach);
        self.t.stroke.clear();
        self.t.base.clear();
        self.t.area = None;
        self.t.failed = 0;
        let (top, _) = land_limit();
        let (ch, capped) = terrain::road_bed_side(heights(), line, half, self.t.bed_fade, self.t.bed_along, water(), top, &|i| g.weight(i), self.t.bed_side);
        self.t.capped = capped;
        self.put_heights(&ch);
        let n = self.undo.len();
        self.terrain_commit(what);
        self.undo.len() > n
    }

    /// a ramp or path is complete
    pub fn terrain_finish(&mut self) {
        if self.t.b.shape == Shape::LevelRoad {
            self.say("Level road: click a second point further along the same road".into(), YELLOW);
            return;
        }
        let pts = core::mem::take(&mut self.pts);
        self.snapped.clear();
        let mut ys = core::mem::take(&mut self.t.ys);
        ys.truncate(pts.len());
        if pts.len() < 2 {
            self.say("Needs two points".into(), GREY);
            return;
        }
        let line: Vec<(f32, f32, f32)> = if self.t.b.shape == Shape::Path { smooth_path(&pts, &ys) } else { pts.iter().zip(&ys).map(|(p, y)| (p.0, p.1, *y)).collect() };
        let (mut x0, mut z0, mut x1, mut z1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &line {
            x0 = x0.min(p.0);
            z0 = z0.min(p.1);
            x1 = x1.max(p.0);
            z1 = z1.max(p.1);
        }
        let half = self.t.b.radius;
        let fade = half * 0.75;
        if !self.terrain_ready(x0 - half - fade, z0 - half - fade, x1 + half + fade, z1 + half + fade) {
            return;
        }
        let reach = ((x1 - x0).hypot(z1 - z0)) * 0.5 + half + fade;
        let g = self.terrain_guard((x0 + x1) * 0.5, (z0 + z1) * 0.5, reach);
        self.t.stroke.clear();
        self.t.base.clear();
        self.t.area = None;
        self.t.failed = 0;
        let (top, _) = land_limit();
        let (ch, capped) = terrain::band(heights(), &line, half, fade, self.t.b.edge, top, &|i| g.weight(i));
        self.t.capped = capped;
        self.put_heights(&ch);
        self.terrain_commit(if self.t.b.shape == Shape::Path { "Path made" } else { "Ramp made" });
    }

    /// the stroke is done: the roads follow exactly once more, what stands on the land follows it, and it all becomes one undo step
    fn terrain_commit(&mut self, what: &str) {
        self.terrain_meshes();
        let base = core::mem::take(&mut self.t.base);
        let meshes = self.meshes_settle(base);
        let stroke = core::mem::take(&mut self.t.stroke);
        let capped = core::mem::take(&mut self.t.capped);
        let failed = core::mem::take(&mut self.t.failed);
        self.t.area = None;
        self.t.guard = None;
        let h = heights();
        let ground: Vec<(u32, f32, f32)> = stroke.into_iter().map(|(i, old)| (i, old, h[i as usize])).filter(|g| g.1 != g.2).collect();
        if ground.is_empty() {
            if capped {
                self.say(limit_text(), ORANGE);
            } else if self.t.keep_bridges {
                self.say("Nothing changed: the land under bridge decks is kept (B: shape it too)".into(), GREY);
            } else {
                self.say("Nothing changed".into(), GREY);
            }
            return;
        }
        let (route, objs) = self.terrain_follow(&ground);
        let roads = meshes.len();
        let n = (ground.len(), route.changes.len(), objs.len());
        self.undo.push(Step::Terrain(TerrainOp { ground, route, objs, meshes }));
        self.redo.clear();
        let mut s = format!("{what}: {} ground points; {roads} road meshes, {} AI line cells and {} objects followed", n.0, n.1, n.2);
        let mut col = GREEN;
        if failed > 0 {
            s += &format!(" ({failed} road redraws failed: they show after a save and reload)");
            col = ORANGE;
        }
        if capped {
            s = format!("{}. {s}", limit_text());
            col = ORANGE;
        }
        self.say(s, col);
    }

    fn terrain_follow(&mut self, ground: &[(u32, f32, f32)]) -> (Edit, Vec<ObjOp>) {
        let new = heights().to_vec();
        let mut old = new.clone();
        let (mut x0, mut z0, mut x1, mut z1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut cells = Vec::with_capacity(ground.len());
        for &(i, o, _) in ground {
            old[i as usize] = o;
            let (x, z) = terrain::pos(i as usize);
            x0 = x0.min(x);
            z0 = z0.min(z);
            x1 = x1.max(x);
            z1 = z1.max(z);
            cells.push(i);
        }
        // AI lines: the cells round every moved sample keep their height above the land - street surface (2), road (3) and walk (4)
        // cells alike - except a line on a bridge deck, or on a slab over water: such a cell sits far over the land (a shipped deck
        // line 16 to 24 m, every other shipped cell within 0.34 m of it) and must not move with it
        let g = grid();
        let mut e = Edit::default();
        let mut seen = std::collections::BTreeSet::new();
        for &(i, _, _) in ground {
            let (r, c) = (i as usize / terrain::SIDE, i as usize % terrain::SIDE);
            for rr in r.saturating_sub(1)..=(r + 1).min(terrain::SIDE - 1) {
                for cc in c.saturating_sub(1)..=(c + 1).min(terrain::SIDE - 1) {
                    let j = rr * terrain::SIDE + cc;
                    if !seen.insert(j) || !matches!(g.kind(j), KIND_SURFACE | KIND_ROAD | KIND_WALK) {
                        continue;
                    }
                    let (x, y, z) = g.point(j);
                    if bridgetool::on_deck(x, z) || y > terrain::height(&old, x, z) + DECK_CELL_M {
                        continue;
                    }
                    // the cell keeps its height over the land - but never ends up UNDER it (a cell already too low stayed too
                    // low before 2026-11-14: a car spawned there is born inside the hill)
                    let ny = follow_y(y, terrain::lift_at(&old, &new, x, z), terrain::height(&new, x, z));
                    if (ny - y).abs() > 0.001 {
                        e.changes.push(g.set_y(j, ny));
                    }
                }
            }
        }
        if !e.changes.is_empty() {
            self.note(&e, false);
        }
        let objs = if self.obj_ready() { self.objects_follow(&old, &new, (x0 - 4.0, z0 - 4.0, x1 + 4.0, z1 + 4.0)) } else { Vec::new() };
        self.ground_moved(&cells);
        (e, objs)
    }

    pub fn replay_terrain(&mut self, op: &TerrainOp, undo: bool) {
        let h = heights();
        let mut cells = Vec::with_capacity(op.ground.len());
        for &(i, old, new) in &op.ground {
            h[i as usize] = if undo { old } else { new };
            cells.push(i);
        }
        roadtool::refresh_terrain(&cells);
        self.r.ground_dirty = true;
        self.replay_meshes(&op.meshes, undo);
        grid().replay(&op.route, undo);
        self.note(&op.route, undo);
        let list: Vec<&ObjOp> = if undo { op.objs.iter().rev().collect() } else { op.objs.iter().collect() };
        for o in list {
            self.replay_obj(o, undo);
        }
        self.ground_moved(&cells);
    }

    pub fn terrain_key(&mut self, vk: u32, repeat: bool) -> bool {
        let (top, _) = land_limit();
        let b = &mut self.t.b;
        let fine = shift();
        match vk {
            0x52 if !repeat => {
                let all = Shape::ALL;
                let k = all.iter().position(|s| *s == b.shape).unwrap_or(0);
                b.shape = all[if fine { (k + all.len() - 1) % all.len() } else { (k + 1) % all.len() }];
                self.pts.clear();
                self.t.ys.clear();
                let s = format!("Terrain: {}", self.t.b.shape.name());
                self.say(s, YELLOW);
            }
            0x56 if !repeat => {
                b.edge = match b.edge {
                    Edge::Soft => Edge::Linear,
                    Edge::Linear => Edge::Hard,
                    Edge::Hard => Edge::Soft,
                };
                let s = format!("Edge: {}", self.t.b.edge.name());
                self.say(s, YELLOW);
            }
            VK_OEM_4 | VK_OEM_6 => {
                b.radius = (b.radius + if vk == VK_OEM_6 { 2.0 } else { -2.0 }).clamp(SIZE_MIN, SIZE_MAX);
                let s = format!("Size {:.0} m", self.t.b.radius);
                self.say(s, YELLOW);
            }
            0x4B | 0x4C => {
                b.strength = (b.strength + if vk == 0x4C { 0.05 } else { -0.05 }).clamp(0.05, 1.0);
                let s = format!("Strength {:.0} %", self.t.b.strength * 100.0);
                self.say(s, YELLOW);
            }
            VK_PRIOR | VK_NEXT => {
                let d = if vk == VK_PRIOR { 1.0 } else { -1.0 } * if fine { 0.1 } else { 1.0 };
                let mut at_top = false;
                match b.shape {
                    Shape::SetHeight => {
                        at_top = d > 0.0 && b.level + d > top;
                        b.level = (b.level + d).clamp(terrain::H_MIN, top);
                    }
                    Shape::Cliff => b.cliff = (b.cliff + d).clamp(-60.0, 60.0),
                    Shape::Terrace => b.step = (b.step + d * 0.5).clamp(0.5, 20.0),
                    Shape::Ramp | Shape::Path => {
                        let n = self.pts.len().min(self.t.ys.len());
                        if n > 0 {
                            at_top = d > 0.0 && self.t.ys[n - 1] + d * 0.5 > top;
                            self.t.ys[n - 1] = (self.t.ys[n - 1] + d * 0.5).clamp(terrain::H_MIN, top);
                        }
                    }
                    _ => return false,
                }
                if at_top {
                    self.say(limit_text(), ORANGE);
                } else {
                    let s = self.terrain_value();
                    self.say(s, YELLOW);
                }
            }
            0x43 if !repeat && b.shape == Shape::LevelRoad => {
                self.toggle_bed_side();
            }
            0x43 if !repeat && b.shape == Shape::Smooth => {
                self.t.keep_roads = !self.t.keep_roads;
                self.t.roads = None;
                self.say(
                    if self.t.keep_roads {
                        "Roads kept level: their land is smoothed along them only, never toward a cliff beside them. C: smooth them like land"
                    } else {
                        "Roads smoothed like any land (they can lean toward what is beside them). C: keep them level"
                    }
                    .into(),
                    YELLOW,
                );
            }
            0x42 if !repeat => {
                self.t.keep_bridges = !self.t.keep_bridges;
                self.t.guard = None;
                self.say(if self.t.keep_bridges { "The land under bridge decks is kept. B: shape it too" } else { "The land under bridge decks is shaped too (fence bridges). The decks stay where they are. B: keep it" }.into(), YELLOW);
            }
            0x50 if !repeat => {
                let Some(p) = self.hit else { return true };
                b.level = terrain::height(heights(), p.x, p.z);
                b.shape = Shape::SetHeight;
                let s = format!("Set height: {:.1} m, taken from the ground", self.t.b.level);
                self.say(s, YELLOW);
            }
            _ => return false,
        }
        true
    }

    fn terrain_value(&self) -> String {
        let b = &self.t.b;
        match b.shape {
            Shape::SetHeight => format!("Height {:.1} m    PgUp PgDn    P take it from the ground", b.level),
            Shape::Cliff => format!("Cliff {:+.1} m    PgUp PgDn    Shift: the other way", b.cliff),
            Shape::Terrace => format!("Steps {:.1} m    PgUp PgDn", b.step),
            Shape::Ramp | Shape::Path => match self.t.ys.last() {
                Some(y) if !self.pts.is_empty() => format!("This point at {y:.1} m    PgUp PgDn"),
                _ => "Click the points    PgUp PgDn: a point's height".into(),
            },
            Shape::LevelRoad if self.pts.is_empty() => "Click the road where the stretch starts".into(),
            Shape::LevelRoad => "Now click further along the same road    Esc cancels".into(),
            Shape::Raise | Shape::Lower => "Hold left mouse    Shift: the other way".into(),
            _ => "Hold left mouse".into(),
        }
    }

    pub fn terrain_panel(&self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {
        let b = &self.t.b;
        if b.shape == Shape::LevelRoad {
            y = para(hud, x, y, "Two clicks on a road: the land under that stretch is made level across the road and smooth along it", WHITE, line);
            y = para(hud, x, y, &format!("Shape: {}    R change", b.shape.name()), YELLOW, line);
            y = para(hud, x, y, &format!("Side blend {:.0} m    Smooth along {:.0} m    (sliders, shared with tool 1 Flatten)", self.t.bed_fade, self.t.bed_along), YELLOW, line);
            let side = if self.t.bed_side == terrain::BedSide::Carry { "Side: Carry - cliffs beside the road keep their shape    C pull" } else { "Side: Pull - banks cut and filled to the road    C carry" };
            y = para(hud, x, y, side, YELLOW, line);
            y = para(hud, x, y, &self.terrain_value(), YELLOW, line);
            y = para(hud, x, y, "Width and centre come from the road itself. Its ends keep their height, so it still meets what it joins. Never fills water.", GREY, line);
            y = para(hud, x, y, if self.t.keep_bridges { "Land under bridges: kept    B shape it" } else { "Land under bridges: shaped too    B keep it" }, YELLOW, line);
            return y;
        }
        let how = if b.shape.by_points() { "Left click: add point    Right click: finish" } else { "Hold left mouse: shape the land" };
        y = para(hud, x, y, how, WHITE, line);
        y = para(hud, x, y, &format!("Shape: {}    R change    V edge: {}", b.shape.name(), b.edge.name()), YELLOW, line);
        let size = if b.shape.by_points() { "Width" } else { "Size" };
        y = para(hud, x, y, &format!("{size} {:.0} m  [ ]    Strength {:.0} %  K L", b.radius, b.strength * 100.0), YELLOW, line);
        y = para(hud, x, y, &self.terrain_value(), YELLOW, line);
        if b.shape == Shape::Smooth {
            let s = if self.t.keep_roads { "Roads kept level: smoothed along, never toward a cliff beside them    C like land" } else { "Roads smoothed like land (they can lean)    C keep level" };
            y = para(hud, x, y, s, YELLOW, line);
        }
        y = para(hud, x, y, "Roads, paint, sidewalks, AI lines, plants and objects follow. Bridge decks stay.", GREY, line);
        y = para(hud, x, y, if self.t.keep_bridges { "Land under bridges: kept    B shape it" } else { "Land under bridges: shaped too    B keep it" }, YELLOW, line);
        let (top, tall) = land_limit();
        let limit = if tall { format!("Highest land {top:.0} m (Tall land is on)") } else { format!("Highest land {top:.0} m (Tall land in RE Control Panel: more)") };
        y = para(hud, x, y, &limit, GREY, line);
        y
    }

    pub fn terrain_draw3d(&self) {
        let b = &self.t.b;
        let col = match b.shape {
            Shape::Lower => ORANGE,
            Shape::Cliff | Shape::Terrace => RED,
            Shape::Smooth | Shape::Erode => BLUE,
            _ => GREEN,
        };
        if b.shape.by_points() {
            let n = self.pts.len().min(self.t.ys.len());
            let mut prev: Option<V3> = None;
            for k in 0..n {
                let (p, y) = (self.pts[k], self.t.ys[k]);
                let q = v3(p.0, y, p.1);
                ring(p, 1.5, WHITE);
                line3(v3(p.0, top(p.0, p.1), p.1), q, WHITE);
                if let Some(a) = prev {
                    line3(a, q, col);
                }
                prev = Some(q);
            }
            if let Some(t) = self.hit {
                if let Some(a) = prev {
                    line3(a, v3(t.x, t.y, t.z), GREY);
                }
                let mut s: Vec<(f32, f32)> = self.pts[..n].to_vec();
                s.push((t.x, t.z));
                if s.len() >= 2 && b.shape != Shape::LevelRoad {
                    let s = crate::roadmesh::resample(&if b.shape == Shape::Path { crate::roadmesh::smooth(&s) } else { s }, 8.0);
                    for off in [-b.radius, b.radius] {
                        for w in crate::roadmesh::parallel(&s, off).windows(2) {
                            ground_line(w[0], w[1], col);
                        }
                    }
                    for off in [-b.radius * 1.75, b.radius * 1.75] {
                        for w in crate::roadmesh::parallel(&s, off).windows(2) {
                            ground_line(w[0], w[1], GREY);
                        }
                    }
                }
                ring((t.x, t.z), 1.2, col);
            }
            return;
        }
        if let Some(p) = self.hit {
            ring((p.x, p.z), b.radius, col);
            if b.edge != Edge::Hard {
                ring((p.x, p.z), b.radius * 0.5, GREY);
            }
        }
    }
}

/// an AI cell this far over the land (before the stroke) is on a deck or a slab, not on the land
const DECK_CELL_M: f32 = 1.0;

/// an AI line cell at `y` after the land under it moved by `lift`: it moves with the land, and is never under the new ground
/// (`ground`) + GROUND_LIFT
fn follow_y(y: f32, lift: f32, ground: f32) -> f32 {
    (y + lift).max(ground + crate::grid::GROUND_LIFT)
}

/// a path through the clicked points, rounded like a road, its height blending from point to point by distance along it
fn smooth_path(pts: &[(f32, f32)], ys: &[f32]) -> Vec<(f32, f32, f32)> {
    let s = crate::roadmesh::resample(&crate::roadmesh::smooth(pts), PATH_STEP_M);
    let mut along = vec![0.0f32];
    for w in pts.windows(2) {
        along.push(along.last().unwrap() + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    let total_in = *along.last().unwrap();
    let mut done = vec![0.0f32];
    for w in s.windows(2) {
        done.push(done.last().unwrap() + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    let total_out = done.last().copied().unwrap_or(0.0).max(1e-3);
    s.iter()
        .zip(&done)
        .map(|(p, d)| {
            let at = d / total_out * total_in;
            let k = along.windows(2).position(|w| at <= w[1]).unwrap_or(along.len().saturating_sub(2));
            let seg = (along[k + 1] - along[k]).max(1e-3);
            let t = ((at - along[k]) / seg).clamp(0.0, 1.0);
            (p.0, p.1, ys[k] + (ys[k + 1] - ys[k]) * t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::follow_y;

    #[test]
    fn a_line_cell_follows_the_land_but_never_under_it() {
        // on the land (0.1 over 20): raised 3 m -> 0.1 over 23
        assert!((follow_y(20.1, 3.0, 23.0) - 23.1).abs() < 1e-4);
        // a ramp cell 0.8 over the land keeps its 0.8
        assert!((follow_y(20.8, -2.0, 18.0) - 18.8).abs() < 1e-4);
        // already 1.65 m under (the player's map, 2026-11-14), the land raised 1 m more: up to 0.1 over the new land
        assert!((follow_y(18.35, 1.0, 21.0) - 21.1).abs() < 1e-4);
        // the land did not move under a buried cell: it still comes up
        assert!((follow_y(18.35, 0.0, 20.0) - 20.1).abs() < 1e-4);
    }
}
