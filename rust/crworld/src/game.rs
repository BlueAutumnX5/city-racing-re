//! The editor inside game.exe (32-bit, fixed addresses, single thread). Everything here runs on the game's main thread:
//! cw_msg from its window procedure, cw_frame from the camera step, cw_draw3d inside the world pass, cw_draw2d with the HUD.
//! Edits go straight into the live route grid, so cars and people use a new line at once. Ctrl+S writes them to World.pak.
#![allow(static_mut_refs)]

use crate::cam::{hit_ground, sample, v3, view, View, V3};
use crate::grid::*;
use crate::gizmo;
use crate::pak;
use crate::ui::{self, look, Act, Button, Flow, Knob};
use core::mem::transmute;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

#[path = "objtool.rs"]
mod objtool;
use objtool::{ObjOp, ObjTool};
#[path = "texpaint.rs"]
mod texpaint;
use texpaint::{GroundOp, GroundTool};
#[path = "roadtool.rs"]
mod roadtool;
use roadtool::{EraseMode, RoadOp, RoadTool, Surface};
#[path = "bridgetool.rs"]
mod bridgetool;
use bridgetool::{line_y, top, BridgeTool};
#[path = "grasstool.rs"]
mod grasstool;
use grasstool::{GrassOp, GrassTool};
#[path = "terraintool.rs"]
mod terraintool;
#[path = "pathtool.rs"]
mod pathtool;
#[path = "physics.rs"]
mod physics;
use pathtool::PathMat;
use terraintool::{TerrainOp, TerrainTool};

const MAP: u32 = 0x012D_0CE0;
const ROUTE: u32 = MAP + 0x001B_98A0; // 0x0148a580
const WAYS: u32 = MAP + 0x0016_1A5C; // the WayPointsMap.dat bytes
const HEIGHTS: u32 = MAP + 0x215C; // AltitudeMap.dat
const COUNT_ROAD: u32 = MAP + 0x0128_C2E0;
const COUNT_WALK: u32 = MAP + 0x0128_C2E4;
const MAX_ALT: u32 = 0x012D_0DF4; // water = this x the float at 0x005682c8
const WATER_K: u32 = 0x0056_82C8;
const ROUTES_ON: u32 = 0x012D_0CBC; // the Insert toggle: draw the route network
const RENDER: u32 = 0x0255_D7F0; // the render-state wrapper

// the viewer's variables in the .crvw section, see viewerpatch.py `names`
const V_MX: usize = 1;
const V_MY: usize = 2;
const V_WARP: usize = 5;
const V_SHOW: usize = 6;
const V_LOOK: usize = 14;
const V_RAW: usize = 20;
const V_GRID: usize = 21;
/// the fly camera's FLOOR (viewerpatch `floats`, index 15 after V + 0x80): f_ready pushes the camera up to GetExactAltitude
/// (a physics ray: land AND objects / bridges) + FLOOR every frame. 1.5 as built; the DLL writes FLOOR_OFF to let it through
const V_FLOOR: usize = 0x20 + 15;
const FLOOR_ON: f32 = 1.5;
const FLOOR_OFF: f32 = -100_000.0;
const V_TABLE: usize = 0x640; // (BASE + 0x2100 - V) / 4: the surface grip table beside the car hook, see viewerpatch.py

const WM_ACTIVATEAPP: u32 = 0x1C;
const WM_SETCURSOR: u32 = 0x20;
const HTCLIENT: u32 = 1;
const IDC_ARROW: usize = 32512;
const WM_INPUT: u32 = 0xFF;
const WM_KEYDOWN: u32 = 0x100;
const WM_MOUSEMOVE: u32 = 0x200;
const WM_LBUTTONDOWN: u32 = 0x201;
const WM_LBUTTONUP: u32 = 0x202;
const WM_RBUTTONDOWN: u32 = 0x204;
const WM_RBUTTONUP: u32 = 0x205;
const WM_MOUSEWHEEL: u32 = 0x20A;
const VK_RETURN: u32 = 0x0D;
const VK_CONTROL: i32 = 0x11;
const VK_ESCAPE: u32 = 0x1B;
const VK_F1: u32 = 0x70;
const VK_F2: u32 = 0x71;
const VK_F3: u32 = 0x72;
const VK_INSERT: u32 = 0x2D;
const VK_LEFT: u32 = 0x25;
const VK_DOWN: u32 = 0x28;
const VK_OEM_COMMA: u32 = 0xBC;
const VK_OEM_PERIOD: u32 = 0xBE;
const VK_OEM_4: u32 = 0xDB; // [
const VK_OEM_6: u32 = 0xDD; // ]
/// a slider bar's inset from its row's edges (HUD units)
const SLIDER_PAD: f32 = 2.0;

const SNAP_M: f32 = 8.0;
/// with Auto join off a point only takes the red box right under the cursor: half a box's diagonal
const EXACT_SNAP_M: f32 = 2.9;
const SAME_POINT_M: f32 = 1.5;
const PREVIEW_STEP: f32 = 8.0;
const GHOST_LIFT: f32 = 0.35; // the ghost of a road: low enough to look like it lies on the land
const GHOST_THIN: [f32; 2] = [-0.06, 0.06];
const GHOST_BOLD: [f32; 5] = [-0.3, -0.15, 0.0, 0.15, 0.3];
const REACH_M: f32 = 1200.0;
const RIGHT_CLICK_MS: u32 = 280;
const ESC_FRAMES: u32 = 400;
const MSG_FRAMES: u32 = 1200;

const WHITE: u32 = 0xFFFF_FFFF;
const GREY: u32 = 0xFFB8_C0C8;
const YELLOW: u32 = 0xFFFF_E060;
const RED: u32 = 0xFFFF_3030;
const BLUE: u32 = 0xFF50_A0FF;
const GREEN: u32 = 0xFF40_FF70;
const ORANGE: u32 = 0xFFFF_A030;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

/// RAWINPUTDEVICE
#[repr(C)]
struct RawDevice {
    page: u16,
    usage: u16,
    flags: u32,
    target: u32,
}

const RID_INPUT: u32 = 0x1000_0003;
const RIM_TYPEMOUSE: u32 = 0;
const RAW_HEADER: usize = 16; // RAWINPUTHEADER in a 32-bit process
const MOUSE_MOVE_ABSOLUTE: u16 = 1;

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "user32")]
extern "system" {
    fn GetClientRect(hwnd: u32, r: *mut Rect) -> i32;
    fn GetKeyState(vk: i32) -> i16;
    fn SetCapture(hwnd: u32) -> u32;
    fn ReleaseCapture() -> i32;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn LoadCursorW(inst: u32, name: usize) -> u32;
    fn SetCursor(cursor: u32) -> u32;
    fn ShowCursor(show: i32) -> i32;
    fn GetForegroundWindow() -> u32;
    fn ScreenToClient(hwnd: u32, p: *mut Point) -> i32;
    fn RegisterRawInputDevices(list: *const RawDevice, n: u32, size: u32) -> i32;
    fn GetRawInputData(h: u32, cmd: u32, data: *mut u8, size: *mut u32, header: u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount() -> u32;
    fn GetModuleFileNameA(m: u32, buf: *mut u8, n: u32) -> u32;
    fn AddVectoredExceptionHandler(first: u32, f: extern "system" fn(*const [*const u32; 2]) -> i32) -> usize;
}

const LOG_NAME: &str = "crworld-crash.txt";
const CODE_ACCESS: u32 = 0xC000_0005;
const CTX_EIP: usize = 0xB8 / 4;
const CTX_ESP: usize = 0xC4 / 4;
const STACK_WORDS: usize = 40;

/// a crash inside the game says where: the game itself dies without a word
extern "system" fn on_crash(p: *const [*const u32; 2]) -> i32 {
    unsafe {
        let [rec, ctx] = *p;
        if *rec == CODE_ACCESS {
            let (eip, esp) = (*ctx.add(CTX_EIP), *ctx.add(CTX_ESP));
            let mut s = format!("code {:08x} at {:08x} reading/writing {:08x}
stack:", *rec, eip, *rec.add(6));
            for i in 0..STACK_WORDS {
                s += &format!(" {:08x}", ((esp as usize + i * 4) as *const u32).read_unaligned());
            }
            let _ = fs::write(game_dir().join(LOG_NAME), s);
        }
    }
    0
}

// the game's own functions
type Line3 = extern "C" fn(*const f32, *const f32, u32);
type Rect2 = extern "C" fn(f32, f32, f32, f32, u32, i32);
type Text = extern "thiscall" fn(u32, f32, f32, *const u8, u32, f32, i32) -> f32;
type Height = extern "thiscall" fn(u32, *const f32) -> f32;
type SetState = extern "thiscall" fn(u32, u32) -> u32;

fn line3(a: V3, b: V3, col: u32) {
    let (p, q) = ([a.x, a.y, a.z], [b.x, b.y, b.z]);
    let f: Line3 = unsafe { transmute(0x0040_ED00usize) };
    f(p.as_ptr(), q.as_ptr(), col);
}

/// the game's rectangle takes two corners
fn rect2(x: f32, y: f32, w: f32, h: f32, col: u32) {
    let f: Rect2 = unsafe { transmute(0x0040_D330usize) };
    f(x, y, x + w, y + h, col, -1);
}

/// the font has a picture for this byte: the game's draw (0x00470260) does not check, and reads past its table for one it lacks
/// (live 2026-11-12: a scaled model's name with '~' and '@' crashed the panel at 0x00470093)
fn has_glyph(hud: u32, c: u8) -> bool {
    (0x20..0x7F).contains(&c) && unsafe { ((hud + 0x154 + 0x1FE6 + c as u32 * 2) as usize as *const u16).read_unaligned() } <= 0x400
}

fn text(hud: u32, x: f32, y: f32, s: &str, col: u32) {
    let mut b = Vec::with_capacity(s.len() + 1);
    let dash = if has_glyph(hud, b'-') { b'-' } else { b' ' };
    b.extend(s.bytes().map(|c| if c == b' ' || has_glyph(hud, c) { c } else { dash }));
    b.push(0);
    let f: Text = unsafe { transmute(0x0047_0260usize) };
    f(hud + 0x154, x, y, b.as_ptr(), col, 0.525, 0);
}

/// the right edge the inspector's text wraps at (cw_draw2d sets it every frame)
static mut PANEL_RIGHT: f32 = 800.0;

/// a paragraph in the inspector, wrapped at PANEL_RIGHT in the calm panel colours (the tools' old yellow / white / grey
/// become body text / bright / hint; warnings keep their own); returns the y under it. The tools write key hints as
/// phrases set apart by wide gaps ("Z X turn    PgUp PgDn raise"): a line breaks between phrases first, inside one only
/// when the phrase alone is too wide
fn para(hud: u32, x: f32, y: f32, s: &str, col: u32, line: f32) -> f32 {
    let col = match col {
        YELLOW => look::TEXT,
        WHITE => look::TEXT_HI,
        GREY => look::HINT,
        c => c,
    };
    let right = unsafe { PANEL_RIGHT };
    let fits = |s: &str| x + text_w(hud, s) <= right;
    const SEP: &str = "    ";
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for phrase in s.split("  ").map(str::trim).filter(|p| !p.is_empty()) {
        let cand = if cur.is_empty() { phrase.to_string() } else { format!("{cur}{SEP}{phrase}") };
        if fits(&cand) {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        // the phrase on its own line; too wide even alone: break it between words
        for word in phrase.split(' ') {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if !cur.is_empty() && !fits(&cand) {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = cand;
            }
        }
    }
    lines.push(cur);
    let mut y = y;
    for l in &lines {
        text(hud, x, y, l, col);
        y += line;
    }
    y
}

/// what an icon-only button does, for the status bar while the mouse is on it
fn act_name(a: Act) -> String {
    match a {
        Act::Undo => "Undo   Ctrl+Z".into(),
        Act::Redo => "Redo   Ctrl+Y".into(),
        Act::Save => "Save   Ctrl+S".into(),
        Act::Key(0x4D) => "Mouse look   M  (or hold the right mouse button)".into(),
        Act::Key(VK_INSERT) => "Show the AI routes   Insert".into(),
        Act::Key(VK_F1) => "Help   F1".into(),
        Act::Key(VK_F2) => "Hide the editor   F2".into(),
        Act::Key(VK_F3) => "Camera hits the ground and bridges   F3  (off: fly through them)".into(),
        Act::Slider(_) => "Click or drag the bar: any value. Keys still step it - hold one to go faster".into(),
        _ => String::new(),
    }
}

fn height(x: f32, z: f32) -> f32 {
    let p = [x, 0.0, z];
    let f: Height = unsafe { transmute(0x0042_B9C0usize) };
    f(MAP, p.as_ptr())
}

fn water() -> f32 {
    unsafe { (MAX_ALT as usize as *const f32).read_unaligned() * (WATER_K as usize as *const f32).read_unaligned() }
}

fn surface(x: f32, z: f32) -> f32 {
    sample(HEIGHTS as usize as *const f32, x, z).max(water())
}

fn read_v3(a: u32) -> V3 {
    unsafe {
        let p = a as usize as *const f32;
        v3(p.read_unaligned(), p.add(1).read_unaligned(), p.add(2).read_unaligned())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Road,
    Walk,
    Erase,
    Objects,
    Ground,
    Bridge,
    Grass,
    Terrain,
    /// tool 9: red boxes and yellow links, only where the player puts them
    Path,
}

/// one undo step
enum Step {
    Route(Edit),
    Obj(ObjOp),
    Ground(GroundOp),
    Road(RoadOp),
    Grass(GrassOp),
    Terrain(TerrainOp),
    Group(Vec<Step>),
}

impl Tool {
    fn kind(self) -> u8 {
        if self == Tool::Walk {
            KIND_WALK
        } else {
            KIND_ROAD
        }
    }
}

struct Ed {
    vars: *mut u32,
    hwnd: u32,
    w: f32,
    h: f32,
    mx: i32,
    my: i32,
    view: View,
    hit: Option<V3>,
    end_snap: Option<(f32, f32)>, // tool 1: the placed road end under the cursor (no red box there)
    snap: Option<usize>,
    tool: Tool,
    pts: Vec<(f32, f32)>,
    snapped: Vec<bool>,
    lane: u8,
    brush: f32,
    held: bool,
    stroke: Edit,
    undo: Vec<Step>,
    redo: Vec<Step>,
    o: ObjTool,
    g: GroundTool,
    r: RoadTool,
    b: BridgeTool,
    gr: GrassTool,
    t: TerrainTool,
    changed: BTreeSet<u32>,
    backed_up: bool,
    msg: String,
    msg_col: u32,
    msg_frame: u32,
    esc_frame: u32,
    frame: u32,
    panel: bool,
    routes_on: bool,
    buttons: Vec<Button>,
    look_lock: bool, // M: the mouse turns the camera with no button held
    auto_join: bool, // J: line ends reach for the network on their own (off: the player joins by hand, exactly)
    sel: Option<usize>, // tool 9: the selected red box (a new box links to it)
    pm: PathMat,        // tool 9: what a new box's +0x22 says (R)
    plane: u8,          // tool 9: its lanes in the Dirt / City modes ([ ])
    route_rev: u32,     // counts route edits, so the H stats know when to count again
    stats: Option<(u32, u32, RouteStats)>, // (route_rev, frame, stats) of the last count
    /// what the panels cover (toolbar, inspector, status bar, help): nothing under them is painted or picked
    panel_box: Vec<(f32, f32, f32, f32)>,
    /// F1: the help window
    help: bool,
    look_from: Point,
    look_tick: u32,
    raw_asked: bool,
    /// the stepping key held down and since when (ms), for the faster steps
    hold_vk: u32,
    hold_ms: u32,
    /// the slider being dragged: (setting, bar x, bar width) in HUD units
    slider: Option<(Knob, f32, f32)>,
    /// F3 (player 2026-11-19, modal "Through the ground"): the camera is pushed up over land and bridges only when this is on
    cam_ground: bool,
    /// the exe's FLOOR held its built value at start: this DLL and the exe agree on where it is
    cam_ok: bool,
    /// the physics land check was reported
    phys_said: bool,
    /// tool 3 Cut road: the first click, waiting for the second
    cut_a: Option<V3>,
}

static mut ED: *mut Ed = core::ptr::null_mut();

fn grid() -> Grid {
    unsafe { Grid::new(ROUTE as usize as *mut u8, ROUTE) }
}

impl Ed {
    fn say(&mut self, s: String, col: u32) {
        self.msg = s;
        self.msg_col = col;
        self.msg_frame = self.frame;
    }

    fn var(&self, i: usize) -> u32 {
        unsafe { *self.vars.add(i) }
    }

    fn set_var(&self, i: usize, v: u32) {
        unsafe { *self.vars.add(i) = v }
    }

    /// keep the game's other copies right after records changed, and remember what a save must write
    fn note(&mut self, e: &Edit, undo: bool) {
        let g = grid();
        let list: Vec<u32> = e.changes.iter().map(|c| c.cell).collect();
        let (mut road, mut walk) = (0i32, 0i32);
        for c in &e.changes {
            let (from, to) = if undo { (c.new[0], c.old[0]) } else { (c.old[0], c.new[0]) };
            road += (to == KIND_ROAD) as i32 - (from == KIND_ROAD) as i32;
            walk += (to == KIND_WALK) as i32 - (from == KIND_WALK) as i32;
            unsafe { *((WAYS + c.cell) as usize as *mut u8) = g.way(c.cell as usize) };
        }
        unsafe {
            let (r, w) = (COUNT_ROAD as usize as *mut i32, COUNT_WALK as usize as *mut i32);
            *r += road;
            *w += walk;
        }
        self.changed.extend(g.relink_around(&list));
        self.route_rev = self.route_rev.wrapping_add(1);
    }

    /// H on: the whole network counted again after an edit, or every few seconds (other tools move boxes' heights)
    fn count_routes(&mut self) {
        const RECOUNT_FRAMES: u32 = 300;
        let fresh = self.stats.as_ref().is_some_and(|s| s.0 == self.route_rev && self.frame.wrapping_sub(s.1) < RECOUNT_FRAMES);
        if !fresh {
            self.stats = Some((self.route_rev, self.frame, grid().route_stats()));
        }
    }

    /// does this tool show the AI grid's stats when H is on?
    fn shows_route_stats(&self) -> bool {
        self.var(V_SHOW) != 0 && matches!(self.tool, Tool::Road | Tool::Erase | Tool::Bridge | Tool::Path)
    }

    fn finish_line(&mut self) {
        if self.tool == Tool::Terrain {
            if self.t_points() {
                self.terrain_finish();
            }
            return;
        }
        if self.tool == Tool::Bridge {
            let (pts, snapped) = (core::mem::take(&mut self.pts), core::mem::take(&mut self.snapped));
            if pts.len() == 2 {
                self.place_bridge(pts[0], pts[1], (snapped[0], snapped[1]));
            } else {
                self.say("A bridge needs two banks".into(), GREY);
            }
            return;
        }
        if self.pts.len() < 2 {
            self.pts.clear();
            self.snapped.clear();
            self.say("Line needs two points".into(), GREY);
            return;
        }
        // a stripe type: lane paint on the road along the points, nothing else (no road, no AI line)
        if self.tool == Tool::Road && self.r.surface.is_stripe() {
            let pts = core::mem::take(&mut self.pts);
            self.snapped.clear();
            if let Some(op) = self.add_stripe(&pts) {
                self.undo.push(Step::Road(op));
                self.redo.clear();
            }
            return;
        }
        let g = grid();
        let cells = raster(&self.pts);
        let kind = self.tool.kind();
        let join = (self.snapped.first() == Some(&true), self.snapped.last() == Some(&true));
        let reach = self.auto_join;
        let pts = core::mem::take(&mut self.pts);
        self.snapped.clear();
        // Ground: Flatten (G, player 2026-11-22): the road bed first, so the road and its AI line are laid on it; the bed's
        // terrain step joins this line's undo step below
        let mut bed = if self.tool == Tool::Road && self.r.flatten && !self.r.surface.line_only() { self.flatten_for(&pts) } else { None };
        // the road first: the line's cells take their height from the ground under it
        let road = match self.tool {
            Tool::Road => self.add_road(&pts),
            Tool::Walk => self.add_walk(&pts),
            _ => None,
        };
        if road.is_none() {
            // no road after all: no bed either
            if let Some(b) = bed.take() {
                self.replay(&b, true);
            }
        }
        let bed_words = if bed.is_some() { ", on a levelled bed" } else { "" };
        let slabs = if road.is_some() && self.tool == Tool::Road && self.r.solid_on_water { self.place_slabs(&pts, self.r.width(), self.r.last_asphalt) } else { Vec::new() };
        if road.is_some() && !self.r.with_line {
            let mut group: Vec<Step> = bed.into_iter().collect();
            group.extend(slabs);
            group.extend(road.map(Step::Road));
            self.undo.push(Step::Group(group));
            self.redo.clear();
            let note = self.junction_words();
            self.say(format!("Painted, no AI line: {}{bed_words}{note}", if self.tool == Tool::Walk { self.r.walk_name() } else { self.r.surface_name() }), GREEN);
            return;
        }
        let lane = self.new_lane(pts[0], pts[pts.len() - 1]);
        let (mut e, r) = g.draw_with(kind, &cells, lane, join, reach, &mut |x, z| line_y(x, z));
        if road.is_some() && self.tool == Tool::Road {
            self.lanes_from_road(&mut e);
        }
        if e.changes.is_empty() && road.is_none() {
            self.say(format!("Nothing changed: {} cells too close to another line", r.refused), ORANGE);
            return;
        }
        self.note(&e, false);
        let painted = road.is_some();
        let name = if self.tool == Tool::Walk { self.r.walk_name() } else { self.r.surface_name() };
        let mut s = if painted { format!("Added: {name}{bed_words}, {} cells", r.placed) } else { format!("Line added: {} cells", r.placed) };
        s += &self.junction_words();
        let mut col = GREEN;
        if r.unjoined > 0 {
            s += ", could not reach the network at one end";
            col = ORANGE;
        } else if r.open > 0 {
            s += &format!(", {} open end{}", r.open, if r.open > 1 { "s" } else { "" });
            col = ORANGE;
        }
        if r.crossing > 0 {
            s += &format!(", {} cells blocked by a road", r.crossing);
            col = ORANGE;
        }
        if r.crossed > 0 {
            // a deck over a street: the two levels never share or touch a cell, the line links over them
            s += &format!(", {} cells left out {:.0} m from another level (link up to {:.0} m)", r.crossed, r.clear_m, r.longest_link_m);
            if r.island_boxes > 0 && kind == KIND_ROAD {
                s += &format!(": {} boxes cut off from new traffic unless 'AI follows my links' is on", r.island_boxes);
            }
            col = ORANGE;
        }
        let wet = e.changes.iter().filter(|c| {
            let (x, _, z) = g.point(c.cell as usize);
            bridgetool::open_water(x, z) && bridgetool::deck_y(x, z).is_none()
        });
        let wet = wet.count();
        if wet > 0 && road.is_none() {
            s += &format!(", {} m over open water: add a bridge (6)", wet * 4);
            col = ORANGE;
        }
        self.say(s, col);
        let mut group: Vec<Step> = bed.into_iter().collect();
        group.extend(slabs);
        if !e.changes.is_empty() {
            group.push(Step::Route(e));
        }
        group.extend(road.map(Step::Road));
        self.undo.push(Step::Group(group));
        self.redo.clear();
    }

    /// the road bed's side switch (player 2026-11-22 modal "Both, as a switch", default Carry)
    fn bed_side_label(&self) -> &'static str {
        match self.t.bed_side {
            crate::terrain::BedSide::Carry => "Side: Carry  C",
            crate::terrain::BedSide::Pull => "Side: Pull  C",
        }
    }

    fn toggle_bed_side(&mut self) {
        use crate::terrain::BedSide;
        self.t.bed_side = if self.t.bed_side == BedSide::Carry { BedSide::Pull } else { BedSide::Carry };
        self.say(match self.t.bed_side {
            BedSide::Carry => "Side: CARRY - the land beside the road keeps its shape (cliffs stay), only evened where the road's edge needed it. C: pull",
            BedSide::Pull => "Side: PULL - the land beside the road is pulled to the road's height: hills cut back, drops filled (banks). C: carry",
        }.into(), YELLOW);
    }

    /// Ground: Flatten: the road bed under the road about to be laid along `pts` (its centre line as roadmesh::road smooths it), as
    /// a terrain step taken back off the undo list for the caller's group (None: nothing to change, or the map is not loaded)
    fn flatten_for(&mut self, pts: &[(f32, f32)]) -> Option<Step> {
        let line = crate::roadmesh::resample(&crate::roadmesh::smooth(pts), 4.0);
        let half = self.r.width() * 0.5;
        if self.bed_under(&line, half, "Road bed made") { self.undo.pop() } else { None }
    }

    /// what the junction pass did to the road just placed, for the message (empty: it met no road)
    fn junction_words(&mut self) -> String {
        if self.tool != Tool::Road || self.r.junction_note.is_empty() {
            return String::new();
        }
        format!(" - {}", core::mem::take(&mut self.r.junction_note))
    }

    /// tool 1, F: Fix junctions round the aim (or the camera), one undo step
    fn fix_junctions_here(&mut self) {
        if !self.pts.is_empty() {
            self.say("Finish or cancel the line first (Enter / Esc), then F fixes junctions".into(), GREY);
            return;
        }
        let c = self.hit.unwrap_or(self.view.eye);
        if let Some(op) = self.fix_junctions((c.x, c.z)) {
            self.undo.push(Step::Road(op));
            self.redo.clear();
        }
    }

    /// K / the buttons in tool 1: shipped lane paint back, round the aim or on the whole map, as one undo step
    fn restore_lines_here(&mut self, whole: bool) {
        if !self.pts.is_empty() {
            self.say("Finish or cancel the line first (Enter / Esc)".into(), GREY);
            return;
        }
        let c = self.hit.unwrap_or(self.view.eye);
        if let Some(op) = self.restore_lines(if whole { None } else { Some((c.x, c.z)) }) {
            self.undo.push(Step::Road(op));
            self.redo.clear();
        }
    }

    /// the buttons in tool 1: floating road surfaces laid on their land again, round the aim or on the whole map, one undo step
    fn repair_heights_here(&mut self, whole: bool) {
        if !self.pts.is_empty() {
            self.say("Finish or cancel the line first (Enter / Esc)".into(), GREY);
            return;
        }
        let c = self.hit.unwrap_or(self.view.eye);
        if let Some(op) = self.repair_heights(if whole { None } else { Some((c.x, c.z)) }) {
            self.undo.push(Step::Road(op));
            self.redo.clear();
        }
    }

    /// tool 3 Cut road: the first click marks where the cut goes, the second where the piece ends; then the cut, one undo step
    fn cut_click(&mut self) {
        let Some(p) = self.hit else { return };
        match self.cut_a.take() {
            None => {
                self.cut_a = Some(p);
                self.say("Cut road: now click where the piece ends (past the road's end: to its end). Esc cancels".into(), YELLOW);
            }
            Some(a) => {
                if let Some(op) = self.cut_road_between((a.x, a.y, a.z), (p.x, p.y, p.z)) {
                    self.undo.push(Step::Road(op));
                    self.redo.clear();
                }
            }
        }
    }

    fn erase_step(&mut self) {
        let Some(p) = self.hit else { return };
        // on a bridge deck the eraser takes the deck's level only, never the street under it
        let level_only = bridgetool::deck_y(p.x, p.z).is_some();
        if self.r.erase_mode == EraseMode::Restore {
            // the factory road surface back, nothing taken: the AI lines stay as they are
            self.restore_surface_step(p.x, p.z, self.brush);
            return;
        }
        if self.r.erase_mode == EraseMode::Paint {
            // lane paint only: the AI lines and the road surfaces stay
            self.erase_paint_step(p.x, p.y, p.z, self.brush);
            return;
        }
        let e = if self.r.erase_mode == EraseMode::Reread {
            self.reread_step(p.x, p.z, self.brush)
        } else {
            grid().erase(p.x, p.y, p.z, self.brush, level_only)
        };
        if !e.changes.is_empty() {
            self.note(&e, false);
            self.stroke.changes.extend(e.changes);
        }
        if self.r.erase_mode == EraseMode::Surfaces {
            self.erase_surface_step(p.x, p.z, self.brush);
        }
    }

    fn end_stroke(&mut self) {
        self.held = false;
        let restored = core::mem::take(&mut self.r.restored);
        let road = self.take_stroke();
        if self.r.erase_mode == EraseMode::Restore {
            core::mem::take(&mut self.stroke);
            match road {
                Some(op) => {
                    self.undo.push(Step::Road(op));
                    self.redo.clear();
                    self.say(format!("Restored the shipped road (one undo): {} factory road pieces, {} pieces of its lines, {} sidewalk pieces", restored.0, restored.1, restored.2), GREEN);
                }
                None => self.say("Restore: no erased shipped road under the brush (your own roads are never touched)".into(), GREY),
            }
            return;
        }
        let e = core::mem::take(&mut self.stroke);
        let n = e.changes.len();
        if n == 0 && road.is_none() {
            return;
        }
        let what = if self.r.erase_mode == EraseMode::Reread {
            let (mut dirt, mut other) = (0, 0);
            for c in &e.changes {
                if c.new[0x22] <= LANE_DIRT_MAX {
                    dirt += 1;
                } else {
                    other += 1;
                }
            }
            format!("Re-read {n} cells: {dirt} dirt, {other} city or mixed")
        } else if self.r.erase_mode == EraseMode::Paint {
            format!("Erased lane paint in {} road piece{}", road.as_ref().map_or(0, |r| r.meshes()), if road.as_ref().map_or(0, |r| r.meshes()) == 1 { "" } else { "s" })
        } else if road.is_some() {
            format!("Erased {n} cells and road surface")
        } else {
            format!("Erased {n} cells")
        };
        let mut group = vec![Step::Route(e)];
        group.extend(road.map(Step::Road));
        self.undo.push(Step::Group(group));
        self.redo.clear();
        self.say(what, GREEN);
    }

    fn step_history(&mut self, undo: bool) {
        self.obj_cancel();
        let from = if undo { self.undo.pop() } else { self.redo.pop() };
        let Some(step) = from else {
            self.say(if undo { "Nothing to undo" } else { "Nothing to redo" }.into(), GREY);
            return;
        };
        let what = self.replay(&step, undo);
        self.say(format!("{} ({what})", if undo { "Undone" } else { "Redone" }), YELLOW);
        if undo {
            self.redo.push(step);
        } else {
            self.undo.push(step);
        }
    }

    fn replay(&mut self, step: &Step, undo: bool) -> String {
        match step {
            Step::Route(e) => {
                grid().replay(e, undo);
                self.note(e, undo);
                format!("{} cells", e.changes.len())
            }
            Step::Obj(op) => {
                self.replay_obj(op, undo);
                "object".to_string()
            }
            Step::Ground(op) => {
                self.replay_ground(op, undo);
                "paint".to_string()
            }
            Step::Road(op) => {
                self.replay_road(op, undo);
                "road".to_string()
            }
            Step::Grass(op) => {
                self.replay_grass(op, undo);
                "grass".to_string()
            }
            Step::Terrain(op) => {
                self.replay_terrain(op, undo);
                "terrain".to_string()
            }
            Step::Group(list) => {
                let mut said = String::new();
                let order: Vec<&Step> = if undo { list.iter().rev().collect() } else { list.iter().collect() };
                for s in order {
                    said = self.replay(s, undo);
                }
                said
            }
        }
    }

    fn unsaved(&self) -> bool {
        !self.changed.is_empty() || !self.o.dirty.is_empty() || self.g.unsaved() || self.r.unsaved() || self.b.unsaved() || self.gr.unsaved()
    }

    fn save(&mut self) {
        self.obj_cancel();
        // first: the object lists and road meshes written after this are read from the indexes it updates
        let new_files = self.write_new_files();
        if let Err(s) = new_files {
            self.say(format!("NOT SAVED: {s}"), RED);
            return;
        }
        let routes = if self.changed.is_empty() { Ok(0) } else { self.write_files() };
        let objects = if self.o.dirty.is_empty() { Ok(0) } else { self.write_objects() };
        let ground = if self.g.unsaved() { self.write_ground() } else { Ok(0) };
        let roads = if self.r.unsaved() || self.gr.unsaved() { self.write_roads() } else { Ok(0) };
        match (routes, objects, ground, roads) {
            (Ok(0), Ok(0), Ok(0), Ok(0)) => self.say("Nothing to save".into(), GREY),
            (Ok(r), Ok(o), Ok(g), Ok(m)) => self.say(format!("Saved: {r} route cells, {o} object lists, {g} ground files, {m} road pieces"), GREEN),
            (Err(s), _, _, _) | (_, Err(s), _, _) | (_, _, Err(s), _) | (_, _, _, Err(s)) => self.say(format!("NOT SAVED: {s}"), RED),
        }
    }

    fn write_files(&mut self) -> Result<usize, String> {
        let g = grid();
        let (over, border) = g.audit();
        if over != 0 || border != 0 {
            return Err(format!("{over} cells with too many links, {border} on the map edge"));
        }
        let dir = game_dir();
        let hdr = fs::read(dir.join("Data").join("World.hdr")).map_err(|e| format!("World.hdr: {e}"))?;
        let (gs, go) = pak::find(&hdr, "Data/Landscape/GlobalRoute.dat").ok_or("no GlobalRoute.dat in the archive")?;
        let (ws, wo) = pak::find(&hdr, "Data/Landscape/WayPointsMap.dat").ok_or("no WayPointsMap.dat in the archive")?;
        if gs as usize != BYTES || ws as usize != CELLS {
            return Err("route files have an unexpected size".into());
        }
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(dir.join("Data").join("World.pak"))
            .map_err(|e| format!("World.pak: {e}"))?;
        if !self.backed_up {
            backup(&mut f, &dir, go as u64, wo as u64)?;
            self.backed_up = true;
        }
        let list: Vec<u32> = self.changed.iter().copied().collect();
        for &i in &list {
            let i = i as usize;
            f.seek(SeekFrom::Start(go as u64 + (i * REC) as u64)).map_err(|e| e.to_string())?;
            f.write_all(&g.disk_record(i)).map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(wo as u64 + i as u64)).map_err(|e| e.to_string())?;
            f.write_all(&[g.way(i)]).map_err(|e| e.to_string())?;
        }
        f.flush().map_err(|e| e.to_string())?;
        self.changed.clear();
        Ok(list.len())
    }

    /// M (player 2026-11-07): mouse look on without holding the right button, or off again. Off always wins, so a look left stuck
    /// by a lost button release is freed by the same key.
    fn toggle_look(&mut self) {
        if self.var(V_LOOK) != 0 {
            self.look_lock = false;
            self.set_var(V_LOOK, 0);
            self.set_var(V_WARP, 1);
            unsafe {
                ReleaseCapture();
                SetCursorPos(self.look_from.x, self.look_from.y);
            }
            self.say("Mouse free: point and click. M turns mouse look on".into(), YELLOW);
        } else {
            self.look_lock = true;
            unsafe {
                GetCursorPos(&mut self.look_from);
                SetCapture(self.hwnd);
            }
            self.set_var(V_WARP, 1);
            self.set_var(V_LOOK, 1);
            self.say("Mouse look ON: the mouse turns the camera. M frees the mouse".into(), YELLOW);
        }
    }

    /// F3: the camera stays over the land and bridges, or flies through them (the exe's own push-up, its FLOOR)
    fn toggle_cam_ground(&mut self) {
        if !self.cam_ok {
            self.say("This Editor exe does not have the camera floor this DLL knows: rebuild it with viewerpatch".into(), ORANGE);
            return;
        }
        self.cam_ground = !self.cam_ground;
        self.set_var(V_FLOOR, if self.cam_ground { FLOOR_ON } else { FLOOR_OFF }.to_bits());
        self.say(if self.cam_ground { "Camera hits the ground and bridges (1.5 m over them). F3: fly through" } else { "Camera flies through the ground and bridges. F3: stay over them" }.into(), YELLOW);
    }

    /// is this HUD point on the panel? Nothing under the panel gets painted or picked
    fn on_panel(&self, ux: f32, uy: f32) -> bool {
        self.panel_box.iter().any(|&(x, y, w, h)| ux >= x && ux < x + w && uy >= y && uy < y + h)
    }

    fn press_button(&mut self, a: Act) {
        match a {
            Act::Tool(n) => {
                key(self, 0x30 + n as u32, 0);
            }
            Act::Key(vk) => {
                key(self, vk, 0);
            }
            Act::Shape(i) => self.terrain_set_shape(i),
            Act::Edge(i) => self.terrain_set_edge(i),
            Act::Erase(i) => {
                self.r.erase_mode = [EraseMode::Lines, EraseMode::Surfaces, EraseMode::Reread, EraseMode::Paint, EraseMode::Cut, EraseMode::Restore][i.min(5)];
                self.cut_a = None;
                self.say(self.r.erase_mode.say().into(), YELLOW);
            }
            Act::Undo => self.step_history(true),
            Act::Redo => self.step_history(false),
            Act::Save => self.save(),
            Act::Cancel => {
                self.pts.clear();
                self.snapped.clear();
                self.obj_cancel();
                self.say("Cancelled".into(), GREY);
            }
            Act::ShowPanel => self.panel = true,
            Act::RestoreUnder => self.path_restore_under(),
            Act::RestoreLines(whole) => self.restore_lines_here(whole),
            Act::RepairHeights(whole) => self.repair_heights_here(whole),
            Act::Field(k) => self.obj_field_start(k),
            Act::Slider(k) => {
                if let Some(b) = self.buttons.iter().find(|b| b.act == a) {
                    self.slider = Some((k, b.x + SLIDER_PAD, b.w - 2.0 * SLIDER_PAD));
                    self.slider_drag();
                }
            }
        }
    }

    /// the sliders of the tool in use
    fn knobs(&self) -> Vec<Knob> {
        match self.tool {
            Tool::Road if self.r.surface.line_only() => vec![Knob::RoadWidth, Knob::Lanes],
            Tool::Road if self.r.surface.is_stripe() => vec![Knob::StripeWidth],
            Tool::Road if self.r.flatten => vec![Knob::RoadWidth, Knob::BedFade, Knob::BedAlong],
            Tool::Road => vec![Knob::RoadWidth],
            Tool::Terrain if self.t.b.shape == crate::terrain::Shape::LevelRoad => vec![Knob::BedFade, Knob::BedAlong],
            Tool::Walk => vec![Knob::WalkWidth],
            Tool::Erase => vec![Knob::EraseSize],
            Tool::Ground if self.g.mode == texpaint::GMode::Look => vec![Knob::GroundBrush, Knob::LookAmount],
            Tool::Ground if self.g.mode == texpaint::GMode::Opacity => vec![Knob::GroundBrush, Knob::OpacityAmount],
            Tool::Ground if self.g.mode == texpaint::GMode::Tint => vec![Knob::GroundBrush, Knob::TintAmount],
            Tool::Ground if self.g.cur != 0 => vec![Knob::GroundBrush, Knob::Grip],
            Tool::Ground => vec![Knob::GroundBrush],
            Tool::Grass if self.gr.mode == grasstool::MODE_TREES || self.gr.mode == grasstool::MODE_ROCKS =>
                vec![Knob::NatureBrush, Knob::Density],
            Tool::Grass => vec![Knob::NatureBrush],
            Tool::Terrain => vec![Knob::TerrainSize, Knob::TerrainStrength],
            _ => vec![],
        }
    }

    fn lane_range(&self) -> (u8, u8) {
        if self.r.surface == Surface::LineDirt { (0, LANE_DIRT_MAX) } else { (LANE_CITY_MIN, 100) }
    }

    /// a slider's label, value, range and how its value reads
    fn knob(&self, k: Knob) -> (&'static str, f32, f32, f32, String) {
        match k {
            Knob::RoadWidth => {
                let w = if self.r.surface.is_dirt() { self.r.dirt_w } else { self.r.asphalt_w };
                ("Road width", w, crate::roadmesh::WIDTH_MIN, crate::roadmesh::WIDTH_MAX, format!("{w:.1} m"))
            }
            Knob::WalkWidth => ("Walkway width", self.r.walk_w, crate::roadmesh::WALK_MIN, crate::roadmesh::WALK_MAX, format!("{:.1} m", self.r.walk_w)),
            Knob::Lanes => {
                let (lo, hi) = self.lane_range();
                ("Lanes", self.lane as f32, lo as f32, hi as f32, format!("{:.1} m from the centre", lane_metres(self.lane)))
            }
            Knob::EraseSize => ("Eraser size", self.brush, 4.0, 40.0, format!("{:.0} m", self.brush)),
            Knob::GroundBrush => ("Brush size", self.g.brush, texpaint::BRUSH_MIN, texpaint::BRUSH_MAX, format!("{:.0} m", self.g.brush)),
            Knob::Grip => {
                let v = self.g.grip(self.g.cur);
                ("Grip", v, texpaint::GRIP_MIN, texpaint::GRIP_MAX, format!("{v:.2}"))
            }
            Knob::NatureBrush => ("Brush size", self.gr.brush, grasstool::BRUSH_MIN, grasstool::BRUSH_MAX, format!("{:.0} m", self.gr.brush)),
            Knob::Density => ("Density", self.gr.density, grasstool::DENSITY_MIN, 1.0, format!("{:.0} %", self.gr.density * 100.0)),
            Knob::TerrainSize => ("Size", self.t.b.radius, terraintool::SIZE_MIN, terraintool::SIZE_MAX, format!("{:.0} m", self.t.b.radius)),
            Knob::TerrainStrength => ("Strength", self.t.b.strength, 0.05, 1.0, format!("{:.0} %", self.t.b.strength * 100.0)),
            Knob::BedFade => ("Side blend", self.t.bed_fade, crate::terrain::BED_FADE_MIN, crate::terrain::BED_FADE_MAX, format!("{:.0} m", self.t.bed_fade)),
            Knob::BedAlong => {
                let v = self.t.bed_along;
                ("Smooth along", v, crate::terrain::BED_ALONG_MIN, crate::terrain::BED_ALONG_MAX, if v < 1.0 { "off".into() } else { format!("{v:.0} m") })
            }
            Knob::StripeWidth => ("Stripe width", self.r.stripe_w, crate::junction::STRIPE_W_MIN, crate::junction::STRIPE_W_MAX, format!("{:.2} m", self.r.stripe_w)),
            Knob::LookAmount => ("Asphalt", self.g.look, 0.0, 100.0, format!("{:.0} %  (0 = dirt)", self.g.look)),
            Knob::OpacityAmount => ("Opacity", self.g.opacity, 1.0, 100.0, format!("{:.0} %", self.g.opacity)),
            Knob::TintAmount => ("Tint", self.g.tint_amount, 0.0, 100.0, format!("{:.0} % {}", self.g.tint_amount, crate::roadmesh::TINTS[self.g.tint].0)),
        }
    }

    fn set_knob(&mut self, k: Knob, v: f32) {
        match k {
            Knob::RoadWidth => {
                let w = (v * 10.0).round() / 10.0;
                if self.r.surface.is_dirt() { self.r.dirt_w = w } else { self.r.asphalt_w = w }
            }
            Knob::WalkWidth => self.r.walk_w = (v * 10.0).round() / 10.0,
            Knob::Lanes => {
                let (lo, hi) = self.lane_range();
                self.lane = (v.round() as i32).clamp(lo as i32, hi as i32) as u8;
            }
            Knob::EraseSize => self.brush = v.round(),
            Knob::GroundBrush => self.g.brush = v.round(),
            Knob::Grip => {
                let i = self.g.cur;
                if i != 0 {
                    self.g.set_grip(i, (v * 100.0).round() / 100.0);
                    self.g.grid_dirty = true;
                }
            }
            Knob::NatureBrush => self.gr.brush = v.round(),
            Knob::Density => self.gr.density = (v * 100.0).round() / 100.0,
            Knob::TerrainSize => self.t.b.radius = v.round(),
            Knob::TerrainStrength => self.t.b.strength = (v * 100.0).round() / 100.0,
            Knob::BedFade => self.t.bed_fade = v.round(),
            Knob::BedAlong => self.t.bed_along = (v / 5.0).round() * 5.0,
            Knob::StripeWidth => self.r.stripe_w = (v * 20.0).round() / 20.0,
            Knob::LookAmount => self.g.look = v.round(),
            Knob::OpacityAmount => self.g.opacity = v.round(),
            Knob::TintAmount => self.g.tint_amount = v.round(),
        }
    }

    /// the mouse sets the slider being dragged
    fn slider_drag(&mut self) {
        let Some((k, bx, bw)) = self.slider else { return };
        let (ux, _) = ui::to_hud(self.mx, self.my, self.w, self.h);
        let (_, _, lo, hi, _) = self.knob(k);
        self.set_knob(k, lo + ui::slider_at(ux, bx, bw) * (hi - lo));
        let (label, _, _, _, shown) = self.knob(k);
        self.say(format!("{label}: {shown}"), YELLOW);
    }

    /// the option buttons of the tool in use. Most press the hotkey they stand for, so both always agree
    fn options(&self, f: &mut Flow) {
        const R: u32 = 0x52;
        let pts = !self.pts.is_empty();
        match self.tool {
            Tool::Road => {
                f.push("Next type", Act::Key(R), false);
                f.push("Width -", Act::Key(VK_OEM_COMMA), false);
                f.push("Width +", Act::Key(VK_OEM_PERIOD), false);
                f.push("Auto join  J", Act::Key(0x4A), self.auto_join);
                f.push("Fix junctions  F", Act::Key(0x46), false);
                f.push("Restore lines  K", Act::RestoreLines(false), false);
                f.push("Restore lines: whole map", Act::RestoreLines(true), false);
                f.push("Repair road heights", Act::RepairHeights(false), false);
                f.push("Repair heights: whole map", Act::RepairHeights(true), false);
                if self.r.surface.is_stripe() {
                    f.push(if self.r.stripe_dashed { "Dashed  U" } else { "Solid  U" }, Act::Key(0x55), self.r.stripe_dashed);
                } else if self.r.surface.line_only() {
                    f.push("Lanes -", Act::Key(VK_OEM_4), false);
                    f.push("Lanes +", Act::Key(VK_OEM_6), false);
                } else {
                    f.push("AI line", Act::Key(0x4C), self.r.with_line);
                    f.push("Solid on water", Act::Key(0x4F), self.r.solid_on_water);
                    f.push(if self.r.flatten { "Ground: Flatten  G" } else { "Ground: Follow  G" }, Act::Key(0x47), self.r.flatten);
                    if self.r.flatten {
                        f.push(self.bed_side_label(), Act::Key(0x43), self.t.bed_side == crate::terrain::BedSide::Pull);
                    }
                }
            }
            Tool::Walk => {
                f.push("Next type", Act::Key(R), false);
                f.push("Width -", Act::Key(VK_OEM_COMMA), false);
                f.push("Width +", Act::Key(VK_OEM_PERIOD), false);
                f.push("Auto join  J", Act::Key(0x4A), self.auto_join);
                if self.r.walk_paint {
                    f.push("AI line", Act::Key(0x4C), self.r.with_line);
                }
            }
            Tool::Erase => {
                f.push("Lines only", Act::Erase(0), self.r.erase_mode == EraseMode::Lines);
                f.push("Lines + road surfaces", Act::Erase(1), self.r.erase_mode == EraseMode::Surfaces);
                f.push("Re-read road type", Act::Erase(2), self.r.erase_mode == EraseMode::Reread);
                f.push("Lane paint only", Act::Erase(3), self.r.erase_mode == EraseMode::Paint);
                f.push("Cut road (2 clicks)", Act::Erase(4), self.r.erase_mode == EraseMode::Cut);
                f.push("Restore shipped road", Act::Erase(5), self.r.erase_mode == EraseMode::Restore);
                f.push("Size -", Act::Key(VK_OEM_4), false);
                f.push("Size +", Act::Key(VK_OEM_6), false);
            }
            Tool::Objects => {
                f.push("New", Act::Key(0x4E), false);
                f.push("Model -", Act::Key(VK_OEM_4), false);
                f.push("Model +", Act::Key(VK_OEM_6), false);
                f.push("Copy", Act::Key(0x43), false);
                f.push("Delete", Act::Key(0x2E), false);
                f.push("Next here", Act::Key(0x09), false);
                f.newline();
                f.push("Turn left", Act::Key(0x5A), false);
                f.push("Turn right", Act::Key(0x58), false);
                f.push("Up", Act::Key(0x21), false);
                f.push("Down", Act::Key(0x22), false);
                f.push("To ground", Act::Key(0x24), false);
                f.push("Cancel", Act::Cancel, false);
                f.newline();
                f.push("Move  G", Act::Key(0x47), self.o.mode == gizmo::Mode::Move);
                f.push("Rotate  R", Act::Key(0x52), self.o.mode == gizmo::Mode::Rotate);
                f.push("Scale  B", Act::Key(0x42), self.o.mode == gizmo::Mode::Scale);
                f.push(if self.o.world { "World axes  L" } else { "Own axes  L" }, Act::Key(0x4C), self.o.world);
                f.push("Snap  P", Act::Key(0x50), self.o.gsnap);
                f.push("Bridge / fence  F", Act::Key(0x46), false);
                f.push("Import models  I", Act::Key(0x49), false);
                f.newline();
                for k in 0..9 {
                    f.push(&self.field_label(k), Act::Field(k), false);
                }
            }
            Tool::Ground => {
                use texpaint::GMode;
                f.push(&format!("{}  V", self.g.mode.name()), Act::Key(0x56), self.g.mode != GMode::Ground);
                f.push("Brush -", Act::Key(VK_OEM_4), false);
                f.push("Brush +", Act::Key(VK_OEM_6), false);
                match self.g.mode {
                    GMode::Ground => {
                        f.push("Surface -", Act::Key(0x5A), false);
                        f.push("Surface +", Act::Key(0x58), false);
                        f.push("Grip -", Act::Key(0x4B), false);
                        f.push("Grip +", Act::Key(0x4C), false);
                        f.push("Take look", Act::Key(0x50), false);
                    }
                    GMode::Look => {
                        f.push("Dirt  Z", Act::Key(0x5A), self.g.look < 1.0);
                        f.push("Asphalt  X", Act::Key(0x58), self.g.look > 99.0);
                    }
                    GMode::Opacity => {
                        f.push("Worn  Z", Act::Key(0x5A), false);
                        f.push("Solid  X", Act::Key(0x58), self.g.opacity > 99.0);
                    }
                    GMode::Tint => {
                        f.push("Tint -  Z", Act::Key(0x5A), false);
                        f.push("Tint +  X", Act::Key(0x58), false);
                    }
                }
            }
            Tool::Bridge => {
                f.push("Style -", Act::Key(0x5A), false);
                f.push("Style +", Act::Key(0x58), false);
                f.push("Traffic line", Act::Key(R), self.b.line);
                f.push(if self.b.single { "One piece  C" } else { "Chain  C" }, Act::Key(0x43), self.b.single);
            }
            Tool::Path => {
                f.push("Delete box  Del", Act::Key(0x2E), false);
                f.push("Fill gaps  F", Act::Key(0x46), false);
                f.push(&format!("Surface: {}  R", self.pm.name()), Act::Key(R), self.pm != PathMat::Match);
                if self.pm != PathMat::Match {
                    f.push("Lanes -", Act::Key(VK_OEM_4), false);
                    f.push("Lanes +", Act::Key(VK_OEM_6), false);
                }
                f.newline();
                f.push("Restore shipped pavement under bridges", Act::RestoreUnder, false);
            }
            Tool::Grass => {
                f.push("Next mode  R", Act::Key(R), false);
                f.push("Size -", Act::Key(VK_OEM_4), false);
                f.push("Size +", Act::Key(VK_OEM_6), false);
                f.push("Density -", Act::Key(VK_OEM_COMMA), false);
                f.push("Density +", Act::Key(VK_OEM_PERIOD), false);
            }
            Tool::Terrain => {
                let b = &self.t.b;
                for (i, s) in crate::terrain::Shape::ALL.iter().enumerate() {
                    f.push(s.name(), Act::Shape(i), *s == b.shape);
                }
                f.newline();
                for (i, edge) in [crate::terrain::Edge::Soft, crate::terrain::Edge::Linear, crate::terrain::Edge::Hard].iter().enumerate() {
                    f.push(edge.name(), Act::Edge(i), *edge == b.edge);
                }
                let size = if b.shape.by_points() { "Width" } else { "Size" };
                f.push(&format!("{size} -"), Act::Key(VK_OEM_4), false);
                f.push(&format!("{size} +"), Act::Key(VK_OEM_6), false);
                f.push("Strength -", Act::Key(0x4B), false);
                f.push("Strength +", Act::Key(0x4C), false);
                let value = match b.shape {
                    crate::terrain::Shape::SetHeight => Some("Height"),
                    crate::terrain::Shape::Cliff => Some("Cliff"),
                    crate::terrain::Shape::Terrace => Some("Step"),
                    crate::terrain::Shape::Ramp | crate::terrain::Shape::Path if pts => Some("Point"),
                    _ => None,
                };
                if let Some(v) = value {
                    f.push(&format!("{v} -"), Act::Key(0x22), false);
                    f.push(&format!("{v} +"), Act::Key(0x21), false);
                }
                if b.shape == crate::terrain::Shape::SetHeight {
                    f.push("Take height", Act::Key(0x50), false);
                }
                f.newline();
                f.push("Keep land under bridges  B", Act::Key(0x42), self.t.keep_bridges);
                if b.shape == crate::terrain::Shape::Smooth {
                    f.push(if self.t.keep_roads { "Roads kept level  C" } else { "Roads like land  C" }, Act::Key(0x43), self.t.keep_roads);
                }
                if b.shape == crate::terrain::Shape::LevelRoad {
                    f.push(self.bed_side_label(), Act::Key(0x43), self.t.bed_side == crate::terrain::BedSide::Pull);
                }
            }
        }
        if pts && matches!(self.tool, Tool::Road | Tool::Walk | Tool::Bridge | Tool::Terrain) {
            if self.tool != Tool::Bridge {
                f.push("Finish", Act::Key(VK_RETURN), false);
            }
            f.push("Cancel", Act::Cancel, false);
        }
    }

    fn pick(&mut self) {
        let (ux, uy) = ui::to_hud(self.mx, self.my, self.w, self.h);
        if self.on_panel(ux, uy) {
            self.hit = None;
            self.snap = None;
            return;
        }
        let dir = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        self.hit = hit_ground(self.view.eye, dir, REACH_M, &mut |x, z| top(x, z));
        self.snap = None;
        self.end_snap = None;
        if matches!(self.tool, Tool::Road | Tool::Walk | Tool::Bridge) {
            if let Some(p) = self.hit {
                let reach = if self.auto_join || self.tool == Tool::Bridge { SNAP_M } else { EXACT_SNAP_M };
                // only a box on the level the cursor is on: on a deck never the street under it
                let (lo, hi) = level_band(p);
                self.snap = grid().nearest_band(self.tool.kind(), p.x, p.z, lo, hi, reach);
                // no red box there: a placed road's end draws the point onto it exactly, so the new road goes on from it (a splice)
                if self.snap.is_none() && self.tool == Tool::Road && !self.r.surface.line_only() {
                    self.end_snap = self.road_end_near(p.x, p.z, EXACT_SNAP_M);
                }
            }
        }
    }

    /// the point a click would add
    fn target(&self) -> Option<(f32, f32)> {
        if let Some(i) = self.snap {
            let (x, _, z) = grid().point(i);
            return Some((x, z));
        }
        if let Some(p) = self.end_snap {
            return Some(p);
        }
        self.hit.map(|p| (p.x, p.z))
    }
}

/// The heights a pick at the cursor's point reaches (with LEVEL_M more either side, see Grid::nearest_band). On a bridge deck
/// only the deck's own level. Elsewhere from the ground (which can lie under water: roads there follow it) up to the point.
fn level_band(p: V3) -> (f32, f32) {
    if bridgetool::deck_y(p.x, p.z).is_some() {
        (p.y, p.y)
    } else {
        (sample(HEIGHTS as usize as *const f32, p.x, p.z).min(p.y), p.y)
    }
}

fn game_dir() -> PathBuf {
    let mut b = [0u8; 600];
    let n = unsafe { GetModuleFileNameA(0, b.as_mut_ptr(), b.len() as u32) } as usize;
    let s = String::from_utf8_lossy(&b[..n]).into_owned();
    PathBuf::from(s).parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// the route files as they were before this session, the last five sessions are kept
fn backup(f: &mut fs::File, dir: &std::path::Path, go: u64, wo: u64) -> Result<(), String> {
    let edits = dir.join("Edits");
    fs::create_dir_all(&edits).map_err(|e| format!("Edits folder: {e}"))?;
    for i in (1..5).rev() {
        let _ = fs::rename(edits.join(format!("routes-backup-{i}.bin")), edits.join(format!("routes-backup-{}.bin", i + 1)));
    }
    let mut b = vec![0u8; BYTES + CELLS];
    f.seek(SeekFrom::Start(go)).map_err(|e| e.to_string())?;
    f.read_exact(&mut b[..BYTES]).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(wo)).map_err(|e| e.to_string())?;
    f.read_exact(&mut b[BYTES..]).map_err(|e| e.to_string())?;
    fs::write(edits.join("routes-backup-1.bin"), &b).map_err(|e| format!("backup: {e}"))
}

fn ed() -> Option<&'static mut Ed> {
    unsafe { ED.as_mut() }
}

/// # Safety
/// `vars` is the viewer's variable block in the .crvw section.
#[no_mangle]
pub unsafe extern "C" fn cw_init(vars: *mut u32) {
    if !ED.is_null() {
        return;
    }
    AddVectoredExceptionHandler(1, on_crash);
    let e = Ed {
        vars,
        hwnd: 0,
        w: 1920.0,
        h: 1080.0,
        mx: 960,
        my: 540,
        view: View::default(),
        hit: None,
        end_snap: None,
        snap: None,
        tool: Tool::Road,
        pts: Vec::new(),
        snapped: Vec::new(),
        lane: LANE_ROAD,
        brush: 8.0,
        held: false,
        stroke: Edit::default(),
        undo: Vec::new(),
        redo: Vec::new(),
        o: ObjTool::default(),
        g: GroundTool::new(vars.add(V_TABLE) as *mut f32),
        r: RoadTool::default(),
        b: BridgeTool::default(),
        gr: GrassTool::new(),
        t: TerrainTool::default(),
        changed: BTreeSet::new(),
        backed_up: false,
        msg: "Ready".into(),
        msg_col: GREY,
        msg_frame: 0,
        esc_frame: 0,
        frame: 0,
        panel: true,
        routes_on: true,
        look_from: Point::default(),
        buttons: Vec::new(),
        look_lock: false,
        auto_join: false,
        sel: None,
        pm: PathMat::Match,
        plane: LANE_ROAD,
        route_rev: 0,
        stats: None,
        panel_box: Vec::new(),
        help: false,
        look_tick: 0,
        raw_asked: false,
        hold_vk: 0,
        hold_ms: 0,
        slider: None,
        cam_ground: false,
        cam_ok: *vars.add(V_FLOOR) == FLOOR_ON.to_bits(),
        phys_said: false,
        cut_a: None,
    };
    e.set_var(V_LOOK, 0);
    e.set_var(V_SHOW, 0);
    if e.cam_ok {
        e.set_var(V_FLOOR, FLOOR_OFF.to_bits()); // through the ground by default
    }
    ED = Box::into_raw(Box::new(e));
    let e = &mut *ED;
    e.g.boot();
    e.set_var(V_GRID, e.g.grid.as_ptr() as u32);
}

fn tool_key(e: &mut Ed, t: Tool, name: &str) {
    if e.tool != t {
        e.sel = None;
        e.terrain_release();
        e.pts.clear();
        e.snapped.clear();
        e.obj_cancel();
    }
    e.tool = t;
    e.say(name.into(), YELLOW);
}

/// keys that step a setting: held down, they step faster (player 2026-11-19: "pressing it and holding it, will make the
/// brush or other things bigger or smaller faster"): one step per key repeat at first, 3 after HOLD_FAST_MS, 8 after
/// HOLD_FASTER_MS. Toggles on these keys only act on the first press, so repeats never flip them
const STEP_KEYS: [u32; 6] = [VK_OEM_4, VK_OEM_6, VK_OEM_COMMA, VK_OEM_PERIOD, 0x4B, 0x4C];
const HOLD_FAST_MS: u32 = 500;
const HOLD_FASTER_MS: u32 = 1500;

pub fn hold_steps(held_ms: u32) -> u32 {
    if held_ms < HOLD_FAST_MS { 1 } else if held_ms < HOLD_FASTER_MS { 3 } else { 8 }
}

fn key(e: &mut Ed, vk: u32, lp: u32) -> u32 {
    let repeat = lp & 0x4000_0000 != 0;
    if !STEP_KEYS.contains(&vk) {
        return key_once(e, vk, lp);
    }
    let now = unsafe { GetTickCount() };
    if !repeat || e.hold_vk != vk {
        e.hold_vk = vk;
        e.hold_ms = now;
        return key_once(e, vk, lp);
    }
    let mut r = 0;
    for _ in 0..hold_steps(now.wrapping_sub(e.hold_ms)) {
        r = key_once(e, vk, lp);
    }
    r
}

fn key_once(e: &mut Ed, vk: u32, lp: u32) -> u32 {
    let repeat = lp & 0x4000_0000 != 0;
    if e.tool == Tool::Objects && e.obj_field_active() && e.obj_field_key(vk) {
        return 1;
    }
    let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
    if ctrl {
        match vk {
            0x5A if !repeat => e.step_history(true),
            0x59 if !repeat => e.step_history(false),
            0x53 if !repeat => e.save(),
            0x5A | 0x59 | 0x53 => {}
            _ => return 0,
        }
        return 1;
    }
    if e.tool == Tool::Objects && e.obj_key(vk, repeat) {
        return 1;
    }
    if e.tool == Tool::Ground && e.ground_key(vk, repeat) {
        return 1;
    }
    if e.tool == Tool::Bridge && e.bridge_key(vk, repeat) {
        return 1;
    }
    if e.tool == Tool::Terrain && e.terrain_key(vk, repeat) {
        return 1;
    }
    if e.tool == Tool::Grass && e.grass_key(vk, repeat) {
        return 1;
    }
    if matches!(e.tool, Tool::Road | Tool::Walk) && vk == 0x4A && !repeat {
        e.auto_join = !e.auto_join;
        e.say(if e.auto_join { "Auto join ON: line ends reach the network by themselves, up to 8 m" } else { "Auto join OFF: end a line on the red box you want, nothing is added for you" }.into(), YELLOW);
        return 1;
    }
    if e.tool == Tool::Road {
        match vk {
            0x52 if !repeat => {
                e.r.cycle();
                e.line_settings();
                let n = e.r.surface_name();
                e.say(format!("New lines make: {n}"), YELLOW);
                return 1;
            }
            0x46 if !repeat => {
                e.fix_junctions_here();
                return 1;
            }
            0x46 => return 1,
            0x4B if !repeat => {
                e.restore_lines_here(false);
                return 1;
            }
            0x4B => return 1,
            0x55 if !repeat && e.r.surface.is_stripe() => {
                e.r.stripe_dashed = !e.r.stripe_dashed;
                e.say(if e.r.stripe_dashed { "Stripes: DASHED, 4 m on, 4 m off (like the shipped centre line). U: solid" } else { "Stripes: SOLID. U: dashed" }.into(), YELLOW);
                return 1;
            }
            0x43 if !repeat && e.r.flatten && !e.r.surface.line_only() => {
                e.toggle_bed_side();
                return 1;
            }
            0x47 if !repeat && !e.r.surface.line_only() => {
                e.r.flatten = !e.r.flatten;
                e.say(if e.r.flatten { "Ground: FLATTEN - a new road gets a level bed first: level across, smooth along (sliders). G: follow" } else { "Ground: FOLLOW - a new road lies on the land as it is, nothing else changes. G: flatten" }.into(), YELLOW);
                return 1;
            }
            0x4F if !repeat => {
                e.r.solid_on_water = !e.r.solid_on_water;
                e.say(if e.r.solid_on_water { "Over water: a solid road on top of the water" } else { "Over water: the road follows the ground, under the water" }.into(), YELLOW);
                return 1;
            }
            0x4C if !repeat => {
                e.r.with_line = !e.r.with_line;
                e.say(if e.r.with_line { "Roads get an AI line" } else { "Roads are painted with no AI line: draw it later" }.into(), YELLOW);
                return 1;
            }
            VK_OEM_COMMA | VK_OEM_PERIOD => {
                e.r.widen(vk == VK_OEM_PERIOD);
                e.line_settings();
                let n = e.r.surface_name();
                e.say(format!("New lines make: {n}"), YELLOW);
                return 1;
            }
            _ => {}
        }
    }
    if e.tool == Tool::Walk {
        match vk {
            0x52 if !repeat => {
                e.r.walk_paint = !e.r.walk_paint;
                let n = e.r.walk_name();
                e.say(format!("New lines make: {n}"), YELLOW);
                return 1;
            }
            0x4C if !repeat => {
                e.r.with_line = !e.r.with_line;
                e.say(if e.r.with_line { "Sidewalks get an AI line" } else { "Sidewalks are painted with no AI line: draw it later" }.into(), YELLOW);
                return 1;
            }
            VK_OEM_COMMA | VK_OEM_PERIOD => {
                e.r.widen_walk(vk == VK_OEM_PERIOD);
                let n = e.r.walk_name();
                e.say(format!("New lines make: {n}"), YELLOW);
                return 1;
            }
            _ => {}
        }
    }
    if e.tool == Tool::Path {
        if vk == VK_OEM_4 || vk == VK_OEM_6 {
            e.path_lanes(vk == VK_OEM_6);
            return 1;
        }
        if !repeat {
            match vk {
                0x2E => {
                    e.path_delete();
                    return 1;
                }
                0x46 => {
                    e.path_fill();
                    return 1;
                }
                0x52 => {
                    e.path_material();
                    return 1;
                }
                VK_ESCAPE if e.path_escape() => return 1,
                _ => {}
            }
        }
    }
    if e.tool == Tool::Erase && vk == 0x52 && !repeat {
        e.cut_a = None;
        e.r.erase_mode = e.r.erase_mode.next();
        e.say(e.r.erase_mode.say().into(), YELLOW);
        return 1;
    }
    match vk {
        0x31 => tool_key(e, Tool::Road, "Tool: traffic road"),
        0x32 => tool_key(e, Tool::Walk, "Tool: walkway"),
        0x33 => tool_key(e, Tool::Erase, "Tool: erase"),
        0x34 => tool_key(e, Tool::Objects, "Tool: buildings and objects"),
        0x35 => tool_key(e, Tool::Ground, "Tool: ground and road surfaces"),
        0x36 => tool_key(e, Tool::Bridge, "Tool: bridges"),
        0x37 => tool_key(e, Tool::Grass, "Tool: grass"),
        0x38 => tool_key(e, Tool::Terrain, "Tool: terrain"),
        0x39 => tool_key(e, Tool::Path, "Tool: AI path - red boxes and yellow links, only where you put them. F fills gaps, H shows the grid's stats"),
        VK_RETURN if !repeat => e.finish_line(),
        VK_F1 if !repeat => e.help = !e.help,
        VK_F2 if !repeat => e.panel = !e.panel,
        VK_F3 if !repeat => e.toggle_cam_ground(),
        VK_F3 => {}
        0x4D if !repeat => e.toggle_look(),
        VK_INSERT if !repeat => e.routes_on = !e.routes_on,
        VK_OEM_4 | VK_OEM_6 => {
            let up = vk == VK_OEM_6;
            if e.tool == Tool::Erase {
                e.brush = (e.brush + if up { 2.0 } else { -2.0 }).clamp(4.0, 40.0);
                e.say(format!("Eraser size {:.0} m", e.brush), YELLOW);
            } else {
                let (lo, hi) = if e.r.surface == Surface::LineDirt { (0, LANE_DIRT_MAX) } else { (LANE_CITY_MIN, 100) };
                e.lane = if up { e.lane.saturating_add(5) } else { e.lane.saturating_sub(5) }.clamp(lo, hi);
                e.say(format!("Lanes {:.1} m from the centre line, {}", lane_metres(e.lane), surface_word(e.lane)), YELLOW);
            }
        }
        VK_ESCAPE => {
            if repeat {
                return 1;
            }
            if !e.pts.is_empty() {
                e.pts.clear();
                e.snapped.clear();
                e.say("Line cancelled".into(), GREY);
                return 1;
            }
            if e.cut_a.take().is_some() {
                e.say("Cut cancelled".into(), GREY);
                return 1;
            }
            if e.obj_cancel() {
                return 1;
            }
            if !e.unsaved() {
                return 0; // Debug out quits the game
            }
            if e.esc_frame != 0 && e.frame.wrapping_sub(e.esc_frame) < ESC_FRAMES {
                return 0;
            }
            e.esc_frame = e.frame;
            e.say("NOT SAVED. Ctrl+S saves, Esc again quits without saving".into(), RED);
        }
        VK_LEFT..=VK_DOWN => {} // these would drive the parked car
        // the game's own debug keys F and G (Debug out: wireframe / flat shading) never reach it from the editor: live
        // 2026-11-12 a G meant for tool 4 landed in tool 5 and flat shading turned every road's soft edge into a sawtooth
        0x46 | 0x47 => {}
        _ => return 0,
    }
    1
}

/// Mouse look reads the mouse itself: no cursor to move back, nothing lost between frames, no pointer acceleration.
fn ask_raw_mouse(e: &mut Ed, hwnd: u32) {
    let d = RawDevice { page: 1, usage: 2, flags: 0, target: hwnd };
    let ok = unsafe { RegisterRawInputDevices(&d, 1, core::mem::size_of::<RawDevice>() as u32) };
    e.set_var(V_RAW, (ok != 0) as u32);
}

fn raw_mouse(e: &mut Ed, handle: u32) {
    #[repr(align(8))]
    struct Buf([u8; 64]);
    let mut b = Buf([0; 64]);
    let mut size = b.0.len() as u32;
    let got = unsafe { GetRawInputData(handle, RID_INPUT, b.0.as_mut_ptr(), &mut size, RAW_HEADER as u32) };
    if got == u32::MAX || (got as usize) < RAW_HEADER + 24 {
        return;
    }
    let word = |o: usize| u32::from_le_bytes([b.0[o], b.0[o + 1], b.0[o + 2], b.0[o + 3]]);
    let flags = u16::from_le_bytes([b.0[RAW_HEADER], b.0[RAW_HEADER + 1]]);
    if word(0) != RIM_TYPEMOUSE || flags & MOUSE_MOVE_ABSOLUTE != 0 {
        return;
    }
    let (dx, dy) = (word(RAW_HEADER + 12) as i32, word(RAW_HEADER + 16) as i32);
    if e.var(V_LOOK) != 0 {
        e.set_var(V_MX, (e.var(V_MX) as i32).wrapping_add(dx) as u32);
        e.set_var(V_MY, (e.var(V_MY) as i32).wrapping_add(dy) as u32);
    } else if e.obj_twisting() {
        e.obj_twist_add(dx, dy);
    }
}

/// the Windows arrow (on: the display count brought back to visible, only as far as needed so the viewer's own
/// hide / show pairs stay balanced) or no cursor (looking round)
fn show_arrow(on: bool) {
    unsafe {
        if on {
            // up by one until the count is 0 (shown); if it was already 0 or more, the +1 went too far: back by one
            let mut c = ShowCursor(1);
            let mut guard = 0;
            while c < 0 && guard < 64 {
                c = ShowCursor(1);
                guard += 1;
            }
            if c > 0 {
                ShowCursor(0);
            }
            SetCursor(LoadCursorW(0, IDC_ARROW));
        } else {
            SetCursor(0);
        }
    }
}

/// Runs first in the game's window procedure. Nonzero: the message stops here.
#[no_mangle]
pub extern "C" fn cw_msg(hwnd: u32, msg: u32, wp: u32, lp: u32) -> u32 {
    let Some(e) = ed() else { return 0 };
    e.hwnd = hwnd;
    if !e.raw_asked {
        e.raw_asked = true;
        ask_raw_mouse(e, hwnd);
    }
    match msg {
        WM_SETCURSOR if lp & 0xFFFF == HTCLIENT => {
            // player 2026-11-08: "make the Windows cursor always appear on the game so I know where to click on the UI".
            // The game answers this with SetCursor(0) (0x0045672b): the editor shows the arrow instead, hidden only
            // while the mouse looks round
            show_arrow(e.var(V_LOOK) == 0 && !e.obj_twisting());
            1
        }
        WM_INPUT => {
            if e.var(V_LOOK) != 0 || e.obj_twisting() {
                raw_mouse(e, lp);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if e.tool == Tool::Objects && e.var(V_LOOK) == 0 {
                e.obj_wheel(((wp >> 16) as i16 as i32) / 120);
                return 1;
            }
            0
        }
        WM_MOUSEMOVE => {
            if e.var(V_LOOK) == 0 {
                e.mx = (lp & 0xFFFF) as i16 as i32;
                e.my = (lp >> 16) as i16 as i32;
            }
            if e.slider.is_some() {
                e.slider_drag();
            }
            0
        }
        WM_LBUTTONDOWN => {
            if e.var(V_LOOK) != 0 {
                return 1; // looking: the cursor is hidden and frozen, a click would land on whatever was under it before
            }
            e.mx = (lp & 0xFFFF) as i16 as i32;
            e.my = (lp >> 16) as i16 as i32;
            let (ux, uy) = ui::to_hud(e.mx, e.my, e.w, e.h);
            if let Some(a) = ui::hit(&e.buttons, ux, uy) {
                e.press_button(a);
                return 1;
            }
            if e.on_panel(ux, uy) {
                return 1;
            }
            e.pick();
            if e.tool == Tool::Objects {
                e.obj_press();
            } else if e.tool == Tool::Ground {
                e.ground_press();
            } else if e.tool == Tool::Grass {
                e.grass_press();
            } else if e.tool == Tool::Terrain {
                e.terrain_press();
            } else if e.tool == Tool::Path {
                e.path_click();
            } else if e.tool == Tool::Erase && e.r.erase_mode == EraseMode::Cut {
                e.cut_click();
            } else if e.tool == Tool::Erase {
                e.held = true;
                e.erase_step();
            } else if let Some(p) = e.target() {
                if e.pts.last().is_some_and(|l| (l.0 - p.0).hypot(l.1 - p.1) < SAME_POINT_M) {
                    return 1; // a double click is one point
                }
                e.pts.push(p);
                e.snapped.push(e.snap.is_some());
                let n = e.pts.len();
                if e.tool != Tool::Bridge {
                    e.say(format!("Point {n}: right click or Enter finishes the line"), YELLOW);
                } else if n == 2 {
                    e.finish_line();
                }
            }
            1
        }
        WM_LBUTTONUP if e.slider.is_some() => {
            e.slider = None;
            1
        }
        WM_LBUTTONUP => {
            if e.held {
                e.end_stroke();
            }
            e.obj_release();
            e.ground_release();
            e.grass_release();
            e.terrain_release();
            1
        }
        WM_RBUTTONDOWN => {
            unsafe {
                GetCursorPos(&mut e.look_from); // the hidden cursor wanders during a look: it goes back here
                e.look_tick = GetTickCount();
                SetCapture(hwnd);
            }
            // tool 4 carrying a new or copied object: hold right and move the mouse to twist it (the gravity gun)
            if e.tool == Tool::Objects && e.var(V_LOOK) == 0 && e.obj_twist_start() {
                show_arrow(false);
                return 1;
            }
            e.set_var(V_WARP, 1);
            e.set_var(V_LOOK, 1);
            1
        }
        WM_RBUTTONUP => {
            let quick = unsafe { GetTickCount().wrapping_sub(e.look_tick) < RIGHT_CLICK_MS };
            if e.obj_twisting() {
                let moved = e.obj_twist_end();
                unsafe {
                    ReleaseCapture();
                    SetCursorPos(e.look_from.x, e.look_from.y);
                }
                show_arrow(true);
                if !moved && quick {
                    e.obj_cancel(); // a quick right click still drops what is carried
                }
                return 1;
            }
            if !e.look_lock {
                e.set_var(V_LOOK, 0);
                e.set_var(V_WARP, 1);
                unsafe {
                    ReleaseCapture();
                    SetCursorPos(e.look_from.x, e.look_from.y);
                }
            }
            if quick && !e.pts.is_empty() {
                e.finish_line();
            } else if quick {
                e.obj_cancel();
            }
            1
        }
        WM_KEYDOWN => key(e, wp, lp),
        WM_ACTIVATEAPP if wp == 0 => {
            // Alt-Tab: let go of everything a button was holding
            e.look_lock = false;
            if e.obj_twisting() {
                e.obj_twist_end();
                unsafe {
                    ReleaseCapture();
                    SetCursorPos(e.look_from.x, e.look_from.y);
                }
            }
            if e.var(V_LOOK) != 0 {
                e.set_var(V_LOOK, 0);
                unsafe {
                    ReleaseCapture();
                    SetCursorPos(e.look_from.x, e.look_from.y);
                }
            }
            if e.held {
                e.end_stroke();
            }
            e.obj_release();
            e.ground_release();
            e.grass_release();
            e.terrain_release();
            0
        }
        _ => 0,
    }
}

/// Every frame from the camera step: the true camera (the render passes move it later).
#[no_mangle]
pub extern "C" fn cw_frame(cam: u32) {
    let Some(e) = ed() else { return };
    e.frame = e.frame.wrapping_add(1);
    // the physics copy of the land is checked once the map is in (physics.rs); if it is not what the game built, say so once
    if !e.phys_said {
        match physics::check() {
            Some(true) => e.phys_said = true,
            Some(false) => {
                e.phys_said = true;
                e.say("Physics land not found: cars and the camera keep the land from load time until a restart".into(), ORANGE);
            }
            None => {}
        }
    }
    // the arrow also every frame while the game is in front and the pointer inside it (a SetCursor(0) of the game's
    // between two mouse moves would hide it until the next one)
    if e.hwnd != 0 && unsafe { GetForegroundWindow() } == e.hwnd {
        let mut p = Point { x: 0, y: 0 };
        let mut r = Rect::default();
        unsafe {
            GetCursorPos(&mut p);
            ScreenToClient(e.hwnd, &mut p);
            GetClientRect(e.hwnd, &mut r);
        }
        if p.x >= 0 && p.y >= 0 && p.x < r.right && p.y < r.bottom {
            show_arrow(e.var(V_LOOK) == 0 && !e.obj_twisting());
        }
    }
    e.bridge_frame();
    let mut r = Rect::default();
    if e.hwnd != 0 && unsafe { GetClientRect(e.hwnd, &mut r) } != 0 && r.right > 0 && r.bottom > 0 {
        e.w = r.right as f32;
        e.h = r.bottom as f32;
    }
    e.view = view(read_v3(cam + 0x70), read_v3(cam + 0x7C), read_v3(cam + 0x88), e.w, e.h);
    if e.shows_route_stats() {
        e.count_routes();
    }
    unsafe { *(ROUTES_ON as usize as *mut u32) = (e.routes_on || e.tool == Tool::Path || (!e.pts.is_empty() && e.tool != Tool::Terrain)) as u32 };
    if e.var(V_LOOK) != 0 {
        e.hit = None;
        return;
    }
    e.pick();
    e.grass_frame();
    e.terrain_frame();
    if e.held {
        e.erase_step();
    }
    if e.tool == Tool::Objects {
        e.obj_frame();
    }
    if e.tool == Tool::Ground {
        e.ground_step();
    }
}

fn ground_line(a: (f32, f32), b: (f32, f32), col: u32) {
    line_over_ground(a, b, col, 0.9);
}

fn line_over_ground(a: (f32, f32), b: (f32, f32), col: u32, lift: f32) {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let n = ((len / 4.0).ceil() as usize).clamp(1, 400);
    let at = |i: usize| {
        let t = i as f32 / n as f32;
        let (x, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        v3(x, top(x, z) + lift, z)
    };
    let mut p = at(0);
    for i in 1..=n {
        let q = at(i);
        line3(p, q, col);
        p = q;
    }
}

fn ring(c: (f32, f32), radius: f32, col: u32) {
    const SIDES: usize = 28;
    let at = |i: usize| {
        let t = i as f32 / SIDES as f32 * core::f32::consts::TAU;
        let (x, z) = (c.0 + t.cos() * radius, c.1 + t.sin() * radius);
        v3(x, top(x, z) + 0.9, z)
    };
    let mut p = at(0);
    for i in 1..=SIDES {
        let q = at(i);
        line3(p, q, col);
        p = q;
    }
}

/// Inside the world pass, right after the game drew the route network: same matrices, depth tested.
#[no_mangle]
pub extern "C" fn cw_draw3d() {
    let Some(e) = ed() else { return };
    if e.shows_route_stats() {
        e.draw_open_ends();
    }
    if e.tool == Tool::Objects {
        e.obj_draw3d();
        return;
    }
    if e.tool == Tool::Ground {
        e.ground_draw3d();
        return;
    }
    if e.tool == Tool::Bridge {
        e.bridge_draw3d();
    }
    if e.tool == Tool::Grass {
        e.grass_draw3d();
        return;
    }
    if e.tool == Tool::Terrain {
        e.terrain_draw3d();
        return;
    }
    if e.tool == Tool::Path {
        e.path_draw3d();
        return;
    }
    // a stripe shows as the line it will be, in its colour: no road edges, no lanes
    let stripe = e.tool == Tool::Road && e.r.surface.is_stripe();
    let col = if e.tool == Tool::Walk { BLUE } else if stripe { if e.r.surface == Surface::StripeYellow { YELLOW } else { WHITE } } else { RED };
    let plain_line = e.tool == Tool::Road && e.r.surface.line_only();
    let shows_edges = (e.tool == Tool::Road && !stripe) || (e.tool == Tool::Walk && e.r.walk_paint);
    // a road with paint: its centre is the yellow line, so the line being drawn shows as that
    let painted = e.tool == Tool::Road && !e.r.surface.is_dirt() && !stripe;
    for w in e.pts.windows(2) {
        ground_line(w[0], w[1], if painted { YELLOW } else if stripe { col } else { WHITE });
    }
    for &p in &e.pts {
        ring(p, 1.2, WHITE);
    }
    let Some(t) = e.target() else { return };
    if e.tool == Tool::Erase && e.r.erase_mode == EraseMode::Cut {
        // the first cut and the way to the second
        if let Some(a) = e.cut_a {
            ring((a.x, a.z), 1.5, RED);
            ground_line((a.x, a.z), t, ORANGE);
        }
        ring(t, 1.5, ORANGE);
        return;
    }
    if e.tool == Tool::Erase {
        ring(t, e.brush, ORANGE);
        return;
    }
    if let Some(&l) = e.pts.last() {
        ground_line(l, t, if painted { YELLOW } else { col });
    }
    if shows_edges {
        // the road as it would come out, bends and all. An AI line alone is not smoothed when it is made, so neither is its ghost
        let mut line = e.pts.clone();
        line.push(t);
        if line.len() >= 2 {
            let s = crate::roadmesh::resample(&if plain_line { line.clone() } else { crate::roadmesh::smooth(&line) }, PREVIEW_STEP);
            let width = if e.tool == Tool::Walk { e.r.walk_w } else { e.r.width() };
            let hw = width * 0.5;
            let lane = e.new_lane(line[0], line[line.len() - 1]);
            // a line is one pixel: several side by side read as a band
            let beside = |off: f32, col: u32, strands: &[f32]| {
                for d in strands {
                    for w in crate::roadmesh::parallel(&s, off + d).windows(2) {
                        line_over_ground(w[0], w[1], col, GHOST_LIFT);
                    }
                }
            };
            if painted {
                beside(0.0, YELLOW, &GHOST_THIN);
            }
            for sign in [-1.0, 1.0] {
                beside(hw * sign, if e.tool == Tool::Road { BLUE } else { YELLOW }, &GHOST_THIN);
                if painted {
                    beside((hw - crate::roadmesh::SHOULDER).max(0.0) * sign, WHITE, &GHOST_THIN);
                }
                // where cars drive, the game's own lane offset, one lane each way
                if plain_line || (e.tool == Tool::Road && e.r.with_line) {
                    beside(lane_metres(lane) * sign, GREEN, &GHOST_BOLD);
                }
            }
        }
    }
    let snapped = e.snap.is_some() || e.end_snap.is_some();
    ring(t, if snapped { 3.0 } else { 1.5 }, if snapped { GREEN } else { col });
}

/// With the HUD: a 2D pass in the game's 800 x 600 coordinates.
#[no_mangle]
pub extern "C" fn cw_draw2d(hud: u32) {
    let Some(e) = ed() else { return };
    let set: SetState = unsafe { transmute(0x0040_B0F0usize) };
    set(RENDER, 0);
    if e.var(V_LOOK) == 0 {
        let (x, y) = (e.mx as f32 * 800.0 / e.w, e.my as f32 * 600.0 / e.h);
        rect2(x - 6.0, y - 0.5, 12.0, 1.0, WHITE);
        rect2(x - 0.5, y - 6.0, 1.0, 12.0, WHITE);
    }
    let measure = |s: &str| text_w(hud, s);
    let (ux, uy) = ui::to_hud(e.mx, e.my, e.w, e.h);
    if !e.panel {
        let mut f = Flow::new(4.0, 4.0, 300.0, &measure);
        f.push_icon(crate::icons::HIDE, "World Editor  F2", Act::ShowPanel, false);
        let b = f.out[0].clone();
        draw_button(hud, &b, b.contains(ux, uy));
        e.panel_box = vec![(b.x, b.y, b.w, b.h)];
        e.buttons = f.out;
        publish_buttons(&e.buttons);
        return;
    }
    use crate::icons;
    const L: f32 = 11.0;
    const INSP_W: f32 = 236.0;
    const STATUS_H: f32 = 15.0;
    // the game's own stats (H) fill the top left corner: the toolbar starts beside them
    let left = if e.var(V_SHOW) != 0 { 116.0 } else { 0.0 };
    let mut bs: Vec<Button> = Vec::new();
    let mut boxes: Vec<(f32, f32, f32, f32)> = Vec::new();

    // ---- toolbar: Undo Redo Save | the nine tools | mouse look, AI routes, help, hide
    let mut tb = Flow::new(left + 4.0, 3.0, 796.0, &measure);
    tb.push_icon(icons::UNDO, "", Act::Undo, false);
    tb.push_icon(icons::REDO, "", Act::Redo, false);
    tb.push_icon(icons::SAVE, "", Act::Save, e.unsaved());
    tb.gap(8.0);
    for (n, t, name, ic) in [(1u8, Tool::Road, "1 Road", icons::ROAD), (2, Tool::Walk, "2 Walkway", icons::WALK),
                             (3, Tool::Erase, "3 Erase", icons::ERASE), (4, Tool::Objects, "4 Objects", icons::OBJECTS),
                             (5, Tool::Ground, "5 Ground", icons::GROUND), (6, Tool::Bridge, "6 Bridge", icons::BRIDGE),
                             (7, Tool::Grass, "7 Nature", icons::GRASS), (8, Tool::Terrain, "8 Terrain", icons::TERRAIN),
                             (9, Tool::Path, "9 AI path", icons::PATH)] {
        tb.push_icon(ic, name, Act::Tool(n), e.tool == t);
    }
    tb.gap(8.0);
    tb.push_icon(icons::LOOK, "", Act::Key(0x4D), e.look_lock);
    tb.push_icon(icons::CAM_GROUND, "", Act::Key(VK_F3), e.cam_ground);
    tb.push_icon(icons::ROUTES, "", Act::Key(VK_INSERT), e.routes_on);
    tb.push_icon(icons::HELP, "", Act::Key(VK_F1), e.help);
    tb.push_icon(icons::HIDE, "", Act::Key(VK_F2), false);
    let bar_h = tb.bottom() + 1.0;
    panel_frame(left, 0.0, 800.0 - left, bar_h);
    boxes.push((left, 0.0, 800.0 - left, bar_h));
    bs.extend(tb.out);

    // ---- inspector (right): the tool's name, what to do, its settings
    let ix = 800.0 - INSP_W;
    let iy = bar_h + 2.0;
    let x = ix + 6.0;
    let right = 800.0 - 6.0;
    unsafe { PANEL_RIGHT = right };
    // as tall as it came out last frame: the lines and buttons decide that below
    let last_h = e.panel_box.get(1).map_or(60.0, |b| b.3);
    panel_frame(ix, iy, INSP_W, last_h.max(40.0));
    let mut y = iy + 5.0;
    let title = match e.tool {
        Tool::Road => "ROAD",
        Tool::Walk => "WALKWAY",
        Tool::Erase => "ERASE",
        Tool::Objects => "OBJECTS",
        Tool::Ground => "GROUND PAINT",
        Tool::Bridge => "BRIDGE",
        Tool::Grass => "NATURE",
        Tool::Terrain => "TERRAIN",
        Tool::Path => "AI PATH",
    };
    text(hud, x, y, title, look::TITLE);
    y += L + 4.0;
    if e.tool == Tool::Objects {
        y = e.obj_panel(hud, x, y, L);
    } else if e.tool == Tool::Ground {
        y = e.ground_panel(hud, x, y, L);
    } else if e.tool == Tool::Bridge {
        y = e.bridge_panel(hud, x, y, L);
    } else if e.tool == Tool::Grass {
        y = e.grass_panel(hud, x, y, L);
    } else if e.tool == Tool::Terrain {
        y = e.terrain_panel(hud, x, y, L);
    } else {
        let hint = if e.tool == Tool::Path {
            "Click: box linked to the selected   Shift+click: box, no link   Click a box: select"
        } else if e.tool == Tool::Erase {
            if e.r.erase_mode == EraseMode::Reread {
                "Hold left mouse along a line    [ ] brush size"
            } else if e.r.erase_mode == EraseMode::Cut {
                "Click a road where the cut goes, then click where the piece ends. Inside a junction the cut moves to the edge of the road it meets. Esc cancels"
            } else {
                "Hold left mouse: erase    [ ] eraser size"
            }
        } else {
            "Left click: add point    Right click: finish"
        };
        y = para(hud, x, y, hint, WHITE, L);
        if e.tool == Tool::Road {
            y = para(hud, x, y, &format!("Makes: {}    R change    , . width", e.r.surface_name()), YELLOW, L);
            if e.r.surface.is_stripe() {
                y = para(hud, x, y, "Click points along a road, Enter: lane paint on the road there (nowhere else). U solid / dashed", YELLOW, L);
                y = para(hud, x, y, "New roads keep their own stripes. Tool 3 'Lane paint only' erases any stripe", GREY, L) - L;
            } else if !e.r.surface.line_only() {
                let ai = if e.r.with_line { "L: AI line on" } else { "L: AI line OFF, road only" };
                let on_water = if e.r.solid_on_water { "O: solid on the water" } else { "O: follows the ground under water" };
                y = para(hud, x, y, ai, YELLOW, L);
                y = para(hud, x, y, on_water, YELLOW, L);
                let ground = if e.r.flatten {
                    "G Ground: FLATTEN - the land under the new road is made level across, smooth along (sliders, C side), then the road is laid"
                } else {
                    "G Ground: FOLLOW - only the road is placed: ground, grass and trees stay as they are"
                };
                y = para(hud, x, y, ground, YELLOW, L);
                y = para(hud, x, y, "Junctions: paint cut back like the stock city, ends spliced.  F Fix junctions 250 m round the aim", GREY, L);
                y = para(hud, x, y, "K: shipped lines lost from shipped roads come back, 250 m round the aim (never on your own roads)", GREY, L) - L;
            }
            y += L;
        } else if e.tool == Tool::Walk {
            y = para(hud, x, y, &format!("Makes: {}    R change    , . width", e.r.walk_name()), YELLOW, L);
            if e.r.walk_paint {
                y = para(hud, x, y, if e.r.with_line { "L: AI line on" } else { "L: AI line OFF, sidewalk only" }, YELLOW, L);
                y = para(hud, x, y, "Only the sidewalk is placed: ground, grass and trees stay as they are", GREY, L) - L;
            }
            y += L;
        } else if e.tool == Tool::Erase {
            y = para(hud, x, y, e.r.erase_mode.panel(), YELLOW, L);
        } else if e.tool == Tool::Path {
            y = para(hud, x, y, "Ctrl+click a box: link / unlink it with the selected one    Del: delete the box    Esc: select none", YELLOW, L);
            y = para(hud, x, y, "F Fill gaps: touching boxes along the long links of the selected chain (or 250 m round the aim)", YELLOW, L);
            let lanes = if e.pm == PathMat::Match { String::new() } else { format!(", lanes {:.1} m  [ ]", lane_metres(e.plane)) };
            y = para(hud, x, y, &format!("New boxes: {}{lanes}  R change.  Nothing links by itself, 4 links a box at most", e.pm.name()), YELLOW, L);
            y = para(hud, x, y, "Never on or beside a box 10 m+ above or below (a deck over a street): link over it", YELLOW, L);
        }
    }
    if e.shows_route_stats() {
        if let Some((_, _, s)) = &e.stats {
            let (islands, linked) = (s.groups_touch.saturating_sub(1), s.groups_linked.saturating_sub(1));
            y = para(hud, x, y, &format!("AI grid (H): {} boxes, {islands} A* islands by touch ({linked} with links), {} long links up to {:.0} m", s.boxes, s.long_links, s.longest_m), if islands > 0 { ORANGE } else { GREY }, L);
            let at = e.hit.map_or((e.view.eye.x, e.view.eye.z), |p| (p.x, p.z));
            let g = grid();
            let nearest = s.open_ends.iter().map(|&i| {
                let (px, _, pz) = g.point(i);
                (px - at.0).hypot(pz - at.1)
            });
            let open = match nearest.reduce(f32::min) {
                None => "no open ends".to_string(),
                Some(d) => format!("{} open ends (rings), nearest {d:.0} m: races fail at dead ends", s.open_ends.len()),
            };
            // a clash: touching boxes 10 m+ apart in height, where the stock A* steps between two levels
            y = para(hud, x, y, &format!("{} long links skip another level (over or beside it), {} level clashes (touching boxes 10 m+ apart)", s.crossings, s.clashes), if s.clashes > 0 { ORANGE } else { GREY }, L);
            y = para(hud, x, y, &open, if s.open_ends.is_empty() { GREY } else { ORANGE }, L);
        }
    }
    let plain_line = e.tool == Tool::Road && e.r.surface.line_only();
    if plain_line {
        y = para(hud, x, y, &format!("[ ] lanes {:.1} m", lane_metres(e.lane)), YELLOW, L);
    }
    let mut f = Flow::new(x, y + 2.0, right, &measure);
    e.options(&mut f);
    y = f.bottom() + 2.0;
    bs.extend(f.out);
    // sliders: label and value, then the bar; a click or a drag anywhere on the row sets any value
    for k in e.knobs() {
        let (label, v, lo, hi, shown) = e.knob(k);
        let w = right - x;
        text(hud, x, y, label, look::TEXT);
        let sw = text_w(hud, &shown);
        text(hud, right - sw, y, &shown, look::TEXT_HI);
        let (bx, bw, by) = (x + SLIDER_PAD, w - 2.0 * SLIDER_PAD, y + 12.0);
        let t = if hi > lo { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let live = e.slider.map(|s| s.0) == Some(k);
        rect2(bx, by, bw, 4.0, look::EDGE);
        rect2(bx, by, (bw * t).max(1.0), 4.0, if live { look::LABEL_ON } else { look::TITLE });
        rect2(bx + bw * t - 1.5, by - 2.0, 3.0, 8.0, if live { look::LABEL_ON } else { look::TEXT_HI });
        bs.push(Button { x, y, w, h: ui::SLIDER_H, label: String::new(), act: Act::Slider(k), on: false, icon: 0 });
        y += ui::SLIDER_H + 2.0;
    }
    boxes.push((ix, iy, INSP_W, y + 3.0 - iy));

    // ---- status bar: a message, what the button under the mouse does, or the camera keys; saved or not on the right
    let sy = 600.0 - STATUS_H;
    panel_frame(0.0, sy, 800.0, STATUS_H);
    boxes.push((0.0, sy, 800.0, STATUS_H));
    let saved = if e.unsaved() {
        let mut parts = Vec::new();
        if !e.changed.is_empty() {
            parts.push(format!("{} line cells", e.changed.len()));
        }
        if !e.o.dirty.is_empty() {
            parts.push("objects".to_string());
        }
        if e.r.unsaved() {
            parts.push("roads".to_string());
        }
        if e.b.unsaved() {
            parts.push("bridges".to_string());
        }
        if e.gr.unsaved() {
            parts.push("grass".to_string());
        }
        if e.g.unsaved() {
            parts.push("paint".to_string());
        }
        format!("NOT SAVED: {}", parts.join(", "))
    } else {
        "all saved".to_string()
    };
    let sw = text_w(hud, &saved);
    text(hud, 794.0 - sw, sy + 2.0, &saved, if e.unsaved() { look::TITLE } else { look::HINT });
    let hover = bs.iter().find(|b| b.contains(ux, uy) && b.label.is_empty()).map(|b| act_name(b.act));
    let (msg, col) = if e.frame.wrapping_sub(e.msg_frame) < MSG_FRAMES {
        (e.msg.clone(), e.msg_col)
    } else if let Some(h) = hover {
        (h, look::TEXT_HI)
    } else {
        ("Right mouse or M: look    W A S D E Q: fly    Shift: fast    F1: help".to_string(), look::HINT)
    };
    text(hud, 6.0, sy + 2.0, &msg, col);

    // ---- F1: help
    if e.help {
        let lines = [
            "Hold the right mouse button or press M: look around",
            "W A S D: fly    E / Q: up / down    Shift: fast",
            "1 - 9: the tools    Ctrl+Z: undo    Ctrl+Y: redo    Ctrl+S: save",
            "T: time of day    H: the game stats    Insert: show the AI routes",
            "F3: the camera hits the ground and bridges, or flies through them",
            "Each tool has its keys written on its buttons, on the right",
            "F1: close this help    F2: hide the whole editor",
        ];
        let hw = 430.0;
        let hh = 22.0 + lines.len() as f32 * L + 6.0;
        let (hx, hy) = (((800.0 - INSP_W) - hw) / 2.0, 170.0);
        panel_frame(hx, hy, hw, hh);
        text(hud, hx + 8.0, hy + 6.0, "HELP", look::TITLE);
        for (k, l) in lines.iter().enumerate() {
            text(hud, hx + 8.0, hy + 22.0 + k as f32 * L, l, look::TEXT);
        }
        boxes.push((hx, hy, hw, hh));
    }
    for b in &bs {
        if !matches!(b.act, Act::Slider(_)) {
            draw_button(hud, b, b.contains(ux, uy));
        }
    }
    e.buttons = bs;
    e.panel_box = boxes;
    publish_buttons(&e.buttons);
}

/// Where the buttons are, for test scripts only (read from outside, never written there): count, then x, y, w, h, action code each,
/// in the HUD's 800 x 600.
#[no_mangle]
pub static mut CW_UI: [f32; 1 + 96 * 5] = [0.0; 1 + 96 * 5];

fn publish_buttons(bs: &[Button]) {
    unsafe {
        let t = &mut *core::ptr::addr_of_mut!(CW_UI);
        let n = bs.len().min(96);
        t[0] = n as f32;
        for (k, b) in bs.iter().take(n).enumerate() {
            let c = ui::code(b.act);
            t[1 + k * 5..6 + k * 5].copy_from_slice(&[b.x, b.y, b.w, b.h, if b.on { -c } else { c }]);
        }
    }
}

/// a panel (2026-11-13): flat dark grey with a thin border and a hairline of light along its top
fn panel_frame(x: f32, y: f32, w: f32, h: f32) {
    rect2(x, y, w, h, look::RIM_SIDE);
    rect2(x + 1.0, y + 1.0, w - 2.0, h - 2.0, look::PANEL);
    rect2(x + 1.0, y + 1.0, w - 2.0, 1.0, look::RIM_LIGHT);
}

/// a button (2026-11-13): grey, lighter under the mouse, dark amber with an amber ring when on; its icon (icons.rs) drawn
/// as filled runs in the label's colour (amber when on), then the label
fn draw_button(hud: u32, b: &Button, hover: bool) {
    let (fill, edge, label) = if b.on {
        (look::BTN_ON, look::EDGE_ON, look::LABEL_ON)
    } else if hover {
        (look::BTN_HOVER, look::EDGE_HOVER, look::TEXT_HI)
    } else {
        (look::BTN, look::EDGE, look::LABEL)
    };
    rect2(b.x, b.y, b.w, b.h, edge);
    rect2(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0, fill);
    let mut tx = b.x + ui::PAD;
    if b.icon != 0 {
        let (ix, iy) = (b.x + ui::PAD - 1.0, b.y + ((b.h - ui::ICON) / 2.0).floor());
        let ic = if b.on { look::TITLE } else { label };
        for (cx, cy, w) in crate::icons::runs(b.icon) {
            rect2(ix + cx as f32, iy + cy as f32, w as f32, 1.0, ic);
        }
        tx = ix + ui::ICON + 3.0;
    }
    if !b.label.is_empty() {
        text(hud, tx, b.y + 3.0, &b.label, label); // the player: labels sat too close to the top edge
    }
}

/// how wide the game's font draws a text: its own glyph widths and spacing (0x0046ff30), at the editor's scale
fn text_w(hud: u32, s: &str) -> f32 {
    let f = hud + 0x154;
    let rf = |a: u32| unsafe { (a as usize as *const f32).read_unaligned() };
    let scale = rf(f + 0x21F4) * 0.525;
    let space = rf(f + 0x21F0);
    s.bytes()
        .map(|c| {
            if !(0x20..0x7F).contains(&c) {
                return 0.0; // the editor only writes plain text: anything else could index past the font's table
            }
            let g = unsafe { ((f + 0x1FE6 + c as u32 * 2) as usize as *const u16).read_unaligned() } as u32;
            if g > 0x400 {
                return 0.0; // no glyph
            }
            (rf(f + (g + 0x13) * 0x1C) + space) * scale
        })
        .sum()
}
