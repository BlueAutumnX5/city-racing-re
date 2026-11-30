//! walls.rs tests (audio Stage 1, 2026-11-22): real triangles instead of boxes. Constructed scenes with known answers,
//! then the two REAL scenes read live from the player's game (re-tools\meshdump.py: the city, the player's tunnel).
use crate::echo::*;
use crate::walls::*;

fn new_walls() -> Box<Walls> {
    // every field is plain numbers: all zero = empty
    unsafe { Box::<Walls>::new_zeroed().assume_init() }
}

fn flat(_x: f32, _z: f32) -> f32 {
    -100.0
}

/// a quad a b c d (as two triangles) into a triangle list
fn quad(t: &mut Vec<[V3; 3]>, a: V3, b: V3, c: V3, d: V3) {
    t.push([a, b, c]);
    t.push([a, c, d]);
}

/// an axis box's 6 faces (12 triangles), min corner mn, max mx
fn boxmesh(mn: V3, mx: V3) -> Vec<[V3; 3]> {
    let mut t = Vec::new();
    let p = |x: usize, y: usize, z: usize| [if x == 0 { mn[0] } else { mx[0] }, if y == 0 { mn[1] } else { mx[1] },
                                            if z == 0 { mn[2] } else { mx[2] }];
    quad(&mut t, p(0, 0, 0), p(1, 0, 0), p(1, 1, 0), p(0, 1, 0));
    quad(&mut t, p(0, 0, 1), p(0, 1, 1), p(1, 1, 1), p(1, 0, 1));
    quad(&mut t, p(0, 0, 0), p(0, 1, 0), p(0, 1, 1), p(0, 0, 1));
    quad(&mut t, p(1, 0, 0), p(1, 0, 1), p(1, 1, 1), p(1, 1, 0));
    quad(&mut t, p(0, 0, 0), p(0, 0, 1), p(1, 0, 1), p(1, 0, 0));
    quad(&mut t, p(0, 1, 0), p(1, 1, 0), p(1, 1, 1), p(0, 1, 1));
    t
}

fn add(w: &mut Walls, key: u32, tris: &[[V3; 3]]) -> usize {
    w.add_mesh(key, 0, tris.len(), &|t, k| tris[t][k]).expect("mesh")
}

const ID: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn near(a: f32, b: f32, e: f32) -> bool {
    (a - b).abs() <= e
}

#[test]
fn placements_round_trip_rotated_and_scaled() {
    // 30 deg about y, scaled 2 x 1 x 0.5 (world_k = o_k + a[k] . local)
    let (c, s) = (0.866_025_4f32, 0.5f32);
    let a = [[2.0 * c, 0.0, 0.5 * s], [0.0, 1.0, 0.0], [-2.0 * s, 0.0, 0.5 * c]];
    let inv = inverse(a).unwrap();
    for p in [[1.0f32, 2.0, 3.0], [-4.0, 0.5, 7.0], [0.0, 0.0, 0.0]] {
        let o = [10.0, 5.0, -3.0];
        let w = xform(&a, o, p);
        let back = mul3(&inv, sub(w, o));
        assert!((0..3).all(|k| near(back[k], p[k], 1e-4)), "{p:?} -> {w:?} -> {back:?}");
    }
    assert!(inverse([[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]]).is_none(), "flat map refused");
}

#[test]
fn a_box_mesh_has_six_faces_and_its_bvh_finds_every_side() {
    let mut w = new_walls();
    let m = add(&mut w, 1, &boxmesh([-5.0, 0.0, -3.0], [5.0, 8.0, 3.0]));
    assert_eq!(w.meshes[m].nface, 6, "12 triangles, 6 flat faces");
    w.begin();
    assert!(w.place(m, 77, ID, [0.0; 3]));
    w.finish([0.0, 2.0, 20.0]);
    assert_eq!(w.nwface, 6, "every face is big enough to mirror");
    // through it along every axis: blocked; beside it: clear
    assert!(w.blocked([-20.0, 2.0, 0.0], [20.0, 2.0, 0.0]));
    assert!(w.blocked([0.0, 2.0, -20.0], [0.0, 2.0, 20.0]));
    assert!(w.blocked([0.0, 20.0, 0.0], [0.0, -20.0, 0.0]));
    assert!(!w.blocked([-20.0, 2.0, 4.0], [20.0, 2.0, 4.0]), "past its side");
    assert!(!w.blocked([-20.0, 9.0, 0.0], [20.0, 9.0, 0.0]), "over its roof");
    assert!(!w.blocked([0.0, 2.0, 20.0], [0.0, 2.0, 3.5]), "stops short of it");
}

#[test]
fn a_real_wall_echoes_like_the_old_box_beside_the_road() {
    // a building 4..10 m to the right of a road along z, 40 m long, 12 m high; car and ears on the road
    let bx = Obb { c: [7.0, 6.0, 0.0], ax: ID, h: [3.0, 6.0, 20.0], id: 5 };
    let (s, l) = ([0.0, 1.0, -8.0], [0.0, 1.5, 6.0]);
    let old = Scene { boxes: &[bx], walls: &[], height: &flat, tri: None }.geo(s, l);
    let mut w = new_walls();
    let m = add(&mut w, 1, &boxmesh([4.0, 0.0, -20.0], [10.0, 12.0, 20.0]));
    w.begin();
    w.place(m, 5, ID, [0.0; 3]);
    w.finish(l);
    let new = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(&w) }.geo(s, l);
    assert!(!old.occluded && !new.occluded);
    let (o, nw) = (old.best[0].expect("box echo"), new.best[0].expect("mesh echo"));
    assert!(near(o.1, nw.1, 1e-5), "same delay: box {} vs mesh {}", o.1, nw.1);
    assert!(near(nw.0.n[0], -1.0, 1e-5), "the face towards the road, normal {:?}", nw.0.n);
    // the wall at x = 4: image of s at x = 8 -> path = |(8, 1, -8) - (0, 1.5, 6)|
    let path = len(sub([8.0, 1.0, -8.0], l));
    assert!(near(nw.1, (path - len(sub(s, l))) / C_SOUND, 1e-6));
}

/// a tunnel 7 m wide (x -3.5..3.5), 4.5 m high (floor 0), 60 m long (z -30..30): its inner faces only (walls + roof)
fn tunnel(w: &mut Walls) -> usize {
    let mut t = Vec::new();
    let (x0, x1, y1, z0, z1) = (-3.5f32, 3.5f32, 4.5f32, -30.0f32, 30.0f32);
    quad(&mut t, [x0, 0.0, z0], [x0, 0.0, z1], [x0, y1, z1], [x0, y1, z0]); // left wall
    quad(&mut t, [x1, 0.0, z0], [x1, y1, z0], [x1, y1, z1], [x1, 0.0, z1]); // right wall
    quad(&mut t, [x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]); // roof
    add(w, 9, &t)
}

#[test]
fn inside_a_tunnel_the_roof_and_both_walls_echo() {
    let mut w = new_walls();
    let m = tunnel(&mut w);
    w.begin();
    w.place(m, 42, ID, [0.0; 3]);
    let (s, l) = ([1.0, 0.8, -12.0], [0.0, 1.6, 0.0]);
    w.finish(l);
    let sc = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(&w) };
    assert!(!sc.occluded(s, l), "the way along the tube is clear");
    // every face must give its exact image-source reflection
    let d = len(sub(s, l));
    let mut seen = Vec::new();
    for wf in &w.wfaces[..w.nwface] {
        let (n, _, r, path) = w.reflect(wf, s, l).expect("each inner face mirrors");
        seen.push((n, path));
        assert!(path > d, "a reflection is longer than the straight way");
        // the reflection point is on that face and between the two along z
        assert!(r[2] > s[2] - 1e-3 && r[2] < l[2] + 1e-3, "{r:?}");
    }
    let roof = seen.iter().find(|(n, _)| n[1] < -0.99).expect("the roof (normal down to the road)");
    // roof at y 4.5: image of s at y = 9 - 0.8 = 8.2
    assert!(near(roof.1, len(sub([1.0, 8.2, -12.0], l)), 1e-4));
    assert!(seen.iter().any(|(n, _)| n[0] > 0.99) && seen.iter().any(|(n, _)| n[0] < -0.99), "both walls");
    // the echo system's pick: the loudest real one, then the loudest LATE (>= 50 ms) or another side
    let g = sc.geo(s, l);
    let (a, b) = (g.best[0].expect("echo 1"), g.best[1].expect("echo 2"));
    assert!(a.1 >= MIN_DELAY && b.1 >= MIN_DELAY);
    assert!(!a.0.same(&b.0), "two different faces");
}

#[test]
fn a_wall_between_blocks_and_a_gap_beside_it_does_not() {
    let mut w = new_walls();
    let m = add(&mut w, 3, &boxmesh([-4.0, 0.0, -0.5], [4.0, 6.0, 0.5]));
    w.begin();
    w.place(m, 1, ID, [0.0; 3]);
    let l = [0.0, 1.6, 10.0];
    w.finish(l);
    let sc = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(&w) };
    assert!(sc.occluded([0.0, 1.0, -10.0], l), "behind the wall");
    // (from x 6 the line still crossed the wall at x 3; from x 12 it passes its end at x 6)
    assert!(sc.occluded([6.0, 1.0, -10.0], l), "the line from x 6 still crosses it at x 3");
    assert!(!sc.occluded([12.0, 1.0, -10.0], l), "round its end");
    assert!(!sc.occluded([0.0, 7.0, -10.0], [0.0, 7.0, 10.0]), "over it");
}

#[test]
fn a_placed_copy_moves_its_faces_with_it() {
    // the same mesh twice: as is, and turned 90 deg + moved 50 m
    let mut w = new_walls();
    let m = add(&mut w, 4, &boxmesh([-2.0, 0.0, -10.0], [2.0, 5.0, 10.0]));
    w.begin();
    w.place(m, 1, ID, [0.0; 3]);
    let turn = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]; // local z -> world x
    w.place(m, 2, turn, [50.0, 0.0, 0.0]);
    w.finish([0.0; 3]);
    assert_eq!(w.ninst, 2);
    // (a segment ending exactly ON a face does not count: its ends are excluded, a camera touching a wall)
    assert!(!w.blocked([40.0, 2.0, 0.0], [60.0, 2.0, 0.0]), "ends exactly on its faces");
    assert!(w.blocked([30.0, 2.0, 0.0], [70.0, 2.0, 0.0]), "the turned copy lies along x now");
    assert!(!w.blocked([50.0, 2.0, -20.0], [50.0, 2.0, -3.0]), "and is only 4 m deep in z");
    assert!(w.blocked([50.0, 2.0, -20.0], [50.0, 2.0, 20.0]));
    // nearest faces first
    assert!(w.wfaces[..w.nwface].windows(2).all(|p| p[0].key <= p[1].key));
}

// ---- Stage 2: the room estimate (reverb.rs)

#[test]
fn the_room_estimate_knows_open_ground_from_a_sealed_box_and_a_tunnel() {
    use crate::reverb::*;
    // open ground: half the rays hit it once, then fly up and away
    let empty = new_walls();
    let open = estimate(&empty, [0.0, 1.6, 0.0], 0.0);
    assert!((open.kept[0] - 0.5).abs() < 0.02 && open.kept[1] == 0.0, "open ground {:?}", open.kept);
    assert!(open.rt60 < 0.05, "open ground has no reverb: {}", open.rt60);
    // a sealed concrete box 20 x 8 x 12 m: every ray keeps bouncing
    let mut w = new_walls();
    let m = add(&mut w, 1, &boxmesh([-10.0, 0.0, -6.0], [10.0, 8.0, 6.0]));
    w.begin();
    w.place(m, 1, ID, [0.0; 3]);
    w.finish([0.0; 3]);
    let sealed = estimate(&w, [0.0, 1.6, 0.0], -50.0);
    assert!(sealed.kept.iter().all(|k| *k > 0.99), "sealed {:?}", sealed.kept);
    // Eyring for a closed room: mfp ~ 4 V / S = 4 x 1920 / 832 = 9.2 m; 60 / (-10 log10 0.95) x 9.2 / 343 = 7.2 s
    assert!((sealed.mfp - 9.2).abs() < 2.0, "mean free path {}", sealed.mfp);
    assert!(sealed.rt60 > 5.0 && sealed.rt60 < 10.0, "sealed box rt60 {}", sealed.rt60);
    // the 7 m x 4.5 m x 60 m tube (open ends, the road as ground): long, but shorter than sealed
    let mut t = new_walls();
    let mt = tunnel(&mut t);
    t.begin();
    t.place(mt, 1, ID, [0.0; 3]);
    t.finish([0.0; 3]);
    let tube = estimate(&t, [0.0, 1.6, 0.0], 0.0);
    println!("open {open:?}\nsealed {sealed:?}\ntube {tube:?}");
    assert!(tube.keep > 0.8 && tube.rt60 > 0.5 && tube.rt60 < sealed.rt60, "tube {tube:?}");
    // the calibration: +7 dB louder in all = the wet ~6.0 dB over the dry; open ground: no reverb at all
    assert!((tunnel_wet_db() - 6.03).abs() < 0.05, "{}", tunnel_wet_db());
    assert!(tune(&open).wet_db <= -100.0 + 1e-3, "open ground: {:?}", tune(&open));
    let tt = tune(&tube);
    assert!(tt.wet_db > 0.0 && tt.decay > 1.0, "the tube rings: {tt:?}");
    // inside a closed mesh (a camera through a wall): flagged, so the glue keeps the last good estimate
    let mut b = new_walls();
    let mb = add(&mut b, 2, &boxmesh([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0]));
    b.begin();
    b.place(mb, 1, ID, [0.0; 3]);
    b.finish([0.0; 3]);
    let inbox = estimate(&b, [0.0, 1.0, 0.0], -50.0);
    assert!(inbox.inside() && !sealed.inside() && !tube.inside(), "inside {inbox:?}");
}

#[test]
#[ignore]
fn real_rooms_tunnel_vs_city() {
    use crate::reverb::*;
    for (name, label) in [("scene_tunnel_200.txt", "the player's TUNNEL"), ("scene_city_200.txt", "a CITY street")] {
        let (w, l, s, _) = scene(&format!("{DUMPS}\\{name}"));
        let ground = s[1] - 0.6; // the road under the car (the dump has the car, the ground is under its wheels)
        let t0 = std::time::Instant::now();
        let r = estimate(&w, l, ground);
        let us = t0.elapsed().as_secs_f64() * 1e6;
        let tn = tune(&r);
        println!("{label}: kept {:?}, closed {:.2}, mfp {:.1} m, near {:.1} m, rt60 {:.2} s ({} rays, {us:.0} us x64) -> \
                  decay {:.2} s, wet {:+.1} dB, delays {:.0} / {:.0} ms{}",
                 r.kept.map(|k| (k * 100.0).round() / 100.0), r.closed(), r.mfp, r.near, r.rt60, r.cast, tn.decay,
                 tn.wet_db, tn.refl_delay * 1e3, tn.rev_delay * 1e3, if r.inside() { "  INSIDE a mesh" } else { "" });
        // a few metres along / off the spot
        for dx in [-15.0f32, -5.0, 5.0, 15.0] {
            let p = [l[0] + dx, l[1], l[2]];
            let r = estimate(&w, p, ground);
            let tn = tune(&r);
            println!("   x {dx:+5.0} m: closed {:.2}, near {:5.1}, mfp {:5.1} m, rt60 {:.2} s -> decay {:.2} s, wet {:+6.1} dB{}",
                     r.closed(), r.near, r.mfp, r.rt60, tn.decay, tn.wet_db,
                     if r.inside() { "  INSIDE a mesh" } else { "" });
        }
    }
}

// ---- the REAL scenes (live dumps): what the player's tunnel and a city street give now

fn scene(path: &str) -> (Box<Walls>, V3, V3, usize) {
    let text = std::fs::read_to_string(path).expect("scene file");
    let (mut l, mut s) = ([0.0f32; 3], [0.0f32; 3]);
    let mut meshes: Vec<(Vec<V3>, Vec<[usize; 3]>)> = Vec::new();
    let mut inst: Vec<(usize, [V3; 3], V3)> = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        let k = it.next().unwrap_or("");
        let f: Vec<f32> = it.map(|x| x.parse().unwrap()).collect();
        match k {
            "L" => l = [f[0], f[1], f[2]],
            "S" => s = [f[0], f[1], f[2]],
            "M" => meshes.push((Vec::new(), Vec::new())),
            "v" => meshes.last_mut().unwrap().0.push([f[0], f[1], f[2]]),
            "t" => meshes.last_mut().unwrap().1.push([f[0] as usize, f[1] as usize, f[2] as usize]),
            "I" => inst.push((f[0] as usize, [[f[1], f[2], f[3]], [f[4], f[5], f[6]], [f[7], f[8], f[9]]],
                              [f[10], f[11], f[12]])),
            _ => {}
        }
    }
    let mut w = new_walls();
    let t0 = std::time::Instant::now();
    let ids: Vec<usize> = meshes.iter().enumerate()
        .map(|(i, (v, t))| w.add_mesh(i as u32 + 1, 0, t.len(), &|tt, kk| v[t[tt][kk]]).expect("mesh fits")).collect();
    let build = t0.elapsed();
    w.begin();
    for (i, (m, a, o)) in inst.iter().enumerate() {
        assert!(w.place(ids[*m], i as u32 + 1, *a, *o));
    }
    w.finish(l);
    println!("{path}: {} meshes {} triangles {} faces, built in {:.2} ms; {} placed, {} mirroring faces",
             w.nmesh, w.ntri, w.nface, build.as_secs_f64() * 1e3, w.ninst, w.nwface);
    (w, l, s, inst.len())
}

const DUMPS: &str = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-audio";

#[test]
#[ignore]
fn real_tunnel_now_echoes_off_its_roof_and_walls() {
    let (w, l, s, _) = scene(&format!("{DUMPS}\\scene_tunnel_200.txt"));
    let sc = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(&w) };
    // the player's car (dumped with the camera) and sources down the tunnel both ways
    let d = len(sub(s, l));
    println!("ears {l:?}, car {s:?} ({d:.1} m)");
    let g = sc.geo(s, l);
    println!("your car: occluded {}, echo 1 {:?}, echo 2 {:?}", g.occluded,
             g.best[0].map(|(p, dl)| (p.n, (dl * 1000.0) as i32)), g.best[1].map(|(p, dl)| (p.n, (dl * 1000.0) as i32)));
    assert!(g.best[0].is_some(), "your own car in the tunnel has a real echo now (the boxes found none)");
    // a ceiling (normal pointing down) within ~6 m of the ears: a roof over the listener
    let roof = w.wfaces[..w.nwface].iter().filter(|f| f.n[1].abs() > 0.95 && (f.d / f.n[1] - l[1]) > 0.5
                                                    && (f.d / f.n[1] - l[1]) < 6.0 && f.key < 30.0).count();
    println!("roof faces 0.5..6 m over the ears within 30 m: {roof}");
    assert!(roof > 0, "the tunnel's roof is a real face");
}

/// two workers on REAL threads, one mailbox each, the real-walls snapshot shared read-only: every answer equals the
/// direct maths, bit for bit (the main thread only posts / takes; the snapshot is never written meanwhile)
#[test]
#[ignore]
fn two_workers_on_the_real_city_answer_like_the_direct_maths() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (w, l, s, _) = scene(&format!("{DUMPS}\\scene_city_200.txt"));
    let walls: &Walls = &w;
    let mut srcs = Vec::new();
    for k in 0..40 {
        let a = k as f32 * 0.157 + 0.05;
        let r = 4.0 + 70.0 * ((k * 11) % 40) as f32 / 40.0;
        srcs.push([l[0] + r * a.cos(), s[1], l[2] + r * a.sin()]);
    }
    let direct = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(walls) };
    let want: Vec<Geo> = srcs.iter().map(|p| direct.geo(*p, l)).collect();
    struct P(*mut EchoMail);
    unsafe impl Send for P {}
    unsafe impl Sync for P {}
    let boxes: Vec<P> = (0..2).map(|_| P(Box::into_raw(Box::new(EchoMail::NEW)))).collect();
    let stop = AtomicBool::new(false);
    std::thread::scope(|sc| {
        for b in &boxes {
            let (stop, b) = (&stop, b);
            sc.spawn(move || {
                let h = flat;
                while !stop.load(Ordering::Relaxed) {
                    if !unsafe { mail_work_with(b.0, &h, Some(walls)) } {
                        std::thread::yield_now();
                    }
                }
            });
        }
        let mut out = [MailItem::NONE; MAIL_ITEMS];
        let mut checked = 0;
        for job in 0..300 {
            for (bi, b) in boxes.iter().enumerate() {
                let lo = (job * 3 + bi * 7) % srcs.len();
                let items: Vec<MailItem> = (0..10).map(|k| {
                    let i = (lo + k) % srcs.len();
                    MailItem { idx: i as u16, car: 1000 + i as u32, s: srcs[i], geo: Geo::NONE }
                }).collect();
                assert!(unsafe { mail_post_tri(b.0, l, &items, &[], &[], true) });
            }
            for b in &boxes {
                let n = loop {
                    if let Some(n) = unsafe { mail_take(b.0, &mut out) } {
                        break n;
                    }
                    std::thread::yield_now();
                };
                for it in &out[..n] {
                    assert_eq!(it.geo, want[it.idx as usize], "job {job}: voice {} differs", it.idx);
                    checked += 1;
                }
            }
        }
        stop.store(true, Ordering::Relaxed);
        println!("{checked} answers from 2 worker threads, all equal to the direct maths");
        assert_eq!(checked, 300 * 2 * 10);
    });
    let done: u32 = boxes.iter().map(|b| unsafe { (*b.0).done_jobs.load(Ordering::Relaxed) }).sum();
    assert_eq!(done, 600);
    for b in boxes {
        drop(unsafe { Box::from_raw(b.0) });
    }
}

#[test]
#[ignore]
fn real_city_cost_breakdown() {
    let (w, l, s, _) = scene(&format!("{DUMPS}\\scene_city_200.txt"));
    let sc = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(&w) };
    let mut srcs = Vec::new();
    for k in 0..24 {
        let a = k as f32 * 0.2618 + 0.1;
        let r = 5.0 + 55.0 * ((k * 7) % 24) as f32 / 24.0;
        srcs.push([l[0] + r * a.cos(), s[1], l[2] + r * a.sin()]);
    }
    let reps = 50;
    let per = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e6 / (reps * srcs.len()) as f64;
    let t = std::time::Instant::now();
    let mut x = 0usize;
    for _ in 0..reps {
        for p in &srcs {
            x += w.blocked(*p, l) as usize;
        }
    }
    println!("one blocked ray: {:.2} us ({x})", per(t));
    let t = std::time::Instant::now();
    let mut hits = 0usize;
    for _ in 0..reps {
        for p in &srcs {
            for wf in &w.wfaces[..w.nwface] {
                hits += w.reflect(wf, *p, l).is_some() as usize;
            }
        }
    }
    println!("reflect() over all {} faces: {:.2} us, {:.1} faces really mirror per source", w.nwface, per(t),
             hits as f64 / (reps * srcs.len()) as f64);
    let t = std::time::Instant::now();
    for _ in 0..reps {
        for p in &srcs {
            x += sc.best(*p, l)[0].is_some() as usize;
        }
    }
    println!("best() (scan + legs): {:.2} us", per(t));
}

#[test]
#[ignore]
fn real_city_cost_per_voice() {
    for name in ["scene_city_200.txt", "scene_tunnel_200.txt"] {
        let (w, l, s, _) = scene(&format!("{DUMPS}\\{name}"));
        let sc = Scene { boxes: &[], walls: &[], height: &flat, tri: Some(&w) };
        // 24 sources round the ears at car height, 5..60 m (a fixed spread)
        let mut srcs = Vec::new();
        for k in 0..24 {
            let a = k as f32 * 0.2618 + 0.1;
            let r = 5.0 + 55.0 * ((k * 7) % 24) as f32 / 24.0;
            srcs.push([l[0] + r * a.cos(), s[1], l[2] + r * a.sin()]);
        }
        let t0 = std::time::Instant::now();
        let mut found = 0;
        let mut occl = 0;
        let reps = 20;
        for _ in 0..reps {
            for p in &srcs {
                let g = sc.geo(*p, l);
                found += g.best.iter().filter(|b| b.is_some()).count();
                occl += g.occluded as usize;
            }
        }
        let us = t0.elapsed().as_secs_f64() * 1e6 / (reps * srcs.len()) as f64;
        println!("  {name}: {us:.1} us per voice pass (x64 host); per pass {:.1} echoes, {:.0} % occluded",
                 found as f64 / (reps * srcs.len()) as f64, 100.0 * occl as f64 / (reps * srcs.len()) as f64);
    }
}
