//! walls.rs - the REAL walls for the sound (audio Stage 1, 2026-11-22). The player: "the tunnel road that we build using
//! buildings placed many times, I hear no echoes in there" - the echo system knew a building only as its box's 4 side
//! faces. The game's physics has every building as a triangle mesh (btBvhTriangleMeshShape, vtable 0x5805fc, made per
//! MODEL at 0x00407360 and shared by every copy of it; live 2026-11-22: ~240 buildings within 200 m use ~40 meshes).
//!
//! This module keeps a private copy of those meshes (each unique mesh once, in its own space, with its own BVH and its
//! flat FACES = coplanar triangle groups) and of where they stand (instances: an affine map each, a world box, and the
//! faces in world space). It answers the two questions of the echo pass: is the way a -> b blocked (any triangle), and
//! which faces can mirror a source to the ears (image sources on real faces: the reflection point must land on one of
//! the face's triangles). No heap (the game build is no_std): fixed static capacity.
//!
//! THREADS: only the game thread writes (add_mesh / instances / finish); the echo workers only read, and only while no
//! write happens - the glue rebuilds the snapshot only when every worker's mailbox is idle.

use crate::echo::{add, dot, fabs, mul, sub, V3};

/// unique meshes kept (the whole city has far fewer building models)
pub const MAX_MESHES: usize = 512;
/// their triangles, in BVH order (rays) and again in face order (reflection points)
pub const MAX_TRIS: usize = 49152;
pub const MAX_NODES: usize = 2 * MAX_TRIS;
pub const MAX_FACES: usize = 32768;
/// buildings placed round the listener
pub const MAX_INST: usize = 768;
/// faces of those, in world space
pub const MAX_WFACES: usize = 24576;
/// a mesh bigger than this is not copied (the caller falls back to its box)
pub const MAX_MESH_TRIS: usize = 4096;
/// a face smaller than this does not mirror sound (a sill, a ledge: smaller than the engine's wavelengths, ~0.3-3 m)
pub const MIN_FACE_AREA: f32 = 2.0;
/// coplanar: normals this close (cos) and planes this near (m)
const COPLANAR_COS: f32 = 0.9995;
const COPLANAR_D: f32 = 0.02;
/// a reflection point may sit this far outside a face's triangles (barycentric, relative)
const FACE_EPS: f32 = 0.002;

/// the CPU's own square root (SSE sqrtss: exact, one instruction; the game build is i686 with SSE2, the tests x64).
/// water::libm_sqrt (4 Newton divisions) made the face scan 3x slower (2026-11-22 cost breakdown)
#[inline]
pub fn sqrt(x: f32) -> f32 {
    let x = x.max(0.0);
    #[cfg(target_arch = "x86")]
    unsafe {
        use core::arch::x86::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
        _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x)))
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use core::arch::x86_64::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
        _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x)))
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    crate::water::libm_sqrt(x)
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn vmin(a: V3, b: V3) -> V3 {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]
}
fn vmax(a: V3, b: V3) -> V3 {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]
}
fn len(a: V3) -> f32 {
    sqrt(dot(a, a))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Tri {
    pub v0: V3,
    pub e1: V3,
    pub e2: V3,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub mn: V3,
    pub mx: V3,
    /// leaf: first triangle (mesh-relative), count > 0; inner: first child (mesh-relative), count 0, children c, c+1
    pub start: u32,
    pub count: u32,
}

/// a flat face of a mesh, in the mesh's space: plane n . x = d, its triangles ftris[tri0 .. tri0 + ntri] (absolute)
#[derive(Clone, Copy, Debug, Default)]
pub struct Face {
    pub n: V3,
    pub d: f32,
    pub tri0: u32,
    pub ntri: u32,
    pub area: f32,
    pub c: V3,
    pub r: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Mesh {
    /// who it is (the game's shape pointer) and a fingerprint of its data (an address the game frees and reuses
    /// for another model must not find the old copy)
    pub key: u32,
    pub fp: u32,
    pub tri0: u32,
    pub ntri: u32,
    pub node0: u32,
    pub face0: u32,
    pub nface: u32,
    pub mn: V3,
    pub mx: V3,
}

/// a placed mesh: world = o + A local (A's rows a[k]: world_k = o_k + a[k] . local), and back
#[derive(Clone, Copy, Debug, Default)]
pub struct Inst {
    pub mesh: u32,
    pub id: u32,
    pub a: [V3; 3],
    pub o: V3,
    pub inv: [V3; 3],
    pub mn: V3,
    pub mx: V3,
}

/// a face in the world: plane n . x = d, centre c and radius r (a sphere round its triangles), whose
#[derive(Clone, Copy, Debug, Default)]
pub struct WFace {
    pub n: V3,
    pub d: f32,
    pub c: V3,
    pub r: f32,
    pub inst: u16,
    /// the face within its mesh
    pub face: u16,
    /// distance of its sphere from the listener the snapshot was made for (sort key)
    pub key: f32,
}

pub struct Walls {
    pub tris: [Tri; MAX_TRIS],
    pub ftris: [Tri; MAX_TRIS],
    pub nodes: [Node; MAX_NODES],
    pub faces: [Face; MAX_FACES],
    pub meshes: [Mesh; MAX_MESHES],
    pub inst: [Inst; MAX_INST],
    pub wfaces: [WFace; MAX_WFACES],
    pub ntri: usize,
    pub nnode: usize,
    pub nface: usize,
    pub nmesh: usize,
    pub ninst: usize,
    pub nwface: usize,
    /// the TOP level: a tree over the placed meshes' world boxes (a ray visits only the buildings near it)
    pub top: [Node; 2 * MAX_INST],
    pub top_idx: [u16; MAX_INST],
    pub ntop: usize,
    /// build scratch (one mesh at a time)
    s_idx: [u32; MAX_MESH_TRIS],
    s_bb: [(V3, V3); MAX_MESH_TRIS],
    s_cen: [V3; MAX_MESH_TRIS],
    s_tri: [Tri; MAX_MESH_TRIS],
    s_face: [u32; MAX_MESH_TRIS],
    s_stack: [(u32, u32, u32); 128],
}

impl Walls {
    /// all zero = empty (valid: every field is plain numbers)
    pub const EMPTY: Walls = Walls {
        tris: [Tri { v0: [0.0; 3], e1: [0.0; 3], e2: [0.0; 3] }; MAX_TRIS],
        ftris: [Tri { v0: [0.0; 3], e1: [0.0; 3], e2: [0.0; 3] }; MAX_TRIS],
        nodes: [Node { mn: [0.0; 3], mx: [0.0; 3], start: 0, count: 0 }; MAX_NODES],
        faces: [Face { n: [0.0; 3], d: 0.0, tri0: 0, ntri: 0, area: 0.0, c: [0.0; 3], r: 0.0 }; MAX_FACES],
        meshes: [Mesh { key: 0, fp: 0, tri0: 0, ntri: 0, node0: 0, face0: 0, nface: 0, mn: [0.0; 3], mx: [0.0; 3] };
            MAX_MESHES],
        inst: [Inst { mesh: 0, id: 0, a: [[0.0; 3]; 3], o: [0.0; 3], inv: [[0.0; 3]; 3], mn: [0.0; 3], mx: [0.0; 3] };
            MAX_INST],
        wfaces: [WFace { n: [0.0; 3], d: 0.0, c: [0.0; 3], r: 0.0, inst: 0, face: 0, key: 0.0 }; MAX_WFACES],
        ntri: 0,
        nnode: 0,
        nface: 0,
        nmesh: 0,
        ninst: 0,
        nwface: 0,
        top: [Node { mn: [0.0; 3], mx: [0.0; 3], start: 0, count: 0 }; 2 * MAX_INST],
        top_idx: [0; MAX_INST],
        ntop: 0,
        s_idx: [0; MAX_MESH_TRIS],
        s_bb: [([0.0; 3], [0.0; 3]); MAX_MESH_TRIS],
        s_cen: [[0.0; 3]; MAX_MESH_TRIS],
        s_tri: [Tri { v0: [0.0; 3], e1: [0.0; 3], e2: [0.0; 3] }; MAX_MESH_TRIS],
        s_face: [0; MAX_MESH_TRIS],
        s_stack: [(0, 0, 0); 128],
    };

    /// forget every mesh (and so every instance)
    pub fn clear(&mut self) {
        self.ntri = 0;
        self.nnode = 0;
        self.nface = 0;
        self.nmesh = 0;
        self.ninst = 0;
        self.nwface = 0;
    }

    pub fn find_mesh(&self, key: u32, fp: u32) -> Option<usize> {
        self.meshes[..self.nmesh].iter().position(|m| m.key == key && m.fp == fp)
    }

    /// room for a mesh of `nt` triangles (else the caller clear()s the store and builds again)
    pub fn has_room(&self, nt: usize) -> bool {
        self.nmesh < MAX_MESHES && self.ntri + nt <= MAX_TRIS && self.nnode + 2 * nt <= MAX_NODES
            && self.nface + nt <= MAX_FACES
    }

    /// copy one mesh in: `nt` triangles, corner k of triangle t = vert(t, k) (mesh space). Builds its faces and BVH.
    /// None: too big, degenerate, or the store is full (the caller may clear() and start again).
    pub fn add_mesh(&mut self, key: u32, fp: u32, nt: usize, vert: &dyn Fn(usize, usize) -> V3) -> Option<usize> {
        if nt == 0 || nt > MAX_MESH_TRIS || self.nmesh >= MAX_MESHES || self.ntri + nt > MAX_TRIS
            || self.nnode + 2 * nt > MAX_NODES || self.nface + nt > MAX_FACES {
            return None;
        }
        // triangles (degenerate ones dropped)
        let mut n = 0usize;
        for t in 0..nt {
            let (a, b, c) = (vert(t, 0), vert(t, 1), vert(t, 2));
            let tri = Tri { v0: a, e1: sub(b, a), e2: sub(c, a) };
            if len(cross(tri.e1, tri.e2)) < 1e-6 {
                continue;
            }
            self.s_tri[n] = tri;
            n += 1;
        }
        if n == 0 {
            return None;
        }
        // faces: coplanar groups (normal and plane offset alike)
        let face0 = self.nface;
        let mut nface = 0usize;
        for t in 0..n {
            let tr = self.s_tri[t];
            let cr = cross(tr.e1, tr.e2);
            let area2 = len(cr);
            let nn = mul(cr, 1.0 / area2);
            let d = dot(nn, tr.v0);
            let mut found = usize::MAX;
            for f in 0..nface {
                let fc = &self.faces[face0 + f];
                if dot(fc.n, nn) > COPLANAR_COS && fabs(fc.d - d) < COPLANAR_D {
                    found = f;
                    break;
                }
            }
            if found == usize::MAX {
                found = nface;
                self.faces[face0 + found] = Face { n: nn, d, tri0: 0, ntri: 0, area: 0.0, c: [0.0; 3], r: 0.0 };
                nface += 1;
            }
            self.faces[face0 + found].ntri += 1;
            self.faces[face0 + found].area += 0.5 * area2;
            self.s_face[t] = found as u32;
        }
        // face-ordered triangles: counting sort by face
        let mut at = self.ntri as u32;
        for f in 0..nface {
            let fc = &mut self.faces[face0 + f];
            fc.tri0 = at;
            at += fc.ntri;
            fc.ntri = 0;
        }
        for t in 0..n {
            let f = face0 + self.s_face[t] as usize;
            let slot = (self.faces[f].tri0 + self.faces[f].ntri) as usize;
            self.ftris[slot] = self.s_tri[t];
            self.faces[f].ntri += 1;
        }
        // each face's sphere (centre of its corners' box, radius to the farthest corner)
        for f in 0..nface {
            let fc = self.faces[face0 + f];
            let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
            for k in fc.tri0..fc.tri0 + fc.ntri {
                let tr = self.ftris[k as usize];
                for p in [tr.v0, add(tr.v0, tr.e1), add(tr.v0, tr.e2)] {
                    mn = vmin(mn, p);
                    mx = vmax(mx, p);
                }
            }
            let c = mul(add(mn, mx), 0.5);
            let mut r = 0.0f32;
            for k in fc.tri0..fc.tri0 + fc.ntri {
                let tr = self.ftris[k as usize];
                for p in [tr.v0, add(tr.v0, tr.e1), add(tr.v0, tr.e2)] {
                    r = r.max(len(sub(p, c)));
                }
            }
            self.faces[face0 + f].c = c;
            self.faces[face0 + f].r = r;
        }
        // BVH (binned SAH) over the triangles
        let node0 = self.nnode;
        let used = self.build_bvh(n, node0);
        let tri0 = self.ntri;
        for k in 0..n {
            self.tris[tri0 + k] = self.s_tri[self.s_idx[k] as usize];
        }
        let (mn, mx) = (self.nodes[node0].mn, self.nodes[node0].mx);
        self.meshes[self.nmesh] = Mesh { key, fp, tri0: tri0 as u32, ntri: n as u32, node0: node0 as u32,
                                         face0: face0 as u32, nface: nface as u32, mn, mx };
        self.ntri += n;
        self.nnode += used;
        self.nface += nface;
        self.nmesh += 1;
        Some(self.nmesh - 1)
    }

    fn tri_bounds(t: &Tri) -> (V3, V3) {
        let (a, b, c) = (t.v0, add(t.v0, t.e1), add(t.v0, t.e2));
        (vmin(vmin(a, b), c), vmax(vmax(a, b), c))
    }

    fn area(mn: V3, mx: V3) -> f32 {
        let d = sub(mx, mn);
        if d[0] < 0.0 {
            return 0.0;
        }
        2.0 * (d[0] * d[1] + d[1] * d[2] + d[2] * d[0])
    }

    /// BVH over s_tri[..n] into nodes[node0..]; leaves index s_idx order (mesh-relative). Returns nodes used.
    fn build_bvh(&mut self, n: usize, node0: usize) -> usize {
        for i in 0..n {
            self.s_idx[i] = i as u32;
            self.s_bb[i] = Self::tri_bounds(&self.s_tri[i]);
            let (a, b) = self.s_bb[i];
            self.s_cen[i] = mul(add(a, b), 0.5);
        }
        let mut used = 1usize;
        let mut sp = 1usize;
        self.s_stack[0] = (0, 0, n as u32);
        while sp > 0 {
            sp -= 1;
            let (ni, s, e) = self.s_stack[sp];
            let (ni, s, e) = (ni as usize, s as usize, e as usize);
            let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
            let (mut cmn, mut cmx) = ([f32::MAX; 3], [f32::MIN; 3]);
            for &i in &self.s_idx[s..e] {
                let (a, b) = self.s_bb[i as usize];
                mn = vmin(mn, a);
                mx = vmax(mx, b);
                cmn = vmin(cmn, self.s_cen[i as usize]);
                cmx = vmax(cmx, self.s_cen[i as usize]);
            }
            let nd = &mut self.nodes[node0 + ni];
            nd.mn = mn;
            nd.mx = mx;
            let cnt = e - s;
            if cnt <= 4 || sp + 2 > self.s_stack.len() {
                nd.start = s as u32;
                nd.count = cnt as u32;
                continue;
            }
            const B: usize = 12;
            let mut best = (f32::MAX, 0usize, 0usize);
            for ax in 0..3 {
                let ext = cmx[ax] - cmn[ax];
                if ext <= 1e-6 {
                    continue;
                }
                let mut bmn = [[f32::MAX; 3]; B];
                let mut bmx = [[f32::MIN; 3]; B];
                let mut bc = [0usize; B];
                for &i in &self.s_idx[s..e] {
                    let bi = (((self.s_cen[i as usize][ax] - cmn[ax]) / ext * B as f32) as usize).min(B - 1);
                    let (a, c) = self.s_bb[i as usize];
                    bc[bi] += 1;
                    bmn[bi] = vmin(bmn[bi], a);
                    bmx[bi] = vmax(bmx[bi], c);
                }
                for split in 1..B {
                    let (mut lmn, mut lmx, mut ln) = ([f32::MAX; 3], [f32::MIN; 3], 0);
                    let (mut rmn, mut rmx, mut rn) = ([f32::MAX; 3], [f32::MIN; 3], 0);
                    for bi in 0..B {
                        if bc[bi] == 0 {
                            continue;
                        }
                        if bi < split {
                            ln += bc[bi];
                            lmn = vmin(lmn, bmn[bi]);
                            lmx = vmax(lmx, bmx[bi]);
                        } else {
                            rn += bc[bi];
                            rmn = vmin(rmn, bmn[bi]);
                            rmx = vmax(rmx, bmx[bi]);
                        }
                    }
                    if ln == 0 || rn == 0 {
                        continue;
                    }
                    let cost = Self::area(lmn, lmx) * ln as f32 + Self::area(rmn, rmx) * rn as f32;
                    if cost < best.0 {
                        best = (cost, ax, split);
                    }
                }
            }
            let mid = if best.0 < f32::MAX {
                let (ax, split) = (best.1, best.2);
                let ext = cmx[ax] - cmn[ax];
                let (mut i, mut j) = (s, e);
                while i < j {
                    let c = self.s_cen[self.s_idx[i] as usize][ax];
                    let bi = (((c - cmn[ax]) / ext * B as f32) as usize).min(B - 1);
                    if bi < split {
                        i += 1;
                    } else {
                        j -= 1;
                        self.s_idx.swap(i, j);
                    }
                }
                i
            } else {
                s + cnt / 2
            };
            let l = used;
            used += 2;
            let nd = &mut self.nodes[node0 + ni];
            nd.start = l as u32;
            nd.count = 0;
            self.s_stack[sp] = (l as u32, s as u32, mid as u32);
            self.s_stack[sp + 1] = (l as u32 + 1, mid as u32, e as u32);
            sp += 2;
        }
        used
    }

    /// start a new set of placed meshes (the faces go with them)
    pub fn begin(&mut self) {
        self.ninst = 0;
        self.nwface = 0;
    }

    /// place mesh `mesh` (world_k = o_k + a[k] . local); `id` = who it is (stable across snapshots). False: full, or
    /// the map is degenerate
    pub fn place(&mut self, mesh: usize, id: u32, a: [V3; 3], o: V3) -> bool {
        if self.ninst >= MAX_INST || mesh >= self.nmesh {
            return false;
        }
        let inv = match inverse(a) {
            Some(i) => i,
            None => return false,
        };
        let m = self.meshes[mesh];
        // world box: the 8 corners of the mesh box
        let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
        for k in 0..8 {
            let p = [if k & 1 == 0 { m.mn[0] } else { m.mx[0] }, if k & 2 == 0 { m.mn[1] } else { m.mx[1] },
                     if k & 4 == 0 { m.mn[2] } else { m.mx[2] }];
            let w = xform(&a, o, p);
            mn = vmin(mn, w);
            mx = vmax(mx, w);
        }
        let ii = self.ninst;
        self.inst[ii] = Inst { mesh: mesh as u32, id, a, o, inv, mn, mx };
        self.ninst += 1;
        // its faces in the world (big enough ones only: the rest still block, but do not mirror)
        let scale2 = fabs(det(a)).powf_23();
        for f in 0..m.nface as usize {
            let fc = self.faces[m.face0 as usize + f];
            if fc.area * scale2 < MIN_FACE_AREA || self.nwface >= MAX_WFACES {
                continue;
            }
            // normal: A^-T n; a point: A p + o
            let nw = [dot([inv[0][0], inv[1][0], inv[2][0]], fc.n), dot([inv[0][1], inv[1][1], inv[2][1]], fc.n),
                      dot([inv[0][2], inv[1][2], inv[2][2]], fc.n)];
            let nl = len(nw);
            if nl < 1e-9 {
                continue;
            }
            let nw = mul(nw, 1.0 / nl);
            let pw = xform(&a, o, mul(fc.n, fc.d));
            let cw = xform(&a, o, fc.c);
            let rw = fc.r * max_stretch(&a);
            self.wfaces[self.nwface] = WFace { n: nw, d: dot(nw, pw), c: cw, r: rw, inst: ii as u16, face: f as u16,
                                               key: 0.0 };
            self.nwface += 1;
        }
        true
    }

    /// the set is complete: faces sorted nearest the listener first (so the loudest candidates come early)
    pub fn finish(&mut self, l: V3) {
        for w in self.wfaces[..self.nwface].iter_mut() {
            w.key = (len(sub(w.c, l)) - w.r).max(0.0);
        }
        heapsort(&mut self.wfaces[..self.nwface]);
        self.build_top();
    }

    /// the top-level tree: median split on the longest axis of the boxes' centres, 2 per leaf
    fn build_top(&mut self) {
        let n = self.ninst;
        self.ntop = 0;
        if n == 0 {
            return;
        }
        for i in 0..n {
            self.top_idx[i] = i as u16;
        }
        let mut stack = [(0u32, 0u32, 0u32); 64];
        let mut sp = 1usize;
        stack[0] = (0, 0, n as u32);
        self.ntop = 1;
        while sp > 0 {
            sp -= 1;
            let (ni, s, e) = stack[sp];
            let (ni, s, e) = (ni as usize, s as usize, e as usize);
            let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
            let (mut cmn, mut cmx) = ([f32::MAX; 3], [f32::MIN; 3]);
            for &i in &self.top_idx[s..e] {
                let ins = &self.inst[i as usize];
                mn = vmin(mn, ins.mn);
                mx = vmax(mx, ins.mx);
                let c = mul(add(ins.mn, ins.mx), 0.5);
                cmn = vmin(cmn, c);
                cmx = vmax(cmx, c);
            }
            self.top[ni].mn = mn;
            self.top[ni].mx = mx;
            if e - s <= 2 || sp + 2 > stack.len() {
                self.top[ni].start = s as u32;
                self.top[ni].count = (e - s) as u32;
                continue;
            }
            let ext = sub(cmx, cmn);
            let ax = if ext[0] >= ext[1] && ext[0] >= ext[2] { 0 } else if ext[1] >= ext[2] { 1 } else { 2 };
            let mid_v = 0.5 * (cmn[ax] + cmx[ax]);
            let (mut i, mut j) = (s, e);
            while i < j {
                let ins = &self.inst[self.top_idx[i] as usize];
                if 0.5 * (ins.mn[ax] + ins.mx[ax]) < mid_v {
                    i += 1;
                } else {
                    j -= 1;
                    self.top_idx.swap(i, j);
                }
            }
            let mid = if i == s || i == e { s + (e - s) / 2 } else { i };
            let c = self.ntop;
            self.ntop += 2;
            self.top[ni].start = c as u32;
            self.top[ni].count = 0;
            stack[sp] = (c as u32, s as u32, mid as u32);
            stack[sp + 1] = (c as u32 + 1, mid as u32, e as u32);
            sp += 2;
        }
    }

    /// any triangle on the segment a -> b (its ends excluded)
    pub fn blocked(&self, a: V3, b: V3) -> bool {
        if self.ntop == 0 {
            return false;
        }
        let d = sub(b, a);
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut st = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let nd = &self.top[st[sp] as usize];
            if !slab(nd.mn, nd.mx, a, inv, 1.0) {
                continue;
            }
            if nd.count > 0 {
                for k in nd.start..nd.start + nd.count {
                    let ins = &self.inst[self.top_idx[k as usize] as usize];
                    if !seg_box(a, d, ins.mn, ins.mx) {
                        continue;
                    }
                    let la = mul3(&ins.inv, sub(a, ins.o));
                    let lb = mul3(&ins.inv, sub(b, ins.o));
                    if self.mesh_any(ins.mesh as usize, la, sub(lb, la)) {
                        return true;
                    }
                }
            } else if sp + 2 <= st.len() {
                st[sp] = nd.start;
                st[sp + 1] = nd.start + 1;
                sp += 2;
            }
        }
        false
    }

    /// the NEAREST triangle on the ray o + t d (0 < t < tmax, d need not be unit; t in d's units): (t, its world
    /// normal, unit, facing back along the ray). Stage 2 (reverb) casts its environment rays with this
    pub fn closest(&self, o: V3, d: V3, tmax: f32) -> Option<(f32, V3)> {
        if self.ntop == 0 {
            return None;
        }
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut best = tmax;
        let mut nrm = [0.0f32; 3];
        let mut found = false;
        let mut st = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let nd = &self.top[st[sp] as usize];
            if !slab(nd.mn, nd.mx, o, inv, best) {
                continue;
            }
            if nd.count > 0 {
                for k in nd.start..nd.start + nd.count {
                    let ins = &self.inst[self.top_idx[k as usize] as usize];
                    if !slab(ins.mn, ins.mx, o, inv, best) {
                        continue;
                    }
                    // affine: the same t along the mapped ray
                    let lo = mul3(&ins.inv, sub(o, ins.o));
                    let ld = mul3(&ins.inv, d);
                    if let Some((t, ln)) = self.mesh_closest(ins.mesh as usize, lo, ld, best) {
                        best = t;
                        // normal to the world: A^-T n
                        let i = &ins.inv;
                        let nw = [i[0][0] * ln[0] + i[1][0] * ln[1] + i[2][0] * ln[2],
                                  i[0][1] * ln[0] + i[1][1] * ln[1] + i[2][1] * ln[2],
                                  i[0][2] * ln[0] + i[1][2] * ln[1] + i[2][2] * ln[2]];
                        nrm = nw;
                        found = true;
                    }
                }
            } else if sp + 2 <= st.len() {
                st[sp] = nd.start;
                st[sp + 1] = nd.start + 1;
                sp += 2;
            }
        }
        if !found {
            return None;
        }
        let nl = len(nrm);
        if nl < 1e-12 {
            return None;
        }
        let mut n = mul(nrm, 1.0 / nl);
        if dot(n, d) > 0.0 {
            n = mul(n, -1.0);
        }
        Some((best, n))
    }

    /// the nearest triangle of `mesh` on o + t d, 1e-4 < t < tmax: (t, its normal in mesh space, not unit)
    fn mesh_closest(&self, mesh: usize, o: V3, d: V3, tmax: f32) -> Option<(f32, V3)> {
        let m = &self.meshes[mesh];
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut best = tmax;
        let mut hitn = None;
        let mut st = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let nd = &self.nodes[m.node0 as usize + st[sp] as usize];
            if !slab(nd.mn, nd.mx, o, inv, best) {
                continue;
            }
            if nd.count > 0 {
                for k in nd.start..nd.start + nd.count {
                    let tr = &self.tris[(m.tri0 + k) as usize];
                    if let Some(t) = hit_t(tr, o, d, best) {
                        best = t;
                        hitn = Some(cross(tr.e1, tr.e2));
                    }
                }
            } else if sp + 2 <= st.len() {
                st[sp] = nd.start;
                st[sp + 1] = nd.start + 1;
                sp += 2;
            }
        }
        hitn.map(|n| (best, n))
    }

    /// any triangle of `mesh` on o + t d, 1e-4 < t < 1 - 1e-4 (two-sided)
    fn mesh_any(&self, mesh: usize, o: V3, d: V3) -> bool {
        let m = &self.meshes[mesh];
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut st = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let nd = &self.nodes[m.node0 as usize + st[sp] as usize];
            if !slab(nd.mn, nd.mx, o, inv, 1.0) {
                continue;
            }
            if nd.count > 0 {
                for k in nd.start..nd.start + nd.count {
                    if hit(&self.tris[(m.tri0 + k) as usize], o, d) {
                        return true;
                    }
                }
            } else if sp + 2 <= st.len() {
                st[sp] = nd.start;
                st[sp + 1] = nd.start + 1;
                sp += 2;
            }
        }
        false
    }

    /// the reflection of s at l off world face `wf`, if it really happens: both on the same side (at least 0.3 m off
    /// it), the reflection point on one of its triangles. Returns (the face's normal facing them, a point on the face,
    /// the reflection point, the path length).
    pub fn reflect(&self, wf: &WFace, s: V3, l: V3) -> Option<(V3, V3, V3, f32)> {
        let (mut n, mut d) = (wf.n, wf.d);
        let (mut ds, mut dl) = (dot(n, s) - d, dot(n, l) - d);
        if ds < 0.0 && dl < 0.0 {
            n = mul(n, -1.0);
            d = -d;
            ds = -ds;
            dl = -dl;
        }
        if ds < 0.3 || dl < 0.3 {
            return None;
        }
        let si = sub(s, mul(n, 2.0 * ds));
        let r = add(l, mul(sub(si, l), dl / (dl + ds)));
        let rc = sub(r, wf.c);
        let rr = wf.r + 0.05;
        if dot(rc, rc) > rr * rr {
            return None;
        }
        let ins = &self.inst[wf.inst as usize];
        let rl = mul3(&ins.inv, sub(r, ins.o));
        let m = &self.meshes[ins.mesh as usize];
        let fc = &self.faces[m.face0 as usize + wf.face as usize];
        let mut on = false;
        for k in fc.tri0..fc.tri0 + fc.ntri {
            if inside(&self.ftris[k as usize], rl) {
                on = true;
                break;
            }
        }
        if !on {
            return None;
        }
        Some((n, mul(n, d), r, len(sub(si, l))))
    }
}

/// x.powf(2/3) without libm: exp(ln(x) 2/3) via the echo helpers
trait Pow23 {
    fn powf_23(self) -> f32;
}
impl Pow23 for f32 {
    fn powf_23(self) -> f32 {
        if self <= 0.0 {
            return 0.0;
        }
        let l = crate::echo::ln(self) * (2.0 / 3.0);
        if l <= 0.0 {
            crate::echo::exp_neg(-l)
        } else {
            1.0 / crate::echo::exp_neg(l)
        }
    }
}

fn det(a: [V3; 3]) -> f32 {
    dot(a[0], cross(a[1], a[2]))
}

/// the largest stretch of a (its rows' lengths bound it for the sizes here: buildings are rotated + scaled)
fn max_stretch(a: &[V3; 3]) -> f32 {
    let c = [[a[0][0], a[1][0], a[2][0]], [a[0][1], a[1][1], a[2][1]], [a[0][2], a[1][2], a[2][2]]];
    len(c[0]).max(len(c[1])).max(len(c[2]))
}

pub fn inverse(a: [V3; 3]) -> Option<[V3; 3]> {
    let dt = det(a);
    if fabs(dt) < 1e-9 {
        return None;
    }
    let k = 1.0 / dt;
    // rows of the inverse = columns of the cofactor matrix / det
    let c0 = cross(a[1], a[2]);
    let c1 = cross(a[2], a[0]);
    let c2 = cross(a[0], a[1]);
    Some([[c0[0] * k, c1[0] * k, c2[0] * k], [c0[1] * k, c1[1] * k, c2[1] * k], [c0[2] * k, c1[2] * k, c2[2] * k]])
}

pub fn mul3(m: &[V3; 3], v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

pub fn xform(a: &[V3; 3], o: V3, p: V3) -> V3 {
    add(o, mul3(a, p))
}

/// the segment a + t d (0 <= t <= 1) meets the box
fn seg_box(a: V3, d: V3, mn: V3, mx: V3) -> bool {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for k in 0..3 {
        if fabs(d[k]) < 1e-12 {
            if a[k] < mn[k] || a[k] > mx[k] {
                return false;
            }
            continue;
        }
        let (u, v) = ((mn[k] - a[k]) / d[k], (mx[k] - a[k]) / d[k]);
        let (u, v) = if u < v { (u, v) } else { (v, u) };
        t0 = t0.max(u);
        t1 = t1.min(v);
        if t0 > t1 {
            return false;
        }
    }
    true
}

#[inline]
fn slab(mn: V3, mx: V3, o: V3, inv: V3, tmax: f32) -> bool {
    let (mut t0, mut t1) = (0.0f32, tmax);
    for k in 0..3 {
        let a = (mn[k] - o[k]) * inv[k];
        let b = (mx[k] - o[k]) * inv[k];
        // NaN (0 x inf: the ray in the slab's plane) keeps the old bounds
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        if lo > t0 {
            t0 = lo;
        }
        if hi < t1 {
            t1 = hi;
        }
    }
    t0 <= t1
}

/// Moller-Trumbore, two-sided, 1e-4 < t < 1 - 1e-4 along d
#[inline]
fn hit(t: &Tri, o: V3, d: V3) -> bool {
    let p = cross(d, t.e2);
    let det = dot(t.e1, p);
    if fabs(det) < 1e-12 {
        return false;
    }
    let inv = 1.0 / det;
    let s = sub(o, t.v0);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, t.e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let tt = dot(t.e2, q) * inv;
    tt > 1e-4 && tt < 1.0 - 1e-4
}

/// Moller-Trumbore, two-sided: the hit's t if 1e-4 < t < tmax
#[inline]
fn hit_t(t: &Tri, o: V3, d: V3, tmax: f32) -> Option<f32> {
    let p = cross(d, t.e2);
    let det = dot(t.e1, p);
    if fabs(det) < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, t.v0);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, t.e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let tt = dot(t.e2, q) * inv;
    if tt > 1e-4 && tt < tmax { Some(tt) } else { None }
}

/// p (on the triangle's plane) inside the triangle (barycentric, a hair of slack)
fn inside(t: &Tri, p: V3) -> bool {
    let w = sub(p, t.v0);
    let (d00, d01, d11) = (dot(t.e1, t.e1), dot(t.e1, t.e2), dot(t.e2, t.e2));
    let (d20, d21) = (dot(w, t.e1), dot(w, t.e2));
    let den = d00 * d11 - d01 * d01;
    if fabs(den) < 1e-12 {
        return false;
    }
    let u = (d11 * d20 - d01 * d21) / den;
    let v = (d00 * d21 - d01 * d20) / den;
    u >= -FACE_EPS && v >= -FACE_EPS && u + v <= 1.0 + FACE_EPS
}

/// sort by key, nearest first (no allocation, no recursion)
fn heapsort(a: &mut [WFace]) {
    let n = a.len();
    let sift = |a: &mut [WFace], mut i: usize, n: usize| loop {
        let (l, r) = (2 * i + 1, 2 * i + 2);
        let mut m = i;
        if l < n && a[l].key > a[m].key {
            m = l;
        }
        if r < n && a[r].key > a[m].key {
            m = r;
        }
        if m == i {
            break;
        }
        a.swap(i, m);
        i = m;
    };
    for i in (0..n / 2).rev() {
        sift(a, i, n);
    }
    for end in (1..n).rev() {
        a.swap(0, end);
        sift(a, 0, end);
    }
}
