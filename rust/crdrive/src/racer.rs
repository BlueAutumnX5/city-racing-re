//! Aware racers (racemod `smartracers`, player 2026-11-14: "now for racers. Can we make it aware, too? But I need radio
//! buttons too for this because these shipped blind racers usually what makes this game a chaos"; modal: Blind /
//! Reckless / Aware, and aware racers avoid traffic, police and each other but still fight YOU).
//!
//! The shipped racer brain (state 3, 0x0043ea60) asks the blind "something on my line to my aim point?" check
//! (0x00434170) once a frame and, on a yes, moves its aim one car width aside (+0x7f58 = +-1 x +0x8b4): a last-moment
//! swerve around the first box it finds, never braking, never looking ahead in time. It then writes throttle / pedal /
//! steering; at 0x0043f217 (before the stuck timer) the door hands them to `decide_racer`, which has the last word:
//!  - PREDICTION: me along my route at my speed, shifted sideways by a candidate offset (eased in at a lateral
//!    acceleration a car can do), against every neighbour on its route / velocity, R_HORIZON s ahead.
//!  - OVERTAKING: the smallest sideways offset with a clean prediction (and no wall / pole on it: rays), preferably on
//!    the side away from the car in the way; held R_HOLD s, then back to the route when that is clean.
//!  - RECKLESS: that, and never lifts off: no gap -> the least bad line, flat out.
//!  - AWARE: no clean line -> brakes too (follows the car ahead, or stops short of the crossing car).
//!  - The PLAYER is never avoided (player's choice: "races you, may bump / block"); cars behind me are their problem.
//! No threat: the stock controls untouched (its own swerve included). Pure: lib.rs reads / writes the game.
use crate::traffic::{
    add, clamp, cross, dot, fabs, idm, len, min_gap, mul, norm, right, sub, Car, Ctrl, Mem, Path, Rays, EVAL_EVERY,
    MAX_NB, PEDAL_DECEL, ROLE_PLAYER, ROLE_TRAFFIC, V2,
};

pub const MODE_BLIND: u8 = 0;
pub const MODE_RECKLESS: u8 = 1;
pub const MODE_AWARE: u8 = 2;

/// how far ahead a racer looks (s), in steps of (s)
pub const R_HORIZON: f32 = 2.5;
pub const R_STEP: f32 = 0.1;
/// predicted bodies closer than this (m, past both half widths) = a hit
pub const R_MARGIN: f32 = 0.5;
/// sideways offsets tried, in this order (m, + = right): the smallest that is clean wins
pub const R_OFFSETS: [f32; 7] = [0.0, -1.6, 1.6, -2.8, 2.8, -4.0, 4.0];
/// a chosen offset is kept this long (s) before the racer tries to go back to its route
pub const R_HOLD: f32 = 1.0;
/// the sideways acceleration a racer plans its move with (m/s2)
pub const R_A_LAT: f32 = 5.0;
/// steering aims this far ahead: at least R_LOOK_MIN m, else speed x R_LOOK_T s, local direction x R_GAIN (the stock
/// racer: x 0.8 at a farther point - too slow to get round a car in time)
pub const R_LOOK_MIN: f32 = 8.0;
pub const R_LOOK_T: f32 = 0.45;
pub const R_GAIN: f32 = 1.0;
/// the side of the car in the way costs this much (m of offset) when choosing a line
pub const R_SIDE_COST: f32 = 1.0;
/// a static thing a ray hit is remembered this long (s) and kept this far (m, past my half width) from my line
pub const R_SEEN: f32 = 3.0;
pub const R_STATIC_CLEAR: f32 = 0.45;
/// a racer PLANS at no less than this speed (m/s): standing or crawling it asks "is this line clean if I go now?"
/// (planning at its own speed, a stopped racer 'stayed put' in its head and braked for good, 2026-11-14 late)
pub const R_V_PLAN: f32 = 6.0;
/// the sideways places between the eased move and the line I steer to are all checked, this far apart (m): the
/// steering gets there faster than the easing (it cut across the car BESIDE it to a line that 'missed' it)
pub const R_SWEEP: f32 = 0.7;
/// an overtake plan comes back to my route this long (s) after my route is free of the thing I pass
pub const R_BACK: f32 = 0.2;
/// Aware: held still this long (s) with no clean line -> R_PUSH s of RECKLESS: it shoves through the least bad gap
/// (player 2026-11-14 late, modal: "Wait 5 s, then push through" - never reverses)
pub const R_WAIT_MAX: f32 = 5.0;
pub const R_PUSH: f32 = 3.0;
/// while pushing, one handbrake frame this often (s): the stock stuck timer (0x0043f21d: no handbrake + slow for 2 s
/// -> state 5 'unstick' = REVERSE) is zeroed by any frame with the handbrake set, so it never gets there
pub const R_PUSH_PULSE: f32 = 1.5;
/// standing with something in the way, an Aware racer only moves off when the IDM asks for at least this (m/s2; half
/// of IDM_A): below it, it holds (and the wait for the push counts)
pub const R_GO_A: f32 = 1.0;
/// with no clean line, troubles this close (s) to the latest count as equally late: the line nearest my route wins
pub const R_TIE: f32 = 0.3;
/// a trouble counts as one braking solves if I can stop short of it at this share of full braking (PEDAL_DECEL)
pub const R_BRAKE_USE: f32 = 0.85;
/// a line I SWITCH to must be clean this much (s) past the look-ahead; the one I am on only up to it (a line whose
/// trouble sat just past the horizon edge looked clean for one look and the racer let go of the brakes, 2026-11-14)
pub const R_SWITCH: f32 = 0.5;
/// the longest an Aware racer looks ahead (s)
pub const R_HORIZON_MAX: f32 = 4.0;

/// how far ahead a racer looks (s): R_HORIZON, and an AWARE racer at least its stopping time + 0.6 s (at 30 m/s it
/// needs 64 m to stop and 2.5 s showed it 75 m; at 42 m/s, 126 m against 105, 2026-11-14 late), at most R_HORIZON_MAX
pub fn r_horizon(v: f32, mode: u8) -> f32 {
    let h = if mode == MODE_AWARE { v / (2.0 * PEDAL_DECEL) + 0.6 } else { 0.0 };
    clamp(if h > R_HORIZON { h } else { R_HORIZON }, R_HORIZON, R_HORIZON_MAX)
}

/// a RACER's neighbour-list key (lib.rs neighbours, the sim): a car AHEAD counts nearer by what we both cover in
/// R_HORIZON s, the smaller of that and the traffic key. The traffic key alone (45 m of plain distance) hid an oncoming
/// car 90 m up the other lane from a racer at 30 m/s until 1 s before they met: it pulled out to overtake into it
/// (2026-11-14 late). Ties go to the nearer car (+ 0.001 x distance)
pub fn racer_key(rel: V2, my_fwd: V2, my_v: f32, its_v: f32, traffic_key: f32) -> f32 {
    let d = len(rel);
    let my_v = if my_v > 0.0 { my_v } else { 0.0 };
    let k = if dot(rel, my_fwd) > 0.0 {
        let r = d - (my_v + its_v) * r_horizon(my_v, MODE_AWARE);
        if r > 0.0 { r } else { 0.0 }
    } else {
        d
    };
    (if k < traffic_key { k } else { traffic_key }) + 0.001 * d
}

/// my ROUTE as a line to measure against: its points ahead (path[1..]), the first segment extended back 40 m so I
/// project onto it wherever I am. (path[0] is my own position: a path starting there counted a sideways offset twice -
/// the first try thought its lane was free while still 12 m behind the slow car, 2026-11-14)
pub(crate) fn route_line(me: &Car) -> Path {
    if me.path_n < 2 {
        return Path::route(me);
    }
    let mut pts = [[0.0f32; 2]; crate::traffic::MAX_PTS];
    let first = me.path[1];
    let mut n = 0;
    if me.prev_n > 0 {
        // from the point I passed, through every point (extending a CURVE's next segment back ran diagonally: a car
        // still going straight read 2.3 m off its route and every line 'hit' at once, 2026-11-14)
        let p0 = me.prev[0];
        let p1 = if me.prev_n > 1 { me.prev[1] } else { first };
        let dir = norm(sub(p1, p0));
        pts[0] = sub(p0, mul(dir, 20.0));
        pts[1] = p0;
        n = 2;
        if me.prev_n > 1 && len(sub(me.prev[1], p0)) > 0.5 && len(sub(first, me.prev[1])) > 0.5 {
            pts[2] = me.prev[1];
            n = 3;
        }
    } else {
        let dir = if me.path_n >= 3 { norm(sub(me.path[2], first)) } else { norm(sub(first, me.pos)) };
        pts[0] = sub(first, mul(dir, 40.0));
        n = 1;
    }
    for k in 1..me.path_n {
        if n < pts.len() {
            pts[n] = me.path[k];
            n += 1;
        }
    }
    Path::from_pts(&pts[..n])
}

/// the offset at time t of a move from o0 to o1, eased (smoothstep) over the time a car needs at R_A_LAT
fn ramp(o0: f32, o1: f32, t: f32) -> f32 {
    let d = fabs(o1 - o0);
    if d < 1e-3 {
        return o1;
    }
    let tr = clamp(crate::water::libm_sqrt(2.0 * d / R_A_LAT) * 1.3, 0.3, 1.6);
    let x = clamp(t / tr, 0.0, 1.0);
    o0 + (o1 - o0) * x * x * (3.0 - 2.0 * x)
}

/// another car's place and heading t s from now: its route (traffic), else its velocity, else where it stands
fn other_at(b: &Car, pb: &Path, t: f32) -> ([f32; 2], [f32; 2]) {
    let v = b.speed();
    if v < 0.5 {
        (b.pos, b.fwd)
    } else if b.role == ROLE_TRAFFIC && b.path_n >= 2 {
        pb.at(v * t)
    } else {
        (add(b.pos, mul(b.vel, t)), norm(b.vel))
    }
}

/// the first predicted hit on line `o` (start offset o0): (time, index of the car) or None = clean
#[cfg(test)]
fn first_hit(me: &Car, pm: &Path, s0: f32, v: f32, o0: f32, o: f32, nb: &[Car], sel: &[u8], paths: &[Path])
             -> Option<(f32, usize)> {
    first_hit_for(me, pm, s0, v, o0, o, nb, sel, paths, R_HORIZON)
}

fn first_hit_for(me: &Car, pm: &Path, s0: f32, v: f32, o0: f32, o: f32, nb: &[Car], sel: &[u8], paths: &[Path],
                 horizon: f32) -> Option<(f32, usize)> {
    let mut t = 0.0;
    while t <= horizon + 1e-4 {
        let (p, h) = pm.at(s0 + v * t);
        // the eased move AND the line itself from now on: the steering can get there faster than the easing says (the
        // first try pulled back in beside the car it was passing: predicted 0.1 m in 0.2 s, drove 0.8 m)
        let q = add(p, mul(right(h), ramp(o0, o, t)));
        let qi = add(p, mul(right(h), o));
        for (k, &i) in sel.iter().enumerate() {
            let b = &nb[i as usize];
            let (pb, hb) = other_at(b, &paths[k], t);
            if min_gap(q, h, me, pb, hb, b) < R_MARGIN || min_gap(qi, h, me, pb, hb, b) < R_MARGIN {
                return Some((t, k));
            }
        }
        t += R_STEP;
    }
    None
}

/// remember a static thing a ray hit (the oldest slot goes), for R_SEEN s
fn remember(mem: &mut Mem, q: [f32; 2]) {
    let mut k = 0;
    for i in 0..mem.seen.len() {
        if mem.seen_t[i] > 0.0 && len(sub(mem.seen[i], q)) < 0.5 {
            k = i; // the same thing again: refresh it
            break;
        }
        if mem.seen_t[i] < mem.seen_t[k] {
            k = i;
        }
    }
    mem.seen[k] = q;
    mem.seen_t[k] = R_SEEN;
}

fn cast(mem: &mut Mem, rays: &mut dyn Rays, a: [f32; 2], b: [f32; 2]) -> bool {
    match rays.cast(a, b) {
        Some(d) => {
            remember(mem, add(a, mul(norm(sub(b, a)), d)));
            true
        }
        None => false,
    }
}

/// a wall / pole / board on line `o`: rays from my nose along the eased move and along the line itself (centre and
/// both body edges); every hit is REMEMBERED (Mem.seen) and each line is also checked against the remembered points by
/// sideways distance - sparse rays alone let a 0.6 m pole slip between them (2026-11-14)
fn line_blocked(me: &Car, pm: &Path, s0: f32, v: f32, o0: f32, o: f32, rays: &mut dyn Rays, mem: &mut Mem) -> bool {
    let nose = add(me.pos, mul(me.fwd, me.half_len));
    let on = |s: f32, off: f32| {
        let (p, h) = pm.at(s);
        add(p, mul(right(h), off))
    };
    let tm = R_HORIZON * 0.5;
    let (s_mid, s_end) = (s0 + v * tm + me.half_len, s0 + v * R_HORIZON + me.half_len);
    let mid = on(s_mid, ramp(o0, o, tm));
    let end = on(s_end, o);
    let mut hit = cast(mem, rays, nose, mid) | cast(mem, rays, mid, end);
    let w = me.half_wid * 0.9;
    for e in [-w, 0.0, w] {
        let a = on(s0 + me.half_len, o + e);
        let b = on(s_mid, o + e);
        let c = on(s_end, o + e);
        hit |= cast(mem, rays, a, b) | cast(mem, rays, b, c);
    }
    if hit {
        return true;
    }
    // the remembered things ahead of me: too close sideways to the line where I pass them?
    let clear = me.half_wid + R_STATIC_CLEAR;
    for i in 0..mem.seen.len() {
        if mem.seen_t[i] <= 0.0 {
            continue;
        }
        let q = mem.seen[i];
        let sq = pm.s_of(q);
        if sq < s0 - me.half_len || sq > s_end {
            continue;
        }
        let (p, h) = pm.at(sq);
        let l = cross(h, sub(q, p));
        let t = if v > 0.5 { (sq - s0) / v } else { R_HORIZON };
        if fabs(l - ramp(o0, o, t)) < clear || fabs(l - o) < clear {
            return true;
        }
    }
    false
}

/// steering toward my route shifted sideways by `offset`, the stock racer's way (local direction x 0.8)
pub(crate) fn steer_line(me: &Car, pm: &Path, offset: f32, v: f32) -> f32 {
    steer_line_look(me, pm, offset, v, R_LOOK_MIN)
}

/// the same with a nearer minimum aim (traffic going round at walking pace: 8 m moved it 1.3 m sideways in 3 m)
pub(crate) fn steer_line_look(me: &Car, pm: &Path, offset: f32, v: f32, look_min: f32) -> f32 {
    let look = if v * R_LOOK_T > look_min { v * R_LOOK_T } else { look_min };
    let (p, t) = pm.at(pm.s_of(me.pos) + look);
    let aim = add(p, mul(right(t), offset));
    let d = norm(sub(aim, me.pos));
    clamp(dot(d, right(me.fwd)) * R_GAIN, -1.0, 1.0)
}

/// the cars a racer has to mind: not the player (it races you), not cars behind me (theirs to mind)
fn minds(me: &Car, b: &Car) -> bool {
    b.id != me.id && b.role != ROLE_PLAYER && dot(sub(b.pos, me.pos), me.fwd) > -(me.half_len + b.half_len)
}

/// one racer's decision: `stock` = what the shipped racer brain wrote this frame; `mode` MODE_*
pub fn decide_racer(me: &Car, mem: &mut Mem, nb: &[Car], stock: Ctrl, dt: f32, rays: &mut dyn Rays, mode: u8) -> Ctrl {
    if mode == MODE_BLIND {
        return stock;
    }
    let pm = route_line(me);
    let v = { let f = me.vfwd(); if f > 0.0 { f } else { 0.0 } };
    if mem.eval_t == 0.0 {
        // first look: a phase from my id, so racers spawned together do not all plan on the same frame (up to ~0.1 ms
        // each, 2026-11-14 late; the game is CPU bound)
        mem.eval_t = ((me.id >> 4) % 10) as f32 * (EVAL_EVERY / 10.0) + 1e-4;
    }
    mem.eval_t += dt;
    if mem.offset_t > 0.0 {
        mem.offset_t -= dt;
    }
    for t in mem.seen_t.iter_mut() {
        if *t > 0.0 {
            *t -= dt;
        }
    }
    // Aware, held still R_WAIT_MAX s with nowhere to go: R_PUSH s of Reckless
    let pushing = mode == MODE_AWARE && mem.wait_t >= R_WAIT_MAX;
    if mem.eval_t >= EVAL_EVERY {
        mem.eval_t -= EVAL_EVERY; // keep the phase
        if mem.eval_t > EVAL_EVERY {
            mem.eval_t = 1e-4; // a long frame: no catching up
        }
        evaluate(me, &pm, v, mem, nb, rays, if pushing { MODE_RECKLESS } else { mode });
    }
    let mut c = stock;
    if mem.offset != 0.0 || mem.offset_t > 0.0 {
        c.steer = steer_line(me, &pm, mem.offset, v);
    }
    if pushing {
        let before = mem.wait_t - R_WAIT_MAX;
        mem.wait_t += dt;
        let now = mem.wait_t - R_WAIT_MAX;
        c.handbrake = (now / R_PUSH_PULSE) as i32 != (before / R_PUSH_PULSE) as i32;
        if c.handbrake {
            c.throttle = 0.0; // the one pulse frame
        }
        if mem.wait_t >= R_WAIT_MAX + R_PUSH {
            mem.wait_t = 0.0; // Aware again (waits again if it is still blocked)
            mem.eval_t = EVAL_EVERY; // and looks at once
        }
        return c;
    }
    if mode == MODE_AWARE {
        let mut held = false;
        if mem.gap < f32::MAX / 2.0 {
            let v0 = if v > 10.0 { v } else { 10.0 };
            let a = idm(v, v0, mem.gap, mem.gap_v);
            if v <= 0.4 && a < R_GO_A {
                // standing with no real wish to go (at the IDM's standstill gap it asks for 0: neither brake nor
                // throttle, and the first try sat there 'not holding' for good, 2026-11-14 late): hold still - the
                // pedal REVERSES at a standstill, and the handbrake keeps the stock stuck timer (0x0043f21d: no
                // handbrake + slow -> 2 s -> state 5 'unstick' = reverse) at zero
                c.throttle = 0.0;
                c.pedal = 0.0;
                c.handbrake = true;
                held = true;
            } else if a < 0.0 {
                c.throttle = 0.0;
                c.pedal = clamp(-a / PEDAL_DECEL * 100.0, 0.0, 100.0);
                c.handbrake = false;
            } else {
                // closing in slowly: the stock throttle scaled like traffic's (not flat out into the gap)
                let free = idm(v, v0, f32::MAX, 0.0);
                if free > 0.05 && stock.throttle > 0.0 {
                    c.throttle = stock.throttle * clamp(a / free, 0.0, 1.0);
                }
                c.handbrake = false;
            }
        }
        mem.wait_t = if held { mem.wait_t + dt } else { 0.0 };
    }
    c
}

/// a candidate PLAN: out to `o`; from `back` s on (f32::MAX = never) back to my route. An overtake is out, past, IN:
/// the first version only knew 'out for good' and saw the oncoming car 1 s up the other lane as a crash halfway past
/// a standing car (2026-11-14 late)
#[derive(Clone, Copy)]
struct Plan {
    o: f32,
    back: f32,
}

/// (the eased offset, the offset I steer to) at t
fn plan_at(o0: f32, p: Plan, t: f32) -> (f32, f32) {
    if t < p.back {
        (ramp(o0, p.o, t), p.o)
    } else {
        (ramp(ramp(o0, p.o, p.back), 0.0, t - p.back), 0.0)
    }
}

/// a remembered static thing (Mem.seen) in my body at q, heading h (+ R_STATIC_CLEAR sideways, 0.3 m lengthways)?
fn static_at(me: &Car, q: V2, h: V2, mem: &Mem) -> bool {
    for i in 0..mem.seen.len() {
        if mem.seen_t[i] <= 0.0 {
            continue;
        }
        let d = sub(mem.seen[i], q);
        if fabs(dot(d, h)) < me.half_len + 0.3 && fabs(cross(h, d)) < me.half_wid + R_STATIC_CLEAR {
            return true;
        }
    }
    false
}

/// what plan `p` runs into first: (time, Some(k) = car sel[k] | None = a remembered static thing), None = clean.
/// Every sideways place from the eased one to the steered one is checked (R_SWEEP); car k is kept margins[k] away
fn plan_hit(me: &Car, pm: &Path, s0: f32, v: f32, o0: f32, p: Plan, nb: &[Car], sel: &[u8], paths: &[Path],
            margins: &[f32], statics: bool, mem: &Mem, hz: f32) -> Option<(f32, Option<usize>)> {
    let mut t = 0.0;
    while t <= hz + 1e-4 {
        let (c, h) = pm.at(s0 + v * t);
        let (oe, ot) = plan_at(o0, p, t);
        let d = ot - oe;
        let steps = (fabs(d) / R_SWEEP) as usize + 1;
        for j in 0..=steps {
            let q = add(c, mul(right(h), oe + d * (j as f32 / steps as f32)));
            for (k, &i) in sel.iter().enumerate() {
                let b = &nb[i as usize];
                let (pb, hb) = other_at(b, &paths[k], t);
                if min_gap(q, h, me, pb, hb, b) < margins[k] {
                    return Some((t, Some(k)));
                }
            }
            // a wall I am already scraping does not count where I am (j = 0) for the first half second
            if (statics || j > 0 || t >= 0.5) && static_at(me, q, h, mem) {
                return Some((t, None));
            }
        }
        t += R_STEP;
    }
    None
}

/// rays along line `o` (my nose -> the eased move -> the line, and the line at both body edges and the centre): every
/// hit is remembered (Mem.seen); returns the hits' places along my route (s), n of them
fn cast_line(me: &Car, pm: &Path, s0: f32, v: f32, o0: f32, o: f32, rays: &mut dyn Rays, mem: &mut Mem, hz: f32)
             -> ([f32; 8], usize) {
    let nose = add(me.pos, mul(me.fwd, me.half_len));
    let on = |s: f32, off: f32| {
        let (p, h) = pm.at(s);
        add(p, mul(right(h), off))
    };
    let tm = hz * 0.5;
    let (s_mid, s_end) = (s0 + v * tm + me.half_len, s0 + v * hz + me.half_len);
    let mut segs = [([0.0f32; 2], [0.0f32; 2]); 8];
    let mid = on(s_mid, ramp(o0, o, tm));
    segs[0] = (nose, mid);
    segs[1] = (mid, on(s_end, o));
    let w = me.half_wid * 0.9;
    let mut n = 2;
    for e in [-w, 0.0, w] {
        let (a, b, c) = (on(s0 + me.half_len, o + e), on(s_mid, o + e), on(s_end, o + e));
        segs[n] = (a, b);
        segs[n + 1] = (b, c);
        n += 2;
    }
    let mut out = [0.0f32; 8];
    let mut k = 0;
    for &(a, b) in segs.iter() {
        if let Some(d) = rays.cast(a, b) {
            let q = add(a, mul(norm(sub(b, a)), d));
            remember(mem, q);
            out[k] = pm.s_of(q);
            k += 1;
        }
    }
    (out, k)
}

/// the time I reach the first ray hit with s in [s_from, s_until], or None
fn wall_first(hits: &([f32; 8], usize), me: &Car, s0: f32, v: f32, s_from: f32, s_until: f32, hz: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for &sq in hits.0[..hits.1].iter() {
        if sq >= s_from && sq <= s_until {
            let t = clamp((sq - s0 - me.half_len) / v, 0.0, hz);
            if best.map_or(true, |x| t < x) {
                best = Some(t);
            }
        }
    }
    best
}

/// the earlier of a car / static hit and a wall time
fn earliest(h: Option<(f32, Option<usize>)>, w: Option<f32>) -> Option<(f32, Option<usize>)> {
    match (h, w) {
        (Some(a), Some(t)) => Some(if t < a.0 { (t, None) } else { a }),
        (Some(a), None) => Some(a),
        (None, Some(t)) => Some((t, None)),
        (None, None) => None,
    }
}

/// my route (offset 0 as it is, no easing) against the cars and remembered things: the first stretch it is blocked,
/// (from, to) in s; to = f32::MAX: still blocked at the horizon. None: clean
fn route_window(me: &Car, pm: &Path, s0: f32, v: f32, nb: &[Car], sel: &[u8], paths: &[Path], margins: &[f32],
                mem: &Mem, hz: f32) -> Option<(f32, f32)> {
    let mut t = 0.0;
    let mut t_in: Option<f32> = None;
    while t <= hz + 1e-4 {
        let (c, h) = pm.at(s0 + v * t);
        let mut blocked = static_at(me, c, h, mem);
        for (k, &i) in sel.iter().enumerate() {
            let b = &nb[i as usize];
            let (pb, hb) = other_at(b, &paths[k], t);
            if min_gap(c, h, me, pb, hb, b) < margins[k] {
                blocked = true;
            }
        }
        match (t_in, blocked) {
            (None, true) => t_in = Some(t),
            (Some(ti), false) => return Some((ti, t)),
            _ => {}
        }
        t += R_STEP;
    }
    t_in.map(|ti| (ti, f32::MAX))
}

/// everything a racer's evaluation needs about now
struct Scene<'a> {
    me: &'a Car,
    pm: &'a Path,
    s0: f32,
    v: f32,
    o0: f32,
    nb: &'a [Car],
    sel: &'a [u8],
    paths: &'a [Path],
    margins: &'a [f32],
    check_here: bool,
    route_hits: ([f32; 8], usize),
    back: f32,
    hz: f32,
}

/// line `o`: None = clean (staying out, or out and back to my route at sc.back); else its trouble (time, who): the
/// LATER of the two plans' first troubles
fn judge(sc: &Scene, o: f32, rays: &mut dyn Rays, mem: &mut Mem, hz: f32) -> Option<(f32, Option<usize>)> {
    let hits = if o == 0.0 { sc.route_hits } else { cast_line(sc.me, sc.pm, sc.s0, sc.v, sc.o0, o, rays, mem, hz) };
    let stay = earliest(
        plan_hit(sc.me, sc.pm, sc.s0, sc.v, sc.o0, Plan { o, back: f32::MAX }, sc.nb, sc.sel, sc.paths, sc.margins,
                 sc.check_here, mem, hz),
        wall_first(&hits, sc.me, sc.s0, sc.v, f32::MIN, f32::MAX, hz));
    if stay.is_none() || o == 0.0 || sc.back >= f32::MAX / 2.0 {
        return stay;
    }
    // out and back: walls on my line up to where I come back, walls on my route after it
    let s_back = sc.s0 + sc.v * sc.back + sc.me.half_len;
    let w = match (wall_first(&hits, sc.me, sc.s0, sc.v, f32::MIN, s_back, hz),
                   wall_first(&sc.route_hits, sc.me, sc.s0, sc.v, s_back, f32::MAX, hz)) {
        (Some(a), Some(b)) => Some(if a < b { a } else { b }),
        (a, None) => a,
        (None, b) => b,
    };
    let ret = earliest(
        plan_hit(sc.me, sc.pm, sc.s0, sc.v, sc.o0, Plan { o, back: sc.back }, sc.nb, sc.sel, sc.paths, sc.margins,
                 sc.check_here, mem, hz),
        w);
    match (stay, ret) {
        (_, None) => None,
        (Some(a), Some(b)) => Some(if b.0 > a.0 { b } else { a }),
        (None, b) => b,
    }
}

fn evaluate(me: &Car, pm: &Path, v: f32, mem: &mut Mem, nb_all: &[Car], rays: &mut dyn Rays, mode: u8) {
    // the cars that matter (indices into nb_all), with their routes
    let mut sel = [0u8; MAX_NB];
    let mut paths = [Path::of(&Car::EMPTY); MAX_NB];
    let mut n = 0;
    for (i, b) in nb_all.iter().enumerate() {
        if n < sel.len() && minds(me, b) {
            sel[n] = i as u8;
            paths[n] = Path::of(b);
            n += 1;
        }
    }
    let (nb, sel, paths) = (nb_all, &sel[..n], &paths[..n]);
    // planned at R_V_PLAN at least: standing still, "clean" means clean if I go now
    let vp = if v > R_V_PLAN { v } else { R_V_PLAN };
    // where I am now relative to my route: the start of every candidate line
    let s0 = pm.s_of(me.pos);
    let (p0, h0) = pm.at(s0);
    let o0 = cross(h0, sub(me.pos, p0));
    // a car already closer than R_MARGIN (beside me) is only kept from getting closer still: beside me is not a crash
    // ahead (every line 'hit' at t = 0 and the racer braked for a car it was passing)
    let mut margins = [R_MARGIN; MAX_NB];
    for (k, &i) in sel.iter().enumerate() {
        let b = &nb[i as usize];
        let (pb, hb) = other_at(b, &paths[k], 0.0);
        let g1 = min_gap(me.pos, me.fwd, me, pb, hb, b);
        let g2 = min_gap(me.pos, h0, me, pb, hb, b);
        let g = if g1 < g2 { g1 } else { g2 };
        if g < R_MARGIN {
            margins[k] = if g > 0.1 { g - 0.1 } else { 0.0 };
        }
    }
    mem.gap = f32::MAX;
    mem.gap_v = 0.0;
    // my route first: its rays remember the poles / walls every check below uses, and where it is blocked sets when
    // an overtake comes back
    let hz = r_horizon(v, mode);
    let route_hits = cast_line(me, pm, s0, vp, o0, 0.0, rays, mem, hz);
    let check_here = !static_at(me, me.pos, h0, mem);
    let back = match route_window(me, pm, s0, vp, nb, sel, paths, &margins[..n], mem, hz) {
        Some((_, to)) if to < f32::MAX / 2.0 => to + R_BACK,
        _ => f32::MAX,
    };
    let sc = Scene { me, pm, s0, v: vp, o0, nb, sel, paths, margins: &margins[..n], check_here, route_hits, back, hz };
    let hold = if back < f32::MAX / 2.0 { 0.0 } else { R_HOLD };
    // the line I am on: still clean -> keep it (back to the route once the hold is over and the route is clean)
    let cur = mem.offset;
    let cur_j = judge(&sc, cur, rays, mem, sc.hz);
    if cur_j.is_none() {
        if cur != 0.0 && fabs(o0 - cur) > 0.6 && mem.offset_t < hold {
            mem.offset_t = hold; // still moving over: the hold starts once I am on the new line
        }
        if cur != 0.0 && mem.offset_t <= 0.0 && judge(&sc, 0.0, rays, mem, sc.hz + R_SWITCH).is_none() {
            mem.offset = 0.0;
        }
        return;
    }
    // something in the way: the side it is on costs extra (overtake on the other side)
    let side_of_threat = match cur_j {
        Some((t, Some(k))) => {
            let (p, h) = pm.at(s0 + vp * t);
            let (pb, _) = other_at(&nb[sel[k] as usize], &paths[k], t);
            let l = cross(h, sub(pb, p)) - cur;
            if l > 0.3 { 1.0 } else if l < -0.3 { -1.0 } else { 0.0 }
        }
        _ => 0.0,
    };
    let mut best_clean: Option<(f32, f32)> = None; // (score, offset)
    // the least bad line. A trouble braking SOLVES ranks above every other kind: a standing / same-way / crossing
    // thing I can still stop short of (or slow to its speed) at R_BRAKE_USE of full braking. Otherwise the latest
    // trouble. (2026-11-14 late: with the oncoming car ranked last it aborted an overtake it could no longer brake out
    // of - 53 m left, 75 m needed - and hit the standing car; finishing the overtake was the way out)
    let head_on = |t: f32, k: usize| -> bool {
        let b = &nb[sel[k] as usize];
        let bv = len(b.vel);
        let (_, h) = pm.at(s0 + vp * t);
        bv > 1.0 && dot(b.vel, h) < -0.5 * bv
    };
    let rank = |t: f32, who: Option<usize>| -> f32 {
        let lv = match who {
            Some(k) => {
                if head_on(t, k) {
                    return t;
                }
                let b = &nb[sel[k] as usize];
                let l = dot(b.vel, me.fwd);
                if l > 0.0 { l } else { 0.0 }
            }
            None => 0.0,
        };
        let vc = if v > lv { v - lv } else { 0.0 };
        let room = vp * t - 1.0;
        if vc * vc / (2.0 * PEDAL_DECEL * R_BRAKE_USE) < room { 1000.0 + t } else { t }
    };
    // every line's trouble: (offset, rank, who, time); the line I am on first
    let mut late = [(0.0f32, -1000.0f32, None::<usize>, 0.0f32); 8];
    let mut nl = 0;
    if let Some((t, w)) = cur_j {
        late[0] = (cur, rank(t, w), w, t);
        nl = 1;
    }
    for &o in R_OFFSETS.iter() {
        // R_OFFSETS go from the smallest shift up: once a line is clean, a bigger shift cannot score better
        if o == cur || best_clean.map_or(false, |(sb, _)| fabs(o) >= sb) {
            continue;
        }
        match judge(&sc, o, rays, mem, sc.hz + R_SWITCH) {
            None => {
                let mut score = fabs(o);
                if side_of_threat != 0.0 && o * side_of_threat > 0.0 {
                    score += R_SIDE_COST;
                }
                if best_clean.map_or(true, |(s, _)| score < s) {
                    best_clean = Some((score, o));
                }
            }
            Some((t, who)) => {
                if nl < late.len() {
                    late[nl] = (o, rank(t, who), who, t);
                    nl += 1;
                }
            }
        }
    }
    match best_clean {
        Some((_, o)) => {
            mem.offset = o;
            mem.offset_t = if o != 0.0 { hold } else { 0.0 };
        }
        None => {
            // no clean line: the least bad one (the latest trouble; within R_TIE s of it, the line nearest my route -
            // it brakes in its own lane, not half out of it: the first try stopped 0.2 m off the oncoming car's path)
            let mut top = -1000.0f32;
            for e in late[..nl].iter() {
                if e.1 > top {
                    top = e.1;
                }
            }
            let mut best_late = late[0];
            let mut first = true;
            for e in late[..nl].iter() {
                if e.1 >= top - R_TIE && (first || fabs(e.0) < fabs(best_late.0) - 1e-3) {
                    best_late = *e;
                    first = false;
                }
            }
            // Reckless stays flat out; Aware brakes for what is there (a car: follow it if it goes my way, else stop
            // short of the meeting; a wall / pole: stop short of it)
            let best_late = (best_late.1, best_late.0, best_late.2, best_late.3);
            mem.offset = best_late.1;
            mem.offset_t = if best_late.1 != 0.0 { R_HOLD } else { 0.0 };
            // Aware brakes for it - except a car coming head-on while I am OUT overtaking: braking only keeps me longer
            // in its lane, so it commits (on my own route it brakes: less of a hit, time for the other car to dodge)
            let committed = match best_late.2 {
                Some(k) => best_late.1 != 0.0 && head_on(best_late.3, k),
                None => false,
            };
            if mode == MODE_AWARE && !committed {
                let (t, who) = (best_late.3, best_late.2);
                if let Some(k) = who {
                    let b = &nb[sel[k] as usize];
                    let lv = dot(b.vel, me.fwd);
                    mem.gap_v = if lv > 0.5 && dot(norm(b.vel), me.fwd) > 0.5 { lv } else { 0.0 };
                }
                let g = vp * t - 1.0;
                mem.gap = if g > 0.0 { g } else { 0.0 };
            }
        }
    }
    let _ = len;
}

/// tests: the planner's view now: (o0, vp, route window, back, [(offset, judge)])
#[cfg(test)]
pub(crate) fn debug_judge(me: &Car, mem: &Mem, nb_all: &[Car], rays: &mut dyn Rays)
                          -> (f32, f32, Option<(f32, f32)>, f32, [(f32, Option<(f32, Option<usize>)>); 7]) {
    let pm = route_line(me);
    let mut mem = *mem;
    let v = { let f = me.vfwd(); if f > 0.0 { f } else { 0.0 } };
    let mut sel = [0u8; MAX_NB];
    let mut paths = [Path::of(&Car::EMPTY); MAX_NB];
    let mut n = 0;
    for (i, b) in nb_all.iter().enumerate() {
        if n < sel.len() && minds(me, b) {
            sel[n] = i as u8;
            paths[n] = Path::of(b);
            n += 1;
        }
    }
    let vp = if v > R_V_PLAN { v } else { R_V_PLAN };
    let s0 = pm.s_of(me.pos);
    let (p0, h0) = pm.at(s0);
    let o0 = cross(h0, sub(me.pos, p0));
    let margins = [R_MARGIN; MAX_NB];
    let hz = r_horizon(v, MODE_AWARE);
    let route_hits = cast_line(me, &pm, s0, vp, o0, 0.0, rays, &mut mem, hz);
    let win = route_window(me, &pm, s0, vp, nb_all, &sel[..n], &paths[..n], &margins[..n], &mem, hz);
    let back = match win { Some((_, to)) if to < f32::MAX / 2.0 => to + R_BACK, _ => f32::MAX };
    let sc = Scene { me, pm: &pm, s0, v: vp, o0, nb: nb_all, sel: &sel[..n], paths: &paths[..n], margins: &margins[..n],
                     check_here: true, route_hits, back, hz };
    let mut out = [(0.0, None); 7];
    for (i, &o) in R_OFFSETS.iter().enumerate() {
        out[i] = (o, judge(&sc, o, rays, &mut mem, hz));
    }
    (o0, vp, win, back, out)
}

/// tests: what each candidate line predicts for `me` right now: (offset, first hit time or None, wall), and o0
#[cfg(test)]
pub(crate) fn debug_lines(me: &Car, nb_all: &[Car], rays: &mut dyn Rays, cur: f32) -> (f32, f32, [(f32, Option<f32>, bool); 8]) {
    let pm = route_line(me);
    let v = { let f = me.vfwd(); if f > 0.0 { f } else { 0.0 } };
    let mut sel = [0u8; crate::traffic::MAX_NB];
    let mut paths = [Path::of(&Car::EMPTY); crate::traffic::MAX_NB];
    let mut n = 0;
    for (i, b) in nb_all.iter().enumerate() {
        if n < sel.len() && minds(me, b) {
            sel[n] = i as u8;
            paths[n] = Path::of(b);
            n += 1;
        }
    }
    let s0 = pm.s_of(me.pos);
    let (p0, h0) = pm.at(s0);
    let o0 = cross(h0, sub(me.pos, p0));
    let mut out = [(0.0, None, false); 8];
    for (i, &o) in R_OFFSETS.iter().chain([cur].iter()).enumerate() {
        out[i] = (o, first_hit(me, &pm, s0, v, o0, o, nb_all, &sel[..n], &paths[..n]).map(|h| h.0),
                  line_blocked(me, &pm, s0, v, o0, o, rays, &mut Mem::new()));
    }
    (o0, s0, out)
}

// ------------------------------------------------------------------ traffic going round a standing car (traffic.rs)

/// the cars a TRAFFIC car going round something has to mind: everyone near (the player too), not cars behind me
fn minds_all(me: &Car, b: &Car) -> bool {
    b.id != me.id && dot(sub(b.pos, me.pos), me.fwd) > -(me.half_len + b.half_len)
}

/// is line `o` (my route shifted sideways o m) clean for R_HORIZON s at `v` - cars (the eased move and the line itself)
/// and walls / poles (rays + remembered hits)?
fn clean(me: &Car, mem: &mut Mem, nb_all: &[Car], rays: &mut dyn Rays, v: f32, o: f32, horizon: f32) -> bool {
    let pm = route_line(me);
    let mut sel = [0u8; crate::traffic::MAX_NB];
    let mut paths = [Path::of(&Car::EMPTY); crate::traffic::MAX_NB];
    let mut n = 0;
    for (i, b) in nb_all.iter().enumerate() {
        if n < sel.len() && minds_all(me, b) {
            sel[n] = i as u8;
            paths[n] = Path::of(b);
            n += 1;
        }
    }
    let s0 = pm.s_of(me.pos);
    let (p0, h0) = pm.at(s0);
    let o0 = cross(h0, sub(me.pos, p0));
    first_hit_for(me, &pm, s0, v, o0, o, nb_all, &sel[..n], &paths[..n], horizon).is_none()
        && !line_blocked(me, &pm, s0, v, o0, o, rays, mem)
}

/// GO AROUND (player 2026-11-14 night: "they stop on absolutely no sense" - a car standing beside a turning car, room
/// to pass, and it waited 30 s+): the smallest sideways shift of my route (AROUND_OFFSETS) that is clean at `v`,
/// a shift away from the thing in the way first (`side_of_block`: + = it is on my right). None: no clean line
pub(crate) fn around_line(me: &Car, mem: &mut Mem, nb_all: &[Car], rays: &mut dyn Rays, v: f32, side_of_block: f32,
                          horizon: f32) -> Option<f32> {
    let mut best: Option<(f32, f32)> = None;
    for &o in crate::traffic::AROUND_OFFSETS.iter() {
        let cost = fabs(o) + if side_of_block != 0.0 && o * side_of_block > 0.0 { 0.75 } else { 0.0 };
        if best.map_or(false, |(c, _)| cost >= c) {
            continue;
        }
        if clean(me, mem, nb_all, rays, v, o, horizon) {
            best = Some((cost, o));
        }
    }
    best.map(|(_, o)| o)
}

/// the first of `offsets` (my route shifted sideways, tried in that order) that is clean at `v` for `horizon` s
/// (2026-11-29: A keep right past a car facing me, E the other lane past a dead queue). None: no clean line
pub(crate) fn first_clean(me: &Car, mem: &mut Mem, nb_all: &[Car], rays: &mut dyn Rays, v: f32, offsets: &[f32],
                          horizon: f32) -> Option<f32> {
    offsets.iter().copied().find(|&o| clean(me, mem, nb_all, rays, v, o, horizon))
}

/// is line `o` clean? (a car going round keeps its line while it is)
pub(crate) fn line_clean(me: &Car, mem: &mut Mem, nb_all: &[Car], rays: &mut dyn Rays, v: f32, o: f32, horizon: f32)
                         -> bool {
    clean(me, mem, nb_all, rays, v, o, horizon)
}

/// is my own route (offset 0) clean again, so a car going round can come back?
pub(crate) fn route_clean(me: &Car, mem: &mut Mem, nb_all: &[Car], rays: &mut dyn Rays, v: f32) -> bool {
    clean(me, mem, nb_all, rays, v, 0.0, R_HORIZON)
}

/// tests: for a traffic car going round, each AROUND_OFFSETS line: (offset, first hit (time, along-path s) or None)
#[cfg(test)]
pub(crate) fn debug_around(me: &Car, nb_all: &[Car], v: f32) -> ([(f32, Option<f32>); 7], f32) {
    let pm = route_line(me);
    let mut sel = [0u8; crate::traffic::MAX_NB];
    let mut paths = [Path::of(&Car::EMPTY); crate::traffic::MAX_NB];
    let mut n = 0;
    for (i, b) in nb_all.iter().enumerate() {
        if n < sel.len() && minds_all(me, b) {
            sel[n] = i as u8;
            paths[n] = Path::of(b);
            n += 1;
        }
    }
    let s0 = pm.s_of(me.pos);
    let (p0, h0) = pm.at(s0);
    let o0 = cross(h0, sub(me.pos, p0));
    let mut out = [(0.0, None); 7];
    for (i, &o) in [0.0f32].iter().chain(crate::traffic::AROUND_OFFSETS.iter()).enumerate() {
        out[i] = (o, first_hit_for(me, &pm, s0, v, o0, o, nb_all, &sel[..n], &paths[..n],
                                   std::env::var("DH").ok().and_then(|x| x.parse().ok()).unwrap_or(R_HORIZON)).map(|h| h.0));
    }
    (out, o0)
}
