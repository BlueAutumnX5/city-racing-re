//! Road surfaces, live. A part's meshes are built once by the game into D3D buffers (0x00428ca0, called from 0x00431d90, which then
//! frees its copies), so the editor keeps its own copy of each mesh it touches, read from World.pak, and has the game's own builder
//! make new buffers. Roads + lane paint + sidewalks: part+0x2C4 / +0x2DC / +0x2F4, each verts, indices, VB, IB, vertex count, triangles.
//! A part's mesh that ends up empty leaves the archive: the loader skips a missing file, but it could not build an empty mesh.

use super::*;
use crate::junction;
use crate::objfile;
use crate::roadmesh::{self, Mesh, Style};
use std::collections::BTreeMap;

const PART_TABLE: u32 = MAP + 0x158;
const FILES: [(&str, u32); 3] = [("Roads.msh", 0x2C4), ("RoadsSectoring.msh", 0x2DC), ("SideWalks.msh", 0x2F4)];
const ROADS: usize = 0;
const PAINT: usize = 1;
const SIDEWALKS: usize = 2;
const F_VB: u32 = 8;
const F_IB: u32 = 12;
const F_VERTS: u32 = 16;
const F_TRIS: u32 = 20;
const WIDTH_STEP: f32 = 1.0;
const WIDTH_ASPHALT: f32 = 17.0; // the median of the shipped map's asphalt
const WIDTH_DIRT: f32 = 12.0;
const WIDTH_WALK: f32 = 3.0;
const PARTS: usize = objfile::PARTS as usize;
const TERRAIN_VB: u32 = MAP + 0x128; // one buffer for all land, 44-byte vertices, filled from AltitudeMap at load
const VB_LOCK: usize = 11;
const VB_UNLOCK: usize = 12;
const VB_DESC: usize = 13;
const ALTITUDE: &str = "Data/Landscape/AltitudeMap.dat";
const PLACEMAP: &str = "Data/Landscape/StaticObjectsPlaceMap.dat";
const CELLS: u32 = 360_000;
const SURFACE_LAYERS: usize = 3;
const MATCH_REACH_M: f32 = 60.0;

type Build = extern "thiscall" fn(u32, *const u8, u32, *const u8, u32, *mut u32, *mut u32);
type Release = extern "system" fn(u32) -> u32;
type VbLock = extern "system" fn(u32, u32, u32, *mut *mut u8, u32) -> i32;
type VbUnlock = extern "system" fn(u32) -> i32;
type VbDesc = extern "system" fn(u32, *mut [u32; 6]) -> i32;

fn rd(a: u32) -> u32 {
    unsafe { (a as usize as *const u32).read_unaligned() }
}

fn wr(a: u32, v: u32) {
    unsafe { (a as usize as *mut u32).write_unaligned(v) }
}

fn file_name(key: (usize, usize)) -> String {
    format!("Data/Landscape/{:02}_{:02}/{}", key.0 % PARTS, key.0 / PARTS, FILES[key.1].0)
}

/// the map parts a box (x0, z0, x1, z1) reaches into, as part numbers (zz * PARTS + xx)
fn parts_in(area: (f32, f32, f32, f32)) -> Vec<usize> {
    let (c0, r0) = objfile::part_of(area.0, area.3);
    let (c1, r1) = objfile::part_of(area.2, area.1);
    (r0..=r1).flat_map(|zz| (c0..=c1).map(move |xx| (zz * objfile::PARTS + xx) as usize)).collect()
}

fn com_fn(com: u32, slot: usize) -> usize {
    unsafe { ((rd(com) as usize + slot * 4) as *const usize).read_unaligned() }
}

/// the land's vertices round these height cells follow the height grid again, with the normal the game itself gives them. Every other
/// vertex keeps what the game wrote, and putting a height back puts the vertex back exactly.
pub fn refresh_terrain(cells: &[u32]) {
    // the physics land first (wheels, traffic, people, the camera): every height write in the editor ends here
    physics::sync(cells);
    physics::wake(cells);
    let vb = rd(TERRAIN_VB);
    if vb == 0 {
        return;
    }
    let desc: VbDesc = unsafe { transmute(com_fn(vb, VB_DESC)) };
    let lock: VbLock = unsafe { transmute(com_fn(vb, VB_LOCK)) };
    let unlock: VbUnlock = unsafe { transmute(com_fn(vb, VB_UNLOCK)) };
    let mut d = [0u32; 6];
    desc(vb, &mut d);
    let mut bits: *mut u8 = core::ptr::null_mut();
    if lock(vb, 0, 0, &mut bits, 0) != 0 {
        return;
    }
    let h = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) };
    let total = (d[4] / roadmesh::STRIDE as u32) as usize;
    let (moved, lit) = roadmesh::land_touched(cells);
    if total == roadmesh::LAND_SIDE * roadmesh::LAND_SIDE {
        unsafe {
            for i in moved {
                (bits.add(i * roadmesh::STRIDE) as *mut f32).add(1).write_unaligned(roadmesh::land_y(h, i));
            }
            for i in lit {
                let v = bits.add(i * roadmesh::STRIDE) as *mut f32;
                let n = roadmesh::land_normal(h, i);
                v.add(3).write_unaligned(n[0]);
                v.add(4).write_unaligned(n[1]);
                v.add(5).write_unaligned(n[2]);
            }
        }
    }
    unlock(vb);
}

fn release(com: u32) {
    if com != 0 {
        let vt = rd(com) as usize;
        let f: Release = unsafe { transmute(((vt + 2 * 4) as *const usize).read_unaligned()) };
        f(com);
    }
}

#[derive(Default)]
pub struct RoadOp {
    changes: Vec<((usize, usize), Mesh, Mesh)>,
    ground: Vec<(u32, f32, f32)>,
    cleared: Vec<(u32, u8)>, // plants off these cells, with what grew there
}

impl RoadOp {
    /// how many meshes this step changes
    pub fn meshes(&self) -> usize {
        self.changes.len()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Surface {
    LineDirt,
    LineCity,
    Match,
    Asphalt,
    Dirt,
    /// lane paint placed by hand (player 2026-11-27 list item 4): a white or yellow stripe along the points, on the road there
    StripeWhite,
    StripeYellow,
}

impl Surface {
    pub fn line_only(self) -> bool {
        matches!(self, Surface::LineDirt | Surface::LineCity)
    }

    pub fn is_stripe(self) -> bool {
        matches!(self, Surface::StripeWhite | Surface::StripeYellow)
    }

    pub fn is_dirt(self) -> bool {
        matches!(self, Surface::LineDirt | Surface::Dirt)
    }
}

/// what the tool 3 brush does
#[derive(Clone, Copy, PartialEq)]
pub enum EraseMode {
    Lines,
    Surfaces,
    Reread,
    /// lane paint only (white and yellow lines, shipped ones too), cut exactly at the brush's rim: junctions cleaned by hand
    Paint,
    /// Cut road (player 2026-11-19): click a road, click further along: only that road's piece between goes, cut straight
    Cut,
    /// Restore shipped road (player 2026-11-22): the brush puts the factory road surface and its lane paint back where an earlier
    /// stroke erased it (roadmesh::restore_shipped, junction::restore_paint); the player's own roads are never touched
    Restore,
}

impl EraseMode {
    pub fn next(self) -> Self {
        match self {
            EraseMode::Lines => EraseMode::Surfaces,
            EraseMode::Surfaces => EraseMode::Reread,
            EraseMode::Reread => EraseMode::Paint,
            EraseMode::Paint => EraseMode::Cut,
            EraseMode::Cut => EraseMode::Restore,
            EraseMode::Restore => EraseMode::Lines,
        }
    }

    pub fn say(self) -> &'static str {
        match self {
            EraseMode::Lines => "Eraser takes lines only",
            EraseMode::Surfaces => "Eraser takes lines and road surfaces",
            EraseMode::Reread => "Brush re-reads the road under a line: the line stays",
            EraseMode::Paint => "Eraser takes lane paint only: white and yellow lines, the road and AI lines stay",
            EraseMode::Cut => "Cut road: click a road where the cut goes, then where the piece ends",
            EraseMode::Restore => "Restore brush: the shipped road surface and its lines come back as the factory made them. Your own roads stay",
        }
    }

    pub fn panel(self) -> &'static str {
        match self {
            EraseMode::Lines => "Erases: lines only    R change",
            EraseMode::Surfaces => "Erases: lines and road surfaces    R change",
            EraseMode::Reread => "Re-reads the road type under lines    R change",
            EraseMode::Paint => "Erases: lane paint only (shipped roads' too)    R change",
            EraseMode::Cut => "Cut road: click, click further along - the piece between goes    R change",
            EraseMode::Restore => "Restores: shipped road surface, its lines and sidewalks, whole factory pieces under the brush (AI lines: tool 9)    R change",
        }
    }
}

pub struct RoadTool {
    cache: BTreeMap<(usize, usize), Mesh>,
    pub dirty: BTreeSet<(usize, usize)>,
    pub surface: Surface,
    pub with_line: bool,
    pub walk_paint: bool,
    pub walk_w: f32,
    pub solid_on_water: bool,
    /// stripes by hand: width (m) and solid / dashed (U)
    pub stripe_w: f32,
    pub stripe_dashed: bool,
    /// G (player 2026-11-22, list item 5): Ground: Follow (false: the road lies on the land as it is, nothing else changes) or
    /// Flatten (a road bed is made first - terrain::road_bed - and the road laid on it, one undo step)
    pub flatten: bool,
    pub last_asphalt: bool,
    pub asphalt_w: f32,
    pub dirt_w: f32,
    pub erase_mode: EraseMode,
    stroke: RoadOp,
    backed_up: bool,
    pub ground_dirty: bool,
    /// what the junction pass did to the last road placed, for the message
    pub junction_note: String,
    /// counts mesh uploads, so the road end list below knows when to look again
    rev: u32,
    /// (rev, part, placed road ends round that part) for tool 1's end snap
    ends: (u32, usize, Vec<(f32, f32)>),
    /// the factory's Roads + lane paint meshes, read when Restore lines first needs them (crate::grid::FACTORY_DATA)
    factory: BTreeMap<(usize, usize), Mesh>,
    /// the factory land, for the same (shared: tool 8 reads it about ten times a second while the mouse is held)
    factory_land: std::rc::Rc<Vec<f32>>,
    /// the eraser stroke's dab centres so far, and each mesh's opacities from before the stroke faded them (roadmesh::erase_soft)
    erase_dabs: Vec<(f32, f32)>,
    erase_orig: BTreeMap<(usize, usize), BTreeMap<(i32, i32, i32), u32>>,
    /// the restore brush's stroke so far: factory road triangles, lane paint pieces and sidewalk triangles put back
    pub restored: (usize, usize, usize),
}

impl Default for RoadTool {
    fn default() -> Self {
        RoadTool {
            cache: BTreeMap::new(),
            dirty: BTreeSet::new(),
            surface: Surface::Match,
            with_line: false, // AI paths are the player's own work now (player 2026-11-08)
            walk_paint: true,
            walk_w: WIDTH_WALK,
            solid_on_water: false,
            stripe_w: roadmesh::LINE_WHITE,
            stripe_dashed: false,
            flatten: false,
            last_asphalt: true,
            asphalt_w: WIDTH_ASPHALT,
            dirt_w: WIDTH_DIRT,
            erase_mode: EraseMode::Lines,
            stroke: RoadOp::default(),
            backed_up: false,
            ground_dirty: false,
            junction_note: String::new(),
            rev: 0,
            ends: (u32::MAX, usize::MAX, Vec::new()),
            factory: BTreeMap::new(),
            factory_land: std::rc::Rc::new(Vec::new()),
            erase_dabs: Vec::new(),
            erase_orig: BTreeMap::new(),
            restored: (0, 0, 0),
        }
    }
}

impl RoadTool {
    pub fn unsaved(&self) -> bool {
        !self.dirty.is_empty() || self.ground_dirty
    }

    pub fn width(&self) -> f32 {
        if self.surface.is_stripe() {
            self.stripe_w
        } else if self.surface.is_dirt() {
            self.dirt_w
        } else {
            self.asphalt_w
        }
    }

    pub fn surface_name(&self) -> String {
        match self.surface {
            Surface::LineDirt => format!("AI line only, dirt, road shown {:.0} m", self.dirt_w),
            Surface::LineCity => format!("AI line only, city, road shown {:.0} m", self.asphalt_w),
            Surface::Match => format!("road matching its neighbours {:.0} m", self.asphalt_w),
            Surface::Asphalt => format!("asphalt road {:.0} m", self.asphalt_w),
            Surface::Dirt => format!("dirt road {:.0} m", self.dirt_w),
            Surface::StripeWhite | Surface::StripeYellow => format!(
                "{} stripe {:.2} m, {}",
                if self.surface == Surface::StripeWhite { "white" } else { "yellow" },
                self.stripe_w,
                if self.stripe_dashed { "dashed" } else { "solid" }
            ),
        }
    }

    pub fn walk_name(&self) -> String {
        if self.walk_paint {
            format!("sidewalk {:.0} m", self.walk_w)
        } else {
            "AI line only".to_string()
        }
    }

    pub fn widen_walk(&mut self, up: bool) {
        self.walk_w = (self.walk_w + if up { WIDTH_STEP } else { -WIDTH_STEP }).clamp(roadmesh::WALK_MIN, roadmesh::WALK_MAX);
    }

    pub fn cycle(&mut self) {
        self.surface = match self.surface {
            Surface::LineDirt => Surface::LineCity,
            Surface::LineCity => Surface::Match,
            Surface::Match => Surface::Asphalt,
            Surface::Asphalt => Surface::Dirt,
            Surface::Dirt => Surface::StripeWhite,
            Surface::StripeWhite => Surface::StripeYellow,
            Surface::StripeYellow => Surface::LineDirt,
        };
    }

    pub fn widen(&mut self, up: bool) {
        if self.surface.is_stripe() {
            self.stripe_w = (self.stripe_w + if up { 0.05 } else { -0.05 }).clamp(junction::STRIPE_W_MIN, junction::STRIPE_W_MAX);
            return;
        }
        let d = if up { WIDTH_STEP } else { -WIDTH_STEP };
        let w = if self.surface.is_dirt() { &mut self.dirt_w } else { &mut self.asphalt_w };
        *w = (*w + d).clamp(roadmesh::WIDTH_MIN, roadmesh::WIDTH_MAX);
    }
}

impl Ed {
    fn mesh(&mut self, key: (usize, usize)) -> Result<&mut Mesh, String> {
        if !self.r.cache.contains_key(&key) {
            let dir = game_dir().join("Data");
            let hdr = fs::read(dir.join("World.hdr")).map_err(|e| format!("World.hdr: {e}"))?;
            let m = match pak::find(&hdr, &file_name(key)) {
                None => Mesh::default(),
                Some((s, o)) => {
                    let mut f = fs::File::open(dir.join("World.pak")).map_err(|e| format!("World.pak: {e}"))?;
                    let mut b = vec![0; s as usize];
                    f.seek(SeekFrom::Start(o as u64)).map_err(|e| e.to_string())?;
                    f.read_exact(&mut b).map_err(|e| e.to_string())?;
                    Mesh::parse(&b).ok_or(format!("{} is not a road mesh", file_name(key)))?
                }
            };
            self.r.cache.insert(key, m);
        }
        Ok(self.r.cache.get_mut(&key).unwrap())
    }

    /// new buffers for one mesh of one part, the game's way. The old ones go only once the new ones exist.
    fn upload(&mut self, key: (usize, usize)) -> bool {
        self.r.rev = self.r.rev.wrapping_add(1);
        let p = rd(PART_TABLE + key.0 as u32 * 4) + FILES[key.1].1;
        if rd(p) != 0 {
            return false; // still waiting for its first build: too far away to have been seen
        }
        let Some(m) = self.r.cache.get(&key) else { return false };
        let (mut vb, mut ib) = (0u32, 0u32);
        if !m.t.is_empty() {
            let (v, i) = (m.verts_bytes(), m.index_bytes());
            let build: Build = unsafe { transmute(0x0042_8CA0usize) };
            build(p - FILES[key.1].1, v.as_ptr(), m.v.len() as u32, i.as_ptr(), m.t.len() as u32 * 3, &mut vb, &mut ib);
            if vb == 0 || ib == 0 {
                return false;
            }
        }
        let (old_v, old_i) = (rd(p + F_VB), rd(p + F_IB));
        wr(p + F_VB, vb);
        wr(p + F_IB, ib);
        wr(p + F_VERTS, m.v.len() as u32);
        wr(p + F_TRIS, m.t.len() as u32);
        release(old_v);
        release(old_i);
        true
    }

    /// put a road on the map along the points. None: nothing happened, and it said why.
    pub fn add_road(&mut self, pts: &[(f32, f32)]) -> Option<RoadOp> {
        let style = match self.r.surface {
            Surface::LineDirt | Surface::LineCity | Surface::StripeWhite | Surface::StripeYellow => return None,
            Surface::Match => {
                if !self.reserve_ramp() {
                    return None;
                }
                let (a, b) = (self.road_mix(pts[0]), self.road_mix(pts[pts.len() - 1]));
                match (a, b) {
                    (Some(a), Some(b)) => Style::Match(a, b),
                    (Some(v), None) | (None, Some(v)) => Style::Match(v, v),
                    (None, None) => Style::Match(255, 255),
                }
            }
            Surface::Asphalt => Style::Asphalt,
            Surface::Dirt => Style::Dirt,
        };
        // an end on a road of another look fades into it, the way shipped roads meet (player 2026-11-07: "mine can't")
        let style = match style {
            Style::Asphalt | Style::Dirt => {
                let base: u8 = if style == Style::Asphalt { 255 } else { 0 };
                let other = |m: (u8, f32)| (m.0 as i32 - base as i32).abs() >= 64;
                // roads lie on the ground: any level (NEG_INFINITY keeps every road mesh, as before)
                let a = self.road_under(pts[0].0, pts[0].1, f32::NEG_INFINITY).filter(|m| other(*m)).map(|m| m.0);
                let b = self.road_under(pts[pts.len() - 1].0, pts[pts.len() - 1].1, f32::NEG_INFINITY).filter(|m| other(*m)).map(|m| m.0);
                if (a.is_some() || b.is_some()) && self.reserve_ramp() {
                    Style::Fade(base, a, b)
                } else {
                    style
                }
            }
            s => s,
        };
        if style == Style::Asphalt && !self.reserve_asphalt() {
            return None;
        }
        self.r.last_asphalt = match style {
            Style::Asphalt => true,
            Style::Dirt => false,
            Style::Match(a, b) => a as u32 + b as u32 >= 255,
            Style::Fade(base, ..) => base >= 128,
        };
        let width = self.r.width();
        // player 2026-11-08: placing a road changes NOTHING else - no ground smoothing, no grass cleared. "I want Real
        // World Editor that doesn't have any assists ... I CAN REMOVE MYSELF!"
        // The junction pass (inv_junction, player 2026-11-12 "like the stock city") is no assist on the land: it only shapes the
        // new road where it meets roads, cuts lane paint back at the junction (other roads' too, shipped paint included) and
        // splices the end row of a placed road the new one goes on from. All of it is in this one undo step.
        self.r.junction_note.clear();
        let solid = self.r.solid_on_water;
        let mut height = |x: f32, z: f32| if solid { bridgetool::road_bed(x, z) } else { sample(HEIGHTS as usize as *const f32, x, z) };
        let mut meshes = match self.junction_meshes(&junction::parts_near_line(pts, junction::LOAD_MARGIN_M)) {
            Ok(m) => m,
            Err(s) => {
                self.say(format!("Road not placed: {s}"), RED);
                return None;
            }
        };
        let plan = junction::plan(pts, &meshes, &mut height);
        let mut style = if plan.reversed { roadmesh::turned(style) } else { style };
        // going on from a placed road of another look: the new road starts in that look and fades to its own
        if let Some(look) = plan.join_mix() {
            if let Some(s) = roadmesh::starting_from(style, look) {
                if !matches!(s, Style::Match(..)) && !matches!(style, Style::Fade(..) | Style::Match(..)) && !self.reserve_ramp() {
                    return None;
                }
                style = s;
            }
        }
        let land = |x: f32, z: f32| roadmesh::land_at(unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) }, x, z);
        let laid = junction::lay(&plan, style, width, &mut height, &|x, z| bridgetool::on_deck(x, z), &|x, z| !solid && bridgetool::open_water(x, z), &land, &mut meshes);
        if laid.missing {
            self.say("Road not placed: a part of the map round it could not be read".into(), RED);
            return None;
        }
        let op = self.junction_commit(meshes);
        if !self.junction_upload(&op) {
            return None;
        }
        if laid.full {
            self.say("One part of the map is full of road: a piece was left out".into(), ORANGE);
        }
        self.r.junction_note = laid.summary();
        Some(op)
    }

    /// the Roads and lane paint meshes of these parts, as the editor has them now
    pub(super) fn junction_meshes(&mut self, parts: &[usize]) -> Result<BTreeMap<junction::Key, Mesh>, String> {
        let mut out = BTreeMap::new();
        for &part in parts {
            for layer in [ROADS, PAINT] {
                let m = self.mesh((part, layer))?.clone();
                out.insert((part, layer), m);
            }
        }
        Ok(out)
    }

    /// every mesh of `meshes` that differs from the editor's copy goes in, as one undo step
    fn junction_commit(&mut self, meshes: BTreeMap<junction::Key, Mesh>) -> RoadOp {
        let mut op = RoadOp::default();
        for (key, m) in meshes {
            let Some(before) = self.r.cache.get(&key) else { continue };
            if *before == m {
                continue;
            }
            op.changes.push((key, before.clone(), m.clone()));
            self.r.cache.insert(key, m);
        }
        op
    }

    /// new buffers for every mesh an op changed; if one part is not built yet, all of it goes back and it says so
    fn junction_upload(&mut self, op: &RoadOp) -> bool {
        for (key, _, _) in &op.changes {
            let k = *key;
            if !self.upload(k) {
                self.replay_road(op, true);
                self.say("Fly closer: this part of the map is not loaded yet".into(), ORANGE);
                return false;
            }
            self.r.dirty.insert(k);
        }
        true
    }

    /// Fix junctions (tool 1, F): the junctions of placed roads within junction::FIX_REACH_M of a point, repaired in one undo step.
    /// Worked out on copies first: if it would change a single shipped road triangle it changes nothing and says so (only shipped
    /// lane paint may be cut back).
    pub fn fix_junctions(&mut self, centre: (f32, f32)) -> Option<RoadOp> {
        let r = junction::FIX_REACH_M;
        let grow = r + 2.0 * junction::LOAD_MARGIN_M;
        let mut meshes = match self.junction_meshes(&parts_in((centre.0 - grow, centre.1 - grow, centre.0 + grow, centre.1 + grow))) {
            Ok(m) => m,
            Err(s) => {
                self.say(format!("Fix junctions: nothing changed, {s}"), RED);
                return None;
            }
        };
        let before = meshes.clone();
        let fixed = junction::fix(&mut meshes, centre, r);
        let changed: Vec<junction::Key> = meshes.iter().filter(|(k, m)| before.get(*k) != Some(*m)).map(|(k, _)| *k).collect();
        if changed.iter().any(|k| k.1 == ROADS && !junction::shipped_kept(&before[k], &meshes[k])) {
            self.say("Fix junctions: nothing changed - it would have touched a shipped road surface".into(), RED);
            return None;
        }
        if changed.is_empty() {
            let s = if fixed.refused > 0 { format!(", {} could not be redone (a part full)", fixed.refused) } else { String::new() };
            self.say(format!("Fix junctions: nothing to fix within {r:.0} m of the aim{s}"), GREY);
            return None;
        }
        let op = self.junction_commit(meshes);
        if !self.junction_upload(&op) {
            return None;
        }
        let mut s = format!("Fixed junctions within {r:.0} m (one undo): {}", fixed.summary());
        let col = if fixed.refused > 0 {
            s += &format!(", {} left as they were (a part full)", fixed.refused);
            ORANGE
        } else {
            GREEN
        };
        s += &format!(", {} meshes", op.changes.len());
        self.say(s, col);
        Some(op)
    }

    /// the factory Roads and lane paint of these parts, and the factory land (read from the factory backup once, then kept)
    fn factory_parts(&mut self, parts: &[usize]) -> Result<(BTreeMap<junction::Key, Mesh>, std::rc::Rc<Vec<f32>>), String> {
        self.factory_layers(parts, &[ROADS, PAINT])
    }

    /// factory_parts for any of the three surface layers
    fn factory_layers(&mut self, parts: &[usize], layers: &[usize]) -> Result<(BTreeMap<junction::Key, Mesh>, std::rc::Rc<Vec<f32>>), String> {
        let need: Vec<(usize, usize)> = parts.iter().flat_map(|&p| layers.iter().map(move |&l| (p, l))).filter(|k| !self.r.factory.contains_key(k)).collect();
        if !need.is_empty() || self.r.factory_land.is_empty() {
            let dir = std::path::Path::new(crate::grid::FACTORY_DATA);
            let hdr = fs::read(dir.join("World.hdr")).map_err(|e| format!("the factory World.hdr: {e}"))?;
            let mut f = fs::File::open(dir.join("World.pak")).map_err(|e| format!("the factory World.pak: {e}"))?;
            let mut read = |name: &str| -> Result<Option<Vec<u8>>, String> {
                let Some((s, o)) = pak::find(&hdr, name) else { return Ok(None) };
                let mut b = vec![0; s as usize];
                f.seek(SeekFrom::Start(o as u64)).map_err(|e| e.to_string())?;
                f.read_exact(&mut b).map_err(|e| e.to_string())?;
                Ok(Some(b))
            };
            for key in need {
                let m = match read(&file_name(key))? {
                    None => Mesh::default(),
                    Some(b) => Mesh::parse(&b).ok_or(format!("the factory {} is not a road mesh", file_name(key)))?,
                };
                self.r.factory.insert(key, m);
            }
            if self.r.factory_land.is_empty() {
                let b = read(ALTITUDE)?.ok_or("no factory AltitudeMap.dat")?;
                self.r.factory_land = std::rc::Rc::new(b.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());
            }
        }
        let map = parts.iter().flat_map(|&p| layers.iter().map(move |&l| (p, l))).map(|k| (k, self.r.factory[&k].clone())).collect();
        Ok((map, self.r.factory_land.clone()))
    }

    /// Restore lines (tool 1, K / the buttons; player 2026-11-19): shipped lane paint the old junction bug took (see
    /// junction::paint_back) put back on the shipped roads, 250 m round `centre` or on the whole map (None), as one undo step.
    /// Only lane paint changes. A part the game has not built yet (never seen) changes in the editor's copy and in the save; it
    /// shows after a restart.
    pub fn restore_lines(&mut self, centre: Option<(f32, f32)>) -> Option<RoadOp> {
        let r = junction::FIX_REACH_M;
        let parts: Vec<usize> = match centre {
            Some(c) => {
                let g = r + 2.0 * junction::LOAD_MARGIN_M;
                parts_in((c.0 - g, c.1 - g, c.0 + g, c.1 + g))
            }
            None => (0..PARTS * PARTS).collect(),
        };
        let mut meshes = match self.junction_meshes(&parts) {
            Ok(m) => m,
            Err(s) => {
                self.say(format!("Restore lines: nothing changed, {s}"), RED);
                return None;
            }
        };
        let (factory, fland) = match self.factory_parts(&parts) {
            Ok(f) => f,
            Err(s) => {
                self.say(format!("Restore lines: nothing changed, {s}"), RED);
                return None;
            }
        };
        let before = meshes.clone();
        let land = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) };
        let within = |x: f32, z: f32| centre.is_none_or(|c| (x - c.0).hypot(z - c.1) <= r);
        let res = junction::restore_paint(&mut meshes, &factory, &within, &|x, z| roadmesh::land_at(land, x, z), &|x, z| roadmesh::land_at(&fland, x, z));
        if meshes.iter().any(|(k, m)| k.1 != PAINT && before.get(k) != Some(m)) {
            self.say("Restore lines: nothing changed - it would have touched a road surface".into(), RED);
            return None;
        }
        let where_ = if centre.is_some() { format!("within {r:.0} m of the aim") } else { "on the map".to_string() };
        if res.tris == 0 {
            let mut s = format!("Restore lines: no shipped line is missing {where_}");
            if res.under_placed + res.no_road > 0 {
                s += &format!(" ({} stay off under your roads, {} where the shipped road is gone)", res.under_placed, res.no_road);
            }
            self.say(s, GREY);
            return None;
        }
        let op = self.junction_commit(meshes);
        let mut later = 0;
        for (key, _, _) in &op.changes {
            if !self.upload(*key) {
                later += 1;
            }
            self.r.dirty.insert(*key);
        }
        let mut s = format!("Restored {where_} (one undo): {}", res.summary());
        if later > 0 {
            s += &format!(". {later} far parts show it after a save and restart");
        }
        self.say(s, if later > 0 || res.full > 0 { ORANGE } else { GREEN });
        Some(op)
    }

    /// Repair road heights (tool 1, the buttons; player 2026-11-19: road surfaces floating up to 15 m over the land): every road
    /// mesh 250 m round `centre` (None: the whole map) laid again from the land as it is now (roadmesh::roads_follow_from with
    /// no land change), its lane paint riding on it. One undo step; far parts the game has not built yet show it after a restart.
    pub fn repair_heights(&mut self, centre: Option<(f32, f32)>) -> Option<RoadOp> {
        let r = junction::FIX_REACH_M;
        let parts: Vec<usize> = match centre {
            Some(c) => parts_in((c.0 - r, c.1 - r, c.0 + r, c.1 + r)),
            None => (0..PARTS * PARTS).collect(),
        };
        let land: Vec<f32> = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) }.to_vec();
        let area = match centre {
            Some(c) => (c.0 - r, c.1 - r, c.0 + r, c.1 + r),
            None => (-1300.0, -1300.0, 1300.0, 1300.0),
        };
        let fixed = |x: f32, y: f32, z: f32| bridgetool::on_deck_at(x, y, z);
        let c = roadmesh::LandChange { old: &land, new: &land, water: water(), fixed: &fixed, area };
        let mut op = RoadOp::default();
        let mut moved = 0;
        for part in parts {
            let (Ok(roads), Ok(paint)) = (self.mesh((part, ROADS)).map(|m| m.clone()), self.mesh((part, PAINT)).map(|m| m.clone())) else {
                self.say("Repair road heights: nothing changed, a part of the map could not be read".into(), RED);
                return None;
            };
            if roads.t.is_empty() {
                continue;
            }
            let fac = self.factory_parts(&[part]).ok();
            let (laid, after, n) = roadmesh::roads_follow_from(&roads, &c, fac.as_ref().map(|(m, l)| (&m[&(part, ROADS)], l.as_slice())));
            if n == 0 {
                continue;
            }
            moved += n;
            let (p, pn) = roadmesh::paint_follow(&paint, &roads, &laid, &after, &c);
            op.changes.push(((part, ROADS), roads, after));
            if pn > 0 {
                op.changes.push(((part, PAINT), paint, p));
            }
        }
        let where_ = if centre.is_some() { format!("within {r:.0} m of the aim") } else { "on the map".to_string() };
        if op.changes.is_empty() {
            self.say(format!("Repair road heights: every road {where_} already lies on its land"), GREY);
            return None;
        }
        let mut later = 0;
        for (key, _, after) in &op.changes {
            self.r.cache.insert(*key, after.clone());
            if !self.upload(*key) {
                later += 1;
            }
            self.r.dirty.insert(*key);
        }
        let mut s = format!("Road heights repaired {where_} (one undo): {moved} road points laid on the land again in {} meshes", op.changes.len());
        if later > 0 {
            s += &format!(". {later} far parts show it after a save and restart");
        }
        self.say(s, if later > 0 { ORANGE } else { GREEN });
        Some(op)
    }

    /// Cut road (tool 3): the piece of the road under `a` up to `b` taken out (junction::cut_road), then the shipped lines that a
    /// junction with it had cut put back round where it was (junction::restore_paint). One undo step.
    pub fn cut_road_between(&mut self, a: (f32, f32, f32), b: (f32, f32, f32)) -> Option<RoadOp> {
        let g = 400.0;
        let parts = parts_in((a.0.min(b.0) - g, a.2.min(b.2) - g, a.0.max(b.0) + g, a.2.max(b.2) + g));
        let mut meshes = match self.junction_meshes(&parts) {
            Ok(m) => m,
            Err(s) => {
                self.say(format!("Cut road: nothing changed, {s}"), RED);
                return None;
            }
        };
        let before = meshes.clone();
        let done = match junction::cut_road(&mut meshes, a, b) {
            Ok(d) => d,
            Err(s) => {
                self.say(format!("Cut road: {s}"), ORANGE);
                return None;
            }
        };
        // where road went: the shipped lines a junction with it had cut come back there
        let mut gone = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (k, m) in before.iter().filter(|(k, _)| k.1 == ROADS) {
            let now = &meshes[k];
            if now == m {
                continue;
            }
            let keep: std::collections::BTreeSet<(i32, i32)> = now.v.iter().map(|v| ((v.p[0] * 100.0) as i32, (v.p[2] * 100.0) as i32)).collect();
            for v in m.v.iter().filter(|v| !keep.contains(&((v.p[0] * 100.0) as i32, (v.p[2] * 100.0) as i32))) {
                gone = (gone.0.min(v.p[0]), gone.1.min(v.p[2]), gone.2.max(v.p[0]), gone.3.max(v.p[2]));
            }
        }
        let mut back = junction::Restored::default();
        if gone.0 <= gone.2 {
            let m = 20.0;
            let within = |x: f32, z: f32| x >= gone.0 - m && x <= gone.2 + m && z >= gone.1 - m && z <= gone.3 + m;
            if let Ok((factory, fland)) = self.factory_parts(&parts) {
                let land = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) };
                back = junction::restore_paint(&mut meshes, &factory, &within, &|x, z| roadmesh::land_at(land, x, z), &|x, z| roadmesh::land_at(&fland, x, z));
            }
        }
        let op = self.junction_commit(meshes);
        let mut later = 0;
        for (key, _, _) in &op.changes {
            if !self.upload(*key) {
                later += 1;
            }
            self.r.dirty.insert(*key);
        }
        let mut s = format!("Road cut (one undo): {} road pieces, {} line pieces{}", done.tris, done.paint, if done.snapped > 0 { ", cut at the edge of the road it meets" } else { "" });
        if back.tris > 0 {
            s += &format!(", {} shipped lines back", back.tris);
        }
        s += ". Its AI line stays: erase it with Lines only";
        if later > 0 {
            s += &format!(". {later} far parts show it after a save and restart");
        }
        self.say(s, if later > 0 { ORANGE } else { GREEN });
        Some(op)
    }

    /// the tool 3 brush in its lane paint mode: paint of every road (shipped too) cut away inside the circle, exactly at its rim,
    /// on the level the brush is on only (never the street under a deck). The road surfaces stay.
    pub fn erase_paint_step(&mut self, x: f32, y: f32, z: f32, r: f32) {
        for part in parts_in((x - r, z - r, x + r, z + r)) {
            let key = (part, PAINT);
            let Ok(m) = self.mesh(key) else { continue };
            let before = m.clone();
            let level = |t: &[roadmesh::Vtx; 3]| if t.iter().any(|v| (v.p[1] - y).abs() <= LEVEL_M) { r } else { 0.0 };
            if m.clip_with(x, z, &level) == 0 {
                continue;
            }
            let after = m.clone();
            if self.upload(key) {
                self.r.dirty.insert(key);
                match self.r.stroke.changes.iter_mut().find(|c| c.0 == key) {
                    Some(c) => c.2 = after,
                    None => self.r.stroke.changes.push((key, before, after)),
                }
            } else {
                self.r.cache.insert(key, before);
            }
        }
    }

    /// the end of a placed road (its crown) nearest to a point within `r`, for tool 1 to start or end a stroke exactly there
    pub fn road_end_near(&mut self, x: f32, z: f32, r: f32) -> Option<(f32, f32)> {
        let part = junction::part_index(x, z);
        if self.r.ends.0 != self.r.rev || self.r.ends.1 != part {
            let parts = parts_in((x - 130.0, z - 130.0, x + 130.0, z + 130.0));
            let mut map = BTreeMap::new();
            for p in parts {
                if let Ok(m) = self.mesh((p, ROADS)) {
                    if m.v.iter().any(|v| roadmesh::placed_look(v.uv1)) {
                        map.insert((p, ROADS), m.clone());
                    }
                }
            }
            let list = junction::end_rows(&map, &|_, _| true).iter().map(|e| (e.at[0], e.at[2])).collect();
            self.r.ends = (self.r.rev, part, list);
        }
        self.r.ends.2.iter().copied().filter(|p| (p.0 - x).hypot(p.1 - z) <= r).min_by(|a, b| (a.0 - x).hypot(a.1 - z).total_cmp(&(b.0 - x).hypot(b.1 - z)))
    }

    /// put a sidewalk on the map along the points. None: nothing happened, and it said why.
    pub fn add_walk(&mut self, pts: &[(f32, f32)]) -> Option<RoadOp> {
        if !self.r.walk_paint {
            return None;
        }
        let width = self.r.walk_w;
        // player 2026-11-08: placing a road changes NOTHING else - no ground smoothing, no grass cleared. "I want Real
        // World Editor that doesn't have any assists ... I CAN REMOVE MYSELF!"
        let op0 = RoadOp::default();
        let mut op = op0;
        let pieces = roadmesh::walk(
            pts,
            width,
            &mut |x, z| sample(HEIGHTS as usize as *const f32, x, z),
            &|x, z| bridgetool::on_deck(x, z),
            &|x, z| bridgetool::open_water(x, z),
        );
        let mut full = false;
        for (xx, zz, add) in pieces {
            let key = ((zz * objfile::PARTS + xx) as usize, SIDEWALKS);
            match self.mesh(key) {
                Ok(m) => {
                    let before = m.clone();
                    if m.append(&add) {
                        let after = m.clone();
                        op.changes.push((key, before, after));
                    } else {
                        full = true;
                    }
                }
                Err(s) => {
                    self.replay_road(&op, true);
                    self.say(format!("Sidewalk not placed: {s}"), RED);
                    return None;
                }
            }
        }
        for (key, _, _) in &op.changes {
            let k = *key;
            if !self.upload(k) {
                self.replay_road(&op, true);
                self.say("Fly closer: this part of the map is not loaded yet".into(), ORANGE);
                return None;
            }
            self.r.dirty.insert(k);
        }
        if full {
            self.say("One part of the map is full: a piece was left out".into(), ORANGE);
        }
        Some(op)
    }

    /// an AI line alone: its dirt or city choice sets the lanes, until [ ] moves them
    pub fn line_settings(&mut self) {
        match self.r.surface {
            Surface::LineDirt => self.lane = lane_value(0, self.r.dirt_w),
            Surface::LineCity => self.lane = lane_value(255, self.r.asphalt_w),
            _ => {}
        }
    }

    /// +0x22 of a line between these two ends, in tool 1
    pub fn new_lane(&mut self, a: (f32, f32), b: (f32, f32)) -> u8 {
        let w = self.r.width();
        match self.r.surface {
            Surface::LineDirt | Surface::LineCity | Surface::StripeWhite | Surface::StripeYellow => self.lane,
            Surface::Dirt => lane_value(0, w),
            Surface::Asphalt => lane_value(255, w),
            Surface::Match => {
                let mix = match (self.road_mix(a), self.road_mix(b)) {
                    (Some(a), Some(b)) => (a as u32 + b as u32) / 2,
                    (Some(v), None) | (None, Some(v)) => v as u32,
                    (None, None) => 255,
                };
                lane_value(mix as u8, w)
            }
        }
    }

    /// the mask value of the road under a point at height y and its half width, the same way the road is drawn. None: bare
    /// ground. A road more than LEVEL_M below y is another level (the street under a deck): it is not this point's road, so a
    /// deck's box never takes the street's surface byte (inv_bridge fix A3).
    pub fn road_under(&mut self, x: f32, z: f32, y: f32) -> Option<(u8, f32)> {
        let (xx, zz) = objfile::part_of(x, z);
        let mut found = None;
        for pz in (zz - 1).max(0)..=(zz + 1).min(objfile::PARTS - 1) {
            for px in (xx - 1).max(0)..=(xx + 1).min(objfile::PARTS - 1) {
                let key = ((pz * objfile::PARTS + px) as usize, ROADS);
                let Ok(m) = self.mesh(key) else { continue };
                if m.y_at(x, z).is_some_and(|my| my < y - LEVEL_M) {
                    continue;
                }
                if let Some(hit) = m.under(x, z) {
                    found = Some(hit);
                }
            }
        }
        let (uv, half) = found?;
        Some((self.mask_uv(uv[0], uv[1])?, half))
    }

    /// a road can change look along the way (matching its neighbours, or fading into the road an end meets), so its cells read the
    /// road just placed
    pub fn lanes_from_road(&mut self, e: &mut Edit) {
        let g = grid();
        for c in &mut e.changes {
            let (x, y, z) = g.point(c.cell as usize);
            if let Some((mask, half)) = self.road_under(x, z, y) {
                c.new = g.set_lane(c.cell as usize, lane_value(mask, half * 2.0)).new;
            }
        }
    }

    /// Tool 8 may shape the land in this box (x0, z0, x1, z1) only if every road mesh there can follow it at once: a part whose
    /// meshes the game has not built yet still holds its own copy (+0 not 0), builds from that later, and would show the road where
    /// it was. Refused then, with the road tool's "Fly closer" (patching that copy in place is untested, and the land must never move
    /// without its roads). A part with no road meshes at all never stops the land.
    pub fn meshes_ready(&mut self, area: (f32, f32, f32, f32)) -> bool {
        for part in parts_in(area) {
            for layer in 0..SURFACE_LAYERS {
                let key = (part, layer);
                match self.mesh(key) {
                    Err(_) => return false,
                    Ok(m) if m.t.is_empty() => {}
                    Ok(_) => {
                        if rd(rd(PART_TABLE + part as u32 * 4) + FILES[layer].1) != 0 {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// Tool 8, live: the road meshes of every part `c.area` reaches follow the land, worked out from the stroke's first meshes in
    /// `base` (key -> (mesh, was it already unsaved)), which takes in each part the first time the stroke reaches it. Roads first,
    /// their paint rides on them, sidewalks on their own; only meshes that came out different are rebuilt and drawn. Returns how many
    /// could not be redrawn (the next save still writes them).
    pub fn meshes_follow(&mut self, base: &mut BTreeMap<(usize, usize), (Mesh, bool)>, c: &roadmesh::LandChange) -> usize {
        let mut failed = 0;
        for part in parts_in(c.area) {
            let mut all = true;
            for layer in 0..SURFACE_LAYERS {
                let key = (part, layer);
                if !base.contains_key(&key) {
                    let was = self.r.dirty.contains(&key);
                    match self.mesh(key) {
                        Ok(m) => {
                            let m = m.clone();
                            base.insert(key, (m, was));
                        }
                        Err(_) => all = false,
                    }
                }
            }
            if !all {
                continue; // meshes_ready said no before the land moved here, so this is only a file that went missing
            }
            let fac = self.factory_parts(&[part]).ok();
            let first = |layer: usize| &base[&(part, layer)].0;
            let (laid, roads, _) = roadmesh::roads_follow_from(first(ROADS), c, fac.as_ref().map(|(m, l)| (&m[&(part, ROADS)], l.as_slice())));
            let (paint, _) = roadmesh::paint_follow(first(PAINT), first(ROADS), &laid, &roads, c);
            let (walks, _) = roadmesh::walks_follow(first(SIDEWALKS), c);
            for (layer, m) in [(ROADS, roads), (PAINT, paint), (SIDEWALKS, walks)] {
                let key = (part, layer);
                if self.r.cache.get(&key) == Some(&m) {
                    continue;
                }
                self.r.cache.insert(key, m);
                if !self.upload(key) {
                    failed += 1;
                }
                self.r.dirty.insert(key);
            }
        }
        failed
    }

    /// the stroke is over: (key, before, after) of every mesh that really changed, for its undo step. A mesh that came back to how
    /// it began is not something to save, unless it was already.
    pub fn meshes_settle(&mut self, base: BTreeMap<(usize, usize), (Mesh, bool)>) -> Vec<((usize, usize), Mesh, Mesh)> {
        let mut out = Vec::new();
        for (key, (before, was)) in base {
            match self.r.cache.get(&key) {
                Some(now) if *now != before => out.push((key, before, now.clone())),
                _ => {
                    if !was {
                        self.r.dirty.remove(&key);
                    }
                }
            }
        }
        out
    }

    /// undo / redo of the road meshes a terrain stroke moved
    pub fn replay_meshes(&mut self, list: &[((usize, usize), Mesh, Mesh)], undo: bool) {
        for (key, before, after) in list {
            self.r.cache.insert(*key, if undo { before.clone() } else { after.clone() });
            self.upload(*key);
            self.r.dirty.insert(*key);
        }
    }

    /// the tool 3 brush in its third mode: a line that does not fit the road under it takes that road's value
    pub fn reread_step(&mut self, x: f32, z: f32, r: f32) -> Edit {
        let g = grid();
        let mut e = Edit::default();
        for i in g.road_cells(x, z, r) {
            let (px, py, pz) = g.point(i);
            let want = match self.road_under(px, pz, py) {
                Some((mask, half)) => lane_value(mask, half * 2.0),
                // no mesh here: a shipped line can run just off its road, and the mask still knows that road. Bare ground is earth
                None => lane_value(self.mask_at(px, pz).unwrap_or(0), self.r.dirt_w),
            };
            if !same_surface(g.lane(i), want) {
                e.changes.push(g.set_lane(i, want));
            }
        }
        e
    }

    /// how much asphalt the nearest shipped road has, near one end of a new road
    pub(super) fn road_mix(&mut self, p: (f32, f32)) -> Option<u8> {
        let i = grid().nearest(KIND_ROAD, p.0, p.1, MATCH_REACH_M)?;
        let (x, _, z) = grid().point(i);
        self.mask_at(x, z)
    }

    /// the erase brush, when it also takes road surfaces: cut exactly along the brush (player 2026-11-19: no sawtooth), road
    /// surfaces fading in over ERASE_FADE_M outside it, lane paint and sidewalks cut hard
    pub fn erase_surface_step(&mut self, x: f32, z: f32, r: f32) {
        if self.r.erase_dabs.last().is_some_and(|d| (d.0 - x).hypot(d.1 - z) < 0.05) {
            return; // the brush has not moved
        }
        self.r.erase_dabs.push((x, z));
        let dabs = self.r.erase_dabs.clone();
        let fade_reach = r + roadmesh::ERASE_FADE_M;
        let (c0, c1) = objfile::part_of(x - fade_reach, z + fade_reach);
        let (c2, c3) = objfile::part_of(x + fade_reach, z - fade_reach);
        for zz in c1..=c3 {
            for xx in c0..=c2 {
                let part = (zz * objfile::PARTS + xx) as usize;
                for layer in 0..SURFACE_LAYERS {
                    let key = (part, layer);
                    let fade = if layer == ROADS { roadmesh::ERASE_FADE_M } else { 0.0 };
                    let mut orig = self.r.erase_orig.remove(&key).unwrap_or_default();
                    let Ok(m) = self.mesh(key) else {
                        self.r.erase_orig.insert(key, orig);
                        continue;
                    };
                    let before = m.clone();
                    let n = roadmesh::erase_soft(m, &dabs, r, fade, &mut orig);
                    self.r.erase_orig.insert(key, orig);
                    if n == 0 {
                        continue;
                    }
                    let after = self.r.cache[&key].clone();
                    if self.upload(key) {
                        self.r.dirty.insert(key);
                        match self.r.stroke.changes.iter_mut().find(|c| c.0 == key) {
                            Some(c) => c.2 = after,
                            None => self.r.stroke.changes.push((key, before, after)),
                        }
                    } else {
                        self.r.cache.insert(key, before);
                    }
                }
            }
        }
    }

    /// a mesh the brush changed in the cache: built again in the game and noted in the stroke (its first `before` kept), or put back
    /// if the game could not build it
    fn stroke_note(&mut self, key: (usize, usize), before: Mesh) {
        let after = self.r.cache[&key].clone();
        if self.upload(key) {
            self.r.dirty.insert(key);
            match self.r.stroke.changes.iter_mut().find(|c| c.0 == key) {
                Some(c) => c.2 = after,
                None => self.r.stroke.changes.push((key, before, after)),
            }
        } else {
            self.r.cache.insert(key, before);
        }
    }

    /// Tool 1, a stripe type (player 2026-11-27 list item 4): lane paint along the points, on the road under them only
    /// (junction::stripe). One undo step. None: nothing laid, and it said why.
    pub fn add_stripe(&mut self, pts: &[(f32, f32)]) -> Option<RoadOp> {
        let yellow = self.r.surface == Surface::StripeYellow;
        let parts = junction::parts_near_line(pts, 30.0);
        let mut meshes = match self.junction_meshes(&parts) {
            Ok(m) => m,
            Err(s) => {
                self.say(format!("Stripe not laid: {s}"), RED);
                return None;
            }
        };
        let s = junction::stripe(&meshes, pts, self.r.stripe_w, yellow, self.r.stripe_dashed);
        if s.pieces.is_empty() {
            self.say("Stripe not laid: no road under the line (a stripe goes only on a road)".into(), ORANGE);
            return None;
        }
        let mut full = false;
        for (part, piece) in &s.pieces {
            match meshes.get_mut(&(*part, PAINT)) {
                Some(m) => full |= !m.append(piece),
                None => full = true,
            }
        }
        let op = self.junction_commit(meshes);
        if !self.junction_upload(&op) {
            return None;
        }
        let mut msg = format!("Stripe laid: {:.0} m of {} {}", s.laid_m, if yellow { "yellow" } else { "white" }, if self.r.stripe_dashed { "dashes" } else { "line" });
        if s.off_road_m > 0.5 {
            msg += &format!(", {:.0} m left out where there is no road", s.off_road_m);
        }
        if full {
            msg += ", a part of the map was full: a piece left out";
        }
        self.say(msg + ". Tool 3 'Lane paint only' erases it", if full { ORANGE } else { GREEN });
        Some(op)
    }

    /// Tool 5's road brush (player 2026-11-27 list item 4): one dab of look / opacity / tint on every Roads mesh under the brush, on
    /// the level `y` (roadmesh::brush_road). Undo goes with the stroke (take_stroke), like the eraser's.
    pub fn road_brush_step(&mut self, x: f32, y: f32, z: f32, r: f32, b: roadmesh::RoadBrush) {
        if self.r.erase_dabs.last().is_some_and(|d| (d.0 - x).hypot(d.1 - z) < 0.05) {
            return; // the brush has not moved
        }
        self.r.erase_dabs.push((x, z));
        if matches!(b, roadmesh::RoadBrush::Look(_)) && !self.reserve_ramp() {
            return; // placed roads look into the ramp strip of the mask: it must be there
        }
        for part in parts_in((x - r, z - r, x + r, z + r)) {
            let key = (part, ROADS);
            let Ok(m) = self.mesh(key) else { continue };
            let before = m.clone();
            if roadmesh::brush_road(m, b, x, y, z, r) > 0 {
                self.stroke_note(key, before);
            }
        }
    }

    /// The restore brush (tool 3, player 2026-11-22): one dab. Every factory road triangle the brush touches comes back whole at its
    /// factory gap over today's land, the shipped pieces that came from them go (roadmesh::restore_shipped); then the factory lane
    /// paint on it (junction::restore_paint, never on the player's roads). Placed roads keep every byte.
    pub fn restore_surface_step(&mut self, x: f32, z: f32, r: f32) {
        if self.r.erase_dabs.last().is_some_and(|d| (d.0 - x).hypot(d.1 - z) < 0.05) {
            return; // the brush has not moved
        }
        self.r.erase_dabs.push((x, z));
        // the eraser fades the road ERASE_FADE_M past its brush: a restore stroke of the same size reaches that rim too (live
        // 2026-11-22: without it a faint band was left on both sides of a same-size stroke)
        let r = r + roadmesh::ERASE_FADE_M;
        let parts = parts_in((x - r, z - r, x + r, z + r));
        let (factory, fland) = match self.factory_parts(&parts) {
            Ok(f) => f,
            Err(s) => {
                self.say(format!("Restore: nothing changed, {s}"), RED);
                return;
            }
        };
        let land = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, CELLS as usize) };
        // the shipped sidewalks too (the eraser takes them): a piece goes only if it lies in a factory sidewalk triangle at the very
        // texture place that triangle has there, which no sidewalk the player laid has
        let walks = self.factory_layers(&parts, &[SIDEWALKS]).map(|f| f.0).unwrap_or_default();
        for &part in &parts {
            for (layer, fm) in [(ROADS, factory.get(&(part, ROADS))), (SIDEWALKS, walks.get(&(part, SIDEWALKS)))] {
                let Some(fm) = fm else { continue };
                if fm.t.is_empty() {
                    continue;
                }
                let key = (part, layer);
                let Ok(m) = self.mesh(key) else { continue };
                let before = m.clone();
                let n = if layer == ROADS { roadmesh::restore_shipped(m, fm, land, &fland, x, z, r) } else { roadmesh::restore_walks(m, fm, land, &fland, x, z, r) };
                if n > 0 {
                    if layer == ROADS {
                        self.r.restored.0 += n;
                    } else {
                        self.r.restored.2 += n;
                    }
                    self.stroke_note(key, before);
                }
            }
        }
        // the lane paint that belongs on the shipped road there
        let Ok(mut meshes) = self.junction_meshes(&parts) else { return };
        let was = meshes.clone();
        let res = junction::restore_paint(&mut meshes, &factory, &|px, pz| (px - x).hypot(pz - z) <= r, &|px, pz| roadmesh::land_at(land, px, pz), &|px, pz| roadmesh::land_at(&fland, px, pz));
        if res.tris == 0 {
            return;
        }
        self.r.restored.1 += res.tris;
        for (key, m) in meshes {
            if key.1 != PAINT || was.get(&key) == Some(&m) {
                continue;
            }
            let before = was[&key].clone();
            self.r.cache.insert(key, m);
            self.stroke_note(key, before);
        }
    }

    pub fn take_stroke(&mut self) -> Option<RoadOp> {
        // the eraser's stroke is over: its dabs and the opacities it kept go with it
        self.r.erase_dabs.clear();
        self.r.erase_orig.clear();
        if self.r.stroke.changes.is_empty() {
            return None;
        }
        Some(core::mem::take(&mut self.r.stroke))
    }

    fn apply_ground_change(&mut self, op: &RoadOp, undo: bool) {
        if !op.ground.is_empty() {
            let p = HEIGHTS as usize as *mut f32;
            let mut cells = Vec::with_capacity(op.ground.len());
            for &(c, old, new) in &op.ground {
                unsafe { p.add(c as usize).write_unaligned(if undo { old } else { new }) };
                cells.push(c);
            }
            refresh_terrain(&cells);
            self.r.ground_dirty = true;
        }
    }

    pub fn replay_road(&mut self, op: &RoadOp, undo: bool) {
        self.apply_ground_change(op, undo);
        self.restore_plants(&op.cleared, !undo);
        let list: Box<dyn Iterator<Item = &((usize, usize), Mesh, Mesh)>> =
            if undo { Box::new(op.changes.iter().rev()) } else { Box::new(op.changes.iter()) };
        for (key, before, after) in list {
            self.r.cache.insert(*key, if undo { before.clone() } else { after.clone() });
            self.upload(*key);
            self.r.dirty.insert(*key);
        }
    }

    /// the ground under roads and the grass map keep their size, so they are written in place
    fn write_ground_files(&mut self, hdr: &[u8]) -> Result<(), String> {
        let dir = game_dir().join("Data");
        let edits = game_dir().join("Edits");
        fs::create_dir_all(&edits).map_err(|e| format!("Edits folder: {e}"))?;
        let mut f = OpenOptions::new().read(true).write(true).open(dir.join("World.pak")).map_err(|e| format!("World.pak: {e}"))?;
        if self.r.ground_dirty {
            let (s, o) = pak::find(hdr, ALTITUDE).ok_or("no AltitudeMap.dat")?;
            let b = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const u8, s as usize) };
            f.seek(SeekFrom::Start(o as u64)).map_err(|e| e.to_string())?;
            f.write_all(b).map_err(|e| e.to_string())?;
            self.r.ground_dirty = false;
        }
        if self.gr.dirty {
            let (_, o) = pak::find(hdr, PLACEMAP).ok_or("no StaticObjectsPlaceMap.dat")?;
            f.seek(SeekFrom::Start(o as u64)).map_err(|e| e.to_string())?;
            f.write_all(Ed::plants_bytes()).map_err(|e| e.to_string())?;
            self.gr.dirty = false;
        }
        f.flush().map_err(|e| e.to_string())
    }

    pub fn write_roads(&mut self) -> Result<usize, String> {
        let dir = game_dir().join("Data");
        let hdr = fs::read(dir.join("World.hdr")).map_err(|e| format!("World.hdr: {e}"))?;
        self.write_ground_files(&hdr)?;
        if !self.r.backed_up {
            let edits = game_dir().join("Edits");
            fs::create_dir_all(&edits).map_err(|e| format!("Edits folder: {e}"))?;
            for i in (1..5).rev() {
                let _ = fs::rename(edits.join(format!("world-index-{i}.hdr")), edits.join(format!("world-index-{}.hdr", i + 1)));
            }
            fs::write(edits.join("world-index-1.hdr"), &hdr).map_err(|e| format!("backup: {e}"))?;
            self.r.backed_up = true;
        }
        let mut index = pak::index(&hdr);
        let mut f = OpenOptions::new().append(true).open(dir.join("World.pak")).map_err(|e| format!("World.pak: {e}"))?;
        let mut end = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())? as u32;
        let keys: Vec<(usize, usize)> = self.r.dirty.iter().copied().collect();
        for &key in &keys {
            let name = file_name(key);
            let Some(m) = self.r.cache.get(&key) else { continue };
            if m.t.is_empty() {
                index.retain(|r| !r.name.eq_ignore_ascii_case(name.as_bytes()));
                continue;
            }
            let b = m.write();
            f.write_all(&b).map_err(|e| e.to_string())?;
            pak::put(&mut index, &name, b.len() as u32, end);
            end += b.len() as u32;
        }
        f.flush().map_err(|e| e.to_string())?;
        drop(f);
        let tmp = dir.join("World.hdr.new");
        fs::write(&tmp, pak::build(&index)).map_err(|e| format!("index: {e}"))?;
        fs::rename(&tmp, dir.join("World.hdr")).map_err(|e| format!("index: {e}"))?;
        self.r.dirty.clear();
        Ok(keys.len())
    }
}
