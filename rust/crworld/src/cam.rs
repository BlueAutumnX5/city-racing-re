//! From the mouse to the ground. The game's projection: 90 degrees vertically, horizontally aspect = w / h x 0.85
//! (0x00568300), see memory city-racing-widescreen-aspect-constant.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn norm(self) -> V3 {
        let l = self.dot(self).sqrt();
        if l > 1e-9 {
            self.mul(1.0 / l)
        } else {
            self
        }
    }
}

pub const ASPECT_K: f32 = 0.85;

#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub eye: V3,
    pub fwd: V3,
    pub right: V3,
    pub up: V3,
    pub tan_h: f32,
    pub tan_v: f32,
}

/// D3D's left-handed look-at: right = up x forward
pub fn view(eye: V3, aim: V3, up: V3, w: f32, h: f32) -> View {
    let fwd = aim.sub(eye).norm();
    let right = up.cross(fwd).norm();
    View { eye, fwd, right, up: fwd.cross(right), tan_h: w / h * ASPECT_K, tan_v: 1.0 }
}

impl View {
    /// the world direction through a client pixel
    pub fn ray(&self, mx: f32, my: f32, w: f32, h: f32) -> V3 {
        let nx = 2.0 * mx / w - 1.0;
        let ny = 1.0 - 2.0 * my / h;
        self.fwd.add(self.right.mul(nx * self.tan_h)).add(self.up.mul(ny * self.tan_v)).norm()
    }

    /// the client pixel of a world point, None behind the camera
    pub fn project(&self, p: V3, w: f32, h: f32) -> Option<(f32, f32)> {
        let d = p.sub(self.eye);
        let z = d.dot(self.fwd);
        if z < 0.1 {
            return None;
        }
        let nx = d.dot(self.right) / z / self.tan_h;
        let ny = d.dot(self.up) / z / self.tan_v;
        Some(((nx + 1.0) * 0.5 * w, (1.0 - ny) * 0.5 * h))
    }
}

/// An object's D3D world matrix: rows right, up, forward, position. Rigid, so a point's local coordinates are dot products.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub r: V3,
    pub u: V3,
    pub f: V3,
    pub t: V3,
}

impl Frame {
    pub fn to_world(&self, p: V3) -> V3 {
        self.r.mul(p.x).add(self.u.mul(p.y)).add(self.f.mul(p.z)).add(self.t)
    }
    pub fn point_in(&self, p: V3) -> V3 {
        let d = p.sub(self.t);
        v3(d.dot(self.r), d.dot(self.u), d.dot(self.f))
    }
    pub fn dir_in(&self, d: V3) -> V3 {
        v3(d.dot(self.r), d.dot(self.u), d.dot(self.f))
    }
}

/// where a ray enters a box, the slab test. Inside the box counts as a hit at 0.
pub fn ray_box(o: V3, d: V3, min: V3, max: V3) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::MAX);
    for (o, d, a, b) in [(o.x, d.x, min.x, max.x), (o.y, d.y, min.y, max.y), (o.z, d.z, min.z, max.z)] {
        if d.abs() < 1e-7 {
            if o < a || o > b {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((a - o) / d, (b - o) / d);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// Walk the ray until it goes under the surface, then refine. `surface` is the ground, or the water where that is higher.
pub fn hit_ground(eye: V3, dir: V3, reach: f32, surface: &mut dyn FnMut(f32, f32) -> f32) -> Option<V3> {
    if dir.y >= -0.002 {
        return None;
    }
    let step = 3.0;
    let mut t = 0.0;
    let mut last = 0.0;
    while t < reach {
        let p = eye.add(dir.mul(t));
        if p.y <= surface(p.x, p.z) {
            let (mut a, mut b) = (last, t);
            for _ in 0..12 {
                let m = (a + b) * 0.5;
                let q = eye.add(dir.mul(m));
                if q.y <= surface(q.x, q.z) {
                    b = m;
                } else {
                    a = m;
                }
            }
            return Some(eye.add(dir.mul(b)));
        }
        last = t;
        t += step;
    }
    None
}

/// height of the 600 x 600 float grid at a world point: vertices at x = -1200 + 4 col, z = 1200 - 4 row
pub fn sample(heights: *const f32, x: f32, z: f32) -> f32 {
    let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.999);
    let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.999);
    let (c, r) = (fx as usize, fz as usize);
    let (u, v) = (fx - c as f32, fz - r as f32);
    unsafe {
        let at = |rr: usize, cc: usize| heights.add(rr * 600 + cc).read_unaligned();
        let a = at(r, c) * (1.0 - u) + at(r, c + 1) * u;
        let b = at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u;
        a * (1.0 - v) + b * v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, e: f32) -> bool {
        (a - b).abs() < e
    }

    #[test]
    fn the_screen_centre_looks_straight_ahead() {
        let v = view(v3(0.0, 30.0, 0.0), v3(0.0, 30.0, 100.0), v3(0.0, 1.0, 0.0), 1920.0, 1080.0);
        let d = v.ray(960.0, 540.0, 1920.0, 1080.0);
        assert!(near(d.z, 1.0, 1e-5));
        assert_eq!(v.right, v3(1.0, 0.0, 0.0));
    }

    #[test]
    fn ninety_degrees_vertically() {
        let v = view(v3(0.0, 30.0, 0.0), v3(0.0, 30.0, 100.0), v3(0.0, 1.0, 0.0), 1920.0, 1080.0);
        let d = v.ray(960.0, 0.0, 1920.0, 1080.0);
        assert!(near(d.y, d.z, 1e-5));
    }

    #[test]
    fn ray_and_project_are_inverses() {
        let v = view(v3(10.0, 50.0, -30.0), v3(40.0, 10.0, 80.0), v3(0.0, 1.0, 0.0), 1920.0, 1080.0);
        for &(x, y) in &[(100.0, 100.0), (960.0, 540.0), (1800.0, 900.0)] {
            let p = v.eye.add(v.ray(x, y, 1920.0, 1080.0).mul(70.0));
            let (sx, sy) = v.project(p, 1920.0, 1080.0).unwrap();
            assert!(near(sx, x, 0.05) && near(sy, y, 0.05), "{sx} {sy}");
        }
    }

    #[test]
    fn hits_flat_ground_where_it_should() {
        let p = hit_ground(v3(0.0, 30.0, 0.0), v3(0.0, -1.0, 1.0).norm(), 500.0, &mut |_, _| 10.0).unwrap();
        assert!(near(p.y, 10.0, 0.01) && near(p.z, 20.0, 0.01), "{p:?}");
        assert!(hit_ground(v3(0.0, 30.0, 0.0), v3(0.0, 0.2, 1.0).norm(), 500.0, &mut |_, _| 10.0).is_none());
    }

    #[test]
    fn a_ray_finds_the_box_it_points_at() {
        let (a, b) = (v3(-1.0, 0.0, -1.0), v3(1.0, 4.0, 1.0));
        assert_eq!(ray_box(v3(0.0, 2.0, -11.0), v3(0.0, 0.0, 1.0), a, b), Some(10.0));
        assert_eq!(ray_box(v3(0.0, 2.0, 11.0), v3(0.0, 0.0, 1.0), a, b), None);
        assert_eq!(ray_box(v3(3.0, 2.0, -11.0), v3(0.0, 0.0, 1.0), a, b), None);
        assert_eq!(ray_box(v3(0.0, 2.0, 0.0), v3(1.0, 0.0, 0.0), a, b), Some(0.0));
    }

    #[test]
    fn a_turned_frame_goes_there_and_back() {
        let m = Frame { r: v3(0.0, 0.0, -1.0), u: v3(0.0, 1.0, 0.0), f: v3(1.0, 0.0, 0.0), t: v3(100.0, 5.0, 50.0) };
        let w = m.to_world(v3(2.0, 3.0, 4.0));
        assert_eq!(w, v3(104.0, 8.0, 48.0));
        assert_eq!(m.point_in(w), v3(2.0, 3.0, 4.0));
    }

    #[test]
    fn the_height_sampler_reads_vertices_exactly() {
        let mut h = vec![0f32; 360_000];
        h[300 * 600 + 300] = 5.0;
        assert!(near(sample(h.as_ptr(), 0.0, 0.0), 5.0, 1e-5));
        assert!(near(sample(h.as_ptr(), 2.0, 0.0), 2.5, 1e-5));
    }
}
