//! 3D import (player 2026-11-27: "make it so we can import 3D objects"). A Wavefront .obj (with its .mtl and picture) becomes a game
//! model: the slot-form mesh bridge::solid writes (slot 0 drawn, slot 12 collision - the game builds the Bullet shape from it when the
//! object is placed), a description, and the picture. Pure: no game addresses here; objtool.rs does the files and the placing.
//!
//! Axes, measured on 60 shipped models (investigations\2026-11-27-overnight\winding.py): in the game's own coordinates every front
//! face winds so that cross(b - a, c - a) points AGAINST its normal (Direct3D, left-handed). A normal .obj (Blender, Sketchfab...) is
//! right-handed: the same face points WITH its normal. Negating z turns one into the other - winding, normals and handedness at once -
//! and Blender's default forward (-Z) becomes the game's forward (+Z, the object's look direction). Texture v counts from the bottom
//! in .obj, from the top in Direct3D: v -> 1 - v. A file our own exporter (assets.py) wrote is already in game coordinates: it is
//! taken as it is.

use std::collections::BTreeMap;

/// the most vertices one model may have (16-bit indices)
pub const MAX_VERTS: usize = 65_535;
/// the header line assets.py writes: such a file is in the game's own coordinates
const OURS: &str = "# exported from City Racing";

/// a model ready for bridge::solid: (position, normal, uv) per vertex and triangles, plus what was found on the way
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub verts: Vec<[f32; 8]>,
    pub tris: Vec<[u16; 3]>,
    /// the picture the first material names (map_Kd), as written in the .mtl
    pub texture: Option<String>,
    /// the .mtl files the .obj names
    pub mtllibs: Vec<String>,
    /// the box round it, in game coordinates (metres)
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// things worth saying (several pictures, faces left out, normals made...)
    pub notes: Vec<String>,
}

/// the materials of a .mtl: name -> its picture (map_Kd)
pub fn parse_mtl(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(n) = l.strip_prefix("newmtl") {
            cur = Some(n.trim().to_string());
        } else if let Some(rest) = l.strip_prefix("map_Kd") {
            // options may come first (-s 1 1 1 ...): the file is the last word; file names with spaces keep them
            let file = picture_of(rest.trim());
            if let (Some(c), false) = (&cur, file.is_empty()) {
                out.entry(c.clone()).or_insert(file);
            }
        }
    }
    out
}

/// the file of a map_Kd line: options (-name values) skipped
fn picture_of(rest: &str) -> String {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() && words[i].starts_with('-') {
        // -blendu on, -o u v w, -s u v w, -mm base gain, -bm mult, -clamp on, -imfchan r...: skip the option and its numbers / words
        i += 1;
        while i < words.len() && !words[i].starts_with('-') && (words[i].parse::<f32>().is_ok() || matches!(words[i], "on" | "off" | "r" | "g" | "b" | "m" | "l" | "z")) {
            i += 1;
        }
    }
    words[i.min(words.len())..].join(" ")
}

/// Read a .obj. `mtl` gives the materials of the .mtl files it names (parse_mtl of each, merged by the caller).
pub fn parse_obj(text: &str, mtl: &BTreeMap<String, String>) -> Result<Model, String> {
    let ours = text.lines().take(3).any(|l| l.starts_with(OURS));
    let (mut pos, mut uvs, mut nrm): (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[f32; 3]>) = (Vec::new(), Vec::new(), Vec::new());
    // corners: (position, uv, normal) indices, 0-based; usize::MAX = none
    let mut faces: Vec<[[usize; 3]; 3]> = Vec::new();
    let (mut mtllibs, mut used): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut cur_mtl: Option<String> = None;
    let mut skipped = 0usize;
    let num = |s: &str| s.parse::<f32>().map_err(|_| format!("not a number: {s}"));
    for (k, line) in text.lines().enumerate() {
        let l = line.trim();
        let mut w = l.split_whitespace();
        match w.next() {
            Some("v") => {
                let v: Vec<f32> = w.take(3).map(num).collect::<Result<_, _>>().map_err(|e| format!("line {}: {e}", k + 1))?;
                if v.len() < 3 {
                    return Err(format!("line {}: a vertex needs x y z", k + 1));
                }
                pos.push([v[0], v[1], v[2]]);
            }
            Some("vt") => {
                let v: Vec<f32> = w.take(2).map(num).collect::<Result<_, _>>().map_err(|e| format!("line {}: {e}", k + 1))?;
                uvs.push([v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)]);
            }
            Some("vn") => {
                let v: Vec<f32> = w.take(3).map(num).collect::<Result<_, _>>().map_err(|e| format!("line {}: {e}", k + 1))?;
                if v.len() < 3 {
                    return Err(format!("line {}: a normal needs x y z", k + 1));
                }
                nrm.push([v[0], v[1], v[2]]);
            }
            Some("f") => {
                let idx = |s: &str, n: usize| -> Result<usize, String> {
                    if s.is_empty() {
                        return Ok(usize::MAX);
                    }
                    let i: i64 = s.parse().map_err(|_| format!("line {}: bad index {s}", k + 1))?;
                    let r = if i > 0 { i - 1 } else { n as i64 + i };
                    if r < 0 || r as usize >= n {
                        return Err(format!("line {}: index {i} is out of range", k + 1));
                    }
                    Ok(r as usize)
                };
                let mut poly: Vec<[usize; 3]> = Vec::new();
                for c in w {
                    let mut p = c.split('/');
                    let a = idx(p.next().unwrap_or(""), pos.len())?;
                    if a == usize::MAX {
                        return Err(format!("line {}: a face corner without a vertex", k + 1));
                    }
                    let b = idx(p.next().unwrap_or(""), uvs.len())?;
                    let n = idx(p.next().unwrap_or(""), nrm.len())?;
                    poly.push([a, b, n]);
                }
                if poly.len() < 3 {
                    skipped += 1;
                    continue;
                }
                // a fan: polygons from modellers are convex as a rule
                for i in 1..poly.len() - 1 {
                    faces.push([poly[0], poly[i], poly[i + 1]]);
                }
                if let Some(m) = &cur_mtl {
                    if !used.contains(m) {
                        used.push(m.clone());
                    }
                }
            }
            Some("mtllib") => mtllibs.push(w.collect::<Vec<_>>().join(" ")),
            Some("usemtl") => cur_mtl = Some(w.collect::<Vec<_>>().join(" ")),
            _ => {}
        }
    }
    if faces.is_empty() {
        return Err("no faces in the file".into());
    }
    let mut notes = Vec::new();
    if skipped > 0 {
        notes.push(format!("{skipped} faces with fewer than 3 corners left out"));
    }
    // normals the file does not have: smooth ones from the faces, in the file's own coordinates (right-handed: counter-clockwise
    // seen from the front, so cross(b - a, c - a) is the way the face looks; in our own files it is the other way)
    let missing = faces.iter().flatten().any(|c| c[2] == usize::MAX);
    let mut made: Vec<[f32; 3]> = Vec::new();
    if missing {
        made = vec![[0.0; 3]; pos.len()];
        for f in &faces {
            let (a, b, c) = (pos[f[0][0]], pos[f[1][0]], pos[f[2][0]]);
            let (e1, e2) = (sub(b, a), sub(c, a));
            let mut g = cross(e1, e2);
            if ours {
                g = [-g[0], -g[1], -g[2]];
            }
            for corner in f {
                for (k, x) in g.iter().enumerate() {
                    made[corner[0]][k] += x;
                }
            }
        }
        notes.push("the file has no normals: smooth ones were made".into());
    }
    // one game vertex per (position, uv, normal) corner
    let mut verts: Vec<[f32; 8]> = Vec::new();
    let mut seen: BTreeMap<[usize; 3], u16> = BTreeMap::new();
    let mut tris: Vec<[u16; 3]> = Vec::with_capacity(faces.len());
    let mut degenerate = 0usize;
    for f in &faces {
        let mut t = [0u16; 3];
        for (k, c) in f.iter().enumerate() {
            let key = [c[0], c[1], if c[2] == usize::MAX { usize::MAX - 1 } else { c[2] }];
            let id = match seen.get(&key) {
                Some(&i) => i,
                None => {
                    if verts.len() >= MAX_VERTS {
                        return Err(format!("more than {MAX_VERTS} vertices: make the model lighter (decimate it) and import again"));
                    }
                    let p = pos[c[0]];
                    let uv = if c[1] == usize::MAX { [0.0, 0.0] } else { uvs[c[1]] };
                    let n = norm(if c[2] == usize::MAX { made[c[0]] } else { nrm[c[2]] });
                    let v = if ours {
                        [p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1]]
                    } else {
                        [p[0], p[1], -p[2], n[0], n[1], -n[2], uv[0], 1.0 - uv[1]]
                    };
                    verts.push(v);
                    seen.insert(key, (verts.len() - 1) as u16);
                    (verts.len() - 1) as u16
                }
            };
            t[k] = id;
        }
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            degenerate += 1;
            continue;
        }
        tris.push(t);
    }
    if degenerate > 0 {
        notes.push(format!("{degenerate} faces with two corners on one point left out"));
    }
    let texture = used.iter().chain(mtl.keys()).find_map(|m| mtl.get(m)).cloned();
    if used.iter().filter_map(|m| mtl.get(m)).collect::<std::collections::BTreeSet<_>>().len() > 1 {
        notes.push("several pictures: the game takes one per model, the first material's".into());
    }
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &verts {
        for k in 0..3 {
            min[k] = min[k].min(v[k]);
            max[k] = max[k].max(v[k]);
        }
    }
    Ok(Model { verts, tris, texture, mtllibs, min, max, notes })
}

/// a file stem the game's archives take (ASCII letters, digits, - and _), at most 40 characters
pub fn clean_stem(s: &str) -> String {
    let c: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
    if c.is_empty() { "model".into() } else { c }
}

/// FNV-1a over the bytes: an imported file's name carries it, so the same file imports once and a changed one gets its own name
pub fn tag(parts: &[&[u8]]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for p in parts {
        for &b in p.iter() {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
        h ^= 0xFF;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// where an imported model's files go: (description, mesh, picture as stored, picture as the description names it). Under
/// Data/Static/Custom/ so the World Apply layer (worldlayer.py, by prefix) carries the description and the mesh like scaled copies
pub fn names(stem: &str, h: u32) -> (String, String, String, String) {
    let base = format!("Data/Static/Custom/Imported~{}~{h:08X}", clean_stem(stem));
    // the game names pictures .bmp and finds the .jpg / .dds it has (Roads02.bmp -> Roads02.jpg); Direct3D reads them by content
    (format!("{base}.obj"), format!("{base}.msh"), format!("{base}.jpg"), format!("{base}.bmp"))
}

/// is this an imported model's description?
pub fn is_imported(name: &str) -> bool {
    name.starts_with("Data/Static/Custom/Imported~") && name.ends_with(".obj")
}

/// the picture formats Direct3D 9's loader reads
pub fn picture_ok(file: &str) -> bool {
    let l = file.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".bmp", ".tga", ".dds"].iter().any(|e| l.ends_with(e))
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 { [v[0] / l, v[1] / l, v[2] / l] } else { [0.0, 1.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a unit quad facing +Z in a right-handed .obj (as Blender writes a plane turned to face the viewer), counter-clockwise
    const QUAD: &str = "mtllib quad.mtl\no Quad\nv -1 0 0\nv 1 0 0\nv 1 2 0\nv -1 2 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\nusemtl Paint\nf 1/1/1 2/2/1 3/3/1 4/4/1\n";

    fn geo_vs_normal(m: &Model) -> Vec<f32> {
        m.tris
            .iter()
            .map(|t| {
                let p = |i: u16| [m.verts[i as usize][0], m.verts[i as usize][1], m.verts[i as usize][2]];
                let g = cross(sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0])));
                let n = [m.verts[t[0] as usize][3], m.verts[t[0] as usize][4], m.verts[t[0] as usize][5]];
                g[0] * n[0] + g[1] * n[1] + g[2] * n[2]
            })
            .collect()
    }

    #[test]
    fn a_blender_quad_comes_in_facing_the_game_way_with_its_picture_upright() {
        let mtl = parse_mtl("newmtl Paint\nKd 1 1 1\nmap_Kd -s 1 1 1 textures/brick wall.png\n");
        assert_eq!(mtl.get("Paint").map(String::as_str), Some("textures/brick wall.png"));
        let m = parse_obj(QUAD, &mtl).unwrap();
        assert_eq!((m.verts.len(), m.tris.len()), (4, 2));
        assert_eq!(m.texture.as_deref(), Some("textures/brick wall.png"));
        assert_eq!(m.mtllibs, vec!["quad.mtl".to_string()]);
        // z mirrored: the face that looked at the viewer (+Z in the file) looks along -Z now, its normal with it
        assert!(m.verts.iter().all(|v| v[2] == 0.0 && v[5] == -1.0));
        // and winds the way every shipped model does: the geometric normal AGAINST the stored one
        assert!(geo_vs_normal(&m).iter().all(|&d| d < 0.0), "{:?}", geo_vs_normal(&m));
        // the picture upright: the bottom corners (y 0) take v 1, the top ones v 0
        for v in &m.verts {
            assert_eq!(v[7], if v[1] == 0.0 { 1.0 } else { 0.0 });
        }
        assert_eq!((m.min, m.max), ([-1.0, 0.0, 0.0], [1.0, 2.0, 0.0]));
        assert!(m.notes.is_empty(), "{:?}", m.notes);
    }

    #[test]
    fn a_file_without_normals_gets_ones_that_look_the_way_its_faces_wind() {
        let text = "v 0 0 0\nv 1 0 0\nv 0 0 -1\nf 1 2 3\n"; // counter-clockwise seen from above: looks up
        let m = parse_obj(text, &BTreeMap::new()).unwrap();
        assert!(m.verts.iter().all(|v| (v[4] - 1.0).abs() < 1e-6), "{:?}", m.verts);
        assert!(geo_vs_normal(&m).iter().all(|&d| d < 0.0));
        assert!(m.notes.iter().any(|n| n.contains("no normals")));
    }

    #[test]
    fn our_own_exports_come_back_as_they_were() {
        let text = format!("{OURS} Data/Static/Decors/Lamps/Main01.msh\nv 1 2 3\nv 2 2 3\nv 1 3 3\nvn 0 0 1\nvt 0.25 0.75\nf 1/1/1 2/1/1 3/1/1\n");
        let m = parse_obj(&text, &BTreeMap::new()).unwrap();
        assert_eq!(m.verts[0], [1.0, 2.0, 3.0, 0.0, 0.0, 1.0, 0.25, 0.75]);
    }

    #[test]
    fn shared_corners_are_one_vertex_and_bad_files_say_why() {
        // two triangles sharing an edge, negative (relative) indices
        let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2\nf 1 3 4\n";
        let m = parse_obj(text, &BTreeMap::new()).unwrap();
        assert_eq!((m.verts.len(), m.tris.len()), (4, 2));
        assert!(parse_obj("v 0 0 0\n", &BTreeMap::new()).unwrap_err().contains("no faces"));
        assert!(parse_obj("v 0 0 0\nf 1 2 3\n", &BTreeMap::new()).unwrap_err().contains("out of range"));
        assert!(parse_obj("v 0 0 x\nf 1 1 1\n", &BTreeMap::new()).unwrap_err().contains("not a number"));
        // a face folded onto one point is left out and said
        let m = parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf 1 1 2\n", &BTreeMap::new()).unwrap();
        assert_eq!(m.tris.len(), 1);
        assert!(m.notes.iter().any(|n| n.contains("two corners")));
    }

    #[test]
    fn names_carry_the_stem_and_the_tag_and_fit_the_game() {
        let (o, m, p, d) = names("My House (v2).final", 0x0123ABCD);
        assert_eq!(o, "Data/Static/Custom/Imported~My_House__v2__final~0123ABCD.obj");
        assert_eq!(m, "Data/Static/Custom/Imported~My_House__v2__final~0123ABCD.msh");
        assert!(p.ends_with(".jpg") && d.ends_with(".bmp") && is_imported(&o) && !is_imported(&m));
        assert!(o.len() < 0xFF && names(&"x".repeat(300), 0).0.len() < 0xFF);
        assert_ne!(tag(&[b"a", b"b"]), tag(&[b"ab"]));
        assert!(picture_ok("a.PNG") && picture_ok("b.jpeg") && !picture_ok("c.psd"));
    }
}
