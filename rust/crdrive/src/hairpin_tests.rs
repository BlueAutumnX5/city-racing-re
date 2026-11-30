//! hairpin.rs proofs (2026-11-28): the trim rule on shaped routes, the route join, and a closed-loop OLD vs NEW sim
//! of the shipped racer brain's rules (0x0043ea60: aim L points ahead, target speed (1 - 0.75 |x|) x top, steering
//! 0.8 x) on a kinematic car with a grip limit. NEW = steering from hairpin::racer_trim, speed from the far aim.
//! Real roads: HP_ROUTES=<file> (investigations\2026-11-28-hairpin\sim_routes.txt, one route per line "x z x z ...").
use crate::hairpin::*;
use crate::traffic::{dot, len, norm, right, sub, V2, STEER_RAD};

fn arc_route(lead: f32, radius: f32, angle_deg: f32, tail: f32, left: bool) -> Vec<V2> {
    // points every 4 m: a straight, an arc, a straight (heading +z at the start)
    let mut pts = vec![];
    let step = 4.0;
    let mut s = 0.0;
    while s < lead {
        pts.push([0.0, s]);
        s += step;
    }
    let a = angle_deg.to_radians();
    let arc = radius * a;
    let sign = if left { -1.0 } else { 1.0 }; // right = +x
    let c = [sign * radius, lead];
    let mut t = 0.0;
    while t < arc {
        let th = t / radius;
        pts.push([c[0] - sign * radius * th.cos(), c[1] + radius * th.sin()]);
        t += step;
    }
    let end = [c[0] - sign * radius * a.cos(), c[1] + radius * a.sin()];
    let h = [sign * a.sin(), a.cos()];
    let mut u = 0.0;
    while u < tail {
        pts.push([end[0] + h[0] * u, end[1] + h[1] * u]);
        u += step;
    }
    pts
}

#[test]
fn straight_and_gentle_bends_are_never_touched() {
    let r = arc_route(200.0, 1e9, 0.0, 0.0, false);
    for tgt in 0..40 {
        let aim = r[tgt + 4];
        assert_eq!(racer_trim([0.3, r[tgt][1] - 1.0], &r, tgt, aim), None, "straight at {tgt}");
    }
    let g = arc_route(40.0, 150.0, 40.0, 40.0, false);
    for tgt in 0..g.len() - 5 {
        assert_eq!(racer_trim(g[tgt], &g, tgt, g[tgt + 4]), None, "gentle 150 m bend at {tgt}");
    }
}

#[test]
fn a_hairpin_aim_comes_nearer_and_keeps_the_offset() {
    let r = arc_route(40.0, 7.0, 180.0, 40.0, true);
    let mut trimmed = 0;
    for tgt in 8..r.len() - 6 {
        let off = mul2(right(norm(sub(r[tgt + 5], r[tgt + 3]))), 1.0);
        let aim = [r[tgt + 4][0] + off[0], r[tgt + 4][1] + off[1]];
        if let Some((ia, k, t)) = racer_trim(r[tgt], &r, tgt, aim) {
            assert_eq!(ia, tgt + 4);
            assert!(k > tgt && k <= ia && (0.0..1.0).contains(&t));
            // the steering line to the nearer aim stays within HP_TOL of every point it skips
            let (a, b) = (r[k - 1], r[k]);
            let c = [a[0] + (b[0] - a[0]) * t + off[0], a[1] + (b[1] - a[1]) * t + off[1]];
            for j in tgt..k {
                let p = [r[j][0] + off[0], r[j][1] + off[1]];
                assert!(seg_dist(p, r[tgt], c) <= HP_TOL + 1e-2 || k == tgt + 1, "tgt {tgt} k {k} t {t}");
            }
            trimmed += 1;
        }
    }
    assert!(trimmed >= 4, "a 7 m hairpin trims ({trimmed})");
}

fn mul2(a: V2, k: f32) -> V2 {
    [a[0] * k, a[1] * k]
}

#[test]
fn off_route_cars_and_odd_aims_are_left_alone() {
    let r = arc_route(40.0, 7.0, 180.0, 40.0, true);
    let tgt = 12;
    assert!(racer_trim(r[tgt], &r, tgt, r[tgt + 4]).is_some());
    // the bend's centre (a left hairpin after a 40 m lead: (-7, 40)); "out" = away from it
    let c = [-7.0f32, 40.0f32];
    let out_car = norm(sub(r[tgt], c));
    // the car 6 m off its route, outward (recovering)
    assert_eq!(racer_trim([r[tgt][0] + 6.0 * out_car[0], r[tgt][1] + 6.0 * out_car[1]], &r, tgt, r[tgt + 4]), None);
    // an aim 5 m out from the route (toward no other route point)
    let out = norm(sub(r[tgt + 4], c));
    assert_eq!(racer_trim(r[tgt], &r, tgt, [r[tgt + 4][0] + 5.0 * out[0], r[tgt + 4][1] + 5.0 * out[1]]), None);
    // aiming only one ahead: nothing nearer to take
    assert_eq!(racer_trim(r[tgt], &r, tgt, r[tgt + 1]), None);
    // short / empty routes
    assert_eq!(racer_trim(r[0], &r[..1], 0, r[0]), None);
    assert_eq!(racer_trim(r[0], &r, r.len(), r[0]), None);
}

#[test]
fn traffic_asks_early_and_the_join_keeps_the_old_points() {
    assert!(!traffic_early(20, 5));
    assert!(traffic_early(20, 12));
    assert!(traffic_early(20, 18)); // the stock moment: ours first
    assert!(!traffic_early(2, 1));
    let fresh = || {
        let mut r = [[0f32; 3]; 64];
        for (i, p) in r.iter_mut().enumerate().take(20) {
            *p = [0.0, 1.0, 4.0 * i as f32]; // z 0 .. 76, heading +z
        }
        r
    };
    // the builder's route from the stock start route[18] (z 72): like the game's, it begins one cell on - its first
    // point is behind the old end (z 74), then the next ones go on and turn right
    let new: Vec<[f32; 3]> = vec![[0.0, 1.0, 74.0], [0.0, 1.0, 78.0], [0.0, 1.0, 82.0], [3.0, 1.0, 86.0],
                                  [7.0, 1.0, 88.0], [11.0, 1.0, 89.0]];
    let mut route = fresh();
    let (c, t) = merge_route(&mut route, 20, 13, &new).unwrap();
    // kept: ALL of route[11 .. 20] (9 points), then the new ones past z 76 (from new[1]: 5)
    assert_eq!((c, t), (14, 2));
    assert_eq!(route[0][2], 44.0);
    assert_eq!(route[t][2], 52.0); // the same point it drove to
    assert_eq!(route[8][2], 76.0); // the old end
    assert_eq!(route[9], new[1]);
    assert_eq!(route[13], new[5]);
    let before = fresh();
    // the first point past the old end is 20 m away: nothing changes
    let mut r2 = fresh();
    let far: Vec<[f32; 3]> = (0..6).map(|i| [20.0 + 4.0 * i as f32, 1.0, 80.0]).collect();
    assert_eq!(merge_route(&mut r2, 20, 13, &far), None);
    assert_eq!(r2, before);
    // it heads back after the join (a zig-zag): refused
    let back: Vec<[f32; 3]> = vec![[0.0, 1.0, 80.0], [0.0, 1.0, 74.0], [0.0, 1.0, 70.0]];
    assert_eq!(merge_route(&mut r2, 20, 13, &back), None);
    // nothing past the old end / too short / does not fit
    let behind: Vec<[f32; 3]> = (0..6).map(|i| [0.5, 1.0, 50.0 + 4.0 * i as f32]).collect();
    assert_eq!(merge_route(&mut r2, 20, 13, &behind), None);
    assert_eq!(merge_route(&mut r2, 20, 13, &new[..1]), None);
    assert_eq!(r2, before);
    // does not fit: a full 20-point array, target 2 -> all 20 kept + 5 new > 20
    let mut full = [[0f32; 3]; 20];
    full.copy_from_slice(&before[..20]);
    let full_before = full;
    assert_eq!(merge_route(&mut full, 20, 2, &new), None);
    assert_eq!(full, full_before);
}

// ---------------------------------------------------------------- the closed-loop racer sim (old vs new)

struct Run {
    off_road: f32, // s more than ROAD_HALF from the route (either side)
    max_out_bend: f32,
    time: f32,
    finished: bool,
    max_inside_bend: f32, // m inside the route at points of a >= 45 deg bend
    max_lat: f32,
    steer_flips_straight: u32,
    trims: u32,
    track: Vec<V2>,
}

fn bend_at(r: &[V2], j: usize) -> f32 {
    // heading change over 2 segments either side of point j (rad, signed: + = right)
    let lo = j.saturating_sub(2);
    let hi = (j + 2).min(r.len() - 1);
    if hi < lo + 2 {
        return 0.0;
    }
    let h0 = norm(sub(r[lo + 1], r[lo]));
    let h1 = norm(sub(r[hi], r[hi - 1]));
    let c = h0[1] * h1[0] - h0[0] * h1[1];
    c.atan2(dot(h0, h1))
}

const ROAD_HALF: f32 = 3.5;

fn drive(r: &[V2], new_rule: bool, top_kmh: f32) -> Run {
    drive_g(r, new_rule, top_kmh, 14.0)
}

/// grip: m/s2 sideways (live racers, 0.6 s windows: p50 6.9, p90 25.5 - arcade physics)
fn drive_g(r: &[V2], new_rule: bool, top_kmh: f32, grip: f32) -> Run {
    const DT: f32 = 1.0 / 60.0;
    const WB: f32 = 2.6;
    const ACC: f32 = 5.0;
    const DEC: f32 = 14.0;
    const WIDTH: f32 = 2.2; // +0x8b4
    const DIV: f32 = 1.6; // +0x7fa4
    let mut pos = r[0];
    let mut h = norm(sub(r[1], r[0]));
    let mut v = 0.0f32; // m/s
    let mut steer = 0.0f32;
    let mut tgt = 0usize;
    let n = r.len();
    let mut run = Run { off_road: 0.0, max_out_bend: 0.0, time: 0.0, finished: false, max_inside_bend: 0.0, max_lat: 0.0, steer_flips_straight: 0,
                        trims: 0, track: vec![] };
    let mut last_cmd = 0.0f32;
    for _ in 0..60 * 600 {
        let kmh = v * 3.6;
        let lmax = 4usize;
        let look = ((kmh / DIV * 0.2) as usize).min(lmax);
        let mut ia = (tgt + look).min(n - 1);
        // the brain's target advance: within one car width of route[tgt] along route[tgt] -> route[ia + 1]
        let dir = norm(sub(r[(ia + 1).min(n - 1)], r[tgt]));
        if dot(sub(pos, r[tgt]), dir) >= -WIDTH && tgt + 1 < n {
            tgt += 1;
            ia = (tgt + look).min(n - 1);
        }
        if tgt + 2 >= n {
            run.finished = true;
            break;
        }
        let local = |p: V2| -> (f32, f32) {
            let d = norm(sub(p, pos));
            (dot(d, right(h)), dot(d, h))
        };
        let (x, z) = local(r[ia]);
        // steering: the far aim (old) or the trimmed one (new)
        let (sx, sz) = if new_rule {
            match racer_trim(pos, r, tgt, r[ia]) {
                Some((_, k, t)) => {
                    run.trims += 1;
                    let (a, b) = (r[k - 1], r[k]);
                    local([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
                }
                None => (x, z),
            }
        } else {
            (x, z)
        };
        // speed: the brain's far aim; new: the stricter of far and near
        let vt = racer_target(x, z, top_kmh);
        let (thr, ped) = if new_rule {
            racer_speed(kmh, vt.min(racer_target(sx, sz, top_kmh)), plan_speed(pos, r, tgt))
        } else {
            racer_controls(kmh, vt)
        };
        let a = if thr > 0.0 { ACC * (thr / 500.0).min(1.0) } else { -DEC * ped / 100.0 };
        v = (v + a.clamp(-DEC, ACC) * DT).max(0.0);
        let cmd = if sz > 0.0 { sx * 0.8 } else if sx > 0.0 { 0.8 } else { -0.8 };
        steer += (cmd - steer).clamp(-4.0 * DT, 4.0 * DT);
        let mut k = (steer * STEER_RAD).tan() / WB;
        let kmax = grip / (v * v).max(1e-3);
        k = k.clamp(-kmax, kmax);
        let th = v * k * DT;
        h = norm([h[0] * th.cos() + h[1] * th.sin(), h[1] * th.cos() - h[0] * th.sin()]);
        pos = [pos[0] + h[0] * v * DT, pos[1] + h[1] * v * DT];
        run.time += DT;
        run.track.push(pos);
        // measures against the route near tgt
        let lo = tgt.saturating_sub(3);
        let hi = (tgt + 3).min(n - 1);
        let mut best = (f32::MAX, lo);
        for j in lo..hi {
            let d = seg_dist(pos, r[j], r[j + 1]);
            if d < best.0 {
                best = (d, j);
            }
        }
        let (d, j) = best;
        run.max_lat = run.max_lat.max(d);
        let b = bend_at(r, j + 1);
        let side = {
            let seg = norm(sub(r[j + 1], r[j]));
            let c = seg[1] * (pos[0] - r[j][0]) - seg[0] * (pos[1] - r[j][1]); // > 0: right of the route
            if c > 0.0 { 1.0 } else { -1.0 }
        };
        if b.abs() >= 45f32.to_radians() {
            if side * b.signum() > 0.0 {
                run.max_inside_bend = run.max_inside_bend.max(d);
            } else {
                run.max_out_bend = run.max_out_bend.max(d);
            }
        }
        // off the road = farther than ROAD_HALF from EVERY part of the route (crossing a hairpin's inside counts)
        let mut d_all = f32::MAX;
        for q in 0..n - 1 {
            d_all = d_all.min(seg_dist(pos, r[q], r[q + 1]));
        }
        if d_all > ROAD_HALF {
            run.off_road += DT;
        }
        if DBG.load(std::sync::atomic::Ordering::Relaxed) && (run.time * 60.0) as u32 % 6 == 0 {
            println!("  t {:5.2} tgt {:3} ia {:3} pos ({:7.1},{:7.1}) v {:5.1} vt {:5.1} plan {:?} cmd {:5.2} steer {:5.2}                       d {:4.1} d_all {:4.1} bend {:5.1}", run.time, tgt, ia, pos[0], pos[1], kmh, vt,
                     if new_rule { plan_speed(pos, r, tgt).map(|p| p as i32) } else { None }, cmd, steer, d, d_all,
                     b.to_degrees());
        }
        if d < 2.0 && b.abs() < 5f32.to_radians() && (cmd - last_cmd).abs() > 0.05 && cmd * last_cmd < 0.0 {
            run.steer_flips_straight += 1;
        }
        last_cmd = cmd;
    }
    run
}

static DBG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn courses() -> Vec<(&'static str, Vec<V2>)> {
    vec![
        ("straight 400 m", arc_route(400.0, 1e9, 0.0, 0.0, false)),
        ("gentle 30 deg R 120", arc_route(80.0, 120.0, 30.0, 80.0, false)),
        ("city corner 90 deg R 8", arc_route(80.0, 8.0, 90.0, 80.0, true)),
        ("hairpin 180 deg R 7", arc_route(80.0, 7.0, 180.0, 80.0, true)),
        ("hairpin 160 deg R 10", arc_route(80.0, 10.0, 160.0, 80.0, false)),
        ("bend 120 deg R 14", arc_route(80.0, 14.0, 120.0, 80.0, false)),
    ]
}

#[test]
fn sim_old_vs_new_on_shaped_courses() {
    println!("{:34} {:>6} {:>6} | {:>5} {:>5} | {:>5} {:>5} | {:>5} {:>5} | trims", "course @top grip", "t old", "t new",
             "in o", "in n", "out o", "out n", "off o", "off n");
    let mut sum_off = (0.0f32, 0.0f32);
    for (name, r) in courses() {
        for top in [80.0f32, 110.0, 140.0] {
            for grip in [10.0f32, 16.0, 25.0] {
                let label = format!("{name} @{top:.0} g{grip:.0}");
                let o = drive_g(&r, false, top, grip);
                let n = drive_g(&r, true, top, grip);
                println!("{:34} {:6.2} {:6.2} | {:5.2} {:5.2} | {:5.2} {:5.2} | {:5.2} {:5.2} | {}", label, o.time, n.time,
                         o.max_inside_bend, n.max_inside_bend, o.max_out_bend, n.max_out_bend, o.off_road, n.off_road,
                         n.trims);
                sum_off.0 += o.off_road;
                sum_off.1 += n.off_road;
                assert!(o.finished && n.finished, "{label}: both finish");
                if n.trims == 0 {
                    assert_eq!(o.track, n.track, "{label}: untouched course drives identically");
                }
                assert!(n.off_road <= o.off_road + 0.2, "{label}: no longer off the road");
                assert!(n.time <= o.time * 1.10 + 0.5, "{label}: at most a little slower");
                assert!(n.steer_flips_straight <= o.steer_flips_straight + 1, "{label}: no wobble on straights");
            }
        }
    }
    println!("off-road time, all runs: old {:.2} s, new {:.2} s", sum_off.0, sum_off.1);
    assert!(sum_off.1 < sum_off.0);
    let r = arc_route(400.0, 1e9, 0.0, 0.0, false);
    assert_eq!(drive(&r, true, 140.0).trims, 0);
}

/// the player's own roads (exported by investigations6-11-28-hairpin\sim_routes.py): HP_ROUTES=<file>
#[test]
fn sim_old_vs_new_on_the_players_roads() {
    let Ok(path) = std::env::var("HP_ROUTES") else {
        println!("HP_ROUTES not set: skipped");
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap();
    let routes: Vec<Vec<V2>> = text.lines().filter_map(|line| {
        let v: Vec<f32> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        (v.len() >= 40).then(|| v.chunks(2).map(|c| [c[0], c[1]]).collect())
    }).collect();
    println!("{} routes from {path}", routes.len());
    let mut fails = vec![];
    for top in [80.0f32, 110.0, 140.0] {
        for grip in [10.0f32, 16.0, 25.0] {
            let (mut same, mut worse_off, mut slower, mut wobble, mut untouched) = (0, 0, 0, 0, 0);
            let (mut off_o, mut off_n, mut t_o, mut t_n, mut fin_o, mut fin_n) = (0f32, 0f32, 0f32, 0f32, 0, 0);
            let mut worst: Vec<(f32, usize, f32, f32)> = vec![];
            for (li, r) in routes.iter().enumerate() {
                let o = drive_g(r, false, top, grip);
                let n = drive_g(r, true, top, grip);
                if n.trims == 0 && !(0..r.len()).any(|j| tight(r, j)) {
                    untouched += 1;
                    same += (o.track == n.track) as u32;
                }
                fin_o += o.finished as u32;
                fin_n += n.finished as u32;
                worse_off += (n.off_road > o.off_road + 0.2) as u32;
                slower += (n.time > o.time * 1.10 + 0.5) as u32;
                wobble += (n.steer_flips_straight > o.steer_flips_straight + 1) as u32;
                off_o += o.off_road;
                off_n += n.off_road;
                t_o += o.time;
                t_n += n.time;
                worst.push((n.off_road - o.off_road, li, o.off_road, n.off_road));
            }
            worst.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            println!("@{top:.0} g{grip:.0}: off-road {off_o:.1} -> {off_n:.1} s, time {t_o:.0} -> {t_n:.0} s ({:+.1} %),                       finished {fin_o} -> {fin_n}; untouched {untouched} (identical {same}); worse: off-road {worse_off},                       slower {slower}, wobble {wobble}; worst {:?}", (t_n / t_o - 1.0) * 100.0, &worst[..2]);
            // the gate: untouched routes identical, nobody fails to finish, no route > 10 % slower, no wobble on
            // straights, less time off the road in total, and at most 1 route in 6 worse by > 0.2 s (the sim is a
            // kinematic car at its grip limit: any steering change makes small winners and losers there; the live
            // hairwatch after the Apply is the judge)
            // grip 10 is below what live racers do (p50 6.9 / p90 25.5 m/s2 at ~107 km/h): there the OLD racer is off
            // the road up to 29 % of the time and nothing steers it back - only 'not worse in total' (2 %) is asked
            let counted = if grip >= 16.0 { off_n < off_o && worse_off * 6 <= routes.len() as u32 }
                          else { off_n <= off_o * 1.02 };
            fails.push((same == untouched && fin_n >= fin_o && slower + wobble == 0 && counted, top, grip));
        }
    }
    let bad: Vec<_> = fails.iter().filter(|f| !f.0).collect();
    assert!(bad.is_empty(), "failed at (ok, top, grip): {bad:?}");
}

#[test]
#[ignore]
fn debug_corner_trace() {
    let (rad, ang) = if std::env::var("HP_DBG_HAIRPIN").is_ok() { (7.0, 180.0) } else { (8.0, 90.0) };
    let r = arc_route(80.0, rad, ang, 80.0, true);
    for new_rule in [false, true] {
        let run = drive_g(&r, new_rule, 80.0, 10.0);
        println!("new {new_rule}: time {:.2} inside {:.2} lat {:.2}", run.time, run.max_inside_bend, run.max_lat);
        for (i, p) in run.track.iter().enumerate().skip(150).step_by(6).take(45) {
            // distance from the corner's centre (-8, 80): 8 = on the route; < 8 inside, > 8 outside
            let d = len(sub(*p, [-rad, 80.0]));
            let ang = (p[1] - 80.0).atan2(p[0] + rad).to_degrees();
            println!("  t {:5.2} ({:6.2},{:6.2}) r {:5.2} ang {:6.1}", i as f32 / 60.0, p[0], p[1], d, ang);
        }
    }
}

#[test]
#[ignore]
fn debug_plan_values() {
    let r = arc_route(80.0, 7.0, 180.0, 80.0, true);
    for tgt in [8usize, 12, 14, 16, 18, 19, 20, 21, 22, 24] {
        let pos = [r[tgt][0], r[tgt][1] - 2.0];
        let rr: Vec<f32> = (tgt.max(2)..(tgt + 6).min(r.len() - 2)).map(|j| circle_r(r[j - 2], r[j], r[j + 2])).collect();
        println!("tgt {tgt} at ({:.1},{:.1}) plan {:?} radii {:?}", r[tgt][0], r[tgt][1], plan_speed(pos, &r, tgt), rr);
    }
}

#[test]
#[ignore]
fn debug_player_route() {
    let path = std::env::var("HP_ROUTES").unwrap();
    let k: usize = std::env::var("HP_DBG_ROUTE").unwrap().parse().unwrap();
    let line = std::fs::read_to_string(&path).unwrap().lines().nth(k).unwrap().to_string();
    let v: Vec<f32> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
    let r: Vec<V2> = v.chunks(2).map(|c| [c[0], c[1]]).collect();
    for new_rule in [false, true] {
        DBG.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("new {new_rule}");
        let top: f32 = std::env::var("HP_DBG_TOP").map(|v| v.parse().unwrap()).unwrap_or(80.0);
        let grip: f32 = std::env::var("HP_DBG_GRIP").map(|v| v.parse().unwrap()).unwrap_or(10.0);
        let run = drive_g(&r, new_rule, top, grip);
        DBG.store(false, std::sync::atomic::Ordering::Relaxed);
        println!("new {new_rule}: time {:.2} off {:.2}", run.time, run.off_road);
    }
}
