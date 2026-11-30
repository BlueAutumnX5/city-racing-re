//! Buildings and objects, live. Every change of an object goes through the game's own add (0x00453d10) and destroy
//! (0x004540c0), the same two calls a map load and a map unload make, so physics, lights, sounds, shadows and sub-parts
//! are always right. Each part of the map lists its objects at +0x324; the manager only holds the parts near the camera.
//! A save APPENDS the changed lists to Objects.pak and repoints Objects.hdr: nothing shipped is overwritten, and the game,
//! which read the index at startup, carries on undisturbed.

use super::*;
use crate::cam::{ray_box, Frame};
use crate::gizmo::{self, Basis, Mode, WORLD_UP};
use crate::objfile::{self, Entry};
use std::collections::BTreeSet;

const MGR: u32 = 0x026B_1AA0;
const MGR_COUNT: u32 = MGR + 0x5000;
const LIST_CAP: u32 = 0x1400;
const PART_N: u32 = MAP + 0x10C;
const PART_TABLE: u32 = MAP + 0x158;
const P_ON: u32 = 0x114; // the part is streamed in: its objects are in the manager
const P_LIST: u32 = 0x324;
const P_COUNT: u32 = 0x5324;
const P_NEAR: u32 = 0x5328; // decor and lamps of the part are awake
const O_MODEL: u32 = 0x8A4;
const O_NAME: u32 = 0x8C8;
const O_TYPE: u32 = 0x9D0;
const O_INDEX: u32 = 0x9D4;
const O_ACTIVE: u32 = 0xA34;
const M_MIN: u32 = 0x25C;
const M_SIZE: u32 = 0x29C;
const M_SPOTS: u32 = 0x3B4;
const M_SPOT: u32 = 0x3F4;
const T_BRIDGE: u32 = 0x80;
/// what a fence copy of a bridge (and an imported model) is to the game: a BUILDING (0x100). NOT GTYPE_STATIC (0x10): the object
/// manager draws only the class masks 0x180 (bridge, building) and 0x600 (decor, lamp) (0x00421746 / 0x004217c8), so a static one
/// had physics but was never drawn (live 2026-11-27: a fence's railing vanished, imported models were invisible). A building is
/// drawn in the bridges' pass with their fade and is in none of the bridge rules
const FENCE_TYPE: &str = "GTYPE_BUILDING";
/// the radius of the ball the game's "near a bridge" test uses (0x00453fc0: r + margin)
const O_NEAR_R: u32 = 0x8B4;
/// the stock margin round a bridge's ball where no race board stands (0x004406b8)
const BOARD_MARGIN_M: f32 = 60.0;
/// an imported model with no picture of its own wears the asphalt
const IMPORT_FALLBACK_TEX: &str = "Data/Landscape/Surfaces/Roads02.bmp";
use crate::import;
const T_BUILDING: u32 = 0x100;
const T_WOKEN: u32 = 0x600; // decor + lamps sleep with their part
const WORKSHOPS: (u32, u32) = (0x026B_6DA8, 0x026B_70AC);
const AVTOSHOPS: (u32, u32) = (0x026B_6AA8, 0x026B_70A8);
const SHOP_CAP: u32 = 64;
const SCREENS: u32 = 0x0264_8FA8; // the ad screens' list: 128 places and no check in the game
const SCREEN_CAP: u32 = 120;
const DETAILS: u32 = 0x012C_C120;
const UP: [f32; 3] = [0.0, 1.0, 0.0];

const VK_SHIFT: i32 = 0x10;
const VK_TAB: u32 = 0x09;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_HOME: u32 = 0x24;
const VK_DELETE: u32 = 0x2E;
const TURN: f32 = 5.0;
const TURN_FINE: f32 = 1.0;
const LIFT: f32 = 0.25;
const LIFT_FINE: f32 = 0.05;
const DRAG_PX: i32 = 4;
const MOVE_MIN: f32 = 0.05;
const JOIN_FRAMES: u32 = 150; // quick presses of one key are one undo step
const LOOK_M: f32 = 100.0;
const THICK: f32 = 0.0007;

type Add = extern "thiscall" fn(u32, *const u8, *const f32, *const f32, *const f32, i32) -> u32;
type Destroy = extern "thiscall" fn(u32, u32);
type Reg = extern "thiscall" fn(u32, u32, u32);
type Wake = extern "thiscall" fn(u32, u32);
type SetZ = extern "thiscall" fn(u32, u32) -> u32;

fn rd(a: u32) -> u32 {
    unsafe { (a as usize as *const u32).read_unaligned() }
}

fn wr(a: u32, v: u32) {
    unsafe { (a as usize as *mut u32).write_unaligned(v) }
}

pub fn name_of(obj: u32) -> String {
    cstr(obj + O_NAME, 256)
}

/// the bridges in a part's object list
pub fn bridges_of(i: usize) -> Vec<u32> {
    let part = part_ptr(i);
    if part == 0 {
        return Vec::new();
    }
    (0..rd(part + P_COUNT).min(LIST_CAP)).map(|k| rd(part + P_LIST + k * 4)).filter(|&o| o != 0 && rd(o + O_TYPE) == T_BRIDGE).collect()
}

fn cstr(a: u32, max: usize) -> String {
    let mut s = String::new();
    for i in 0..max {
        let b = unsafe { *((a as usize + i) as *const u8) };
        if b == 0 {
            break;
        }
        s.push(b as char);
    }
    s
}

fn same_name(a: &str, b: &str) -> bool {
    let tidy = |s: &str| s.replace('\\', "/").to_ascii_lowercase();
    tidy(a) == tidy(b)
}

pub fn frame_of(obj: u32) -> Frame {
    Frame { r: read_v3(obj), u: read_v3(obj + 0x10), f: read_v3(obj + 0x20), t: read_v3(obj + 0x30) }
}

/// the mesh box in the object's own coordinates
fn bounds(obj: u32) -> Option<(V3, V3)> {
    let m = rd(obj + O_MODEL);
    if m == 0 {
        return None;
    }
    let (a, s) = (rd(m + M_MIN), rd(m + M_SIZE));
    if a == 0 || s == 0 {
        return None;
    }
    let min = read_v3(a);
    Some((min, min.add(read_v3(s))))
}

fn part_ptr(i: usize) -> u32 {
    rd(PART_TABLE + i as u32 * 4)
}

pub fn part_index(x: f32, z: f32) -> usize {
    let (xx, zz) = objfile::part_of(x, z);
    (zz * rd(PART_N) as i32 + xx) as usize
}

fn is_shop(name: &str) -> bool {
    name.contains("/WorkShops") || name.contains("/AvtoShops")
}

/// a shop is also a point in one of two lists, written at placement. The game never takes one out, so do it here.
fn shop_forget(obj: u32) {
    if rd(obj + O_TYPE) != T_BUILDING {
        return;
    }
    let m = rd(obj + O_MODEL);
    if m == 0 || rd(m + M_SPOTS) == 0 {
        return;
    }
    let p = frame_of(obj).to_world(read_v3(rd(m + M_SPOT)));
    for (base, count) in [WORKSHOPS, AVTOSHOPS] {
        let n = rd(count).min(SHOP_CAP);
        for i in 0..n {
            let d = read_v3(base + i * 12).sub(p);
            if d.dot(d) < 0.01 {
                for k in i + 1..n {
                    for w in 0..3 {
                        wr(base + (k - 1) * 12 + w * 4, rd(base + k * 12 + w * 4));
                    }
                }
                wr(count, n - 1);
                return;
            }
        }
    }
}

#[derive(Clone)]
pub struct Pose {
    pos: [f32; 3],
    look: [f32; 3],
    /// the up the game builds the matrix with: (0, 1, 0) unless the object rolls
    up: [f32; 3],
    part: usize,
    raw: Option<String>,
}

impl Pose {
    pub fn at(pos: [f32; 3], look: [f32; 3], part: usize) -> Pose {
        Pose { pos, look, up: UP, part, raw: None }
    }
}

pub struct Item {
    obj: u32, // 0: dead, or not loaded (cafes and rubbish at Details 0)
    alive: bool,
    name: String,
    pose: Pose,
}

impl Item {
    fn entry(&self) -> Entry {
        Entry { name: self.name.clone(), pos: self.pose.pos, look: self.pose.look, raw: self.pose.raw.clone(), up: rolled(self.pose.up).then_some(self.pose.up) }
    }
    fn short(&self) -> &str {
        self.name.strip_prefix("Data/Static/").unwrap_or(&self.name)
    }
}

pub enum ObjOp {
    Moved { id: usize, from: Pose, to: Pose, frame: u32 },
    Added(usize),
    Deleted(usize),
    /// a new model (a scaled copy, or back to the base): (name, pose) before and after
    Restyled { id: usize, from: (String, Pose), to: (String, Pose) },
}

struct Drag {
    id: usize,
    from: Pose,
    dx: f32,
    dz: f32,
    rise: f32,
    px: i32,
    py: i32,
    moving: bool,
}

#[derive(Default)]
pub struct ObjTool {
    ready: bool,
    failed: bool,
    items: Vec<Item>,
    locked: BTreeSet<usize>,
    pub dirty: BTreeSet<usize>,
    backed_up: bool,
    hover: Option<usize>,
    sel: Option<usize>,
    drag: Option<Drag>,
    carry: Option<usize>,
    palette: Vec<String>,
    pal: usize,
    last_ms: u32,
    pub mode: Mode,
    pub world: bool,
    pub gsnap: bool,
    gdrag: Option<GDrag>,
    twist: Option<Twist>,
    field: Option<(usize, String)>,
    carry_rise: f32,
    /// a tree or stone the place map generated, under the cursor and nearer than any object: (game object, kind)
    hover_plant: Option<(u32, u32)>,
}

impl Ed {
    fn load_items(&mut self) -> Result<(), String> {
        let data = game_dir().join("Data");
        let hdr = fs::read(data.join("Objects.hdr")).map_err(|e| format!("Objects.hdr: {e}"))?;
        let pak = fs::read(data.join("Objects.pak")).map_err(|e| format!("Objects.pak: {e}"))?;
        let n = rd(PART_N) as i32;
        if n != objfile::PARTS {
            return Err(format!("{n} parts per side, expected {}", objfile::PARTS));
        }
        let skip_extras = rd(DETAILS) == 0;
        for zz in 0..n {
            for xx in 0..n {
                let i = (zz * n + xx) as usize;
                let list = pak::find(&hdr, &objfile::part_file(xx, zz)).map_or(Vec::new(), |(s, o)| {
                    let t: Vec<u8> = pak[o as usize..(o + s) as usize].iter().map(|b| b ^ 0x80).collect();
                    objfile::parse(&t)
                });
                let part = part_ptr(i);
                let live = rd(part + P_COUNT);
                let extra = |e: &Entry| skip_extras && (e.name.contains("/Cafes/") || e.name.contains("/Garbages/"));
                if list.iter().filter(|e| !extra(e)).count() as u32 != live {
                    self.o.locked.insert(i);
                }
                let mut k = 0;
                for e in list {
                    let mut obj = 0;
                    if !extra(&e) && !self.o.locked.contains(&i) {
                        obj = rd(part + P_LIST + k * 4);
                        k += 1;
                        if !same_name(&cstr(obj + O_NAME, 256), &e.name) {
                            self.o.locked.insert(i);
                            obj = 0;
                        }
                    }
                    let pose = Pose { pos: e.pos, look: e.look, up: e.up.unwrap_or(UP), part: i, raw: e.raw };
                    self.o.items.push(Item { obj, alive: true, name: e.name, pose });
                }
            }
        }
        // a part that failed half way has live pointers in it: none of them may be used
        let locked = self.o.locked.clone();
        for it in self.o.items.iter_mut().filter(|it| locked.contains(&it.pose.part)) {
            it.obj = 0;
        }
        self.o.palette = pak::index(&hdr)
            .into_iter()
            .map(|r| r.name.iter().map(|&b| b as char).collect::<String>())
            // the editor's own copies (stretched bridges, slabs, scaled models) come from their tools, not from this list (live
            // 2026-11-12: N placed a road-on-water slab, the first name in the index)
            .filter(|s| s.starts_with("Data/Static/") && s.to_ascii_lowercase().ends_with(".obj") && (!s.contains("/Custom/") || import::is_imported(s)))
            .collect();
        Ok(())
    }

    /// the first time the tool opens
    pub fn obj_ready(&mut self) -> bool {
        if self.o.ready {
            return true;
        }
        if self.o.failed {
            return false;
        }
        match self.load_items() {
            Ok(()) => {
                self.o.ready = true;
                let n = self.o.items.len();
                let l = self.o.locked.len();
                self.say(format!("{n} objects in {} models{}", self.o.palette.len(), if l > 0 { format!(", {l} parts read only") } else { String::new() }), GREEN);
                true
            }
            Err(s) => {
                self.o.failed = true;
                self.say(format!("Objects unavailable: {s}"), RED);
                false
            }
        }
    }

    /// a new object at a pose. None: the game would not have it, and it said why.
    pub fn add_item(&mut self, name: String, pose: Pose) -> Option<usize> {
        let part = pose.part;
        self.o.items.push(Item { obj: 0, alive: true, name, pose });
        let id = self.o.items.len() - 1;
        if self.spawn(id) {
            self.o.dirty.insert(part);
            Some(id)
        } else {
            self.o.items[id].alive = false;
            None
        }
    }

    /// put an item into the game
    fn spawn(&mut self, id: usize) -> bool {
        let it = &self.o.items[id];
        let part = part_ptr(it.pose.part);
        let count = rd(part + P_COUNT);
        if count >= LIST_CAP || rd(MGR_COUNT) >= LIST_CAP {
            self.say("Too many objects here".into(), RED);
            return false;
        }
        if is_shop(&it.name) && (rd(WORKSHOPS.1) >= SHOP_CAP || rd(AVTOSHOPS.1) >= SHOP_CAP) {
            self.say("Too many shops".into(), RED);
            return false;
        }
        if it.name.contains("InfoScreen") && rd(SCREENS) >= SCREEN_CAP {
            self.say("Too many ad screens".into(), RED);
            return false;
        }
        let mut name = it.name.chars().map(|c| c as u8).collect::<Vec<u8>>();
        name.push(0);
        let add: Add = unsafe { transmute(0x0045_3D10usize) };
        let obj = add(MGR, name.as_ptr(), it.pose.pos.as_ptr(), it.pose.look.as_ptr(), it.pose.up.as_ptr(), -1);
        if obj == 0 {
            self.say("The game refused the object".into(), RED);
            return false;
        }
        wr(part + P_LIST + count * 4, obj);
        wr(obj + O_INDEX, count);
        wr(part + P_COUNT, count + 1);
        if rd(part + P_ON) == 0 {
            let remove: Reg = unsafe { transmute(0x0045_3E20usize) };
            remove(MGR, obj, 1);
        }
        if rd(obj + O_TYPE) & T_WOKEN != 0 {
            let wake: Wake = unsafe { transmute(0x0045_3180usize) };
            wake(obj, (rd(part + P_NEAR) != 0) as u32);
        }
        self.o.items[id].obj = obj;
        true
    }

    /// take an item out of the game
    fn unspawn(&mut self, id: usize) {
        let it = &mut self.o.items[id];
        let obj = it.obj;
        if obj == 0 {
            return;
        }
        it.obj = 0;
        let part = part_ptr(it.pose.part);
        let (list, n) = (part + P_LIST, rd(part + P_COUNT));
        if let Some(i) = (0..n).find(|&i| rd(list + i * 4) == obj) {
            for k in i + 1..n {
                let o = rd(list + k * 4);
                wr(list + (k - 1) * 4, o);
                wr(o + O_INDEX, k - 1);
            }
            wr(list + (n - 1) * 4, 0);
            wr(part + P_COUNT, n - 1);
        }
        shop_forget(obj);
        // the manager's remove lowers its count even when the object is not listed, so it must be listed
        let m = rd(MGR_COUNT);
        if !(0..m).any(|i| rd(MGR + i * 4) == obj) {
            let register: Reg = unsafe { transmute(0x0045_3DF0usize) };
            register(MGR, obj, 0);
        }
        let destroy: Destroy = unsafe { transmute(0x0045_40C0usize) };
        destroy(MGR, obj);
    }

    fn set_pose(&mut self, id: usize, p: Pose) -> bool {
        let t = unsafe { GetTickCount() };
        self.unspawn(id);
        self.o.dirty.insert(self.o.items[id].pose.part);
        self.o.dirty.insert(p.part);
        self.o.items[id].pose = p;
        let ok = self.spawn(id);
        self.o.last_ms = unsafe { GetTickCount() }.wrapping_sub(t);
        ok
    }

    /// the item's pose with its position changed, in the part the new position falls in unless that part is read only
    fn moved_pose(&self, id: usize, pos: [f32; 3]) -> Pose {
        let p = &self.o.items[id].pose;
        let look = [p.look[0] + pos[0] - p.pos[0], p.look[1] + pos[1] - p.pos[1], p.look[2] + pos[2] - p.pos[2]];
        let new = part_index(pos[0], pos[2]);
        Pose { pos, look, up: p.up, part: if self.o.locked.contains(&new) { p.part } else { new }, raw: None }
    }

    /// a key press changed the selected object: quick presses add up to one undo step
    fn nudge(&mut self, id: usize, p: Pose) {
        let from = self.o.items[id].pose.clone();
        if !self.set_pose(id, p.clone()) {
            return;
        }
        let f = self.frame;
        if let Some(Step::Obj(ObjOp::Moved { id: i, to, frame, .. })) = self.undo.last_mut() {
            if *i == id && f.wrapping_sub(*frame) < JOIN_FRAMES {
                *to = p;
                *frame = f;
                return;
            }
        }
        self.undo.push(Step::Obj(ObjOp::Moved { id, from, to: p, frame: f }));
        self.redo.clear();
    }

    /// how far along the cursor ray the LAND is. Objects in front of it can be picked, under the water or under a deck too
    /// (player 2026-11-20: "objects below the water, I can't seem to select it" - the cut-off was the water's surface)
    fn land_t(&self, eye: V3, dir: V3) -> f32 {
        hit_ground(eye, dir, REACH_M, &mut |x, z| sample(HEIGHTS as usize as *const f32, x, z)).map_or(f32::MAX, |p| p.sub(eye).dot(dir))
    }

    /// everything under the cursor, nearest first. A bridge's box is huge, so bridges come after everything else.
    fn under_cursor(&self) -> Vec<usize> {
        let eye = self.view.eye;
        let dir = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        let ground = self.land_t(eye, dir);
        let mut found: Vec<(bool, f32, usize)> = Vec::new();
        for (i, it) in self.o.items.iter().enumerate() {
            let obj = it.obj;
            if obj == 0 || rd(obj + O_ACTIVE) == 0 {
                continue;
            }
            let is_bridge = rd(obj + O_TYPE) == T_BRIDGE;
            if !is_bridge && rd(part_ptr(it.pose.part) + P_ON) == 0 {
                continue;
            }
            let Some((a, b)) = bounds(obj) else { continue };
            let m = frame_of(obj);
            if let Some(t) = ray_box(m.point_in(eye), m.dir_in(dir), a, b) {
                if t < ground {
                    found.push((is_bridge, t, i));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        found.into_iter().map(|f| f.2).collect()
    }

    /// how far along the cursor ray a game object's box is hit (None: missed, or behind the ground)
    fn ray_t(&self, obj: u32) -> Option<f32> {
        let eye = self.view.eye;
        let dir = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        let ground = self.land_t(eye, dir);
        let (a, b) = bounds(obj)?;
        let m = frame_of(obj);
        ray_box(m.point_in(eye), m.dir_in(dir), a, b).filter(|&t| t < ground)
    }

    /// the nearest tree or stone the place map generated under the cursor: (game object, kind, distance)
    fn plant_under_cursor(&self) -> Option<(u32, u32, f32)> {
        let mut best: Option<(u32, u32, f32)> = None;
        for (obj, kind) in grasstool::shown_plants() {
            if let Some(t) = self.ray_t(obj) {
                if best.map_or(true, |b| t < b.2) {
                    best = Some((obj, kind, t));
                }
            }
        }
        best
    }

    /// a generated plant under the cursor that is NEARER than the first object there
    fn plant_first(&self, here: &[usize]) -> Option<(u32, u32)> {
        let (obj, kind, t) = self.plant_under_cursor()?;
        let item_t = here.first().and_then(|&i| {
            let o = self.o.items[i].obj;
            if o == 0 { None } else { self.ray_t(o) }
        });
        if item_t.map_or(true, |it| t < it) { Some((obj, kind)) } else { None }
    }

    /// TAKE a tree or stone the place map generated (player 2026-11-16: "these rocks ... still can't be moved with the
    /// editor"; modal: a click turns it into an object, rocks and trees): the same model at the same frame becomes an
    /// object of the part, and its map cell stops generating it (a stone's cell gets nothing, a tree's keeps its grass).
    /// One undo step. None: refused, and it said why.
    fn take_plant(&mut self, obj: u32, kind: u32) -> Option<usize> {
        if kind != 2 {
            self.say("Trees stay generated: use tool 7 to remove one and Plant a tree".into(), ORANGE);
            return None;
        }
        // everything is read before the part is planted again: that frees this object
        let (a, b) = (rd(obj + O_INDEX), rd(obj + 0xC3C));
        let folder = if kind == 1 { "Trees" } else { "Stones" };
        if !(1..=99).contains(&a) || !(1..=9).contains(&b) {
            self.say(format!("This {} is not one the map made", folder.to_lowercase()), ORANGE);
            return None;
        }
        let name = format!("Data/Static/Nature/{folder}/Main{a:02}S{b}.obj");
        let m = frame_of(obj);
        let unit = |v: V3| (v.dot(v).sqrt() - 1.0).abs() < 0.02;
        if !unit(m.f) || !unit(m.u) || !unit(m.r) {
            self.say("This one is scaled: it cannot become an object".into(), ORANGE);
            return None;
        }
        let pos = [m.t.x, m.t.y, m.t.z];
        let look = [pos[0] + m.f.x * LOOK_M, pos[1] + m.f.y * LOOK_M, pos[2] + m.f.z * LOOK_M];
        let up = [m.u.x, m.u.y, m.u.z];
        let part = part_index(pos[0], pos[2]);
        if self.o.locked.contains(&part) {
            self.say("This part of the map is read only".into(), ORANGE);
            return None;
        }
        let Some(cell) = grasstool::cell_at(pos[0], pos[2]) else {
            self.say("Off the map".into(), ORANGE);
            return None;
        };
        let was = grasstool::cell_value(cell);
        if grasstool::plant_kind_of(was) != kind {
            self.say(format!("Its map cell does not make a {} (value {was})", if kind == 1 { "tree" } else { "stone" }), ORANGE);
            return None;
        }
        let now = grasstool::after_taking(was);
        let op = grasstool::GrassOp::one(cell, was, now);
        self.replay_grass(&op, false);
        let pose = Pose { pos, look, up, part, raw: None };
        let Some(id) = self.add_item(name, pose) else {
            self.replay_grass(&op, true);
            return None;
        };
        self.undo.push(Step::Group(vec![Step::Grass(op), Step::Obj(ObjOp::Added(id))]));
        self.redo.clear();
        let s = format!("Took a generated {}: {} is an object now - drag, turn, raise or delete it",
                        if kind == 1 { "tree" } else { "stone" }, self.o.items[id].short());
        self.say(s, GREEN);
        Some(id)
    }

    /// what an object stands on: a bridge's deck too, but a bridge itself stands on the ground
    fn floor(&self, id: usize, x: f32, z: f32) -> f32 {
        if self.o.items[id].name.contains("/Bridges/") {
            surface(x, z)
        } else {
            bridgetool::top(x, z)
        }
    }

    fn cursor_pos(&self, id: usize, dx: f32, dz: f32, rise: f32) -> Option<[f32; 3]> {
        let p = self.hit?;
        let (x, z) = (p.x + dx, p.z + dz);
        Some([x, self.floor(id, x, z) + rise, z])
    }

    fn follow(&mut self, id: usize, dx: f32, dz: f32, rise: f32) {
        let Some(pos) = self.cursor_pos(id, dx, dz, rise) else { return };
        let was = self.o.items[id].pose.pos;
        if (pos[0] - was[0]).abs() + (pos[1] - was[1]).abs() + (pos[2] - was[2]).abs() > MOVE_MIN {
            let p = self.moved_pose(id, pos);
            self.set_pose(id, p);
        }
    }

    pub fn obj_frame(&mut self) {
        // a generated plant is the game's, created and FREED as parts are planted again or stream: the pointer is only good for
        // the frame it was found in. Every path that does not look for it again forgets it (the 2026-11-24 Editor crash: a
        // carry / drag kept the old pointer and obj_draw3d read the freed plant)
        self.o.hover_plant = None;
        if !self.obj_ready() {
            return;
        }
        if let Some(id) = self.o.carry {
            self.o.hover = None;
            if self.o.twist.is_some() {
                self.twist_apply();
            } else {
                let rise = self.o.carry_rise;
                self.follow(id, 0.0, 0.0, rise);
            }
            return;
        }
        if self.o.gdrag.is_some() {
            self.o.hover = None;
            self.gizmo_frame_drag();
            return;
        }
        if let Some(d) = &mut self.o.drag {
            self.o.hover = None;
            if !d.moving && ((self.mx - d.px).abs() > DRAG_PX || (self.my - d.py).abs() > DRAG_PX) {
                d.moving = true;
            }
            if d.moving {
                let (id, dx, dz, rise) = (d.id, d.dx, d.dz, d.rise);
                self.follow(id, dx, dz, rise);
            }
            return;
        }
        let here = self.under_cursor();
        self.o.hover_plant = self.plant_first(&here);
        self.o.hover = if self.o.hover_plant.is_some() { None } else { here.first().copied() };
    }

    pub fn obj_press(&mut self) {
        if !self.obj_ready() {
            return;
        }
        if let Some(id) = self.o.carry.take() {
            self.o.sel = Some(id);
            self.undo.push(Step::Obj(ObjOp::Added(id)));
            self.redo.clear();
            let s = format!("Placed {}", self.o.items[id].short());
            self.say(s, GREEN);
            return;
        }
        if self.gizmo_press() {
            return;
        }
        // a generated tree / stone nearer than any object: it becomes an object here, then the click goes on as on one
        let mut here = self.under_cursor();
        if let Some((obj, kind)) = self.plant_first(&here).filter(|p| p.1 == 2) {
            self.o.hover_plant = None;
            match self.take_plant(obj, kind) {
                Some(id) => {
                    here = vec![id];
                    self.o.sel = None;
                }
                None => return,
            }
        }
        // the selected object stays selected when it is under the cursor: Tab may have reached it behind another one
        let picked = self.o.sel.filter(|s| here.contains(s)).or(here.first().copied());
        self.o.sel = picked;
        let (Some(id), Some(p)) = (picked, self.hit) else { return };
        let from = self.o.items[id].pose.clone();
        let rise = from.pos[1] - self.floor(id, from.pos[0], from.pos[2]);
        self.o.drag = Some(Drag { id, dx: from.pos[0] - p.x, dz: from.pos[2] - p.z, from, rise, px: self.mx, py: self.my, moving: false });
    }

    pub fn obj_release(&mut self) {
        self.gizmo_release();
        let Some(d) = self.o.drag.take() else { return };
        if d.moving {
            let to = self.o.items[d.id].pose.clone();
            self.undo.push(Step::Obj(ObjOp::Moved { id: d.id, from: d.from, to, frame: self.frame.wrapping_sub(JOIN_FRAMES) }));
            self.redo.clear();
            let s = format!("Moved, took {} ms", self.o.last_ms);
            self.say(s, GREEN);
        }
    }

    /// drop whatever is on the cursor. True when something was.
    pub fn obj_cancel(&mut self) -> bool {
        self.o.field = None;
        self.o.twist = None;
        self.obj_release();
        let Some(id) = self.o.carry.take() else { return false };
        self.unspawn(id);
        self.o.items[id].alive = false;
        self.say("Cancelled".into(), GREY);
        true
    }

    fn start_carry(&mut self, name: String, look: [f32; 3], up: [f32; 3]) {
        let Some(p) = self.hit else {
            self.say("Point at the ground first".into(), ORANGE);
            return;
        };
        let pos = [p.x, if name.contains("/Bridges/") { surface(p.x, p.z) } else { bridgetool::top(p.x, p.z) }, p.z];
        let part = part_index(pos[0], pos[2]);
        if self.o.locked.contains(&part) {
            self.say("This part of the map is read only".into(), ORANGE);
            return;
        }
        let pose = Pose { pos, look: [pos[0] + look[0], pos[1] + look[1], pos[2] + look[2]], up, part, raw: None };
        self.o.carry_rise = 0.0;
        self.o.items.push(Item { obj: 0, alive: true, name, pose });
        let id = self.o.items.len() - 1;
        if self.spawn(id) {
            self.o.dirty.insert(part);
            self.o.carry = Some(id);
            self.o.sel = None;
            self.say("Left click places it. Hold right + move the mouse: twist it. Quick right click or Esc cancels. Wheel: up / down".into(), YELLOW);
        } else {
            self.o.items[id].alive = false;
        }
    }

    fn palette_step(&mut self, up: bool, jump: bool) {
        let n = self.o.palette.len();
        if n == 0 {
            return;
        }
        let folder = |s: &str| s.rsplit_once('/').map_or(String::new(), |t| t.0.to_string());
        let here = folder(&self.o.palette[self.o.pal]);
        for _ in 0..n {
            self.o.pal = (self.o.pal + if up { 1 } else { n - 1 }) % n;
            if !jump || folder(&self.o.palette[self.o.pal]) != here {
                break;
            }
        }
    }

    /// keys of the object tool. False: not one of ours.
    pub fn obj_key(&mut self, vk: u32, repeat: bool) -> bool {
        if !self.obj_ready() {
            return false;
        }
        let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
        match vk {
            VK_OEM_4 | VK_OEM_6 => {
                self.palette_step(vk == VK_OEM_6, shift);
                let s = format!("Next new object: {}", self.pal_name());
                self.say(s, YELLOW);
                return true;
            }
            0x47 | 0x52 | 0x42 if !repeat => {
                self.o.mode = match vk {
                    0x47 => Mode::Move,
                    0x52 => Mode::Rotate,
                    _ => Mode::Scale,
                };
                let s = match self.o.mode {
                    Mode::Move => "Move: drag an arrow (Ctrl snaps 0.25 m, Shift 1 m)",
                    Mode::Rotate => "Rotate: drag a ring (Ctrl snaps 15 degrees, Shift 5)",
                    Mode::Scale => "Scale: drag an axis end, Shift at the press scales evenly. Each new size saves a copy of the model",
                };
                self.say(s.into(), YELLOW);
                return true;
            }
            0x4C if !repeat => {
                self.o.world = !self.o.world;
                self.say(if self.o.world { "Gizmo on the world's axes" } else { "Gizmo on the object's own axes" }.into(), YELLOW);
                return true;
            }
            0x50 if !repeat => {
                self.o.gsnap = !self.o.gsnap;
                self.say(if self.o.gsnap { "Snapping on (Ctrl: free)" } else { "Snapping off (Ctrl: snap)" }.into(), YELLOW);
                return true;
            }
            0x47 | 0x52 | 0x42 | 0x4C | 0x50 => return true,
            0x4E if !repeat => {
                self.obj_cancel();
                if let Some(n) = self.o.palette.get(self.o.pal).cloned() {
                    self.start_carry(n, [0.0, 0.0, LOOK_M], UP);
                }
                return true;
            }
            0x49 if !repeat => {
                self.obj_cancel();
                self.import_models();
                return true;
            }
            0x49 => return true,
            _ => {}
        }
        if vk == VK_TAB {
            if !repeat {
                let here = self.under_cursor();
                if here.is_empty() {
                    self.say("Nothing under the cursor".into(), GREY);
                } else {
                    let next = self.o.sel.and_then(|s| here.iter().position(|&h| h == s)).map_or(0, |i| (i + 1) % here.len());
                    self.o.sel = Some(here[next]);
                    let s = format!("Object {} of {} here", next + 1, here.len());
                    self.say(s, YELLOW);
                }
            }
            return true;
        }
        let Some(id) = self.o.sel.filter(|&i| self.o.items[i].obj != 0) else {
            return matches!(vk, VK_PRIOR | VK_NEXT | VK_HOME | VK_DELETE | 0x5A | 0x58 | 0x43 | 0x46);
        };
        match vk {
            0x5A | 0x58 => {
                let step = if shift { TURN_FINE } else { TURN };
                let deg = if vk == 0x58 { step } else { -step };
                let mut p = self.o.items[id].pose.clone();
                p.look = objfile::turned(p.pos, p.look, deg);
                p.raw = None;
                self.nudge(id, p);
                let p = &self.o.items[id].pose;
                let s = format!("Heading {:.0} degrees, {} ms", objfile::heading(p.pos, p.look), self.o.last_ms);
                self.say(s, YELLOW);
            }
            VK_PRIOR | VK_NEXT => {
                let step = if shift { LIFT_FINE } else { LIFT };
                let mut pos = self.o.items[id].pose.pos;
                pos[1] += if vk == VK_PRIOR { step } else { -step };
                let p = self.moved_pose(id, pos);
                self.nudge(id, p);
                let pos = self.o.items[id].pose.pos;
                let s = format!("{:.2} m above the ground", pos[1] - self.floor(id, pos[0], pos[2]));
                self.say(s, YELLOW);
            }
            VK_HOME if !repeat => {
                let mut pos = self.o.items[id].pose.pos;
                pos[1] = self.floor(id, pos[0], pos[2]);
                let p = self.moved_pose(id, pos);
                self.nudge(id, p);
                self.say("On the ground".into(), YELLOW);
            }
            VK_DELETE if !repeat => {
                self.o.dirty.insert(self.o.items[id].pose.part);
                self.unspawn(id);
                self.o.items[id].alive = false;
                self.o.sel = None;
                self.undo.push(Step::Obj(ObjOp::Deleted(id)));
                self.redo.clear();
                let s = format!("Deleted {}", self.o.items[id].short());
                self.say(s, GREEN);
            }
            0x43 if !repeat => {
                let it = &self.o.items[id];
                let (name, p) = (it.name.clone(), &it.pose);
                let look = [p.look[0] - p.pos[0], p.look[1] - p.pos[1], p.look[2] - p.pos[2]];
                let up = p.up;
                self.start_carry(name, look, up);
            }
            0x46 if !repeat => self.toggle_fence(id),
            0x43 | 0x46 | VK_HOME | VK_DELETE => {}
            _ => return false,
        }
        true
    }

    /// the land under some objects moved: each keeps standing on it as before. Bridges stay, the terrain tool keeps their ends.
    pub fn objects_follow(&mut self, old: &[f32], new: &[f32], area: (f32, f32, f32, f32)) -> Vec<ObjOp> {
        let mut out = Vec::new();
        for id in 0..self.o.items.len() {
            let it = &self.o.items[id];
            // obj 0: skipped at Details 0 (cafes, rubbish) or in a read only part; respawning it would bring back what the game left out
            if !it.alive || it.obj == 0 || it.name.contains("/Bridges/") {
                continue;
            }
            let p = it.pose.pos;
            if p[0] < area.0 || p[0] > area.2 || p[2] < area.1 || p[2] > area.3 {
                continue;
            }
            let lift = crate::terrain::lift_at(old, new, p[0], p[2]);
            if lift.abs() < 0.005 {
                continue;
            }
            let from = it.pose.clone();
            let to = self.moved_pose(id, [p[0], p[1] + lift, p[2]]);
            self.set_pose(id, to.clone());
            out.push(ObjOp::Moved { id, from, to, frame: 0 });
        }
        out
    }

    /// undo or redo one object step
    pub fn replay_obj(&mut self, op: &ObjOp, undo: bool) {
        match op {
            ObjOp::Moved { id, from, to, .. } => {
                let p = if undo { from } else { to };
                self.set_pose(*id, p.clone());
                self.o.sel = Some(*id);
            }
            ObjOp::Restyled { id, from, to } => {
                let (n, p) = if undo { from } else { to };
                self.o.items[*id].name = n.clone();
                self.set_pose(*id, p.clone());
                self.o.sel = Some(*id);
            }
            ObjOp::Added(id) | ObjOp::Deleted(id) => {
                let bring_back = matches!(op, ObjOp::Added(_)) != undo;
                self.o.dirty.insert(self.o.items[*id].pose.part);
                if bring_back {
                    self.o.items[*id].alive = true;
                    self.spawn(*id);
                    self.o.sel = Some(*id);
                } else {
                    self.unspawn(*id);
                    self.o.items[*id].alive = false;
                    if self.o.sel == Some(*id) {
                        self.o.sel = None;
                    }
                }
            }
        }
    }

    pub fn write_objects(&mut self) -> Result<usize, String> {
        let data = game_dir().join("Data");
        let hdr = fs::read(data.join("Objects.hdr")).map_err(|e| format!("Objects.hdr: {e}"))?;
        if !self.o.backed_up {
            let edits = game_dir().join("Edits");
            fs::create_dir_all(&edits).map_err(|e| format!("Edits folder: {e}"))?;
            for i in (1..5).rev() {
                let _ = fs::rename(edits.join(format!("objects-index-{i}.hdr")), edits.join(format!("objects-index-{}.hdr", i + 1)));
            }
            fs::write(edits.join("objects-index-1.hdr"), &hdr).map_err(|e| format!("backup: {e}"))?;
            self.o.backed_up = true;
        }
        let mut index = pak::index(&hdr);
        let mut f = OpenOptions::new().append(true).open(data.join("Objects.pak")).map_err(|e| format!("Objects.pak: {e}"))?;
        let mut end = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())? as u32;
        let n = rd(PART_N) as usize;
        let parts: Vec<usize> = self.o.dirty.iter().copied().collect();
        for &i in &parts {
            let list: Vec<Entry> = self.o.items.iter().filter(|it| it.alive && it.pose.part == i).map(Item::entry).collect();
            let text: Vec<u8> = objfile::write(&list).iter().map(|b| b ^ 0x80).collect();
            f.write_all(&text).map_err(|e| e.to_string())?;
            pak::put(&mut index, &objfile::part_file((i % n) as i32, (i / n) as i32), text.len() as u32, end);
            end += text.len() as u32;
        }
        f.flush().map_err(|e| e.to_string())?;
        drop(f);
        // the payloads are safely in: only now does the index point at them
        let tmp = data.join("Objects.hdr.new");
        fs::write(&tmp, pak::build(&index)).map_err(|e| format!("index: {e}"))?;
        fs::rename(&tmp, data.join("Objects.hdr")).map_err(|e| format!("index: {e}"))?;
        self.o.dirty.clear();
        Ok(parts.len())
    }

    fn pal_name(&self) -> String {
        let s = self.o.palette.get(self.o.pal).map_or("", |s| s.as_str());
        s.strip_prefix("Data/Static/").unwrap_or(s).to_string()
    }

    pub fn obj_draw3d(&self) {
        let eye = self.view.eye;
        // still in the game's live plant list right now? (it may have been freed since obj_frame found it)
        let plant = self.o.hover_plant.map(|p| p.0).filter(|&p| grasstool::shown_plants().iter().any(|&(o, _)| o == p));
        let box_of = |id: usize, col: u32| {
            let obj = if id == usize::MAX { plant.unwrap_or(0) } else { self.o.items[id].obj };
            if obj == 0 {
                return;
            }
            let Some((a, b)) = bounds(obj) else { return };
            let m = frame_of(obj);
            let c = |x: bool, y: bool, z: bool| {
                m.to_world(v3(if x { b.x } else { a.x }, if y { b.y } else { a.y }, if z { b.z } else { a.z }))
            };
            // two lines a hair apart read as one thick one at any distance
            let thick = |p: V3, q: V3| {
                line3(p, q, col);
                let d = p.sub(eye).dot(p.sub(eye)).sqrt() * THICK;
                line3(p.add(v3(d, d, 0.0)), q.add(v3(d, d, 0.0)), col);
                line3(p.add(v3(0.0, -d, d)), q.add(v3(0.0, -d, d)), col);
            };
            for &(x, z) in &[(false, false), (true, false), (true, true), (false, true)] {
                thick(c(x, false, z), c(x, true, z));
                thick(c(x, false, z), c(!z, false, x));
                thick(c(x, true, z), c(!z, true, x));
            }
        };
        // the outline shows through whatever stands in front of it
        let z: SetZ = unsafe { transmute(0x0040_B000usize) };
        z(RENDER, 0);
        if let Some(i) = self.o.hover {
            if self.o.sel != Some(i) {
                box_of(i, WHITE);
            }
        }
        if let (Some((_, kind)), Some(_)) = (self.o.hover_plant, plant) {
            box_of(usize::MAX, if kind == 2 { ORANGE } else { GREY }); // a stone: a click takes it; a tree: tool 7
        }
        if let Some(i) = self.o.sel {
            box_of(i, YELLOW);
        }
        if let Some(i) = self.o.carry {
            box_of(i, GREEN);
        }
        // a bridge under the cursor or selected: the game's "near a bridge" ball (yellow) and the race boards' 60 m beyond (orange)
        for i in [self.o.hover, self.o.sel].into_iter().flatten() {
            if let Some((x, z, r)) = Self::bridge_zone(self.o.items[i].obj) {
                ring((x, z), r, YELLOW);
                ring((x, z), r + BOARD_MARGIN_M, ORANGE);
            }
        }
        self.gizmo_draw3d();
        z(RENDER, 1);
    }

    pub fn obj_panel(&self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {
        let shown = self.o.carry.or(self.o.sel).or(self.o.hover);
        let s = match shown {
            Some(i) => {
                let it = &self.o.items[i];
                let p = &it.pose;
                format!("{}  at {:.0}, {:.0}  height {:.1}  heading {:.0}", it.short(), p.pos[0], p.pos[2], p.pos[1], objfile::heading(p.pos, p.look))
            }
            None => match self.o.hover_plant {
                Some((_, 1)) => "Generated tree: trees stay generated (their leaves need it). Move one with tool 7: \
                                 remove it, then Plant a tree".to_string(),
                Some(_) => "Generated stone (from the ground map): click to take it - it becomes an object".to_string(),
                None => "Point at an object".to_string(),
            },
        };
        y = para(hud, x, y, &s, if self.o.sel.is_some() { YELLOW } else { WHITE }, line);
        if let Some(i) = shown {
            let it = &self.o.items[i];
            if gizmo::is_fence(&it.name) {
                y = para(hud, x, y, "A FENCE (a bridge model with no bridge rules: race boards may stand near it).  F: a bridge again", GREEN, line);
            } else if let Some((_, _, r)) = Self::bridge_zone(it.obj) {
                y = para(hud, x, y, &format!("A BRIDGE: cars on it ignore the land, the AI slows near it, no race boards within {:.0} m (orange ring).  F: make it a fence", r + BOARD_MARGIN_M), ORANGE, line);
            }
        }
        let roll = if roll_ok() { "roll on" } else { "roll needs 'Object roll'" };
        y = para(hud, x, y, &format!("Gizmo: {}  G R B    {}  L    snap {}  P    {roll}", self.o.mode.name(), if self.o.world { "world axes" } else { "own axes" }, if self.o.gsnap { "on" } else { "off" }), YELLOW, line);
        y = para(hud, x, y, "Left: select, drag moves, drag a handle    Tab: next one here    Z X turn    PgUp PgDn / wheel raise    Home ground", WHITE, line);
        y = para(hud, x, y, "C copy    Del delete    N place new (hold right: twist)    [ ] choose new    Shift: finer / next folder / wheel sizes", WHITE, line);
        para(hud, x, y, &format!("New: {}", self.pal_name()), GREY, line)
    }
}

// ---- the gizmo: Move / Rotate / Scale handles, the gravity-gun twist, the wheel, number fields ----------------------------------

const ROLL_HOOK: u32 = 0x0042_96E2; // the objup extra's jump: the loader then reads "Object up direction:"
const TWIST_DEG: f32 = 0.4; // per raw mouse count
const TWIST_SNAP: f32 = 15.0;
const TWIST_STILL: i32 = 4; // counts: less than this and a quick right click still cancels, as before
const ROT_SNAP: f32 = 15.0;
const ROT_SNAP_FINE: f32 = 5.0;
const MOVE_SNAP: f32 = 0.25;
const MOVE_SNAP_BIG: f32 = 1.0;
const VK_MENU: i32 = 0x12;
const FIELDS: [&str; 9] = ["X", "Y", "Z", "Heading", "Pitch", "Roll", "Size X", "Size Y", "Size Z"];

/// the running game reads an object's up line (the `objup` extra is in this exe): roll is saved, so it may be edited
pub fn roll_ok() -> bool {
    unsafe { *(ROLL_HOOK as usize as *const u8) == 0xE9 }
}

fn rolled(up: [f32; 3]) -> bool {
    up[0].abs() > 1e-4 || up[2].abs() > 1e-4 || (up[1] - 1.0).abs() > 1e-4
}

fn key_down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

impl Pose {
    pub fn basis(&self) -> Basis {
        let f = v3(self.look[0] - self.pos[0], self.look[1] - self.pos[1], self.look[2] - self.pos[2]);
        Basis::of(f, v3(self.up[0], self.up[1], self.up[2]))
            .or_else(|| Basis::of(f, WORLD_UP))
            .unwrap_or(Basis { r: v3(1.0, 0.0, 0.0), u: WORLD_UP, f: v3(0.0, 0.0, 1.0) })
    }

    /// the same object turned to a frame. Its up is stored only when it really rolls: a pitched object keeps (0, 1, 0), which the
    /// game turns into exactly the same matrix, so nothing new is written for it
    fn with_basis(&self, b: &Basis) -> Pose {
        let p = self.pos;
        let roll = b.angles().2;
        let up = if roll.abs() < 0.01 { UP } else { [b.u.x, b.u.y, b.u.z] };
        Pose { pos: p, look: [p[0] + b.f.x * LOOK_M, p[1] + b.f.y * LOOK_M, p[2] + b.f.z * LOOK_M], up, part: self.part, raw: None }
    }
}

pub struct GDrag {
    id: usize,
    k: usize,
    from: Pose,
    item: Basis,
    axis: V3,
    c: V3,
    t0: f32,
    v0: Option<V3>,
    mx0: i32,
    scale0: [f32; 3],
    scale: [f32; 3],
    uniform: bool,
    applied: f32,
}

pub struct Twist {
    id: usize,
    from: Pose,
    cam_r: V3,
    dx: i32,
    dy: i32,
    moved: i32,
    applied: (f32, f32, f32),
}

impl Ed {
    /// the gizmo's axes on an object: its own, or the world's; scaling always works on the model's own axes
    fn gizmo_axes(&self, id: usize) -> Basis {
        let own = self.o.items[id].pose.basis();
        if self.o.mode == Mode::Scale || !self.o.world {
            own
        } else {
            Basis { r: v3(1.0, 0.0, 0.0), u: WORLD_UP, f: v3(0.0, 0.0, 1.0) }
        }
    }

    /// the object the gizmo is on: the selected one, when nothing is carried or twisted
    fn gizmo_target(&self) -> Option<usize> {
        if self.o.carry.is_some() || self.o.twist.is_some() {
            return None;
        }
        self.o.sel.filter(|&i| self.o.items[i].obj != 0 && self.o.items[i].alive)
    }

    fn gizmo_frame(&self, id: usize) -> (V3, Basis, f32) {
        let p = self.o.items[id].pose.pos;
        let c = v3(p[0], p[1], p[2]);
        let len = (c.sub(self.view.eye).dot(c.sub(self.view.eye))).sqrt() * gizmo::HANDLE_K;
        (c, self.gizmo_axes(id), len.max(0.5))
    }

    fn gizmo_lines(&self, id: usize) -> Vec<Vec<V3>> {
        let (c, b, len) = self.gizmo_frame(id);
        (0..3).map(|k| gizmo::handle(self.o.mode, c, &b, k, len)).collect()
    }

    /// a press on a handle starts a gizmo drag. True: it did.
    fn gizmo_press(&mut self) -> bool {
        let Some(id) = self.gizmo_target() else { return false };
        let lines: Vec<Vec<Option<(f32, f32)>>> =
            self.gizmo_lines(id).iter().map(|l| l.iter().map(|&p| self.view.project(p, self.w, self.h)).collect()).collect();
        let Some(k) = gizmo::pick((self.mx as f32, self.my as f32), &lines) else { return false };
        let (c, b, len) = self.gizmo_frame(id);
        let axis = b.axis(k);
        let eye = self.view.eye;
        let ray = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        let it = &self.o.items[id];
        let scale0 = gizmo::parse_scaled(&it.name).1.map(|v| v as f32 / 100.0);
        let t0 = gizmo::ray_axis(eye, ray, c, axis).unwrap_or(len);
        let v0 = gizmo::ray_plane(eye, ray, c, axis).map(|h| h.sub(c));
        self.o.gdrag = Some(GDrag {
            id,
            k,
            from: it.pose.clone(),
            item: it.pose.basis(),
            axis,
            c,
            t0: if self.o.mode == Mode::Scale { t0.max(len * 0.2) } else { t0 },
            v0,
            mx0: self.mx,
            scale0,
            scale: scale0,
            uniform: key_down(VK_SHIFT),
            applied: 0.0,
        });
        let s = match self.o.mode {
            Mode::Move => format!("Moving along {}", ["X", "Y", "Z"][k]),
            Mode::Rotate => format!("Turning round {}", ["X", "Y", "Z"][k]),
            Mode::Scale => if key_down(VK_SHIFT) { "Scaling evenly".to_string() } else { format!("Scaling {}", ["X", "Y", "Z"][k]) },
        };
        self.say(s, YELLOW);
        true
    }

    fn snapping(&self) -> bool {
        self.o.gsnap != key_down(VK_CONTROL)
    }

    /// a pose moved to `pos`, its turn and roll kept, in the part the point falls in
    fn shifted(&self, from: &Pose, pos: [f32; 3]) -> Pose {
        let look = [from.look[0] + pos[0] - from.pos[0], from.look[1] + pos[1] - from.pos[1], from.look[2] + pos[2] - from.pos[2]];
        let new = part_index(pos[0], pos[2]);
        Pose { pos, look, up: from.up, part: if self.o.locked.contains(&new) { from.part } else { new }, raw: None }
    }

    /// every frame of a gizmo drag
    fn gizmo_frame_drag(&mut self) {
        let Some(g) = &self.o.gdrag else { return };
        let eye = self.view.eye;
        let ray = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        let (id, from, axis, c) = (g.id, g.from.clone(), g.axis, g.c);
        match self.o.mode {
            Mode::Move => {
                let Some(t) = gizmo::ray_axis(eye, ray, c, axis) else { return };
                let mut d = t - g.t0;
                if self.snapping() {
                    d = gizmo::snap(d, if key_down(VK_SHIFT) { MOVE_SNAP_BIG } else { MOVE_SNAP });
                }
                if (d - g.applied).abs() < 0.01 {
                    return;
                }
                let pos = [from.pos[0] + axis.x * d, from.pos[1] + axis.y * d, from.pos[2] + axis.z * d];
                let p = self.shifted(&from, pos);
                if let Some(g) = &mut self.o.gdrag {
                    g.applied = d;
                }
                self.set_pose(id, p);
                self.say(format!("Moved {d:+.2} m along {}", ["X", "Y", "Z"][self.o.gdrag.as_ref().map_or(0, |g| g.k)]), YELLOW);
            }
            Mode::Rotate => {
                let ang = match (g.v0, gizmo::ray_plane(eye, ray, c, axis)) {
                    (Some(v0), Some(h)) if v0.dot(v0) > 1e-6 => gizmo::angle_round(v0, h.sub(c), axis),
                    // the ring seen edge on: the mouse's sideways travel turns it
                    _ => (self.mx - g.mx0) as f32 * TWIST_DEG,
                };
                let ang = if self.snapping() { gizmo::snap(ang, if key_down(VK_SHIFT) { ROT_SNAP_FINE } else { ROT_SNAP }) } else { ang };
                if (ang - g.applied).abs() < 0.2 {
                    return;
                }
                let mut b = g.item.rotated(axis, ang);
                let mut note = String::new();
                if !roll_ok() {
                    let lev = b.levelled();
                    if (lev.u.sub(b.u)).dot(lev.u.sub(b.u)) > 1e-4 {
                        note = " (roll needs the 'Object roll' extra: kept level)".into();
                    }
                    b = lev;
                }
                let p = from.with_basis(&b);
                if let Some(g) = &mut self.o.gdrag {
                    g.applied = ang;
                }
                self.set_pose(id, p);
                let (h, pi, r) = b.angles();
                self.say(format!("Turned {ang:+.1}: heading {h:.1}  pitch {pi:.1}  roll {r:.1}{note}"), YELLOW);
            }
            Mode::Scale => {
                let Some(t) = gizmo::ray_axis(eye, ray, c, axis) else { return };
                let mut k = (t / g.t0).clamp(0.05, 50.0);
                if self.snapping() {
                    k = gizmo::snap(k, gizmo::SCALE_STEP).max(gizmo::SCALE_STEP);
                }
                let (uniform, axis_k, scale0) = (g.uniform, g.k, g.scale0);
                let mut s = scale0;
                for (j, v) in s.iter_mut().enumerate() {
                    if uniform || j == axis_k {
                        *v = (*v * k).clamp(gizmo::SCALE_MIN, gizmo::SCALE_MAX);
                    }
                }
                if let Some(g) = &mut self.o.gdrag {
                    g.scale = s;
                }
                let p = gizmo::percents(s);
                self.say(format!("Size {} {} {} %  (let go to make it)", p[0], p[1], p[2]), YELLOW);
            }
        }
    }

    /// the end of a gizmo drag: one undo step
    fn gizmo_release(&mut self) {
        let Some(g) = self.o.gdrag.take() else { return };
        match self.o.mode {
            Mode::Move | Mode::Rotate => {
                let to = self.o.items[g.id].pose.clone();
                if to.pos != g.from.pos || to.look != g.from.look || to.up != g.from.up {
                    self.undo.push(Step::Obj(ObjOp::Moved { id: g.id, from: g.from, to, frame: self.frame.wrapping_sub(JOIN_FRAMES) }));
                    self.redo.clear();
                }
            }
            Mode::Scale => {
                if gizmo::percents(g.scale) != gizmo::percents(g.scale0) {
                    self.set_scale(g.id, g.scale);
                }
            }
        }
    }

    /// A scaled copy of a model, made once per size and reused: its meshes (the main one and every part) scaled, and a
    /// description pointing at them. They go into the archives and the game's file table like a stretched bridge.
    fn make_scaled(&mut self, base: &str, p: [u32; 3]) -> Result<String, String> {
        let name = gizmo::scaled_name(base, p);
        if p == [100, 100, 100] || bridgetool::record(bridgetool::TABLE_OBJECTS, &name).is_some() {
            return Ok(name);
        }
        let text = bridgetool::read_text(base).ok_or("no description of that model")?;
        let meshes = crate::bridge::meshes_of(&text);
        if meshes.is_empty() {
            return Err("the model has no mesh line".into());
        }
        let s = p.map(|v| v as f32 / 100.0);
        let mut made = Vec::new();
        for (i, m) in meshes.iter().enumerate() {
            let b = bridgetool::read_world(m)?;
            let o = gizmo::scale_mesh(&b, s).ok_or(format!("{m} has a mesh layout the scaler does not know"))?;
            made.push((gizmo::scaled_mesh(&name, i), o));
        }
        let mut desc = crate::bridge::describe(&text, &made[0].0).ok_or("no mesh line")?;
        if made.len() > 1 {
            let parts: Vec<String> = made[1..].iter().map(|m| m.0.clone()).collect();
            desc = crate::bridge::describe_parts(&desc, &parts).ok_or("the part lines did not match")?;
        }
        for (n, b) in &made {
            self.add_file(bridgetool::TABLE_WORLD, n, b)?;
        }
        self.add_file(bridgetool::TABLE_OBJECTS, &name, &desc)?;
        Ok(name)
    }

    /// F (player 2026-11-19 list item 7, "bridges used as fences"): a bridge becomes its fence copy (gizmo::fence_name: the same
    /// meshes, Object Type FENCE_TYPE) or a fence goes back to the bridge it was made from. One undo step (Restyled).
    fn toggle_fence(&mut self, id: usize) {
        let old = self.o.items[id].name.clone();
        let obj = self.o.items[id].obj;
        let new = if gizmo::is_fence(&old) {
            match gizmo::unfence(&old) {
                Some(n) => n,
                None => return,
            }
        } else {
            if obj == 0 || rd(obj + O_TYPE) != T_BRIDGE {
                self.say("F makes a BRIDGE a fence (no bridge rules round it): select a bridge".into(), GREY);
                return;
            }
            let name = gizmo::fence_name(&old);
            if bridgetool::record(bridgetool::TABLE_OBJECTS, &name).is_none() {
                let made = bridgetool::read_text(&old)
                    .ok_or("no description of that model".to_string())
                    .and_then(|t| crate::bridge::retype(&t, FENCE_TYPE).ok_or("no Object Type line".to_string()))
                    .and_then(|t| self.add_file(bridgetool::TABLE_OBJECTS, &name, &t));
                if let Err(e) = made {
                    self.say(format!("Not made a fence: {e}"), RED);
                    return;
                }
            }
            name
        };
        let pose = self.o.items[id].pose.clone();
        // a new model name: the object's saved text lines (raw) no longer stand for it - the list is written from the pose
        // (live 2026-11-27: with raw kept, the save wrote the bridge's old line back and a restart brought the bridge back)
        let to = Pose { raw: None, ..pose.clone() };
        self.o.items[id].name = new.clone();
        if !self.set_pose(id, to.clone()) {
            self.o.items[id].name = old;
            self.set_pose(id, pose);
            self.say("The game could not place it: left as it was".into(), RED);
            return;
        }
        self.undo.push(Step::Obj(ObjOp::Restyled { id, from: (old, pose), to: (new.clone(), to) }));
        self.redo.clear();
        self.say(if gizmo::is_fence(&new) {
            "Now a FENCE: race boards may stand near it, cars do not treat it as a bridge (F: a bridge again)"
        } else {
            "A BRIDGE again: no race boards within its zone + 60 m, cars on it ignore the land (F: a fence)"
        }.into(), GREEN);
    }

    /// I (tool 4, player 2026-11-27 "make it so we can import 3D objects"): every .obj in <Editor copy>\Import becomes a model
    /// (crate::import), placeable like any other: it joins the list ([ ]) and the first one made is chosen, so N places it. A file
    /// imported before (same bytes, same picture) is not made twice; a changed one gets a new name (the tag in it).
    fn import_models(&mut self) {
        let dir = game_dir().join("Import");
        if !dir.is_dir() {
            let _ = std::fs::create_dir_all(&dir);
        }
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("obj"))).collect())
            .unwrap_or_default();
        files.sort();
        if files.is_empty() {
            self.say(format!("Import: put .obj files (with their .mtl and pictures) in {} and press I again", dir.display()), YELLOW);
            return;
        }
        let (mut made, mut known, mut failed) = (Vec::new(), 0, Vec::new());
        let mut said = Vec::new();
        for f in &files {
            let file = f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match self.import_one(f) {
                Ok((name, fresh, notes)) => {
                    if fresh {
                        made.push(name.clone());
                    } else {
                        known += 1;
                    }
                    if !self.o.palette.contains(&name) {
                        self.o.palette.push(name.clone());
                    }
                    said.extend(notes.into_iter().map(|n| format!("{file}: {n}")));
                }
                Err(e) => failed.push(format!("{file}: {e}")),
            }
        }
        if let Some(first) = made.first().or(self.o.palette.iter().rev().find(|n| import::is_imported(n))) {
            if let Some(i) = self.o.palette.iter().position(|n| n == first) {
                self.o.pal = i;
            }
        }
        let mut s = format!("Import: {} new model{}, {known} imported before", made.len(), if made.len() == 1 { "" } else { "s" });
        if !failed.is_empty() {
            s += &format!(", {} not: {}", failed.len(), failed.join("; "));
        }
        if let Some(n) = said.first() {
            s += &format!(". {n}");
        }
        s += ". N places the chosen one, [ ] picks";
        self.say(s, if failed.is_empty() { GREEN } else { ORANGE });
    }

    /// one .obj: its mesh, description and picture into the game's files. (description name, made now, notes)
    fn import_one(&mut self, path: &std::path::Path) -> Result<(String, bool, Vec<String>), String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        let folder = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        // the materials first: the .mtl files the .obj names
        let mut mtl = std::collections::BTreeMap::new();
        for l in text.lines().filter_map(|l| l.trim().strip_prefix("mtllib")) {
            if let Ok(t) = std::fs::read(folder.join(l.trim())) {
                mtl.extend(import::parse_mtl(&String::from_utf8_lossy(&t)));
            }
        }
        let m = import::parse_obj(&text, &mtl)?;
        let mut notes = m.notes.clone();
        // its picture: as the .mtl names it, else the same file name beside the .obj
        let pic = m.texture.as_ref().and_then(|t| {
            let t = t.replace('\\', "/");
            let named = std::path::Path::new(&t);
            [folder.join(named), folder.join(named.file_name().unwrap_or_default())].into_iter().find(|p| p.is_file())
        });
        let pic_bytes = match (&m.texture, &pic) {
            (Some(t), Some(p)) if import::picture_ok(&t.to_string()) => std::fs::read(p).ok(),
            (Some(t), Some(_)) => {
                notes.push(format!("picture {t} is not a kind the game reads (png jpg bmp tga dds): plain asphalt instead"));
                None
            }
            (Some(t), None) => {
                notes.push(format!("picture {t} not found next to the file: plain asphalt instead"));
                None
            }
            (None, _) => {
                notes.push("no picture (map_Kd) in its material: plain asphalt".into());
                None
            }
        };
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let h = import::tag(&[&bytes, pic_bytes.as_deref().unwrap_or(&[])]);
        let (obj, msh, pic_stored, pic_named) = import::names(&stem, h);
        if bridgetool::record(bridgetool::TABLE_OBJECTS, &obj).is_some() {
            return Ok((obj, false, Vec::new()));
        }
        let template = bridgetool::template_text().ok_or("the description template (a shipped bridge) is missing")?;
        let tex = if let Some(b) = &pic_bytes {
            self.add_file(bridgetool::TABLE_TEXTURES, &pic_stored, b)?;
            pic_named
        } else {
            IMPORT_FALLBACK_TEX.to_string()
        };
        let desc = crate::bridge::describe_road(&template, &msh, &tex)
            .and_then(|t| crate::bridge::retype(&t, FENCE_TYPE))
            .ok_or("the description template has no mesh / texture / type line")?;
        self.add_file(bridgetool::TABLE_WORLD, &msh, &crate::bridge::solid(&m.verts, &m.tris))?;
        self.add_file(bridgetool::TABLE_OBJECTS, &obj, &desc)?;
        let size = [m.max[0] - m.min[0], m.max[1] - m.min[1], m.max[2] - m.min[2]];
        notes.push(format!("{} triangles, {:.1} x {:.1} x {:.1} m", m.tris.len(), size[0], size[1], size[2]));
        Ok((obj, true, notes))
    }

    /// a bridge's zones for the overlay: (centre x, z, the game's near-bridge radius) - the ball the game tests (0x00453fc0)
    fn bridge_zone(obj: u32) -> Option<(f32, f32, f32)> {
        if obj == 0 || rd(obj + O_TYPE) != T_BRIDGE {
            return None;
        }
        let r = f32::from_bits(rd(obj + O_NEAR_R));
        let (a, b) = bounds(obj)?;
        let c = frame_of(obj).to_world(v3((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5));
        (r.is_finite() && r > 0.0 && r < 5000.0).then_some((c.x, c.z, r))
    }

    /// give an object a new size (scale per model axis, 1 = as shipped): one undo step
    fn set_scale(&mut self, id: usize, s: [f32; 3]) -> bool {
        let old = self.o.items[id].name.clone();
        let (base, _) = gizmo::parse_scaled(&old);
        let p = gizmo::percents(s);
        let new = match self.make_scaled(&base, p) {
            Ok(n) => n,
            Err(e) => {
                self.say(format!("Not scaled: {e}"), RED);
                return false;
            }
        };
        if new == old {
            return true;
        }
        let pose = self.o.items[id].pose.clone();
        let to = Pose { raw: None, ..pose.clone() };
        self.o.items[id].name = new.clone();
        if !self.set_pose(id, to.clone()) {
            self.o.items[id].name = old;
            self.set_pose(id, pose);
            return false;
        }
        self.undo.push(Step::Obj(ObjOp::Restyled { id, from: (old, pose), to: (new, to) }));
        self.redo.clear();
        self.say(format!("Size {} {} {} %", p[0], p[1], p[2]), GREEN);
        true
    }

    // ---- gravity gun ----

    /// right button down while carrying a new or copied object: twist it with the mouse. True: a twist started.
    pub fn obj_twist_start(&mut self) -> bool {
        let Some(id) = self.o.carry else { return false };
        self.o.twist = Some(Twist { id, from: self.o.items[id].pose.clone(), cam_r: self.view.right, dx: 0, dy: 0, moved: 0, applied: (0.0, 0.0, 0.0) });
        self.say("Twisting: move the mouse (Shift or Alt: roll, Ctrl: 15 degree steps), let go to keep it".into(), YELLOW);
        true
    }

    pub fn obj_twisting(&self) -> bool {
        self.o.twist.is_some()
    }

    pub fn obj_twist_add(&mut self, dx: i32, dy: i32) {
        if let Some(t) = &mut self.o.twist {
            t.dx += dx;
            t.dy += dy;
            t.moved += dx.abs() + dy.abs();
        }
    }

    /// let go of the right button: true when the mouse really moved (else it was a quick click)
    pub fn obj_twist_end(&mut self) -> bool {
        self.twist_apply();
        let Some(t) = self.o.twist.take() else { return false };
        t.moved >= TWIST_STILL
    }

    fn twist_apply(&mut self) {
        let Some(t) = &self.o.twist else { return };
        let (id, from, cam_r) = (t.id, t.from.clone(), t.cam_r);
        let roll_mode = key_down(VK_SHIFT) || key_down(VK_MENU);
        let (mut yaw, mut pitch, mut roll) = if roll_mode { (0.0, t.dy as f32 * TWIST_DEG, -(t.dx as f32) * TWIST_DEG) } else { (t.dx as f32 * TWIST_DEG, t.dy as f32 * TWIST_DEG, 0.0) };
        if key_down(VK_CONTROL) {
            yaw = gizmo::snap(yaw, TWIST_SNAP);
            pitch = gizmo::snap(pitch, TWIST_SNAP);
            roll = gizmo::snap(roll, TWIST_SNAP);
        }
        let a = t.applied;
        if (yaw - a.0).abs() + (pitch - a.1).abs() + (roll - a.2).abs() < 0.3 {
            return;
        }
        let start = from.basis();
        // the camera's axes, as the gravity gun: sideways turns it round the world's up, up and down tips it towards you
        let mut b = start.rotated(WORLD_UP, yaw).rotated(cam_r, pitch);
        b = b.rotated(b.f, roll);
        if !roll_ok() {
            b = b.levelled();
        }
        // the carried object stays where the cursor left it while it is twisted
        let here = self.o.items[id].pose.clone();
        let p = Pose { pos: here.pos, part: here.part, ..from.with_basis(&b) };
        if let Some(t) = &mut self.o.twist {
            t.applied = (yaw, pitch, roll);
        }
        self.set_pose(id, p);
        let (h, pi, r) = b.angles();
        self.say(format!("Heading {h:.0}  pitch {pi:.0}  roll {r:.0}"), YELLOW);
    }

    // ---- wheel ----

    /// mouse wheel in tool 4: raise or lower the carried / selected object (Ctrl finer), Shift: size up or down 5 %
    pub fn obj_wheel(&mut self, notches: i32) {
        if !self.obj_ready() || notches == 0 {
            return;
        }
        let step = if key_down(VK_CONTROL) { LIFT_FINE } else { LIFT } * notches as f32;
        if self.o.carry.is_some() {
            self.o.carry_rise += step;
            let s = format!("{:+.2} m over the ground", self.o.carry_rise);
            self.say(s, YELLOW);
            return;
        }
        let Some(id) = self.gizmo_target() else { return };
        if key_down(VK_SHIFT) {
            let now = gizmo::parse_scaled(&self.o.items[id].name).1.map(|v| v as f32 / 100.0);
            let k = 1.0 + gizmo::SCALE_STEP * notches as f32;
            self.set_scale(id, now.map(|v| v * k));
            return;
        }
        let mut pos = self.o.items[id].pose.pos;
        pos[1] += step;
        let p = self.moved_pose(id, pos);
        self.nudge(id, p);
        let pos = self.o.items[id].pose.pos;
        let s = format!("{:.2} m above the ground", pos[1] - self.floor(id, pos[0], pos[2]));
        self.say(s, YELLOW);
    }

    // ---- number fields ----

    fn field_value(&self, id: usize, k: usize) -> f32 {
        let it = &self.o.items[id];
        match k {
            0..=2 => it.pose.pos[k],
            3..=5 => {
                let (h, p, r) = it.pose.basis().angles();
                [h, p, r][k - 3]
            }
            _ => gizmo::parse_scaled(&it.name).1[k - 6] as f32,
        }
    }

    /// the text on a field's button
    pub fn field_label(&self, k: usize) -> String {
        let name = FIELDS[k];
        if let Some((f, s)) = &self.o.field {
            if *f == k {
                return format!("{name} {s}_");
            }
        }
        match self.gizmo_target() {
            Some(id) => {
                let v = self.field_value(id, k);
                match k {
                    0..=2 => format!("{name} {v:.2}"),
                    3..=5 => format!("{name} {v:.1}"),
                    _ => format!("{name} {v:.0}%"),
                }
            }
            None => format!("{name} -"),
        }
    }

    pub fn obj_field_start(&mut self, k: usize) {
        if self.gizmo_target().is_none() {
            self.say("Select an object first".into(), ORANGE);
            return;
        }
        if k == 5 && !roll_ok() {
            self.say("Roll needs the 'Object roll' extra in this game (World Editor exe with objup)".into(), ORANGE);
            return;
        }
        self.o.field = Some((k, String::new()));
        self.say(format!("Type the {}, Enter sets it, Esc leaves it, Tab next field", FIELDS[k].to_ascii_lowercase()), YELLOW);
    }

    pub fn obj_field_active(&self) -> bool {
        self.o.field.is_some()
    }

    /// a key while a field is being typed: every key is the field's
    pub fn obj_field_key(&mut self, vk: u32) -> bool {
        let Some((k, mut s)) = self.o.field.take() else { return false };
        let ch = match vk {
            0x30..=0x39 => Some((b'0' + (vk - 0x30) as u8) as char),
            0x60..=0x69 => Some((b'0' + (vk - 0x60) as u8) as char),
            0xBD | 0x6D => Some('-'),
            0xBE | 0x6E => Some('.'),
            _ => None,
        };
        if let Some(c) = ch {
            if s.len() < 12 {
                s.push(c);
            }
            self.o.field = Some((k, s));
            return true;
        }
        match vk {
            0x08 => {
                s.pop();
                self.o.field = Some((k, s));
            }
            0x1B => self.say("Left as it was".into(), GREY),
            0x09 => {
                if !s.is_empty() {
                    self.field_apply(k, &s);
                }
                let next = (k + 1) % FIELDS.len();
                let next = if next == 5 && !roll_ok() { 6 } else { next };
                self.obj_field_start(next);
            }
            0x0D => {
                if !s.is_empty() {
                    self.field_apply(k, &s);
                }
            }
            _ => self.o.field = Some((k, s)),
        }
        true
    }

    fn field_apply(&mut self, k: usize, s: &str) {
        let Some(id) = self.gizmo_target() else { return };
        let Ok(v) = s.parse::<f32>() else {
            self.say(format!("'{s}' is not a number"), RED);
            return;
        };
        if !v.is_finite() {
            return;
        }
        match k {
            0..=2 => {
                let from = self.o.items[id].pose.clone();
                let mut pos = from.pos;
                pos[k] = if k == 1 { v } else { v.clamp(-1199.0, 1199.0) };
                let p = self.shifted(&from, pos);
                self.nudge(id, p);
            }
            3..=5 => {
                let pose = self.o.items[id].pose.clone();
                let (mut h, mut p, mut r) = pose.basis().angles();
                match k {
                    3 => h = v,
                    4 => p = v.clamp(-gizmo::PITCH_MAX, gizmo::PITCH_MAX),
                    _ => r = v,
                }
                let mut b = Basis::from_angles(h, p, r);
                if !roll_ok() {
                    b = b.levelled();
                }
                let to = pose.with_basis(&b);
                self.nudge(id, to);
            }
            _ => {
                let mut sc = gizmo::parse_scaled(&self.o.items[id].name).1.map(|v| v as f32 / 100.0);
                sc[k - 6] = (v / 100.0).clamp(gizmo::SCALE_MIN, gizmo::SCALE_MAX);
                self.set_scale(id, sc);
            }
        }
    }

    // ---- drawing ----

    fn gizmo_draw3d(&self) {
        let Some(id) = self.gizmo_target() else { return };
        let active = self.o.gdrag.as_ref().map(|g| g.k);
        let cols = [RED, GREEN, BLUE];
        for (k, l) in self.gizmo_lines(id).iter().enumerate() {
            let col = if active == Some(k) { YELLOW } else { cols[k] };
            for w in l.windows(2) {
                line3(w[0], w[1], col);
            }
            if self.o.mode == Mode::Scale {
                // a small box at the end of each scale axis
                let (_, b, len) = self.gizmo_frame(id);
                let e = *l.last().unwrap();
                let (p, q) = (b.axis((k + 1) % 3).mul(len * 0.05), b.axis((k + 2) % 3).mul(len * 0.05));
                for (a, c) in [(p, q), (q, p.mul(-1.0)), (p.mul(-1.0), q.mul(-1.0)), (q.mul(-1.0), p)] {
                    line3(e.add(a), e.add(c), col);
                }
            }
        }
        // a scale drag shows the box it will make
        if let Some(g) = &self.o.gdrag {
            if self.o.mode == Mode::Scale {
                let obj = self.o.items[id].obj;
                if let Some((a, b)) = bounds(obj) {
                    let k = [g.scale[0] / g.scale0[0], g.scale[1] / g.scale0[1], g.scale[2] / g.scale0[2]];
                    let m = frame_of(obj);
                    let c = |x: bool, y: bool, z: bool| {
                        m.to_world(v3(if x { b.x } else { a.x } * k[0], if y { b.y } else { a.y } * k[1], if z { b.z } else { a.z } * k[2]))
                    };
                    for &(x, z) in &[(false, false), (true, false), (true, true), (false, true)] {
                        line3(c(x, false, z), c(x, true, z), GREEN);
                        line3(c(x, false, z), c(!z, false, x), GREEN);
                        line3(c(x, true, z), c(!z, true, x), GREEN);
                    }
                }
            }
        }
    }
}
