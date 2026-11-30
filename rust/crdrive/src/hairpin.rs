//! AI follows hairpins (racemod `hairpins`, list item #9, player 2026-11-28: "Traffics and AI racers was taking a
//! shortcut when on hairpin turns ... fix that without making them worse at the roads"; modal picks: racers "steer
//! near, brake early", traffic "new routes continue from the old one", its own panel box, on).
//! Measured first (investigations\2026-11-28-hairpin\README.txt):
//!  - RACERS (brain 0x0043ea60) steer at route[target + L], L = 3..4 points (12-16 m): on a hairpin that point is
//!    round the bend and the straight line to it cuts the inside, up to 6.6 m on the player's volcano roads (live:
//!    45-90 deg bends median 1.5 m inside, max 6.7 m).
//!  - TRAFFIC (brain 0x0043c660) steers 1 point ahead and follows fine (p99 2.5 m), but its route is only ~20 points
//!    (84 m) and is renewed 2-3 points before its end (0x00432760, toward a point 100 m straight ahead): in 21 % of
//!    renewals the new route TURNS (a junction branch) right there, the car meets the turn unwarned at 40 km/h and
//!    cuts the corner.
//! The fixes (lib.rs doors):
//!  - `racer_trim`: only where the straight line to the brain's far aim would pass more than HP_TOL inside the route's
//!    points between, the STEERING aims at a nearer route point (+ the brain's sideways offset). Its speed target is
//!    the stricter of the far aim's (it brakes as early as before) and the near aim's (the sim: steering round a 90 deg
//!    R 8 corner at the speed the CUT line allowed ran 5.3 m wide on the outside): never later braking, slower only
//!    where the real line is tighter. Where the line stays within HP_TOL (straights, gentle bends: ~90 % of the road)
//!    nothing changes.
//!  - `traffic_early` + `merge_route`: traffic asks for its next route HP_EARLY points before the end, built by the
//!    game's own builder exactly as the stock renewal would (same start, same far point), and APPENDS it: the kept
//!    points stay, so a turn after the old end is seen ~33 m ahead like any turn in the middle of a route.
//! Pure: no game memory here.
use crate::traffic::{dot, len, sub, V2};

/// the straight steering line may pass this far (m) inside the route's points it skips; more = aim nearer. 2.5 m keeps
/// the line on the asphalt (the route is the road's centre; roads ~7-8 m wide) but lets a racer use the road's width
/// like a racing line (1.5 m forced the centre line: in the sim a car at the speed the cut allowed slid wide)
pub const HP_TOL: f32 = 2.5;
/// the rule steps in where the brain's line passes more than this inside (tried 2026-11-28: stepping in only past
/// the road's half width, 3.5 m, kept fewer of the gains on the player's roads sim - e.g. 110 km/h grip 25 off-road
/// 88 -> 47 s instead of -> 34 s - with as many routes worse; so it steps in at HP_TOL)
pub const HP_TRIGGER: f32 = HP_TOL;
/// the brain's aim is looked for this many points from `target` (it uses at most 4 ahead)
pub const HP_SEARCH: usize = 6;
/// the brain's aim is a route point + at most one car width (+0x8b4, 1.9..2.5 m) sideways; farther than this (m) from
/// every route point near `target` = something odd: left alone (at a hairpin a wider test can land on the OTHER leg)
pub const HP_AIM_OFF: f32 = 3.0;
/// the car farther than this (m) from its route around `target` (crashed, recovering, overtaking wide): left alone
pub const HP_CAR_OFF: f32 = 4.0;
/// traffic asks for its next route when this many points (or fewer) are left (~4.2 m apart: ~33 m)
pub const HP_EARLY: usize = 8;
/// the first new point past the old route's end must be this close (m) to that end (the traffic routes' points are
/// ~4.2 m apart; the builder's first point is the cell after its start cell)
pub const HP_JOIN: f32 = 8.0;
/// "past the old end": this far (m) beyond the old last point along the old end's direction
pub const HP_PAST: f32 = 0.5;
/// a new route whose first step after the join heads back (cos below -HP_BACK to the old end's direction) is refused
pub const HP_BACK: f32 = 0.5;
/// points kept behind `target` when a route is joined (the brains look one back: route[target - 1])
pub const HP_KEEP_BEHIND: usize = 2;

/// distance from p to the segment a..b (XZ)
pub fn seg_dist(p: V2, a: V2, b: V2) -> f32 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 < 1e-9 { 0.0 } else { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) };
    len(sub(p, [a[0] + ab[0] * t, a[1] + ab[1] * t]))
}

/// distance from p to the polyline route[lo..=hi]
fn poly_dist(p: V2, route: &[V2], lo: usize, hi: usize) -> f32 {
    if lo >= hi {
        return len(sub(p, route[lo]));
    }
    let mut d = f32::MAX;
    for j in lo..hi {
        let s = seg_dist(p, route[j], route[j + 1]);
        if s < d {
            d = s;
        }
    }
    d
}

/// RACERS: where the brain aimed (`aim`, XZ: route[ia] + its sideways offset) and where to steer instead.
/// Returns Some((ia, k, t)): steer at lerp(route[k - 1], route[k], t) + the same offset (k <= ia, 0 <= t < 1 when
/// k == ia) - the FARTHEST place along the route whose straight line from the car passes every skipped route point
/// within HP_TOL (as far as the road allows: whole points only took 4 m of anticipation away at once, late turn-ins in
/// the sim). None = leave the brain's steering as it is (the line is clean, the aim is not a route point, the car is
/// off its route).
pub fn racer_trim(pos: V2, route: &[V2], tgt: usize, aim: V2) -> Option<(usize, usize, f32)> {
    let n = route.len();
    if n < 2 || tgt >= n {
        return None;
    }
    // which route point the brain aimed at (its offset is at most one car width, 1.9..2.5 m)
    let hi = (tgt + HP_SEARCH).min(n - 1);
    let mut ia = tgt;
    let mut best = f32::MAX;
    for k in tgt..=hi {
        let d = len(sub(aim, route[k]));
        if d < best {
            best = d;
            ia = k;
        }
    }
    if best > HP_AIM_OFF || ia <= tgt + 1 {
        return None; // not a plain route aim, or already the nearest the brain steers at
    }
    // the car must be on its route: near the stretch from the point before `target` to the aim
    if poly_dist(pos, route, tgt.saturating_sub(1), ia) > HP_CAR_OFF {
        return None;
    }
    let off = sub(aim, route[ia]);
    let at = |k: usize| -> V2 { [route[k][0] + off[0], route[k][1] + off[1]] };
    let lerp = |k: usize, t: f32| -> V2 {
        let (a, b) = (at(k - 1), at(k));
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    // clean: the straight line from the car to c passes route points tgt .. last within HP_TOL
    let within = |c: V2, last: usize, tol: f32| -> bool { (tgt..=last).all(|j| seg_dist(at(j), pos, c) <= tol) };
    let clean = |c: V2, last: usize| within(c, last, HP_TOL);
    if within(at(ia), ia - 1, HP_TRIGGER) {
        return None;
    }
    // walk back whole points to the first clean one ...
    let mut k = ia;
    while k > tgt + 1 && !clean(at(k - 1), k - 2) {
        k -= 1;
    }
    if k == tgt + 1 {
        return Some((ia, k, 0.0)); // even route[tgt + 1] cuts: steer at it (the nearest the brain itself may)
    }
    // ... then the farthest clean place on the segment route[k - 1] -> route[k] (route[k - 1] is clean, route[k] not;
    // skipped points: up to k - 1)
    let (mut lo, mut hi_t) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi_t);
        if clean(lerp(k, mid), k - 1) {
            lo = mid;
        } else {
            hi_t = mid;
        }
    }
    Some((ia, k, lo))
}

/// RACERS' speed plan: route bends within HP_PLAN_PTS points ahead that the steering will trim (`tight`: the brain's
/// 4-point aim chord route[j - 4] -> route[j] passes a point between more than HP_TOL away - the same test as
/// racer_trim, or the planner missed bends the steering trimmed and the car turned in late at full speed) are taken at sqrt(HP_A_LAT x (radius + HP_TOL)) (the road's width used, see HP_TOL), and the
/// car brakes for them at HP_BRAKE: the brain's own target only looks 12-16 m ahead, too late once it no longer cuts
/// the corner (the sim: 110 km/h into a 90 deg R 8 corner ran off the road at the exit). Other bends: no plan (a
/// radius test alone slowed racers on bends they take fine - the player's roads sim, 11-28).
pub const HP_PLAN_PTS: usize = 16;
pub const HP_A_LAT: f32 = 12.0;
pub const HP_BRAKE: f32 = 8.0;

/// radius (m) of the circle through a, b, c (XZ); f32::MAX when they are in line
pub fn circle_r(a: V2, b: V2, c: V2) -> f32 {
    let (ab, ac, bc) = (sub(b, a), sub(c, a), sub(c, b));
    let cr = crate::traffic::fabs(crate::traffic::cross(ab, ac));
    if cr < 1e-4 {
        return f32::MAX;
    }
    len(ab) * len(ac) * len(bc) / (2.0 * cr)
}

/// the brain's longest aim (points ahead of `target`)
pub const HP_AIM_PTS: usize = 4;

/// would the brain's longest aim chord ending at route[j] cut the points between by more than HP_TRIGGER (off the road)?
pub fn tight(route: &[V2], j: usize) -> bool {
    if j < HP_AIM_PTS || j >= route.len() {
        return false;
    }
    let a = route[j - HP_AIM_PTS];
    (j - HP_AIM_PTS + 1..j).any(|m| seg_dist(route[m], a, route[j]) > HP_TRIGGER)
}

/// RACERS: the speed (km/h) the car may have NOW to take the tight bends ahead (None: no tight bend ahead)
pub fn plan_speed(pos: V2, route: &[V2], tgt: usize) -> Option<f32> {
    let n = route.len();
    if tgt >= n {
        return None;
    }
    // off its route (crashed, recovering): the distances along it mean nothing - left to the brain, like the steering
    if poly_dist(pos, route, tgt.saturating_sub(1), (tgt + 2).min(n - 1)) > HP_CAR_OFF {
        return None;
    }
    let mut s = len(sub(route[tgt], pos));
    let mut best: Option<f32> = None;
    let end = (tgt + HP_PLAN_PTS).min(n - 1);
    for j in tgt..end {
        if j >= 2 && j + 2 < n {
            if tight(route, j) {
                let r = circle_r(route[j - 2], route[j], route[j + 2]);
                let vc2 = HP_A_LAT * (r + HP_TOL);
                let v = crate::water::libm_sqrt(vc2 + 2.0 * HP_BRAKE * s) * 3.6;
                best = Some(match best { Some(b) if b < v => b, _ => v });
            }
        }
        s += len(sub(route[j + 1], route[j]));
    }
    best
}

/// RACERS: the brain's target speed for a local aim direction (x, z) (0x0043f0ee .. 0x0043f119): ahead (z > 0)
/// (1 - 0.75 |x|) x top, else 14.9985; km/h like +0x7f70 / +0x7f74
pub fn racer_target(x: f32, z: f32, top: f32) -> f32 {
    if z > 0.0 { (1.0 - crate::traffic::fabs(x) * 0.75) * top } else { 14.9985 }
}

/// RACERS: the brain's throttle (+0x7f8c) and pedal (+0x7f94) for speed v and target vt (0x0043f123 .. 0x0043f179):
/// below the target (1 - v / vt) x 2000 and no pedal, above it no throttle and (1 - vt / v) x 100
pub fn racer_controls(v: f32, vt: f32) -> (f32, f32) {
    let thr = if v < vt { (1.0 - v / vt) * 2000.0 } else { 0.0 };
    let ped = if vt < v { (1.0 - vt / v) * 100.0 } else { 0.0 };
    (thr, ped)
}

/// over the plan by this share (0.2 = 20 %) = the full pedal: the brain's own pedal (1 - vt / v) x 100 is too soft to
/// follow a braking plan (the sim: 4 % pedal when 5 % too fast)
pub const HP_PEDAL_SPAN: f32 = 0.2;

/// RACERS: throttle and pedal from the brain's target `vt` (the stricter of far and near aims) and the plan `plan`
/// (km/h): the brain's own law toward the lower of the two, and above the plan a firm pedal
pub fn racer_speed(v: f32, vt: f32, plan: Option<f32>) -> (f32, f32) {
    let goal = match plan { Some(p) if p < vt => p, _ => vt };
    let (mut thr, mut ped) = racer_controls(v, goal);
    if let Some(p) = plan {
        if v > p && p > 0.0 {
            thr = 0.0;
            let firm = ((v - p) / (HP_PEDAL_SPAN * p)).clamp(0.0, 1.0) * 100.0;
            if firm > ped {
                ped = firm;
            }
        }
    }
    (thr, ped)
}

/// TRAFFIC: ask for the next route now? (`cnt` points, steering toward `tgt` + 1). The stock renewal comes at
/// tgt >= cnt - 2; this comes HP_EARLY points before the end and the stock one stays as the fallback.
pub fn traffic_early(cnt: usize, tgt: usize) -> bool {
    cnt >= 3 && tgt < cnt && tgt + HP_EARLY >= cnt
}

/// TRAFFIC: join `new` (the game's builder from the stock start point route[cnt - 2]) onto the car's route
/// `route[..cnt]`, in place (capacity route.len()). The builder skips its start cell (its first point is the next
/// cell, measured with the real builder on the player's world: median 4.1 m, up to 15.6 m past the start), so: ALL the
/// old points from HP_KEEP_BEHIND before `tgt` stay, then the new points from the first one past the old end
/// (> HP_PAST along the old end's direction). Returns (new count, new target), or None (nothing changed) when no new
/// point lies past the old end, that point is farther than HP_JOIN from the old end, the new route heads back
/// (HP_BACK: joined it would be a zig-zag), or it does not fit.
pub fn merge_route(route: &mut [[f32; 3]], cnt: usize, tgt: usize, new: &[[f32; 3]]) -> Option<(usize, usize)> {
    if cnt < 3 || tgt >= cnt || new.len() < 2 || cnt > route.len() {
        return None;
    }
    let (a, e) = (route[cnt - 2], route[cnt - 1]);
    let dir = crate::traffic::norm([e[0] - a[0], e[2] - a[2]]);
    let past = |p: &[f32; 3]| dot([p[0] - e[0], p[2] - e[2]], dir);
    let k0 = new.iter().position(|p| past(p) > HP_PAST)?;
    if len([new[k0][0] - e[0], new[k0][2] - e[2]]) > HP_JOIN {
        return None;
    }
    if k0 + 1 < new.len() {
        let h = [new[k0 + 1][0] - new[k0][0], new[k0 + 1][2] - new[k0][2]];
        if dot(h, dir) < -HP_BACK * len(h) {
            return None;
        }
    }
    let keep = tgt.saturating_sub(HP_KEEP_BEHIND);
    let kept = cnt - keep; // route[keep .. cnt]
    let total = kept + (new.len() - k0);
    if total > route.len() {
        return None;
    }
    route.copy_within(keep..cnt, 0);
    route[kept..total].copy_from_slice(&new[k0..]);
    Some((total, tgt - keep))
}
