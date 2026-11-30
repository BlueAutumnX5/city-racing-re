//! Grass brush, live. What grows where is one byte per 4 m cell, StaticObjectsPlaceMap.dat, which the game keeps in memory at 0x02505180:
//! 0 nothing, 1..84 grass, 85..169 grass + a tree, 170..255 a stone. A map part plants its kinds once from that (0x0042e930, one flag per
//! kind). Releasing a kind (0x004511b0) clears the flag, so the part can simply be planted again, the game's own way. The memory is the
//! truth: a save writes it out as it is.

use super::*;
use std::collections::BTreeMap;

const PLACE: u32 = 0x0250_5180;
const FIELD: u32 = 0x0263_F328;
const PART_TABLE: u32 = MAP + 0x158;
const P_ON: u32 = 0x114;
const CELLS_PER_PART: u32 = 30;
const PARTS_SIDE: u32 = 20;
const MAP_SIDE: u32 = 600;
const CELL_M: f32 = 4.0;
const WORLD: f32 = 1200.0;
const KIND_GRASS: u32 = 0;
const KIND_TREE: u32 = 1;
const KIND_STONE: u32 = 2;
const GROUP_PARKED: u32 = 1;
// the list tables of the field: two groups each, every list knows its part. A list holding HIDDEN belongs to no part for a moment
const GROUP_STEP: u32 = 0x640;
const TREE_LISTS: u32 = FIELD + 0xCA4;
const TREE_COUNTS: u32 = FIELD + 0x1924;
const TREE_PART: u32 = 0x14;
const STONE_LISTS: u32 = FIELD + 0x1930;
const STONE_COUNTS: u32 = FIELD + 0x25B0;
const STONE_PART: u32 = 8;
const HIDDEN: u32 = 0xFFFF_FFFF;
const TREE_FROM: u8 = 85;
const STONE_FROM: u8 = 170;
const GRASS_VALUE: u8 = 42;
const REFRESH_FRAMES: u32 = 15;
pub(super) const BRUSH_MIN: f32 = 4.0;
pub(super) const BRUSH_MAX: f32 = 40.0;
const BRUSH_STEP: f32 = 2.0;
// a cell grows at most 10 tufts and a part holds 0x1000: over that the game stops on a message box, so the brush stops first
const GRASS_CELLS_MAX: u32 = 400;
const MODES: [&str; 7] = ["Remove grass", "Add grass", "Remove everything (grass, trees, rocks)", "Plant a tree (click)",
                          "Plant trees", "Plant rocks", "Remove trees and rocks"];
/// tool 7 NATURE (player 2026-11-19: "change number 7 from Grass to Nature, then make it so we can generate rocks too
/// ... Nature tool act like a mass brush"; modal: a density setting). R walks the modes in this order
const ORDER: [usize; 7] = [1, 0, 4, 5, 3, 6, 2];
const MODE_DEL_GRASS: usize = 0;
const MODE_ADD_GRASS: usize = 1;
const MODE_DEL_ALL: usize = 2;
pub(super) const MODE_TREES: usize = 4;
pub(super) const MODE_ROCKS: usize = 5;
const MODE_DEL_TR: usize = 6;
/// what a painted rock's cell holds (170..255: one stone, no grass)
const STONE_VALUE: u8 = 200;
/// a part's stone list holds 200 too (CreateFieldObject: "Stones objects too much!", blocking)
const STONE_CELLS_MAX: u32 = 190;
/// trees / rocks go into this share of the cells under the brush (, . change it)
pub(super) const DENSITY_MIN: f32 = 0.05;
const DENSITY_STEP: f32 = 0.05;
/// the mode that plants ONE tree in the cell under the cursor per click (player 2026-11-19, modal "Trees stay nature":
/// a tree's crown is built by the game's tree code, so trees stay generated - moving one = remove it, plant one)
const MODE_TREE: usize = 3;
/// what a planted tree's cell holds: grass + a tree (85..169)
const TREE_VALUE: u8 = 127;
/// a part's tree list holds 200 (CreateFieldObject 0x00450880: over it a BLOCKING message box): the brush stops first
const TREE_CELLS_MAX: u32 = 190;

type Release = extern "thiscall" fn(u32, u32, u32, u32);
type Plant = extern "thiscall" fn(u32, u32);
type Show = extern "thiscall" fn(u32, u32, u32);

fn rd(a: u32) -> u32 {
    unsafe { (a as usize as *const u32).read_unaligned() }
}

fn wr(a: u32, v: u32) {
    unsafe { (a as usize as *mut u32).write_unaligned(v) }
}

fn cell(i: u32) -> u8 {
    unsafe { *((PLACE + i) as usize as *const u8) }
}

fn set_cell(i: u32, v: u8) {
    unsafe { *((PLACE + i) as usize as *mut u8) = v }
}

pub fn part_of_cell(i: u32) -> u32 {
    (i / MAP_SIDE) / CELLS_PER_PART * PARTS_SIDE + (i % MAP_SIDE) / CELLS_PER_PART
}

/// which kinds of plant a value of the map means, as a mask
fn kinds(v: u8) -> u32 {
    match v {
        0 => 0,
        v if v < TREE_FROM => 1 << KIND_GRASS,
        v if v < STONE_FROM => 1 << KIND_GRASS | 1 << KIND_TREE,
        _ => 1 << KIND_STONE,
    }
}

fn stone_cells(part: u32) -> u32 {
    let (zz, xx) = (part / PARTS_SIDE, part % PARTS_SIDE);
    let mut n = 0;
    for r in 0..CELLS_PER_PART {
        for c in 0..CELLS_PER_PART {
            n += (cell((zz * CELLS_PER_PART + r) * MAP_SIDE + xx * CELLS_PER_PART + c) >= STONE_FROM) as u32;
        }
    }
    n
}

/// a cell's fixed coin for one stroke (0..1): holding the brush over a spot does not fill it in
fn coin(i: u32, seed: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ seed.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn tree_cells(part: u32) -> u32 {
    let (zz, xx) = (part / PARTS_SIDE, part % PARTS_SIDE);
    let mut n = 0;
    for r in 0..CELLS_PER_PART {
        for c in 0..CELLS_PER_PART {
            let v = cell((zz * CELLS_PER_PART + r) * MAP_SIDE + xx * CELLS_PER_PART + c);
            n += (v >= TREE_FROM && v < STONE_FROM) as u32;
        }
    }
    n
}

fn grass_cells(part: u32) -> u32 {
    let (zz, xx) = (part / PARTS_SIDE, part % PARTS_SIDE);
    let mut n = 0;
    for r in 0..CELLS_PER_PART {
        for c in 0..CELLS_PER_PART {
            let v = cell((zz * CELLS_PER_PART + r) * MAP_SIDE + xx * CELLS_PER_PART + c);
            n += (v != 0 && v < STONE_FROM) as u32;
        }
    }
    n
}

/// every tree and stone list of a part, in both groups, changes owner
fn relabel(from: u32, to: u32) {
    for g in 0..2 {
        for (lists, counts, field) in [(TREE_LISTS, TREE_COUNTS, TREE_PART), (STONE_LISTS, STONE_COUNTS, STONE_PART)] {
            for i in 0..rd(counts + g * 4) {
                let list = rd(lists + g * GROUP_STEP + i * 4);
                if list != 0 && rd(list + field) == from {
                    wr(list + field, to);
                }
            }
        }
    }
}

/// Plant one part again from the map. Finished lists are in one of two groups, 0 active and 1 parked. Parking a part parks ALL its plants
/// and their data is gone (it went into the D3D buffer when they came in), and the release of a kind starts by parking the part. So when
/// trees or stones changed the whole cycle is done as the game does it: release all three from group 1 (0x0042e887 does the same), plant
/// all three, bring the part in (0x004321bc). The price is the look of the part's trees: 0x0044da20 shuffles a leaf point list shared by
/// every tree of a model, so a crown depends on every tree built before it and a tree built again gets a new one.
/// When only grass changed the trees must not be built again: for that moment the part's tree and stone lists belong to no part, and
/// release and bring-in, which find lists by their part, leave them alone.
/// A part that is not in plants from the map by itself when it comes in.
fn replant(part: u32, changed: u32) {
    let p = rd(PART_TABLE + part * 4);
    if p == 0 || rd(p + P_ON) == 0 {
        return;
    }
    if changed & (1 << KIND_TREE | 1 << KIND_STONE) == 0 {
        let release: Release = unsafe { transmute(0x0045_11B0usize) };
        let plant: Plant = unsafe { transmute(0x0042_E930usize) };
        let show: Show = unsafe { transmute(0x0045_0BC0usize) };
        relabel(p, HIDDEN);
        release(FIELD, KIND_GRASS, p, GROUP_PARKED);
        plant(p, KIND_GRASS);
        show(FIELD, GROUP_PARKED, p);
        relabel(HIDDEN, p);
        return;
    }
    let release: Release = unsafe { transmute(0x0045_11B0usize) };
    let plant: Plant = unsafe { transmute(0x0042_E930usize) };
    let show: Show = unsafe { transmute(0x0045_0BC0usize) };
    for kind in [KIND_GRASS, KIND_TREE, KIND_STONE] {
        release(FIELD, kind, p, GROUP_PARKED);
    }
    for kind in [KIND_GRASS, KIND_TREE, KIND_STONE] {
        plant(p, kind);
    }
    show(FIELD, GROUP_PARKED, p);
}

/// cells that changed, with what they were
#[derive(Default)]
pub struct GrassOp {
    cells: Vec<(u32, u8, u8)>,
}

impl GrassOp {
    /// one cell: (index, was, now)
    pub fn one(i: u32, was: u8, now: u8) -> GrassOp {
        GrassOp { cells: vec![(i, was, now)] }
    }
}

/// what the map generates in a cell: 1 = a tree, 2 = a stone (KIND_*), else 0
pub fn plant_kind_of(v: u8) -> u32 {
    if v >= STONE_FROM { KIND_STONE } else if v >= TREE_FROM { KIND_TREE } else { 0 }
}

/// the map cell a point is in (None off the map)
pub fn cell_at(x: f32, z: f32) -> Option<u32> {
    let c = ((x + WORLD) / CELL_M).floor();
    let r = ((WORLD - z) / CELL_M).floor();
    if c < 0.0 || r < 0.0 || c >= MAP_SIDE as f32 || r >= MAP_SIDE as f32 {
        return None;
    }
    Some(r as u32 * MAP_SIDE + c as u32)
}

pub fn cell_value(i: u32) -> u8 {
    cell(i)
}

/// what a taken plant leaves in its cell: a stone's cell had nothing else, a tree's keeps its grass
pub fn after_taking(v: u8) -> u8 {
    if v >= STONE_FROM { 0 } else if v >= TREE_FROM { GRASS_VALUE } else { v }
}

/// every tree and stone the map generated that is shown now (group 0 = in the world, of parts streamed in): (object,
/// KIND_TREE or KIND_STONE). They are not objects of the object lists: the place map makes them (0x0042e930 ->
/// 0x00450880; a stone 0x0044e820, a tree 0x0044d670, models Data/Static/Nature/{Stones,Trees}/Main%02dS%d.obj)
pub fn shown_plants() -> Vec<(u32, u32)> {
    shown_kinds(true)
}

/// only the stones (tool 4 takes stones; trees stay generated, player 2026-11-19)
pub fn shown_stones() -> Vec<(u32, u32)> {
    shown_kinds(false)
}

fn shown_kinds(trees: bool) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for (lists, counts, field, kind) in [(TREE_LISTS, TREE_COUNTS, TREE_PART, KIND_TREE),
                                         (STONE_LISTS, STONE_COUNTS, STONE_PART, KIND_STONE)] {
        if kind == KIND_TREE && !trees {
            continue;
        }
        for i in 0..rd(counts).min(GROUP_STEP / 4) {
            let list = rd(lists + i * 4);
            if list == 0 {
                continue;
            }
            let p = rd(list + field);
            if p == 0 || p == HIDDEN || rd(p + P_ON) == 0 {
                continue;
            }
            let (arr, n) = (rd(list), rd(list + 4));
            if arr == 0 {
                continue;
            }
            for k in 0..n.min(200) {
                let o = rd(arr + k * 4);
                if o != 0 {
                    out.push((o, kind));
                }
            }
        }
    }
    out
}

#[derive(Default)]
pub struct GrassTool {
    pub mode: usize,
    pub brush: f32,
    /// trees / rocks: the share of cells planted (0.05..1)
    pub density: f32,
    seed: u32,
    held: bool,
    full: bool,
    stroke: BTreeMap<u32, (u8, u8)>,
    waiting: BTreeMap<u32, u32>, // parts to plant again, and which kinds of plant changed there
    pub dirty: bool,
}

impl GrassTool {
    pub fn new() -> Self {
        GrassTool { brush: 12.0, mode: MODE_ADD_GRASS, density: 0.25, ..Self::default() }
    }

    pub fn unsaved(&self) -> bool {
        self.dirty
    }
}

impl Ed {
    /// the land under these height samples moved: the plants on the cells round them grow again on the new ground
    pub fn ground_moved(&mut self, samples: &[u32]) {
        let map = Ed::plants_bytes();
        for &s in samples {
            let (r, c) = (s / MAP_SIDE, s % MAP_SIDE);
            for rr in r.saturating_sub(1)..=r {
                for cc in c.saturating_sub(1)..=c {
                    let i = rr * MAP_SIDE + cc;
                    let k = kinds(map[i as usize]);
                    if k != 0 {
                        *self.gr.waiting.entry(part_of_cell(i)).or_insert(0) |= k;
                    }
                }
            }
        }
    }

    /// a cell's map value changed: its part must be planted again
    pub fn plants_changed(&mut self, i: u32, old: u8, new: u8) {
        let changed = kinds(old) ^ kinds(new);
        if changed != 0 {
            *self.gr.waiting.entry(part_of_cell(i)).or_insert(0) |= changed;
        }
    }

    pub fn restore_plants(&mut self, list: &[(u32, u8)], clear: bool) {
        for &(i, v) in list {
            let now = if clear { 0 } else { v };
            self.plants_changed(i, cell(i), now);
            set_cell(i, now);
        }
        self.gr.dirty |= !list.is_empty();
    }

    pub fn grass_flush(&mut self) {
        for (part, changed) in core::mem::take(&mut self.gr.waiting) {
            replant(part, changed);
        }
    }

    pub fn grass_frame(&mut self) {
        if self.gr.held {
            self.grass_step();
        }
        if !self.gr.waiting.is_empty() && (!self.gr.held || self.frame % REFRESH_FRAMES == 0) {
            self.grass_flush();
        }
    }

    fn grass_step(&mut self) {
        let Some(p) = self.hit else { return };
        let (mode, r) = (self.gr.mode, self.gr.brush);
        let (c0, c1) = (((p.x - r + WORLD) / CELL_M) as i32, ((p.x + r + WORLD) / CELL_M) as i32);
        let (r0, r1) = (((WORLD - p.z - r) / CELL_M) as i32, ((WORLD - p.z + r) / CELL_M) as i32);
        for row in r0.max(0)..=r1.min(MAP_SIDE as i32 - 1) {
            for col in c0.max(0)..=c1.min(MAP_SIDE as i32 - 1) {
                let (x, z) = (-WORLD + (col as f32 + 0.5) * CELL_M, WORLD - (row as f32 + 0.5) * CELL_M);
                if (x - p.x).hypot(z - p.z) > r {
                    continue;
                }
                let i = row as u32 * MAP_SIDE + col as u32;
                let v = cell(i);
                let lucky = coin(i, self.gr.seed) < self.gr.density;
                let new = match mode {
                    MODE_DEL_GRASS if v < TREE_FROM => 0,
                    MODE_ADD_GRASS if v == 0 => GRASS_VALUE,
                    MODE_DEL_ALL => 0,
                    MODE_TREES if v < TREE_FROM && lucky => TREE_VALUE,
                    MODE_ROCKS if v < TREE_FROM && lucky => STONE_VALUE,
                    MODE_DEL_TR if v >= STONE_FROM => 0,
                    MODE_DEL_TR if v >= TREE_FROM => GRASS_VALUE,
                    _ => v,
                };
                if new == v {
                    continue;
                }
                let part = part_of_cell(i);
                let full = match new {
                    TREE_VALUE => tree_cells(part) >= TREE_CELLS_MAX,
                    STONE_VALUE => stone_cells(part) >= STONE_CELLS_MAX,
                    0 => false,
                    _ => v == 0 && grass_cells(part) >= GRASS_CELLS_MAX,
                };
                if full {
                    self.gr.full = true;
                    continue;
                }
                set_cell(i, new);
                self.plants_changed(i, v, new);
                self.gr.stroke.entry(i).or_insert((v, new)).1 = new;
            }
        }
    }

    pub fn grass_press(&mut self) {
        if self.gr.mode == MODE_TREE {
            self.plant_tree();
            return;
        }
        self.gr.held = true;
        self.gr.full = false;
        self.gr.seed = self.gr.seed.wrapping_add(0x6D2B_79F5);
        self.grass_step();
    }

    /// one tree in the cell under the cursor, the game's own way: the cell becomes 'grass + a tree' and the part plants
    /// again (its model and tilt come from the part's random stream, like every generated tree - which is also why
    /// adding one can change the model / tilt of some LATER trees of that part)
    fn plant_tree(&mut self) {
        let Some(p) = self.hit else {
            self.say("Point at the ground first".into(), ORANGE);
            return;
        };
        let Some(i) = cell_at(p.x, p.z) else { return };
        let v = cell(i);
        if v >= TREE_FROM && v < STONE_FROM {
            self.say("There is a tree in this cell already".into(), ORANGE);
            return;
        }
        if v >= STONE_FROM {
            self.say("A stone stands in this cell: remove it first (R: Remove grass, trees and stones)".into(), ORANGE);
            return;
        }
        if tree_cells(part_of_cell(i)) >= TREE_CELLS_MAX {
            self.say("This part of the map cannot hold more trees (the game allows 200)".into(), ORANGE);
            return;
        }
        let op = GrassOp { cells: vec![(i, v, TREE_VALUE)] };
        self.replay_grass(&op, false);
        self.undo.push(Step::Grass(op));
        self.redo.clear();
        self.say("Planted a tree (the game picks its model and tilt)".into(), GREEN);
    }

    pub fn grass_release(&mut self) {
        if self.gr.mode == MODE_TREE || !self.gr.held {
            return;
        }
        self.gr.held = false;
        self.grass_flush();
        let cells: Vec<(u32, u8, u8)> = core::mem::take(&mut self.gr.stroke).into_iter().filter(|e| e.1 .0 != e.1 .1).map(|(i, (o, n))| (i, o, n)).collect();
        if cells.is_empty() {
            if self.gr.full {
                self.say("This part of the map cannot hold more (the game allows 200 trees, 200 rocks per 120 m part)".into(), ORANGE);
            }
            return;
        }
        self.gr.dirty = true;
        let n = cells.len();
        self.undo.push(Step::Grass(GrassOp { cells }));
        self.redo.clear();
        let (s, c) = if self.gr.full { (format!("{n} cells changed, this part of the map is now full"), ORANGE) } else { (format!("{}: {n} cells", MODES[self.gr.mode]), GREEN) };
        self.say(s, c);
    }

    pub fn replay_grass(&mut self, op: &GrassOp, undo: bool) {
        for &(i, old, new) in &op.cells {
            let (from, to) = if undo { (new, old) } else { (old, new) };
            set_cell(i, to);
            self.plants_changed(i, from, to);
        }
        self.gr.dirty = true;
        self.grass_flush();
    }

    /// the game's copy of the map, as it is now
    pub fn plants_bytes() -> &'static [u8] {
        unsafe { core::slice::from_raw_parts(PLACE as usize as *const u8, (MAP_SIDE * MAP_SIDE) as usize) }
    }

    pub fn grass_key(&mut self, vk: u32, repeat: bool) -> bool {
        match vk {
            0x52 if !repeat => {
                let k = ORDER.iter().position(|&m| m == self.gr.mode).unwrap_or(0);
                self.gr.mode = ORDER[(k + 1) % ORDER.len()];
                let s = format!("Nature: {}", MODES[self.gr.mode]);
                self.say(s, YELLOW);
                true
            }
            VK_OEM_COMMA | VK_OEM_PERIOD => {
                self.gr.density = (self.gr.density + if vk == VK_OEM_PERIOD { DENSITY_STEP } else { -DENSITY_STEP }).clamp(DENSITY_MIN, 1.0);
                let s = format!("Density {:.0} %", self.gr.density * 100.0);
                self.say(s, YELLOW);
                true
            }
            VK_OEM_4 | VK_OEM_6 => {
                self.gr.brush = (self.gr.brush + if vk == VK_OEM_6 { BRUSH_STEP } else { -BRUSH_STEP }).clamp(BRUSH_MIN, BRUSH_MAX);
                let s = format!("Brush size {:.0} m", self.gr.brush);
                self.say(s, YELLOW);
                true
            }
            _ => false,
        }
    }

    pub fn grass_panel(&self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {
        y = para(hud, x, y, if self.gr.mode == MODE_TREE { "Left click: a tree in the 4 m cell under the cursor" } else { "Hold left mouse: paint    [ ] brush size" }, WHITE, line);
        y = para(hud, x, y, &format!("{}    R change", MODES[self.gr.mode]), YELLOW, line);
        if self.gr.mode == MODE_TREES || self.gr.mode == MODE_ROCKS {
            y = para(hud, x, y, &format!("Density {:.0} % of the cells    , . change    (the game picks each model and tilt)",
                                         self.gr.density * 100.0), WHITE, line);
        }
        y
    }

    pub fn grass_draw3d(&self) {
        if let Some(p) = self.hit {
            if self.gr.mode == MODE_TREE {
                ring((p.x, p.z), CELL_M * 0.5, GREEN); // one cell
            } else {
                ring((p.x, p.z), self.gr.brush, GREEN);
            }
        }
    }
}
