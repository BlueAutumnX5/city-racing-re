//! The AI route grid: GlobalRoute.dat, 600 x 600 records of 48 bytes, and the same layout in the game's memory at
//! 0x0148a580. No game addresses here, so all of it can be tested against the real file.
//!
//! Record: +0x00 kind (0 nothing, 1 drivable ground, 2 road surface, 3 road centre = traffic, 4 pavement = pedestrians)
//!         +0x04 x, +0x08 y, +0x0c z (a line cell's exact point, usually not the cell centre)
//!         +0x10 up to four pointers to same-kind neighbours, +0x20 how many
//!         +0x21 the WayPointsMap.dat value, +0x22 the road's surface and so its lanes (see surface_at), +0x24 column, +0x26 row
//!
//! TRAFFIC LINKS ARE THE MAP'S OWN DATA (2026-11-08, racemod `keeplinks` in the game and in the editor's exe): the game
//! keeps the saved kind-3 links at load instead of linking every touching cell, so a link can join boxes far apart and
//! two touching boxes can stay apart. The editor never adds a traffic link by itself: a drawn line links each box to
//! the next one in the order it was drawn, tool 9 links the boxes the player picks, at most four per box.
//! Pavement (kind 4) is still rebuilt by the game at load (0x0042bf13) from touching cells with NO bounds checks: a 5th
//! neighbour overwrites the record's own degree byte and a border cell reads outside the array, so a pavement line stays
//! one cell wide, off the border, with at most four neighbours per cell. This file refuses anything else.
//! Then it prunes (0x0042c00d): two pavement cells with three links each lose the link between them, the little triangles
//! a pavement makes around a corner. relink_all does exactly the same, so a live edit behaves like a fresh load.

use std::collections::{BTreeSet, VecDeque};

pub const N: usize = 600;
pub const REC: usize = 48;
pub const CELLS: usize = N * N;
pub const BYTES: usize = CELLS * REC;
pub const KIND_GROUND: u8 = 1;
pub const KIND_SURFACE: u8 = 2;
pub const KIND_ROAD: u8 = 3;
pub const KIND_WALK: u8 = 4;
pub const MAX_LINKS: usize = 4;
/// the address the shipped file's pointers were made with (a different build's map object)
pub const DISK_LINK_BASE: u32 = 0x0196_7a20;
/// +0x22 of a normal 20 m asphalt road, and the only value kind 4 ever has
pub const LANE_ROAD: u8 = 97;
pub const LANE_WALK: u8 = 80;
/// the median on shipped dirt, whose road mask is black
pub const LANE_DIRT_MIN: u8 = 17;
/// the last value with dust right across the road: at the centre line surface_at stays under 0.5
pub const LANE_DIRT_MAX: u8 = 47;
/// from here both wheels of a car in its lane throw no dust and scrape sparks
pub const LANE_CITY_MIN: u8 = 80;
const LANE_MIN_M: f32 = 1.4;
const LANE_MAX_M: f32 = 3.0;
pub const WAY_ROAD: u8 = 250;
pub const WAY_WALK: u8 = 255;
/// Two line cells more than this apart in height are on different LEVELS (a bridge deck over a street). The grid is one flat
/// layer of 4 m cells, so a level is kept apart by never sharing or touching a cell with the other one: the game's stock
/// pathfinder (A* 0x42d260) steps between any two touching red boxes, and the game links pavement by touching at load.
/// The factory map's largest height step between touching boxes is 8.10 m (inv_bridge b11), so 10 m leaves every shipped
/// connection alone. Shared with the game patch `linkpath` (racemod), which uses the same 10 m.
pub const LEVEL_M: f32 = 10.0;
/// the factory map (read only): the backup of the original install, see worldlayer.py STOCK_DATA
pub const FACTORY_DATA: &str = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";
const GLOBAL_ROUTE: &str = "Data/Landscape/GlobalRoute.dat";

/// An AI line cell on land sits this far over the ground under its point, as on the factory map (17,111 shipped cells: median
/// +0.09 m). The game spawns a traffic car at the cell's y + its wheel offset + 0.25 (0x00442c90) without asking the ground, so a
/// cell under the ground gives a car born inside the hill, which Bullet then throws (the player's island pile, 2026-11-14).
pub const GROUND_LIFT: f32 = 0.1;
/// A new cell copies a neighbour's height only when that neighbour stands more than this over the cell's own height (a deck
/// end or a ramp the line runs onto). Never a LOWER neighbour's: on a slope a box up to 8 m away is metres under this cell's
/// ground (the 15 buried cells of 2026-11-14, worst 2.96 m under).
pub const RAMP_M: f32 = 1.0;

/// are two heights on different levels?
pub fn other_level(a: f32, b: f32) -> bool {
    (a - b).abs() > LEVEL_M
}

/// do two cells touch (or are they the same)? The stock A* steps only between touching cells
pub fn touching(a: usize, b: usize) -> bool {
    let ((ca, ra), (cb, rb)) = (col_row(a), col_row(b));
    (ca - cb).abs() <= 1 && (ra - rb).abs() <= 1
}

/// GlobalRoute.dat out of a Data folder's World.hdr / World.pak, read only
pub fn factory_routes(data_dir: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let hdr = std::fs::read(data_dir.join("World.hdr")).map_err(|e| format!("factory World.hdr: {e}"))?;
    let (size, off) = crate::pak::find(&hdr, GLOBAL_ROUTE).ok_or("no GlobalRoute.dat in the factory archive")?;
    if size as usize != BYTES {
        return Err("the factory GlobalRoute.dat has an unexpected size".into());
    }
    let mut f = std::fs::File::open(data_dir.join("World.pak")).map_err(|e| format!("factory World.pak: {e}"))?;
    let mut b = vec![0u8; BYTES];
    f.seek(SeekFrom::Start(off as u64)).map_err(|e| e.to_string())?;
    f.read_exact(&mut b).map_err(|e| e.to_string())?;
    Ok(b)
}

/// metres between a road's centre line and a lane, from the game's 0x0042cb10: (6 + 0.09 v) * 0.2
pub fn lane_metres(v: u8) -> f32 {
    (6.0 + 0.09 * v as f32) * 0.2
}

/// What the ground under a car counts as, the game's 0x0042c890: v is the nearest road centre's +0x22, d metres away.
/// 0 = away from any road: half grip, no dust, no sparks. Under 0.5 = dirt: wheels throw dust (0x00439394).
/// 0.5 and up = paved: no dust, and a scraping body throws sparks (0x0043a745). +0x22 is RoadsAlpha's mask / 2.55 on all
/// 9,179 shipped line cells, so it is the road's material first; the lanes follow from it. 0.2 and up is full grip.
pub fn surface_at(v: u8, d: f32) -> f32 {
    let reach = (6.0 + 0.09 * v as f32) * 0.75;
    if d > reach {
        return 0.0;
    }
    (0.95 - (d / reach).min(0.95)) * v as f32 * 0.01 + 0.05
}

/// the lanes in the middle of each half of a road
pub fn lane_for(width: f32) -> u8 {
    (((width * 0.25).clamp(LANE_MIN_M, LANE_MAX_M) * 5.0 - 6.0) / 0.09).clamp(0.0, 100.0) as u8
}

/// +0x22 for a road with this mask value (0 dirt, 255 asphalt) and width, keeping it what it looks like to the game
pub fn lane_value(mask: u8, width: f32) -> u8 {
    let v = (mask as u32 * 100 / 255) as u8;
    if v <= LANE_DIRT_MAX {
        // wide enough to reach the road's edges, or a car there is off road
        v.max(((width / 1.5 - 6.0) / 0.09).clamp(LANE_DIRT_MIN as f32, LANE_DIRT_MAX as f32) as u8)
    } else if v >= LANE_CITY_MIN {
        lane_for(width).clamp(LANE_CITY_MIN, v)
    } else {
        v
    }
}

/// do two values mean the same material? Then a line already right is left alone. Shipped values sit a little off their
/// road's mask: this margin leaves 99.7 % of the 9,179 shipped cells as they are, a tighter test by class would change 4.8 %
pub fn same_surface(a: u8, b: u8) -> bool {
    a.abs_diff(b) < 25
}

pub fn surface_word(v: u8) -> &'static str {
    match v {
        0..=LANE_DIRT_MAX => "dirt",
        LANE_CITY_MIN..=u8::MAX => "city",
        _ => "mixed",
    }
}

pub fn index(col: i32, row: i32) -> Option<usize> {
    if (0..N as i32).contains(&col) && (0..N as i32).contains(&row) {
        Some(row as usize * N + col as usize)
    } else {
        None
    }
}

pub fn col_row(i: usize) -> (i32, i32) {
    ((i % N) as i32, (i / N) as i32)
}

/// same result as the game's own conversion (0x0042c7c0: truncate, then negate z)
pub fn cell_of(x: f32, z: f32) -> (i32, i32) {
    (((x + 1200.0) * 0.25).floor() as i32, ((1200.0 - z) * 0.25).floor() as i32)
}

pub fn cell_centre(col: i32, row: i32) -> (f32, f32) {
    (-1198.0 + 4.0 * col as f32, 1198.0 - 4.0 * row as f32)
}

fn on_border(col: i32, row: i32) -> bool {
    col < 1 || row < 1 || col > N as i32 - 2 || row > N as i32 - 2
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub col: i32,
    pub row: i32,
    pub x: f32,
    pub z: f32,
}

#[derive(Clone)]
pub struct Change {
    pub cell: u32,
    pub old: [u8; REC],
    pub new: [u8; REC],
}

#[derive(Clone, Default)]
pub struct Edit {
    pub changes: Vec<Change>,
}

/// collects every record an edit touches, before it is touched: the Edit then holds each record's state before and
/// after (traffic links live in the records of BOTH boxes, so a link changes a neighbour too)
#[derive(Default)]
pub struct Recorder {
    old: std::collections::BTreeMap<usize, [u8; REC]>,
    order: Vec<usize>,
}

impl Recorder {
    pub fn touch(&mut self, g: &Grid, i: usize) {
        if let std::collections::btree_map::Entry::Vacant(v) = self.old.entry(i) {
            v.insert(g.read(i));
            self.order.push(i);
        }
    }

    pub fn finish(self, g: &Grid) -> Edit {
        let changes = self.order.iter().map(|&i| Change { cell: i as u32, old: self.old[&i], new: g.read(i) })
            .filter(|c| c.old != c.new).collect();
        Edit { changes }
    }
}

/// what a line did, for the status text
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct LineResult {
    pub placed: u32,
    pub joined: u32,
    pub refused: u32,
    pub crossing: u32,
    /// cells of the new line with fewer than two links
    pub open: u32,
    /// wanted to reach the network and found no legal way
    pub unjoined: u32,
    /// cells left out because they hold or touch a line on another LEVEL (more than LEVEL_M up or down: a deck over a street),
    /// or hold pavement on another level. The line links over them
    pub crossed: u32,
    /// the smallest height between the line and a line on another level it passed (0 when none)
    pub clear_m: f32,
    /// the longest link the line made, metres in plan (a skipped stretch makes one long link)
    pub longest_link_m: f32,
    /// pieces of the new line that touch no other box of this level: the stock pathfinder (A* 0x42d260) cannot reach them, so no
    /// NEW traffic starts there (cars already driving follow the links; the game patch `linkpath` lets A* follow them too)
    pub islands: u32,
    /// how many boxes those pieces hold
    pub island_boxes: u32,
}

/// what Fill gaps did (tool 9)
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct FillResult {
    /// long links that got at least one box
    pub gaps: u32,
    /// boxes placed
    pub boxes: u32,
    /// cells left out: another level, pavement on another level, or the map edge. Their link stays long
    pub skipped: u32,
    /// boxes of other lines the fill passed beside without linking them
    pub bridged: u32,
    /// long links still there after the fill
    pub left: u32,
}

/// the whole traffic network, for the H stats
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteStats {
    pub boxes: u32,
    /// groups of touching boxes (the same level): what the stock game's A* can reach. More than one = islands without new traffic
    pub groups_touch: u32,
    /// the biggest of those groups
    pub largest_touch: u32,
    /// groups when the saved links join too (the game patch `linkpath`)
    pub groups_linked: u32,
    /// links between boxes that do not touch
    pub long_links: u32,
    pub longest_m: f32,
    /// touching boxes more than LEVEL_M apart in height: the stock A* would step between the two levels there
    pub clashes: u32,
    /// long links that pass over a line cell (a box or pavement) of another level, or beside a box of another level: a deck line
    /// skipping the street below
    pub crossings: u32,
    /// boxes with one link or none: cars reaching them turn back, races fail there
    pub open_ends: Vec<usize>,
}

/// how far a line end looks for a legal way into the network, in cells
const JOIN_REACH: usize = 7;

/// a view of the 17.28 MB array: the game's own memory, or a buffer in the tests
pub struct Grid {
    base: *mut u8,
    /// the address written into link pointers (the game's array address; only pointer VALUES use it)
    link_base: u32,
}

impl Grid {
    /// # Safety
    /// `base` must point at BYTES writable bytes for as long as the Grid is used.
    pub unsafe fn new(base: *mut u8, link_base: u32) -> Grid {
        Grid { base, link_base }
    }

    fn rec(&self, i: usize) -> *mut u8 {
        unsafe { self.base.add(i * REC) }
    }

    pub fn kind(&self, i: usize) -> u8 {
        unsafe { *self.rec(i) }
    }

    pub fn degree(&self, i: usize) -> u8 {
        unsafe { *self.rec(i).add(0x20) }
    }

    pub fn way(&self, i: usize) -> u8 {
        unsafe { *self.rec(i).add(0x21) }
    }

    pub fn lane(&self, i: usize) -> u8 {
        unsafe { *self.rec(i).add(0x22) }
    }

    pub fn point(&self, i: usize) -> (f32, f32, f32) {
        unsafe {
            let p = self.rec(i).add(4) as *const f32;
            (p.read_unaligned(), p.add(1).read_unaligned(), p.add(2).read_unaligned())
        }
    }

    pub fn read(&self, i: usize) -> [u8; REC] {
        let mut b = [0u8; REC];
        unsafe { core::ptr::copy_nonoverlapping(self.rec(i), b.as_mut_ptr(), REC) };
        b
    }

    fn write(&self, i: usize, b: &[u8; REC]) {
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), self.rec(i), REC) };
    }

    fn set_links(&self, i: usize, list: &[usize]) {
        unsafe {
            let r = self.rec(i);
            let p = r.add(0x10) as *mut u32;
            for s in 0..MAX_LINKS {
                let v = list.get(s).map_or(0, |&c| self.link_base.wrapping_add((c * REC) as u32));
                p.add(s).write_unaligned(v);
            }
            *r.add(0x20) = list.len().min(MAX_LINKS) as u8;
        }
    }

    /// same-kind neighbours in the game's order: the 3 x 3 block row by row, without the centre
    fn neighbours(&self, i: usize, kind: u8) -> ([usize; 8], usize) {
        let (c, r) = col_row(i);
        let mut out = [0usize; 8];
        let mut n = 0;
        for y in r - 1..=r + 1 {
            for x in c - 1..=c + 1 {
                if x == c && y == r {
                    continue;
                }
                if let Some(j) = index(x, y) {
                    if self.kind(j) == kind {
                        out[n] = j;
                        n += 1;
                    }
                }
            }
        }
        (out, n)
    }

    pub fn link_count(&self, i: usize) -> usize {
        if self.kind(i) == KIND_ROAD {
            return self.links_of(i).len();
        }
        self.neighbours(i, self.kind(i)).1
    }

    /// the cell's saved links (cells), in order
    pub fn links_of(&self, i: usize) -> Vec<usize> {
        let deg = (self.degree(i) as usize).min(MAX_LINKS);
        (0..deg).map(|s| self.cell_of_link(self.link(i, s))).filter(|&c| c < CELLS).collect()
    }

    pub fn has_link(&self, a: usize, b: usize) -> bool {
        self.links_of(a).contains(&b)
    }

    /// link two traffic boxes both ways (an explicit act: drawing, or the player in tool 9). False: one of them already
    /// has four links (the game's limit), nothing changed
    pub fn link_pair(&self, a: usize, b: usize, rec: &mut Recorder) -> bool {
        if a == b || a >= CELLS || b >= CELLS {
            return false;
        }
        if self.has_link(a, b) && self.has_link(b, a) {
            return true;
        }
        let (la, lb) = (self.links_of(a), self.links_of(b));
        let need_a = !la.contains(&b);
        let need_b = !lb.contains(&a);
        if (need_a && la.len() >= MAX_LINKS) || (need_b && lb.len() >= MAX_LINKS) {
            return false;
        }
        rec.touch(self, a);
        rec.touch(self, b);
        if need_a {
            let mut l = la;
            l.push(b);
            self.set_links(a, &l);
        }
        if need_b {
            let mut l = lb;
            l.push(a);
            self.set_links(b, &l);
        }
        true
    }

    /// take the link between two boxes away, both ways
    pub fn unlink_pair(&self, a: usize, b: usize, rec: &mut Recorder) {
        for (x, y) in [(a, b), (b, a)] {
            if self.has_link(x, y) {
                rec.touch(self, x);
                self.unlink(x, y);
            }
        }
    }

    /// a box leaves: every link to it goes, then its own
    fn drop_all_links(&self, i: usize, rec: &mut Recorder) {
        for j in self.links_of(i) {
            if self.has_link(j, i) {
                rec.touch(self, j);
                self.unlink(j, i);
            }
        }
        rec.touch(self, i);
        self.set_links(i, &[]);
    }

    /// tool 9: a new red box on cell i at (x, y, z), linked to `from` when given (the selected box). Err: why not
    pub fn add_node(&self, i: usize, x: f32, y: f32, z: f32, lane: u8, from: Option<usize>) -> Result<(Edit, bool), &'static str> {
        let (c, r) = col_row(i);
        if i >= CELLS || on_border(c, r) {
            return Err("too close to the edge of the map");
        }
        if self.kind(i) == KIND_ROAD {
            if other_level(self.point(i).1, y) {
                return Err("this cell holds a red box on another level (a cell takes one box): leave a gap and link over it");
            }
            return Err("there is a red box here already");
        }
        if self.kind(i) == KIND_WALK && other_level(self.point(i).1, y) {
            return Err("pavement on another level is in this cell (under a deck): it stays, leave a gap and link over it");
        }
        let mut rec = Recorder::default();
        rec.touch(self, i);
        if self.kind(i) == KIND_WALK {
            // a pavement cell becomes traffic: its pavement neighbours lose it (pavement is rebuilt by touching)
            self.set_links(i, &[]);
        }
        self.stamp(i, KIND_ROAD, x, y, z, WAY_ROAD, lane);
        self.set_links(i, &[]);
        let linked = match from {
            Some(f) if self.kind(f) == KIND_ROAD => self.link_pair(f, i, &mut rec),
            _ => false,
        };
        Ok((rec.finish(self), linked))
    }

    /// tool 9: link the two boxes, or take the link away when they have one. Ok(true) = linked now
    pub fn toggle_link(&self, a: usize, b: usize) -> Result<(Edit, bool), &'static str> {
        if a == b || self.kind(a) != KIND_ROAD || self.kind(b) != KIND_ROAD {
            return Err("pick two different red boxes");
        }
        let mut rec = Recorder::default();
        if self.has_link(a, b) || self.has_link(b, a) {
            self.unlink_pair(a, b, &mut rec);
            return Ok((rec.finish(self), false));
        }
        if !self.link_pair(a, b, &mut rec) {
            return Err("a box can have four links at most (the game's limit)");
        }
        Ok((rec.finish(self), true))
    }

    /// tool 9: the box and its links go; the cell is plain road surface again (as the eraser leaves it)
    pub fn delete_node(&self, i: usize) -> Edit {
        let mut rec = Recorder::default();
        if self.kind(i) != KIND_ROAD {
            return rec.finish(self);
        }
        self.drop_all_links(i, &mut rec);
        unsafe { (self.rec(i) as *mut u32).write_unaligned(KIND_SURFACE as u32) };
        rec.finish(self)
    }

    /// could this cell take `kind`? Traffic: anywhere off the border (its links are made one by one, four at most).
    /// Pavement: without any cell passing four touching neighbours (the game links pavement by touching at load)
    pub fn can_place(&self, i: usize, kind: u8) -> bool {
        let (c, r) = col_row(i);
        if on_border(c, r) {
            return false;
        }
        if kind == KIND_ROAD {
            return true;
        }
        let (list, n) = self.neighbours(i, kind);
        if n > MAX_LINKS {
            return false;
        }
        list[..n].iter().all(|&j| self.neighbours(j, kind).1 < MAX_LINKS)
    }

    fn link(&self, i: usize, slot: usize) -> u32 {
        unsafe { (self.rec(i).add(0x10) as *const u32).add(slot).read_unaligned() }
    }

    fn cell_of_link(&self, p: u32) -> usize {
        (p.wrapping_sub(self.link_base) / REC as u32) as usize
    }

    /// take `other` out of cell i's list, keeping the order, as 0x0042c09b does
    fn unlink(&self, i: usize, other: usize) {
        let deg = (self.degree(i) as usize).min(MAX_LINKS);
        let mut list: Vec<usize> = (0..deg).map(|s| self.cell_of_link(self.link(i, s))).collect();
        if let Some(at) = list.iter().position(|&c| c == other) {
            list.remove(at);
            self.set_links(i, &list);
        }
    }

    /// what the STOCK game built at load, for the whole map: every line cell's links by touching, then the pavement
    /// pruning. Kept as the proof that the shipped file's saved links are exactly this (test
    /// rebuilding_the_whole_real_map_reproduces_the_file_exactly), so keeping them at load changes nothing shipped
    pub fn relink_all(&self) {
        self.relink_kinds(true);
    }

    /// what the game (with keeplinks) rebuilds at load: pavement only
    pub fn relink_walks(&self) {
        self.relink_kinds(false);
    }

    fn relink_kinds(&self, traffic: bool) {
        for i in 0..CELLS {
            let k = self.kind(i);
            if (k == KIND_ROAD && traffic) || k == KIND_WALK {
                let (list, n) = self.neighbours(i, k);
                self.set_links(i, &list[..n.min(MAX_LINKS)]);
            }
        }
        for i in 0..CELLS {
            if self.kind(i) != KIND_WALK || self.degree(i) != 3 {
                continue;
            }
            for s in 0..3 {
                let j = self.cell_of_link(self.link(i, s));
                if j < CELLS && self.degree(j) == 3 {
                    self.unlink(j, i);
                    self.unlink(i, j);
                    break;
                }
            }
        }
    }

    /// after cells changed: clear the links of cells that left the network, rebuild the PAVEMENT links (traffic links are
    /// data, changed only by explicit acts), and return the cells around the change, which a save must write
    pub fn relink_around(&self, cells: &[u32]) -> BTreeSet<u32> {
        let mut touched = BTreeSet::new();
        for &i in cells {
            let (c, r) = col_row(i as usize);
            for y in r - 1..=r + 1 {
                for x in c - 1..=c + 1 {
                    if let Some(j) = index(x, y) {
                        touched.insert(j as u32);
                    }
                }
            }
        }
        for &j in &touched {
            let k = self.kind(j as usize);
            if k != KIND_ROAD && k != KIND_WALK {
                self.set_links(j as usize, &[]);
            }
        }
        self.relink_walks();
        touched
    }

    fn stamp(&self, i: usize, kind: u8, x: f32, y: f32, z: f32, way: u8, lane: u8) {
        unsafe {
            let r = self.rec(i);
            (r as *mut u32).write_unaligned(kind as u32);
            let p = r.add(4) as *mut f32;
            p.write_unaligned(x);
            p.add(1).write_unaligned(y);
            p.add(2).write_unaligned(z);
            *r.add(0x21) = way;
            *r.add(0x22) = lane;
        }
    }

    /// does a cell of this kind, other than the new line itself and on the level of `y`, touch cell i?
    fn touches_network(&self, i: usize, kind: u8, own: &BTreeSet<usize>, y: f32) -> bool {
        let (list, n) = self.neighbours(i, kind);
        list[..n].iter().any(|&j| !own.contains(&j) && !other_level(self.point(j).1, y))
    }

    /// the height gap to a cell of this kind touching cell i (not of the new line) on ANOTHER level than y, if there is one
    fn touches_other_level(&self, i: usize, kind: u8, y: f32, own: &BTreeSet<usize>) -> Option<f32> {
        let (list, n) = self.neighbours(i, kind);
        list[..n].iter().filter(|&&j| !own.contains(&j)).map(|&j| (self.point(j).1 - y).abs()).filter(|&d| d > LEVEL_M).reduce(f32::min)
    }

    /// The shortest legal way from `from` to a cell touching the network on `from`'s level: a junction whose cells already
    /// have four links takes no new neighbour, so a line aimed at one has to arrive beside it. Empty when `from` already touches.
    /// Never through a cell that touches another level.
    pub fn find_join(&self, kind: u8, from: usize, own: &BTreeSet<usize>) -> Option<Vec<usize>> {
        let level = self.point(from).1;
        if self.touches_network(from, kind, own, level) {
            return Some(Vec::new());
        }
        let mut seen = BTreeSet::new();
        let mut back: Vec<(usize, usize)> = Vec::new(); // (cell, index of the cell it came from)
        let mut q = VecDeque::new();
        q.push_back((from, usize::MAX, 0usize));
        seen.insert(from);
        while let Some((cur, came, depth)) = q.pop_front() {
            if depth >= JOIN_REACH {
                continue;
            }
            let at = back.len();
            back.push((cur, came));
            let (c, r) = col_row(cur);
            for y in r - 1..=r + 1 {
                for x in c - 1..=c + 1 {
                    let Some(j) = index(x, y) else { continue };
                    let k = self.kind(j);
                    if !seen.insert(j) || k == kind || (kind == KIND_WALK && k == KIND_ROAD) || !self.can_place(j, kind) {
                        continue;
                    }
                    if (k == KIND_WALK && other_level(self.point(j).1, level)) || self.touches_other_level(j, kind, level, own).is_some() {
                        continue;
                    }
                    if self.touches_network(j, kind, own, level) {
                        let mut path = vec![j];
                        let mut b = at;
                        while back[b].1 != usize::MAX {
                            path.push(back[b].0);
                            b = back[b].1;
                        }
                        path.reverse();
                        return Some(path);
                    }
                    q.push_back((j, at, depth + 1));
                }
            }
        }
        None
    }

    /// the height of the nearest existing line cell within `reach` cells ON THE LEVEL OF `want` (the height the line has there
    /// by itself): a road beside a deck end follows the deck, never the street under the deck
    fn network_height(&self, kind: u8, col: i32, row: i32, reach: i32, own: &BTreeSet<usize>, want: f32) -> Option<f32> {
        let mut best: Option<(i32, f32)> = None;
        for r in row - reach..=row + reach {
            for c in col - reach..=col + reach {
                let Some(i) = index(c, r) else { continue };
                if self.kind(i) == kind && !own.contains(&i) && !other_level(self.point(i).1, want) {
                    let d = (c - col).abs().max((r - row).abs());
                    if best.map_or(true, |b| d < b.0) {
                        best = Some((d, self.point(i).1));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    /// the height a NEW cell of a line gets: its own (`want`: the ground + GROUND_LIFT, or a deck's), or the nearest box on its
    /// level when that one is more than RAMP_M higher (the line runs onto a deck end or a ramp). Never under `want`.
    fn new_cell_height(&self, kind: u8, col: i32, row: i32, own: &BTreeSet<usize>, want: f32) -> f32 {
        match self.network_height(kind, col, row, 2, own, want) {
            Some(h) if h > want + RAMP_M => h,
            _ => want,
        }
    }

    /// Place one line. Cells already of this kind join the network and stay untouched.
    /// A pavement line never cuts a road (the networks must stay separate); a road may replace pavement.
    /// `join` = (start, end): that end was aimed at the network and must reach it.
    pub fn draw(&self, kind: u8, cells: &[Cell], lane: u8, join: (bool, bool), height: &mut dyn FnMut(f32, f32) -> f32) -> (Edit, LineResult) {
        self.draw_with(kind, cells, lane, join, true, height)
    }

    /// `reach` false: exactly the cells drawn, nothing added to reach the network (no join paths, none round refused cells).
    /// Traffic: each box links to the NEXT box of the line, in the order drawn (boxes already there that the line passes
    /// over included) - never to a box beside it. Pavement: touching cells link, as the game links them at load.
    /// LEVELS (inv_bridge fix A): `height` is the line's own height at a point (a deck's, over a deck). A cell is left out, and
    /// the line links over it, when (a) it already holds a box of this kind on another level, (b) a road would land on
    /// pavement of another level (pavement under a deck stays), or (c) it touches a box of this kind on another level (the
    /// stock A* steps between touching boxes, the game links pavement by touching). (e) A new box takes the height of a box
    /// near it only on its own level.
    pub fn draw_with(&self, kind: u8, cells: &[Cell], lane: u8, join: (bool, bool), reach: bool, height: &mut dyn FnMut(f32, f32) -> f32) -> (Edit, LineResult) {
        let mut rec = Recorder::default();
        let mut res = LineResult::default();
        let mut chain: Vec<usize> = Vec::new(); // traffic: the boxes of the line in drawn order, for its links
        let way = if kind == KIND_WALK { WAY_WALK } else { WAY_ROAD };
        let lane = if kind == KIND_WALK { LANE_WALK } else { lane };
        let mut own: BTreeSet<usize> = BTreeSet::new();
        let mut order: Vec<usize> = Vec::new();
        let mut after_gap: Vec<usize> = Vec::new(); // cells beside a refused stretch: they must reach the network too
        let mut gap = false;
        let mut clear = f32::INFINITY;
        for c in cells {
            let Some(i) = index(c.col, c.row) else {
                res.refused += 1;
                gap = true;
                continue;
            };
            let cur = self.kind(i);
            let want = height(c.x, c.z);
            if cur == kind {
                let there = self.point(i).1;
                if other_level(there, want) {
                    // (a) a box of another level: never joined, never in the chain
                    res.crossed += 1;
                    clear = clear.min((there - want).abs());
                    continue;
                }
                res.joined += 1;
                if chain.last() != Some(&i) {
                    chain.push(i);
                }
                continue;
            }
            if kind == KIND_WALK && cur == KIND_ROAD {
                res.crossing += 1;
                continue;
            }
            if kind == KIND_ROAD && cur == KIND_WALK && other_level(self.point(i).1, want) {
                // (b) pavement under a deck stays as it is
                res.crossed += 1;
                clear = clear.min((self.point(i).1 - want).abs());
                continue;
            }
            if !self.can_place(i, kind) {
                res.refused += 1;
                gap = true;
                if let Some(&l) = order.last() {
                    after_gap.push(l);
                }
                continue;
            }
            let y = self.new_cell_height(kind, c.col, c.row, &own, want);
            if let Some(d) = self.touches_other_level(i, kind, y, &own) {
                // (c) beside a box of another level: left out, so the two levels never touch
                res.crossed += 1;
                clear = clear.min(d);
                continue;
            }
            rec.touch(self, i);
            self.stamp(i, kind, c.x, y, c.z, way, lane);
            if kind == KIND_ROAD {
                self.set_links(i, &[]);
                chain.push(i);
            }
            res.placed += 1;
            own.insert(i);
            order.push(i);
            if gap {
                after_gap.push(i);
                gap = false;
            }
        }
        let mut want: Vec<usize> = if reach { after_gap } else { Vec::new() };
        if join.0 && reach {
            want.extend(order.first());
        }
        if join.1 && reach {
            want.extend(order.last());
        }
        want.sort_unstable();
        want.dedup();
        for from in want {
            match self.find_join(kind, from, &own) {
                Some(path) => {
                    // Auto join (J, off by default): the way to the network is drawn too, and linked the same way
                    let mut prev = from;
                    let mut ok = true;
                    for j in path {
                        if !self.can_place(j, kind) {
                            res.unjoined += 1;
                            ok = false;
                            break;
                        }
                        let (c, r) = col_row(j);
                        let (x, z) = cell_centre(c, r);
                        let want = height(x, z);
                        let y = self.new_cell_height(kind, c, r, &own, want);
                        if (self.kind(j) == KIND_WALK && other_level(self.point(j).1, y)) || self.touches_other_level(j, kind, y, &own).is_some() {
                            res.unjoined += 1;
                            ok = false;
                            break;
                        }
                        rec.touch(self, j);
                        self.stamp(j, kind, x, y, z, way, lane);
                        if kind == KIND_ROAD {
                            self.set_links(j, &[]);
                            self.link_pair(prev, j, &mut rec);
                        }
                        res.placed += 1;
                        own.insert(j);
                        prev = j;
                    }
                    if ok && kind == KIND_ROAD {
                        // ... and its last box to the network box it reached, on its own level
                        let level = self.point(prev).1;
                        let (list, n) = self.neighbours(prev, KIND_ROAD);
                        if let Some(&t) = list[..n]
                            .iter()
                            .find(|&&j| !own.contains(&j) && self.links_of(j).len() < MAX_LINKS && !other_level(self.point(j).1, level))
                        {
                            self.link_pair(prev, t, &mut rec);
                        }
                    }
                }
                None => res.unjoined += 1,
            }
        }
        if kind == KIND_ROAD {
            for w in chain.windows(2) {
                if w[0] == w[1] {
                    continue;
                }
                if self.link_pair(w[0], w[1], &mut rec) {
                    res.longest_link_m = res.longest_link_m.max(self.plan_distance(w[0], w[1]));
                } else {
                    res.refused += 1; // one of the two already had four links
                }
            }
            let (n, boxes) = self.islands_of(&own);
            res.islands = n;
            res.island_boxes = boxes;
        }
        if res.crossed > 0 {
            res.clear_m = clear;
        }
        let e = rec.finish(self);
        let list: Vec<u32> = e.changes.iter().map(|c| c.cell).collect();
        self.relink_around(&list);
        res.open = order.iter().filter(|&&i| self.link_count(i) < 2).count() as u32;
        (e, res)
    }

    /// does the straight line between two linked boxes pass over a line cell (box or pavement) of another level, or over a cell
    /// touching a box of another level (a deck running beside the street under it)? Those are the cells a line leaves out
    pub fn passes_another_level(&self, a: usize, b: usize) -> bool {
        let (pa, pb) = (self.point(a), self.point(b));
        let total = (pa.0 - pb.0).hypot(pa.2 - pb.2).max(1e-3);
        let none = BTreeSet::new();
        raster(&[(pa.0, pa.2), (pb.0, pb.2)]).iter().any(|c| {
            let Some(i) = index(c.col, c.row) else { return false };
            if i == a || i == b {
                return false;
            }
            let k = self.kind(i);
            let t = ((c.x - pa.0).hypot(c.z - pa.2) / total).clamp(0.0, 1.0);
            let y = pa.1 + (pb.1 - pa.1) * t;
            ((k == KIND_ROAD || k == KIND_WALK) && other_level(self.point(i).1, y)) || self.touches_other_level(i, KIND_ROAD, y, &none).is_some()
        })
    }

    /// the height gap to a box touching box i on another level (more than LEVEL_M up or down), if there is one
    pub fn other_level_beside(&self, i: usize) -> Option<f32> {
        if i >= CELLS {
            return None;
        }
        self.touches_other_level(i, self.kind(i), self.point(i).1, &BTreeSet::new())
    }

    /// metres between two cells' points, seen from above
    pub fn plan_distance(&self, a: usize, b: usize) -> f32 {
        let ((ax, _, az), (bx, _, bz)) = (self.point(a), self.point(b));
        (ax - bx).hypot(az - bz)
    }

    /// pieces of touching traffic boxes made of `own` cells only that touch no other box of their level: (pieces, boxes)
    fn islands_of(&self, own: &BTreeSet<usize>) -> (u32, u32) {
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let (mut pieces, mut boxes) = (0, 0);
        for &s in own {
            if self.kind(s) != KIND_ROAD || !seen.insert(s) {
                continue;
            }
            let mut todo = vec![s];
            let (mut size, mut outside) = (0u32, false);
            while let Some(i) = todo.pop() {
                size += 1;
                let y = self.point(i).1;
                let (list, n) = self.neighbours(i, KIND_ROAD);
                for &j in &list[..n] {
                    if other_level(self.point(j).1, y) {
                        continue;
                    }
                    if own.contains(&j) {
                        if seen.insert(j) {
                            todo.push(j);
                        }
                    } else {
                        outside = true;
                    }
                }
            }
            if !outside {
                pieces += 1;
                boxes += size;
            }
        }
        (pieces, boxes)
    }

    /// Remove line cells in a circle. A road centre becomes plain road surface, pavement becomes drivable ground.
    /// `level_only` (the eraser on a bridge deck): only cells on the level of `y`, never the street under the deck.
    pub fn erase(&self, x: f32, y: f32, z: f32, radius: f32, level_only: bool) -> Edit {
        let mut rec = Recorder::default();
        let (c0, r0) = cell_of(x, z);
        let reach = (radius / 4.0).ceil() as i32 + 1;
        for r in r0 - reach..=r0 + reach {
            for c in c0 - reach..=c0 + reach {
                let Some(i) = index(c, r) else { continue };
                let k = self.kind(i);
                if k != KIND_ROAD && k != KIND_WALK {
                    continue;
                }
                if level_only && other_level(self.point(i).1, y) {
                    continue;
                }
                let (cx, cz) = cell_centre(c, r);
                if (cx - x).hypot(cz - z) > radius {
                    continue;
                }
                if k == KIND_ROAD {
                    self.drop_all_links(i, &mut rec);
                }
                rec.touch(self, i);
                unsafe { (self.rec(i) as *mut u32).write_unaligned(if k == KIND_ROAD { KIND_SURFACE as u32 } else { KIND_GROUND as u32 }) };
            }
        }
        let e = rec.finish(self);
        let list: Vec<u32> = e.changes.iter().map(|c| c.cell).collect();
        self.relink_around(&list);
        e
    }

    /// the road centre cells inside a circle
    pub fn road_cells(&self, x: f32, z: f32, radius: f32) -> Vec<usize> {
        let (c0, r0) = cell_of(x, z);
        let reach = (radius / 4.0).ceil() as i32 + 1;
        let mut out = Vec::new();
        for r in r0 - reach..=r0 + reach {
            for c in c0 - reach..=c0 + reach {
                let Some(i) = index(c, r) else { continue };
                let (cx, cz) = cell_centre(c, r);
                if self.kind(i) == KIND_ROAD && (cx - x).hypot(cz - z) <= radius {
                    out.push(i);
                }
            }
        }
        out
    }

    /// change one line cell's height, nothing else
    pub fn set_y(&self, i: usize, y: f32) -> Change {
        let old = self.read(i);
        unsafe { (self.rec(i).add(8) as *mut f32).write_unaligned(y) };
        Change { cell: i as u32, old, new: self.read(i) }
    }

    /// change one line cell's +0x22, nothing else
    pub fn set_lane(&self, i: usize, lane: u8) -> Change {
        let old = self.read(i);
        unsafe { *self.rec(i).add(0x22) = lane };
        Change { cell: i as u32, old, new: self.read(i) }
    }

    /// put an edit's records back (`undo`) or forward again, then rebuild the links around them
    pub fn replay(&self, e: &Edit, undo: bool) -> BTreeSet<u32> {
        if undo {
            for c in e.changes.iter().rev() {
                self.write(c.cell as usize, &c.old);
            }
        } else {
            for c in &e.changes {
                self.write(c.cell as usize, &c.new);
            }
        }
        let list: Vec<u32> = e.changes.iter().map(|c| c.cell).collect();
        self.relink_around(&list)
    }

    /// the nearest cell of this kind within `radius` metres, for joining a line to the network
    pub fn nearest(&self, kind: u8, x: f32, z: f32, radius: f32) -> Option<usize> {
        self.nearest_band(kind, x, z, f32::NEG_INFINITY, f32::INFINITY, radius)
    }

    /// the nearest cell of this kind within `radius` metres on the level of y (no more than LEVEL_M above or below): picking on a
    /// deck never reaches the street under it
    pub fn nearest_level(&self, kind: u8, x: f32, y: f32, z: f32, radius: f32) -> Option<usize> {
        self.nearest_band(kind, x, z, y, y, radius)
    }

    /// the same for a band of heights: cells from LEVEL_M under `lo` to LEVEL_M over `hi`
    pub fn nearest_band(&self, kind: u8, x: f32, z: f32, lo: f32, hi: f32, radius: f32) -> Option<usize> {
        let (c0, r0) = cell_of(x, z);
        let reach = (radius / 4.0).ceil() as i32 + 1;
        let mut best = None;
        let mut best_d = radius;
        for r in r0 - reach..=r0 + reach {
            for c in c0 - reach..=c0 + reach {
                let Some(i) = index(c, r) else { continue };
                if self.kind(i) != kind {
                    continue;
                }
                let (px, py, pz) = self.point(i);
                if py < lo - LEVEL_M || py > hi + LEVEL_M {
                    continue;
                }
                let d = (px - x).hypot(pz - z);
                if d <= best_d {
                    best_d = d;
                    best = Some(i);
                }
            }
        }
        best
    }

    /// every traffic box a box reaches through the saved links (its whole chain, or the whole network it joins)
    pub fn chain_of(&self, start: usize) -> Vec<usize> {
        if start >= CELLS || self.kind(start) != KIND_ROAD {
            return Vec::new();
        }
        let mut seen = BTreeSet::new();
        let mut todo = vec![start];
        seen.insert(start);
        while let Some(i) = todo.pop() {
            for j in self.links_of(i) {
                if j < CELLS && self.kind(j) == KIND_ROAD && seen.insert(j) {
                    todo.push(j);
                }
            }
        }
        seen.into_iter().collect()
    }

    /// the links of these boxes that join boxes that do not touch, each once (lower cell first)
    pub fn long_links(&self, boxes: &[usize]) -> Vec<(usize, usize)> {
        let mut out = BTreeSet::new();
        for &a in boxes {
            if a >= CELLS || self.kind(a) != KIND_ROAD {
                continue;
            }
            for b in self.links_of(a) {
                if b < CELLS && self.kind(b) == KIND_ROAD && !touching(a, b) {
                    out.insert((a.min(b), a.max(b)));
                }
            }
        }
        out.into_iter().collect()
    }

    /// long links with a box within `radius` metres of a point (seen from above)
    pub fn long_links_near(&self, x: f32, z: f32, radius: f32) -> Vec<(usize, usize)> {
        let (c0, r0) = cell_of(x, z);
        let reach = (radius / 4.0).ceil() as i32 + 1;
        let mut boxes = Vec::new();
        for r in r0 - reach..=r0 + reach {
            for c in c0 - reach..=c0 + reach {
                let Some(i) = index(c, r) else { continue };
                if self.kind(i) == KIND_ROAD {
                    let (px, _, pz) = self.point(i);
                    if (px - x).hypot(pz - z) <= radius {
                        boxes.push(i);
                    }
                }
            }
        }
        self.long_links(&boxes)
    }

    /// Tool 9 "Fill gaps" (inv_tool9 fix 1, player 2026-11-12 "Both"): every long link given becomes a chain of TOUCHING boxes,
    /// as the Roads tool draws them, so the stock pathfinder (A* 0x42d260, which only steps between touching boxes) sees the
    /// same path the cars follow and new traffic can start there. Along the straight line between the two boxes:
    ///   an empty cell (or pavement on the same level) gets a box, linked in order: a - new boxes - b, the long link goes;
    ///   a box of another line is left as it is and NOT linked: the chain passes beside it (its new boxes touch it);
    ///   a cell on another level (a box or pavement more than LEVEL_M up or down, a cell touching a box of another level, or
    ///   where the ground is more than LEVEL_M from the link's own height) and the map edge are left out: the link stays
    ///   long over them (the game patch `linkpath` lets A* follow it).
    /// `height`: the line's height at a point (as the Roads tool's); `lane(x, y, z, nearer end's +0x22)`: the new box's +0x22.
    pub fn fill_gaps(&self, links: &[(usize, usize)], lane: &mut dyn FnMut(f32, f32, f32, u8) -> u8, height: &mut dyn FnMut(f32, f32) -> f32) -> (Edit, FillResult) {
        let mut rec = Recorder::default();
        let mut res = FillResult::default();
        let mut own: BTreeSet<usize> = BTreeSet::new();
        for &(a, b) in links {
            if a >= CELLS || b >= CELLS || self.kind(a) != KIND_ROAD || self.kind(b) != KIND_ROAD || touching(a, b) || !self.has_link(a, b) {
                continue;
            }
            let (pa, pb) = (self.point(a), self.point(b));
            let (ca, cb) = (col_row(a), col_row(b));
            let cells: Vec<Cell> = raster(&[(pa.0, pa.2), (pb.0, pb.2)])
                .into_iter()
                .filter(|c| (c.col, c.row) != ca && (c.col, c.row) != cb)
                .collect();
            let total = (pa.0 - pb.0).hypot(pa.2 - pb.2).max(1e-3);
            let mut chain = vec![a];
            let mut skipped = 0;
            for c in &cells {
                let Some(i) = index(c.col, c.row) else {
                    skipped += 1;
                    continue;
                };
                if on_border(c.col, c.row) {
                    skipped += 1;
                    continue;
                }
                let k = self.kind(i);
                if k == KIND_ROAD {
                    // a box of another line (or of this chain): left alone, never linked; on another level it counts as skipped
                    if own.contains(&i) {
                        continue;
                    }
                    let t = ((c.x - pa.0).hypot(c.z - pa.2) / total).clamp(0.0, 1.0);
                    if other_level(self.point(i).1, pa.1 + (pb.1 - pa.1) * t) {
                        skipped += 1;
                    } else {
                        res.bridged += 1;
                    }
                    continue;
                }
                let t = ((c.x - pa.0).hypot(c.z - pa.2) / total).clamp(0.0, 1.0);
                let line = pa.1 + (pb.1 - pa.1) * t;
                let want = height(c.x, c.z);
                if other_level(want, line) {
                    skipped += 1; // the ground (or a deck) here is not the link's level
                    continue;
                }
                let y = self.new_cell_height(KIND_ROAD, c.col, c.row, &own, want);
                if (k == KIND_WALK && other_level(self.point(i).1, y)) || self.touches_other_level(i, KIND_ROAD, y, &own).is_some() {
                    skipped += 1;
                    continue;
                }
                rec.touch(self, i);
                if k == KIND_WALK {
                    self.set_links(i, &[]); // pavement becomes traffic, as add_node does
                }
                let end_lane = if t < 0.5 { self.lane(a) } else { self.lane(b) };
                let l = lane(c.x, y, c.z, end_lane);
                self.stamp(i, KIND_ROAD, c.x, y, c.z, WAY_ROAD, l);
                self.set_links(i, &[]);
                own.insert(i);
                chain.push(i);
                res.boxes += 1;
            }
            res.skipped += skipped;
            if skipped > 0 {
                res.left += 1; // part of it (or all) stays a long link over cells A* cannot step on
            }
            if chain.len() == 1 {
                continue; // nothing could go in: the link stays as it was
            }
            chain.push(b);
            self.unlink_pair(a, b, &mut rec);
            for w in chain.windows(2) {
                // the ends lost one link and get one back, the new boxes have two: never past four
                self.link_pair(w[0], w[1], &mut rec);
            }
            res.gaps += 1;
        }
        let e = rec.finish(self);
        let list: Vec<u32> = e.changes.iter().map(|c| c.cell).collect();
        self.relink_around(&list);
        (e, res)
    }

    /// "Restore shipped cells under bridges" (inv_bridge fix A5): a shipped pavement cell that a deck line overwrote and an
    /// erase then left as plain road surface (kind 2) gets its factory record back, so the pedestrian line under the bridge is
    /// whole again. `under(x, y, z)`: is the factory point under a bridge deck? Returns (edit, restored, refused: a cell
    /// that would give a pavement cell a fifth neighbour).
    pub fn restore_under(&self, factory: &[u8], under: &mut dyn FnMut(f32, f32, f32) -> bool) -> (Edit, u32, u32) {
        let mut rec = Recorder::default();
        let (mut done, mut refused) = (0, 0);
        if factory.len() < BYTES {
            return (rec.finish(self), 0, 0);
        }
        for i in 0..CELLS {
            let f = &factory[i * REC..(i + 1) * REC];
            if f[0] != KIND_WALK || self.kind(i) != KIND_SURFACE {
                continue;
            }
            let fp = |o: usize| f32::from_le_bytes([f[o], f[o + 1], f[o + 2], f[o + 3]]);
            if !under(fp(4), fp(8), fp(12)) {
                continue;
            }
            if !self.can_place(i, KIND_WALK) {
                refused += 1;
                continue;
            }
            rec.touch(self, i);
            let mut b = [0u8; REC];
            b.copy_from_slice(f);
            self.write(i, &b);
            self.set_links(i, &[]); // the game links pavement by touching at load: relink_around does it here
            done += 1;
        }
        let e = rec.finish(self);
        let list: Vec<u32> = e.changes.iter().map(|c| c.cell).collect();
        self.relink_around(&list);
        (e, done, refused)
    }

    /// the whole traffic network for the H stats: A* groups, long links, level clashes, open ends
    pub fn route_stats(&self) -> RouteStats {
        let boxes: Vec<usize> = (0..CELLS).filter(|&i| self.kind(i) == KIND_ROAD).collect();
        let mut s = RouteStats { boxes: boxes.len() as u32, ..Default::default() };
        // union-find over the boxes: first touching (same level), then the links too
        let mut slot = std::collections::BTreeMap::new();
        for (k, &i) in boxes.iter().enumerate() {
            slot.insert(i, k);
        }
        let mut parent: Vec<usize> = (0..boxes.len()).collect();
        fn find(p: &mut [usize], mut x: usize) -> usize {
            while p[x] != x {
                p[x] = p[p[x]];
                x = p[x];
            }
            x
        }
        let unite = |p: &mut Vec<usize>, a: usize, b: usize| {
            let (ra, rb) = (find(p, a), find(p, b));
            if ra != rb {
                p[ra.max(rb)] = ra.min(rb);
            }
        };
        for (k, &i) in boxes.iter().enumerate() {
            let y = self.point(i).1;
            let (list, n) = self.neighbours(i, KIND_ROAD);
            for &j in &list[..n] {
                if other_level(self.point(j).1, y) {
                    if i < j {
                        s.clashes += 1;
                    }
                    continue;
                }
                unite(&mut parent, k, slot[&j]);
            }
        }
        let count = |p: &mut Vec<usize>| -> (u32, u32) {
            let mut size = std::collections::BTreeMap::new();
            for k in 0..p.len() {
                *size.entry(find(p, k)).or_insert(0u32) += 1;
            }
            (size.len() as u32, size.values().copied().max().unwrap_or(0))
        };
        let (g, largest) = count(&mut parent);
        s.groups_touch = g;
        s.largest_touch = largest;
        for (k, &i) in boxes.iter().enumerate() {
            let links = self.links_of(i);
            if links.len() < 2 {
                s.open_ends.push(i);
            }
            for j in links {
                let Some(&kj) = slot.get(&j) else { continue };
                if !touching(i, j) && i < j {
                    s.long_links += 1;
                    s.longest_m = s.longest_m.max(self.plan_distance(i, j));
                    if self.passes_another_level(i, j) {
                        s.crossings += 1;
                    }
                }
                unite(&mut parent, k, kj);
            }
        }
        s.groups_linked = count(&mut parent).0;
        s
    }

    /// the checks that must hold before anything is written: returns (too many links, on the border)
    pub fn audit(&self) -> (u32, u32) {
        let (mut over, mut border) = (0, 0);
        for i in 0..CELLS {
            let k = self.kind(i);
            if k != KIND_ROAD && k != KIND_WALK {
                continue;
            }
            let (c, r) = col_row(i);
            if on_border(c, r) {
                border += 1;
            }
            // traffic: its saved links (the game keeps them); pavement: its touching cells (the game links those at load)
            if self.link_count(i) > MAX_LINKS {
                over += 1;
            }
        }
        (over, border)
    }

    pub fn count(&self, kind: u8) -> u32 {
        (0..CELLS).filter(|&i| self.kind(i) == kind).count() as u32
    }

    /// a line cell with one neighbour: cars and people reaching it have to turn back
    pub fn dead_ends(&self, kind: u8, cells: &[u32]) -> Vec<u32> {
        cells.iter().copied().filter(|&i| self.kind(i as usize) == kind && self.link_count(i as usize) == 1).collect()
    }

    /// the record as the file stores it: the same fields, with pointers from the build that wrote the map
    pub fn disk_record(&self, i: usize) -> [u8; REC] {
        let mut b = self.read(i);
        let deg = (b[0x20] as usize).min(MAX_LINKS);
        for s in 0..MAX_LINKS {
            let v = if s < deg {
                let p = u32::from_le_bytes(b[0x10 + s * 4..0x14 + s * 4].try_into().unwrap_or([0; 4]));
                let j = p.wrapping_sub(self.link_base) / REC as u32;
                DISK_LINK_BASE.wrapping_add(j.wrapping_mul(REC as u32))
            } else {
                0
            };
            b[0x10 + s * 4..0x14 + s * 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }
}

fn adjacent(a: &Cell, b: &Cell) -> bool {
    (a.col - b.col).abs() <= 1 && (a.row - b.row).abs() <= 1
}

/// the nearest point of the segment a-b to p
fn nearest_on(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dz * dz;
    if l <= 1e-6 {
        return a;
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / l).clamp(0.0, 1.0);
    (a.0 + t * dx, a.1 + t * dz)
}

/// A world polyline as a chain of cells: 8-connected, one cell wide, no L corners, each cell holding the exact point on
/// the drawn line so that traffic follows a smooth line and not 4 m stairs.
pub fn raster(points: &[(f32, f32)]) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (c0, r0) = cell_of(a.0, a.1);
        let (c1, r1) = cell_of(b.0, b.1);
        let (dc, dr) = (c1 - c0, r1 - r0);
        let n = dc.abs().max(dr.abs());
        for s in 0..=n {
            let t = if n == 0 { 0.0 } else { s as f32 / n as f32 };
            let c = c0 + (dc as f32 * t).round() as i32;
            let r = r0 + (dr as f32 * t).round() as i32;
            if out.last().is_some_and(|l| l.col == c && l.row == r) {
                continue;
            }
            let centre = cell_centre(c, r);
            let (x, z) = nearest_on(centre, a, b);
            out.push(Cell { col: c, row: r, x, z });
        }
    }
    if points.len() == 1 {
        let (c, r) = cell_of(points[0].0, points[0].1);
        out.push(Cell { col: c, row: r, x: points[0].0, z: points[0].1 });
    }
    // L corners make a triangle of links, a junction nobody drew
    let mut i = 0;
    while i + 2 < out.len() {
        if adjacent(&out[i], &out[i + 2]) {
            out.remove(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_is_the_games_own_sum() {
        assert_eq!(surface_at(50, 100.0), 0.0); // off road
        assert!((surface_at(100, 0.0) - 1.0).abs() < 1e-6);
        assert!((surface_at(0, 0.0) - 0.05).abs() < 1e-6);
        // the far end of a road's reach never goes below the floor
        assert!((surface_at(100, 10.9) - (0.05 + (0.95 - 10.9 / 10.95f32.min(11.25)).max(0.0) * 1.0)).abs() < 0.1);
    }

    #[test]
    fn a_dirt_road_throws_dust_all_the_way_across() {
        for w in [7.0, 10.0, 12.0, 14.0, 17.0, 24.0] {
            let v = lane_value(0, w);
            assert!((LANE_DIRT_MIN..=LANE_DIRT_MAX).contains(&v), "{w} {v}");
            for d in 0..=(w as i32 * 5) {
                assert!(surface_at(v, d as f32 * 0.1) < 0.5, "{w} {d}");
            }
        }
        // and reaches the edge of what shipped dirt is: 12 m
        assert!(surface_at(lane_value(0, 12.0), 5.9) > 0.0);
    }

    #[test]
    fn a_city_road_has_no_dust_under_a_car_in_its_lane() {
        for w in [7.0, 10.0, 14.0, 17.0, 24.0] {
            let v = lane_value(255, w);
            assert!(v >= LANE_CITY_MIN, "{w} {v}");
            let l = lane_metres(v);
            for side in [-0.9f32, 0.0, 0.9] {
                assert!(surface_at(v, (l + side).abs()) >= 0.5, "{w} {v} {side}");
            }
        }
        assert_eq!(lane_value(255, 20.0), lane_for(20.0).max(LANE_CITY_MIN));
    }

    #[test]
    fn a_blended_road_stays_what_it_is() {
        assert_eq!(lane_value(153, 14.0), 60); // shipped: mask 143 gives 57
        assert_eq!(surface_word(lane_value(153, 14.0)), "mixed");
        assert_eq!(surface_word(lane_value(0, 14.0)), "dirt");
        assert_eq!(surface_word(lane_value(255, 14.0)), "city");
    }

    #[test]
    fn a_line_already_right_is_left_alone() {
        assert!(same_surface(96, 100)); // shipped asphalt, mask a touch off
        assert!(same_surface(17, 22));
        assert!(!same_surface(97, 17)); // the fault this exists for
        assert!(!same_surface(60, 17));
        assert!(!same_surface(60, 96));
    }

    const FILE: &str = r"D:\Projects Overflow\City Racing Assets\files\Data\Landscape\GlobalRoute.dat";

    fn blank() -> (Vec<u8>, Grid) {
        let mut b = vec![0u8; BYTES];
        for i in 0..CELLS {
            let (c, r) = col_row(i);
            b[i * REC + 0x24..i * REC + 0x26].copy_from_slice(&(c as u16).to_le_bytes());
            b[i * REC + 0x26..i * REC + 0x28].copy_from_slice(&(r as u16).to_le_bytes());
        }
        let g = unsafe { Grid::new(b.as_mut_ptr(), 0x0148_a580) };
        (b, g)
    }

    fn real() -> Option<(Vec<u8>, Grid)> {
        let mut b = std::fs::read(FILE).ok()?;
        let g = unsafe { Grid::new(b.as_mut_ptr(), 0x0148_a580) };
        Some((b, g))
    }

    fn flat(_: f32, _: f32) -> f32 {
        10.0
    }

    #[test]
    fn cells_match_the_files_coordinates() {
        assert_eq!(cell_of(-1198.0, 1198.0), (0, 0));
        assert_eq!(cell_of(-1195.9, 1195.9), (1, 1));
        assert_eq!(cell_of(1198.0, -1198.0), (599, 599));
        for &(c, r) in &[(0, 0), (300, 100), (599, 599)] {
            let (x, z) = cell_centre(c, r);
            assert_eq!(cell_of(x, z), (c, r));
        }
    }

    #[test]
    fn lane_offset_matches_the_game() {
        assert!((lane_metres(0) - 1.2).abs() < 1e-5);
        assert!((lane_metres(100) - 3.0).abs() < 1e-5);
    }

    #[test]
    fn a_raster_line_is_one_cell_wide_and_connected() {
        for &(a, b) in &[
            ((0.0, 0.0), (100.0, 0.0)),
            ((0.0, 0.0), (0.0, 100.0)),
            ((0.0, 0.0), (100.0, 100.0)),
            ((0.0, 0.0), (100.0, 37.0)),
            ((3.0, 2.0), (-61.0, 45.0)),
        ] {
            let c = raster(&[a, b]);
            for w in c.windows(2) {
                assert!(adjacent(&w[0], &w[1]), "gap {:?}", w);
            }
            for i in 0..c.len() {
                for j in i + 2..c.len() {
                    assert!(!adjacent(&c[i], &c[j]), "thick at {i} {j}");
                }
            }
        }
    }

    #[test]
    fn a_polyline_corner_has_no_triangle() {
        let c = raster(&[(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)]);
        for i in 0..c.len() {
            for j in i + 2..c.len() {
                assert!(!adjacent(&c[i], &c[j]), "thick corner at {i} {j}: {:?} {:?}", c[i], c[j]);
            }
        }
    }

    #[test]
    fn raster_points_lie_on_the_drawn_line() {
        let c = raster(&[(0.0, 0.0), (100.0, 37.0)]);
        for p in &c {
            let d = (p.z - p.x * 0.37).abs() / (1.0f32 + 0.37 * 0.37).sqrt();
            assert!(d < 0.01, "{:?} is {d} m off", p);
        }
    }

    #[test]
    fn drawing_links_like_the_game_and_undo_restores_every_byte() {
        let (mut b, g) = blank();
        let before = b.clone();
        let (e, res) = g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (40.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
        assert_eq!(res.placed, 11);
        assert_eq!(res.refused, 0);
        let (c, r) = cell_of(20.0, 0.0);
        let i = index(c, r).unwrap();
        assert_eq!(g.kind(i), KIND_ROAD);
        assert_eq!(g.degree(i), 2);
        assert_eq!(g.lane(i), LANE_ROAD);
        let c = g.set_lane(i, 20);
        assert_eq!(g.lane(i), 20);
        assert!(c.old[..0x22] == c.new[..0x22] && c.old[0x23..] == c.new[0x23..]);
        g.set_lane(i, LANE_ROAD);
        assert!(g.road_cells(20.0, 0.0, 12.0).contains(&i) || g.road_cells(0.0, 0.0, 60.0).contains(&i));
        assert_eq!(g.way(i), WAY_ROAD);
        assert_eq!(g.point(i).1, 10.0);
        // the pointers are ascending addresses of the two neighbours, as the game writes them
        let p0 = u32::from_le_bytes(g.read(i)[0x10..0x14].try_into().unwrap());
        let p1 = u32::from_le_bytes(g.read(i)[0x14..0x18].try_into().unwrap());
        assert_eq!(p0, 0x0148_a580 + ((i - 1) * REC) as u32);
        assert_eq!(p1, 0x0148_a580 + ((i + 1) * REC) as u32);
        g.replay(&e, true);
        b.iter().zip(&before).enumerate().for_each(|(o, (x, y))| assert_eq!(x, y, "byte {o}"));
        g.replay(&e, false);
        assert_eq!(g.kind(i), KIND_ROAD);
        assert_eq!(g.degree(i), 2);
        b.clear();
    }

    #[test]
    fn never_more_than_four_links() {
        let (_b, g) = blank();
        // a solid block drawn by hand, row by row: traffic links only along each row (as drawn), never to the touching
        // rows, so nothing is refused and no box passes two links
        let mut refused = 0;
        for z in 0..8 {
            let (_, r) = g.draw(KIND_ROAD, &raster(&[(0.0, z as f32 * 4.0), (32.0, z as f32 * 4.0)]), LANE_ROAD, (false, false), &mut flat);
            refused += r.refused;
        }
        assert_eq!(refused, 0);
        assert_eq!(g.audit(), (0, 0));
        let (c, r) = cell_of(16.0, 8.0);
        let mid = index(c, r).unwrap();
        let l = g.links_of(mid);
        assert_eq!(l.len(), 2, "{l:?}");
        assert!(l.iter().all(|&j| col_row(j).1 == r), "only its own row: {l:?}");
        // and a box can still never get a fifth link
        let mut rec = Recorder::default();
        let row = |k: i32| index(c, r + k).unwrap();
        assert!(g.link_pair(mid, row(1), &mut rec) && g.link_pair(mid, row(-1), &mut rec));
        assert!(!g.link_pair(mid, row(2), &mut rec), "a fifth link refused");
        assert_eq!(g.links_of(mid).len(), 4);
    }

    #[test]
    fn the_border_is_refused() {
        let (_b, g) = blank();
        let (_, r) = g.draw(KIND_ROAD, &raster(&[(-1198.0, 1198.0), (-1198.0, 1100.0)]), LANE_ROAD, (false, false), &mut flat);
        assert!(r.refused > 0);
        assert_eq!(g.audit(), (0, 0));
    }

    #[test]
    fn pavement_never_cuts_a_road() {
        let (_b, g) = blank();
        g.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut flat);
        let n = g.count(KIND_ROAD);
        let (_, r) = g.draw(KIND_WALK, &raster(&[(-40.0, 0.0), (40.0, 0.0)]), LANE_WALK, (false, false), &mut flat);
        assert_eq!(g.count(KIND_ROAD), n);
        assert_eq!(r.crossing, 1);
    }

    #[test]
    fn erase_removes_and_undo_returns() {
        let (_b, g) = blank();
        g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (80.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
        let n = g.count(KIND_ROAD);
        let e = g.erase(40.0, 10.0, 0.0, 10.0, false);
        assert!(!e.changes.is_empty());
        assert!(g.count(KIND_ROAD) < n);
        let (c, r) = cell_of(40.0, 0.0);
        let i = index(c, r).unwrap();
        assert_eq!(g.kind(i), KIND_SURFACE);
        assert_eq!(g.degree(i), 0);
        g.replay(&e, true);
        assert_eq!(g.count(KIND_ROAD), n);
        assert_eq!(g.degree(i), 2);
    }

    #[test]
    fn a_line_aimed_at_a_full_junction_still_reaches_the_network() {
        let (_b, g) = blank();
        g.draw(KIND_ROAD, &raster(&[(-60.0, 0.0), (60.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
        g.draw(KIND_ROAD, &raster(&[(0.0, -60.0), (0.0, 60.0)]), LANE_ROAD, (false, false), &mut flat);
        assert_eq!(g.audit(), (0, 0));
        let (c, r) = cell_of(0.0, 0.0);
        let centre = index(c, r).unwrap();
        // the crossing's cells are full: a diagonal arriving at the very centre is refused beside it
        let (_b2, g2) = blank();
        let (e0, res0) = {
            g2.draw(KIND_ROAD, &raster(&[(-60.0, 0.0), (60.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
            g2.draw(KIND_ROAD, &raster(&[(0.0, -60.0), (0.0, 60.0)]), LANE_ROAD, (false, false), &mut flat);
            // manual: the same line, nothing added beyond its own cells
            g2.draw_with(KIND_ROAD, &raster(&[(40.0, 40.0), (0.0, 0.0)]), LANE_ROAD, (false, true), false, &mut flat)
        };
        assert_eq!(res0.placed as usize, e0.changes.iter().filter(|c| c.old[0] != KIND_ROAD).count());
        assert!(e0.changes.len() <= raster(&[(40.0, 40.0), (0.0, 0.0)]).len(), "manual drew {} cells", e0.changes.len());
        let (e, res) = g.draw(KIND_ROAD, &raster(&[(40.0, 40.0), (0.0, 0.0)]), LANE_ROAD, (false, true), &mut flat);
        assert_eq!(res.unjoined, 0, "{res:?}");
        assert_eq!(g.audit(), (0, 0));
        // every new cell can walk to the old network
        let own: BTreeSet<usize> = e.changes.iter().filter(|c| c.old[0] != KIND_ROAD).map(|c| c.cell as usize).collect();
        let mut seen = BTreeSet::new();
        let mut todo = vec![*own.iter().next().unwrap()];
        let mut reached = false;
        while let Some(i) = todo.pop() {
            if !seen.insert(i) {
                continue;
            }
            for j in g.links_of(i) {
                if own.contains(&j) {
                    todo.push(j);
                } else {
                    reached = true;
                }
            }
        }
        assert!(reached, "not connected, {res:?}, centre links {}", g.link_count(centre));
        assert_eq!(seen.len(), own.len(), "the line is in pieces");
    }

    #[test]
    fn a_line_leaving_a_bridge_starts_at_the_bridge_height() {
        let (_b, g) = blank();
        // an existing road 6 m above the ground (a ramp, the same level): the first cells beside it take its height, the rest
        // the ground's
        g.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut |_, _| 16.0);
        let (e, _) = g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (48.0, 0.0)]), LANE_ROAD, (true, false), &mut flat);
        let placed: Vec<usize> = e.changes.iter().filter(|c| c.old[0] != KIND_ROAD).map(|c| c.cell as usize).collect();
        let (first, last) = (placed[0], *placed.last().unwrap());
        assert_eq!(g.point(first).1, 16.0);
        assert_eq!(g.point(last).1, 10.0);
        // a road 30 m up is another level (a deck): never its height, never joined, never touched
        let (_b2, g2) = blank();
        g2.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut |_, _| 40.0);
        let (e2, r2) = g2.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (48.0, 0.0)]), LANE_ROAD, (true, false), &mut flat);
        assert!(r2.crossed >= 2, "{r2:?}");
        for c in &e2.changes {
            let i = c.cell as usize;
            if g2.kind(i) == KIND_ROAD && g2.point(i).1 == 10.0 {
                assert!(g2.links_of(i).iter().all(|&j| g2.point(j).1 == 10.0), "linked to the deck");
                let (list, n) = g2.neighbours(i, KIND_ROAD);
                assert!(list[..n].iter().all(|&j| g2.point(j).1 == 10.0), "touches the deck");
            }
        }
    }

    #[test]
    fn a_new_cell_never_copies_a_lower_neighbour() {
        // 2026-11-14: on a slope the old rule copied the nearest box up to 8 m away, which was metres UNDER the new cell's
        // ground (worst 2.96 m): a traffic car spawned there was born inside the hill. A road at 10 m, a branch drawn where
        // the ground is 13 m: every new cell sits at its own height
        let (_b, g) = blank();
        g.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut flat);
        let (e, _) = g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (48.0, 0.0)]), LANE_ROAD, (true, false), &mut |_, _| 13.0);
        let placed: Vec<usize> = e.changes.iter().filter(|c| c.old[0] != KIND_ROAD).map(|c| c.cell as usize).collect();
        assert!(placed.len() > 5, "{placed:?}");
        for i in placed {
            assert_eq!(g.point(i).1, 13.0, "cell {i} not at its own ground");
        }
        // within RAMP_M of each other: no copying either way, each cell its own height
        let (_b2, g2) = blank();
        g2.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut |_, _| 10.5);
        let (e2, _) = g2.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (48.0, 0.0)]), LANE_ROAD, (true, false), &mut flat);
        let first = e2.changes.iter().find(|c| c.old[0] != KIND_ROAD).unwrap().cell as usize;
        assert_eq!(g2.point(first).1, 10.0);
    }

    #[test]
    fn an_open_end_is_reported() {
        let (_b, g) = blank();
        let (_, res) = g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (40.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
        assert_eq!(res.open, 2);
    }

    #[test]
    fn no_join_is_reported_when_nothing_is_near() {
        let (_b, g) = blank();
        let (_, res) = g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (40.0, 0.0)]), LANE_ROAD, (false, true), &mut flat);
        assert_eq!(res.unjoined, 1);
    }

    #[test]
    fn the_real_map_passes_the_audit() {
        let Some((_b, g)) = real() else { return };
        assert_eq!(g.audit(), (0, 0));
        assert!(g.count(KIND_ROAD) > 8000);
        assert!(g.count(KIND_WALK) > 8000);
    }

    #[test]
    fn rebuilding_the_whole_real_map_reproduces_the_file_exactly() {
        // the developer's tool saved the finished graph, so this is the game's own result: not one line cell may differ
        let Some((mut b, _)) = real() else { return };
        let pristine = b.clone();
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) };
        g.relink_all();
        let mut wrong = 0;
        for i in 0..CELLS {
            let k = g.kind(i);
            if (k == KIND_ROAD || k == KIND_WALK) && g.read(i)[..] != pristine[i * REC..(i + 1) * REC] {
                wrong += 1;
            }
        }
        assert_eq!(wrong, 0, "{wrong} line cells differ");
    }

    #[test]
    fn pavement_triangles_lose_the_link_between_their_two_busy_cells() {
        let (_b, g) = blank();
        // an L corner: the cells before and after the corner touch diagonally, so both see three neighbours
        for &(c, r) in &[(100, 100), (101, 100), (102, 100), (102, 101), (102, 102)] {
            let i = index(c, r).unwrap();
            let (x, z) = cell_centre(c, r);
            g.stamp(i, KIND_WALK, x, 0.0, z, WAY_WALK, LANE_WALK);
        }
        g.relink_all();
        let before = index(101, 100).unwrap();
        let after = index(102, 101).unwrap();
        assert_eq!(g.link_count(before), 3);
        assert_eq!(g.link_count(after), 3);
        // the shortcut across the corner is gone, the walk now goes round it
        assert_eq!(g.degree(before), 2);
        assert_eq!(g.degree(after), 2);
        assert_eq!(g.degree(index(102, 100).unwrap()), 2);
    }

    #[test]
    fn disk_records_of_untouched_cells_equal_the_file() {
        let Some((b, g)) = real() else { return };
        let pristine = b.clone();
        g.relink_all();
        let mut wrong = 0;
        for i in 0..CELLS {
            let k = g.kind(i);
            if (k == KIND_ROAD || k == KIND_WALK) && g.disk_record(i)[..] != pristine[i * REC..(i + 1) * REC] {
                wrong += 1;
            }
        }
        assert_eq!(wrong, 0);
    }

    #[test]
    fn a_line_on_the_real_map_can_join_a_road_without_breaking_it() {
        let Some((_b, g)) = real() else { return };
        // find a straight stretch of road, draw away from it into the open and connect to it
        let start = (0..CELLS)
            .find(|&i| {
                let (c, r) = col_row(i);
                g.kind(i) == KIND_ROAD
                    && g.link_count(i) == 2
                    && (1..=8).all(|d| index(c + d, r).map_or(false, |j| g.kind(j) <= KIND_GROUND))
            })
            .expect("a road beside open ground");
        let (x, _, z) = g.point(start);
        let (e, res) = g.draw(KIND_ROAD, &raster(&[(x, z), (x + 28.0, z)]), LANE_ROAD, (false, false), &mut flat);
        assert!(res.placed >= 5, "{res:?}");
        assert_eq!(res.refused, 0, "{res:?}");
        assert_eq!(g.audit(), (0, 0));
        assert!(g.link_count(start) >= 3, "the new line joins: {}", g.link_count(start));
        g.replay(&e, true);
    }
    /// player 2026-11-08: "DO NOT AUTO CONNECT THAT FRICKING YELLOW LINE ... I can connect the yellow line from 1 red
    /// box to other, or remove it. I can add 1 red boxes anywhere I want"
    #[test]
    fn tool_9_boxes_and_links_only_where_the_player_puts_them() {
        let (_b, g) = blank();
        let at = |x: f32, z: f32| {
            let (c, r) = cell_of(x, z);
            index(c, r).unwrap()
        };
        let (a, b, c, d) = (at(0.0, 0.0), at(40.0, 0.0), at(44.0, 0.0), at(40.0, 40.0));
        // a chain: a, then b linked to a (40 m apart: a link no touching rule could make)
        let (e1, l1) = g.add_node(a, 0.0, 10.0, 0.0, LANE_ROAD, None).unwrap();
        assert!(!l1 && g.links_of(a).is_empty() && e1.changes.len() == 1);
        let (e2, l2) = g.add_node(b, 40.0, 10.0, 0.0, LANE_ROAD, Some(a)).unwrap();
        assert!(l2 && g.links_of(a) == vec![b] && g.links_of(b) == vec![a], "chained");
        assert_eq!(e2.changes.len(), 2, "the new box and the one it links to");
        // Shift: a box TOUCHING b, no link - it stays apart
        g.add_node(c, 44.0, 10.0, 0.0, LANE_ROAD, None).unwrap();
        assert!(g.links_of(c).is_empty() && g.links_of(b) == vec![a], "touching, not linked");
        // the edits never join anything by themselves, also after a pavement relink round them
        g.relink_around(&[c as u32]);
        assert!(g.links_of(c).is_empty());
        // Ctrl+click: link b and d, then unlink them
        g.add_node(d, 40.0, 10.0, 40.0, LANE_ROAD, None).unwrap();
        let (_, on) = g.toggle_link(b, d).unwrap();
        assert!(on);
        assert!(g.has_link(b, d) && g.has_link(d, b));
        let (e4, on) = g.toggle_link(b, d).unwrap();
        assert!(!on && !g.has_link(b, d) && !g.has_link(d, b));
        // undo the unlink: back exactly
        g.replay(&e4, true);
        assert!(g.has_link(b, d) && g.has_link(d, b));
        // Del: b goes with its links, a and d keep theirs to others
        let e5 = g.delete_node(b);
        assert_eq!(g.kind(b), KIND_SURFACE);
        assert!(g.links_of(a).is_empty() && !g.links_of(d).contains(&b));
        g.replay(&e5, true);
        assert!(g.kind(b) == KIND_ROAD && g.has_link(a, b) && g.has_link(b, d), "undo puts the box and its links back");
        // no box on a box; nothing off the border; never a fifth link
        assert!(g.add_node(a, 0.0, 10.0, 0.0, LANE_ROAD, None).is_err());
        assert!(g.add_node(index(0, 5).unwrap(), 0.0, 0.0, 0.0, LANE_ROAD, None).is_err());
        assert_eq!(g.audit(), (0, 0));
    }

    /// the old line tools: links as drawn - a line beside another, touching it all along, is NOT joined to it
    #[test]
    fn a_drawn_line_links_box_to_box_in_its_order_only() {
        let (_b, g) = blank();
        let (e1, _) = g.draw(KIND_ROAD, &raster(&[(0.0, 0.0), (40.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
        let (e2, _) = g.draw_with(KIND_ROAD, &raster(&[(0.0, 4.0), (40.0, 4.0)]), LANE_ROAD, (false, false), false, &mut flat);
        let row = |e: &Edit| -> BTreeSet<usize> { e.changes.iter().map(|c| c.cell as usize).collect() };
        let (r1, r2) = (row(&e1), row(&e2));
        for &i in &r2 {
            assert!(g.links_of(i).iter().all(|j| r2.contains(j)), "the second line links only within itself");
        }
        for &i in &r1 {
            assert!(g.links_of(i).iter().all(|j| r1.contains(j)), "the first line was not joined by the second");
        }
        // a line drawn ONTO a box of another line links to that box (the player ended it there)
        let (c, r) = cell_of(20.0, 0.0);
        let target = index(c, r).unwrap();
        let before = g.links_of(target).len();
        g.draw_with(KIND_ROAD, &raster(&[(20.0, -40.0), (20.0, 0.0)]), LANE_ROAD, (false, false), false, &mut flat);
        assert_eq!(g.links_of(target).len(), before + 1, "ended on it: linked to it");
    }

    fn at(x: f32, z: f32) -> usize {
        let (c, r) = cell_of(x, z);
        index(c, r).unwrap()
    }

    /// line cells (kinds 3 and 4) of a buffer, by cell
    fn line_records(b: &[u8]) -> Vec<(usize, Vec<u8>)> {
        (0..CELLS).filter(|&i| b[i * REC] == KIND_ROAD || b[i * REC] == KIND_WALK).map(|i| (i, b[i * REC..(i + 1) * REC].to_vec())).collect()
    }

    /// inv_bridge fix A: a deck line drawn across a street 30 m below never joins it, never touches it, and leaves the
    /// pavement under it alone; picking and erasing on the deck never reach the street
    #[test]
    fn a_deck_line_over_a_street_never_links_or_touches_another_level() {
        let (mut b, g) = blank();
        // a street at 10 m along x, its pavement 12 m south
        g.draw(KIND_ROAD, &raster(&[(-80.0, 0.0), (80.0, 0.0)]), LANE_ROAD, (false, false), &mut flat);
        g.draw(KIND_WALK, &raster(&[(-80.0, -12.0), (80.0, -12.0)]), LANE_WALK, (false, false), &mut flat);
        let street = line_records(&b);
        let before = b.clone();
        // the deck crosses at 40 m
        let mut deck = |x: f32, z: f32| if x.abs() < 8.0 && z.abs() < 64.0 { 40.0 } else { 10.0 };
        let (e, r) = g.draw_with(KIND_ROAD, &raster(&[(0.0, -60.0), (0.0, 60.0)]), LANE_ROAD, (false, false), false, &mut deck);
        // the street box, the two rows touching it, the pavement cell
        assert_eq!(r.crossed, 4, "{r:?}");
        assert!((r.clear_m - 30.0).abs() < 1e-3, "{r:?}");
        assert!(r.longest_link_m >= 16.0 - 1e-3, "{r:?}");
        // three deck pieces, none touching a box of their level: the stock A* reaches none of them
        assert_eq!(r.islands, 3, "{r:?}");
        assert_eq!(r.island_boxes, r.placed, "{r:?}");
        let mut deck_boxes = 0;
        for i in 0..CELLS {
            if g.kind(i) != KIND_ROAD || g.point(i).1 != 40.0 {
                continue;
            }
            deck_boxes += 1;
            assert!(g.links_of(i).iter().all(|&j| !other_level(g.point(j).1, 40.0)), "a deck box links to the street");
            let (list, n) = g.neighbours(i, KIND_ROAD);
            assert!(list[..n].iter().all(|&j| !other_level(g.point(j).1, 40.0)), "a deck box touches the street");
        }
        assert_eq!(deck_boxes, r.placed);
        // the deck line is one chain: every deck box but the two ends has two links
        assert_eq!((0..CELLS).filter(|&i| g.kind(i) == KIND_ROAD && g.point(i).1 == 40.0 && g.degree(i) == 1).count(), 2);
        // H: two long links (over the street, over the pavement), both crossings, no clash, four A* groups
        let s = g.route_stats();
        assert_eq!((s.long_links, s.crossings, s.clashes, s.groups_touch, s.groups_linked), (2, 2, 0, 4, 2), "{s:?}");
        // the street and its pavement: every byte as before
        for (i, rec) in &street {
            assert_eq!(&b[i * REC..(i + 1) * REC], &rec[..], "street / pavement cell {:?} changed", col_row(*i));
        }
        // picking: on the deck the deck's box, on the street the street's
        let on_deck = g.nearest_level(KIND_ROAD, 0.0, 40.0, 0.0, 8.0).unwrap();
        assert_eq!(g.point(on_deck).1, 40.0);
        assert_eq!(g.nearest_level(KIND_ROAD, 0.0, 10.0, 0.0, 3.0), Some(at(0.0, 0.0)));
        assert!(g.nearest_level(KIND_ROAD, 0.0, 40.0, 0.0, 3.0).is_none(), "no deck box within 3 m of the street's centre");
        // erasing on the deck: deck boxes go, the street stays
        let roads = g.count(KIND_ROAD);
        let er = g.erase(0.0, 40.0, 0.0, 14.0, true);
        assert!(!er.changes.is_empty());
        assert!(er.changes.iter().all(|c| f32::from_le_bytes(c.old[8..12].try_into().unwrap()) == 40.0 || c.old[0] != KIND_ROAD));
        assert_eq!(g.kind(at(0.0, 0.0)), KIND_ROAD);
        assert!(g.count(KIND_ROAD) < roads);
        // undo both: every byte back
        g.replay(&er, true);
        g.replay(&e, true);
        assert!(b == before, "undo is not byte-exact");
        b.clear();
    }

    /// the player's case (inv_bridge): a deck running LENGTHWISE over a street, one cell beside it. Every deck cell touching the
    /// street is left out and the deck links over the whole stretch; Fill gaps then finds no legal cell there and leaves it long
    #[test]
    fn a_deck_along_a_street_links_over_it_and_fill_gaps_leaves_that_link_long() {
        let (mut b, g) = blank();
        g.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut flat);
        let street = line_records(&b);
        assert_eq!(street.len(), 21);
        let before = b.clone();
        let mut deck = |_: f32, _: f32| 40.0;
        let (e, r) = g.draw_with(KIND_ROAD, &raster(&[(4.0, -60.0), (4.0, 60.0)]), LANE_ROAD, (false, false), false, &mut deck);
        // rows 289..=311 touch the street (rows 290..=310): 23 cells out, 4 + 4 placed at the two ends
        assert_eq!((r.crossed, r.placed), (23, 8), "{r:?}");
        assert!((r.clear_m - 30.0).abs() < 1e-3);
        assert!((r.longest_link_m - 96.0).abs() < 0.01, "{r:?}");
        assert_eq!((r.islands, r.island_boxes), (2, 8), "{r:?}");
        for i in 0..CELLS {
            if g.kind(i) == KIND_ROAD && g.point(i).1 == 40.0 {
                assert!(g.links_of(i).iter().all(|&j| g.point(j).1 == 40.0), "a deck box links to the street");
                assert!(g.other_level_beside(i).is_none(), "a deck box touches the street at {:?}", col_row(i));
            }
        }
        for (i, rec) in &street {
            assert_eq!(&b[i * REC..(i + 1) * REC], &rec[..]);
        }
        let s = g.route_stats();
        assert_eq!((s.long_links, s.crossings, s.clashes, s.groups_touch, s.groups_linked), (1, 1, 0, 3, 2), "{s:?}");
        // Fill gaps: every cell under the long link touches the street, so nothing goes in and nothing changes
        let deck_box = (0..CELLS).find(|&i| g.kind(i) == KIND_ROAD && g.point(i).1 == 40.0).unwrap();
        let links = g.long_links(&g.chain_of(deck_box));
        assert_eq!(links.len(), 1);
        let (fe, fr) = g.fill_gaps(&links, &mut |_, _, _, end| end, &mut deck);
        assert_eq!((fr.gaps, fr.boxes, fr.skipped, fr.left), (0, 0, 23, 1), "{fr:?}");
        assert!(fe.changes.is_empty());
        g.replay(&e, true);
        assert!(b == before, "undo is not byte-exact");
        b.clear();
    }

    #[test]
    fn pavement_under_a_deck_is_untouched_and_a_road_on_its_level_still_takes_it() {
        let (b, g) = blank();
        g.draw(KIND_WALK, &raster(&[(-40.0, 0.0), (40.0, 0.0)]), LANE_WALK, (false, false), &mut flat);
        let walks = g.count(KIND_WALK);
        let pavement = line_records(&b);
        let (_, r) = g.draw(KIND_ROAD, &raster(&[(0.0, -40.0), (0.0, 40.0)]), LANE_ROAD, (false, false), &mut |_, _| 45.0);
        assert_eq!(r.crossed, 1);
        assert_eq!(g.count(KIND_WALK), walks);
        for (i, rec) in &pavement {
            assert_eq!(&b[i * REC..(i + 1) * REC], &rec[..]);
        }
        // tool 9 refuses it too
        let p = at(0.0, 0.0);
        assert!(g.add_node(p, 0.0, 45.0, 0.0, LANE_ROAD, None).is_err());
        // on its own level a road still replaces pavement, as before
        let (_, r2) = g.draw(KIND_ROAD, &raster(&[(20.0, -40.0), (20.0, 40.0)]), LANE_ROAD, (false, false), &mut flat);
        assert_eq!(r2.crossed, 0);
        assert_eq!(g.count(KIND_WALK), walks - 1);
        assert_eq!(g.audit(), (0, 0));
    }

    /// tool 9 "Fill gaps": every long link becomes touching boxes, another line's box is passed beside and never linked, and
    /// one undo puts every byte back
    #[test]
    fn fill_gaps_makes_every_link_touching_and_undo_is_byte_exact() {
        let (mut b, g) = blank();
        // another line, crossing the path at x = 20
        let (cross, _) = g.draw(KIND_ROAD, &raster(&[(20.0, -40.0), (20.0, 40.0)]), LANE_ROAD, (false, false), &mut flat);
        let other: Vec<(usize, Vec<usize>)> = cross.changes.iter().map(|c| (c.cell as usize, g.links_of(c.cell as usize))).collect();
        // a tool-9 path: a click every 8 m (a cell left empty between boxes), then one 40 m link
        let mut prev = None;
        let mut first = None;
        for x in [-16.0, -8.0, 0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 80.0] {
            let i = at(x, 0.0);
            g.add_node(i, x, 10.0, 0.0, if x < 30.0 { 60 } else { 20 }, prev).unwrap();
            first.get_or_insert(i);
            prev = Some(i);
        }
        let chain = g.chain_of(first.unwrap());
        assert_eq!(chain.len(), 9);
        let links = g.long_links(&chain);
        assert_eq!(links.len(), 8);
        // the crossing line with the two boxes beside it, and the other seven boxes alone
        assert_eq!(g.route_stats().groups_touch, 1 + 7);
        let before = b.clone();
        let (e, r) = g.fill_gaps(&links, &mut |_, _, _, end| end, &mut flat);
        assert_eq!(r.skipped, 0, "{r:?}");
        assert_eq!(r.left, 0, "{r:?}");
        assert_eq!(r.bridged, 1, "{r:?}");
        assert_eq!(r.gaps, 7, "{r:?}: the 16-24 link has only the other line's box between");
        assert_eq!(r.boxes, 6 + 9, "{r:?}");
        let after = b.clone();
        let chain = g.chain_of(first.unwrap());
        assert_eq!(chain.len(), 9 + 15);
        for &i in &chain {
            assert!(g.links_of(i).len() <= MAX_LINKS);
            for j in g.links_of(i) {
                let over = col_row(i).1 == 300 && col_row(j).1 == 300 && (col_row(i).0 - col_row(j).0).abs() == 2 && g.kind(index((col_row(i).0 + col_row(j).0) / 2, 300).unwrap()) == KIND_ROAD;
                assert!(touching(i, j) || over, "a long link is left: {:?} {:?}", col_row(i), col_row(j));
            }
        }
        // the new boxes take the material of the nearer end
        assert_eq!(g.lane(at(-12.0, 0.0)), 60);
        assert_eq!(g.lane(at(76.0, 0.0)), 20);
        // the other line: not one link changed
        for (i, l) in &other {
            assert_eq!(&g.links_of(*i), l);
        }
        // to the stock A* it is all one group now
        let s = g.route_stats();
        assert_eq!(s.groups_touch, 1, "{s:?}");
        assert_eq!(s.long_links, 1, "only the short hop beside the other line's box");
        assert_eq!(g.audit(), (0, 0));
        g.replay(&e, true);
        assert!(b == before, "undo is not byte-exact");
        g.replay(&e, false);
        assert!(b == after, "redo is not byte-exact");
        b.clear();
    }

    /// a long link over a street on another level stays long there: no box of the fill touches the level below
    #[test]
    fn fill_gaps_never_steps_down_to_another_level() {
        let (b, g) = blank();
        g.draw(KIND_ROAD, &raster(&[(-80.0, -60.0), (-80.0, 60.0)]), LANE_ROAD, (false, false), &mut flat);
        let street = line_records(&b);
        let (a, c) = (at(-100.0, 0.0), at(-60.0, 0.0));
        g.add_node(a, -100.0, 40.0, 0.0, LANE_ROAD, None).unwrap();
        g.add_node(c, -60.0, 40.0, 0.0, LANE_ROAD, Some(a)).unwrap();
        let mut deck = |_: f32, _: f32| 40.0;
        let (_, r) = g.fill_gaps(&g.long_links(&[a]), &mut |_, _, _, end| end, &mut deck);
        assert_eq!(r.left, 1, "{r:?}");
        assert_eq!(r.skipped, 3, "{r:?}");
        assert_eq!(r.gaps, 1);
        for i in g.chain_of(a) {
            let (list, n) = g.neighbours(i, KIND_ROAD);
            assert!(list[..n].iter().all(|&j| g.point(j).1 == 40.0), "touches the street");
            assert!(g.links_of(i).iter().all(|&j| g.point(j).1 == 40.0));
        }
        for (i, rec) in &street {
            assert_eq!(&b[i * REC..(i + 1) * REC], &rec[..]);
        }
        // where the ground under a link is not its level, nothing goes in either
        let (_b2, g2) = blank();
        let (a2, c2) = (at(0.0, 0.0), at(40.0, 0.0));
        g2.add_node(a2, 0.0, 40.0, 0.0, LANE_ROAD, None).unwrap();
        g2.add_node(c2, 40.0, 40.0, 0.0, LANE_ROAD, Some(a2)).unwrap();
        let (e2, r2) = g2.fill_gaps(&g2.long_links(&[a2]), &mut |_, _, _, end| end, &mut flat);
        assert_eq!((r2.gaps, r2.boxes, r2.left, r2.skipped), (0, 0, 1, 9), "{r2:?}");
        assert!(e2.changes.is_empty());
        assert!(g2.has_link(a2, c2));
    }

    #[test]
    fn the_shipped_map_is_one_level_one_touching_group_and_has_no_long_links() {
        let Some((mut b, _)) = real() else { return };
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) }; // the file's own pointers
        let s = g.route_stats();
        println!("shipped: {} boxes, {} touch groups (largest {}), {} linked groups, {} long links, {} clashes, {} open ends",
            s.boxes, s.groups_touch, s.largest_touch, s.groups_linked, s.long_links, s.clashes, s.open_ends.len());
        assert_eq!(s.long_links, 0);
        assert_eq!(s.clashes, 0, "the factory's largest step between touching boxes is 8.10 m");
        assert_eq!(s.groups_touch, s.groups_linked, "links equal touching on the shipped map");
    }

    #[test]
    fn the_factory_routes_read_from_the_backup_equal_the_shipped_file() {
        let (Ok(f), Some((b, _))) = (factory_routes(std::path::Path::new(FACTORY_DATA)), real()) else { return };
        assert!(f == b);
    }

    /// inv_bridge A5: the player's 8 shipped pavement cells under the long bridge (a deck line overwrote them, erasing left
    /// plain road surface). One restore puts every byte of the map back, one undo takes it away again exactly
    #[test]
    fn restoring_shipped_pavement_under_a_bridge_gives_back_every_byte() {
        let Some((mut b, _)) = real() else { return };
        let factory = b.clone();
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) };
        // a straight run of pavement, away from roads
        let start = (0..CELLS)
            .find(|&i| {
                let (c, r) = col_row(i);
                (0..6).all(|d| index(c, r + d).is_some_and(|j| g.kind(j) == KIND_WALK && g.degree(j) == 2))
            })
            .expect("a pavement run");
        let (c, r) = col_row(start);
        let run: Vec<usize> = (0..6).map(|d| index(c, r + d).unwrap()).collect();
        // what happened under the bridge: a deck line's boxes replaced it, then the eraser took them away
        for &i in &run {
            let (x, y, z) = g.point(i);
            g.add_node(i, x, y, z, LANE_ROAD, None).unwrap();
            g.delete_node(i); // what the eraser leaves: plain road surface
        }
        assert!(run.iter().all(|&i| g.kind(i) == KIND_SURFACE));
        g.relink_walks();
        let damaged = b.clone();
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) };
        // only where the test says a deck is overhead
        let (none, n0, _) = g.restore_under(&factory, &mut |_, _, _| false);
        assert!(none.changes.is_empty() && n0 == 0);
        let (e, n, refused) = g.restore_under(&factory, &mut |_, _, _| true);
        assert_eq!((n, refused), (6, 0));
        assert!(b == factory, "not every byte is back");
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) };
        g.replay(&e, true);
        assert!(b == damaged, "undo is not byte-exact");
    }

    /// the player's own map (the Editor copy, read only): what H shows and what Fill gaps would do there. Prints; asserts only
    /// what must hold on any map
    #[test]
    fn fill_gaps_on_the_players_map() {
        let dir = std::path::Path::new(r"D:\Projects Overflow\City Racing Editor\Data");
        let Ok(mut b) = factory_routes(dir) else { return };
        let Ok(hdr) = std::fs::read(dir.join("World.hdr")) else { return };
        let Ok(pak) = std::fs::read(dir.join("World.pak")) else { return };
        let Some((s, o)) = crate::pak::find(&hdr, "Data/Landscape/AltitudeMap.dat") else { return };
        let land: Vec<f32> = pak[o as usize..(o + s) as usize].chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) };
        let s0 = g.route_stats();
        println!("player's map: {} boxes, {} touch groups (largest {}), {} linked groups, {} long links (longest {:.1} m), {} crossings, {} clashes, {} open ends",
            s0.boxes, s0.groups_touch, s0.largest_touch, s0.groups_linked, s0.long_links, s0.longest_m, s0.crossings, s0.clashes, s0.open_ends.len());
        let all: Vec<usize> = (0..CELLS).filter(|&i| g.kind(i) == KIND_ROAD).collect();
        let links = g.long_links(&all);
        for &(a, c) in &links {
            println!("  long link {:?} y {:.1} - {:?} y {:.1}: {:.1} m", col_row(a), g.point(a).1, col_row(c), g.point(c).1, g.plan_distance(a, c));
        }
        let before = b.clone();
        let g = unsafe { Grid::new(b.as_mut_ptr(), DISK_LINK_BASE) };
        // the ground only (no decks in a test): over a deck gap the ground is another level, so those cells stay out
        let (e, r) = g.fill_gaps(&links, &mut |_, _, _, end| end, &mut |x, z| crate::cam::sample(land.as_ptr(), x, z));
        let s1 = g.route_stats();
        println!("fill: {r:?}; after: {} touch groups, {} long links, {} clashes", s1.groups_touch, s1.long_links, s1.clashes);
        assert!(s1.clashes <= s0.clashes, "the fill made a level clash");
        assert!(s1.groups_touch <= s0.groups_touch);
        assert_eq!(g.audit().0, 0);
        g.replay(&e, true);
        assert!(b == before, "undo is not byte-exact");
        // the restore button's candidates anywhere on the map (in the game only those under a deck are taken)
        let Ok(factory) = factory_routes(std::path::Path::new(FACTORY_DATA)) else { return };
        let mut seen = Vec::new();
        let (e, n, refused) = g.restore_under(&factory, &mut |x, _, z| {
            seen.push(cell_of(x, z));
            true
        });
        println!("shipped pavement now plain road surface: {n} restorable, {refused} refused: {seen:?}");
        g.replay(&e, true);
        assert!(b == before, "undo of the restore is not byte-exact");
    }
}
