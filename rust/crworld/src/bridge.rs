//! Bridges. A bridge is an object whose mesh is the slot form of .msh: 16 u32 flags, 16 vertex counts, 16 triangle counts, 40 bytes of
//! bounds for each slot in use, then per slot vertices (32 bytes: position, normal, uv) and u16 triangles, then the marker table:
//! 16 u32 counts, then that many 12-byte points. Markers 8 are the corners of the two deck ends, at height 0. Markers 1 are lamps.
//! The object's position is therefore the middle of the first deck end, and the mesh runs along +z.
//! The game builds a bridge's collision from its mesh when the object is placed (0x004070c0: a Bullet triangle mesh with its own
//! tree), so a mesh stretched along z drives like the shipped one. Every shipped bridge's traffic line runs 0.2 m above its deck.

pub const ROUTE_LIFT: f32 = 0.2;
pub const SPAN_MIN: f32 = 25.0;
/// one stretched piece: the most. Past twice a shipped bridge the texture smears and the game's "near a bridge" ball (half the
/// length) grows with it, so the tool warns from SPAN_PLAIN on
pub const SPAN_MAX: f32 = 840.0;
pub const SPAN_PLAIN: f32 = 420.0;
/// a chain of pieces: the most, the same as the cursor's reach
pub const CHAIN_MAX: f32 = 1200.0;
pub const FOLDER: &str = "Data/Static/Bridges/Custom/";
/// the lowest a deck may run over the water
pub const WATER_CLEAR: f32 = 1.5;
const SAG_MIN: f32 = 0.05;
const BANK_CLEAR: f32 = 0.6;
const BANK_RUN: f32 = 10.0; // from a deck end, the room under the deck grows to BANK_CLEAR over this far
const BANK_BLEND: f32 = 8.0;
const SLOTS: usize = 16;
const SLOT_DRAWN: usize = 0;
const SLOT_COLLISION: usize = 12;
const FLAGS_AT: usize = 0;
const VERTS_AT: usize = 0x40;
const TRIS_AT: usize = 0x80;
const BOUNDS_AT: usize = 0xC0;
const BOUNDS: usize = 40;
const VERTEX: usize = 32;
const COUNTS: usize = 64;
const POINT: usize = 12;
const DECK_MARKS: usize = 8;
const STEP_M: f32 = 2.0;
const FLOOR_NY: f32 = 0.75;
const CLIMB: f32 = 0.5; // the steepest deck a shipped bridge has, as rise per metre
const CLIMB_SLACK: f32 = 0.3;
const SAME_LENGTH: f32 = 0.003;
const LOOK_M: f32 = 100.0;

/// the shipped bridges by look, shortest first. One style holds the lengths the developer made of it.
pub const STYLES: [(&str, &[&str]); 6] = [
    ("Type 1", &["Type-01/S055", "Type-01/S070", "Type-01/S160"]),
    ("Type 2", &["Type-02/S100", "Type-02/S130"]),
    ("Type 3", &["Type-03/S200"]),
    ("Type 4", &["Type-04/S090"]),
    ("Type 5", &["Type-05/S110_01", "Type-05/S120", "Type-05/S160_01", "Type-05/S160_02"]),
    ("Type 6", &["Type-06/S200"]),
];

fn u(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn f(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn put(b: &mut [u8], o: usize, v: f32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// where the parts of a slot-form mesh are
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    slots: Vec<(usize, usize, usize, usize)>, // vertices at, count, indices at, triangles
    bounds: usize,
    table: usize,
}

pub fn layout(b: &[u8]) -> Option<Layout> {
    if b.len() < BOUNDS_AT {
        return None;
    }
    let used: Vec<usize> = (0..SLOTS).filter(|&i| u(b, VERTS_AT + i * 4) != 0).collect();
    let bounds = used.len();
    let mut o = BOUNDS_AT + bounds * BOUNDS;
    let mut slots = Vec::new();
    for i in used {
        let (nv, nt) = (u(b, VERTS_AT + i * 4) as usize, u(b, TRIS_AT + i * 4) as usize);
        let at = o;
        o = o.checked_add(nv.checked_mul(VERTEX)?)?;
        let ix = o;
        o = o.checked_add(nt.checked_mul(6)?)?;
        if o > b.len() {
            return None;
        }
        slots.push((at, nv, ix, nt));
    }
    let table = o;
    if table + COUNTS > b.len() {
        return None;
    }
    let total: usize = (0..SLOTS).map(|k| u(b, table + k * 4) as usize).sum();
    if table + COUNTS + total * POINT != b.len() || u(b, FLAGS_AT) == 0 {
        return None;
    }
    Some(Layout { slots, bounds, table })
}

/// the marker points of one kind
fn marks(b: &[u8], l: &Layout, kind: usize) -> Vec<[f32; 3]> {
    let mut o = l.table + COUNTS;
    for k in 0..kind {
        o += u(b, l.table + k * 4) as usize * POINT;
    }
    (0..u(b, l.table + kind * 4) as usize).map(|i| [f(b, o + i * POINT), f(b, o + i * POINT + 4), f(b, o + i * POINT + 8)]).collect()
}

/// the deck along the middle of a bridge: height every STEP_M, in the mesh's own coordinates
#[derive(Clone, Debug, PartialEq)]
pub struct Deck {
    pub z0: f32,
    pub z1: f32,
    pub half: f32,
    y: Vec<f32>,
}

impl Deck {
    pub fn length(&self) -> f32 {
        self.z1 - self.z0
    }

    pub fn at(&self, z: f32) -> f32 {
        let t = ((z - self.z0) / (self.z1 - self.z0)).clamp(0.0, 1.0) * (self.y.len() - 1) as f32;
        let i = (t as usize).min(self.y.len() - 2);
        let w = t - i as f32;
        self.y[i] * (1.0 - w) + self.y[i + 1] * w
    }

    /// the same deck on a mesh stretched along z, with what hangs under the deck ends' level pulled up by `k`
    pub fn stretched(&self, s: f32, k: f32) -> Deck {
        Deck { z0: self.z0 * s, z1: self.z1 * s, half: self.half, y: self.y.iter().map(|&y| if y < 0.0 { y * k } else { y }).collect() }
    }

    /// Some shipped decks hang 6 m below their ends, which were on higher banks. From banks `ya` and `yb` such a deck may go under the
    /// water, so its sag is flattened just enough: how much of the sag to keep, 1 when it clears `floor` as it is.
    pub fn sag_kept(&self, ya: f32, yb: f32, floor: f32) -> f32 {
        let mut k: f32 = 1.0;
        for (i, &y) in self.y.iter().enumerate() {
            let t = i as f32 / (self.y.len() - 1) as f32;
            if y < 0.0 {
                k = k.min((ya + (yb - ya) * t - floor) / -y);
            }
        }
        k.clamp(SAG_MIN, 1.0)
    }
}

/// Where ground stands above a deck the bank is cut back, as under the shipped bridges: at a car's height the hill would show through
/// the deck, and a car on a bridge goes through ground. `local` gives (metres sideways of the axis, metres from the first end, deck
/// height), `ground` the height of a map point. Cells that `keep` protects stay. Returns (cell, old, new).
pub fn cut_bank(cells: &[(u32, f32, f32)], half: f32, length: f32, local: &dyn Fn(f32, f32) -> (f32, f32, f32), ground: &dyn Fn(u32) -> f32, keep: &dyn Fn(u32) -> bool) -> Vec<(u32, f32, f32)> {
    let mut out = Vec::new();
    for &(cell, x, z) in cells {
        if keep(cell) {
            continue;
        }
        let (side, along, deck) = local(x, z);
        if along < 0.0 || along > length {
            continue;
        }
        let beyond = (side.abs() - half).max(0.0);
        if beyond >= BANK_BLEND {
            continue;
        }
        let room = BANK_CLEAR * (along.min(length - along) / BANK_RUN).min(1.0);
        let limit = deck - room + beyond * beyond / BANK_BLEND;
        let old = ground(cell);
        if old > limit {
            out.push((cell, old, limit));
        }
    }
    out
}

/// every floor-like triangle over a point of the plan, as heights
fn floors(b: &[u8], l: &Layout, x: f32, z: f32, out: &mut Vec<f32>) {
    for &(at, nv, ix, nt) in &l.slots {
        let p = |i: u16| {
            let o = at + (i as usize).min(nv - 1) * VERTEX;
            [f(b, o), f(b, o + 4), f(b, o + 8)]
        };
        for t in 0..nt {
            let o = ix + t * 6;
            let (a, c, e) = (p(u16::from_le_bytes([b[o], b[o + 1]])), p(u16::from_le_bytes([b[o + 2], b[o + 3]])), p(u16::from_le_bytes([b[o + 4], b[o + 5]])));
            let d = (c[2] - e[2]) * (a[0] - e[0]) + (e[0] - c[0]) * (a[2] - e[2]);
            if d.abs() < 1e-6 {
                continue;
            }
            let v0 = ((c[2] - e[2]) * (x - e[0]) + (e[0] - c[0]) * (z - e[2])) / d;
            let v1 = ((e[2] - a[2]) * (x - e[0]) + (a[0] - e[0]) * (z - e[2])) / d;
            let v2 = 1.0 - v0 - v1;
            if v0 < -1e-4 || v1 < -1e-4 || v2 < -1e-4 {
                continue;
            }
            let (ux, uy, uz) = (c[0] - a[0], c[1] - a[1], c[2] - a[2]);
            let (wx, wy, wz) = (e[0] - a[0], e[1] - a[1], e[2] - a[2]);
            let n = [uy * wz - uz * wy, uz * wx - ux * wz, ux * wy - uy * wx];
            if n[1].abs() / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6) >= FLOOR_NY {
                out.push(v0 * a[1] + v1 * c[1] + v2 * e[1]);
            }
        }
    }
}

/// Read the deck off the mesh: from the first end, at each step the highest floor the road can have climbed to. Beams and towers
/// overhead are out of reach that way, and so are the girders under the deck, which are the lower floor.
pub fn deck(b: &[u8]) -> Option<Deck> {
    let l = layout(b)?;
    let m = marks(b, &l, DECK_MARKS);
    if m.len() < 4 {
        return None;
    }
    let z0 = m.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
    let z1 = m.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
    let half = m.iter().map(|p| p[0].abs()).fold(0.0, f32::max);
    let n = (((z1 - z0) / STEP_M).ceil() as usize).max(2);
    let dz = (z1 - z0) / n as f32;
    let mut y = Vec::with_capacity(n + 1);
    let mut last = 0.0;
    let mut hits = Vec::new();
    for i in 0..=n {
        let z = (z0 + dz * i as f32).clamp(z0 + 0.02, z1 - 0.02);
        hits.clear();
        floors(b, &l, 0.0, z, &mut hits);
        floors(b, &l, 1.0, z, &mut hits);
        let reach = CLIMB * dz + CLIMB_SLACK;
        if let Some(h) = hits.iter().copied().filter(|h| (h - last).abs() <= reach).reduce(f32::max) {
            last = h;
        }
        y.push(last);
    }
    Some(Deck { z0, z1, half, y })
}

/// the mesh stretched along z, and what is below the deck ends' level pulled up by `k`. Normals, bounds and markers follow.
pub fn stretch(b: &[u8], s: f32, k: f32) -> Option<Vec<u8>> {
    let l = layout(b)?;
    let mut o = b.to_vec();
    let low = |y: f32| if y < 0.0 { y * k } else { y };
    for &(at, nv, _, _) in &l.slots {
        for i in 0..nv {
            let v = at + i * VERTEX;
            put(&mut o, v + 4, low(f(b, v + 4)));
            put(&mut o, v + 8, f(b, v + 8) * s);
            let n = [f(b, v + 12), f(b, v + 16) / if f(b, v + 4) < 0.0 { k } else { 1.0 }, f(b, v + 20) / s];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            for (k, x) in n.iter().enumerate() {
                put(&mut o, v + 12 + k * 4, x / len);
            }
        }
    }
    for (i, &(at, nv, _, _)) in l.slots.iter().enumerate().take(l.bounds) {
        let g = BOUNDS_AT + i * BOUNDS;
        for q in [2, 5, 8] {
            put(&mut o, g + q * 4, f(b, g + q * 4) * s);
        }
        for q in [1, 4, 7] {
            put(&mut o, g + q * 4, low(f(b, g + q * 4)));
        }
        let c = [f(&o, g + 24), f(&o, g + 28), f(&o, g + 32)];
        let mut r2: f32 = 0.0;
        for j in 0..nv {
            let v = at + j * VERTEX;
            let d = [f(&o, v) - c[0], f(&o, v + 4) - c[1], f(&o, v + 8) - c[2]];
            r2 = r2.max(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
        }
        put(&mut o, g + 36, r2.sqrt());
    }
    let total: usize = (0..SLOTS).map(|k| u(b, l.table + k * 4) as usize).sum();
    for i in 0..total {
        let p = l.table + COUNTS + i * POINT;
        put(&mut o, p + 4, low(f(b, p + 4)));
        put(&mut o, p + 8, f(b, p + 8) * s);
    }
    Some(o)
}

/// The mesh scaled by s on its own x, y, z (the object gizmo's scaled copies). Positions and marker points x s, normals x 1/s
/// (the inverse transpose of a diagonal scale) renormalised, every slot's bounds (min, max, centre) x s and its radius measured
/// again. s of 1 on every axis gives the bytes back unchanged.
pub fn scale3(b: &[u8], s: [f32; 3]) -> Option<Vec<u8>> {
    let l = layout(b)?;
    if s == [1.0, 1.0, 1.0] {
        return Some(b.to_vec());
    }
    if s.iter().any(|&v| !(v > 0.0) || !v.is_finite()) {
        return None;
    }
    let mut o = b.to_vec();
    for &(at, nv, _, _) in &l.slots {
        for i in 0..nv {
            let v = at + i * VERTEX;
            let mut n = [0.0f32; 3];
            for k in 0..3 {
                put(&mut o, v + k * 4, f(b, v + k * 4) * s[k]);
                n[k] = f(b, v + 12 + k * 4) / s[k];
            }
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 1e-9 {
                for (k, x) in n.iter().enumerate() {
                    put(&mut o, v + 12 + k * 4, x / len);
                }
            }
        }
    }
    for (i, &(at, nv, _, _)) in l.slots.iter().enumerate().take(l.bounds) {
        let g = BOUNDS_AT + i * BOUNDS;
        for q in 0..9 {
            put(&mut o, g + q * 4, f(b, g + q * 4) * s[q % 3]);
        }
        let c = [f(&o, g + 24), f(&o, g + 28), f(&o, g + 32)];
        let mut r2: f32 = 0.0;
        for j in 0..nv {
            let v = at + j * VERTEX;
            let d = [f(&o, v) - c[0], f(&o, v + 4) - c[1], f(&o, v + 8) - c[2]];
            r2 = r2.max(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
        }
        put(&mut o, g + 36, r2.sqrt());
    }
    let total: usize = (0..SLOTS).map(|k| u(b, l.table + k * 4) as usize).sum();
    for i in 0..total {
        let p = l.table + COUNTS + i * POINT;
        for k in 0..3 {
            put(&mut o, p + k * 4, f(b, p + k * 4) * s[k]);
        }
    }
    Some(o)
}

/// a description with each "Add Mesh Data:" line's mesh (after its 4-digit weight) replaced, in order
pub fn describe_parts(text: &[u8], meshes: &[String]) -> Option<Vec<u8>> {
    let key = b"Add Mesh Data:";
    let mut o = Vec::new();
    let mut rest = text;
    for m in meshes {
        let at = rest.windows(key.len()).position(|w| w == key)?;
        let v = at + key.len() + rest[at + key.len()..].iter().position(|&c| c != b' ')?;
        // "0500 Data/..": keep the weight and its space
        let sp = v + rest[v..].iter().position(|&c| c == b' ')? + 1;
        let end = sp + rest[sp..].iter().position(|&c| c == b'\r' || c == b'\n')?;
        o.extend_from_slice(&rest[..sp]);
        o.extend_from_slice(m.as_bytes());
        rest = &rest[end..];
    }
    o.extend_from_slice(rest);
    Some(o)
}

/// the meshes of a description: the main one, then each additional part
pub fn meshes_of(text: &[u8]) -> Vec<String> {
    let t = String::from_utf8_lossy(text);
    let mut out: Vec<String> = t.lines().filter_map(|l| l.strip_prefix("Mesh File Name:")).map(|s| s.trim().to_string()).take(1).collect();
    for l in t.lines() {
        if let Some(r) = l.strip_prefix("Add Mesh Data:") {
            if let Some((_, m)) = r.trim().split_once(' ') {
                out.push(m.trim().to_string());
            }
        }
    }
    out
}

/// A slot-form mesh, no markers, from (position, normal, uv) + triangles. The slots have jobs: 0 is what is drawn and 12 is what the game
/// builds collision from (model +0x17c, +0x1bc, read by 0x004070c0), so the same mesh goes in both. No slot 11, no shadow volume.
pub fn solid(v: &[[f32; 8]], t: &[[u16; 3]]) -> Vec<u8> {
    let mut b = vec![0u8; BOUNDS_AT + BOUNDS * 2];
    for slot in [SLOT_DRAWN, SLOT_COLLISION] {
        b[FLAGS_AT + slot * 4] = 1;
        b[VERTS_AT + slot * 4..VERTS_AT + slot * 4 + 4].copy_from_slice(&(v.len() as u32).to_le_bytes());
        b[TRIS_AT + slot * 4..TRIS_AT + slot * 4 + 4].copy_from_slice(&(t.len() as u32).to_le_bytes());
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in v {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let c = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5];
    let r = v.iter().map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt()).fold(0.0, f32::max);
    for slot in 0..2 {
        for (k, x) in lo.iter().chain(&hi).chain(&c).chain(&[r]).enumerate() {
            put(&mut b, BOUNDS_AT + slot * BOUNDS + k * 4, *x);
        }
    }
    for _ in 0..2 {
        for p in v {
            for x in p {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        for i in t.iter().flatten() {
            b.extend_from_slice(&i.to_le_bytes());
        }
    }
    b.extend_from_slice(&[0; COUNTS]);
    b
}

fn set_line(text: &[u8], key: &[u8], value: &str) -> Option<Vec<u8>> {
    let at = text.windows(key.len()).position(|w| w == key)?;
    let v = at + key.len() + text[at + key.len()..].iter().position(|&c| c != b' ')?;
    let end = v + text[v..].iter().position(|&c| c == b'\r' || c == b'\n')?;
    let mut o = text[..v].to_vec();
    o.extend_from_slice(value.as_bytes());
    o.extend_from_slice(&text[end..]);
    Some(o)
}

/// a model description with another object type (the fence copy of a bridge: `GTYPE_STATIC`)
pub fn retype(text: &[u8], ty: &str) -> Option<Vec<u8>> {
    set_line(text, b"Object Type:", ty)
}

/// the object description of a stretched bridge: the shipped one with its mesh line changed
pub fn describe(text: &[u8], mesh: &str) -> Option<Vec<u8>> {
    set_line(text, b"Mesh File Name:", mesh)
}

/// the description of the road on water: a bridge to the game, wearing a road texture
pub fn describe_road(text: &[u8], mesh: &str, texture: &str) -> Option<Vec<u8>> {
    set_line(&describe(text, mesh)?, b"Main Texture:", texture)
}

/// which shipped length of a style needs the least stretching
pub fn nearest(lengths: &[f32], span: f32) -> usize {
    (0..lengths.len()).min_by(|&a, &b| (lengths[a] / span).ln().abs().total_cmp(&(lengths[b] / span).ln().abs())).unwrap_or(0)
}

/// A piece of a chain is never stretched past this: the look of a shipped bridge holds
pub const PIECE_STRETCH: f32 = 1.25;
pub const PIECE_SQUEEZE: f32 = 0.8;

/// A bridge as (which shipped length, how many pieces, the stretch of each). A span one shipped bridge covers within PIECE_STRETCH
/// stays that one bridge, exactly as before chains existed. A longer one is a chain of equal pieces (one mesh serves them all):
/// the fewest pieces that keep each within PIECE_STRETCH, in the length that then sits nearest its shipped size.
pub fn chain(lengths: &[f32], span: f32) -> (usize, usize, f32) {
    let one = nearest(lengths, span);
    if span / lengths[one] <= PIECE_STRETCH {
        return (one, 1, span / lengths[one]);
    }
    // the fewest pieces that keep every piece between PIECE_SQUEEZE and PIECE_STRETCH; among those the length nearest its own size
    let mut best: Option<(usize, usize, f32)> = None;
    for (i, &l) in lengths.iter().enumerate() {
        let n = (span / (l * PIECE_STRETCH)).ceil().max(1.0) as usize;
        let s = span / (n as f32 * l);
        if s < PIECE_SQUEEZE {
            continue;
        }
        let better = match best {
            None => true,
            Some((_, bn, bs)) => n < bn || (n == bn && s.ln().abs() < bs.ln().abs()),
        };
        if better {
            best = Some((i, n, s));
        }
    }
    // no length fits the band (a style with one length, just past it): whichever of one or two pieces is nearer its own size
    best.unwrap_or_else(|| {
        let l = lengths[one];
        let (s1, s2) = (span / l, span / (2.0 * l));
        if s2.ln().abs() < s1.ln().abs() { (one, 2, s2) } else { (one, 1, s1) }
    })
}

/// the two ends of piece `i` of `n` on the straight line from bank to bank
pub fn piece(a: [f32; 3], b: [f32; 3], i: usize, n: usize) -> ([f32; 3], [f32; 3]) {
    let at = |k: usize| {
        let t = k as f32 / n as f32;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
    };
    // the outer ends are the clicked points themselves, bit for bit
    (if i == 0 { a } else { at(i) }, if i + 1 == n { b } else { at(i + 1) })
}

/// a change this small is the shipped bridge itself
pub fn same_shape(s: f32, k: f32) -> bool {
    (s - 1.0).abs() < SAME_LENGTH && k >= 1.0
}

pub fn custom_stem(shipped: &str, span: f32, k: f32) -> String {
    let tidy: String = shipped.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("{FOLDER}{tidy}_{:05}_{:03}", (span * 10.0).round() as u32, (k * 100.0).round() as u32)
}

/// Pose of a bridge from deck end to deck end: (position, look-at point, stretch).
pub fn pose(a: [f32; 3], b: [f32; 3], d: &Deck) -> ([f32; 3], [f32; 3], f32) {
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
    let fw = [v[0] / len, v[1] / len, v[2] / len];
    let s = len / d.length();
    let back = d.z0 * s;
    let pos = [a[0] - fw[0] * back, a[1] - fw[1] * back, a[2] - fw[2] * back];
    (pos, [pos[0] + fw[0] * LOOK_M, pos[1] + fw[1] * LOOK_M, pos[2] + fw[2] * LOOK_M], s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{objfile, pak};

    // the factory files (read only): the player's Editor copy grows with every bridge they place, so counts are checked on shipped data
    const DATA: &str = crate::grid::FACTORY_DATA;

    fn world() -> Option<(Vec<u8>, Vec<u8>)> {
        Some((std::fs::read(format!(r"{DATA}\World.hdr")).ok()?, std::fs::read(format!(r"{DATA}\World.pak")).ok()?))
    }

    fn file(h: &[u8], p: &[u8], name: &str) -> Vec<u8> {
        let (s, o) = pak::find(h, name).unwrap_or_else(|| panic!("{name}"));
        p[o as usize..(o + s) as usize].to_vec()
    }

    fn mesh_names(h: &[u8]) -> Vec<String> {
        pak::index(h).iter().map(|r| String::from_utf8_lossy(&r.name).to_string()).filter(|n| n.starts_with("Data/Static/Bridges/") && n.ends_with(".msh")).collect()
    }

    #[test]
    fn every_shipped_bridge_parses_and_has_two_deck_ends() {
        let Some((h, p)) = world() else { return };
        let names = mesh_names(&h);
        assert_eq!(names.len(), 11);
        for n in names {
            let b = file(&h, &p, &n);
            let l = layout(&b).expect(&n);
            let m = marks(&b, &l, DECK_MARKS);
            assert!(m.len() == 4 || m.len() == 6, "{n}");
            let d = deck(&b).expect(&n);
            assert!(d.length() > 50.0 && d.half > 3.0 && d.half < 7.0, "{n} {d:?}");
            assert!(d.at(d.z0).abs() < 0.1 && d.at(d.z1).abs() < 3.0, "{n} ends at {} {}", d.at(d.z0), d.at(d.z1));
        }
    }

    /// the proof the deck reading is right: all 26 shipped bridges, against the heights of the traffic lines the developer generated
    #[test]
    fn the_deck_read_from_the_mesh_is_where_the_shipped_traffic_lines_run() {
        let Some((h, p)) = world() else { return };
        let (ho, po) = (std::fs::read(format!(r"{DATA}\Objects.hdr")).unwrap(), std::fs::read(format!(r"{DATA}\Objects.pak")).unwrap());
        let grid = file(&h, &p, "Data/Landscape/GlobalRoute.dat");
        let red: Vec<[f32; 3]> = grid.chunks(48).filter(|r| u(r, 0) == 3).map(|r| [f(r, 4), f(r, 8), f(r, 12)]).collect();
        let (mut cells, mut bad, mut bridges) = (0, 0, 0);
        for r in pak::index(&ho) {
            let name = String::from_utf8_lossy(&r.name).to_string();
            if !name.ends_with("StaticObjects.obj") {
                continue;
            }
            let t: Vec<u8> = po[r.off as usize..(r.off + r.size) as usize].iter().map(|b| b ^ 0x80).collect();
            for e in objfile::parse(&t).into_iter().filter(|e| e.name.contains("/Bridges/")) {
                bridges += 1;
                let desc: Vec<u8> = {
                    let (s, o) = pak::find(&ho, &e.name).unwrap();
                    po[o as usize..(o + s) as usize].iter().map(|b| b ^ 0x80).collect()
                };
                let text = String::from_utf8_lossy(&desc).to_string();
                let mesh = text.lines().find_map(|l| l.strip_prefix("Mesh File Name:")).unwrap().trim();
                let d = deck(&file(&h, &p, mesh)).unwrap();
                let v = [e.look[0] - e.pos[0], e.look[1] - e.pos[1], e.look[2] - e.pos[2]];
                let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                let fw = [v[0] / l, v[1] / l, v[2] / l];
                let side = (fw[0] * fw[0] + fw[2] * fw[2]).sqrt();
                let r = [fw[2] / side, 0.0, -fw[0] / side];
                let up = [fw[1] * r[2] - fw[2] * r[1], fw[2] * r[0] - fw[0] * r[2], fw[0] * r[1] - fw[1] * r[0]];
                for c in &red {
                    let q = [c[0] - e.pos[0], c[1] - e.pos[1], c[2] - e.pos[2]];
                    let dot = |a: &[f32; 3]| a[0] * q[0] + a[1] * q[1] + a[2] * q[2];
                    let (lz, lx, ly) = (dot(&fw), dot(&r), dot(&up));
                    if lz > d.z0 + 2.0 && lz < d.z1 - 2.0 && lx.abs() < d.half {
                        let off = ly - d.at(lz);
                        // a line that passes under the bridge is a different road
                        if off.abs() < 4.0 {
                            cells += 1;
                            bad += ((off - ROUTE_LIFT).abs() > 0.5) as u32;
                        }
                    }
                }
            }
        }
        assert_eq!(bridges, 26);
        assert!(cells > 500, "{cells}");
        // the 12 that miss are on two bridges whose shipped lines follow the ground under them: a quirk of the map, not of the deck
        assert!(bad <= 12, "{bad} of {cells} cells more than 0.5 m from deck + 0.2");
    }

    #[test]
    fn stretching_moves_only_what_it_should() {
        let Some((h, p)) = world() else { return };
        let b = file(&h, &p, "Data/Static/Bridges/Type-02/S100.msh");
        let o = stretch(&b, 1.5, 1.0).unwrap();
        assert_eq!(o.len(), b.len());
        let l = layout(&o).unwrap();
        assert_eq!(l, layout(&b).unwrap());
        let d = deck(&b).unwrap();
        let e = deck(&o).unwrap();
        assert!((e.length() - d.length() * 1.5).abs() < 0.01);
        // the lamps went with it, and the bounds cover the mesh
        assert!((marks(&o, &l, 1)[2][2] - marks(&b, &l, 1)[2][2] * 1.5).abs() < 0.001);
        let g = BOUNDS_AT;
        assert!((f(&o, g + 20) - f(&b, g + 20) * 1.5).abs() < 0.001 && f(&o, g + 36) > f(&b, g + 36));
        // a stretched deck has the shipped profile, spread out
        for t in [0.2, 0.5, 0.8] {
            let (z, y) = (d.z0 + d.length() * t, d.at(d.z0 + d.length() * t));
            assert!((e.at(z * 1.5) - y).abs() < 0.3, "{t}: {} {y}", e.at(z * 1.5));
        }
        assert!((d.stretched(1.5, 1.0).at(d.z1 * 1.5) - e.at(e.z1)).abs() < 0.3);
    }

    #[test]
    fn a_deck_that_would_go_under_the_water_is_flattened_just_enough() {
        let Some((h, p)) = world() else { return };
        let b = file(&h, &p, "Data/Static/Bridges/Type-01/S160.msh");
        let d = deck(&b).unwrap();
        // the crossing that went wrong: ends at 11.6, water 6.4, deck 6 m under its ends
        let k = d.sag_kept(11.6, 11.9, 6.4 + WATER_CLEAR);
        assert!(k < 0.75 && k > 0.5, "{k}");
        assert_eq!(d.sag_kept(30.0, 30.0, 7.9), 1.0);
        let e = deck(&stretch(&b, 0.8, k).unwrap()).unwrap();
        let low = (0..=40).map(|i| 11.6 + e.at(e.z0 + e.length() * i as f32 / 40.0)).fold(f32::MAX, f32::min);
        assert!(low >= 6.4 + WATER_CLEAR - 0.4, "lowest deck {low}");
        let same = d.stretched(1.0, k);
        assert!((same.at(d.z0 + d.length() * 0.5) - d.at(d.z0 + d.length() * 0.5) * k).abs() < 1e-3);
    }

    #[test]
    fn a_hill_under_a_deck_is_cut_and_a_low_bank_is_left_alone() {
        let cells: Vec<(u32, f32, f32)> = (0..60).flat_map(|r| (0..60).map(move |c| ((r * 60 + c) as u32, c as f32 * 4.0 - 120.0, r as f32 * 4.0 - 20.0))).collect();
        let hill = |c: u32| if c % 60 < 35 { 20.0 } else { 5.0 };
        let local = |x: f32, z: f32| (x, z, 12.0);
        let out = cut_bank(&cells, 5.0, 160.0, &local, &hill, &|_| false);
        assert!(!out.is_empty());
        assert!(out.iter().all(|e| e.1 == 20.0 && e.2 < 20.0), "only ever cuts");
        let under = out.iter().find(|e| e.0 == (20 * 60 + 30)).unwrap();
        assert!((under.2 - 11.4).abs() < 0.01, "{under:?}");
        // beyond the blend the hill stands
        assert!(!out.iter().any(|e| { let c = cells[e.0 as usize]; c.1.abs() > 13.0 }));
        // protected cells stay
        assert!(cut_bank(&cells, 5.0, 160.0, &local, &hill, &|_| true).is_empty());
    }

    #[test]
    fn a_solid_mesh_reads_back() {
        let v = [[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0], [4.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0], [0.0, 0.0, 9.0, 0.0, 1.0, 0.0, 0.0, 1.0]];
        let b = solid(&v, &[[0, 1, 2]]);
        let l = layout(&b).unwrap();
        assert_eq!(l.slots.len(), 2);
        assert_eq!((u(&b, 0), u(&b, SLOT_COLLISION * 4), u(&b, VERTS_AT + SLOT_COLLISION * 4), u(&b, TRIS_AT + SLOT_COLLISION * 4)), (1, 1, 3, 1));
        assert_eq!((f(&b, BOUNDS_AT + 20), f(&b, BOUNDS_AT + BOUNDS + 20)), (9.0, 9.0));
        assert!(deck(&b).is_none(), "it has no deck ends: the cursor does not treat it as a bridge");
    }

    #[test]
    fn the_description_changes_its_mesh_line_and_nothing_else() {
        let t = b"Object Class:  X\r\nMesh File Name:                 Data/Static/Bridges/Type-01/S070.msh\r\nMain Texture:   Y\r\n";
        let o = describe(t, "Data/Static/Bridges/Custom/A.msh").unwrap();
        assert_eq!(String::from_utf8(o).unwrap(), "Object Class:  X\r\nMesh File Name:                 Data/Static/Bridges/Custom/A.msh\r\nMain Texture:   Y\r\n");
        let o = describe_road(t, "M.msh", "T.bmp").unwrap();
        assert_eq!(String::from_utf8(o).unwrap(), "Object Class:  X\r\nMesh File Name:                 M.msh\r\nMain Texture:   T.bmp\r\n");
    }

    #[test]
    fn the_nearest_length_is_the_smallest_stretch() {
        let l = [60.0, 74.0, 157.0];
        assert_eq!(nearest(&l, 30.0), 0);
        assert_eq!(nearest(&l, 90.0), 1);
        assert_eq!(nearest(&l, 120.0), 2);
        assert_eq!(nearest(&l, 400.0), 2);
    }

    #[test]
    fn a_long_bridge_is_a_chain_of_equal_pieces_near_their_shipped_length() {
        let l = [60.0, 74.0, 157.0, 208.5];
        // short spans stay one piece, as before
        for span in [30.0, 90.0, 120.0, 200.0, 240.0] {
            let (i, n, s) = chain(&l, span);
            assert_eq!(n, 1, "{span}");
            assert_eq!(i, nearest(&l, span), "{span}");
            assert!((s - span / l[i]).abs() < 1e-6);
        }
        for span in [300.0f32, 420.0, 500.0, 777.0, 1000.0, 1200.0] {
            let (i, n, s) = chain(&l, span);
            assert!(n >= 2, "{span}: {n}");
            assert!((n as f32 * l[i] * s - span).abs() < 0.01, "{span}");
            assert!((0.8..=1.25).contains(&s), "{span}: pieces stretched {s}");
            println!("{span} m: {n} x {} m stretched {s:.3}", l[i]);
        }
        // one shipped length only: a chain once two pieces are nearer their size than one
        for span in [300.0f32, 420.0, 640.0, 1200.0] {
            let (_, n, s) = chain(&[208.5], span);
            assert!(n >= 2 && s <= PIECE_STRETCH + 1e-4 && s > 0.7, "{span}: {n} x {s}");
        }
        assert_eq!(chain(&[208.5], 260.0).1, 1);
    }

    #[test]
    fn chain_pieces_join_end_to_end_and_start_and_stop_on_the_banks() {
        let (a, b) = ([10.0, 12.0, 20.0], [910.0, 86.0, -480.0]);
        let n = 5;
        let d = Deck { z0: 0.25, z1: 208.75, half: 6.0, y: vec![0.0, 3.0, 6.0, 3.0, 0.0] };
        let mut last = a;
        let mut stretch = None;
        for i in 0..n {
            let (p, q) = piece(a, b, i, n);
            assert_eq!(p, last, "piece {i} starts where the one before ended");
            let (pos, look, s) = pose(p, q, &d);
            // every piece has the same stretch (one shared mesh) and the same heading
            assert!((s - *stretch.get_or_insert(s)).abs() < 1e-4);
            let fw = [(look[0] - pos[0]) / 100.0, (look[1] - pos[1]) / 100.0, (look[2] - pos[2]) / 100.0];
            for k in 0..3 {
                assert!((pos[k] + fw[k] * d.z0 * s - p[k]).abs() < 0.01);
                assert!((pos[k] + fw[k] * d.z1 * s - q[k]).abs() < 0.01);
            }
            last = q;
        }
        assert_eq!(last, b);
        assert_eq!(piece(a, b, 0, 1), (a, b));
    }

    #[test]
    fn every_scalable_shipped_model_scales_and_scales_back() {
        let Some((h, p)) = world() else { return };
        let (mut ok, mut refused) = (0, 0);
        let every: Vec<String> = pak::index(&h)
            .iter()
            .map(|r| String::from_utf8_lossy(&r.name).to_string())
            .filter(|n| n.starts_with("Data/Static/") && n.to_ascii_lowercase().ends_with(".msh") && !n.contains("/Custom/"))
            .collect();
        for name in every {
            let b = file(&h, &p, &name);
            if layout(&b).is_none() {
                refused += 1;
                continue;
            }
            assert_eq!(scale3(&b, [1.0, 1.0, 1.0]).unwrap(), b, "{name}: 100 % is the model itself");
            let big = scale3(&b, [2.0, 0.5, 1.5]).unwrap();
            assert_eq!(big.len(), b.len());
            let back = scale3(&big, [0.5, 2.0, 1.0 / 1.5]).unwrap();
            let l = layout(&b).unwrap();
            for &(at, nv, _, _) in &l.slots {
                for i in 0..nv {
                    let v = at + i * VERTEX;
                    for k in 0..6 {
                        let (x, y) = (f(&b, v + k * 4), f(&back, v + k * 4));
                        // a few shipped normals are NaN (Type-02/S130): they stay what they were
                        assert!((x.is_nan() && y.is_nan()) || (x - y).abs() <= 1e-3 * x.abs().max(1.0), "{name}: vertex {i} value {k}: {x} vs {y}");
                    }
                    let n = [f(&big, v + 12), f(&big, v + 16), f(&big, v + 20)];
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    assert!(len.is_nan() || len < 1e-6 || (len - 1.0).abs() < 1e-3, "{name}: normals stay unit");
                }
            }
            // the bounds (min, max, centre) scale with the mesh: shipped bounds are not always tight, so they are scaled, not rebuilt
            let s = [2.0f32, 0.5, 1.5];
            for i in 0..l.bounds {
                let g = BOUNDS_AT + i * BOUNDS;
                for q in 0..9 {
                    let (x, y) = (f(&b, g + q * 4) * s[q % 3], f(&big, g + q * 4));
                    assert!((x - y).abs() <= 1e-3 * x.abs().max(1.0), "{name}: bound {i}.{q}");
                }
            }
            ok += 1;
        }
        println!("{ok} shipped static meshes scale, {refused} are not slot form");
        // 2026-11-12: 71 of the 72 shipped static meshes (one LHouse has gaps between its slots and is refused with a message)
        assert!(ok >= 70 && refused <= 2, "{ok} scale, {refused} refused");
        assert!(scale3(&[0u8; 8], [2.0, 2.0, 2.0]).is_none());
    }

    #[test]
    fn a_description_gets_its_part_meshes_swapped_and_nothing_else() {
        let t = b"Mesh File Name:                 Data/A.msh
Additional Parts Num:           2
Add Mesh Data:                  0500 Data/A_P2.msh
Add Mesh Data:                  0020 Data/A_P3.msh
Engine Sound ID:                0
";
        assert_eq!(meshes_of(t), vec!["Data/A.msh", "Data/A_P2.msh", "Data/A_P3.msh"]);
        let o = describe_parts(&describe(t, "X.msh").unwrap(), &["X_P1.msh".into(), "X_P2.msh".into()]).unwrap();
        assert_eq!(
            String::from_utf8(o).unwrap(),
            "Mesh File Name:                 X.msh
Additional Parts Num:           2
Add Mesh Data:                  0500 X_P1.msh
Add Mesh Data:                  0020 X_P2.msh
Engine Sound ID:                0
"
        );
    }

    #[test]
    fn a_pose_puts_the_deck_ends_on_the_two_points() {
        let d = Deck { z0: 0.25, z1: 74.0, half: 5.0, y: vec![0.0, 0.0] };
        let (a, b) = ([10.0, 12.0, 20.0], [90.0, 15.0, 80.0]);
        let (pos, look, s) = pose(a, b, &d);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        assert!((s * d.length() - len).abs() < 0.001);
        let fw = [(look[0] - pos[0]) / 100.0, (look[1] - pos[1]) / 100.0, (look[2] - pos[2]) / 100.0];
        for k in 0..3 {
            assert!((pos[k] + fw[k] * d.z0 * s - a[k]).abs() < 0.001);
            assert!((pos[k] + fw[k] * d.z1 * s - b[k]).abs() < 0.001);
        }
    }

    #[test]
    fn custom_names_fit_the_fixed_width_list_and_differ_by_length() {
        let a = custom_stem("Type-05/S160_01", 123.4, 1.0);
        assert_eq!(a, "Data/Static/Bridges/Custom/Type_05_S160_01_01234_100");
        assert_ne!(a, custom_stem("Type-05/S160_01", 123.6, 1.0));
        assert_ne!(a, custom_stem("Type-05/S160_01", 123.4, 0.8));
    }
}
