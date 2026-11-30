//! 2026-11-22 overnight PROTOTYPES (tests only - nothing here is in the DLL): what the player's sound wishes would cost.
//! The scene: a DENSE city - 256 buildings (echo::MAX_BOXES, what the glue's gather keeps) on a 16 x 16 grid of 14 m
//! blocks, 26 m apart (12 m streets), 10..40 m tall - on the player's real height map (the 11-22 export), its hill faces;
//! cars and listener at street points. Native x64 timings (the DLL is x86: similar order).
use crate::echo::*;

fn alt() -> Vec<f32> {
    let p = std::env::var("REPLAY_ALT").unwrap_or_else(|_| {
        r"D:\Projects Overflow\City Racing Work\investigations\drivelogs\altitude_RE_20261122.bin".into()
    });
    let raw = std::fs::read(p).expect("height map");
    raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

fn heightfn(a: &[f32]) -> impl Fn(f32, f32) -> f32 + '_ {
    move |x: f32, z: f32| -> f32 {
        let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.99);
        let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.99);
        let (c, r) = (fx as usize, fz as usize);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: usize, cc: usize| a[rr * 600 + cc];
        (at(r, c) * (1.0 - u) + at(r, c + 1) * u) * (1.0 - v) + (at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u) * v
    }
}

fn city(origin: [f32; 2], ground: &dyn Fn(f32, f32) -> f32) -> Vec<Obb> {
    let mut v = Vec::new();
    let mut seed = 12345u32;
    for i in 0..16 {
        for j in 0..16 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let tall = 10.0 + (seed >> 16) as f32 / 65535.0 * 30.0;
            let (x, z) = (origin[0] + i as f32 * 26.0, origin[1] + j as f32 * 26.0);
            let g = ground(x, z);
            v.push(Obb { c: [x, g + tall * 0.5, z], ax: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                         h: [7.0, tall * 0.5, 7.0], id: (i * 16 + j + 1) as u32 });
        }
    }
    v
}

fn norm3(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-6 { mul(a, 1.0 / l) } else { [0.0, 0.0, 1.0] }
}

/// a point on a face (within its length and height, with the margin)
fn on_face(r: V3, pl: &Plane) -> bool {
    fabs(dot(sub(r, pl.p), pl.u)) <= pl.half_u + FACE_MARGIN && r[1] >= pl.y0 - FACE_MARGIN && r[1] <= pl.y1 + FACE_MARGIN
}

/// SECOND-ORDER image sources s -> A -> B -> l (the textbook chain), the loudest of the few whose three legs are clear.
/// Pruned: only faces within `reach` of the listener, A facing the source, B facing the listener, A != B.
/// Returns (pairs tried, the best (path, gain))
pub(crate) fn best2(sc: &Scene, s: V3, l: V3, reach: f32) -> (usize, Option<(f32, f32)>) {
    let mut faces: Vec<Plane> = Vec::with_capacity(1100);
    for (i, bx) in sc.boxes.iter().enumerate() {
        for f in 0..4 {
            let pl = bx.wall(f, (i + 1) as u16);
            if len(sub(pl.p, l)) < reach + pl.half_u {
                faces.push(pl);
            }
        }
    }
    faces.extend(sc.walls.iter().copied().filter(|w| len(sub(w.p, l)) < reach + w.half_u));
    let d = len(sub(s, l));
    let mut tried = 0usize;
    let mut cands: Vec<(f32, f32, V3, V3, u16, u16)> = Vec::new();
    for a in faces.iter() {
        if dot(sub(s, a.p), a.n) < 0.3 {
            continue;
        }
        let s1 = image(s, a);
        for b in faces.iter() {
            if b.same(a) || dot(sub(l, b.p), b.n) < 0.3 {
                continue;
            }
            tried += 1;
            let Some((rb, path)) = reflection(s1, l, b, sc.height) else { continue };
            let den = dot(sub(s1, rb), a.n);
            if fabs(den) < 1e-6 || dot(sub(rb, a.p), a.n) < 0.3 {
                continue;
            }
            let t = dot(sub(a.p, rb), a.n) / den;
            let ra = add(rb, mul(sub(s1, rb), t));
            if !(0.0..=1.0).contains(&t) || !on_face(ra, a) {
                continue;
            }
            if (path - d) / C_SOUND < MIN_DELAY {
                continue;
            }
            cands.push((db_gain(a.loss_mb + b.loss_mb) / path, path, ra, rb, a.own, b.own));
        }
    }
    cands.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap());
    for (gain, path, ra, rb, oa, ob) in cands.iter().take(4) {
        let blocked = sc.boxes.iter().enumerate().any(|(i, bx)| {
            let own = (i + 1) as u16;
            (own != *oa && bx.cuts(s, *ra)) || (own != *oa && own != *ob && bx.cuts(*ra, *rb)) || (own != *ob && bx.cuts(*rb, l))
        });
        if !blocked {
            return (tried, Some((*path, *gain)));
        }
    }
    (tried, None)
}

/// the STREET PING-PONG only: the nearest facade on each side of the listener facing across the street (normal across
/// the listener's line to the car); the repeats between them follow analytically from the street width (orders 2..4).
/// Returns (left distance, right distance) or None
pub(crate) fn flutter(sc: &Scene, s: V3, l: V3) -> Option<(f32, f32)> {
    let dir = norm3(sub(s, l));
    let side = [dir[2], 0.0, -dir[0]];
    let (mut left, mut right) = (f32::MAX, f32::MAX);
    for (i, bx) in sc.boxes.iter().enumerate() {
        for f in 0..4 {
            let pl = bx.wall(f, (i + 1) as u16);
            let across = dot(pl.n, side);
            if fabs(across) < 0.8 {
                continue;
            }
            let dl = dot(sub(l, pl.p), pl.n);
            if dl < 0.3 || fabs(dot(sub(l, pl.p), pl.u)) > pl.half_u {
                continue;
            }
            if across < 0.0 {
                right = right.min(dl);
            } else {
                left = left.min(dl);
            }
        }
    }
    if left < 40.0 && right < 40.0 { Some((left, right)) } else { None }
}

#[test]
#[ignore]
fn bench_wishes() {
    let a = alt();
    let h = heightfn(&a);
    let hfn: &dyn Fn(f32, f32) -> f32 = &h;
    let origin = [-200.0f32, -200.0];
    let boxes = city(origin, hfn);
    let mut seed = 99u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    let mut street = |r: &mut dyn FnMut() -> f32| {
        let (i, t) = ((r() * 15.0) as i32, r() * 390.0);
        let (x, z) = if r() < 0.5 {
            (origin[0] + 13.0 + i as f32 * 26.0, origin[1] + t)
        } else {
            (origin[0] + t, origin[1] + 13.0 + i as f32 * 26.0)
        };
        [x, h(x, z) + 1.0, z]
    };
    let l = street(&mut rnd);
    let pts: Vec<V3> = (0..400).map(|_| street(&mut rnd)).collect();
    let mut walls = [Plane::NONE; TERRAIN_RAYS];
    let nw = terrain_walls(l, hfn, &mut walls);
    let base = Scene { boxes: &boxes, walls: &walls[..nw], height: hfn, tri: None };
    let time = |f: &mut dyn FnMut(V3)| {
        let t0 = std::time::Instant::now();
        for s in pts.iter() {
            f(*s);
        }
        t0.elapsed().as_secs_f64() * 1e6 / pts.len() as f64
    };
    let now_us = time(&mut |s| {
        std::hint::black_box(base.occluded(s, l));
        std::hint::black_box(base.best(s, l));
    });
    println!("NOW (first-order, 256 buildings, {nw} hill faces): {now_us:.1} us per voice pass");
    // (a) 60 moving cars as small boxes along the streets
    let mut more = boxes.clone();
    for k in 0..60u32 {
        let p = street(&mut rnd);
        more.push(Obb { c: [p[0], p[1] - 0.2, p[2]], ax: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                        h: [0.9, 0.75, 2.2], id: 10_000 + k });
    }
    let cars = Scene { boxes: &more, walls: &walls[..nw], height: hfn, tri: None };
    let cars_us = time(&mut |s| {
        std::hint::black_box(cars.occluded(s, l));
        std::hint::black_box(cars.best(s, l));
    });
    println!("(a) + 60 cars as boxes (they reflect + block): {cars_us:.1} us per pass ({:+.0} %)", (cars_us / now_us - 1.0) * 100.0);
    // (b) more hill rays: finding the faces (every 0.25 s)
    for rays in [32usize, 64, 128] {
        let t0 = std::time::Instant::now();
        for _ in 0..50 {
            let mut n = 0;
            for k in 0..rays {
                let ang = k as f32 / rays as f32 * std::f32::consts::TAU;
                let (dx, dz) = (ang.cos(), ang.sin());
                let mut t = 8.0;
                while t <= TERRAIN_REACH {
                    if h(l[0] + dx * t, l[2] + dz * t) > l[1] + TERRAIN_RISE {
                        n += 1;
                        break;
                    }
                    t += TERRAIN_STEP;
                }
            }
            std::hint::black_box(n);
        }
        println!("(b) {rays:3} hill rays: {:.1} us per refresh (4 a second)", t0.elapsed().as_secs_f64() * 1e6 / 50.0);
    }
    // (c) general second bounces, pruned by reach
    for reach in [40.0f32, 80.0, 150.0] {
        let mut tried = 0usize;
        let mut found = 0usize;
        let us = time(&mut |s| {
            let (t, b) = best2(&base, s, l, reach);
            tried += t;
            found += b.is_some() as usize;
        });
        println!("(c) second bounces, faces within {reach:3} m: {us:9.1} us per pass, {} pairs tried per pass, found {found} of {}",
                 tried / pts.len(), pts.len());
    }
    // (d) the street ping-pong only
    let mut fl = 0usize;
    let us = time(&mut |s| {
        fl += flutter(&base, s, l).is_some() as usize;
    });
    println!("(d) street ping-pong (two facades, analytic repeats): {us:.1} us per pass ({fl} of {} passes found a street)", pts.len());
    println!("budget: 24 voices x 15 passes/s = 360 passes/s; 1000 us per pass = 360 ms per second = 36 % of one core");
}
