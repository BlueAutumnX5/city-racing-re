//! Bridge tool, live. Two clicks on two banks place a shipped bridge stretched to fit, with a traffic line on its deck. A stretched
//! bridge is a new mesh + description: they go straight into the archives and into the game's file table, so the game's own object
//! code loads them like any other (table 0x012cc128: counts, then arrays of 0x110-byte records: name, +0x100 size, +0x104 offset,
//! +0x108 the text of an Objects file, which the game keeps in memory, +0x10c its read position). The archive index on disk only
//! learns about them when the map is saved, so a bridge that is never saved costs a few dead bytes and nothing else.
//! Every bridge on the map, shipped or new, also gives the cursor and the line tools a floor: `DECKS`, rescanned all the time because
//! the object tool can move any of them.

use super::objtool::{self, ObjOp, Pose};
use super::*;
use crate::bridge::{self, Deck, CHAIN_MAX, ROUTE_LIFT, SPAN_MAX, SPAN_MIN, SPAN_PLAIN, STYLES, WATER_CLEAR};
use crate::roadmesh::{self, FLOAT};
use crate::cam::Frame;
use std::collections::BTreeMap;
use std::rc::Rc;

const FILES: u32 = 0x012C_C128;
pub(super) const TABLE_OBJECTS: u32 = 0;
pub(super) const TABLE_WORLD: u32 = 1;
/// pictures (Textures.pak; plain bytes, Direct3D reads them by content)
pub(super) const TABLE_TEXTURES: u32 = 2;
const RECORD: u32 = 0x110;
const R_SIZE: u32 = 0x100;
const R_OFF: u32 = 0x104;
const R_TEXT: u32 = 0x108;
const R_POS: u32 = 0x10C;
const NAME_MAX: usize = 0xFF;
const SCAN_FRAMES: u32 = 20;
const EDGE_M: f32 = 3.0; // a road may run this far onto a deck end, or a gap would show
/// a new bridge's ends sit this far over the highest ground they meet: a placed road's own lift (roadmesh LIFT), so a car
/// rolls off the deck onto the land or the road instead of hitting the bank with its bumper (player 2026-11-12)
const END_LIFT: f32 = 0.2;
/// and the ground is read this far past each end, over the deck's whole width
const END_REACH_M: f32 = 4.0;
const SLAB_STYLE: &str = "Type-01/S070"; // what the road on water's description starts from
const TEX_ASPHALT: &str = "Data/Landscape/Surfaces/Roads02.bmp";
const TEX_DIRT: &str = "Data/Landscape/Surfaces/Roads01.bmp";

type Malloc = extern "C" fn(usize) -> u32;
type Free = extern "C" fn(u32);

fn rd(a: u32) -> u32 {
    unsafe { (a as usize as *const u32).read_unaligned() }
}

fn wr(a: u32, v: u32) {
    unsafe { (a as usize as *mut u32).write_unaligned(v) }
}

fn lower_eq(a: u32, name: &[u8]) -> bool {
    for (i, &c) in name.iter().enumerate() {
        let b = unsafe { *((a as usize + i) as *const u8) };
        if !b.eq_ignore_ascii_case(&c) {
            return false;
        }
    }
    unsafe { *((a as usize + name.len()) as *const u8) == 0 }
}

/// the game's record of a file
pub(super) fn record(table: u32, name: &str) -> Option<u32> {
    let (n, base) = (rd(FILES + table * 4), rd(FILES + 0x10 + table * 4));
    (0..n).map(|i| base + i * RECORD).find(|&r| lower_eq(r, name.as_bytes()))
}

fn register(table: u32, name: &str, size: u32, off: u32, text: Option<&[u8]>) -> bool {
    if name.len() > NAME_MAX {
        return false;
    }
    let malloc: Malloc = unsafe { transmute(0x0054_A90Cusize) };
    let free: Free = unsafe { transmute(0x0054_AAFAusize) };
    let (n, old) = (rd(FILES + table * 4), rd(FILES + 0x10 + table * 4));
    let new = malloc(((n + 1) * RECORD) as usize);
    if new == 0 {
        return false;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(old as usize as *const u8, new as usize as *mut u8, (n * RECORD) as usize);
        let r = new + n * RECORD;
        core::ptr::write_bytes(r as usize as *mut u8, 0, RECORD as usize);
        core::ptr::copy_nonoverlapping(name.as_ptr(), r as usize as *mut u8, name.len());
        wr(r + R_SIZE, size);
        wr(r + R_OFF, off);
        if let Some(t) = text {
            let b = malloc(t.len() + 1);
            if b == 0 {
                free(new);
                return false;
            }
            core::ptr::copy_nonoverlapping(t.as_ptr(), b as usize as *mut u8, t.len());
            *((b as usize + t.len()) as *mut u8) = 0;
            wr(r + R_TEXT, b);
            wr(r + R_POS, 0);
        }
    }
    wr(FILES + 0x10 + table * 4, new);
    wr(FILES + table * 4, n + 1);
    free(old);
    true
}

pub(super) fn read_world(name: &str) -> Result<Vec<u8>, String> {
    let r = record(TABLE_WORLD, name).ok_or(format!("{name} is not in the archive"))?;
    let mut f = fs::File::open(game_dir().join("Data").join("World.pak")).map_err(|e| format!("World.pak: {e}"))?;
    let mut b = vec![0; rd(r + R_SIZE) as usize];
    f.seek(SeekFrom::Start(rd(r + R_OFF) as u64)).map_err(|e| e.to_string())?;
    f.read_exact(&mut b).map_err(|e| e.to_string())?;
    Ok(b)
}

/// an Objects file's text, from the copy the game holds
pub(super) fn read_text(name: &str) -> Option<Vec<u8>> {
    let r = record(TABLE_OBJECTS, name)?;
    let (t, s) = (rd(r + R_TEXT), rd(r + R_SIZE));
    (t != 0).then(|| unsafe { core::slice::from_raw_parts(t as usize as *const u8, s as usize) }.to_vec())
}

/// the description imported models start from: the shipped bridge the road-on-water slab copies (Object Class / Type / Mesh /
/// Main Texture / Effect lines, nothing else - proven in the game by the slabs)
pub(super) fn template_text() -> Option<Vec<u8>> {
    read_text(&object_name(SLAB_STYLE))
}

fn mesh_of(text: &[u8]) -> Option<String> {
    let t = String::from_utf8_lossy(text);
    t.lines().find_map(|l| l.strip_prefix("Mesh File Name:")).map(|s| s.trim().to_string())
}

#[derive(Clone)]
pub struct Floor {
    m: Frame,
    d: Rc<Deck>,
}

impl Floor {
    /// the deck's height over a point of the map, if the point is on the deck
    fn over(&self, x: f32, z: f32, margin: f32) -> Option<f32> {
        // pitched bridges: the deck's own coordinates depend a little on the height asked about, twice is plenty
        let mut y = self.m.t.y;
        let mut out = None;
        for _ in 0..2 {
            let l = self.m.point_in(v3(x, y, z));
            if l.x.abs() > self.d.half || l.z < self.d.z0 + margin || l.z > self.d.z1 - margin {
                return None;
            }
            y = self.m.to_world(v3(l.x, self.d.at(l.z), l.z)).y;
            out = Some(y);
        }
        out
    }
}

static mut FLOORS: Vec<Floor> = Vec::new();

fn floors() -> &'static [Floor] {
    unsafe { FLOORS.as_slice() }
}

/// the top of the highest bridge deck over a point
pub fn deck_y(x: f32, z: f32) -> Option<f32> {
    floors().iter().filter_map(|f| f.over(x, z, 0.0)).reduce(f32::max)
}

/// what the cursor and everything laid on the map stand on: a deck, else the ground or the water
pub fn top(x: f32, z: f32) -> f32 {
    deck_y(x, z).unwrap_or_else(|| surface(x, z))
}

/// a road's bed: the ground, or a little over the water where the ground is under it
pub fn road_bed(x: f32, z: f32) -> f32 {
    sample(HEIGHTS as usize as *const f32, x, z).max(water() + FLOAT)
}

/// a traffic line's height: 0.2 m over a deck as on every shipped bridge, on the road's bed over open water, else 0.1 m over the
/// ground as on the factory map (grid::GROUND_LIFT; before 2026-11-14 exactly on it)
pub fn line_y(x: f32, z: f32) -> f32 {
    match deck_y(x, z) {
        Some(y) => y + ROUTE_LIFT,
        None if open_water(x, z) => road_bed(x, z) + 2.0 * ROUTE_LIFT,
        None => height(x, z) + crate::grid::GROUND_LIFT,
    }
}

pub fn open_water(x: f32, z: f32) -> bool {
    sample(HEIGHTS as usize as *const f32, x, z) < water()
}

/// a bridge deck is here: a road stops at it
pub fn on_deck(x: f32, z: f32) -> bool {
    floors().iter().any(|f| f.over(x, z, EDGE_M).is_some())
}

/// a road point lying ON a deck (within DECK_LOCK_M of its surface), not one beside or under it (2026-11-20: the player's fence
/// bridges are buried and rolled; the roads along them must follow the land)
pub fn on_deck_at(x: f32, y: f32, z: f32) -> bool {
    floors().iter().any(|f| f.over(x, z, EDGE_M).is_some_and(|d| (y - d).abs() <= DECK_LOCK_M))
}

/// how near a deck's surface a road point must be to stay with the deck
pub const DECK_LOCK_M: f32 = 1.0;

pub struct BridgeTool {
    pub style: usize,
    pub line: bool,
    /// one stretched piece instead of a chain of pieces (player 2026-11-12: chain by default, a key for the single one)
    pub single: bool,
    decks: BTreeMap<String, Option<Rc<Deck>>>,
    made: BTreeSet<String>,
    pending: Vec<(u32, String, u32, u32)>,
    slabs: u32,
}

impl Default for BridgeTool {
    fn default() -> Self {
        BridgeTool { style: 0, line: false, single: false, decks: BTreeMap::new(), made: BTreeSet::new(), pending: Vec::new(), slabs: 0 }
    }
}

impl BridgeTool {
    pub fn unsaved(&self) -> bool {
        !self.pending.is_empty()
    }
}

fn object_name(style_item: &str) -> String {
    format!("Data/Static/Bridges/{style_item}.obj")
}

impl Ed {
    /// the deck of a bridge object, read from its mesh once
    fn deck_of(&mut self, obj_name: &str) -> Option<Rc<Deck>> {
        if let Some(d) = self.b.decks.get(obj_name) {
            return d.clone();
        }
        let d = read_text(obj_name).and_then(|t| mesh_of(&t)).and_then(|m| read_world(&m).ok()).and_then(|b| bridge::deck(&b)).map(Rc::new);
        self.b.decks.insert(obj_name.to_string(), d.clone());
        d
    }

    pub fn scan_decks(&mut self) {
        let mut list = Vec::new();
        for i in 0..crate::objfile::PARTS as usize * crate::objfile::PARTS as usize {
            for obj in objtool::bridges_of(i) {
                if let Some(d) = self.deck_of(&objtool::name_of(obj)) {
                    list.push(Floor { m: objtool::frame_of(obj), d });
                }
            }
        }
        unsafe { FLOORS = list };
    }

    pub fn bridge_frame(&mut self) {
        if self.frame % SCAN_FRAMES == 0 {
            self.scan_decks();
        }
    }

    /// (shipped object, its deck, stretch of a piece, pieces) for a 3D span in the chosen style: one piece with the shortest
    /// stretch, or a chain of equal pieces each near its shipped length
    fn fit(&mut self, span: f32) -> Option<(&'static str, Rc<Deck>, f32, usize)> {
        let items = STYLES[self.b.style].1;
        let decks: Vec<Rc<Deck>> = items.iter().filter_map(|i| self.deck_of(&object_name(i))).collect();
        if decks.len() != items.len() {
            return None;
        }
        let lengths: Vec<f32> = decks.iter().map(|d| d.length()).collect();
        if self.b.single {
            let i = bridge::nearest(&lengths, span);
            return Some((items[i], decks[i].clone(), span / lengths[i], 1));
        }
        let (i, n, s) = bridge::chain(&lengths, span);
        Some((items[i], decks[i].clone(), s, n))
    }

    /// the longest bridge the tool places in its mode
    fn span_max(&self) -> f32 {
        if self.b.single { SPAN_MAX } else { CHAIN_MAX }
    }

    /// the sag every piece of a chain keeps: the least any of them may, so they all share one mesh
    fn chain_sag(d: &Deck, s: f32, pa: [f32; 3], pb: [f32; 3], n: usize) -> f32 {
        (0..n).map(|i| bridge::piece(pa, pb, i, n)).map(|(p, q)| Self::sag(d, s, p[1], q[1])).fold(1.0, f32::min)
    }

    /// the heights of a new bridge's two ends: the highest ground (or water) across the deck's width at each end and up to
    /// END_REACH_M past it, + END_LIFT. Before, the end took the ground at the clicked point only, so a bank rising beside it or
    /// just past it stood over the deck and a car leaving the bridge struck it
    pub fn bridge_ends(&mut self, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
        let rough = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2) + (surface(b.0, b.1) - surface(a.0, a.1)).powi(2)).sqrt();
        let half = if rough >= SPAN_MIN { self.fit(rough).map_or(5.0, |f| f.1.half) } else { 5.0 };
        let l = (b.0 - a.0).hypot(b.1 - a.1).max(0.01);
        let (dx, dz) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        let end = |p: (f32, f32), out: (f32, f32)| {
            let mut y = f32::MIN;
            let steps = (half.ceil() as i32).max(1);
            for k in 0..=END_REACH_M as i32 {
                for s in -steps..=steps {
                    let side = s as f32 / steps as f32 * half;
                    let (x, z) = (p.0 + out.0 * k as f32 - out.1 * side, p.1 + out.1 * k as f32 + out.0 * side);
                    y = y.max(surface(x, z));
                }
            }
            y + END_LIFT
        };
        (end(a, (-dx, -dz)), end(b, (dx, dz)))
    }

    /// the sag a bridge keeps between two banks
    fn sag(d: &Deck, s: f32, ya: f32, yb: f32) -> f32 {
        d.stretched(s, 1.0).sag_kept(ya, yb, water() + WATER_CLEAR)
    }

    /// what a bridge between two points would be, for the panel
    pub fn bridge_plan(&mut self, a: (f32, f32), b: (f32, f32)) -> (String, u32) {
        let (ya, yb) = self.bridge_ends(a, b);
        let span = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2) + (yb - ya).powi(2)).sqrt();
        if span < SPAN_MIN {
            return (format!("{span:.0} m: too short, {SPAN_MIN:.0} m is the least"), ORANGE);
        }
        let most = self.span_max();
        if span > most {
            let hint = if self.b.single { " for one piece (C: chain of pieces)" } else { "" };
            return (format!("{span:.0} m: too long, {most:.0} m is the most{hint}"), RED);
        }
        if open_water(a.0, a.1) || open_water(b.0, b.1) {
            return (format!("{span:.0} m: both ends must be on land"), RED);
        }
        let Some((item, d, s, n)) = self.fit(span) else { return ("That bridge cannot be read".into(), RED) };
        let k = Self::chain_sag(&d, s, [a.0, ya, a.1], [b.0, yb, b.1], n);
        let flat = if k < 1.0 { ", flattened to clear the water" } else { "" };
        let item = item.rsplit('/').next().unwrap_or(item);
        if n > 1 {
            return (format!("{span:.0} m: chain of {n} x {item}, each {:.0} m (stretched {s:.2} times){flat}", span / n as f32), GREEN);
        }
        if span > SPAN_PLAIN {
            // the game's "near a bridge" ball is half the object's length: no race boards within it + 60 m, AI looks less far ahead
            return (format!("{span:.0} m in ONE piece: {item} stretched {s:.2} times{flat}. Texture smears; no race boards within {:.0} m of its middle", span / 2.0 + 60.0), ORANGE);
        }
        (format!("{span:.0} m: {item} stretched {s:.2} times{flat}"), GREEN)
    }

    pub(super) fn add_file(&mut self, table: u32, name: &str, plain: &[u8]) -> Result<(), String> {
        let (pak_name, stored): (&str, Vec<u8>) = match table {
            TABLE_OBJECTS => ("Objects.pak", plain.iter().map(|b| b ^ 0x80).collect()),
            TABLE_TEXTURES => ("Textures.pak", plain.to_vec()),
            _ => ("World.pak", plain.to_vec()),
        };
        let mut f = OpenOptions::new().append(true).open(game_dir().join("Data").join(pak_name)).map_err(|e| format!("{pak_name}: {e}"))?;
        let off = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())? as u32;
        f.write_all(&stored).map_err(|e| e.to_string())?;
        f.flush().map_err(|e| e.to_string())?;
        if !register(table, name, stored.len() as u32, off, (table == TABLE_OBJECTS).then_some(plain)) {
            return Err("the game's file table is full".into());
        }
        self.b.pending.push((table, name.to_string(), stored.len() as u32, off));
        Ok(())
    }

    /// the object to place for a stretch: the shipped one, or a stretched copy made once per length
    fn bridge_object(&mut self, item: &str, span: f32, s: f32, k: f32) -> Result<String, String> {
        let shipped = object_name(item);
        if bridge::same_shape(s, k) {
            return Ok(shipped);
        }
        let stem = bridge::custom_stem(item, span, k);
        let (obj, msh) = (format!("{stem}.obj"), format!("{stem}.msh"));
        if self.b.made.contains(&obj) || record(TABLE_OBJECTS, &obj).is_some() {
            return Ok(obj);
        }
        let text = read_text(&shipped).ok_or("no description of that bridge")?;
        let mesh = read_world(&mesh_of(&text).ok_or("no mesh line")?)?;
        let stretched = bridge::stretch(&mesh, s, k).ok_or("that mesh cannot be stretched")?;
        let described = bridge::describe(&text, &msh).ok_or("no mesh line")?;
        self.add_file(TABLE_WORLD, &msh, &stretched)?;
        self.add_file(TABLE_OBJECTS, &obj, &described)?;
        self.b.made.insert(obj.clone());
        Ok(obj)
    }

    /// put a bridge from point to point
    pub fn place_bridge(&mut self, a: (f32, f32), b: (f32, f32), join: (bool, bool)) {
        if !self.obj_ready() {
            return;
        }
        let (text, col) = self.bridge_plan(a, b);
        if col == RED {
            self.say(format!("No bridge. {text}"), RED);
            return;
        }
        let (ya, yb) = self.bridge_ends(a, b);
        let (pa, pb) = ([a.0, ya, a.1], [b.0, yb, b.1]);
        let span = ((pb[0] - pa[0]).powi(2) + (pb[1] - pa[1]).powi(2) + (pb[2] - pa[2]).powi(2)).sqrt();
        if span < SPAN_MIN {
            self.say(format!("No bridge. {text}"), ORANGE);
            return;
        }
        let Some((item, d, _, n)) = self.fit(span) else { return };
        // every piece of a chain is the same length, so its stretch comes from the first one and one mesh serves them all
        let (p0, q0) = bridge::piece(pa, pb, 0, n);
        let s = bridge::pose(p0, q0, &d).2;
        let k = Self::chain_sag(&d, s, pa, pb, n);
        let name = match self.bridge_object(item, span / n as f32, s, k) {
            Ok(n) => n,
            Err(e) => {
                self.say(format!("No bridge: {e}"), RED);
                return;
            }
        };
        let mut steps = Vec::new();
        for i in 0..n {
            let (p, q) = bridge::piece(pa, pb, i, n);
            let (pos, look, _) = bridge::pose(p, q, &d);
            let part = objtool::part_index(pos[0], pos[2]);
            match self.add_item(name.clone(), Pose::at(pos, look, part)) {
                Some(id) => steps.push(Step::Obj(ObjOp::Added(id))),
                None => break,
            }
        }
        if steps.len() != n {
            // a piece would not go in (a full part list): the pieces placed so far come out again, nothing half built stays
            let placed = steps.len();
            if placed > 0 {
                self.replay(&Step::Group(steps), true);
            }
            self.scan_decks();
            self.say(format!("No bridge: piece {} of {n} could not be placed", placed + 1), RED);
            return;
        }
        self.scan_decks();
        // no bank cut any more: placing a bridge changes nothing but the bridge (player 2026-11-08); ground over a
        // deck is the player's to lower with the terrain tool
        let mut said = text;
        let mut said_col = if col == ORANGE { ORANGE } else { GREEN };
        if self.b.line {
            let g = grid();
            let cells = raster(&[a, b]);
            let (e, r) = g.draw(KIND_ROAD, &cells, lane_value(255, d.half * 2.0), join, &mut |x, z| line_y(x, z));
            if !e.changes.is_empty() {
                self.note(&e, false);
                if r.unjoined > 0 || r.open > 0 {
                    said += ", line has an open end";
                    said_col = ORANGE;
                } else {
                    said += ", traffic line on it";
                }
                if r.crossed > 0 {
                    // the deck's line never joins or touches the road below: it links over those cells (inv_bridge fix A4)
                    said += &format!(", {:.0} m over the road below ({} cells skipped, link {:.0} m)", r.clear_m, r.crossed, r.longest_link_m);
                    if r.island_boxes > 0 {
                        said += &format!(": no new traffic on {} boxes unless 'AI follows my links' is on", r.island_boxes);
                    }
                    said_col = ORANGE;
                }
                steps.push(Step::Route(e));
            }
        }
        self.undo.push(Step::Group(steps));
        self.redo.clear();
        self.say(format!("Bridge placed: {said}"), said_col);
    }

    /// the solid things under the stretches of a new road that lie on water
    pub fn place_slabs(&mut self, pts: &[(f32, f32)], width: f32, asphalt: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        if !self.obj_ready() {
            return steps;
        }
        let wet = |x: f32, z: f32| open_water(x, z) && !on_deck(x, z);
        for rows in roadmesh::slabs(pts, width, &mut |x, z| road_bed(x, z), &wet) {
            let o = rows[0].0[2];
            let (v, t) = roadmesh::slab_mesh(&rows, o);
            self.b.slabs += 1;
            let stem = format!("{}Slab_{:06}_{:05}", bridge::FOLDER, (o[0] * 10.0).abs() as u32 + (o[2] * 10.0).abs() as u32 * 16, self.frame % 100_000);
            let (obj, msh) = (format!("{stem}.obj"), format!("{stem}.msh"));
            let tex = if asphalt { TEX_ASPHALT } else { TEX_DIRT };
            let Some(text) = read_text(&object_name(SLAB_STYLE)).and_then(|t| bridge::describe_road(&t, &msh, tex)) else { continue };
            if let Err(s) = self.add_file(TABLE_WORLD, &msh, &bridge::solid(&v, &t)).and_then(|_| self.add_file(TABLE_OBJECTS, &obj, &text)) {
                self.say(format!("No solid road on the water: {s}"), RED);
                continue;
            }
            let part = objtool::part_index(o[0], o[2]);
            let look = [o[0], o[1], o[2] + 100.0];
            if let Some(id) = self.add_item(obj, Pose::at(o, look, part)) {
                steps.push(Step::Obj(ObjOp::Added(id)));
            }
        }
        steps
    }

    /// the new files join the archive indexes. They are in the archives already.
    pub fn write_new_files(&mut self) -> Result<usize, String> {
        let n = self.b.pending.len();
        if n == 0 {
            return Ok(0);
        }
        let data = game_dir().join("Data");
        for (table, arc) in [(TABLE_OBJECTS, "Objects"), (TABLE_WORLD, "World"), (TABLE_TEXTURES, "Textures")] {
            if !self.b.pending.iter().any(|p| p.0 == table) {
                continue; // nothing new in this archive: its index stays as it is
            }
            let path = data.join(format!("{arc}.hdr"));
            let hdr = fs::read(&path).map_err(|e| format!("{arc}.hdr: {e}"))?;
            let mut index = pak::index(&hdr);
            for (t, name, size, off) in &self.b.pending {
                if *t == table {
                    pak::put(&mut index, name, *size, *off);
                }
            }
            let tmp = data.join(format!("{arc}.hdr.new"));
            fs::write(&tmp, pak::build(&index)).map_err(|e| format!("index: {e}"))?;
            fs::rename(&tmp, &path).map_err(|e| format!("index: {e}"))?;
        }
        self.b.pending.clear();
        Ok(n)
    }

    pub fn bridge_key(&mut self, vk: u32, repeat: bool) -> bool {
        match vk {
            0x5A | 0x58 if !repeat => {
                let n = STYLES.len();
                self.b.style = (self.b.style + if vk == 0x58 { 1 } else { n - 1 }) % n;
                let s = format!("Bridge: {}", STYLES[self.b.style].0);
                self.say(s, YELLOW);
                true
            }
            0x43 if !repeat => {
                self.b.single = !self.b.single;
                self.say(
                    if self.b.single {
                        format!("Bridges in ONE stretched piece, up to {SPAN_MAX:.0} m (past {SPAN_PLAIN:.0} m the texture smears and race boards stay far away)")
                    } else {
                        format!("Long bridges as a chain of pieces, up to {CHAIN_MAX:.0} m")
                    },
                    YELLOW,
                );
                true
            }
            0x52 if !repeat => {
                self.b.line = !self.b.line;
                self.say(if self.b.line { "New bridges get a traffic line" } else { "New bridges get no line: draw your own with tool 1" }.into(), YELLOW);
                true
            }
            _ => false,
        }
    }

    pub fn bridge_panel(&mut self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {
        let hint = if self.pts.is_empty() { "Left click: first bank    second click: other bank" } else { "Left click: other bank    Esc: cancel" };
        y = para(hud, x, y, hint, WHITE, line);
        y = para(hud, x, y, &format!(
                "{}    Z X change    R traffic line {}    C long bridges: {}",
                STYLES[self.b.style].0,
                if self.b.line { "on" } else { "off" },
                if self.b.single { "one stretched piece" } else { "chain of pieces" }
            ), YELLOW, line);
        if let (Some(&a), Some(b)) = (self.pts.first(), self.target()) {
            let (s, c) = self.bridge_plan(a, b);
            y = para(hud, x, y, &s, c, line);
        }
        y
    }

    /// the deck as it would come out: its two edges
    pub fn bridge_draw3d(&mut self) {
        let (Some(&a), Some(b)) = (self.pts.first(), self.target()) else { return };
        let (ya, yb) = self.bridge_ends(a, b);
        let span = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2) + (yb - ya).powi(2)).sqrt();
        if !(SPAN_MIN..=self.span_max()).contains(&span) {
            return;
        }
        let Some((_, d, s, pieces)) = self.fit(span) else { return };
        let d = d.stretched(s, Self::chain_sag(&d, s, [a.0, ya, a.1], [b.0, yb, b.1], pieces));
        let l = (b.0 - a.0).hypot(b.1 - a.1).max(0.01);
        let (nx, nz) = ((b.1 - a.1) / l * d.half, -(b.0 - a.0) / l * d.half);
        let n = ((span / PREVIEW_STEP) as usize).max(2);
        let at = |i: usize, side: f32| {
            let t = i as f32 / n as f32;
            // along its own piece: every piece of a chain has the whole deck shape
            let own = if i == n { 1.0 } else { (t * pieces as f32).fract() };
            v3(a.0 + (b.0 - a.0) * t + nx * side, ya + (yb - ya) * t + d.at(d.z0 + d.length() * own) + 0.3, a.1 + (b.1 - a.1) * t + nz * side)
        };
        for side in [-1.0, 1.0] {
            for i in 1..=n {
                line3(at(i - 1, side), at(i, side), YELLOW);
            }
        }
        line3(at(0, -1.0), at(0, 1.0), YELLOW);
        line3(at(n, -1.0), at(n, 1.0), YELLOW);
        // the joints of a chain
        for j in 1..pieces {
            let t = j as f32 / pieces as f32;
            let y = ya + (yb - ya) * t + 0.3;
            let (x, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            line3(v3(x - nx, y, z - nz), v3(x + nx, y, z + nz), ORANGE);
        }
    }
}
