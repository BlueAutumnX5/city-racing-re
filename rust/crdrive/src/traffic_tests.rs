//! Smart traffic in a simulated world (traffic.rs). A 4-way junction at the origin, right-hand traffic (lanes 1.8 m
//! right of the centre line), routes as points ~4 m apart like the game's GlobalRoute; cars with the game's controls
//! (throttle 0..2000, pedal = brake / REVERSE at a standstill, handbrake, steering -> bicycle model); walls / poles as
//! boxes the rays hit; solid collisions (a car moving into another is stopped; a creeping car pushes a standing one =
//! the "gentle nudge"; anything faster counts as a CRASH). The stock brain (state 2: steer at the aim point x 1.6,
//! throttle (1 - v / target) x 2000) drives every traffic car; smart cars then go through traffic::decide, baseline
//! cars through an emulation of the stock "something ahead?" check (0x00434170).
use crate::traffic::*;

type P = [f32; 2];

fn vlen(a: P) -> f32 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}
fn vsub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn vadd(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn vmul(a: P, k: f32) -> P {
    [a[0] * k, a[1] * k]
}
fn vnorm(a: P) -> P {
    let l = vlen(a);
    if l > 1e-6 { vmul(a, 1.0 / l) } else { [0.0, 1.0] }
}
fn vdot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

const LANE: f32 = 1.8;

/// a straight line of points every 4 m
fn line(a: P, b: P) -> Vec<P> {
    let n = (vlen(vsub(b, a)) / 4.0).ceil().max(1.0) as usize;
    (0..=n).map(|i| vadd(a, vmul(vsub(b, a), i as f32 / n as f32))).collect()
}
/// a quadratic Bezier turn from a (heading in) to b (heading out) with control c
fn bend(a: P, c: P, b: P) -> Vec<P> {
    (1..=6).map(|i| {
        let t = i as f32 / 6.0;
        let u = 1.0 - t;
        [u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1]]
    }).collect()
}
fn join(parts: &[Vec<P>]) -> Vec<P> {
    let mut v: Vec<P> = vec![];
    for p in parts {
        for q in p {
            if v.last().map_or(true, |l| vlen(vsub(*l, *q)) > 0.5) {
                v.push(*q);
            }
        }
    }
    v
}

// the junction's routes (x right / east, z forward / north). Entry lanes: northbound x = +1.8, southbound x = -1.8,
// eastbound z = -1.8, westbound z = +1.8. J = where the turn starts / ends.
const J: f32 = 5.0;
const FAR: f32 = 70.0;
fn north_straight() -> Vec<P> {
    line([LANE, -FAR], [LANE, FAR])
}
fn south_straight() -> Vec<P> {
    line([-LANE, FAR], [-LANE, -FAR])
}
fn east_straight() -> Vec<P> {
    line([-FAR, -LANE], [FAR, -LANE])
}
fn west_straight() -> Vec<P> {
    line([FAR, LANE], [-FAR, LANE])
}
/// from the south, turning LEFT to go west (crosses the southbound lane, ends in the westbound lane)
fn south_left_to_west() -> Vec<P> {
    join(&[line([LANE, -FAR], [LANE, -J]), bend([LANE, -J], [LANE, LANE], [-J, LANE]), line([-J, LANE], [-FAR, LANE])])
}
/// from the north, turning RIGHT to go west (ends in the same westbound lane)
fn north_right_to_west() -> Vec<P> {
    join(&[line([-LANE, FAR], [-LANE, J]), bend([-LANE, J], [-LANE, LANE], [-J, LANE]), line([-J, LANE], [-FAR, LANE])])
}

#[derive(Clone)]
struct Wall {
    lo: P,
    hi: P,
}

#[derive(Clone)]
struct SimCar {
    id: u32,
    role: u8,
    pos: P,
    fwd: P,
    v: f32,
    half_len: f32,
    half_wid: f32,
    route: Vec<P>,
    ri: usize,
    target: f32,
    smart: bool,
    mem: Mem,
    /// the stock check's latch (0x434170 holds its answer for 0.2 s)
    stock_t: f32,
    stock_hit: bool,
    /// a scripted car (racer / parked / the player) just keeps its speed and heading
    scripted: bool,
    reversed: f32,
    honks: u32,
    max_lat: f32,
    min_v: f32,
    /// a racer driving itself through racer::decide_racer in this mode (0 = the plain stock brain)
    racer_mode: u8,
    /// a scripted car's turning rate (rad/s, + = right), and every car's last turning rate (what the game's body has)
    yaw_script: f32,
    yaw_rate: f32,
    /// a steering WOBBLE the others see (+-, flipping every 0.5 s) without this car leaving its line: a bend's wheel
    /// or a correction, as the body's turning rate shows it
    yaw_noise: f32,
    /// its height (m): 0.6 on the ground, deck + 0.6 on a bridge
    y: f32,
    /// a REPLAYED car (a drive log, 2026-11-22): (t, pos, heading, speed m/s signed, height) - it goes where the log
    /// says (past its last sample: straight on at its last velocity), the others see its logged velocity
    track: Vec<(f32, P, P, f32, f32)>,
    vel_now: P,
    /// 2026-11-29: times it turned around and got a new route
    rerouted: u32,
}

impl SimCar {
    fn new(id: u32, route: Vec<P>, at: usize, smart: bool) -> SimCar {
        let pos = route[at];
        let fwd = vnorm(vsub(route[(at + 1).min(route.len() - 1)], pos));
        SimCar { id, role: ROLE_TRAFFIC, pos, fwd, v: 0.0, half_len: 2.1, half_wid: 0.9, route, ri: at + 1, target: 11.0,
                 smart, mem: Mem::new(), stock_t: 0.0, stock_hit: false, scripted: false, reversed: 0.0, honks: 0,
                 max_lat: 0.0, min_v: 0.0, racer_mode: 0, yaw_script: 0.0, yaw_rate: 0.0, yaw_noise: 0.0, y: 0.6,
                 track: Vec::new(), vel_now: [0.0; 2], rerouted: 0 }
    }
    fn scripted(id: u32, role: u8, pos: P, fwd: P, v: f32) -> SimCar {
        let mut c = SimCar::new(id, vec![pos, vadd(pos, vmul(fwd, 400.0))], 0, false);
        c.role = role;
        c.v = v;
        c.scripted = true;
        c
    }
    fn done(&self) -> bool {
        self.ri >= self.route.len() - 1 && vlen(vsub(self.pos, *self.route.last().unwrap())) < 6.0
    }
    fn as_car(&self, holding: bool, waiting_for: u32) -> Car {
        let vel = if self.track.is_empty() { vmul(self.fwd, self.v) } else { self.vel_now };
        let mut c = Car { id: self.id, pos: self.pos, fwd: self.fwd, vel, half_len: self.half_len,
                          half_wid: self.half_wid, role: self.role, physics: true, waiting_for, holding, y: self.y,
                          ..Default::default() };
        c.path[0] = self.pos;
        // the points before path[1], as the game glue gives them (the one passed, then the next): the sim's stock
        // brain moves its target on 4.5 m early, so route[ri - 1] may still be AHEAD; route[ri - 2] is behind
        if self.ri >= 2 && self.ri < self.route.len() {
            c.prev = [self.route[self.ri - 2], self.route[self.ri - 1]];
            c.prev_n = 2;
        } else if self.ri == 1 && self.route.len() > 1 {
            c.prev[0] = self.route[0];
            c.prev_n = 1;
        }
        let mut n = 1;
        for q in self.route.iter().skip(self.ri) {
            if n >= MAX_PTS {
                break;
            }
            c.path[n] = *q;
            n += 1;
        }
        c.path_n = n;
        c
    }
}

struct World {
    cars: Vec<SimCar>,
    walls: Vec<Wall>,
    /// drop zones: with any, smart traffic's rays know the ground (GroundRays)
    drops: Vec<Wall>,
    crashes: u32,
    nudges: u32,
    /// a car's move stopped by another car's body (any speed): two cars meeting nose to nose in the junction
    touches: u32,
    t: f32,
    /// the player's height map (AltitudeMap.dat as floats): with it, smart traffic's rays know the real ground
    alt: Option<std::rc::Rc<Vec<f32>>>,
    /// 2026-11-29: the road network's route after a turn-around (from, heading) - None: straight on
    builder: Option<fn(P, P) -> Vec<P>>,
    /// the last crash: (the car moving into, the car hit, closing speed m/s)
    last_crash: (u32, u32, f32),
}

/// the game's own ground (lib.rs map_ground: bilinear on the 4 m height map); no buildings (cast sees nothing)
struct HeightRays<'a>(&'a [f32]);
impl Rays for HeightRays<'_> {
    fn cast(&mut self, _: V2, _: V2) -> Option<f32> {
        None
    }
    fn ground(&mut self, x: f32, z: f32) -> Option<f32> {
        let fx = (x + 1200.0) * 0.25;
        let fz = (1200.0 - z) * 0.25;
        if !(fx >= 0.0 && fx < 599.0 && fz >= 0.0 && fz < 599.0) {
            return None;
        }
        let (c, r) = (fx as usize, fz as usize);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: usize, cc: usize| self.0[rr * 600 + cc];
        let a = at(r, c) * (1.0 - u) + at(r, c + 1) * u;
        let b = at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u;
        Some(a * (1.0 - v) + b * v)
    }
}

/// segment a -> b against the walls: distance of the first hit
fn ray_walls(walls: &[Wall], a: P, b: P) -> Option<f32> {
    let d = vsub(b, a);
    let l = vlen(d);
    let mut best: Option<f32> = None;
    for w in walls {
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        let mut ok = true;
        for k in 0..2 {
            if d[k].abs() < 1e-9 {
                if a[k] < w.lo[k] || a[k] > w.hi[k] {
                    ok = false;
                }
            } else {
                let (mut u, mut v) = ((w.lo[k] - a[k]) / d[k], (w.hi[k] - a[k]) / d[k]);
                if u > v {
                    std::mem::swap(&mut u, &mut v);
                }
                t0 = t0.max(u);
                t1 = t1.min(v);
            }
        }
        if ok && t0 <= t1 {
            let dist = t0 * l;
            if best.map_or(true, |x| dist < x) {
                best = Some(dist);
            }
        }
    }
    best
}

struct WallRays<'a>(&'a [Wall]);

/// walls + the ground: 0 everywhere, DROP_Y inside a drop zone (a river bank, the gap under a bridge deck)
struct GroundRays<'a> {
    walls: &'a [Wall],
    drops: &'a [Wall],
}
const DROP_Y: f32 = -4.0;
impl Rays for GroundRays<'_> {
    fn cast(&mut self, from: V2, to: V2) -> Option<f32> {
        ray_walls(self.walls, from, to)
    }
    fn ground(&mut self, x: f32, z: f32) -> Option<f32> {
        let inside = self.drops.iter().any(|d| x >= d.lo[0] && x <= d.hi[0] && z >= d.lo[1] && z <= d.hi[1]);
        Some(if inside { DROP_Y } else { 0.0 })
    }
}
impl Rays for WallRays<'_> {
    fn cast(&mut self, from: V2, to: V2) -> Option<f32> {
        ray_walls(self.0, from, to)
    }
}

fn circles(c: &SimCar, pos: P, fwd: P) -> [P; 2] {
    let k = (c.half_len - c.half_wid).max(0.0);
    [vadd(pos, vmul(fwd, k)), vsub(pos, vmul(fwd, k))]
}
fn overlap(a: &SimCar, pa: P, fa: P, b: &SimCar) -> bool {
    for x in circles(a, pa, fa) {
        for y in circles(b, b.pos, b.fwd) {
            if vlen(vsub(x, y)) < a.half_wid + b.half_wid - 0.05 {
                return true;
            }
        }
    }
    false
}
fn in_wall(c: &SimCar, pos: P, fwd: P, walls: &[Wall]) -> bool {
    for x in circles(c, pos, fwd) {
        for w in walls {
            let q = [x[0].clamp(w.lo[0], w.hi[0]), x[1].clamp(w.lo[1], w.hi[1])];
            if vlen(vsub(x, q)) < c.half_wid - 0.05 {
                return true;
            }
        }
    }
    false
}

impl World {
    fn new(cars: Vec<SimCar>, walls: Vec<Wall>) -> World {
        World { cars, walls, drops: vec![], crashes: 0, nudges: 0, touches: 0, t: 0.0, alt: None, builder: None,
                last_crash: (0, 0, 0.0) }
    }

    /// the stock brain (state 2) for car i: aim at the next route point, throttle / pedal for the target speed
    fn stock_brain(&mut self, i: usize) -> Ctrl {
        let c = &mut self.cars[i];
        // the game (0x0043c660) moves its target on once the point is no longer ahead by more than about a car width,
        // however far to the side; the sim's distance-only rule (< 4.5 m) left a car passing 4.2 m beside its route
        // aiming at points behind it after the pass - it turned round into the wreck it had just passed (2026-11-29)
        while c.ri < c.route.len() - 1
            && (vlen(vsub(c.route[c.ri], c.pos)) < 4.5 || vdot(vsub(c.route[c.ri], c.pos), c.fwd) < c.half_wid) {
            c.ri += 1;
        }
        let aim = c.route[c.ri];
        let d = vnorm(vsub(aim, c.pos));
        let lx = vdot(d, right(c.fwd));
        let tgt = if lx.abs() > 0.25 { c.target * 0.55 } else { c.target };
        let mut k = Ctrl { steer: (lx * 1.6).clamp(-1.0, 1.0), ..Default::default() };
        if c.v < tgt {
            k.throttle = (1.0 - c.v.max(0.0) / tgt) * 2000.0;
        } else if c.v > tgt + 0.3 {
            k.pedal = (1.0 - tgt / c.v) * 100.0;
        }
        if c.done() {
            k = Ctrl { handbrake: true, ..Default::default() };
        }
        k
    }

    /// the stock "something ahead?" check (0x00434170) for the baseline: another car's centre in the corridor ahead
    /// (local z from the bumper to a look-ahead, local x not off to the left)
    fn stock_check(&mut self, i: usize, k: &mut Ctrl, dt: f32) {
        let me = self.cars[i].clone();
        let c = &mut self.cars[i];
        c.stock_t += dt;
        if c.stock_t >= 0.2 {
            c.stock_t = 0.0;
            let hit = self.cars.iter().enumerate().any(|(j, b)| {
                let rel = vsub(b.pos, me.pos);
                let (lz, lx) = (vdot(rel, me.fwd), vdot(rel, right(me.fwd)));
                j != i && lz >= me.half_len && lz < me.half_len + 7.0 + me.v.max(0.0) * 1.0 && lx >= -me.half_len && lx < 3.5
            });
            self.cars[i].stock_hit = hit;
        }
        let c = &mut self.cars[i];
        if c.stock_hit {
            k.throttle = 0.0;
            if c.v > 1.0 / 3.6 {
                k.pedal = 100.0;
            }
            k.handbrake = true;
        }
    }

    fn step(&mut self, dt: f32) {
        let n = self.cars.len();
        // replayed cars: where the log has them now (between two samples: linear; past the last: straight on)
        let t_now = self.t;
        for c in self.cars.iter_mut().filter(|c| !c.track.is_empty()) {
            let tr = &c.track;
            let k = tr.iter().position(|s| s.0 > t_now).unwrap_or(tr.len());
            let (a, b) = if k == 0 { (tr[0], tr[1.min(tr.len() - 1)]) } else if k >= tr.len() {
                (tr[tr.len().saturating_sub(2)], tr[tr.len() - 1])
            } else {
                (tr[k - 1], tr[k])
            };
            let span = (b.0 - a.0).max(1e-3);
            // the velocity over +-0.25 s (2026-11-28): the drive log's 10 Hz reads are timed by the reader, not the game's
            // frames, so neighbour samples gave 52 / 132 / 98 km/h for a car going a steady ~100 (the game's own
            // velocity, which the DLL sees, is smooth)
            let (i0, i1) = if k == 0 { (0, 1.min(tr.len() - 1)) } else if k >= tr.len() {
                let last = tr.len() - 1;
                (tr.iter().rposition(|s| s.0 <= tr[last].0 - 0.5).unwrap_or(0), last)
            } else {
                (tr.iter().rposition(|s| s.0 <= a.0 - 0.25).unwrap_or(0),
                 tr.iter().position(|s| s.0 >= b.0 + 0.25).unwrap_or(tr.len() - 1))
            };
            let wspan = (tr[i1].0 - tr[i0].0).max(1e-3);
            let vel = if i1 > i0 { vmul(vsub(tr[i1].1, tr[i0].1), 1.0 / wspan) } else { vmul(vsub(b.1, a.1), 1.0 / span) };
            let f = ((t_now - a.0) / span).max(0.0);
            let pos = if k >= tr.len() { vadd(b.1, vmul(vel, t_now - b.0)) } else { vadd(a.1, vmul(vsub(b.1, a.1), f.min(1.0))) };
            let fwd = if k >= tr.len() { b.2 } else { vnorm(vadd(vmul(a.2, 1.0 - f.min(1.0)), vmul(b.2, f.min(1.0)))) };
            let turn = a.2[0] * b.2[1] - a.2[1] * b.2[0];
            c.yaw_rate = -turn / span; // + = right (right(h) = [h.z, -h.x])
            c.pos = pos;
            c.fwd = fwd;
            c.vel_now = vel;
            c.v = vdot(vel, fwd);
            c.y = if k >= tr.len() { b.4 } else { a.4 + (b.4 - a.4) * f.min(1.0) };
        }
        let mut ctrls = vec![Ctrl::default(); n];
        // decisions first (everyone sees the same snapshot)
        let snap: Vec<(Car, Wait)> = self.cars.iter().map(|c| {
            let mut k = c.as_car(c.mem.holding, c.mem.waiting_for);
            k.waited = c.mem.wait_t;
            k.why = c.mem.why;
            if c.mem.turn.active() {
                // turning round: it does not follow its route - the others predict it by its motion (lib.rs the same)
                k.path_n = 0;
                k.prev_n = 0;
            }
            let flip = if ((self.t * 2.0) as i32) % 2 == 0 { 1.0 } else { -1.0 };
            k.yaw = c.yaw_rate + c.yaw_noise * flip;
            // the glue's Wait (lib.rs cr_traffic): only a car deciding as smart traffic is "known"
            let known = c.smart && !c.scripted && c.track.is_empty() && c.role == ROLE_TRAFFIC;
            let w = if known {
                Wait { for_id: c.mem.waiting_for, why: c.mem.why, stuck: c.mem.stuck_t, moving: c.v.abs() > 0.5, known }
            } else {
                Wait::default()
            };
            (k, w)
        }).collect();
        for i in 0..n {
            if self.cars[i].scripted {
                continue;
            }
            let mut k = self.stock_brain(i);
            if self.cars[i].role == ROLE_RACER {
                // a racer: the stock brain, then (smart racers) decide_racer; never the traffic check
                if self.cars[i].racer_mode > 0 {
                    let me = snap[i].0;
                    let mut near: Vec<(f32, Car)> = snap.iter().filter(|(c, _)| c.id != me.id)
                        // the glue's racer view (lib.rs neighbours, racer_view): racer_key
                        .map(|(c, _)| (crate::racer::racer_key(vsub(c.pos, me.pos), me.fwd, me.vfwd(), vlen(c.vel),
                                                               near_key(vlen(vsub(c.pos, me.pos)), c.role, vlen(c.vel))), *c))
                        .filter(|(k, _)| *k <= NEAR).collect();
                    near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                    let nb: Vec<Car> = near.into_iter().take(MAX_NB).map(|(_, c)| c).collect();
                    let walls = self.walls.clone();
                    let mut rays = WallRays(&walls);
                    let mut mem = self.cars[i].mem;
                    k = crate::racer::decide_racer(&me, &mut mem, &nb, k, dt, &mut rays, self.cars[i].racer_mode);
                    self.cars[i].mem = mem;
                }
            } else if self.cars[i].smart {
                let me = snap[i].0;
                // the glue's choice (lib.rs cr_traffic): near_key <= NEAR, the nearest MAX_NB
                let mut near: Vec<(f32, Car)> = snap.iter().filter(|(c, _)| c.id != me.id)
                    .map(|(c, _)| (near_key(vlen(vsub(c.pos, me.pos)), c.role, vlen(c.vel)), *c))
                    .filter(|(k, _)| *k <= NEAR).collect();
                near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                let nb: Vec<Car> = near.into_iter().take(MAX_NB).map(|(_, c)| c).collect();
                let waits = |id: u32| snap.iter().find(|(c, _)| c.id == id).map_or(Wait::default(), |(_, w)| *w);
                let walls = self.walls.clone();
                let drops = self.drops.clone();
                let mut wr = WallRays(&walls);
                let mut gr = GroundRays { walls: &walls, drops: &drops };
                let alt = self.alt.clone();
                let mut hr = alt.as_ref().map(|a| HeightRays(a.as_slice()));
                let rays: &mut dyn Rays = if let Some(h) = hr.as_mut() { h } else if drops.is_empty() { &mut wr } else { &mut gr };
                let mut mem = self.cars[i].mem;
                let (c, out) = decide(&me, &mut mem, &nb, k, dt, rays, &waits);
                if mem.reroute {
                    // the game's route renewal (lib.rs: route count 0 -> 0x0043c660 builds from the car toward 100 m
                    // along its heading): the test's road network, else straight on along my heading
                    mem.reroute = false;
                    let car = &self.cars[i];
                    let r = match self.builder {
                        Some(b) => b(car.pos, car.fwd),
                        None => line(car.pos, vadd(car.pos, vmul(car.fwd, 80.0))),
                    };
                    self.cars[i].route = r;
                    self.cars[i].ri = 1;
                    self.cars[i].rerouted += 1;
                }
                self.cars[i].mem = mem;
                if out == Out::Honk {
                    self.cars[i].honks += 1;
                }
                k = c;
            } else {
                self.stock_check(i, &mut k, dt);
            }
            ctrls[i] = k;
        }
        // physics
        for i in 0..n {
            let k = ctrls[i];
            let c = self.cars[i].clone();
            if !c.track.is_empty() {
                continue; // replayed: placed from its log above
            }
            let mut v = c.v;
            if !c.scripted {
                if k.handbrake {
                    v = if v > 0.0 { (v - 8.0 * dt).max(0.0) } else { (v + 8.0 * dt).min(0.0) };
                } else if k.pedal > 0.0 {
                    if v > 0.3 {
                        v -= k.pedal / 100.0 * PEDAL_DECEL * dt;
                    } else {
                        v = (v - k.pedal / 100.0 * 2.5 * dt).max(-3.0); // reverse
                    }
                } else if k.throttle > 0.0 {
                    if v < -0.3 {
                        v += 6.0 * dt;
                    } else {
                        v += k.throttle / 2000.0 * 3.5 * dt;
                    }
                }
                v -= v * 0.03 * dt;
            }
            let wheelbase = c.half_len * 1.6;
            let ang = k.steer.clamp(-1.0, 1.0) * STEER_RAD;
            let yaw = if c.scripted { c.yaw_script * dt } else { v / wheelbase * ang.tan() * dt };
            self.cars[i].yaw_rate = yaw / dt;
            let (s, co) = (yaw.sin(), yaw.cos());
            let r = right(c.fwd);
            let nf = vnorm(vadd(vmul(c.fwd, co), vmul(r, s)));
            let np = vadd(c.pos, vmul(nf, v * dt));
            // collisions
            let mut blocked = in_wall(&c, np, nf, &self.walls);
            let mut push: Option<usize> = None;
            for j in 0..n {
                if j != i && overlap(&c, np, nf, &self.cars[j]) && !overlap(&c, c.pos, c.fwd, &self.cars[j]) {
                    let o = &self.cars[j];
                    let rel = (v * nf[0] - o.v * o.fwd[0]).hypot(v * nf[1] - o.v * o.fwd[1]);
                    if rel > 1.5 {
                        self.crashes += 1;
                        self.last_crash = (c.id, o.id, rel);
                    }
                    if o.v.abs() < 0.3 && v.abs() <= NUDGE_SPEED + 0.2 && !o.scripted {
                        push = Some(j);
                    } else {
                        blocked = true;
                        self.touches += 1;
                    }
                }
            }
            if let Some(j) = push {
                // the gentle nudge: the standing car slides along my motion
                let d = vsub(np, c.pos);
                let o = self.cars[j].clone();
                let op = vadd(o.pos, d);
                if !in_wall(&o, op, o.fwd, &self.walls) {
                    self.cars[j].pos = op;
                    self.nudges += 1;
                } else {
                    blocked = true;
                }
            }
            let c = &mut self.cars[i];
            if blocked {
                c.v = 0.0;
            } else {
                c.pos = np;
                c.fwd = nf;
                c.v = v;
            }
            if c.v < -0.2 {
                c.reversed += dt;
            }
            c.min_v = c.min_v.min(c.v);
            if !c.scripted && c.done() {
                // arrived: parked out of the way (the game would drive on along a new route)
                c.v = 0.0;
                c.scripted = true;
                c.pos = [1000.0 + c.id as f32, 1000.0];
            }
        }
        self.t += dt;
    }

    fn run_until(&mut self, secs: f32, dt: f32, mut stop: impl FnMut(&World) -> bool) -> f32 {
        while self.t < secs {
            self.step(dt);
            if stop(self) {
                break;
            }
        }
        self.t
    }
}

/// arrived (and parked off the map) or at the end of its route
fn finished(c: &SimCar) -> bool {
    c.done() || c.pos[1] == 1000.0
}

fn all_done(w: &World) -> bool {
    w.cars.iter().filter(|c| c.route.len() > 2).all(finished)
}

/// two cars timed to reach the junction together: the left-turner from the south, the right-turner from the north,
/// both into the SAME westbound lane (the player's jam)
fn standoff(smart: bool, fps: f32) -> (f32, World) {
    let a = SimCar::new(0x1000, south_left_to_west(), 13, smart);
    let b = SimCar::new(0x2000, north_right_to_west(), 13, smart);
    let mut w = World::new(vec![a, b], vec![]);
    let t = w.run_until(40.0, 1.0 / fps, all_done);
    (t, w)
}

/// INFORMATION only: the stock check here is a simplified corridor, not the game's exact box test, so it cannot prove
/// the game's jam (the player saw it live; the cause is read from the code: DESIGN.txt). Printed for comparison.
#[test]
fn stock_check_standoff_for_comparison() {
    let (t, w) = standoff(false, 60.0);
    println!("emulated stock check: {t:.1} s, crashes {}, done {:?}", w.crashes,
             w.cars.iter().map(|c| c.done() || c.pos[1] == 1000.0).collect::<Vec<_>>());
}

#[test]
fn smart_resolves_the_left_right_standoff() {
    for fps in [30.0f32, 60.0, 144.0] {
        let (t, w) = standoff(true, fps);
        println!("smart at {fps} fps: both through in {t:.1} s, crashes {}, nudges {}", w.crashes, w.nudges);
        assert!(all_done(&w), "{fps} fps: still jammed after {t:.1} s");
        assert_eq!(w.crashes, 0, "{fps} fps: crashed");
        assert!(t < 25.0, "{fps} fps: too slow {t}");
    }
}

#[test]
fn smart_four_way_all_through() {
    let routes = [north_straight(), south_straight(), east_straight(), west_straight()];
    let cars: Vec<SimCar> = routes.iter().enumerate().map(|(i, r)| SimCar::new(0x100 * (i as u32 + 1), r.clone(), 14, true)).collect();
    let mut w = World::new(cars, vec![]);
    let t = w.run_until(60.0, 1.0 / 60.0, all_done);
    println!("4-way: all through in {t:.1} s, crashes {}, nudges {}", w.crashes, w.nudges);
    assert!(all_done(&w), "4-way jammed");
    assert_eq!(w.crashes, 0);
}

/// a queue of 8 behind a car parked in the lane for 6 s: nobody reverses or crashes; all pass after it leaves
#[test]
fn smart_queue_waits_patiently() {
    let route = north_straight();
    let mut cars: Vec<SimCar> = (0..8).map(|i| SimCar::new(0x3000 + i, route.clone(), 15 - i as usize * 2, true)).collect();
    let blocker = SimCar::scripted(0x9000, ROLE_PLAYER, [LANE, 0.0], [0.0, 1.0], 0.0);
    cars.push(blocker);
    let mut w = World::new(cars, vec![]);
    w.run_until(6.0, 1.0 / 60.0, |_| false);
    let n = w.cars.len();
    w.cars[n - 1].v = 12.0; // the parked car drives off
    let t = w.run_until(60.0, 1.0 / 60.0, all_done);
    let rev: f32 = w.cars.iter().map(|c| c.reversed).fold(0.0, f32::max);
    println!("queue: all through at {t:.1} s, crashes {}, longest reversing {rev:.2} s, honks {:?}", w.crashes,
             w.cars.iter().map(|c| c.honks).collect::<Vec<_>>());
    assert!(all_done(&w));
    assert_eq!(w.crashes, 0);
    assert!(rev < 0.05, "a queued car reversed for {rev} s");
}

/// a racer from behind at 144 km/h in the same lane: an ATTENTIVE driver moves over; an inattentive one does not
#[test]
fn racer_from_behind_attentive_moves_over() {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let not = *ids.iter().find(|&&i| !attentive(i)).unwrap();
    for (id, expect) in [(att, true), (not, false)] {
        let mut me = SimCar::new(id, north_straight(), 2, true);
        me.v = 11.0;
        let racer = SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] - 70.0], [0.0, 1.0], 40.0);
        let mut w = World::new(vec![me, racer], vec![]);
        let mut lat = 0.0f32;
        w.run_until(4.0, 1.0 / 60.0, |w| {
            lat = lat.max((w.cars[0].pos[0] - LANE).abs());
            false
        });
        println!("driver {id:#x} attentive {}: moved over {lat:.2} m, crashes {}", attentive(id), w.crashes);
        if expect {
            assert!(lat > 1.0, "attentive driver did not move over ({lat})");
            assert_eq!(w.crashes, 0);
        } else {
            assert!(lat < 0.5, "inattentive driver reacted to something behind it ({lat})");
        }
    }
}

/// a racer crossing the junction at 108 km/h from the side: the traffic car waits for it, no crash
#[test]
fn racer_crossing_ahead_is_given_way() {
    let me = SimCar::new(0x4100, north_straight(), 14, true);
    let racer = SimCar::scripted(0x7778, ROLE_RACER, [-55.0, -LANE], [1.0, 0.0], 30.0);
    let mut w = World::new(vec![me, racer], vec![]);
    w.run_until(20.0, 1.0 / 60.0, all_done);
    println!("crossing racer: crashes {}, me through {}", w.crashes, finished(&w.cars[0]));
    assert_eq!(w.crashes, 0);
    assert!(finished(&w.cars[0]));
}

/// a pole in the lane, the right side free: the car goes around it
#[test]
fn pole_in_lane_is_driven_around() {
    let me = SimCar::new(0x4200, north_straight(), 2, true);
    let pole = Wall { lo: [LANE - 0.3, 10.0], hi: [LANE + 0.3, 10.6] };
    let mut w = World::new(vec![me], vec![pole]);
    let t = w.run_until(30.0, 1.0 / 60.0, all_done);
    println!("pole: through in {t:.1} s, crashes {}", w.crashes);
    assert!(all_done(&w), "stuck at the pole");
}

/// a pole in the lane with walls on both sides: it stops before it, never hits it
#[test]
fn pole_with_no_way_around_stops_short() {
    let me = SimCar::new(0x4300, north_straight(), 2, true);
    let walls = vec![Wall { lo: [LANE - 0.3, 10.0], hi: [LANE + 0.3, 10.6] }, Wall { lo: [LANE + 1.4, -80.0], hi: [LANE + 2.0, 80.0] },
                     Wall { lo: [LANE - 2.0, -80.0], hi: [LANE - 1.4, 80.0] }];
    let mut w = World::new(vec![me], walls);
    w.run_until(12.0, 1.0 / 60.0, |_| false);
    let c = &w.cars[0];
    println!("boxed pole: stopped at z {:.2} (pole at 10), v {:.2}, honks {}", c.pos[1], c.v, c.honks);
    assert!(c.pos[1] + c.half_len < 10.0, "touched the pole");
    assert!(c.v.abs() < 0.5);
}

/// a car parked on the shoulder beside the lane: no false stop
#[test]
fn parked_beside_the_lane_is_no_obstacle() {
    let me = SimCar::new(0x4400, north_straight(), 2, true);
    let parked = SimCar::scripted(0x9100, ROLE_TRAFFIC, [LANE + 3.6, 15.0], [0.0, 1.0], 0.0);
    let mut w = World::new(vec![me, parked], vec![]);
    let mut vmin = f32::MAX;
    w.run_until(12.0, 1.0 / 60.0, |w| {
        let c = &w.cars[0];
        if c.pos[1] > 5.0 && c.pos[1] < 25.0 {
            vmin = vmin.min(c.v);
        }
        false
    });
    println!("parked beside: slowest while passing {vmin:.2} m/s");
    assert!(vmin > 8.0, "slowed for a car beside the road ({vmin})");
}

/// a pile: 5 cars jammed in the junction, heading every which way, each wanting a different exit
fn pile_cars(mk: &dyn Fn(u32, Vec<P>, P, P) -> SimCar) -> Vec<SimCar> {
    vec![
        mk(0x5001, north_straight(), [LANE, -2.5], [0.0, 1.0]),
        mk(0x5002, south_straight(), [-LANE, 2.6], [0.0, -1.0]),
        mk(0x5003, east_straight(), [-2.8, -LANE], [1.0, 0.1]),
        mk(0x5004, west_straight(), [3.2, LANE + 0.3], [-1.0, 0.2]),
        mk(0x5005, south_left_to_west(), [LANE + 0.2, -7.5], [-0.2, 1.0]),
    ]
}

fn pile_mk(id: u32, route: Vec<P>, pos: P, fwd: P) -> SimCar {
    let mut c = SimCar::new(id, route, 0, true);
    // start inside the junction: drop the route points behind
    c.pos = pos;
    c.fwd = vnorm(fwd);
    let mut best = 0;
    for (k, q) in c.route.iter().enumerate() {
        if vlen(vsub(*q, pos)) < vlen(vsub(c.route[best], pos)) {
            best = k;
        }
    }
    c.ri = (best + 1).min(c.route.len() - 1);
    c
}

/// 2026-11-29: the pile, 20 variants (each car nudged up to 0.3 m and 5 deg, deterministic), the rules before 11-29 vs
/// the new: how many cleared, total time, crashes (one fixed layout is chaos: a tenth of a second decides who goes)
fn pile_variants(old: u32, n: u32) -> (u32, f32, u32, u32) {
    let (mut cleared, mut time, mut crashes, mut touches) = (0, 0.0f32, 0, 0);
    for v in 0..n {
        let mut cars = pile_cars(&pile_mk);
        let mut r = v.wrapping_mul(2654435761).wrapping_add(7);
        for c in cars.iter_mut() {
            let mut rnd = || {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                (r % 2001) as f32 / 1000.0 - 1.0
            };
            c.pos = vadd(c.pos, [0.3 * rnd(), 0.3 * rnd()]);
            let a = 0.087 * rnd();
            c.fwd = vnorm(vadd(c.fwd, vmul(right(c.fwd), a)));
            c.mem.old = old;
        }
        let mut w = World::new(cars, vec![]);
        let t = w.run_until(90.0, 1.0 / 60.0, all_done);
        cleared += all_done(&w) as u32;
        time += t;
        crashes += w.crashes;
        touches += w.touches;
    }
    (cleared, time, crashes, touches)
}

#[test]
#[ignore]
fn debug_pile_variants() {
    for (label, old) in [("BEFORE 11-29", OLD_ALL), ("NEW A-H     ", 0)] {
        let (c, t, cr, tc) = pile_variants(old, 20);
        println!("{label}: cleared {c}/20, total time {t:.0} s, crashes {cr}, touches {tc}");
    }
}

/// 2026-11-29: the pile with each new part alone, and the crashes of all of them
#[test]
#[ignore]
fn debug_pile_parts() {
    for (label, on) in [("none", 0u32), ("A", OLD_A), ("B", OLD_B), ("C", OLD_C), ("D", OLD_D), ("E", OLD_E), ("F", OLD_F),
                        ("all", OLD_ALL)] {
        let mut w = World::new(pile_cars(&pile_mk), vec![]);
        set_old(&mut w, OLD_ALL & !on);
        let mut last = 0;
        while w.t < 90.0 && !all_done(&w) {
            w.step(1.0 / 60.0);
            if w.crashes != last {
                last = w.crashes;
                let (a, b, rel) = w.last_crash;
                let st = |id: u32| w.cars.iter().find(|c| c.id == id).map(|c| format!(
                    "{:#x} ({:5.1},{:5.1}) h ({:5.2},{:5.2}) turn {}/{} esc {:.1}/{} knot {:#x} around {} off {:.1} face {} back {}",
                    c.id, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.mem.turn.i, c.mem.turn.n, c.mem.escape.left,
                    c.mem.escape.reverse, c.mem.knot_for, c.mem.around, c.mem.offset, c.mem.face_pair, c.mem.backoff)).unwrap_or_default();
                println!("   [{label}] crash t {:.1} {rel:.1} m/s: {} INTO {}", w.t, st(a), st(b));
            }
        }
        println!("only {label:4} new: {} at {:.1} s, crashes {}, nudges {}", if all_done(&w) { "cleared" } else { "STUCK" }, w.t,
                 w.crashes, w.nudges);
    }
}

/// a pile: 5 cars jammed in the junction, heading every which way, each wanting a different exit
#[test]
fn smart_clears_a_pile() {
    let cars = pile_cars(&pile_mk);
    let mut w = World::new(cars, vec![]);
    let t = w.run_until(90.0, 1.0 / 60.0, all_done);
    let stuck: Vec<u32> = w.cars.iter().filter(|c| !c.done() && c.pos[1] != 1000.0).map(|c| c.id).collect();
    println!("pile: cleared in {t:.1} s, crashes {}, nudges {}, still stuck {stuck:x?}", w.crashes, w.nudges);
    assert!(stuck.is_empty(), "pile not cleared");
    assert_eq!(w.crashes, 0);
}

/// free road: smart driving is the stock driving (same arrival time)
#[test]
fn free_flow_is_unchanged() {
    let mut times = vec![];
    for smart in [false, true] {
        let c = SimCar::new(0x6000, south_left_to_west(), 0, smart);
        let mut w = World::new(vec![c], vec![]);
        times.push(w.run_until(60.0, 1.0 / 60.0, all_done));
    }
    println!("free flow: stock {:.2} s, smart {:.2} s", times[0], times[1]);
    assert!((times[1] - times[0]).abs() < 0.05 * times[0]);
}

/// cost: 128 traffic cars in a 200 m square, every one deciding every frame
#[test]
fn decide_is_cheap() {
    let mut cars = vec![];
    for i in 0..128u32 {
        let (x, z) = ((i % 16) as f32 * 12.0 - 90.0, (i / 16) as f32 * 25.0 - 90.0);
        let route = line([x, z], [x, z + 300.0]);
        let mut c = SimCar::new(0x10000 + i * 0x100, route, 0, true);
        c.v = 8.0;
        c.mem.old = std::env::var("COST_OLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0); // 2026-11-29: old vs new
        cars.push(c);
    }
    let mut w = World::new(cars, vec![]);
    let t0 = std::time::Instant::now();
    let frames = 120;
    for _ in 0..frames {
        w.step(1.0 / 60.0);
    }
    let per = t0.elapsed().as_secs_f64() / (frames as f64 * 128.0) * 1e6;
    println!("decide + sim: {per:.1} us per car per frame (128 cars: {:.2} ms a frame)", per * 128.0 / 1000.0);
    assert!(per < 60.0, "{per} us");
}

#[test]
#[ignore]
fn debug_four_way() {
    let routes = [north_straight(), south_straight(), east_straight(), west_straight()];
    let cars: Vec<SimCar> = routes.iter().enumerate().map(|(i, r)| SimCar::new(0x100 * (i as u32 + 1), r.clone(), 14, true)).collect();
    let mut w = World::new(cars, vec![]);
    let mut next = 0.0;
    while w.t < 20.0 {
        w.step(1.0 / 60.0);
        if w.t >= next {
            next += 1.0;
            for c in &w.cars {
                println!("t {:4.1} {:#x} pos ({:6.1},{:6.1}) v {:5.2} gap {:7.1} wait_for {:#x} wait_t {:4.1} hold {} esc {:.1} rev {} humble {:.1} boxed {}",
                         w.t, c.id, c.pos[0], c.pos[1], c.v, c.mem.gap.min(999.0), c.mem.waiting_for, c.mem.wait_t, c.mem.holding,
                         c.mem.escape.left, c.mem.escape.reverse, c.mem.humble, c.mem.boxed_in);
            }
        }
    }
}

#[test]
#[ignore]
fn debug_four_way_end() {
    let routes = [north_straight(), south_straight(), east_straight(), west_straight()];
    let cars: Vec<SimCar> = routes.iter().enumerate().map(|(i, r)| SimCar::new(0x100 * (i as u32 + 1), r.clone(), 14, true)).collect();
    let mut w = World::new(cars, vec![]);
    w.run_until(40.0, 1.0 / 60.0, all_done);
    for c in &w.cars {
        println!("{:#x} done {} ri {}/{} pos ({:.1},{:.1}) last ({:.1},{:.1}) v {:.2}", c.id, c.done(), c.ri, c.route.len(), c.pos[0], c.pos[1],
                 c.route.last().unwrap()[0], c.route.last().unwrap()[1], c.v);
    }
}

#[test]
#[ignore]
fn debug_queue() {
    let route = north_straight();
    let mut cars: Vec<SimCar> = (0..8).map(|i| SimCar::new(0x3000 + i, route.clone(), 15 - i as usize * 2, true)).collect();
    cars.push(SimCar::scripted(0x9000, ROLE_PLAYER, [LANE, 0.0], [0.0, 1.0], 0.0));
    let mut w = World::new(cars, vec![]);
    let mut next = 0.0;
    while w.t < 16.0 {
        if w.t >= 6.0 && w.cars[8].v == 0.0 {
            w.cars[8].v = 12.0;
        }
        w.step(1.0 / 60.0);
        if w.t >= next {
            next += 1.0;
            for c in w.cars.iter().take(3) {
                println!("t {:4.1} {:#x} z {:6.1} v {:5.2} gap {:6.1} wf {:#x} why {} wait {:4.1} hold {} esc {:.1}/{} first {:.1} crashes {}",
                         w.t, c.id, c.pos[1], c.v, c.mem.gap.min(999.0), c.mem.waiting_for, c.mem.why, c.mem.wait_t, c.mem.holding,
                         c.mem.escape.left, c.mem.escape.reverse, c.mem.first, w.crashes);
            }
        }
    }
}

#[test]
#[ignore]
fn debug_racer() {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 2, true);
    me.v = 11.0;
    let racer = SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] - 70.0], [0.0, 1.0], 40.0);
    let mut w = World::new(vec![me, racer], vec![]);
    let mut last = 0;
    let mut next = 0.0;
    while w.t < 4.0 {
        w.step(1.0 / 60.0);
        if w.crashes != last || w.t >= next {
            if w.t >= next { next += 0.25; }
            let (a, b) = (&w.cars[0], &w.cars[1]);
            println!("t {:4.2} me ({:5.2},{:6.1}) h ({:5.2},{:5.2}) v {:5.2} off {:4.1}/{:3.1} gap {:6.1} | racer ({:5.2},{:6.1}) | crashes {}",
                     w.t, a.pos[0], a.pos[1], a.fwd[0], a.fwd[1], a.v, a.mem.offset, a.mem.offset_t, a.mem.gap.min(999.0), b.pos[0], b.pos[1], w.crashes);
            last = w.crashes;
        }
    }
}

#[test]
#[ignore]
fn debug_frozen_standoff() {
    let mut a = SimCar::new(0x1000, south_left_to_west(), 17, true);
    let mut b = SimCar::new(0x2000, north_right_to_west(), 16, true);
    a.v = 5.0;
    b.v = 5.0;
    println!("a pos {:?} b pos {:?} a route len {} idx {}", a.pos, b.pos, a.route.len(), a.ri);
    let (ca, cb) = (a.as_car(false, 0), b.as_car(false, 0));
    println!("a path {:?}", &ca.path[..ca.path_n]);
    let mut ma = Mem::new();
    let mut mb = Mem::new();
    let k = Ctrl { throttle: 2000.0, ..Default::default() };
    for _ in 0..30 {
        let (oa, _) = decide(&ca, &mut ma, &[cb], k, 1.0 / 60.0, &mut NoRays, &|_| Wait::default());
        let (ob, _) = decide(&cb, &mut mb, &[ca], k, 1.0 / 60.0, &mut NoRays, &|_| Wait::default());
        let _ = (oa, ob);
    }
    println!("a: gap {:.1} wait_for {:#x} why {}  | b: gap {:.1} wait_for {:#x} why {}", ma.gap.min(999.0), ma.waiting_for, ma.why,
             mb.gap.min(999.0), mb.waiting_for, mb.why);
}

// ------------------------------------------------------------------ right turns with a car on the right (player 2026-11-14)
/// from the south, turning RIGHT to go east (ends in the eastbound lane z = -1.8)
fn south_right_to_east() -> Vec<P> {
    join(&[line([LANE, -FAR], [LANE, -J]), bend([LANE, -J], [LANE, -LANE], [J, -LANE]), line([J, -LANE], [FAR, -LANE])])
}

/// the right-turner from the south and one other car near the corner on its right; (label, other car)
fn right_turn_cases() -> Vec<(&'static str, SimCar)> {
    let mut v = vec![];
    // waiting at the east arm's stop line (westbound lane), standing: it is not in my way at all
    v.push(("standing at the east stop line", SimCar::scripted(0x9201, ROLE_TRAFFIC, [J + 3.0, LANE], [-1.0, 0.0], 0.0)));
    // the same, a little forward into the junction (the game's stop points are rough)
    v.push(("standing 2 m into the junction", SimCar::scripted(0x9202, ROLE_TRAFFIC, [J + 1.0, LANE], [-1.0, 0.0], 0.0)));
    // parked at the kerb on the right just before the corner
    v.push(("parked at the right kerb before the corner", SimCar::scripted(0x9203, ROLE_TRAFFIC, [LANE + 2.6, -12.0], [0.0, 1.0], 0.0)));
    // a car beside me on the right, waiting to turn right too (two cars side by side at the corner)
    v.push(("beside me on the right, standing", SimCar::scripted(0x9204, ROLE_TRAFFIC, [LANE + 2.4, -9.0], [0.0, 1.0], 0.0)));
    // coming from the right, westbound, driving straight through slowly
    let mut w = SimCar::new(0x9205, west_straight(), 15, false);
    w.scripted = true;
    w.v = 4.0;
    w.role = ROLE_TRAFFIC;
    v.push(("coming from the right, straight on", w));
    v
}

fn run_right_turn(other: SimCar, smart_other: bool) -> (f32, World) {
    let me = SimCar::new(0xA100, south_right_to_east(), 14, true);
    let mut o = other;
    if smart_other {
        o.scripted = false;
        o.smart = true;
    }
    let mut w = World::new(vec![me, o], vec![]);
    let t = w.run_until(40.0, 1.0 / 60.0, |w| finished(&w.cars[0]));
    (t, w)
}

#[test]
#[ignore]
fn debug_right_turn() {
    let old: u32 = std::env::var("OLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    for (label, other) in right_turn_cases() {
        let mut me = SimCar::new(0xA100, south_right_to_east(), 14, true);
        me.mem.old = old;
        let mut w = World::new(vec![me, other], vec![]);
        let mut next = 0.0;
        println!("== {label}");
        while w.t < 30.0 && !finished(&w.cars[0]) {
            w.step(1.0 / 60.0);
            if w.t >= next {
                next += 1.0;
                let c = &w.cars[0];
                println!("  t {:4.1} me ({:5.1},{:6.1}) v {:5.2} gap {:6.1} wf {:#x} why {} wait {:4.1} esc {:.1}/{} off {:.1} crashes {}",
                         w.t, c.pos[0], c.pos[1], c.v, c.mem.gap.min(999.0), c.mem.waiting_for, c.mem.why, c.mem.wait_t,
                         c.mem.escape.left, c.mem.escape.reverse, c.mem.offset, w.crashes);
            }
        }
        println!("  -> {} at {:.1} s, crashes {}", if finished(&w.cars[0]) { "THROUGH" } else { "STUCK" }, w.t, w.crashes);
    }
}

/// how fast an attentive driver gets out of a racer's way: time until 2 m to the side, at several own speeds
fn dodge_time(my_v: f32, racer_back: f32) -> (Option<f32>, u32, f32) {
    dodge_time_way(my_v, racer_back, false)
}

/// head_on: the racer comes AT me in my lane (from ahead, the wrong way) instead of from behind
fn dodge_time_way(my_v: f32, racer_back: f32, head_on: bool) -> (Option<f32>, u32, f32) {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 6, true);
    me.v = my_v;
    let racer = if head_on {
        SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] + racer_back], [0.0, -1.0], 40.0)
    } else {
        SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] - racer_back], [0.0, 1.0], 40.0)
    };
    let mut w = World::new(vec![me, racer], vec![]);
    let mut when = None;
    let mut slowest = f32::MAX;
    w.run_until(5.0, 1.0 / 60.0, |w| {
        let c = &w.cars[0];
        if w.t > 0.2 {
            slowest = slowest.min(c.v);
        }
        if when.is_none() && (c.pos[0] - LANE).abs() > 2.0 {
            when = Some(w.t);
        }
        false
    });
    (when, w.crashes, slowest)
}

#[test]
#[ignore]
fn debug_dodge_speed() {
    for head_on in [false, true] {
        for v in [0.0f32, 3.0, 6.0, 11.0] {
            for back in [50.0f32, 80.0, 100.0, 140.0] {
                let (t, crashes, slow) = dodge_time_way(v, back, head_on);
                println!("{} my speed {v:4.1} m/s, racer {back} m away at 40 m/s: 2 m aside after {t:?} s, crashes {crashes}, slowest {slow:.2}",
                         if head_on { "HEAD-ON" } else { "behind " });
            }
        }
    }
}

#[test]
#[ignore]
fn debug_dodge_trace() {
    let v0: f32 = std::env::var("DV").ok().and_then(|s| s.parse().ok()).unwrap_or(11.0);
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 6, true);
    me.v = v0;
    let back: f32 = std::env::var("DB").ok().and_then(|s| s.parse().ok()).unwrap_or(50.0);
    let racer = if std::env::var("DH").is_ok() {
        SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] + back], [0.0, -1.0], 40.0)
    } else {
        SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] - back], [0.0, 1.0], 40.0)
    };
    let mut w = World::new(vec![me, racer], vec![]);
    let mut next = 0.0;
    let mut last = 0;
    while w.t < 4.0 {
        w.step(1.0 / 60.0);
        if w.t >= next || w.crashes != last {
            next += 0.1;
            last = w.crashes;
            let (a, b) = (&w.cars[0], &w.cars[1]);
            println!("t {:4.2} me ({:5.2},{:6.1}) h ({:5.2},{:5.2}) v {:5.2} off {:4.1}/{:3.1} dodging {} gap {:6.1} | racer z {:6.1} | crashes {}",
                     w.t, a.pos[0], a.pos[1], a.fwd[0], a.fwd[1], a.v, a.mem.offset, a.mem.offset_t, a.mem.dodging,
                     a.mem.gap.min(999.0), b.pos[1], w.crashes);
        }
    }
}

/// player 2026-11-14 ("terrible when there is a car to the right sides near intersection when the traffic wants to go
/// to the right"): a car standing on my right near the junction - at the cross street's stop line, in the junction,
/// parked at the kerb, beside me - or one crossing from the right: the right-turner goes as on an empty junction.
/// Before: parked-at-the-kerb and beside-me stopped it dead (gap 0, "following" a car beside it), escapes every 9 s,
/// still stuck after 30 s
#[test]
fn right_turn_with_a_car_on_the_right() {
    let (free, _) = {
        let me = SimCar::new(0xA100, south_right_to_east(), 14, true);
        let mut w = World::new(vec![me], vec![]);
        let t = w.run_until(40.0, 1.0 / 60.0, |w| finished(&w.cars[0]));
        (t, w)
    };
    for (label, other) in right_turn_cases() {
        let (t, w) = run_right_turn(other, false);
        println!("{label}: through in {t:.1} s (empty junction {free:.1} s), crashes {}", w.crashes);
        assert!(finished(&w.cars[0]), "{label}: stuck");
        assert_eq!(w.crashes, 0, "{label}: crashed");
        assert!(t < free + 1.0, "{label}: {t:.1} s, empty junction {free:.1} s");
    }
}

/// 2026-11-29: trace of the case below with Mem.old = env OLD (the parts switched back to the old rules)
#[test]
#[ignore]
fn debug_right_turn_into_standing() {
    let old: u32 = std::env::var("OLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut me = SimCar::new(0xA200, south_right_to_east(), 14, true);
    me.mem.old = old;
    let queued = SimCar::scripted(0x9301, ROLE_TRAFFIC, [J + 6.0, -LANE], [1.0, 0.0], 0.0);
    let mut w = World::new(vec![me, queued], vec![]);
    let mut next = 0.0;
    let mut last = 0;
    while w.t < 15.0 {
        w.step(1.0 / 60.0);
        if w.t >= next || w.crashes != last {
            next += 0.5;
            last = w.crashes;
            let c = &w.cars[0];
            println!("t {:5.2} me ({:5.1},{:5.1}) h ({:5.2},{:5.2}) v {:5.2} gap {:6.1} wf {:#x} why {} wait {:4.1} stuck {:4.1} esc {:.1}/{} off {:4.1} around {} av {:.1} face {} pass {:#x} turn {}/{} crashes {}",
                     w.t, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.v, c.mem.gap.min(999.0), c.mem.waiting_for, c.mem.why,
                     c.mem.wait_t, c.mem.stuck_t, c.mem.escape.left, c.mem.escape.reverse, c.mem.offset, c.mem.around,
                     c.mem.around_v, c.mem.face, c.mem.pass_head, c.mem.turn.i, c.mem.turn.n, w.crashes);
        }
    }
}

/// ... but a car standing in the lane I turn INTO is in my way: I stop before it, never touch it
#[test]
fn right_turn_into_a_standing_car_waits() {
    let me = SimCar::new(0xA200, south_right_to_east(), 14, true);
    let queued = SimCar::scripted(0x9301, ROLE_TRAFFIC, [J + 6.0, -LANE], [1.0, 0.0], 0.0);
    let mut w = World::new(vec![me, queued], vec![]);
    w.run_until(15.0, 1.0 / 60.0, |_| false);
    let c = &w.cars[0];
    println!("standing car around the corner: stopped at ({:.1}, {:.1}), v {:.2}, crashes {}", c.pos[0], c.pos[1], c.v, w.crashes);
    assert_eq!(w.crashes, 0);
    assert!(!finished(c));
}

/// two lanes the same way, both cars standing side by side at the corner, both smart: I turn right across the lane of
/// the one on my right, which goes straight on. Both get through, nobody crashes
#[test]
fn right_turn_beside_a_smart_car_going_straight() {
    let me = SimCar::new(0xA300, south_right_to_east(), 14, true);
    let other = SimCar::new(0xA301, line([LANE + 3.6, -FAR], [LANE + 3.6, FAR]), 14, true);
    let mut w = World::new(vec![me, other], vec![]);
    let t = w.run_until(40.0, 1.0 / 60.0, all_done);
    println!("side by side: both through in {t:.1} s, crashes {}, nudges {}", w.crashes, w.nudges);
    assert!(all_done(&w));
    assert_eq!(w.crashes, 0);
}

/// player 2026-11-14: "when they give way to the menace racers and police chasing or myself, they do it a bit slow.
/// Maybe make it throttle a bit to the side?" A racer at 144 km/h, 80 m off, from behind (attentive driver) or head-on
/// in my lane: 2 m aside in time and no crash, at a crawl (3 m/s) and at town speed. Before: 3 m/s from behind 2.0 s
/// and a crash at 50 m; head-on the car braked to a stop in the racer's way (a 45 m look saw a racer 1.1 s out)
#[test]
fn moving_over_for_a_racer_is_quick() {
    for head_on in [false, true] {
        for v in [3.0f32, 11.0] {
            let (t, crashes, _) = dodge_time_way(v, 80.0, head_on);
            println!("{} at {v} m/s: 2 m aside after {t:?} s, crashes {crashes}", if head_on { "head-on" } else { "behind " });
            assert_eq!(crashes, 0, "head_on {head_on} v {v}: crashed");
            let t = t.expect("never moved over");
            assert!(t < 1.6, "head_on {head_on} v {v}: {t:.2} s to move over");
        }
    }
}

#[test]
#[ignore]
fn debug_pile() {
    let mut w = World::new(pile_cars(&pile_mk), vec![]);
    let mut next = 0.0;
    while w.t < 14.0 {
        w.step(1.0 / 60.0);
        if w.t >= next {
            next += 1.0;
            for c in &w.cars {
                println!("t {:4.1} {:#x} ({:5.1},{:5.1}) v {:5.2} gap {:6.1} wf {:#x} why {} wait {:4.1} wedged {:3.1} esc {:.1}/{} boxed {} humble {:.1} first {:.1}",
                         w.t, c.id, c.pos[0], c.pos[1], c.v, c.mem.gap.min(999.0), c.mem.waiting_for, c.mem.why, c.mem.wait_t,
                         c.mem.wedged_t, c.mem.escape.left, c.mem.escape.reverse, c.mem.boxed_in, c.mem.humble, c.mem.first);
            }
        }
    }
}

// ------------------------------------------------------------------ aware racers (racer.rs, player 2026-11-14)
// NOTE: a mode-0 racer here is the plain stock brain WITHOUT the shipped last-moment swerve (not emulated): its crash
// counts are no statement about the shipped game, only Reckless / Aware are measured.

fn racer(id: u32, route: Vec<P>, at: usize, v: f32, mode: u8) -> SimCar {
    let mut c = SimCar::new(id, route, at, false);
    c.role = ROLE_RACER;
    c.v = v;
    c.target = 34.0;
    c.racer_mode = mode;
    c
}

fn scripted_on(id: u32, role: u8, pos: P, fwd: P, v: f32) -> SimCar {
    SimCar::scripted(id, role, pos, fwd, v)
}

/// (crashes, did the racer get past z = past_z, the racer's slowest speed after 0.5 s)
fn racer_run(mut cars: Vec<SimCar>, walls: Vec<Wall>, secs: f32, past_z: f32) -> (u32, bool, f32) {
    cars[0].min_v = cars[0].v;
    let mut w = World::new(cars, walls);
    let mut slow = f32::MAX;
    w.run_until(secs, 1.0 / 60.0, |w| {
        if w.t > 0.5 {
            slow = slow.min(w.cars[0].v);
        }
        false
    });
    let past = w.cars[0].pos[1] > past_z || w.cars[0].pos[1] == 1000.0;
    (w.crashes, past, slow)
}

/// a slow traffic car (8 m/s, it does not react) in my lane, the other lane free: both modes overtake, no crash
#[test]
fn racer_overtakes_a_slow_car() {
    for mode in [1u8, 2] {
        let me = racer(0xB100, north_straight(), 2, 30.0, mode);
        let slow = scripted_on(0x9401, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 8.0);
        let (crashes, past, slowest) = racer_run(vec![me, slow], vec![], 6.0, 40.0);
        println!("mode {mode}: crashes {crashes}, past {past}, slowest {slowest:.1} m/s");
        assert_eq!(crashes, 0, "mode {mode}");
        assert!(past, "mode {mode}: did not get past");
    }
}

/// boxed in: the slow car in my lane AND an oncoming car in the other lane meeting me there, walls at the road edges:
/// Aware brakes, follows, passes after the oncoming car; Reckless never lifts off (allowed to crash: its choice)
#[test]
fn aware_racer_brakes_when_boxed_in() {
    let walls = vec![Wall { lo: [LANE + 1.6, -90.0], hi: [LANE + 2.2, 90.0] }, Wall { lo: [-LANE - 2.2, -90.0], hi: [-LANE - 1.6, 90.0] }];
    for mode in [1u8, 2] {
        let me = racer(0xB200, north_straight(), 2, 30.0, mode);
        let slow = scripted_on(0x9402, ROLE_TRAFFIC, [LANE, -20.0], [0.0, 1.0], 8.0);
        let oncoming = scripted_on(0x9403, ROLE_TRAFFIC, [-LANE, 40.0], [0.0, -1.0], 12.0);
        let (crashes, past, slowest) = racer_run(vec![me, slow, oncoming], walls.clone(), 12.0, 60.0);
        println!("mode {mode}: crashes {crashes}, past {past}, slowest {slowest:.1} m/s");
        if mode == 2 {
            assert_eq!(crashes, 0, "aware racer crashed");
            assert!(past, "aware racer never got past");
            assert!(slowest < 12.0, "aware racer did not brake ({slowest})");
        }
    }
}

/// a traffic car crossing the junction in front of me (it does not react): Aware gets through without a crash
#[test]
fn aware_racer_misses_a_crossing_car() {
    for mode in [1u8, 2] {
        let me = racer(0xB300, north_straight(), 8, 25.0, mode);
        // timed to be in the junction when I get there (me ~38 m off at 25 m/s: 1.5 s; it 12 m off at 8 m/s)
        let crossing = scripted_on(0x9404, ROLE_TRAFFIC, [-12.0, -LANE], [1.0, 0.0], 8.0);
        let (crashes, past, slowest) = racer_run(vec![me, crossing], vec![], 6.0, 30.0);
        println!("mode {mode}: crashes {crashes}, past {past}, slowest {slowest:.1} m/s");
        if mode == 2 {
            assert_eq!(crashes, 0, "aware racer hit the crossing car");
            assert!(past);
        }
    }
}

/// a pole in my lane: both modes go around it (rays), never into it
#[test]
fn racer_goes_around_a_pole() {
    for mode in [1u8, 2] {
        let me = racer(0xB400, north_straight(), 2, 25.0, mode);
        let pole = Wall { lo: [LANE - 0.3, 10.0], hi: [LANE + 0.3, 10.6] };
        let mut w = World::new(vec![me], vec![pole]);
        let mut stopped = false;
        w.run_until(6.0, 1.0 / 60.0, |w| {
            if w.t > 0.5 && w.cars[0].v < 1.0 && w.cars[0].pos[1] != 1000.0 {
                stopped = true;
            }
            false
        });
        println!("mode {mode}: at z {:.1}, hit the pole {stopped}", w.cars[0].pos[1]);
        assert!(!stopped, "mode {mode}: ran into the pole");
    }
}

/// with SMART traffic (which moves over for racers): no crash, no mirror dance
#[test]
fn racer_and_smart_traffic_get_along() {
    for mode in [1u8, 2] {
        for t_id in [0x40u32, 0x80, 0xC0] {
            let me = racer(0xB500, north_straight(), 2, 30.0, mode);
            let mut car = SimCar::new(t_id, north_straight(), 14, true);
            car.v = 8.0;
            let (crashes, past, _) = racer_run(vec![me, car], vec![], 8.0, 45.0);
            println!("mode {mode}, traffic {t_id:#x} (attentive {}): crashes {crashes}, past {past}", attentive(t_id));
            assert_eq!(crashes, 0, "mode {mode} traffic {t_id:#x}");
            assert!(past);
        }
    }
}

/// the player's choice: aware racers do NOT avoid the player's car ("races you, may bump / block")
#[test]
fn aware_racer_still_fights_the_player() {
    let me = racer(0xB600, north_straight(), 2, 30.0, 2);
    let player = scripted_on(0x9405, ROLE_PLAYER, [LANE, 0.0], [0.0, 1.0], 8.0);
    let (crashes, _, _) = racer_run(vec![me, player], vec![], 4.0, 40.0);
    println!("aware racer behind a slow player: crashes {crashes} (it does not avoid you)");
    assert!(crashes > 0);
}

/// nothing around: a smart racer drives exactly like the stock brain (same controls, same time)
#[test]
fn racer_free_flow_is_stock() {
    let mut zs = vec![];
    for mode in [0u8, 1, 2] {
        let me = racer(0xB700, north_straight(), 2, 20.0, mode);
        let mut w = World::new(vec![me], vec![]);
        w.run_until(5.0, 1.0 / 60.0, |_| false);
        zs.push((w.cars[0].pos, w.cars[0].v));
    }
    println!("free flow: {zs:?}");
    assert!(zs.iter().all(|z| z == &zs[0]));
}

/// the player's report 2026-11-14 late: "the Aware Racer AI ... stops, goes backwards for some reason if theres traffic
/// on just 1 side. Worse if theres more or blocking the road". Kerbs at both road edges (3.4 m from the centre).
/// (label, cars after the racer); the racer comes at 30 m/s from z = -FAR + 8.
fn racer_cases() -> Vec<(&'static str, Vec<SimCar>)> {
    let mut v: Vec<(&'static str, Vec<SimCar>)> = vec![];
    v.push(("oncoming car in the other lane", vec![scripted_on(0x9501, ROLE_TRAFFIC, [-LANE, 30.0], [0.0, -1.0], 11.0)]));
    v.push(("car parked in the other lane", vec![scripted_on(0x9502, ROLE_TRAFFIC, [-LANE, 0.0], [0.0, 1.0], 0.0)]));
    v.push(("slow car in my lane, other lane free", vec![scripted_on(0x9503, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 6.0)]));
    v.push(("same-way car beside, left lane", vec![scripted_on(0x9504, ROLE_TRAFFIC, [-LANE, -20.0], [0.0, 1.0], 9.0)]));
    v.push(("car standing in my lane + oncoming", vec![scripted_on(0x9505, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 0.0),
                                                     scripted_on(0x9506, ROLE_TRAFFIC, [-LANE, 60.0], [0.0, -1.0], 11.0)]));
    v.push(("slow car in my lane + oncoming", vec![scripted_on(0x9507, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 6.0),
                                                 scripted_on(0x9508, ROLE_TRAFFIC, [-LANE, 60.0], [0.0, -1.0], 11.0)]));
    let mut smart = vec![];
    for (k, (x, z, fwd)) in [(LANE, 0.0, 1.0), (-LANE, 40.0, -1.0), (LANE, 35.0, 1.0), (-LANE, 90.0, -1.0)].iter().enumerate() {
        let route = if *fwd > 0.0 { north_straight() } else { line([-LANE, FAR], [-LANE, -FAR]) };
        let at = route.iter().enumerate().min_by(|a, b| vlen(vsub(*a.1, [*x, *z])).partial_cmp(&vlen(vsub(*b.1, [*x, *z]))).unwrap()).unwrap().0;
        let mut c = SimCar::new(0x40 * (k as u32 + 1), route, at, true);
        c.v = 9.0;
        smart.push(c);
    }
    v.push(("smart traffic, both lanes", smart));
    // 82 m ahead: a racer at 30 m/s needs 64 m to stop (62 m was physics, not a decision: it braked flat out at once)
    v.push(("road blocked 4 s (two standing cars)", vec![scripted_on(0x9509, ROLE_TRAFFIC, [LANE, 20.0], [0.0, 1.0], 0.0),
                                                       scripted_on(0x950A, ROLE_TRAFFIC, [-LANE, 20.0], [0.0, 1.0], 0.0)]));
    v
}

/// (stood s, reversed s, crashes, touches, got past z 60, slowest after 0.5 s)
fn racer_case(mode: u8, others: Vec<SimCar>, blocked_for: Option<f32>) -> (f32, f32, u32, u32, bool, f32) {
    let walls = vec![Wall { lo: [LANE + 1.6, -FAR], hi: [LANE + 2.2, FAR] }, Wall { lo: [-LANE - 2.2, -FAR], hi: [-LANE - 1.6, FAR] }];
    let me = racer(0xB800, north_straight(), 2, 30.0, mode);
    let mut cars = vec![me];
    cars.extend(others);
    let mut w = World::new(cars, walls);
    let (mut stood, mut slow) = (0.0f32, f32::MAX);
    let dt = 1.0 / 60.0;
    let mut cleared = false;
    while w.t < 20.0 {
        if let Some(b) = blocked_for {
            if !cleared && w.t >= b {
                // the blockers drive off
                cleared = true;
                for c in w.cars.iter_mut().skip(1) {
                    c.v = 10.0;
                }
            }
        }
        w.step(dt);
        let a = &w.cars[0];
        if a.pos[1] == 1000.0 || a.pos[1] > 60.0 {
            break;
        }
        if w.t > 0.5 {
            slow = slow.min(a.v);
        }
        if a.v.abs() < 0.5 {
            stood += dt;
        }
    }
    let a = &w.cars[0];
    (stood, a.reversed, w.crashes, w.touches, a.pos[1] == 1000.0 || a.pos[1] > 60.0, slow)
}

/// the player's report 2026-11-14 late ("stops, goes backwards ... if theres traffic on just 1 side. Worse if theres
/// more or blocking the road"): an AWARE racer never reverses, never crashes, and gets through every case
#[test]
fn aware_racer_never_reverses_and_gets_through() {
    for (label, others) in racer_cases() {
        let blocked = if label.starts_with("road blocked") { Some(4.0) } else { None };
        let (stood, rev, crashes, touches, past, slow) = racer_case(2, others, blocked);
        println!("{label:40}: stood {stood:5.2} s, reversed {rev:5.2} s, crashes {crashes}, touches {touches}, past {past}, slowest {slow:5.1}");
        assert!(rev < 0.05, "{label}: reversed {rev} s");
        assert_eq!(crashes + touches, 0, "{label}: contact");
        assert!(past, "{label}: never got through");
    }
}

/// the race START: a grid of 4 standing racers (2 x 2, 7 m between rows) on the same course, all go at once. Planning
/// at R_V_PLAN (not at 0 m/s) must not keep the back row waiting much longer than the stock brain does, and no contact.
/// Prints Blind / Reckless / Aware: (seconds until each car is past z = 0, contacts)
fn racer_start(mode: u8) -> (Vec<f32>, u32) {
    let route = north_straight();
    let mut cars = vec![];
    for (k, (x, z)) in [(LANE, -40.0), (-LANE + 1.0, -40.0), (LANE, -47.0), (-LANE + 1.0, -47.0)].iter().enumerate() {
        // the course point at my row (the course runs every 4 m from z = -FAR): its next point is ahead of me
        let at = ((*z + FAR) / 4.0) as usize;
        let mut c = racer(0xC100 + k as u32 * 0x10, route.clone(), at, 0.0, mode);
        c.pos = [*x, *z];
        c.fwd = [0.0, 1.0];
        cars.push(c);
    }
    let mut w = World::new(cars, vec![]);
    let mut past = vec![f32::MAX; 4];
    while w.t < 15.0 {
        w.step(1.0 / 60.0);
        for k in 0..4 {
            if past[k] == f32::MAX && (w.cars[k].pos[1] > 0.0) {
                past[k] = w.t;
            }
        }
        if past.iter().all(|t| *t < f32::MAX) {
            break;
        }
    }
    (past, w.crashes + w.touches)
}

#[test]
fn aware_racers_leave_the_grid() {
    let (blind, _) = racer_start(0);
    for mode in [1u8, 2] {
        let (t, contacts) = racer_start(mode);
        println!("mode {mode}: past z 0 at {t:.2?} s (blind {blind:.2?}), contacts {contacts}");
        if mode == 2 {
            assert_eq!(contacts, 0, "aware racers touched at the start");
            for k in 0..4 {
                assert!(t[k] < blind[k] + 1.5, "racer {k} left the grid {:.2} s after the blind one", t[k] - blind[k]);
            }
        }
    }
}

/// cost: one Aware racer's evaluation (every EVAL_EVERY s) in each case, timed natively (env RCOST=1)
#[test]
#[ignore]
fn debug_racer_cost() {
    for (label, others) in racer_cases() {
        let me = racer(0xB800, north_straight(), 2, 30.0, 2);
        let walls = vec![Wall { lo: [LANE + 1.6, -FAR], hi: [LANE + 2.2, FAR] }, Wall { lo: [-LANE - 2.2, -FAR], hi: [-LANE - 1.6, FAR] }];
        let mut cars = vec![me];
        cars.extend(others);
        let w = World::new(cars, walls.clone());
        let a = w.cars[0].as_car(false, 0);
        let nb: Vec<Car> = w.cars.iter().skip(1).map(|c| c.as_car(false, 0)).collect();
        let n = 2000;
        let t0 = std::time::Instant::now();
        let mut mem = Mem::new();
        for _ in 0..n {
            mem.eval_t = 1.0;
            mem.offset = 0.0;
            let _ = crate::racer::decide_racer(&a, &mut mem, &nb, Ctrl::default(), 0.0, &mut WallRays(&walls), 2);
        }
        println!("{label:40}: {:6.1} us per evaluation", t0.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
}

/// the player's choice 2026-11-14 late (modal): a road blocked FOR GOOD - an Aware racer waits R_WAIT_MAX s, then
/// pushes through like Reckless, and never reverses (the stock stuck timer is kept at zero by a handbrake pulse)
#[test]
fn aware_racer_waits_then_pushes_through_a_blocked_road() {
    let walls = vec![Wall { lo: [LANE + 1.6, -FAR], hi: [LANE + 2.2, FAR] }, Wall { lo: [-LANE - 2.2, -FAR], hi: [-LANE - 1.6, FAR] }];
    let me = racer(0xB900, north_straight(), 2, 20.0, 2);
    let mut cars = vec![me];
    for (k, x) in [LANE, -LANE].iter().enumerate() {
        // standing, not scripted: they can be shoved (the sim's nudge), they never drive off
        let mut c = SimCar::new(0x9600 + k as u32, vec![[*x, 10.0], [*x, 14.0], [*x, 200.0]], 0, false);
        c.target = 0.0;
        cars.push(c);
    }
    let mut w = World::new(cars, walls);
    let dt = 1.0 / 60.0;
    let (mut first_stop, mut moved_after) = (None::<f32>, false);
    while w.t < 16.0 {
        w.step(dt);
        let a = &w.cars[0];
        if std::env::var("RPT").is_ok() && ((w.t * 60.0) as i32) % 15 == 0 {
            println!("t {:5.2} z {:6.2} v {:5.2} gap {:6.1} wait {:4.2} hb-pulse-phase off {:4.1}", w.t, a.pos[1], a.v,
                     a.mem.gap.min(999.0), a.mem.wait_t, a.mem.offset);
        }
        if let Ok(rj) = std::env::var("RJ") {
            let rj: f32 = rj.parse().unwrap();
            if (w.t - rj).abs() < 0.06 {
                let me = a.as_car(false, 0);
                let nb: Vec<Car> = w.cars.iter().skip(1).map(|c| c.as_car(false, 0)).collect();
                let walls = w.walls.clone();
                let (o0, vp, win, back, lines) = crate::racer::debug_judge(&me, &a.mem, &nb, &mut WallRays(&walls));
                println!("  t {:.3} v {:.2} o0 {o0:.2} vp {vp:.1} window {win:?} back {back:.2} off {} seen {:?} {:?}", w.t, a.v, a.mem.offset, a.mem.seen, a.mem.seen_t);
                for (o, j) in lines.iter() {
                    println!("        line {o:4.1}: {j:?}");
                }
            }
        }
        if first_stop.is_none() && a.v.abs() < 0.1 && w.t > 0.5 {
            first_stop = Some(w.t);
        }
        if let Some(t0) = first_stop {
            if w.t < t0 + crate::racer::R_WAIT_MAX - 0.3 {
                assert!(a.v.abs() < 0.3, "moved at {:.2} s, while it should wait (stopped at {t0:.2})", w.t);
            }
            if w.t > t0 + crate::racer::R_WAIT_MAX + 0.2 && a.v > 0.3 {
                moved_after = true;
            }
        }
    }
    let a = &w.cars[0];
    println!("blocked for good: stopped at {first_stop:?} s, pushed after the wait {moved_after}, nudges {}, reversed {:.2} s, z {:.1}",
             w.nudges, a.reversed, a.pos[1]);
    assert!(first_stop.is_some(), "never stopped for the blocked road");
    assert!(moved_after, "never pushed after the wait");
    assert!(a.reversed < 0.05, "reversed {} s", a.reversed);
}

/// player 2026-11-15: "The traffic is heavily move to the sides, even when I am at like 30 km/h, going on right lane".
/// You (scripted) at 30 km/h in the right lane; one smart traffic car per case; its largest sideways move (m)
#[test]
#[ignore]
fn debug_you_at_30() {
    let you_v = 30.0 / 3.6;
    let south = || line([-LANE, FAR], [-LANE, -FAR]);
    let at_z = |r: &Vec<P>, z: f32| r.iter().enumerate().min_by(|a, b| (a.1[1] - z).abs().partial_cmp(&(b.1[1] - z).abs()).unwrap()).unwrap().0;
    for (label, ahead_z, same_way, you_z, its_v) in [
        ("same lane, ahead of you, 11 m/s", 0.0f32, true, -30.0f32, 11.0f32),
        ("same lane, ahead of you, slower 6 m/s", 0.0, true, -30.0, 6.0),
        ("oncoming, other lane", 40.0, false, -30.0, 11.0),
        ("same lane, BEHIND you, 11 m/s", -50.0, true, -30.0, 11.0),
    ] {
        for id in [0x40u32, 0x80, 0xC0] {
            let route = if same_way { north_straight() } else { south() };
            let mut c = SimCar::new(id, route.clone(), at_z(&route, ahead_z), true);
            c.v = its_v;
            let x0 = c.pos[0];
            let you = SimCar::scripted(0x9700, ROLE_PLAYER, [LANE, you_z], [0.0, 1.0], you_v);
            let mut w = World::new(vec![c, you], vec![]);
            let mut lat = 0.0f32;
            w.run_until(8.0, 1.0 / 60.0, |w| {
                if w.cars[0].pos[1] != 1000.0 {
                    lat = lat.max((w.cars[0].pos[0] - x0).abs());
                }
                false
            });
            println!("{label:40} car {id:#x} (attentive {}): moved sideways {lat:.2} m, crashes {}", attentive(id), w.crashes);
        }
    }
}

#[test]
#[ignore]
fn debug_racer_cases() {
    for (label, others) in racer_cases() {
        for mode in [1u8, 2] {
            let blocked = if label.starts_with("road blocked") { Some(4.0) } else { None };
            let (stood, rev, crashes, touches, past, slow) = racer_case(mode, others.clone(), blocked);
            println!("{label:40} mode {mode}: stood {stood:5.2} s, reversed {rev:5.2} s, crashes {crashes}, touches {touches}, past {past}, slowest {slow:5.1}");
        }
    }
}

/// env RC = case index, RM = mode, RT = seconds: the racer every 0.1 s
#[test]
#[ignore]
fn debug_racer_trace() {
    let ci: usize = std::env::var("RC").ok().and_then(|x| x.parse().ok()).unwrap_or(4);
    let mode: u8 = std::env::var("RM").ok().and_then(|x| x.parse().ok()).unwrap_or(2);
    let secs: f32 = std::env::var("RT").ok().and_then(|x| x.parse().ok()).unwrap_or(6.0);
    let (label, others) = racer_cases().swap_remove(ci);
    println!("{label}, mode {mode}");
    let walls = vec![Wall { lo: [LANE + 1.6, -FAR], hi: [LANE + 2.2, FAR] }, Wall { lo: [-LANE - 2.2, -FAR], hi: [-LANE - 1.6, FAR] }];
    let me = racer(0xB800, north_straight(), 2, 30.0, mode);
    let mut cars = vec![me];
    cars.extend(others);
    let mut w = World::new(cars, walls);
    let mut next = 0.0;
    let (mut lc, mut lt) = (0, 0);
    while w.t < secs {
        w.step(1.0 / 60.0);
        let rjf: f32 = std::env::var("RJF").ok().and_then(|x| x.parse().ok()).unwrap_or(-1.0);
        if w.t >= next || w.crashes != lc || w.touches != lt || (rjf >= 0.0 && (w.t - rjf).abs() < 0.06) {
            next += 0.1;
            lc = w.crashes;
            lt = w.touches;
            let a = &w.cars[0];
            let others: String = w.cars.iter().skip(1).map(|c| format!("({:5.1},{:6.1} v{:4.1})", c.pos[0], c.pos[1], c.v)).collect();
            println!("t {:4.2} racer ({:5.2},{:6.1}) v {:5.2} off {:4.1}/{:3.1} gap {:6.1} gv {:4.1} | {others} | crashes {} touches {}",
                     w.t, a.pos[0], a.pos[1], a.v, a.mem.offset, a.mem.offset_t, a.mem.gap.min(999.0), a.mem.gap_v, w.crashes, w.touches);
            let rj: f32 = std::env::var("RJ").ok().and_then(|x| x.parse().ok()).unwrap_or(-1.0);
            if rj >= 0.0 && (w.t - rj).abs() < 0.35 {
                let me = a.as_car(false, 0);
                let nb: Vec<Car> = w.cars.iter().skip(1).map(|c| c.as_car(false, 0)).collect();
                let walls = w.walls.clone();
                let (o0, vp, win, back, lines) = crate::racer::debug_judge(&me, &a.mem, &nb, &mut WallRays(&walls));
                println!("      o0 {o0:.2} vp {vp:.1} window {win:?} back {back:.2}");
                for (o, j) in lines.iter() {
                    println!("        line {o:4.1}: {j:?}");
                }
            }
        }
    }
}

#[test]
#[ignore]
fn debug_racer_overtake() {
    let me = racer(0xB100, north_straight(), 2, 30.0, 1);
    let slow = scripted_on(0x9401, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 8.0);
    let mut w = World::new(vec![me, slow], vec![]);
    let mut next = 0.0;
    let mut last = 0;
    while w.t < 4.0 {
        w.step(1.0 / 60.0);
        if w.t >= next || w.crashes != last {
            next += 0.1;
            last = w.crashes;
            let (a, b) = (&w.cars[0], &w.cars[1]);
            println!("t {:4.2} racer ({:5.2},{:6.1}) h ({:5.2},{:5.2}) v {:5.2} off {:4.1}/{:3.1} gap {:6.1} | slow z {:6.1} | crashes {}",
                     w.t, a.pos[0], a.pos[1], a.fwd[0], a.fwd[1], a.v, a.mem.offset, a.mem.offset_t, a.mem.gap.min(999.0), b.pos[1], w.crashes);
            if w.t > 2.7 && w.t < 3.1 {
                let me = a.as_car(false, 0);
                let other = b.as_car(false, 0);
                let (o0, s0, lines) = crate::racer::debug_lines(&me, &[other], &mut NoRays, a.mem.offset);
                println!("      o0 {o0:.2} s0 {s0:.1} path {:?} lines {:?}", &me.path[..me.path_n.min(3)], lines);
            }
        }
    }
}

#[test]
#[ignore]
fn debug_racer_pole() {
    let me = racer(0xB400, north_straight(), 2, 25.0, 1);
    let pole = Wall { lo: [LANE - 0.3, 10.0], hi: [LANE + 0.3, 10.6] };
    let mut w = World::new(vec![me], vec![pole.clone()]);
    let mut next = 0.0;
    while w.t < 3.5 {
        w.step(1.0 / 60.0);
        if w.t >= next {
            next += 0.1;
            let a = &w.cars[0];
            let me = a.as_car(false, 0);
            let walls = vec![pole.clone()];
            let (o0, _, lines) = crate::racer::debug_lines(&me, &[], &mut WallRays(&walls), a.mem.offset);
            println!("t {:4.2} ({:5.2},{:6.1}) v {:5.2} off {:4.1}/{:3.1} o0 {o0:.2} walls {:?}", w.t, a.pos[0], a.pos[1], a.v,
                     a.mem.offset, a.mem.offset_t, lines.iter().map(|l| (l.0, l.2)).collect::<Vec<_>>());
        }
    }
}

// ------------------------------------------------------------------ junction starts (player 2026-11-14 evening: "the
// traffics on intersections now was like slowly going now because there is cars on intersection trying to go too. But
// they meet each other, still causing traffics")

fn east_left_to_north() -> Vec<P> {
    join(&[line([-FAR, -LANE], [-J, -LANE]), bend([-J, -LANE], [LANE, -LANE], [LANE, J]), line([LANE, J], [LANE, FAR])])
}
fn west_right_to_north() -> Vec<P> {
    join(&[line([FAR, LANE], [J, LANE]), bend([J, LANE], [LANE, LANE], [LANE, J]), line([LANE, J], [LANE, FAR])])
}
fn north_left_to_east() -> Vec<P> {
    join(&[line([-LANE, FAR], [-LANE, J]), bend([-LANE, J], [-LANE, -LANE], [J, -LANE]), line([J, -LANE], [FAR, -LANE])])
}

/// cars standing at their stop lines (route point nearest 8 m before the junction), all starting at once
fn stop_line_start(routes: Vec<Vec<P>>) -> World {
    let cars: Vec<SimCar> = routes.into_iter().enumerate().map(|(i, r)| {
        let k = r.iter().enumerate().min_by(|a, b| {
            let da = (vlen(*a.1) - 9.0).abs();
            let db = (vlen(*b.1) - 9.0).abs();
            da.partial_cmp(&db).unwrap()
        }).unwrap().0;
        SimCar::new(0x7100 + 0x100 * i as u32, r, k, true)
    }).collect();
    World::new(cars, vec![])
}

fn junction_start_cases() -> Vec<(&'static str, Vec<Vec<P>>)> {
    vec![
        ("2 crossing straight (north + east)", vec![north_straight(), east_straight()]),
        ("left-turner vs oncoming straight", vec![south_left_to_west(), south_straight()]),
        ("left vs right into the same lane", vec![south_left_to_west(), north_right_to_west()]),
        ("3 cars: north, east, west straight", vec![north_straight(), east_straight(), west_straight()]),
        ("4 cars all straight", vec![north_straight(), south_straight(), east_straight(), west_straight()]),
        ("4 cars mixed turns", vec![south_left_to_west(), east_left_to_north(), north_left_to_east(), west_right_to_north()]),
    ]
}

#[test]
#[ignore]
fn debug_junction_starts() {
    for (label, routes) in junction_start_cases() {
        let mut w = stop_line_start(routes);
        let t = w.run_until(60.0, 1.0 / 60.0, all_done);
        println!("{label}: {} at {t:.1} s, touches {}, crashes {}, nudges {}",
                 if all_done(&w) { "all through" } else { "STUCK" }, w.touches, w.crashes, w.nudges);
    }
}

/// the junction's road network after a turn-around (the game's builder puts the car in the right lane of its road): the
/// straight route whose direction is nearest my heading, from its first point ahead of me
fn junction_builder(p: P, f: P) -> Vec<P> {
    let mut best: Option<(f32, Vec<P>)> = None;
    for r in [north_straight(), south_straight(), east_straight(), west_straight()] {
        let dir = vnorm(vsub(r[r.len() - 1], r[0]));
        let d = vdot(dir, f);
        if best.as_ref().map_or(true, |(b, _)| d > *b) {
            best = Some((d, r));
        }
    }
    let r = best.unwrap().1;
    let dir = vnorm(vsub(r[r.len() - 1], r[0]));
    let mut out = vec![p];
    out.extend(r.into_iter().filter(|q| vdot(vsub(*q, p), dir) > 3.0));
    out
}

thread_local! {
    /// the Mem.old given to every car the busy junction spawns (this thread only: tests run in parallel)
    static BUSY_OLD: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// 2026-11-29: the busy junction, the rules before 2026-11-29 (all A-H off) against the new, 10 seeds per density
#[test]
#[ignore]
fn debug_busy_jam_rules_ab() {
    let seeds: u32 = std::env::var("BSEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
    for (label, old) in [("BEFORE 11-29", OLD_ALL), ("NEW A-H     ", 0)] {
        BUSY_OLD.with(|o| o.set(old));
        for every in [5.0f32, 4.0, 3.0] {
            let (mut thr, mut tch, mut cr, mut locked, mut worst) = (0, 0, 0, 0, 0.0f32);
            for seed in 1..=seeds {
                let (through, touches, crashes, _jammed, w) = busy_junction(every, 120.0, seed);
                thr += through;
                tch += touches;
                cr += crashes;
                locked += (w > 30.0) as u32;
                worst = worst.max(w);
            }
            println!("{label} every {every} s, {seeds} runs: through {thr}, touches {tch}, crashes {cr}, runs with a car stuck > 30 s {locked}, longest {worst:.0} s");
        }
    }
    BUSY_OLD.with(|o| o.set(0));
}

/// which part changes the busy junction's crashes: each part alone switched on (the rest old), every BE s (default 3)
#[test]
#[ignore]
fn debug_busy_parts() {
    let every: f32 = std::env::var("BE").ok().and_then(|s| s.parse().ok()).unwrap_or(3.0);
    for (label, on) in [("none", 0u32), ("A", OLD_A), ("B", OLD_B), ("C", OLD_C), ("D", OLD_D), ("E", OLD_E), ("F", OLD_F),
                        ("H", OLD_H), ("all", OLD_ALL)] {
        BUSY_OLD.with(|o| o.set(OLD_ALL & !on));
        let (mut thr, mut cr, mut locked, mut worst) = (0, 0, 0, 0.0f32);
        for seed in 1..=10u32 {
            let (through, _t, crashes, _j, w) = busy_junction(every, 120.0, seed);
            thr += through;
            cr += crashes;
            locked += (w > 30.0) as u32;
            worst = worst.max(w);
        }
        println!("only {label:4} new: through {thr}, crashes {cr}, stuck > 30 s runs {locked}, longest {worst:.0} s");
    }
    BUSY_OLD.with(|o| o.set(0));
}

/// a busy junction: every arm gets a new car every `every` s (deterministic mix of straight / left / right), each
/// arriving at town speed behind the last; `secs` of it. (cars through, touches, crashes, cars still in the junction box
/// standing at the end, the longest any car stood)
fn busy_junction(every: f32, secs: f32, seed: u32) -> (u32, u32, u32, u32, f32) {
    busy_junction_dump(every, secs, seed, false)
}

fn busy_junction_dump(every: f32, secs: f32, seed: u32, dump: bool) -> (u32, u32, u32, u32, f32) {
    let arms: [[fn() -> Vec<P>; 3]; 4] = [
        [north_straight, south_left_to_west, south_right_to_east],
        [south_straight, north_left_to_east, north_right_to_west],
        [east_straight, east_left_to_north, east_straight],
        [west_straight, west_right_to_north, west_straight],
    ];
    let mut w = World::new(vec![], vec![]);
    w.builder = Some(junction_builder);
    let mut next = [0.0f32, every * 0.25, every * 0.5, every * 0.75];
    let mut id = 0x20000u32;
    let mut rnd = seed.wrapping_mul(2654435761).wrapping_add(1);
    let mut through = 0u32;
    let mut stood: Vec<(u32, f32)> = vec![];
    let mut worst = 0.0f32;
    while w.t < secs {
        for a in 0..4 {
            if w.t >= next[a] {
                rnd ^= rnd << 13; rnd ^= rnd >> 17; rnd ^= rnd << 5;
                let route = arms[a][(rnd % 3) as usize]();
                // enter 60 m out if the lane entry is free
                let k = route.iter().position(|q| vlen(*q) < 62.0).unwrap_or(0);
                let free = w.cars.iter().all(|c| c.pos[1] == 1000.0 || vlen(vsub(c.pos, route[k])) > 30.0);
                if free {
                    let mut c = SimCar::new(id, route, k, true);
                    c.v = 9.0;
                    c.mem.old = BUSY_OLD.with(|o| o.get()); // 2026-11-29: old vs new rules, per run
                    id += 0x100;
                    w.cars.push(c);
                }
                next[a] += every;
            }
        }
        let crashes_before = w.crashes;
        w.step(1.0 / 60.0);
        if w.crashes != crashes_before && std::env::var("BCRASH").is_ok() {
            let (a, b, rel) = w.last_crash;
            let st = |id: u32| w.cars.iter().find(|c| c.id == id).map(|c| format!(
                "{:#x} ({:5.1},{:5.1}) h ({:5.2},{:5.2}) v {:4.1} turn {}/{} rr {} esc {:.1}/{} knot {:#x} around {} off {:.1} pass {:#x} face {} wf {:#x} why {} stuck {:.0}",
                c.id, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.v, c.mem.turn.i, c.mem.turn.n, c.rerouted, c.mem.escape.left,
                c.mem.escape.reverse, c.mem.knot_for, c.mem.around, c.mem.offset, c.mem.pass_head, c.mem.face_pair,
                c.mem.waiting_for, c.mem.why, c.mem.stuck_t)).unwrap_or_default();
            println!("CRASH seed {seed} t {:.1} at {rel:.1} m/s\n   mover {}\n   hit   {}", w.t, st(a), st(b));
        }
        // stand times inside 25 m of the centre
        for c in w.cars.iter() {
            if c.pos[1] == 1000.0 {
                continue;
            }
            let e = stood.iter_mut().find(|e| e.0 == c.id);
            let near = vlen(c.pos) < 25.0 && c.v.abs() < 0.3;
            match e {
                Some(e) => { if near { e.1 += 1.0 / 60.0; worst = worst.max(e.1); } else { e.1 = 0.0; } }
                None => stood.push((c.id, 0.0)),
            }
        }
        if dump && worst > 4.0 && !std::env::var("BDONE").is_ok() {
            std::env::set_var("BDONE", "1");
            println!("FIRST STUCK at t {:.1}", w.t);
            for c in w.cars.iter().filter(|c| vlen(c.pos) < 22.0 && c.pos[1] != 1000.0) {
                let end = *c.route.last().unwrap();
                println!("  {:#x} at ({:6.1},{:6.1}) h ({:5.2},{:5.2}) v {:4.1} to ({:4.0},{:4.0}) waits {:#x} why {} gap {:5.1} wait {:4.1} esc {:.1}/{} humble {:.1} first {:.1} hold {}",
                         c.id, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.v, end[0], end[1], c.mem.waiting_for, c.mem.why,
                         c.mem.gap.min(99.0), c.mem.wait_t, c.mem.escape.left, c.mem.escape.reverse, c.mem.humble,
                         c.mem.first, c.mem.holding);
            }
        }
        let before = w.cars.len();
        w.cars.retain(|c| c.pos[1] != 1000.0);
        through += (before - w.cars.len()) as u32;
    }
    let jammed = w.cars.iter().filter(|c| vlen(c.pos) < 15.0 && c.v.abs() < 0.3).count() as u32;
    if dump {
        for c in w.cars.iter().filter(|c| vlen(c.pos) < 30.0) {
            let end = *c.route.last().unwrap();
            println!("  {:#x} at ({:6.1},{:6.1}) h ({:5.2},{:5.2}) v {:4.1} to ({:4.0},{:4.0}) waits {:#x} why {} gap {:5.1} wait {:4.1} esc {:.1}/{} boxed {} humble {:.1} first {:.1} hold {}",
                     c.id, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.v, end[0], end[1], c.mem.waiting_for, c.mem.why,
                     c.mem.gap.min(99.0), c.mem.wait_t, c.mem.escape.left, c.mem.escape.reverse, c.mem.boxed_in, c.mem.humble,
                     c.mem.first, c.mem.holding);
        }
    }
    (through, w.touches, w.crashes, jammed, worst)
}

#[test]
#[ignore]
fn debug_busy_junction() {
    for every in [6.0f32, 4.0, 3.0] {
        for seed in [1u32, 2, 3] {
            let (through, touches, crashes, jammed, worst) = busy_junction(every, 120.0, seed);
            println!("a car per arm every {every} s, seed {seed}: through {through}, touches {touches}, crashes {crashes}, standing in the box at the end {jammed}, longest stand {worst:.1} s");
        }
    }
}

#[test]
#[ignore]
fn debug_busy_dump() {
    let every: f32 = std::env::var("BE").ok().and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let seed: u32 = std::env::var("BS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    let secs: f32 = std::env::var("BT").ok().and_then(|s| s.parse().ok()).unwrap_or(120.0);
    let r = busy_junction_dump(every, secs, seed, true);
    println!("{r:?}");
}

/// before / after: the installed build's junction rules vs the evening ones, many seeds (run alone: it flips a global)
#[test]
#[ignore]
fn debug_busy_ab() {
    use std::sync::atomic::Ordering;
    let sets: Vec<u32> = std::env::var("JSETS").ok().map(|v| v.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or(vec![0, 7]);
    // 2026-11-29: BSEEDS runs per density (default 10), on the new A-H rules (BUSY_OLD 0)
    let seeds: u32 = std::env::var("BSEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
    for v2 in sets {
        crate::traffic::JUNCTION_V2.store(v2, Ordering::Relaxed);
        for every in [5.0f32, 4.0, 3.0] {
            let (mut thr, mut tch, mut cr, mut locked, mut worst) = (0, 0, 0, 0, 0.0f32);
            for seed in 1..=seeds {
                let (through, touches, crashes, _jammed, w) = busy_junction(every, 120.0, seed);
                thr += through;
                tch += touches;
                cr += crashes;
                locked += (w > 30.0) as u32;
                worst = worst.max(w);
            }
            println!("{} every {every} s, {seeds} runs: through {thr}, touches {tch}, crashes {cr}, runs with a car stuck > 30 s {locked}, longest {worst:.0} s",
                     match v2 { 0 => "INSTALLED     ", 1 => "clear box     ", 2 => "stop line     ", 4 => "first-come    ", 6 => "line+first    ", 7 => "all three     ", _ => "other         " });
        }
    }
    crate::traffic::JUNCTION_V2.store(0, Ordering::Relaxed);
}

// ------------------------------------------------------------------ the player coming in hot, steering round a traffic car
// (player 2026-11-14 evening: "the traffic usually swerve to the location where I going to instead of going away from
// me. So usually when they swerve when im incoming hot, they always crashed to me")

/// the player 60 m off at 35 m/s, dead in line, steering to pass `side` (+1 right of the traffic car, -1 left of it) by
/// ~2.6 m; behind me (an attentive driver) or head-on. (crashes, how far I moved sideways (+ = right), where it passed)
fn steer_round(head_on: bool, side: f32) -> (u32, f32) {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 6, true);
    me.v = 8.0;
    let z0 = me.pos[1];
    // the player's arc: lateral ~ v yaw t^2 / 2 at the meeting; t ~ 60 / (35 -+ 8)
    let closing = if head_on { 43.0 } else { 27.0 };
    let t = 60.0 / closing;
    let yaw_mag = 2.0 * 2.6 / (35.0 * t * t);
    let (pos, fwd, yaw) = if head_on {
        // heading south: turning right goes to -x = my LEFT; to pass on my right (+x) it turns left
        ([LANE, z0 + 60.0], [0.0, -1.0], -side * yaw_mag)
    } else {
        ([LANE, z0 - 60.0], [0.0, 1.0], side * yaw_mag)
    };
    let mut player = SimCar::scripted(0x9500, ROLE_PLAYER, pos, fwd, 35.0);
    player.yaw_script = yaw;
    let mut w = World::new(vec![me, player], vec![]);
    let mut moved = 0.0f32;
    w.run_until(4.0, 1.0 / 60.0, |w| {
        let d = w.cars[0].pos[0] - LANE;
        if d.abs() > moved.abs() {
            moved = d;
        }
        false
    });
    (w.crashes, moved)
}

#[test]
fn traffic_moves_away_from_where_you_pass() {
    for head_on in [false, true] {
        for side in [-1.0f32, 1.0] {
            let (crashes, moved) = steer_round(head_on, side);
            println!("{} you pass on its {}: it moved {moved:+.2} m, crashes {crashes}",
                     if head_on { "head-on   " } else { "from behind" }, if side > 0.0 { "right" } else { "left " });
            assert_eq!(crashes, 0, "head_on {head_on} side {side}");
            // never toward the side you pass on
            assert!(moved * side < 0.5, "moved {moved} toward your side {side}");
        }
    }
}

/// you pass well clear in the other lane: it holds its lane (no dodge), no crash
#[test]
fn traffic_holds_its_lane_when_you_miss_it() {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 6, true);
    me.v = 8.0;
    let z0 = me.pos[1];
    let player = SimCar::scripted(0x9501, ROLE_PLAYER, [-LANE - 1.0, z0 + 70.0], [0.0, -1.0], 35.0);
    let mut w = World::new(vec![me, player], vec![]);
    let mut moved = 0.0f32;
    w.run_until(4.0, 1.0 / 60.0, |w| { moved = moved.max((w.cars[0].pos[0] - LANE).abs()); false });
    println!("you pass 4.6 m to its left: it moved {moved:.2} m, crashes {}", w.crashes);
    assert_eq!(w.crashes, 0);
    assert!(moved < 0.3, "dodged a car that misses it ({moved})");
}

#[test]
#[ignore]
fn debug_swerve_ab() {
    use std::sync::atomic::Ordering;
    for (label, bits) in [("INSTALLED (its current line)", 8u32), ("NEW (where you pass)", 0)] {
        crate::traffic::JUNCTION_V2.store(bits, Ordering::Relaxed);
        for head_on in [false, true] {
            for side in [-1.0f32, 1.0] {
                let (crashes, moved) = steer_round(head_on, side);
                println!("{label}: {} you pass on its {}: it moved {moved:+.2} m, crashes {crashes}",
                         if head_on { "head-on    " } else { "from behind" }, if side > 0.0 { "right" } else { "left " });
            }
        }
    }
    crate::traffic::JUNCTION_V2.store(0, Ordering::Relaxed);
}

// ------------------------------------------------------------------ the player standing near a turning car (player
// 2026-11-14 night: "THEY STILL STOP when i was nearby to his left, while they wants to turn left, and my car already
// in the middle left of their cars, theres room to move, but they didn't")

/// a smart traffic car turning left from the south; the player's car at `pos` heading `fwd` at `v` (0 = standing).
/// (finished, seconds it stood still in total, crashes, touches)
fn turn_past_player(route: Vec<P>, pos: P, fwd: P, v: f32) -> (bool, f32, u32, u32) {
    let mut me = SimCar::new(0xC100, route, 13, true);
    me.v = 6.0;
    let player = SimCar::scripted(0x9600, ROLE_PLAYER, pos, vnorm(fwd), v);
    let mut w = World::new(vec![me, player], vec![]);
    let mut stood = 0.0f32;
    w.run_until(40.0, 1.0 / 60.0, |w| {
        if w.cars[0].v.abs() < 0.3 && w.cars[0].pos[1] != 1000.0 {
            stood += 1.0 / 60.0;
        }
        finished(&w.cars[0])
    });
    (finished(&w.cars[0]), stood, w.crashes, w.touches)
}

fn player_near_cases() -> Vec<(&'static str, Vec<P>, P, P, f32)> {
    vec![
        ("left turn, you standing in the middle-left", south_left_to_west(), [-0.4, -4.5], [0.0, 1.0], 0.0),
        ("left turn, you creeping 1 m/s middle-left", south_left_to_west(), [-0.4, -6.0], [0.0, 1.0], 1.0),
        ("left turn, you standing at an angle at the mouth", south_left_to_west(), [-0.8, -3.0], [0.5, 0.9], 0.0),
        ("straight on, you standing in its lane (other lane free)", north_straight(), [LANE, 2.0], [0.0, 1.0], 0.0),
    ]
}

#[test]
#[ignore]
fn debug_player_near() {
    for (label, route, pos, fwd, v) in player_near_cases() {
        let (done, stood, crashes, touches) = turn_past_player(route, pos, fwd, v);
        println!("{label}: {} stood {stood:.1} s, crashes {crashes}, touches {touches}", if done { "through," } else { "STUCK," });
    }
}

#[test]
#[ignore]
fn debug_player_near_trace() {
    let k: usize = std::env::var("PN").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let (label, route, pos, fwd, v) = player_near_cases().remove(k);
    println!("== {label}");
    let mut me = SimCar::new(0xC100, route, 13, true);
    me.v = 6.0;
    let player = SimCar::scripted(0x9600, ROLE_PLAYER, pos, vnorm(fwd), v);
    let mut w = World::new(vec![me, player], vec![]);
    let mut next = 0.0;
    let (mut lc, mut lt) = (0, 0);
    while w.t < 8.0 {
        w.step(1.0 / 60.0);
        if w.t >= next || w.crashes != lc || (w.touches != lt && w.touches < 5) {
            next += 0.2;
            lc = w.crashes;
            lt = w.touches;
            let (a, b) = (&w.cars[0], &w.cars[1]);
            println!("t {:4.2} car ({:5.2},{:5.2}) h ({:5.2},{:5.2}) v {:4.2} off {:4.1} around {} gap {:5.1} why {} wf {:#x} | you ({:5.2},{:5.2}) | crashes {} touches {}",
                     w.t, a.pos[0], a.pos[1], a.fwd[0], a.fwd[1], a.v, a.mem.offset, a.mem.around, a.mem.gap.min(99.0),
                     a.mem.why, a.mem.waiting_for, b.pos[0], b.pos[1], w.crashes, w.touches);
            if w.t > 2.5 && w.t < 3.2 {
                let me = a.as_car(false, 0);
                let (lines, o0) = crate::racer::debug_around(&me, &[b.as_car(false, 0)], AROUND_V);
                println!("      o0 {o0:.2} lines {lines:?} path {:?}", &me.path[..me.path_n.min(5)]);
            }
        }
    }
}

/// player 2026-11-14 night ("they stop on absolutely no sense"): your car standing near a turning / passing car with
/// room beside it: it goes round, no stop, no touch. Before: stuck 28-31 s in 3 of 4 cases (escapes every 9 s)
#[test]
fn traffic_goes_round_your_standing_car() {
    for (label, route, pos, fwd, v) in player_near_cases() {
        let (done, stood, crashes, touches) = turn_past_player(route, pos, fwd, v);
        println!("{label}: {} stood {stood:.1} s, crashes {crashes}, touches {touches}", if done { "through," } else { "STUCK," });
        assert!(done, "{label}: stuck");
        assert!(stood < 1.0, "{label}: stood {stood} s");
        assert_eq!(crashes + touches, 0, "{label}: contact");
    }
}

/// ...but with NO room (walls both sides of the lane), it stops short of your car and waits - no squeezing past
#[test]
fn traffic_waits_when_there_is_no_room() {
    let walls = vec![Wall { lo: [LANE + 1.6, -80.0], hi: [LANE + 2.2, 80.0] }, Wall { lo: [LANE - 2.2, -80.0], hi: [LANE - 1.6, 80.0] }];
    let mut me = SimCar::new(0xC200, north_straight(), 13, true);
    me.v = 6.0;
    let player = SimCar::scripted(0x9601, ROLE_PLAYER, [LANE, 2.0], [0.0, 1.0], 0.0);
    let mut w = World::new(vec![me, player], walls);
    w.run_until(12.0, 1.0 / 60.0, |_| false);
    let c = &w.cars[0];
    println!("no room: stopped at z {:.1} (you at 2.0, rear at -0.1), v {:.2}, crashes {}, touches {}", c.pos[1], c.v, w.crashes, w.touches);
    assert_eq!(w.crashes + w.touches, 0);
    assert!(c.pos[1] + c.half_len < -0.1 + 0.05 && c.v.abs() < 0.5);
}

/// ...and going round your car into the other lane, it waits for an ONCOMING car first (no head-on)
#[test]
fn traffic_going_round_waits_for_oncoming() {
    let mut me = SimCar::new(0xC300, north_straight(), 13, true);
    me.v = 6.0;
    let player = SimCar::scripted(0x9602, ROLE_PLAYER, [LANE, 2.0], [0.0, 1.0], 0.0);
    let mut oncoming = SimCar::new(0xC301, south_straight(), 8, true);
    oncoming.v = 8.0;
    let mut w = World::new(vec![me, player, oncoming], vec![]);
    let t = w.run_until(30.0, 1.0 / 60.0, |w| finished(&w.cars[0]));
    println!("round you with an oncoming car: through {} at {t:.1} s, crashes {}, touches {}", finished(&w.cars[0]), w.crashes, w.touches);
    assert!(finished(&w.cars[0]));
    assert_eq!(w.crashes + w.touches, 0);
}

// ------------------------------------------------------------------ fast cars, 2026-11-16 (player: "the traffic
// sometimes still going onto me instead of give way, and their reaction reacting from too far away. Sometimes they
// just go to the river when they are near bridges. And at bridges ... going to the side of the bridge, realising it
// scrapes the fence, and move back towards me, and they will still aggresively give way even when I am at 42 km/h and
// not in their lanes, and they frequently go to me if I was outside of the road ... open grasslands and bent roads")

/// a smart traffic car going SOUTH in its lane (x = -LANE) from z = 40 at `tv` m/s, you (scripted) going north at
/// `you` = (x, z, v, steering wobble rad/s); drops = drop zones. Returns (its farthest move LEFT of its lane (+x, m),
/// farthest RIGHT (-x), how far you were when it first moved > 0.3 m (m, MAX = never), its slowest speed, crashes +
/// touches, did it ever stand in a drop zone)
fn fast_case(tv: f32, you: (f32, f32, f32, f32), drops: Vec<Wall>, extra: Vec<SimCar>, y: f32, secs: f32)
             -> (f32, f32, f32, f32, u32, bool) {
    let south = line([-LANE, FAR], [-LANE, -FAR]);
    let at = south.iter().position(|p| p[1] <= 40.0).unwrap();
    let mut me = SimCar::new(0x80, south, at, true);
    me.v = tv;
    me.y = y;
    let mut p = SimCar::scripted(0x9900, ROLE_PLAYER, [you.0, you.1], [0.0, 1.0], you.2);
    p.yaw_noise = you.3;
    let mut cars = vec![me, p];
    cars.extend(extra);
    let mut w = World::new(cars, vec![]);
    w.drops = drops.clone();
    let (mut left, mut right, mut first, mut slow) = (0.0f32, 0.0f32, f32::MAX, tv);
    let mut in_drop = false;
    while w.t < secs {
        w.step(1.0 / 60.0);
        let (a, b) = (&w.cars[0], &w.cars[1]);
        if a.pos[1] == 1000.0 || a.pos[1] < -60.0 {
            break;
        }
        let dx = a.pos[0] + LANE;
        left = left.max(dx);
        right = right.max(-dx);
        if first == f32::MAX && dx.abs() > 0.3 {
            first = vlen(vsub(a.pos, b.pos));
        }
        slow = slow.min(a.v);
        if drops.iter().any(|d| a.pos[0] >= d.lo[0] && a.pos[0] <= d.hi[0] && a.pos[1] >= d.lo[1] && a.pos[1] <= d.hi[1])
            && y < 0.5 {
            in_drop = true;
        }
    }
    (left, right, first, slow, w.crashes + w.touches, in_drop)
}

fn river_right() -> Vec<Wall> {
    // the river bank 1.7 m past the outer edge of its lane (its right = -x going south)
    vec![Wall { lo: [-40.0, -FAR], hi: [-LANE - 1.8 - 1.7, FAR] }]
}

#[test]
fn you_in_your_lane_at_45_is_left_alone() {
    // a slow car (6 m/s) and you at 45 km/h in YOUR lane: the old rule saw a "fast car" (> 40 km/h, 20 faster)
    let (l, r, first, slow, hits, _) = fast_case(6.0, (LANE, -60.0, 12.5, 0.0), vec![], vec![], 0.6, 8.0);
    println!("you 45 km/h in your lane: moved left {l:.2} / right {r:.2} m, slowest {slow:.1} of 6.0, contacts {hits}");
    assert!(l < 0.2 && r < 0.2, "it moved");
    assert!(slow > 5.5, "it braked for you ({slow})");
    assert_eq!(hits, 0);
}

#[test]
fn you_wobbling_past_in_your_lane_is_left_alone() {
    // 150 km/h in YOUR lane, the wheel moving +-0.12 rad/s (a bend, a correction): its track run on for 4 s used to
    // curl across the lane
    for wob in [0.06f32, 0.12, 0.2] {
        let (l, r, _, slow, hits, _) = fast_case(11.0, (LANE, -110.0, 41.7, wob), vec![], vec![], 0.6, 5.0);
        println!("you 150 km/h in your lane, wobble {wob}: moved left {l:.2} / right {r:.2} m, slowest {slow:.1} of 11, contacts {hits}");
        assert!(l < 0.3 && r < 0.3, "wobble {wob}: it moved");
        assert!(slow > 9.0, "wobble {wob}: it braked ({slow})");
        assert_eq!(hits, 0);
    }
}

#[test]
fn you_head_on_in_its_lane_it_moves_away_late() {
    let (l, r, first, _, hits, _) = fast_case(11.0, (-LANE, -150.0, 41.7, 0.0), vec![], vec![], 0.6, 6.0);
    let secs = first / (41.7 + 11.0);
    println!("you 150 km/h head-on in its lane: moved left {l:.2} / right {r:.2} m, first move {first:.0} m away (~{secs:.1} s), contacts {hits}");
    assert!(l.max(r) > 1.5, "it did not move out of the way");
    assert!(secs < DODGE_REACT + 0.5, "it reacted too early: {secs:.1} s out");
    assert_eq!(hits, 0);
}

#[test]
fn never_into_the_river() {
    // dead in line: the old first choice was ITS right (the shoulder) = the river here
    let (l, r, _, _, hits, wet) = fast_case(11.0, (-LANE, -150.0, 41.7, 0.0), river_right(), vec![], 0.6, 6.0);
    println!("river on its right, you head-on in its lane: moved left {l:.2} / right {r:.2} m, in the river {wet}, contacts {hits}");
    assert!(!wet && r < 0.3, "it went toward / into the river");
    assert_eq!(hits, 0);
}

#[test]
fn on_a_bridge_it_holds_its_lane() {
    // the whole road is a bridge deck: the height map under it is the river bed (DROP_Y), the car at deck height
    let deck = vec![Wall { lo: [-40.0, -FAR], hi: [40.0, FAR] }];
    let (l, r, _, slow, _, _) = fast_case(11.0, (-LANE, -150.0, 41.7, 0.0), deck, vec![], 0.6, 2.5);
    println!("on a bridge, you head-on in its lane: moved left {l:.2} / right {r:.2} m, slowest {slow:.1} of 11 (it brakes)");
    assert!(l < 0.3 && r < 0.3, "it swerved on the bridge");
    assert!(slow < 9.0, "it did not slow");
}

#[test]
fn a_move_over_never_crosses_back() {
    // it moves to its right; a car standing on that shoulder ahead then fills the spot: it must hold, never swing back
    // left across your path. You are in its lane, a little toward the middle
    let parked = SimCar::scripted(0x9901, ROLE_TRAFFIC, [-LANE - DODGE_OFFSET, 18.0], [0.0, -1.0], 0.0);
    let (l, r, _, _, _, _) = fast_case(11.0, (-1.2, -150.0, 41.7, 0.0), vec![], vec![parked], 0.6, 6.0);
    println!("its side filled mid-move: moved right {r:.2} m, then left of its lane {l:.2} m (must not cross back)");
    assert!(r > 0.5, "it never moved over (the test did not test)");
    assert!(l < 0.3, "it swung back across your path");
}

#[test]
fn you_off_the_road_on_its_right_it_never_comes_at_you() {
    // you on the grass beyond its outer edge, 150 km/h, wobbling: it must not move toward you
    for wob in [0.0f32, 0.12] {
        let (l, r, _, _, hits, _) = fast_case(11.0, (-LANE - 4.5, -150.0, 41.7, wob), vec![], vec![], 0.6, 6.0);
        println!("you off the road on its right, wobble {wob}: moved left {l:.2} / right (toward you) {r:.2} m, contacts {hits}");
        assert!(r < 0.3, "wobble {wob}: it moved toward you");
        assert_eq!(hits, 0);
    }
}

/// trace: the head-on case, what pass_road sees each 0.1 s (t to meet, where it passes)
#[test]
#[ignore]
fn debug_head_on_road() {
    let south = line([-LANE, FAR], [-LANE, -FAR]);
    let at = south.iter().position(|p| p[1] <= 40.0).unwrap();
    let mut me = SimCar::new(0x80, south, at, true);
    me.v = 11.0;
    let p = SimCar::scripted(0x9900, ROLE_PLAYER, [-LANE, -150.0], [0.0, 1.0], 41.7);
    let mut w = World::new(vec![me, p], vec![]);
    let mut next = 0.0;
    while w.t < 3.5 {
        w.step(1.0 / 60.0);
        if w.t >= next {
            next += 0.1;
            let a = w.cars[0].as_car(false, 0);
            let b = w.cars[1].as_car(false, 0);
            println!("t {:.2} me x {:.2} z {:.1} | you z {:.1} | pass_road {:?} | offset {:.2} dodging {} why {}",
                     w.t, w.cars[0].pos[0], w.cars[0].pos[1], w.cars[1].pos[1], crate::traffic::pass_road(&a, &b),
                     w.cars[0].mem.offset, w.cars[0].mem.dodging, w.cars[0].mem.why);
        }
    }
}

// ---- REPLAY of the player's drive-log bookmarks (2026-11-22; investigations\drivelogs\export_replay.py) ----------------
// The hit car drives itself (stock brain + traffic::decide, smart); the player and every other car within 70 m replay
// what the log has; the ground is the player's height map (the game's side_clear ground test). No buildings (cast sees
// nothing). REPLAY = the cases file, REPLAY_ALT = the height map (AltitudeMap.dat bytes).

struct ReplayCase {
    n: u32,
    hit_t: f32,
    hit_id: u32,
    you_id: u32,
    t: Vec<(f32, P, P, f32, f32)>,
    p: Vec<(f32, P, P, f32, f32)>,
    o: Vec<(u32, u8, Vec<(f32, P, P, f32, f32)>)>,
}

fn replay_cases(path: &str) -> Vec<ReplayCase> {
    let text = std::fs::read_to_string(path).expect("replay file");
    let mut out = Vec::new();
    let mut cur: Option<ReplayCase> = None;
    let row = |f: &[&str]| -> (f32, P, P, f32, f32) {
        let g = |i: usize| f[i].parse::<f32>().unwrap();
        (g(0), [g(1), g(2)], vnorm([g(3), g(4)]), g(5) / 3.6, g(6))
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.is_empty() {
            continue;
        }
        match f[0] {
            "CASE" => cur = Some(ReplayCase { n: f[1].parse().unwrap(), hit_t: f[3].parse().unwrap(),
                                              hit_id: f[4].parse().unwrap(), you_id: f[5].parse().unwrap(),
                                              t: vec![], p: vec![], o: vec![] }),
            "T" => cur.as_mut().unwrap().t.push(row(&f[1..])),
            "P" => cur.as_mut().unwrap().p.push(row(&f[1..])),
            "O" => {
                let c = cur.as_mut().unwrap();
                let id: u32 = f[1].parse().unwrap();
                let role: u8 = f[2].parse().unwrap();
                let r = row(&f[3..]);
                match c.o.iter_mut().find(|x| x.0 == id) {
                    Some(x) => x.2.push(r),
                    None => c.o.push((id, role, vec![r])),
                }
            }
            "END" => out.push(cur.take().unwrap()),
            _ => {}
        }
    }
    out
}

/// signed distance of q from a polyline (+ = right of its direction)
fn side_of(line: &[P], q: P) -> f32 {
    let (mut best, mut sd) = (f32::MAX, 0.0);
    for w in line.windows(2) {
        let d = vsub(w[1], w[0]);
        let l2 = vdot(d, d);
        if l2 < 1e-6 {
            continue;
        }
        let t = (vdot(vsub(q, w[0]), d) / l2).clamp(0.0, 1.0);
        let p = vadd(w[0], vmul(d, t));
        let e = vlen(vsub(q, p));
        if e < best {
            best = e;
            let h = vnorm(d);
            sd = vdot(vsub(q, p), right(h));
        }
    }
    sd
}

/// one case: the hit car's trace and a summary (contact with you, clearance, side flips, how far it moved and which way)
fn replay_one(c: &ReplayCase, alt: &std::rc::Rc<Vec<f32>>, trace: bool) -> (bool, f32, u32, f32, f32) {
    // the hit car's road: its own logged points, ~3 m apart, then straight on
    let mut route: Vec<P> = vec![c.t[0].1];
    for s in c.t.iter() {
        if vlen(vsub(s.1, *route.last().unwrap())) >= 3.0 {
            route.push(s.1);
        }
    }
    let last = *c.t.last().unwrap();
    for k in 1..=60 {
        route.push(vadd(last.1, vmul(last.2, 5.0 * k as f32)));
    }
    let road = route.clone();
    let mut me = SimCar::new(c.hit_id, route, 0, true);
    me.fwd = c.t[0].2;
    me.v = c.t[0].3.abs();
    me.y = c.t[0].4;
    // 2026-11-29: REPLAY_OLD = Mem.old for the replayed smart car (e.g. 511: the rules before 11-29)
    me.mem.old = std::env::var("REPLAY_OLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let early: Vec<f32> = c.t.iter().filter(|s| s.0 < 2.0).map(|s| s.3.abs()).collect();
    me.target = (early.iter().sum::<f32>() / early.len().max(1) as f32).max(4.0);
    let mut you = SimCar::scripted(c.you_id, ROLE_PLAYER, c.p[0].1, c.p[0].2, c.p[0].3);
    you.track = c.p.clone();
    let mut cars = vec![me, you];
    for (id, role, tr) in c.o.iter() {
        let mut o = SimCar::scripted(*id, *role, tr[0].1, tr[0].2, tr[0].3);
        o.track = tr.clone();
        cars.push(o);
    }
    let mut w = World::new(cars, vec![]);
    w.alt = Some(alt.clone());
    let dt = 1.0 / 60.0;
    let old_rules = crate::traffic::JUNCTION_V2.load(std::sync::atomic::Ordering::Relaxed) & 64 != 0;
    let (mut hit, mut min_clear, mut flips, mut last_side, mut step) = (false, f32::MAX, 0u32, 0.0f32, 0u32);
    let lat0 = side_of(&road, w.cars[0].pos);
    // at the closest moment: how far the car had moved across its road, and on which side of it you were
    let (mut lat_at_closest, mut you_at_closest) = (0.0f32, 0.0f32);
    let mut lat_max = 0.0f32;
    while w.t < c.hit_t + 1.0 {
        w.step(dt);
        step += 1;
        let (a, b) = (&w.cars[0], &w.cars[1]);
        let ca = circles(a, a.pos, a.fwd);
        let cb = circles(b, b.pos, b.fwd);
        let mut clear = f32::MAX;
        for p in ca.iter() {
            for q in cb.iter() {
                clear = clear.min(vlen(vsub(*p, *q)) - a.half_wid - b.half_wid);
            }
        }
        let lat = side_of(&road, a.pos) - lat0;
        let you_side = side_of(&road, b.pos) - side_of(&road, a.pos);
        lat_max = lat_max.max(lat.abs());
        if clear < min_clear && w.t <= c.hit_t + 0.5 {
            lat_at_closest = lat;
            you_at_closest = you_side;
        }
        min_clear = min_clear.min(clear);
        if clear < 0.0 && w.t <= c.hit_t + 0.5 {
            hit = true;
        }
        let m = a.mem;
        // the dodge's SIDE (11-22: Mem.dodge_side; 11-16: the sign of its +-2.6 choice)
        let side = if old_rules {
            if m.offset > 2.0 { 1.0 } else if m.offset < -2.0 { -1.0 } else { 0.0 }
        } else {
            m.dodge_side
        };
        if side != 0.0 && last_side != 0.0 && side != last_side {
            flips += 1;
        }
        if side != 0.0 {
            last_side = side;
        }
        if trace && step % 6 == 0 && w.t > c.hit_t - 3.0 {
            println!("  {:5.2} v {:5.1} km/h lat {:+5.2} | off {:+5.2} {}{}{} threat {} tt {:4.2} tl {:+6.2} | gap {:5.1} for {} | you {:+6.1} m to its side, {:5.1} m away, {:5.1} km/h, clear {:6.2}",
                     w.t, a.v * 3.6, lat, m.offset, if m.dodging { "D" } else { "-" }, if m.holding { "H" } else { "-" },
                     if m.brace > 0.0 { "B" } else if m.yield_fast { "Y" } else { "-" }, if m.threat == c.you_id { "YOU" } else if m.threat == 0 { "-  " } else { "oth" },
                     m.threat_t, m.threat_lat, if m.gap > 999.0 { 999.0 } else { m.gap },
                     if m.waiting_for == c.you_id { "YOU" } else if m.waiting_for == 0 { "-" } else { "oth" },
                     you_side, vlen(vsub(b.pos, a.pos)), b.v * 3.6, clear);
        }
    }
    // + = it had moved toward the side you passed on
    (hit, min_clear, flips, if you_at_closest > 0.0 { lat_at_closest } else { -lat_at_closest }, lat_max)
}

#[test]
#[ignore]
fn replay_bookmarks() {
    let path = std::env::var("REPLAY").unwrap_or_else(|_| r"D:\Projects Overflow\City Racing Work\investigations\drivelogs\replay_20261122.txt".into());
    let alt_path = std::env::var("REPLAY_ALT").unwrap_or_else(|_| r"D:\Projects Overflow\City Racing Work\investigations\drivelogs\altitude_RE_20261122.bin".into());
    let raw = std::fs::read(&alt_path).expect("height map");
    let alt: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let alt = std::rc::Rc::new(alt);
    let only: Option<u32> = std::env::var("ONLY").ok().and_then(|s| s.parse().ok());
    // REPLAY_BITS=64: the 11-16 dodge + prediction (what the player drove with), to compare
    let bits: u32 = std::env::var("REPLAY_BITS").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    crate::traffic::JUNCTION_V2.store(bits, std::sync::atomic::Ordering::Relaxed);
    println!("rules: {}", if bits & 64 != 0 { "11-16 (installed)" } else { "11-22 (new)" });
    let mut rows = Vec::new();
    for c in replay_cases(&path) {
        if only.is_some_and(|o| o != c.n) {
            continue;
        }
        println!("=== case {} (hit car {:#x}, hit at {:.1} s)", c.n, c.hit_id, c.hit_t);
        let (hit, clear, flips, moved, lat_max) = replay_one(&c, &alt, true);
        rows.push(format!("case {}: contact with you {:5}  closest {:+5.2} m  side flips {}  by then moved {:5.2} m {}",
                          c.n, hit, clear, flips, moved.abs(), if moved > 0.05 { "TOWARD the side you passed" } else if moved < -0.05 { "away from you" } else { "(stayed)" })
                  + &format!("  widest {lat_max:4.2} m"));
    }
    crate::traffic::JUNCTION_V2.store(0, std::sync::atomic::Ordering::Relaxed);
    println!("\n{}", rows.join("\n"));
}

/// 11-22: the moving-over times, 11-16 rules (bit 64) against 11-22
#[test]
#[ignore]
fn debug_dodge_quick_ab() {
    for bits in [64u32, 0] {
        crate::traffic::JUNCTION_V2.store(bits, std::sync::atomic::Ordering::Relaxed);
        for head_on in [false, true] {
            for v in [3.0f32, 11.0] {
                let (t, crashes, slowest) = dodge_time_way(v, 80.0, head_on);
                println!("{} {} at {v:4} m/s: 2 m aside after {:?} s, crashes {crashes}, slowest {slowest:.1}",
                         if bits & 64 != 0 { "11-16" } else { "11-22" }, if head_on { "head-on" } else { "behind " }, t);
            }
        }
    }
    crate::traffic::JUNCTION_V2.store(0, std::sync::atomic::Ordering::Relaxed);
}

// ---- 2026-11-28: the player's 0-key bookmarks (investigations\2026-11-28-traffic): too slow to move aside -> stay put;
// a fast car CROSSING my path -> a meeting with CROSS_BUF s of slack; already committed -> keep going

/// an attentive traffic car creeping at `my_v` with a racer 50 m behind it in its lane at 40 m/s: its top speed until
/// the racer arrives, whether it ever stayed put for it (Mem.yield_fast), and how far it moved sideways
fn slow_car_vs_fast(my_v: f32) -> (f32, bool, f32) {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 6, true);
    me.v = my_v;
    let racer = SimCar::scripted(0x7777, ROLE_RACER, [LANE, me.pos[1] - 50.0], [0.0, 1.0], 40.0);
    let mut w = World::new(vec![me, racer], vec![]);
    let (mut top, mut yielded, mut side) = (0.0f32, false, 0.0f32);
    w.run_until(1.15, 1.0 / 60.0, |w| {
        let c = &w.cars[0];
        top = top.max(c.v);
        yielded |= c.mem.yield_fast;
        side = side.max((c.pos[0] - LANE).abs());
        false
    });
    (top, yielded, side)
}

#[test]
fn slow_car_stays_put_for_a_fast_car() {
    for v in [0.0f32, 1.0, 2.0] {
        let (top, yielded, side) = slow_car_vs_fast(v);
        // it does not roll forward to "move over" (the game moved such cars 0.02 m sideways in 2 s, forward into
        // the fast car's path at junctions): no faster than it was, and it says so in the drive log
        assert!(top <= v + 0.3, "creeping at {v} m/s it sped up to {top:.2}");
        assert!(yielded, "at {v} m/s it never stayed put for the racer");
        assert!(side < 0.3, "at {v} m/s it moved {side:.2} m sideways");
    }
    // fast enough to move aside: still a dodge, as before
    let (_, yielded, _) = slow_car_vs_fast(6.0);
    assert!(!yielded, "at 6 m/s it should move over, not stay put");
}

/// me north at `my_v` on north_straight; a racer going east at 30 m/s crosses my lane `ahead` m in front of me, timed
/// to reach my lane `late` s after I would have reached that spot. Returns (my front's distance short of its line when
/// it crossed my lane: + = short, - = past; my slowest speed; crashes)
fn crossing_case(my_v: f32, ahead: f32, late: f32) -> (f32, f32, u32) {
    let mut me = SimCar::new(0x1100, north_straight(), 6, true);
    me.v = my_v;
    let z_cross = me.pos[1] + ahead;
    let arrive = ahead / my_v + late;
    let racer = SimCar::scripted(0x7777, ROLE_RACER, [LANE - 30.0 * arrive, z_cross], [1.0, 0.0], 30.0);
    let mut w = World::new(vec![me, racer], vec![]);
    let (mut short, mut slowest, mut done) = (f32::MAX, f32::MAX, false);
    w.run_until(arrive + 1.0, 1.0 / 60.0, |w| {
        let (c, r) = (&w.cars[0], &w.cars[1]);
        slowest = slowest.min(c.v);
        if !done && r.pos[0] >= LANE {
            done = true;
            short = z_cross - r.half_wid - (c.pos[1] + c.half_len);
        }
        false
    });
    (short, slowest, w.crashes)
}

#[test]
fn a_fast_car_crossing_close_behind_my_time_is_given_way_to() {
    // I would reach its line 0.35 s before it: the old exact-moment test saw "I am gone by then" and drove on; with
    // the slack I stop short of its path
    let (short, _, crashes) = crossing_case(9.0, 30.0, 0.35);
    assert!(short > 0.5, "my front was {short:.2} m short of its line (- = in or past it)");
    assert_eq!(crashes, 0);
}

#[test]
fn already_in_a_fast_cars_path_i_keep_going() {
    // its line 2 m ahead of my front at 12 m/s: too close to stop short (braking distance ~10 m) - keep going and
    // clear it rather than stopping in its way
    let (_, slowest, crashes) = crossing_case(12.0, 4.0, 1.0);
    assert!(slowest > 10.0, "it braked to {slowest:.2} m/s in a crossing it could not stop short of");
    assert_eq!(crashes, 0);
}

// ------------------------------------------------------------------ 2026-11-29: getting out of jams (A-H)
// Scenes rebuilt from the player's night of 11-29 (investigations\2026-11-29-jams). Each runs with the old rules
// (Mem.old = OLD_ALL on every car) and the new: the old stay stuck, the new get through with no crash.

fn north_from(z: f32) -> Vec<P> {
    line([LANE, z], [LANE, z + 140.0])
}

fn set_old(w: &mut World, old: u32) {
    for c in w.cars.iter_mut() {
        c.mem.old = old;
    }
}

/// A. nose to nose (25 % of the jams): A northbound in its lane, B southbound half in A's lane (it cut a corner), their
/// noses 3 m apart, two cars queued behind each. (A got 10 m past B's start, B 8 m past A's, crashes, touches)
fn face_scene(old: u32, secs: f32) -> (bool, bool, u32, u32, World) {
    let b_line = |z: f32| join(&[line([0.4, z], [0.4, -6.0]), line([-LANE, -14.0], [-LANE, -140.0])]);
    let cars = vec![
        SimCar::new(0xF100, north_from(-2.1), 0, true),
        SimCar::new(0xF200, b_line(5.1), 0, true),
        SimCar::new(0xF101, north_from(-9.0), 0, true),
        SimCar::new(0xF102, north_from(-15.5), 0, true),
        SimCar::new(0xF201, b_line(12.0), 0, true),
        SimCar::new(0xF202, b_line(18.5), 0, true),
    ];
    let mut w = World::new(cars, vec![]);
    set_old(&mut w, old);
    w.run_until(secs, 1.0 / 60.0, |w| w.cars[0].pos[1] > 10.0 && w.cars[1].pos[1] < -8.0);
    let (a, b) = (w.cars[0].pos[1] > 10.0, w.cars[1].pos[1] < -8.0);
    (a, b, w.crashes, w.touches, w)
}

/// trace any 2026-11-29 scene: SCENE = face | knot | dead | blocked, OLD = Mem.old, every 1 s (SECS long)
#[test]
#[ignore]
fn debug_jam_scene() {
    let old: u32 = std::env::var("OLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let secs: f32 = std::env::var("SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(40.0);
    let scene = std::env::var("SCENE").unwrap_or("face".into());
    let mut w = match scene.as_str() {
        "pile" => World::new(pile_cars(&pile_mk), vec![]),
        "hardknot" => {
            let west = |x: f32| line([x, LANE], [-FAR, LANE]);
            World::new(vec![SimCar::new(0xB100, north_from(-1.6), 0, true), SimCar::new(0xB200, west(3.5), 0, true),
                            SimCar::new(0xB101, north_from(-9.0), 0, true), SimCar::new(0xB201, west(13.0), 0, true),
                            SimCar::scripted(0xB900, ROLE_TRAFFIC, [-4.0, LANE], [-1.0, 0.0], 0.0)], vec![])
        }
        "knot" => {
            let west = |x: f32| line([x, LANE], [-FAR, LANE]);
            World::new(vec![SimCar::new(0xB100, north_from(-1.6), 0, true), SimCar::new(0xB200, west(3.5), 0, true),
                            SimCar::new(0xB101, north_from(-9.0), 0, true), SimCar::new(0xB102, north_from(-15.5), 0, true),
                            SimCar::new(0xB201, west(10.5), 0, true), SimCar::new(0xB202, west(17.0), 0, true)], vec![])
        }
        "dead" => World::new(vec![SimCar::new(0xE101, north_from(-4.6), 0, true), SimCar::new(0xE102, north_from(-11.0), 0, true),
                                  SimCar::new(0xE103, north_from(-17.5), 0, true),
                                  SimCar::scripted(0xE900, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 0.0)], vec![]),
        "blocked" => {
            let mut w = World::new(vec![SimCar::new(0xC101, north_from(-6.6), 0, true), SimCar::new(0xC102, north_from(-13.2), 0, true),
                                        SimCar::new(0xC103, north_from(-19.8), 0, true),
                                        SimCar::scripted(0xC901, ROLE_TRAFFIC, [LANE, 0.0], [0.3, 0.95], 0.0),
                                        SimCar::scripted(0xC902, ROLE_TRAFFIC, [-LANE, 0.5], [-0.2, 0.98], 0.0)],
                                   vec![Wall { lo: [-20.0, -90.0], hi: [-5.0, 30.0] }, Wall { lo: [5.0, -90.0], hi: [20.0, 30.0] }]);
            w.builder = Some(|p: P, f: P| if f[1] < 0.0 { line([-LANE, p[1]], [-LANE, p[1] - 80.0]) } else { line([LANE, p[1]], [LANE, p[1] + 80.0]) });
            w
        }
        _ => {
            let b_line = |z: f32| join(&[line([0.4, z], [0.4, -6.0]), line([-LANE, -14.0], [-LANE, -140.0])]);
            World::new(vec![SimCar::new(0xF100, north_from(-2.1), 0, true), SimCar::new(0xF200, b_line(5.1), 0, true),
                            SimCar::new(0xF101, north_from(-9.0), 0, true), SimCar::new(0xF102, north_from(-15.5), 0, true),
                            SimCar::new(0xF201, b_line(12.0), 0, true), SimCar::new(0xF202, b_line(18.5), 0, true)], vec![])
        }
    };
    set_old(&mut w, old);
    let n = w.cars.iter().filter(|c| !c.scripted).count();
    let every: f32 = std::env::var("EVERY").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let mut next = 0.0;
    let mut last_crash = 0;
    while w.t < secs {
        w.step(1.0 / 60.0);
        let crashed = w.crashes != last_crash;
        last_crash = w.crashes;
        if w.t >= next || crashed {
            if crashed {
                println!("*** CRASH {:#x} into {:#x} at {:.2} m/s", w.last_crash.0, w.last_crash.1, w.last_crash.2);
            } else {
                next += every;
            }
            println!("t {:4.1} crashes {} touches {}", w.t, w.crashes, w.touches);
            for c in w.cars.iter().take(n) {
                let m = &c.mem;
                let aim = c.route[c.ri.min(c.route.len() - 1)];
                println!("   {:#x} ({:6.1},{:6.1}) h ({:5.2},{:5.2}) v {:5.2} wf {:#x} why {} gap {:5.1} wait {:4.1} stuck {:4.1} esc {:.1}/{} fail {} off {:4.1} around {} face {} knot {:#x} pass {:#x} turn {}/{} tries {} humble {:.1} aim ({:.1},{:.1}) rr {}",
                         c.id, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.v, m.waiting_for, m.why, m.gap.min(99.0), m.wait_t,
                         m.stuck_t, m.escape.left, m.escape.reverse, m.esc_fail, m.offset, m.around, m.face, m.knot_for,
                         m.pass_head, m.turn.i, m.turn.n, m.turn_tries, m.humble, aim[0], aim[1], c.rerouted);
            }
        }
    }
}

#[test]
fn nose_to_nose_both_keep_right() {
    let (oa, ob, _, _, _) = face_scene(OLD_ALL, 40.0);
    let (a, b, crashes, touches, w) = face_scene(0, 40.0);
    println!("nose to nose: old rules A past {oa} B past {ob}; new A past {a} B past {b} in {:.1} s, crashes {crashes}, touches {touches}",
             w.t);
    assert!(!(oa && ob), "the old rules got through - the scene does not show the jam");
    assert!(a && b, "still nose to nose after {:.0} s", w.t);
    assert_eq!(crashes, 0);
}

/// B. a knot (16 %), the player's T junction at 1200 s: Y (westbound) stopped in the junction mouth across the
/// northbound lane, S (northbound) with its nose against Y's side - each in the other's path; queues behind both.
/// (S through, Y through, crashes, seconds)
fn knot_scene(old: u32, secs: f32) -> (bool, bool, u32, f32) {
    let west = |x: f32| line([x, LANE], [-FAR, LANE]);
    let cars = vec![
        SimCar::new(0xB100, north_from(-1.6), 0, true), // S: its nose at z 0.5, Y's side at z 0.9
        SimCar::new(0xB200, west(3.5), 0, true),        // Y: across the northbound lane (x 1.4..5.6)
        SimCar::new(0xB101, north_from(-9.0), 0, true),
        SimCar::new(0xB102, north_from(-15.5), 0, true),
        SimCar::new(0xB201, west(10.5), 0, true),
        SimCar::new(0xB202, west(17.0), 0, true),
    ];
    let mut w = World::new(cars, vec![]);
    set_old(&mut w, old);
    // through: past the junction, or at the end of its route (parked off the map, y 1000)
    let s_thr = |c: &SimCar| c.pos[1] > 20.0;
    let y_thr = |c: &SimCar| c.pos[0] < -20.0 || c.pos[1] == 1000.0;
    w.run_until(secs, 1.0 / 60.0, |w| s_thr(&w.cars[0]) && y_thr(&w.cars[1]));
    (s_thr(&w.cars[0]), y_thr(&w.cars[1]), w.crashes, w.t)
}

/// B, harder: Y's own way out is blocked too (a car standing in its exit lane that never moves) - going first cannot help;
/// only Y backing out of S's way lets S's queue go. (S through, crashes, seconds)
fn hard_knot(old: u32, secs: f32) -> (bool, u32, f32) {
    let west = |x: f32| line([x, LANE], [-FAR, LANE]);
    let cars = vec![
        SimCar::new(0xB100, north_from(-1.6), 0, true),
        SimCar::new(0xB200, west(3.5), 0, true),
        SimCar::new(0xB101, north_from(-9.0), 0, true),
        SimCar::new(0xB201, west(13.0), 0, true),
        SimCar::scripted(0xB900, ROLE_TRAFFIC, [-4.0, LANE], [-1.0, 0.0], 0.0),
    ];
    let mut w = World::new(cars, vec![]);
    set_old(&mut w, old);
    w.run_until(secs, 1.0 / 60.0, |w| w.cars[0].pos[1] > 20.0);
    (w.cars[0].pos[1] > 20.0, w.crashes, w.t)
}

#[test]
fn hard_knot_backs_out_of_the_way() {
    let (os, ocr, ot) = hard_knot(OLD_ALL, 60.0);
    let (s, crashes, t) = hard_knot(0, 60.0);
    println!("hard knot (its exit blocked): old S through {os} in {ot:.1} s, crashes {ocr}; new S through {s} in {t:.1} s, crashes {crashes}");
    assert!(s, "S still blocked after {t:.0} s");
    assert_eq!(crashes, 0);
}

#[test]
fn knot_backs_out_of_the_way() {
    let (os, oy, ocr, ot) = knot_scene(OLD_ALL, 40.0);
    let (s, y, crashes, t) = knot_scene(0, 40.0);
    println!("knot: old S through {os} Y through {oy} in {ot:.1} s, crashes {ocr}; new S {s} Y {y} in {t:.1} s, crashes {crashes}");
    assert!(s && y, "still knotted after {t:.0} s");
    assert_eq!(crashes, 0);
}

/// D. a wreck in the lane on a straight (x = wreck's x; 1.8 = dead in the lane: a 3 m line leaves 1.2 m; 2.4 = toward the
/// kerb: the line that is clean leaves 0.8 m = tight):
/// (my top speed while level with it, time from 15 m before it to 10 m past, crashes)
fn wreck_pass(old: u32, wreck_x: f32) -> (f32, f32, u32) {
    let mut me = SimCar::new(0xD100, north_from(-60.0), 0, true);
    me.v = 8.0;
    let wreck = SimCar::scripted(0xD900, ROLE_TRAFFIC, [wreck_x, 0.0], [0.0, 1.0], 0.0);
    let mut w = World::new(vec![me, wreck], vec![]);
    set_old(&mut w, old);
    let (mut top, mut t0, mut t1) = (0.0f32, None, None);
    w.run_until(60.0, 1.0 / 60.0, |w| {
        let c = &w.cars[0];
        if c.pos[1] > -3.0 && c.pos[1] < 3.0 {
            top = top.max(c.v);
        }
        if t0.is_none() && c.pos[1] > -17.1 {
            t0 = Some(w.t);
        }
        if t1.is_none() && c.pos[1] > 10.0 {
            t1 = Some(w.t);
        }
        t1.is_some()
    });
    (top, t1.unwrap_or(99.0) - t0.unwrap_or(0.0), w.crashes)
}

#[test]
fn wreck_is_passed_at_25_and_slower_when_tight() {
    let (old_top, old_t, _) = wreck_pass(OLD_ALL, LANE);
    let (top, t, crashes) = wreck_pass(0, LANE);
    let (tight_top, tight_t, tight_crashes) = wreck_pass(0, 2.4);
    println!("wreck in the lane: old {:.1} km/h, {old_t:.1} s; new {:.1} km/h, {t:.1} s, crashes {crashes}; toward the kerb (tight, 0.8 m): {:.1} km/h, {tight_t:.1} s, crashes {tight_crashes}",
             old_top * 3.6, top * 3.6, tight_top * 3.6);
    assert!(top > 5.5, "level with the wreck at only {:.1} km/h", top * 3.6);
    assert!(top < 8.0);
    assert!(t < old_t, "no quicker past it ({t:.1} s vs {old_t:.1} s)");
    assert!(tight_top < 4.0, "tight, but {:.1} km/h", tight_top * 3.6);
    assert_eq!(crashes + tight_crashes, 0);
}

/// E. a dead queue: a wreck in the lane, the first car stopped 0.4 m behind it (too close to swing out, and the car
/// behind blocks its reverse), two more behind. (how many got 10 m past the wreck, crashes, seconds)
fn dead_queue_scene(old: u32, secs: f32) -> (usize, u32, f32) {
    let cars = vec![
        SimCar::new(0xE101, north_from(-4.6), 0, true),
        SimCar::new(0xE102, north_from(-11.0), 0, true),
        SimCar::new(0xE103, north_from(-17.5), 0, true),
        SimCar::scripted(0xE900, ROLE_TRAFFIC, [LANE, 0.0], [0.0, 1.0], 0.0),
    ];
    let mut w = World::new(cars, vec![]);
    set_old(&mut w, old);
    w.run_until(secs, 1.0 / 60.0, |w| w.cars[..3].iter().all(|c| c.pos[1] > 10.0));
    (w.cars[..3].iter().filter(|c| c.pos[1] > 10.0).count(), w.crashes, w.t)
}

#[test]
fn dead_queue_is_passed() {
    let (old_n, _, _) = dead_queue_scene(OLD_ALL, 60.0);
    let (n, crashes, t) = dead_queue_scene(0, 60.0);
    println!("dead queue behind a wreck: old rules {old_n}/3 past it; new {n}/3 in {t:.1} s, crashes {crashes}");
    assert!(n > old_n, "no better than the old rules ({n} vs {old_n})");
    assert!(n >= 2, "only {n}/3 past the wreck");
    assert_eq!(crashes, 0);
}

/// F. blocked for good: both lanes closed by wrecks, buildings both sides (no way round), three cars queued. The road
/// network after a turn: the southbound lane. (cars that turned and got 25 m back south, crashes, touches)
fn blocked_scene(old: u32, secs: f32) -> (usize, u32, u32, World) {
    let cars = vec![
        SimCar::new(0xC101, north_from(-6.6), 0, true),
        SimCar::new(0xC102, north_from(-13.2), 0, true),
        SimCar::new(0xC103, north_from(-19.8), 0, true),
        SimCar::scripted(0xC901, ROLE_TRAFFIC, [LANE, 0.0], [0.3, 0.95], 0.0),
        SimCar::scripted(0xC902, ROLE_TRAFFIC, [-LANE, 0.5], [-0.2, 0.98], 0.0),
    ];
    // buildings 5 m from the centre line both sides: no line round the wrecks (at 6.5 the first car squeezed past at 3 m)
    let walls = vec![Wall { lo: [-20.0, -90.0], hi: [-5.0, 30.0] }, Wall { lo: [5.0, -90.0], hi: [20.0, 30.0] }];
    let mut w = World::new(cars, walls);
    w.builder = Some(|p: P, f: P| if f[1] < 0.0 { line([-LANE, p[1]], [-LANE, p[1] - 80.0]) } else { line([LANE, p[1]], [LANE, p[1] + 80.0]) });
    set_old(&mut w, old);
    // gone back south on a new route (a car that drove its new route to the end is parked off the map, y 1000)
    let back = |c: &SimCar| c.rerouted > 0 && (c.pos[1] < -45.0 || c.pos[1] == 1000.0);
    w.run_until(secs, 1.0 / 60.0, |w| w.cars[..3].iter().all(|c| back(c)));
    let n = w.cars[..3].iter().filter(|c| back(c)).count();
    (n, w.crashes, w.touches, w)
}

#[test]
fn blocked_for_good_turns_around() {
    let (old_n, _, _, _) = blocked_scene(OLD_ALL, 90.0);
    let (n, crashes, touches, w) = blocked_scene(0, 90.0);
    println!("blocked for good: old rules {old_n}/3 turned back; new {n}/3 in {:.1} s, crashes {crashes}, touches {touches}", w.t);
    for c in &w.cars[..3] {
        println!("  {:#x} at ({:.1}, {:.1}) heading ({:.2}, {:.2}) rerouted {}", c.id, c.pos[0], c.pos[1], c.fwd[0], c.fwd[1], c.rerouted);
    }
    assert_eq!(old_n, 0);
    assert!(n >= 2, "only {n}/3 turned round and left");
    assert_eq!(crashes, 0);
}

/// trafficdllcheck's scene 8, straight through decide (no sim physics: the cars stay put, 40 frames): a traffic car at
/// 6 m/s, your car standing 14 m on in its lane - it should steer round you (2026-11-29: the DLL check caught the new
/// rules going straight on)
#[test]
fn dll_scene_go_round_you_standing() {
    for old in [OLD_ALL, 0] {
        let me = SimCar::new(0x7100, line([LANE, -70.0], [LANE, 70.0]), 12, true);
        let mut mc = me.as_car(false, 0);
        mc.vel = [0.0, 6.0];
        let you = SimCar::scripted(0x7900, ROLE_PLAYER, [LANE, -8.0], [0.0, 1.0], 0.0).as_car(false, 0);
        let mut mem = Mem::new();
        mem.old = old;
        let mut last = Ctrl::default();
        for _ in 0..40 {
            let stock = Ctrl { throttle: 1200.0, ..Default::default() };
            let (c, _) = decide(&mc, &mut mem, &[you], stock, 1.0 / 60.0, &mut NoRays, &|_| Wait::default());
            last = c;
        }
        println!("old {old}: controls {last:?}, around {} offset {:.1} gap {:.1} why {} wf {:#x}", mem.around, mem.offset,
                 mem.gap.min(999.0), mem.why, mem.waiting_for);
        assert!(last.steer < -0.05 && !last.handbrake, "old {old}: does not steer round you: {last:?}");
    }
}

/// C. an escape that went nowhere: the next one goes the other way (rocking), each push harder
#[test]
fn a_failed_escape_rocks_the_other_way_harder() {
    let me_c = SimCar::new(0xC500, north_from(0.0), 0, true).as_car(false, 0);
    let mut mem = Mem::new();
    mem.escape = Escape { left: 1.0, reverse: false, steer: 0.0, nudge: false };
    let (c0, _) = decide(&me_c, &mut mem, &[], Ctrl::default(), 1.0 / 60.0, &mut NoRays, &|_| Wait::default());
    let mut mem2 = Mem::new();
    mem2.escape = Escape { left: 1.0, reverse: false, steer: 0.0, nudge: false };
    mem2.esc_fail = 2;
    let (c2, _) = decide(&me_c, &mut mem2, &[], Ctrl::default(), 1.0 / 60.0, &mut NoRays, &|_| Wait::default());
    println!("escape throttle: first {} -> after 2 that went nowhere {}", c0.throttle, c2.throttle);
    assert!(c2.throttle > c0.throttle + 500.0);
    // the plan: room both ways; after a failed FORWARD escape it picks a REVERSE one
    let mut m = Mem::new();
    m.esc_fail = 1;
    m.esc_rev = false;
    let pm = Path::of(&me_c);
    let e = plan_escape_for_test(&me_c, &pm, &m);
    println!("after a failed forward escape: {e:?}");
    assert!(e.map_or(false, |e| e.reverse));
}

/// G. a far (kinematic) car blocked by a standing car for longer than GHOST_WAIT slips through for a while
#[test]
fn a_far_car_blocked_long_slips_through() {
    let mut me = SimCar::new(0x6100, north_from(0.0), 0, true).as_car(false, 0);
    me.physics = false;
    let blocker = SimCar::scripted(0x6900, ROLE_TRAFFIC, [LANE, 6.0], [0.0, 1.0], 0.0).as_car(true, 0x1234);
    let k = Ctrl { throttle: 1500.0, ..Default::default() };
    let mut mem = Mem::new();
    let mut ghosted = 0.0;
    for i in 0..(16 * 60) {
        let _ = decide(&me, &mut mem, &[blocker], k, 1.0 / 60.0, &mut NoRays, &|_| Wait::default());
        if mem.ghost > 0.0 && ghosted == 0.0 {
            ghosted = i as f32 / 60.0;
        }
    }
    println!("far car behind a standing car: slips through after {ghosted:.1} s");
    assert!(ghosted > GHOST_WAIT - 0.5 && ghosted < GHOST_WAIT + 1.5);
}

/// H. you come in at ~25 deg off head-on, crossing its lane at ~17 m/s (the player's 0-key crashes): it never steps
/// toward where you are HEADING (here: its left, +x); braking, or a step behind you, is fine. (how far it moved toward
/// where you head (m), contacts)
fn diagonal_case(old: u32) -> (f32, u32) {
    let south = line([-LANE, FAR], [-LANE, -FAR]);
    let at = south.iter().position(|p| p[1] <= 40.0).unwrap();
    let mut me = SimCar::new(0x81, south, at, true);
    me.v = 9.0;
    // you: from its front-right (its right going south is -x), 40 m/s heading up-right across its lane, timed to reach
    // its lane where it will be in 1.2 s (it at z 40 - 9 x 1.2 = 29.2): a collision course
    let dir = vnorm([0.42, 0.91]);
    let you = SimCar::scripted(0x9910, ROLE_PLAYER, [-LANE - dir[0] * 48.0, 29.2 - dir[1] * 48.0], dir, 40.0);
    let mut w = World::new(vec![me, you], vec![]);
    set_old(&mut w, old);
    let mut toward = 0.0f32;
    while w.t < 4.0 {
        w.step(1.0 / 60.0);
        let a = &w.cars[0];
        // you come from its RIGHT (-x going south) heading to its LEFT (+x): toward where you head = +x
        toward = toward.max(a.pos[0] + LANE);
    }
    (toward, w.crashes + w.touches)
}

#[test]
#[ignore]
fn debug_diagonal() {
    let old: u32 = std::env::var("OLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let south = line([-LANE, FAR], [-LANE, -FAR]);
    let at = south.iter().position(|p| p[1] <= 40.0).unwrap();
    let mut me = SimCar::new(0x81, south, at, true);
    me.v = 9.0;
    let dir = vnorm([0.42, 0.91]);
    let you = SimCar::scripted(0x9910, ROLE_PLAYER, [-LANE - dir[0] * 48.0, 29.2 - dir[1] * 48.0], dir, 40.0);
    let mut w = World::new(vec![me, you], vec![]);
    set_old(&mut w, old);
    let mut next = 0.0;
    while w.t < 2.5 {
        w.step(1.0 / 60.0);
        if w.t >= next {
            next += 0.1;
            let (a, b) = (&w.cars[0], &w.cars[1]);
            println!("t {:4.2} me ({:5.2},{:5.1}) v {:5.2} gap {:6.1} wf {:#x} why {} off {:4.1} dodging {} | you ({:6.1},{:5.1}) | hits {}",
                     w.t, a.pos[0], a.pos[1], a.v, a.mem.gap.min(999.0), a.mem.waiting_for, a.mem.why, a.mem.offset,
                     a.mem.dodging, b.pos[0], b.pos[1], w.crashes + w.touches);
        }
    }
}

#[test]
fn coming_in_at_an_angle_it_never_steps_where_you_are_heading() {
    let (old_t, old_hits) = diagonal_case(OLD_ALL);
    let (t, hits) = diagonal_case(0);
    println!("you crossing at 25 deg off head-on: old moved {old_t:.2} m toward where you head (contacts {old_hits}); new {t:.2} m (contacts {hits})");
    assert!(t < 0.3, "it stepped {t:.2} m toward where you were heading");
    assert_eq!(hits, 0);
}

/// ... and the mirror (you come from its LEFT heading to its right): the side flips with you
#[test]
fn coming_in_at_an_angle_from_the_left_too() {
    let south = line([-LANE, FAR], [-LANE, -FAR]);
    let at = south.iter().position(|p| p[1] <= 40.0).unwrap();
    let mut me = SimCar::new(0x82, south, at, true);
    me.v = 9.0;
    let dir = vnorm([-0.42, 0.91]);
    let you = SimCar::scripted(0x9911, ROLE_PLAYER, [-LANE - dir[0] * 48.0, 29.2 - dir[1] * 48.0], dir, 40.0);
    let mut w = World::new(vec![me, you], vec![]);
    let mut toward = 0.0f32;
    while w.t < 4.0 {
        w.step(1.0 / 60.0);
        toward = toward.max(-(w.cars[0].pos[0] + LANE)); // you head to its right = -x
    }
    println!("from the left: moved {toward:.2} m toward where you head, contacts {}", w.crashes + w.touches);
    assert!(toward < 0.3);
    assert_eq!(w.crashes + w.touches, 0);
}

/// H. a move-over no longer called for: you come up fast behind it, then brake to 18 km/h - it stops moving aside
/// (old: it went on for its whole 2 s). (how far aside it went, m)
fn braked_behind(old: u32) -> f32 {
    let ids: Vec<u32> = (1..200u32).map(|k| k * 0x40).collect();
    let att = *ids.iter().find(|&&i| attentive(i)).unwrap();
    let mut me = SimCar::new(att, north_straight(), 6, true);
    me.v = 8.0;
    let you = SimCar::scripted(0x9920, ROLE_PLAYER, [LANE, me.pos[1] - 45.0], [0.0, 1.0], 38.0);
    let mut w = World::new(vec![me, you], vec![]);
    set_old(&mut w, old);
    let mut started = None;
    let mut side = 0.0f32;
    while w.t < 4.0 {
        w.step(1.0 / 60.0);
        if started.is_none() && w.cars[0].mem.dodging {
            started = Some(w.t);
        }
        if let Some(s) = started {
            if w.t > s + 0.3 {
                w.cars[1].v = 5.0; // you braked
            }
        }
        side = side.max((w.cars[0].pos[0] - LANE).abs());
    }
    side
}

#[test]
fn a_move_over_stops_when_you_brake() {
    let old_side = braked_behind(OLD_ALL);
    let side = braked_behind(0);
    println!("you braked behind it: old moved aside {old_side:.2} m, new {side:.2} m");
    assert!(side < old_side - 0.5, "new {side:.2} m vs old {old_side:.2} m");
}

/// old (11-22, bit 128) against new on the three cases above
#[test]
#[ignore]
fn debug_fast_car_rules_ab() {
    for bits in [128u32, 0] {
        crate::traffic::JUNCTION_V2.store(bits, std::sync::atomic::Ordering::Relaxed);
        for v in [0.0f32, 1.0, 2.0, 6.0] {
            let (top, y, side) = slow_car_vs_fast(v);
            println!("{} creeping {v}: top {top:.2} m/s, stayed put {y}, sideways {side:.2} m", if bits == 128 { "11-22" } else { "11-28" });
        }
        for (v, a, l) in [(9.0f32, 30.0f32, 0.35f32), (9.0, 30.0, 0.6), (12.0, 4.0, 1.0), (9.0, 30.0, -0.35)] {
            let (short, slow, cr) = crossing_case(v, a, l);
            println!("{} crossing v {v} ahead {a} late {l}: front short of its line {short:+.2} m, slowest {slow:.2}, crashes {cr}",
                     if bits == 128 { "11-22" } else { "11-28" });
        }
    }
    crate::traffic::JUNCTION_V2.store(0, std::sync::atomic::Ordering::Relaxed);
}
