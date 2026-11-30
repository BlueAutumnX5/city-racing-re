//! Tool 5: the ground. The whole map is one picture, Data/Landscape/LandscapeTex.jpg (1024 x 1024, 2.34 m a pixel, X8R8G8B8 in
//! the managed pool), so a surface is pixels in it plus a cell in a new 600 x 600 grid. The grid and a table of surface types
//! are what the car code reads: the game itself has no materials, its only "off road" is the distance from the nearest red line.
//! Roads blend Roads01 and Roads02 through RoadsAlpha.jpg (256 x 256, the whole map): V switches the brush to that mask.
//! Slots are held by the game's texture list: pointers at list + 0x3FC00, names at list + slot * 0xFF.
//! Pictures are saved as BMP under their .jpg names: D3DX goes by the content, not the name.

use super::*;

const TEXLIST: u32 = RENDER + 0x27C;
const POINTERS: u32 = 0x3FC00;
const NAME_STEP: u32 = 0xFF;
const SLOT_GROUND: u32 = MAP + 0x0128_C36C;
const SLOT_ROADMIX: u32 = MAP + 0x0128_C380;
const FILE_GROUND: &str = "Data/Landscape/LandscapeTex.jpg";
const FILE_ROADMIX: &str = "Data/Landscape/RoadsAlpha.jpg";
const SURFACE_FILE: &str = "crsurface.dat";
const MAGIC: &[u8; 4] = b"CRSF";
const LOCK_READONLY: u32 = 0x10;
const FMT_X8R8G8B8: u32 = 22;
const FMT_R5G6B5: u32 = 23;
pub const GRID: usize = 600;
pub const TYPES_MAX: usize = 16;
const WORLD: f32 = 1200.0;
const SPAN: f32 = 2400.0;
const CELL_M: f32 = 4.0;
const TILE: usize = 64;
const MASK_SPOT: usize = 8;
const NOISE: f32 = 0.07;
pub(super) const BRUSH_MIN: f32 = 4.0;
pub(super) const BRUSH_MAX: f32 = 80.0;
const GRIP_STEP: f32 = 0.05;
pub(super) const GRIP_MIN: f32 = 0.05;
pub(super) const GRIP_MAX: f32 = 2.0;
const VK_SHIFT: i32 = 0x10;

/// name, colour, grip as a share of the car's own tyres. 0 is the map as shipped.
/// Player 2026-11-07: factory grip FOR NOW, so painting changes only the look; K L still sets a surface's grip by hand.
/// The grips once here, for when that comes back: Concrete .95, Dirt .8, Sand .6, Grass .7, Rock .85, Mud .45, Snow .35, Ice .15.
const SURFACES: [(&str, [u8; 3], f32); 10] = [
    ("Original", [0, 0, 0], 1.0),
    ("Asphalt", [72, 72, 76], 1.0),
    ("Concrete", [150, 148, 140], 1.0),
    ("Dirt", [122, 92, 62], 1.0),
    ("Sand", [214, 190, 140], 1.0),
    ("Grass", [84, 112, 52], 1.0),
    ("Rock", [118, 112, 104], 1.0),
    ("Mud", [70, 52, 38], 1.0),
    ("Snow", [235, 238, 242], 1.0),
    ("Ice", [190, 220, 235], 1.0),
];

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
struct LevelDesc {
    format: u32,
    kind: u32,
    usage: u32,
    pool: u32,
    multisample: u32,
    quality: u32,
    width: u32,
    height: u32,
}

#[repr(C)]
struct Locked {
    pitch: i32,
    bits: *mut u8,
}

type GetCount = extern "system" fn(u32) -> u32;
type GetDesc = extern "system" fn(u32, u32, *mut LevelDesc) -> i32;
type Lock = extern "system" fn(u32, u32, *mut Locked, *const Rect, u32) -> i32;
type Unlock = extern "system" fn(u32, u32) -> i32;

fn method(tex: u32, slot: usize) -> usize {
    unsafe {
        let vt = (tex as usize as *const usize).read_unaligned();
        ((vt + slot * 4) as *const usize).read_unaligned()
    }
}

/// the D3D texture in a game slot, only if the game calls it what we expect
fn texture(slot_var: u32, want: &str) -> Option<u32> {
    let id = unsafe { (slot_var as usize as *const u32).read_unaligned() };
    if id >= 0x400 {
        return None;
    }
    let tex = unsafe { ((TEXLIST + POINTERS + id * 4) as usize as *const u32).read_unaligned() };
    let mut name = String::new();
    for i in 0..NAME_STEP {
        let b = unsafe { *((TEXLIST + id * NAME_STEP + i) as usize as *const u8) };
        if b == 0 {
            break;
        }
        name.push(b as char);
    }
    (tex != 0 && name.contains(want)).then_some(tex)
}

fn from_565(p: u16) -> u32 {
    let (r, g, b) = ((p >> 11) as u32 & 31, (p >> 5) as u32 & 63, p as u32 & 31);
    ((r << 3 | r >> 2) << 16) | ((g << 2 | g >> 4) << 8) | (b << 3 | b >> 2)
}

fn to_565(p: u32) -> u16 {
    (((p >> 8) & 0xF800) | ((p >> 5) & 0x07E0) | ((p >> 3) & 0x001F)) as u16
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t + 0.5) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn average(p: [u32; 4]) -> u32 {
    let ch = |s: u32| ((p.iter().map(|v| (v >> s) & 255).sum::<u32>() + 2) / 4) << s;
    ch(16) | ch(8) | ch(0)
}

fn noise(x: usize, y: usize) -> f32 {
    let h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    let h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE3D);
    ((h >> 16) & 255) as f32 / 255.0
}

#[derive(Clone, Copy, Default)]
struct Area {
    x0: usize,
    y0: usize,
    x1: usize, // past the end
    y1: usize,
}

impl Area {
    fn add(&mut self, o: Area) {
        if self.x1 == self.x0 {
            *self = o;
            return;
        }
        self.x0 = self.x0.min(o.x0);
        self.y0 = self.y0.min(o.y0);
        self.x1 = self.x1.max(o.x1);
        self.y1 = self.y1.max(o.y1);
    }
}

struct Layer {
    tex: u32,
    format: u32,
    size: usize,
    mips: Vec<Vec<u32>>, // 0x00RRGGBB, level by level
    orig: Vec<u32>,
}

impl Layer {
    fn read(tex: u32) -> Result<Layer, String> {
        let count: GetCount = unsafe { transmute(method(tex, 13)) };
        let get: GetDesc = unsafe { transmute(method(tex, 17)) };
        let lock: Lock = unsafe { transmute(method(tex, 19)) };
        let unlock: Unlock = unsafe { transmute(method(tex, 20)) };
        let (levels, mut d) = (count(tex), LevelDesc::default());
        get(tex, 0, &mut d);
        if d.format != FMT_X8R8G8B8 && d.format != FMT_R5G6B5 {
            return Err(format!("texture format {}", d.format));
        }
        let (format, size) = (d.format, d.width as usize);
        let mut mips = Vec::new();
        for l in 0..levels {
            let w = (size >> l).max(1);
            let mut px = vec![0u32; w * w];
            let mut lk = Locked { pitch: 0, bits: core::ptr::null_mut() };
            if lock(tex, l, &mut lk, core::ptr::null(), LOCK_READONLY) != 0 {
                return Err("the texture would not lock".into());
            }
            for y in 0..w {
                let row = unsafe { lk.bits.offset(y as isize * lk.pitch as isize) };
                for x in 0..w {
                    px[y * w + x] = unsafe {
                        if format == FMT_R5G6B5 {
                            from_565((row as *const u16).add(x).read_unaligned())
                        } else {
                            (row as *const u32).add(x).read_unaligned() & 0xFF_FFFF
                        }
                    };
                }
            }
            unlock(tex, l);
            mips.push(px);
        }
        let orig = mips[0].clone();
        Ok(Layer { tex, format, size, mips, orig })
    }

    fn upload(&self, level: usize, a: Area) {
        let w = (self.size >> level).max(1);
        let r = Rect { left: a.x0 as i32, top: a.y0 as i32, right: a.x1 as i32, bottom: a.y1 as i32 };
        let lock: Lock = unsafe { transmute(method(self.tex, 19)) };
        let unlock: Unlock = unsafe { transmute(method(self.tex, 20)) };
        let mut lk = Locked { pitch: 0, bits: core::ptr::null_mut() };
        if lock(self.tex, level as u32, &mut lk, &r, 0) != 0 {
            return;
        }
        for y in a.y0..a.y1 {
            let row = unsafe { lk.bits.offset((y - a.y0) as isize * lk.pitch as isize) };
            for x in a.x0..a.x1 {
                let p = self.mips[level][y * w + x];
                unsafe {
                    if self.format == FMT_R5G6B5 {
                        (row as *mut u16).add(x - a.x0).write_unaligned(to_565(p));
                    } else {
                        (row as *mut u32).add(x - a.x0).write_unaligned(0xFF00_0000 | p);
                    }
                }
            }
        }
        unlock(self.tex, level as u32);
    }

    /// level 0 changed inside `a`: send it, and carry it down the mip chain
    fn refresh(&mut self, mut a: Area) {
        self.upload(0, a);
        for l in 1..self.mips.len() {
            let (w0, w) = ((self.size >> (l - 1)).max(1), (self.size >> l).max(1));
            a = Area { x0: a.x0 / 2, y0: a.y0 / 2, x1: a.x1.div_ceil(2).min(w), y1: a.y1.div_ceil(2).min(w) };
            for y in a.y0..a.y1 {
                for x in a.x0..a.x1 {
                    let at = |px: usize, py: usize| self.mips[l - 1][py.min(w0 - 1) * w0 + px.min(w0 - 1)];
                    let v = average([at(x * 2, y * 2), at(x * 2 + 1, y * 2), at(x * 2, y * 2 + 1), at(x * 2 + 1, y * 2 + 1)]);
                    self.mips[l][y * w + x] = v;
                }
            }
            self.upload(l, a);
        }
    }

    /// a plain 24-bit BMP, bottom row first
    fn bmp(&self) -> Vec<u8> {
        let (w, row) = (self.size, self.size * 3);
        let body = row * w;
        let mut b = Vec::with_capacity(54 + body);
        b.extend_from_slice(b"BM");
        b.extend_from_slice(&((54 + body) as u32).to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&54u32.to_le_bytes());
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&(w as i32).to_le_bytes());
        b.extend_from_slice(&(w as i32).to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&(body as u32).to_le_bytes());
        b.extend_from_slice(&[0; 16]);
        for y in (0..w).rev() {
            for x in 0..w {
                let p = self.mips[0][y * w + x];
                b.extend_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8]);
            }
        }
        b
    }
}

struct Stroke {
    before: Vec<u32>,
    area: Area,
    cells: std::collections::BTreeMap<u32, u8>,
}

pub struct GroundOp {
    road: bool,
    area: Area,
    before: Vec<u32>,
    after: Vec<u32>,
    cells: Vec<(u32, u8, u8)>,
}

/// what tool 5's brush paints (V cycles; player 2026-11-27 list item 4: look brush + opacity brush + preset tints)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GMode {
    /// the ground picture and its grip surfaces
    Ground,
    /// dirt <-> asphalt: shipped roads through the road mask picture, placed roads vertex by vertex
    Look,
    /// how solid the road is (every road)
    Opacity,
    /// a colour the road texture is multiplied by (every road)
    Tint,
}

impl GMode {
    pub fn next(self) -> GMode {
        match self {
            GMode::Ground => GMode::Look,
            GMode::Look => GMode::Opacity,
            GMode::Opacity => GMode::Tint,
            GMode::Tint => GMode::Ground,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GMode::Ground => "Ground",
            GMode::Look => "Road look",
            GMode::Opacity => "Road opacity",
            GMode::Tint => "Road tint",
        }
    }
}

pub struct GroundTool {
    ready: bool,
    failed: bool,
    ground: Option<Layer>,
    roads: Option<Layer>,
    pub grid: Vec<u8>,
    pub table: *mut f32,
    tiles: Vec<Option<Vec<u32>>>,
    pub(super) cur: usize,
    pub(super) mode: GMode,
    /// the road brush's targets: asphalt % (look), opacity %, the tint preset (roadmesh::TINTS) and how strong (%)
    pub(super) look: f32,
    pub(super) opacity: f32,
    pub(super) tint: usize,
    pub(super) tint_amount: f32,
    pub(super) brush: f32,
    stroke: Option<Stroke>,
    pub ground_dirty: bool,
    pub road_dirty: bool,
    pub grid_dirty: bool,
    backed_up: bool,
}

impl GroundTool {
    pub fn new(table: *mut f32) -> GroundTool {
        GroundTool {
            ready: false,
            failed: false,
            ground: None,
            roads: None,
            grid: vec![0; GRID * GRID],
            table,
            tiles: vec![None; SURFACES.len()],
            cur: 4,
            mode: GMode::Ground,
            look: 0.0,
            opacity: 60.0,
            tint: 1,
            tint_amount: 60.0,
            brush: 12.0,
            stroke: None,
            ground_dirty: false,
            road_dirty: false,
            grid_dirty: false,
            backed_up: false,
        }
    }

    pub(super) fn grip(&self, i: usize) -> f32 {
        unsafe { self.table.add(i).read_unaligned() }
    }

    pub(super) fn set_grip(&mut self, i: usize, v: f32) {
        unsafe { self.table.add(i).write_unaligned(v) }
    }

    /// at startup: the surfaces saved last time, so the cars feel them straight away
    pub fn boot(&mut self) {
        for (i, s) in SURFACES.iter().enumerate() {
            self.set_grip(i, s.2);
        }
        let Ok(b) = fs::read(game_dir().join(SURFACE_FILE)) else { return };
        if b.len() == 8 + TYPES_MAX * 4 + GRID * GRID && &b[..4] == MAGIC {
            for i in 0..TYPES_MAX {
                let o = 8 + i * 4;
                self.set_grip(i, f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]));
            }
            self.grid.copy_from_slice(&b[8 + TYPES_MAX * 4..]);
        }
    }

    fn surface_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(8 + TYPES_MAX * 4 + GRID * GRID);
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&1u32.to_le_bytes());
        for i in 0..TYPES_MAX {
            b.extend_from_slice(&self.grip(i).to_le_bytes());
        }
        b.extend_from_slice(&self.grid);
        b
    }

    fn layer(&mut self) -> Option<&mut Layer> {
        self.layer_of(self.mode == GMode::Look)
    }

    /// the road mask (road) or the ground picture
    fn layer_of(&mut self, road: bool) -> Option<&mut Layer> {
        if road {
            self.roads.as_mut()
        } else {
            self.ground.as_mut()
        }
    }

    /// the road brush for this mode (None: the ground mode)
    pub(super) fn road_brush(&self) -> Option<crate::roadmesh::RoadBrush> {
        use crate::roadmesh::{RoadBrush, TINTS};
        match self.mode {
            GMode::Ground => None,
            GMode::Look => Some(RoadBrush::Look(self.look * 2.55)),
            GMode::Opacity => Some(RoadBrush::Opacity((self.opacity * 2.55).round().clamp(1.0, 255.0) as u32)),
            GMode::Tint => {
                let c = TINTS[self.tint.min(TINTS.len() - 1)].1;
                let k = self.tint_amount / 100.0;
                Some(RoadBrush::Tint(c.map(|v| (255.0 + (v as f32 - 255.0) * k).round() as u8)))
            }
        }
    }

    pub fn unsaved(&self) -> bool {
        self.ground_dirty || self.road_dirty || self.grid_dirty
    }
}

impl Ed {
    fn ground_ready(&mut self) -> bool {
        if self.g.ready {
            return true;
        }
        if self.g.failed {
            return false;
        }
        let g = texture(SLOT_GROUND, "LandscapeTex").ok_or("no ground texture".to_string()).and_then(Layer::read);
        let r = texture(SLOT_ROADMIX, "RoadsAlpha").ok_or("no road mask".to_string()).and_then(Layer::read);
        match (g, r) {
            (Ok(mut g), Ok(mut r)) => {
                let dir = game_dir().join("Edits");
                for (l, n) in [(&mut g, "ground-original.bin"), (&mut r, "roadmask-original.bin")] {
                    if let Ok(b) = fs::read(dir.join(n)) {
                        if b.len() == l.orig.len() * 4 {
                            l.orig = b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                        }
                    }
                }
                self.g.ground = Some(g);
                self.g.roads = Some(r);
                self.g.ready = true;
                true
            }
            (Err(s), _) | (_, Err(s)) => {
                self.g.failed = true;
                self.say(format!("Ground unavailable: {s}"), RED);
                false
            }
        }
    }

    /// placed asphalt looks at this corner of the road mask: out at sea, black as shipped, so it is made white once
    pub fn reserve_asphalt(&mut self) -> bool {
        if !self.ground_ready() {
            return false;
        }
        let Some(l) = self.g.roads.as_mut() else { return false };
        let n = l.size;
        let (x1, y1) = (n, MASK_SPOT);
        let x0 = n - MASK_SPOT;
        if (0..y1).all(|y| (x0..x1).all(|x| l.mips[0][y * n + x] == 0xFF_FFFF)) {
            return true;
        }
        for y in 0..y1 {
            for x in x0..x1 {
                l.mips[0][y * n + x] = 0xFF_FFFF;
            }
        }
        l.refresh(Area { x0, y0: 0, x1, y1 });
        self.g.road_dirty = true;
        true
    }

    /// a road matching its neighbours looks at this strip of the mask, black to white. Shipped roads never come near it.
    pub fn reserve_ramp(&mut self) -> bool {
        if !self.ground_ready() {
            return false;
        }
        let Some(l) = self.g.roads.as_mut() else { return false };
        let (x0, y0, w, h) = crate::roadmesh::RAMP;
        let n = l.size;
        let grey = |x: usize| ((x - x0) * 255 / (w - 1)) as u32 * 0x01_0101;
        if (y0..y0 + h).all(|y| (x0..x0 + w).all(|x| l.mips[0][y * n + x] == grey(x))) {
            return true;
        }
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                l.mips[0][y * n + x] = grey(x);
            }
        }
        l.refresh(Area { x0, y0, x1: x0 + w, y1: y0 + h });
        self.g.road_dirty = true;
        true
    }

    /// the mask under a point of the map: how much of a shipped road there is asphalt
    pub fn mask_at(&mut self, x: f32, z: f32) -> Option<u8> {
        self.mask_uv((x + WORLD) / SPAN, (WORLD - z) / SPAN)
    }

    /// the mask at a road vertex's second texture coordinates
    pub fn mask_uv(&mut self, u: f32, v: f32) -> Option<u8> {
        if !self.ground_ready() {
            return None;
        }
        let l = self.g.roads.as_ref()?;
        let n = l.size;
        let (px, py) = (((u * n as f32) as usize).min(n - 1), ((v * n as f32) as usize).min(n - 1));
        Some((l.mips[0][py * n + px] >> 8 & 0xFF) as u8)
    }

    pub fn ground_step(&mut self) {
        let (Some(p), true) = (self.hit, self.g.stroke.is_some()) else { return };
        // the road brush: the road meshes under it (placed roads' look, every road's opacity / tint)
        if let Some(b) = self.g.road_brush() {
            let r = self.g.brush;
            self.road_brush_step(p.x, p.y, p.z, r, b);
            if self.g.mode != GMode::Look {
                return; // opacity and tint live in the meshes only
            }
        }
        let road = self.g.mode == GMode::Look;
        let (cur, grey) = (self.g.cur, (self.g.look * 2.55).round().clamp(0.0, 255.0) as u32 * 0x01_0101);
        let color = if cur < SURFACES.len() { SURFACES[cur].1 } else { [128; 3] };
        let base = (color[0] as u32) << 16 | (color[1] as u32) << 8 | color[2] as u32;
        let tile = self.g.tiles[cur].clone();
        let brush = self.g.brush;
        let Some(l) = self.g.layer() else { return };
        let n = l.size;
        let px_m = n as f32 / SPAN;
        let (cx, cy) = ((p.x + WORLD) * px_m, (WORLD - p.z) * px_m);
        let r = brush * px_m;
        let a = Area {
            x0: (cx - r).floor().max(0.0) as usize,
            y0: (cy - r).floor().max(0.0) as usize,
            x1: ((cx + r).ceil() as usize + 1).min(n),
            y1: ((cy + r).ceil() as usize + 1).min(n),
        };
        // the mask's reserved spots (the dirt and asphalt corners, the ramp strip): every placed road looks into them, so the brush
        // never paints there (a look stroke at the map's north edge would change every placed road at once)
        let reserved = |x: usize, y: usize| {
            let (rx, ry, rw, rh) = crate::roadmesh::RAMP;
            (x < MASK_SPOT && y >= n - MASK_SPOT) || (x >= n - MASK_SPOT && y < MASK_SPOT) || (x >= rx && x < rx + rw && y >= ry && y < ry + rh)
        };
        for y in a.y0..a.y1 {
            for x in a.x0..a.x1 {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / r;
                if d >= 1.0 || (road && reserved(x, y)) {
                    continue;
                }
                let t = ((1.0 - d) * 2.5).min(1.0);
                let i = y * n + x;
                let want = if road {
                    grey
                } else if cur == 0 {
                    l.orig[i]
                } else if let Some(tl) = &tile {
                    tl[(y % TILE) * TILE + x % TILE]
                } else {
                    mix(base, if noise(x, y) > 0.5 { 0xFF_FFFF } else { 0 }, (noise(y, x) - 0.5).abs() * 2.0 * NOISE)
                };
                l.mips[0][i] = mix(l.mips[0][i], want, t);
            }
        }
        if a.x1 <= a.x0 || a.y1 <= a.y0 {
            return;
        }
        l.refresh(a);
        let mut cells = Vec::new();
        if !road {
            let (c0, c1) = (((p.x - brush + WORLD) / CELL_M).floor() as i32, ((p.x + brush + WORLD) / CELL_M).ceil() as i32);
            let (r0, r1) = (((WORLD - p.z - brush) / CELL_M).floor() as i32, ((WORLD - p.z + brush) / CELL_M).ceil() as i32);
            for row in r0.max(0)..r1.min(GRID as i32) {
                for col in c0.max(0)..c1.min(GRID as i32) {
                    let (x, z) = (-WORLD + (col as f32 + 0.5) * CELL_M, WORLD - (row as f32 + 0.5) * CELL_M);
                    if (x - p.x).hypot(z - p.z) < brush {
                        cells.push((row as u32 * GRID as u32 + col as u32, cur as u8));
                    }
                }
            }
        }
        let s = self.g.stroke.as_mut().unwrap();
        s.area.add(a);
        let grid = &mut self.g.grid;
        for (c, v) in cells {
            s.cells.entry(c).or_insert(grid[c as usize]);
            grid[c as usize] = v;
        }
    }

    pub fn ground_press(&mut self) {
        if !self.ground_ready() {
            return;
        }
        let Some(l) = self.g.layer() else { return };
        let before = l.mips[0].clone();
        self.g.stroke = Some(Stroke { before, area: Area::default(), cells: Default::default() });
        self.ground_step();
    }

    pub fn ground_release(&mut self) {
        let Some(s) = self.g.stroke.take() else { return };
        // the road meshes the road brush changed: one undo step with the mask, if it painted that too
        let meshes = if self.g.mode != GMode::Ground { self.take_stroke() } else { None };
        let a = s.area;
        if a.x1 == a.x0 {
            if let Some(op) = meshes {
                self.undo.push(Step::Road(op));
                self.redo.clear();
                self.say(format!("Painted: {}", self.g.mode.name()), GREEN);
            }
            return;
        }
        let road = self.g.mode == GMode::Look;
        let Some(l) = self.g.layer() else { return };
        let n = l.size;
        let cut = |src: &[u32]| {
            let mut v = Vec::with_capacity((a.x1 - a.x0) * (a.y1 - a.y0));
            for y in a.y0..a.y1 {
                v.extend_from_slice(&src[y * n + a.x0..y * n + a.x1]);
            }
            v
        };
        let (before, after) = (cut(&s.before), cut(&l.mips[0]));
        let grid = &self.g.grid;
        let cells: Vec<(u32, u8, u8)> = s.cells.iter().map(|(&c, &old)| (c, old, grid[c as usize])).collect();
        if road {
            self.g.road_dirty = true;
        } else {
            self.g.ground_dirty = true;
            self.g.grid_dirty = true;
        }
        let ground = Step::Ground(GroundOp { road, area: a, before, after, cells });
        self.undo.push(match meshes {
            Some(op) => Step::Group(vec![ground, Step::Road(op)]),
            None => ground,
        });
        self.redo.clear();
        self.say(format!("Painted: {}", self.g.mode.name()), GREEN);
    }

    pub fn replay_ground(&mut self, op: &GroundOp, undo: bool) {
        let a = op.area;
        let src = if undo { &op.before } else { &op.after };
        if let Some(l) = self.g.layer_of(op.road) {
            let (n, w) = (l.size, a.x1 - a.x0);
            for (r, y) in (a.y0..a.y1).enumerate() {
                l.mips[0][y * n + a.x0..y * n + a.x1].copy_from_slice(&src[r * w..(r + 1) * w]);
            }
            l.refresh(a);
        }
        for &(c, old, new) in &op.cells {
            self.g.grid[c as usize] = if undo { old } else { new };
        }
        if op.road {
            self.g.road_dirty = true;
        } else {
            self.g.ground_dirty = true;
            self.g.grid_dirty = true;
        }
    }

    /// keys of tool 5. False: not one of ours.
    pub fn ground_key(&mut self, vk: u32, repeat: bool) -> bool {
        if !self.ground_ready() {
            return false;
        }
        let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
        match vk {
            VK_OEM_4 | VK_OEM_6 => {
                let k = if shift { 8.0 } else { 2.0 };
                self.g.brush = (self.g.brush + if vk == VK_OEM_6 { k } else { -k }).clamp(BRUSH_MIN, BRUSH_MAX);
            }
            0x5A | 0x58 if !repeat => {
                let up = vk == 0x58;
                match self.g.mode {
                    GMode::Ground => {
                        let n = SURFACES.len();
                        self.g.cur = (self.g.cur + if up { 1 } else { n - 1 }) % n;
                    }
                    GMode::Look => self.g.look = if up { 100.0 } else { 0.0 },
                    GMode::Opacity => self.g.opacity = if up { 100.0 } else { 30.0 },
                    GMode::Tint => {
                        let n = crate::roadmesh::TINTS.len();
                        self.g.tint = (self.g.tint + if up { 1 } else { n - 1 }) % n;
                    }
                }
                let s = self.road_brush_words();
                self.say(s, YELLOW);
            }
            0x56 if !repeat => {
                self.g.mode = self.g.mode.next();
                let s = self.road_brush_words();
                self.say(s, YELLOW);
            }
            0x4B | 0x4C if self.g.mode != GMode::Ground => {
                let d = if vk == 0x4C { 5.0 } else { -5.0 };
                match self.g.mode {
                    GMode::Look => self.g.look = (self.g.look + d).clamp(0.0, 100.0),
                    GMode::Opacity => self.g.opacity = (self.g.opacity + d).clamp(1.0, 100.0),
                    _ => self.g.tint_amount = (self.g.tint_amount + d).clamp(0.0, 100.0),
                }
                let s = self.road_brush_words();
                self.say(s, YELLOW);
            }
            0x4B | 0x4C => {
                let i = self.g.cur;
                if i == 0 {
                    self.say("Original keeps the game's own grip".into(), GREY);
                    return true;
                }
                let v = (self.g.grip(i) + if vk == 0x4C { GRIP_STEP } else { -GRIP_STEP }).clamp(GRIP_MIN, GRIP_MAX);
                self.g.set_grip(i, v);
                self.g.grid_dirty = true;
            }
            0x50 if !repeat => {
                if self.g.cur == 0 || self.g.mode != GMode::Ground {
                    return true;
                }
                let Some(p) = self.hit else { return true };
                let Some(l) = self.g.ground.as_ref() else { return true };
                let n = l.size;
                let px_m = n as f32 / SPAN;
                let (cx, cy) = (((p.x + WORLD) * px_m) as usize, ((WORLD - p.z) * px_m) as usize);
                let mut t = vec![0u32; TILE * TILE];
                for y in 0..TILE {
                    for x in 0..TILE {
                        let (px, py) = ((cx + x).saturating_sub(TILE / 2).min(n - 1), (cy + y).saturating_sub(TILE / 2).min(n - 1));
                        t[(py % TILE) * TILE + px % TILE] = l.mips[0][py * n + px];
                    }
                }
                let i = self.g.cur;
                self.g.tiles[i] = Some(t);
                self.say(format!("{} now looks like the ground here", SURFACES[i].0), GREEN);
            }
            _ => return false,
        }
        true
    }

    fn replace_texture(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let dir = game_dir().join("Data");
        let hdr = fs::read(dir.join("Textures.hdr")).map_err(|e| format!("Textures.hdr: {e}"))?;
        let mut index = pak::index(&hdr);
        let rec = index.iter_mut().find(|r| r.name == name.as_bytes()).ok_or(format!("{name} is not in the archive"))?;
        let mut f = OpenOptions::new().read(true).write(true).open(dir.join("Textures.pak")).map_err(|e| format!("Textures.pak: {e}"))?;
        if rec.size as usize == data.len() {
            f.seek(SeekFrom::Start(rec.off as u64)).map_err(|e| e.to_string())?; // our own picture from an earlier save
        } else {
            rec.off = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())? as u32;
            rec.size = data.len() as u32;
        }
        f.write_all(data).map_err(|e| e.to_string())?;
        f.flush().map_err(|e| e.to_string())?;
        drop(f);
        let tmp = dir.join("Textures.hdr.new");
        fs::write(&tmp, pak::build(&index)).map_err(|e| format!("index: {e}"))?;
        fs::rename(&tmp, dir.join("Textures.hdr")).map_err(|e| format!("index: {e}"))
    }

    pub fn write_ground(&mut self) -> Result<usize, String> {
        let edits = game_dir().join("Edits");
        fs::create_dir_all(&edits).map_err(|e| format!("Edits folder: {e}"))?;
        if !self.g.backed_up {
            let keep = |p: std::path::PathBuf, l: &Option<Layer>| -> Result<(), String> {
                if let (false, Some(l)) = (p.exists(), l) {
                    let b: Vec<u8> = l.orig.iter().flat_map(|v| v.to_le_bytes()).collect();
                    fs::write(p, b).map_err(|e| format!("backup: {e}"))?;
                }
                Ok(())
            };
            keep(edits.join("ground-original.bin"), &self.g.ground)?;
            keep(edits.join("roadmask-original.bin"), &self.g.roads)?;
            self.g.backed_up = true;
        }
        let mut n = 0;
        if self.g.ground_dirty {
            let b = self.g.ground.as_ref().map(Layer::bmp).unwrap_or_default();
            self.replace_texture(FILE_GROUND, &b)?;
            self.g.ground_dirty = false;
            n += 1;
        }
        if self.g.road_dirty {
            let b = self.g.roads.as_ref().map(Layer::bmp).unwrap_or_default();
            self.replace_texture(FILE_ROADMIX, &b)?;
            self.g.road_dirty = false;
            n += 1;
        }
        if self.g.grid_dirty {
            fs::write(game_dir().join(SURFACE_FILE), self.g.surface_bytes()).map_err(|e| format!("surfaces: {e}"))?;
            self.g.grid_dirty = false;
            n += 1;
        }
        Ok(n)
    }

    pub fn ground_draw3d(&self) {
        if let Some(p) = self.hit {
            let col = match self.g.mode {
                GMode::Ground => GREEN,
                GMode::Look => ORANGE,
                GMode::Opacity => BLUE,
                GMode::Tint => YELLOW,
            };
            ring((p.x, p.z), self.g.brush, col);
            if self.g.mode != GMode::Ground {
                ring((p.x, p.z), self.g.brush * 0.5, GREY); // full strength inside, softening to the rim
            }
        }
    }

    /// what the road brush paints now, in words
    fn road_brush_words(&self) -> String {
        let g = &self.g;
        match g.mode {
            GMode::Ground => format!("Ground: {}", SURFACES[g.cur].0),
            GMode::Look => format!("Road look: paints {:.0} % asphalt ({}) - your roads and shipped ones", g.look, if g.look < 1.0 { "dirt" } else if g.look > 99.0 { "asphalt" } else { "a mix" }),
            GMode::Opacity => format!("Road opacity: paints {:.0} % solid (lower = more worn, the ground shows)", g.opacity),
            GMode::Tint => format!("Road tint: {} at {:.0} %", crate::roadmesh::TINTS[g.tint].0, g.tint_amount),
        }
    }

    pub fn ground_panel(&self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {
        let i = self.g.cur;
        y = para(hud, x, y, &format!("Brush: {}    V change    [ ] size {:.0} m", self.g.mode.name(), self.g.brush), YELLOW, line);
        if self.g.mode == GMode::Ground {
            let look = if self.g.tiles[i].is_some() { "  own look" } else { "" };
            y = para(hud, x, y, &format!("Surface: {}   grip {:.2}{look}", SURFACES[i].0, self.g.grip(i)), YELLOW, line);
            y = para(hud, x, y, "Hold left: paint    Z X surface    K L grip of this surface", WHITE, line);
            return para(hud, x, y, "P: this surface looks like the ground here", WHITE, line);
        }
        y = para(hud, x, y, &self.road_brush_words(), YELLOW, line);
        let keys = match self.g.mode {
            GMode::Look => "Hold left: paint    Z dirt  X asphalt    K L 5 % less / more",
            GMode::Opacity => "Hold left: paint    Z worn  X solid    K L 5 % less / more",
            _ => "Hold left: paint    Z X tint    K L 5 % less / more    Original takes a tint away",
        };
        y = para(hud, x, y, keys, WHITE, line);
        para(hud, x, y, "Amounts are targets: painting again over a spot does not overshoot. One undo per stroke", GREY, line)
    }
}
