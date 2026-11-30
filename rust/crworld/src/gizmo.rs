//! The object gizmo's maths, pure: orientation from (forward, up) the way the game builds it, angles, axis handles, mouse drags
//! along an axis / round a ring / along a scale axis, snapping, and scaled copies of slot-form meshes.
//!
//! Engine facts (inv_gizmo, 2026-11-12): the game builds every object matrix with 0x00454df0(pos, look, up): forward =
//! normalize(look - pos) using all three coordinates, right = normalize(up x forward), up = forward x right. So turn and
//! pitch live in the look point; roll lives only in `up`, which the StaticObjects.obj loader forces to (0, 1, 0) unless the
//! `objup` extra reads an "Object up direction:" line. There is no scale anywhere and collision is shared per model, so a
//! scaled object is a scaled COPY of its model, saved like the stretched bridges.

use crate::cam::{v3, V3};

pub const WORLD_UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };
/// pitch never reaches straight up or down: the game's look-at maths collapses there (a zero cross product)
pub const PITCH_MAX: f32 = 89.5;
/// handles are this share of the distance to the camera long, so they keep one size on screen
pub const HANDLE_K: f32 = 0.12;
/// a handle is picked within this many pixels
pub const PICK_PX: f32 = 9.0;
pub const RING_SEGMENTS: usize = 48;
pub const SCALE_MIN: f32 = 0.05;
pub const SCALE_MAX: f32 = 20.0;
pub const SCALE_STEP: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Move,
    Rotate,
    Scale,
}

impl Default for Mode {
    fn default() -> Self {
        Mode::Move
    }
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Move => "Move",
            Mode::Rotate => "Rotate",
            Mode::Scale => "Scale",
        }
    }
}

/// An orthonormal frame in the game's convention: right = up x forward (D3D, left handed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    pub r: V3,
    pub u: V3,
    pub f: V3,
}

impl Basis {
    /// what 0x00454df0 makes of a forward and an up. None when they are parallel (the game would collapse the matrix).
    pub fn of(fwd: V3, up: V3) -> Option<Basis> {
        let f = fwd.norm();
        let r = up.cross(f);
        if f.dot(f) < 0.5 || r.dot(r) < 1e-8 {
            return None;
        }
        let r = r.norm();
        Some(Basis { r, u: f.cross(r).norm(), f })
    }

    pub fn axis(&self, k: usize) -> V3 {
        [self.r, self.u, self.f][k]
    }

    pub fn rotated(&self, axis: V3, deg: f32) -> Basis {
        let a = axis.norm();
        Basis { r: rotate(self.r, a, deg), u: rotate(self.u, a, deg), f: rotate(self.f, a, deg) }
    }

    /// (heading, pitch, roll) in degrees. Heading 0 = +Z, clockwise seen from above, as objfile::heading. Pitch up is positive.
    /// Roll: how far `u` is turned round `f` from the up a level object of that heading and pitch has.
    pub fn angles(&self) -> (f32, f32, f32) {
        let yaw = self.f.x.atan2(self.f.z).to_degrees().rem_euclid(360.0);
        let pitch = self.f.y.clamp(-1.0, 1.0).asin().to_degrees();
        let roll = match Basis::of(self.f, WORLD_UP) {
            Some(level) => {
                let (c, s) = (self.u.dot(level.u), self.u.dot(level.r));
                // positive roll turns the top towards the object's right
                s.atan2(c).to_degrees()
            }
            None => 0.0,
        };
        (yaw, pitch, roll)
    }

    /// the frame of (heading, pitch, roll), the inverse of angles()
    pub fn from_angles(yaw: f32, pitch: f32, roll: f32) -> Basis {
        let p = pitch.clamp(-PITCH_MAX, PITCH_MAX).to_radians();
        let y = yaw.to_radians();
        let f = v3(y.sin() * p.cos(), p.sin(), y.cos() * p.cos());
        let level = Basis::of(f, WORLD_UP).expect("pitch is clamped below 90");
        // turning u round f by +roll moves it towards r: rotate() turns towards f x v, which for v = u is -r, so negate
        level.rotated(f, -roll)
    }

    /// the same basis with the roll taken out: what an unpatched game makes of this forward on reload
    pub fn levelled(&self) -> Basis {
        let (y, p, _) = self.angles();
        Basis::from_angles(y, p, 0.0)
    }
}

/// Rodrigues: v turned `deg` round the unit axis `a`, right-handed in maths terms (towards a x v)
pub fn rotate(v: V3, a: V3, deg: f32) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    v.mul(c).add(a.cross(v).mul(s)).add(a.mul(a.dot(v) * (1.0 - c)))
}

/// t along the axis line (p + a t) nearest to the mouse ray (o + d s). None when the ray runs along the axis.
pub fn ray_axis(o: V3, d: V3, p: V3, a: V3) -> Option<f32> {
    let (a, d) = (a.norm(), d.norm());
    let w = p.sub(o);
    let b = a.dot(d);
    let den = 1.0 - b * b;
    if den < 1e-4 {
        return None;
    }
    // minimise |p + a t - o - d s|: t = (b (w.d) - (w.a)) / (1 - b^2)
    Some((b * w.dot(d) - w.dot(a)) / den)
}

/// where the ray meets the plane through p with normal n, in front of the eye
pub fn ray_plane(o: V3, d: V3, p: V3, n: V3) -> Option<V3> {
    let den = d.dot(n);
    if den.abs() < 1e-5 {
        return None;
    }
    let t = p.sub(o).dot(n) / den;
    (t > 0.0).then(|| o.add(d.mul(t)))
}

/// signed angle in degrees from `a` to `b` round `axis` (both projected into the plane)
pub fn angle_round(a: V3, b: V3, axis: V3) -> f32 {
    let n = axis.norm();
    let pa = a.sub(n.mul(a.dot(n)));
    let pb = b.sub(n.mul(b.dot(n)));
    n.dot(pa.cross(pb)).atan2(pa.dot(pb)).to_degrees()
}

pub fn snap(v: f32, step: f32) -> f32 {
    if step > 0.0 {
        (v / step).round() * step
    } else {
        v
    }
}

/// pixel distance from a point to a segment
pub fn seg_px(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-6 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    ((p.0 - a.0 - dx * t).powi(2) + (p.1 - a.1 - dy * t).powi(2)).sqrt()
}

/// the world polyline of a handle: an axis from the centre, or a ring round it
pub fn handle(mode: Mode, c: V3, b: &Basis, k: usize, len: f32) -> Vec<V3> {
    let a = b.axis(k);
    match mode {
        Mode::Move | Mode::Scale => vec![c, c.add(a.mul(len))],
        Mode::Rotate => {
            let (p, q) = (b.axis((k + 1) % 3), b.axis((k + 2) % 3));
            (0..=RING_SEGMENTS)
                .map(|i| {
                    let t = i as f32 / RING_SEGMENTS as f32 * core::f32::consts::TAU;
                    c.add(p.mul(t.cos() * len * 0.8)).add(q.mul(t.sin() * len * 0.8))
                })
                .collect()
        }
    }
}

/// the handle under the mouse: the nearest within PICK_PX of its projected polyline
pub fn pick(mouse: (f32, f32), lines: &[Vec<Option<(f32, f32)>>]) -> Option<usize> {
    let mut best = (PICK_PX, None);
    for (k, l) in lines.iter().enumerate() {
        for w in l.windows(2) {
            if let (Some(a), Some(b)) = (w[0], w[1]) {
                let d = seg_px(mouse, a, b);
                if d < best.0 {
                    best = (d, Some(k));
                }
            }
        }
    }
    best.1
}

// ---- scaled copies -------------------------------------------------------------------------------------------------------------

/// scale as whole percents, the unit copies are named and reused by
pub fn percents(s: [f32; 3]) -> [u32; 3] {
    s.map(|v| (v.clamp(SCALE_MIN, SCALE_MAX) * 100.0).round() as u32)
}

pub const CUSTOM: &str = "Data/Static/Custom/";

/// The name of a model scaled from `base` (a Data/Static/.. .obj name). The base stays readable in it, so the editor finds it
/// again next session: Data/Static/Custom/Decors~Lamps~Main01@100_150_100.obj. 100 % on every axis is the base itself.
pub fn scaled_name(base: &str, p: [u32; 3]) -> String {
    if p == [100, 100, 100] {
        return base.to_string();
    }
    let stem = base.strip_prefix("Data/Static/").unwrap_or(base);
    let stem = stem.strip_suffix(".obj").or_else(|| stem.strip_suffix(".OBJ")).unwrap_or(stem);
    format!("{CUSTOM}{}@{}_{}_{}.obj", stem.replace('/', "~"), p[0], p[1], p[2])
}

/// (base model, percents) of any object name; a plain model is itself at 100 %
pub fn parse_scaled(name: &str) -> (String, [u32; 3]) {
    let plain = (name.to_string(), [100, 100, 100]);
    let Some(rest) = name.strip_prefix(CUSTOM) else { return plain };
    let Some((stem, tail)) = rest.rsplit_once('@') else { return plain };
    let Some(nums) = tail.strip_suffix(".obj") else { return plain };
    let v: Vec<u32> = nums.split('_').filter_map(|s| s.parse().ok()).collect();
    if v.len() != 3 || stem.contains('@') {
        return plain;
    }
    (format!("Data/Static/{}.obj", stem.replace('~', "/")), [v[0], v[1], v[2]])
}

// ---- fences (player 2026-11-19 list item 7: bridges used as fences must not count as bridges) -----------------------------------
// A bridge's class is one text line of its model (`Object Type: GTYPE_BRIDGE`). The game keeps race billboards 60 m clear of
// every BRIDGE, slows the AI near one, and a car touching one ignores the terrain. A fence copy is the same model, the same mesh
// files, with that one line changed: Data/Static/Custom/<model>=fence.obj.

const FENCE_TAG: &str = "=fence";

/// the fence copy of a model (shipped or a scaled copy)
pub fn fence_name(name: &str) -> String {
    let stem = name.strip_suffix(".obj").or_else(|| name.strip_suffix(".OBJ")).unwrap_or(name);
    match stem.strip_prefix(CUSTOM) {
        Some(custom) => format!("{CUSTOM}{custom}{FENCE_TAG}.obj"),
        None => format!("{CUSTOM}{}{FENCE_TAG}.obj", stem.strip_prefix("Data/Static/").unwrap_or(stem).replace('/', "~")),
    }
}

pub fn is_fence(name: &str) -> bool {
    name.strip_suffix(".obj").is_some_and(|s| s.ends_with(FENCE_TAG))
}

/// the bridge a fence copy was made from
pub fn unfence(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".obj")?.strip_suffix(FENCE_TAG)?.strip_prefix(CUSTOM)?;
    if stem.contains('@') {
        Some(format!("{CUSTOM}{stem}.obj")) // a scaled copy stays one
    } else {
        Some(format!("Data/Static/{}.obj", stem.replace('~', "/")))
    }
}

/// the mesh file of a scaled copy, next to its description
pub fn scaled_mesh(obj: &str, part: usize) -> String {
    let stem = obj.strip_suffix(".obj").unwrap_or(obj);
    if part == 0 {
        format!("{stem}.msh")
    } else {
        format!("{stem}_P{part}.msh")
    }
}

/// A slot-form mesh scaled by s on its own x, y, z: positions, normals (inverse transpose, renormalised), every slot's
/// bounds (min, max, centre, radius) and every marker point (lamp lights, shop spots, deck ends). Slots 0 (drawn), 11 (shadow)
/// and 12 (collision) all follow, so drawing, the shadow and the game's collision shape agree. None: not a slot-form mesh.
pub fn scale_mesh(b: &[u8], s: [f32; 3]) -> Option<Vec<u8>> {
    crate::bridge::scale3(b, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        a.sub(b).dot(a.sub(b)) < 1e-6
    }

    #[test]
    fn a_basis_is_what_the_game_builds_and_angles_round_trip() {
        // the game: forward from the look point, right = up x forward, up = forward x right
        let b = Basis::of(v3(0.0, 0.0, 1.0), WORLD_UP).unwrap();
        assert!(close(b.r, v3(1.0, 0.0, 0.0)) && close(b.u, WORLD_UP));
        for &(y, p, r) in &[(0.0, 0.0, 0.0), (45.0, 10.0, 0.0), (300.0, -30.0, 20.0), (179.0, 60.0, -75.0), (90.0, 0.0, 180.0)] {
            let b = Basis::from_angles(y, p, r);
            let (y2, p2, r2) = b.angles();
            let dy = (y2 - y + 540.0).rem_euclid(360.0) - 180.0;
            let dr = (r2 - r + 540.0).rem_euclid(360.0) - 180.0;
            assert!(dy.abs() < 0.01 && (p2 - p).abs() < 0.01 && dr.abs() < 0.01, "{y} {p} {r} -> {y2} {p2} {r2}");
            // orthonormal and in the game's handedness
            assert!((b.r.dot(b.u)).abs() < 1e-5 && (b.u.dot(b.f)).abs() < 1e-5 && close(b.u.cross(b.f), b.r));
        }
        // heading agrees with objfile::heading for a level object
        let b = Basis::from_angles(30.0, 0.0, 0.0);
        let h = crate::objfile::heading([0.0; 3], [b.f.x * 100.0, 0.0, b.f.z * 100.0]);
        assert!((h - 30.0).abs() < 0.01);
        // pitch is clamped short of straight up, where the game's matrix would collapse
        assert!(Basis::from_angles(0.0, 95.0, 0.0).angles().1 <= PITCH_MAX + 1e-3);
        assert!(Basis::of(WORLD_UP, WORLD_UP).is_none());
    }

    #[test]
    fn positive_roll_tips_the_top_to_the_objects_right_and_levelled_takes_it_out() {
        let b = Basis::from_angles(0.0, 0.0, 30.0);
        assert!(b.u.x > 0.4, "{:?}", b.u); // forward +Z, right +X: the top leans to +X
        let l = b.levelled();
        assert!(close(l.u, WORLD_UP) && close(l.f, b.f));
    }

    #[test]
    fn dragging_along_an_axis_follows_the_mouse_ray() {
        // axis +X through the origin, eye up and back, ray aimed at (5, 0, 0)
        let o = v3(0.0, 10.0, -10.0);
        let d = v3(5.0, -10.0, 10.0).norm();
        let t = ray_axis(o, d, v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)).unwrap();
        assert!((t - 5.0).abs() < 1e-3, "{t}");
        assert!(ray_axis(o, v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)).is_none());
        let hit = ray_plane(o, d, v3(0.0, 0.0, 0.0), WORLD_UP).unwrap();
        assert!(close(hit, v3(5.0, 0.0, 0.0)));
        assert!(ray_plane(o, d.mul(-1.0), v3(0.0, 0.0, 0.0), WORLD_UP).is_none(), "behind the eye");
    }

    #[test]
    fn ring_angles_are_signed_and_snap() {
        let a = angle_round(v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), WORLD_UP);
        // round +Y from +X to +Z: maths-positive about +Y goes X -> -Z, so this is -90
        assert!((a + 90.0).abs() < 1e-3, "{a}");
        assert!((rotate(v3(1.0, 0.0, 0.0), WORLD_UP, a).sub(v3(0.0, 0.0, 1.0))).dot(v3(1.0, 1.0, 1.0)).abs() < 1e-4);
        assert_eq!(snap(17.0, 15.0), 15.0);
        assert_eq!(snap(23.0, 15.0), 30.0);
        assert_eq!(snap(0.37, 0.0), 0.37);
    }

    #[test]
    fn handles_pick_by_pixels() {
        let lines = vec![vec![Some((100.0, 100.0)), Some((200.0, 100.0))], vec![Some((100.0, 100.0)), Some((100.0, 0.0))], vec![None, Some((0.0, 0.0))]];
        assert_eq!(pick((150.0, 104.0), &lines), Some(0));
        assert_eq!(pick((97.0, 40.0), &lines), Some(1));
        assert_eq!(pick((150.0, 150.0), &lines), None);
        let ring = handle(Mode::Rotate, v3(0.0, 0.0, 0.0), &Basis::of(v3(0.0, 0.0, 1.0), WORLD_UP).unwrap(), 1, 10.0);
        assert_eq!(ring.len(), RING_SEGMENTS + 1);
        assert!(ring.iter().all(|p| p.y.abs() < 1e-5 && ((p.x * p.x + p.z * p.z).sqrt() - 8.0).abs() < 1e-3), "the Y ring lies flat");
    }

    #[test]
    fn fence_names_round_trip_for_shipped_and_scaled_bridges() {
        let scaled = "Data/Static/Custom/Bridges~Type-02~S130@100_100_21.obj";
        let f = fence_name(scaled);
        assert_eq!(f, "Data/Static/Custom/Bridges~Type-02~S130@100_100_21=fence.obj");
        assert!(is_fence(&f) && !is_fence(scaled));
        assert_eq!(unfence(&f).as_deref(), Some(scaled));
        let shipped = "Data/Static/Bridges/Type-02/S130.obj";
        let f = fence_name(shipped);
        assert_eq!(f, "Data/Static/Custom/Bridges~Type-02~S130=fence.obj");
        assert_eq!(unfence(&f).as_deref(), Some(shipped));
        assert_eq!(unfence(shipped), None);
        // a fence name fits the game's file names, and never reads as a scaled copy of something else
        assert!(f.len() < 0xFF);
        assert_eq!(parse_scaled(&fence_name(scaled)).0, fence_name(scaled));
    }

    #[test]
    fn scaled_names_round_trip_and_100_percent_is_the_model_itself() {
        let base = "Data/Static/Decors/Lamps/Main01.obj";
        let n = scaled_name(base, [100, 150, 100]);
        assert_eq!(n, "Data/Static/Custom/Decors~Lamps~Main01@100_150_100.obj");
        assert_eq!(parse_scaled(&n), (base.to_string(), [100, 150, 100]));
        assert_eq!(scaled_name(base, [100, 100, 100]), base);
        assert_eq!(parse_scaled(base), (base.to_string(), [100, 100, 100]));
        assert_eq!(parse_scaled("Data/Static/Bridges/Custom/Type_03_S200_04197_100.obj").1, [100, 100, 100]);
        assert_eq!(scaled_mesh(&n, 0), "Data/Static/Custom/Decors~Lamps~Main01@100_150_100.msh");
        assert_eq!(scaled_mesh(&n, 1), "Data/Static/Custom/Decors~Lamps~Main01@100_150_100_P1.msh");
        assert_eq!(percents([1.004, 0.5, 30.0]), [100, 50, 2000]);
        // the longest shipped model name still fits the game's 255-character file names
        assert!(scaled_name("Data/Static/Buildings/LHouses/01/MainLongName_Extra.obj", [2000, 2000, 2000]).len() < 0xFF);
    }
}
