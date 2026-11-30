//! 2026-11-22: a LIVE echo scene (re-tools\echodump.py: the buildings the echo system uses round the camera, the camera,
//! the player's car) through the real Scene::geo - what echoes the player gets there and why not.
//!     ECHO_SCENE=<dump.txt> cargo test --release replay_echo_scene -- --ignored --nocapture
use crate::echo::*;

fn alt() -> Vec<f32> {
    let p = std::env::var("REPLAY_ALT").unwrap_or_else(|_| {
        r"D:\Projects Overflow\City Racing Work\investigations\drivelogs\altitude_RE_20261122.bin".into()
    });
    let raw = std::fs::read(p).expect("height map");
    raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

#[test]
#[ignore]
fn replay_echo_scene() {
    let path = std::env::var("ECHO_SCENE").unwrap_or_else(|_| {
        r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-audio\tunnel_scene.txt".into()
    });
    let text = std::fs::read_to_string(&path).expect("scene");
    let (mut l, mut s) = ([0.0f32; 3], [0.0f32; 3]);
    let mut boxes = Vec::new();
    for line in text.lines() {
        let f: Vec<f32> = line.split_whitespace().skip(1).map(|x| x.parse().unwrap()).collect();
        match line.chars().next() {
            Some('L') => l = [f[0], f[1], f[2]],
            Some('S') => s = [f[0], f[1], f[2]],
            Some('B') => boxes.push(Obb { c: [f[0], f[1], f[2]], ax: [[f[3], f[4], f[5]], [f[6], f[7], f[8]], [f[9], f[10], f[11]]],
                                          h: [f[12], f[13], f[14]], id: f[15] as u32 }),
            _ => {}
        }
    }
    let a = alt();
    let height = |x: f32, z: f32| -> f32 {
        let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.99);
        let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.99);
        let (c, r) = (fx as usize, fz as usize);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: usize, cc: usize| a[rr * 600 + cc];
        (at(r, c) * (1.0 - u) + at(r, c + 1) * u) * (1.0 - v) + (at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u) * v
    };
    let mut walls = [Plane::NONE; TERRAIN_RAYS];
    let nw = terrain_walls(l, &height, &mut walls);
    let scene = Scene { boxes: &boxes, walls: &walls[..nw], height: &height, tri: None };
    println!("listener ({:.1}, {:.1}, {:.1}), your car ({:.1}, {:.1}, {:.1}), {} buildings, {} hill faces",
             l[0], l[1], l[2], s[0], s[1], s[2], boxes.len(), nw);
    for (i, b) in boxes.iter().enumerate() {
        if b.contains(l) || b.contains(s) {
            println!("  box {i} ({:#x}): the listener is inside: {}, the car is inside: {}", b.id, b.contains(l), b.contains(s));
        }
    }
    // every face: would it reflect your car to your ears, and if not, why
    let (mut front, mut on_face, mut real) = (0, 0, 0);
    for (i, b) in boxes.iter().enumerate() {
        for face in 0..4 {
            let pl = b.wall(face, (i + 1) as u16);
            let ds = dot(sub(s, pl.p), pl.n);
            let dl = dot(sub(l, pl.p), pl.n);
            if ds >= 0.3 && dl >= 0.3 {
                front += 1;
                if let Some((_, path)) = reflection(s, l, &pl, &height) {
                    on_face += 1;
                    let d = len(sub(s, l));
                    if (path - d) / C_SOUND >= MIN_DELAY {
                        real += 1;
                    }
                }
            }
        }
    }
    println!("faces with your car AND ears in front of them: {front}; whose mirror point lands on the face: {on_face}; \
              at least {} ms late: {real}", MIN_DELAY * 1000.0);
    let g = scene.geo(s, l);
    println!("the echo system's answer: occluded {}, echo 1 {:?}, echo 2 {:?}", g.occluded,
             g.best[0].map(|(p, d)| (p.id, p.face, p.terrain, (d * 1000.0) as i32)),
             g.best[1].map(|(p, d)| (p.id, p.face, p.terrain, (d * 1000.0) as i32)));
}
