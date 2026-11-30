//! Smart traffic (racemod `smarttraffic`, player 2026-11-14: "make the traffic smart ... avoid collisions from racers or
//! other cars, and get out of a pile by moving smartly avoiding the stopping cars or things or the static objects").
//! Design + engine facts: investigations\2026-11-14-traffic\DESIGN.txt.
//!
//! Called INSTEAD of the stock "something ahead?" check (0x00434170) for TRAFFIC cars only, after the stock brain
//! (state 2, 0x0043c660) has written its throttle / pedal / steering: `decide` sees that decision and has the last word.
//! The stock check only asked "is a car box on my line to my next route point right now"; two cars that are each
//! other's answer wait forever (left-turner vs right-turner, a pile at a junction). Here:
//!  1. PREDICTION: me along my route, each neighbour along its route (traffic) or its velocity (others), ~3 s ahead,
//!     two circles per car; only a real meeting in space AND time is a conflict.
//!  2. FOLLOWING: the car ahead on my path -> the Intelligent Driver Model (Treiber, Hennecke, Helbing 2000).
//!  3. RIGHT OF WAY at a crossing: racer / police / player first; then the one already in the crossing, the earlier
//!     arrival, the left-turner gives way, give way to the right, the address - both cars compute the same pair from
//!     the same numbers, so exactly one waits.
//!  4. GRIDLOCK: every waiting car names whom it waits for; a loop -> its lowest member escapes.
//!  5. ESCAPE PLANNER: short manoeuvres tried in the head (reverse / creep, steering left / straight / right), the box
//!     swept along each against the other cars and against RAYS into the game's physics world; the best is driven.
//!     After NUDGE_AFTER s without a clean one, a creep into a STOPPED car is allowed (player: "gentle nudge").
//!  6. DODGING: a fast racer / police / player car on a collision course -> move over if the side is clear, else brake;
//!     from BEHIND only ATTENTIVE drivers (about 1 in 3, player: "they can't see ... some a bit aware") react.
//!  7. STATIC THINGS IN THE LANE (poles, race boards): a forward ray -> go around if a side is clear, else stop.
//!  Honking (player: "only when it's stuck long"): silent in queues and while giving way; after HONK_WAIT s, or boxed
//!  in, or blocked by the player PLAYER_HONK s.
//! Pure: no game memory here (lib.rs reads / writes it), so the tests drive it in a simulated world.

pub type V2 = [f32; 2];

/// The 2026-11-14 evening junction rules (bit 1 keep the junction clear, 2 stop line, 4 first come first served):
/// measured OFF. 10 busy-junction runs per density (debug_busy_ab) gave no reliable gain over the installed rules - each
/// helped some patterns and hurt others by about the seed-to-seed noise - so the DLL keeps the installed behaviour.
/// Tests can switch them on (JUNCTION_V2) for the next attempt.
#[cfg(test)]
pub(crate) static JUNCTION_V2: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// bit 1 keep the junction clear, 2 stop line, 4 first come first served
#[cfg(test)]
fn v2(bit: u32) -> bool {
    JUNCTION_V2.load(core::sync::atomic::Ordering::Relaxed) & bit != 0
}
#[cfg(not(test))]
#[inline(always)]
fn v2(_bit: u32) -> bool {
    false
}

pub const ROLE_PLAYER: u8 = 0;
pub const ROLE_RACER: u8 = 1;
pub const ROLE_POLICE: u8 = 2;
pub const ROLE_TRAFFIC: u8 = 3;

pub const MAX_NB: usize = 20;
pub const MAX_PTS: usize = 14;
/// prediction horizon and step (s)
pub const HORIZON: f32 = 3.0;
pub const STEP: f32 = 0.1;
/// a car that wants to move is predicted at no less than this (m/s): "if I go now"
pub const V_PLAN: f32 = 3.0;
/// circles closer than radius + radius + this = a conflict (m)
pub const MARGIN: f32 = 0.45;
/// how often the full evaluation runs per car (s); controls follow every frame
pub const EVAL_EVERY: f32 = 0.1;
/// IDM: max acceleration, comfortable braking (m/s2), time gap (s), standstill gap (m)
pub const IDM_A: f32 = 2.0;
pub const IDM_B: f32 = 3.0;
pub const IDM_T: f32 = 1.2;
pub const IDM_S0: f32 = 2.5;
/// full pedal = this deceleration (m/s2): pedal = needed / this x 100
pub const PEDAL_DECEL: f32 = 7.0;
/// gridlock: a waiting car checks for a loop after 2.5..4.5 s (per car, so they never all move at once)
pub const GRID_MIN: f32 = 2.5;
pub const GRID_SPREAD: f32 = 2.0;
/// a blocker that is not itself waiting (parked, wrecked, a racer standing) -> go around / escape after this
pub const STALE_BLOCK: f32 = 9.0;
/// wants to move, nothing in the way, not moving: wedged -> escape after this (stock: state 5 after 1 s)
pub const WEDGED: f32 = 1.5;
/// escape: manoeuvre length (s), creep speed (m/s), simulation step (s)
pub const ESC_TIME: f32 = 1.8;
pub const ESC_SPEED: f32 = 1.6;
pub const ESC_STEP: f32 = 0.15;
pub const NUDGE_AFTER: f32 = 8.0;
pub const NUDGE_SPEED: f32 = 1.3; // ~5 km/h
/// honking
pub const HONK_WAIT: f32 = 6.0;
pub const HONK_AGAIN: f32 = 10.0;
pub const PLAYER_HONK: f32 = 3.0;
/// dodging fast cars: faster than this (m/s) and this much faster than me. 60 km/h and 30 km/h faster (player
/// 2026-11-16: "they will still aggresively give way even when I am at 42 km/h and not in their lanes"; was 40 / 20)
pub const FAST: f32 = 16.7;
pub const FAST_DIFF: f32 = 8.3;
/// a fast car is acted on only when it reaches me within this (s): seen DODGE_HORIZON out (near_key), moved for when
/// close (player 2026-11-16: "their reaction reacting from too far away")
pub const DODGE_REACT: f32 = 2.5;
/// a fast car's turning rate fades to nothing over this (s) in its predicted track: a wheel held through a bend (or a
/// correction) run on for 4 s curled its path across lanes that it never entered (player 2026-11-16: bends, grass)
pub const YAW_FADE: f32 = 1.0;
/// room to move over must be ground at road level: no lower than this below it (a river bank; under a bridge deck the
/// height map is the river bed), no higher than this above (a bank up), m. The road level = the height map under me,
/// or my body height less RIDE_MAX when that is higher (on a bridge deck)
pub const DROP_OK: f32 = 0.5;
pub const RISE_OK: f32 = 1.0;
pub const RIDE_MAX: f32 = 1.5;
pub const DODGE_OFFSET: f32 = 2.6; // a car width + margin: fully out of the fast car's way
pub const DODGE_TIME: f32 = 2.0;
/// dodging: aim this close (m: a sharp move over), keep rolling at least this fast (m/s, ~25 km/h) with this throttle
/// (of 2000), if the way ahead is free for this far (m)
pub const DODGE_LOOK: f32 = 3.5;
pub const DODGE_V: f32 = 7.0;
pub const DODGE_THROTTLE: f32 = 1600.0;
pub const DODGE_ROOM: f32 = 8.0;
/// a fast car on my line this many seconds away or less, passing this close beside me (m, past both half widths)
/// counts as coming at me
pub const DODGE_HORIZON: f32 = 4.0;
pub const DODGE_CLEAR: f32 = 0.8;
/// it will miss me, but by less than this (m past both half widths) within BRACE_T s: hold my lane, ease off (pedal
/// BRACE_PEDAL) for BRACE_HOLD s at a time - a car that stays put is one the player can steer round
pub const BRACE_CLEAR: f32 = 1.2; // was 2.0: lanes are 3.6 m apart, so a car passing in the NEXT lane braced it
pub const BRACE_T: f32 = 2.0;
pub const BRACE_HOLD: f32 = 0.5;
pub const BRACE_PEDAL: f32 = 20.0;
/// 2026-11-28 (the player's 0-key bookmarks, drivelog_20261128_170153, investigations\2026-11-28-traffic): below this
/// speed (m/s, ~11 km/h) a car cannot move aside in time - the game's traffic moved 0.02 m sideways in 2 s (median of
/// 153 dodges started below 10 km/h) - and the dodge's throttle only rolled it FORWARD, into the fast car's path. It
/// stays put instead (brakes / holds): a car that stands still is one the player can steer round
pub const DODGE_MIN_V: f32 = 3.0;
/// a fast car CROSSING my path: a meeting counts when it is where I will be within this many seconds either way (the
/// exact-moment test with a 0.45 m margin missed crossings by 0.2 s at 100+ km/h: replay case 3)
pub const CROSS_BUF: f32 = 0.7;
/// ... and I only brake for it when I can still stop short of its path (this share of my braking distance); past that
/// point, or already in its path, I keep going and clear it (braking there left me standing in its way)
pub const CROSS_COMMIT: f32 = 0.8;
/// the step of a fast car's predicted track (s)
pub const PASS_STEP: f32 = 0.05;
/// going round a standing car: sideways shifts of my route tried (m, + = right), the pace (m/s), how long a chosen
/// line is kept before looking for the way back (s), and a car slower than AROUND_SLOW (m/s) that is not traffic (the
/// player, a racer / police car stopped) counts as standing
pub const AROUND_OFFSETS: [f32; 6] = [-1.0, 1.0, -2.0, 2.0, -3.0, 3.0];
pub const AROUND_V: f32 = 3.5;
pub const AROUND_HOLD: f32 = 1.0;
pub const AROUND_SLOW: f32 = 0.6;
/// look for a way round a standing car once it is this close ahead (m, my gap to it)
pub const AROUND_NEAR: f32 = 12.0;
/// going round: steering aims at least this far ahead (m)
pub const AROUND_LOOK: f32 = 4.5;
/// static obstacles: the forward ray every this (s), side offset tried (m)
pub const RAY_EVERY: f32 = 0.25;
pub const BYPASS: f32 = 2.0;
/// keep the junction clear: a queue is cars slower than this (m/s) in my lane within this far (m) ahead; I need my
/// length + this much room behind its last car beyond a crossing before I enter it
pub const BOX_SLOW: f32 = 2.0;
pub const BOX_LOOK: f32 = 40.0;
pub const BOX_ROOM: f32 = 1.5;
/// first come, first served: waits closer than this (s) count as the same arrival (then the other rules)
pub const FIFO_TIE: f32 = 0.5;
/// wheel angle at full steering (rad), as the game's AI uses it
pub const STEER_RAD: f32 = 0.6;

// ------------------------------------------------------------------ 2026-11-29: getting out of jams (A-H)
// The player's night of 11-29 (investigations\2026-11-29-jams): 68.6 min of drive logs, on average 8 traffic cars
// standing 5 s+ near him; what held each queue: nose to nose 25 %, a car across the path 16 %, wedged 16 %, escapes
// that never got anywhere 13 %, a wall 9 %, wrecks 0.6 %. The player's picks (modals 11-29): wrecks passed at ~25 km/h
// (~12 within a metre), only DEAD queues passed, blocked for good -> turn around + new route; everything A-H; nose to
// nose = both keep right; the junction stop line if the tests show it helps; calmer move-overs that READ where the
// fast car is heading ("like real drivers do").

/// progress: a car that has not got this far (m) from where it stood counts as stuck (Mem.stuck_t). Escapes reset
/// wait_t, so a car whose escapes went nowhere never looked blocked for long - the 13 % "escape" heads
pub const PROGRESS: f32 = 3.0;
/// A. nose to nose: a standing traffic car whose heading is at least this much against mine (cos; -0.8 = 143 deg); closer
/// than FACE_BACK (m, my gap to it) I back off before keeping right
pub const FACE_COS: f32 = -0.8;
pub const FACE_BACK: f32 = 4.5;
/// A. the car picked to move gets this long (s) before the other one tries; a car facing me counts this far ahead (m)
pub const FACE_SWAP: f32 = 12.0;
pub const FACE_NEAR: f32 = 12.0;
/// A. the nose-to-nose rule keeps the other escapes off for this long (s, stuck); after it they are back
pub const FACE_OWN: f32 = 8.0;
/// A/D. going round: the pace by the room beside what I pass (m past both half widths): from AROUND_ROOM up the
/// player's ~25 km/h, closer ~12 km/h
pub const AROUND_V_FAST: f32 = 7.0;
pub const AROUND_V_TIGHT: f32 = 3.3;
pub const AROUND_ROOM: f32 = 1.0;
/// going round but standing this long (s): the line is dropped
pub const AROUND_GIVEUP: f32 = 5.0;
/// A/B. backing up out of someone's way: how long (s) and the pace (m/s)
pub const BACK_TIME: f32 = 2.5;
pub const BACK_SPEED: f32 = 1.6;
/// B. a knot: standing this long (s, + up to KNOT_SPREAD by the address, so two cars never start together) with a car
/// waiting for me ACROSS my body (heading difference over ~45 deg, |cos| < KNOT_COS)
pub const KNOT_WAIT: f32 = 5.0;
pub const KNOT_SPREAD: f32 = 3.0;
pub const KNOT_COS: f32 = 0.7;
/// E. a DEAD queue (player: "only dead queues"): nobody in it got anywhere for this long (s); a car giving way by the
/// rules for RULE_DEAD s is no working junction either. The pass: my route shifted into the other lane (m, tried in
/// this order), planned at PASS_V, no longer than PASS_MAX m
pub const DEAD_WAIT: f32 = 8.0;
pub const RULE_DEAD: f32 = 30.0;
pub const PASS_LANE: [f32; 3] = [-3.6, -3.0, -4.2];
pub const PASS_V: f32 = 5.0;
pub const PASS_MAX: f32 = 60.0;
/// F. blocked for good (player: ~20 s) -> turn around: the manoeuvre's pace (m/s), its legs (at most), a leg's longest
/// time (s), the room kept from cars / walls (m), done when turned this far (cos to the old heading)
pub const TURN_WAIT: f32 = 20.0;
pub const TURN_V: f32 = 1.6;
pub const TURN_LEGS: usize = 7;
pub const TURN_LEG_MAX: f32 = 4.0;
pub const TURN_ROOM: f32 = 0.3;
pub const TURN_DONE_COS: f32 = -0.85;
/// F. the legs ran out this far round (cos; 127 deg): done too - the new route takes it from there
pub const TURN_NEAR_COS: f32 = -0.6;
/// G. a far (kinematic) car blocked this long (s) slips through the other traffic for GHOST_T s (they cannot touch)
pub const GHOST_WAIT: f32 = 12.0;
pub const GHOST_T: f32 = 4.0;
/// H. a fast car moving ACROSS my road faster than this (m/s) is crossing it: no side-step can beat that (the player's two
/// 0-key crashes: 10-17 m/s); it is met like a crossing car - brake if it crosses ahead and I can stop, else go on
pub const CROSS_W: f32 = 4.0;
/// H. a fast car this far from my lane line (m), drifting toward it slower than NEXT_W (m/s), keeps to the next lane:
/// no move-over (47 % of the move-overs for the player were not needed: he went past 6.9 m away, median)
pub const NEXT_LANE: f32 = 2.8;
pub const NEXT_W: f32 = 1.0;
/// H. a move-over no longer called for: keep where I am this much longer (s), then back to my lane
pub const DODGE_STOP: f32 = 0.6;
pub const DODGE_MISS: f32 = 0.3;
/// leaving a jam (stuck PILE_STUCK s, for PILE_T s after): passing within PILE_GAP m of another car's body, no faster
/// than PILE_V m/s (~9 km/h) - the sim's piles cleared twice as often with the new rules, but a car leaving one at
/// 4.9 m/s clipped a car standing 0.7 m from its path
pub const PILE_STUCK: f32 = 5.0;
pub const PILE_T: f32 = 6.0;
pub const PILE_GAP: f32 = 1.0;
pub const PILE_V: f32 = 2.5;

// ------------------------------------------------------------------ small vector maths (no_std: our own sqrt)
#[inline]
pub(crate) fn add(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
#[inline]
pub(crate) fn sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
#[inline]
pub(crate) fn mul(a: V2, k: f32) -> V2 {
    [a[0] * k, a[1] * k]
}
#[inline]
pub(crate) fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
/// > 0: b is to the RIGHT of a (x right, z forward, y up: right of (0, 1) is (1, 0))
#[inline]
pub(crate) fn cross(a: V2, b: V2) -> f32 {
    a[1] * b[0] - a[0] * b[1]
}
#[inline]
pub(crate) fn len(a: V2) -> f32 {
    crate::water::libm_sqrt(dot(a, a))
}
#[inline]
pub(crate) fn norm(a: V2) -> V2 {
    let l = len(a);
    if l > 1e-6 { mul(a, 1.0 / l) } else { [0.0, 1.0] }
}
/// the right-hand unit vector of a heading
#[inline]
pub fn right(h: V2) -> V2 {
    [h[1], -h[0]]
}
pub(crate) fn fabs(x: f32) -> f32 {
    if x < 0.0 { -x } else { x }
}
pub(crate) fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    if x < lo { lo } else if x > hi { hi } else { x }
}
/// rotate unit heading h toward its right by angle a (small: one simulation step)
fn turn(h: V2, a: f32) -> V2 {
    let (s, c) = (a - a * a * a / 6.0, 1.0 - a * a / 2.0);
    norm(add(mul(h, c), mul(right(h), s)))
}
/// a stable per-car number (the address mixed) for traits and tie-breaks
pub fn mix(id: u32) -> u32 {
    let mut x = id.wrapping_mul(0x9E37_79B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^ (x >> 13)
}
/// about 1 driver in 3 checks the mirrors (player: "make some of the traffic a bit aware about the back")
pub fn attentive(id: u32) -> bool {
    mix(id) % 3 == 0
}

// ------------------------------------------------------------------ the inputs

/// a car as the decision sees it (x, z plane; y is up and ignored)
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub id: u32,
    pub pos: V2,
    /// unit forward
    pub fwd: V2,
    /// m/s, world
    pub vel: V2,
    pub half_len: f32,
    pub half_wid: f32,
    pub role: u8,
    /// a physics car (near the camera): collides, can be wedged; far cars are kinematic and never touch
    pub physics: bool,
    /// whom it waits for (from its memory; 0 = nobody), for the gridlock loop
    pub waiting_for: u32,
    /// it holds still on purpose (giving way / in a queue): predicted standing
    pub holding: bool,
    /// how long it has stood wanting to go (s, its Mem.wait_t): first come, first served at a crossing
    pub waited: f32,
    /// why it waits (its Mem.why: WHY_RULE giving way, WHY_BODY a car / thing in its path)
    pub why: u8,
    /// its turning rate (rad/s, + = turning right): the body's angular velocity y (physics cars), else 0
    pub yaw: f32,
    /// its height (m, the game's y up; car+0xa18 y): with Rays::ground, is the ground beside me at road level?
    pub y: f32,
    /// route points BEFORE path[1], oldest first (prev_n of them): the point it last passed, and the game's current
    /// target when path[1] skips it - so a route line follows a bend through every point (racer.rs route_line)
    pub prev: [V2; 2],
    pub prev_n: u8,
    /// the route ahead (traffic): pts[0] = its position
    pub path: [V2; MAX_PTS],
    pub path_n: usize,
}

impl Car {
    pub const EMPTY: Car = Car { id: 0, pos: [0.0; 2], fwd: [0.0, 1.0], vel: [0.0; 2], half_len: 2.0, half_wid: 0.9,
                                 role: ROLE_TRAFFIC, physics: true, waiting_for: 0, holding: false, waited: 0.0, why: 0, yaw: 0.0, y: 0.0, prev: [[0.0; 2]; 2], prev_n: 0,
                                 path: [[0.0; 2]; MAX_PTS], path_n: 0 };
}

impl Default for Car {
    fn default() -> Self {
        Car::EMPTY
    }
}

impl Car {
    pub fn speed(&self) -> f32 {
        len(self.vel)
    }
    /// signed speed along its heading
    pub fn vfwd(&self) -> f32 {
        dot(self.vel, self.fwd)
    }
}

/// the car's controls in the game's units: throttle 0..2000 (+0x7f8c), pedal 0..100 (+0x7f94: brake; at a standstill
/// it REVERSES), steering -1..1 (+0x7fa0, + = right), handbrake (+0x7f98)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ctrl {
    pub throttle: f32,
    pub pedal: f32,
    pub steer: f32,
    pub handbrake: bool,
}

/// what state 2 does after the call: 0 = the stock path (stuck timer -> state 5), 1 = "something ahead" (honk if
/// slow and not already honking), 2 = handled: hold the stuck timer, no honk
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    Stock = 0,
    Honk = 1,
    Handled = 2,
}

/// what the glue knows about ANY traffic car by its address (its memory slot), for following a queue to its head
/// beyond the neighbours: whom it waits for, why, how long it has been stuck (Mem.stuck_t: no real progress), whether
/// it moves. `known` = false: not a traffic car the glue remembers (the player, racers, police, a stale address)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wait {
    pub for_id: u32,
    pub why: u8,
    pub stuck: f32,
    pub moving: bool,
    pub known: bool,
}

/// rays into the world at body height. `cast` returns the distance to the first STATIC thing (a building, wall, pole,
/// board; the glue drops car bodies and the ground) or None
pub trait Rays {
    fn cast(&mut self, from: V2, to: V2) -> Option<f32>;
    /// the ground height at (x, z) - the game's height map; None = not known (then only rays judge room)
    fn ground(&mut self, _x: f32, _z: f32) -> Option<f32> {
        None
    }
}

/// a ray that sees nothing (kinematic cars, tests without walls)
pub struct NoRays;
impl Rays for NoRays {
    fn cast(&mut self, _: V2, _: V2) -> Option<f32> {
        None
    }
}

/// neighbours are cars within this (m), nearest first
pub const NEAR: f32 = 45.0;

/// how near a car counts when choosing a traffic car's neighbours (m; kept when <= NEAR, nearest first): its distance,
/// less the road a fast racer / police / player car covers in DODGE_HORIZON s. At 144 km/h a 45 m circle saw a racer
/// only 1.1 s before it arrived, too late to move over (2026-11-14)
pub fn near_key(dist: f32, role: u8, speed: f32) -> f32 {
    if role != ROLE_TRAFFIC && speed > FAST {
        let d = dist - speed * DODGE_HORIZON;
        if d > 0.0 { d } else { 0.0 }
    } else {
        dist
    }
}

// ------------------------------------------------------------------ per-car memory (lib.rs keeps one per car)

#[derive(Clone, Copy, Debug, Default)]
pub struct Escape {
    pub left: f32,
    pub reverse: bool,
    pub steer: f32,
    pub nudge: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Mem {
    /// time since the last full evaluation
    pub eval_t: f32,
    pub ray_t: f32,
    /// the last evaluation's result: speed cap from a leader / stop point (m along my path; f32::MAX = none),
    /// the leader's speed, and whom I wait for
    pub gap: f32,
    pub gap_v: f32,
    pub waiting_for: u32,
    pub holding: bool,
    /// how long I have been standing while wanting to go (s)
    pub wait_t: f32,
    /// wanting to go with nothing in the way but not moving (s)
    pub wedged_t: f32,
    pub escape: Escape,
    /// after an escape: give way to everyone for a moment (s)
    pub humble: f32,
    pub honk_t: f32,
    /// lateral offset from my route (m, + = right) and how long it lasts (dodging, going around)
    pub offset: f32,
    pub offset_t: f32,
    pub blocked_by_player: f32,
    pub static_ahead: f32,
    pub boxed_in: bool,
    pub last_plan: f32,
    /// a far (kinematic) car let out of a waiting loop: ignores other traffic for this long (s); it cannot touch them
    pub ghost: f32,
    /// why I wait: WHY_RULE = giving way by the rules (my path is clear), WHY_BODY = a standing car / thing in my path
    pub why: u8,
    /// I break a right-of-way loop by going first: ignore giving way for this long (s)
    pub first: f32,
    /// the offset is a dodge (urgent: steer harder)
    pub dodging: bool,
    /// racers (racer.rs): static things a ray hit lately (points) and how long each is still remembered (s)
    pub seen: [V2; 4],
    pub seen_t: [f32; 4],
    /// a fast car is about to pass close (but will miss): hold my lane and ease off for this long (s)
    pub brace: f32,
    /// going round a standing car on a shifted line (Mem.offset), at walking pace
    pub around: bool,
    /// the drive log (2026-11-16, the player's idea): the fast car acted on at the last look (0 = none), when it
    /// reaches me (s) and where it passes (m, + = my right)
    pub threat: u32,
    pub threat_t: f32,
    pub threat_lat: f32,
    /// a dodge (2026-11-22, the player's 8 bookmarks): its side (+1 right / -1 left, 0 = none), where it moves to and
    /// where it aims now, both across my LANE line (racer::route_line; + = right), and whether it holds. The side is
    /// kept for the whole dodge: "where I am" measured on a path that starts at me was always 0, read as "no dodge",
    /// and the next look picked a side afresh - every 0.1 s, so the car never got moving (off -2.6 / 0 / +2.6 / 0)
    pub dodge_side: f32,
    pub dodge_to: f32,
    pub dodge_lat: f32,
    pub dodge_holding: bool,
    /// 2026-11-28: staying put for a fast car I am too slow to move aside for (drive log flag 64)
    pub yield_fast: bool,
    // ---- 2026-11-29 (A-H)
    /// my speed at the last look (s): other cars read it through the glue (Wait.moving)
    pub v_last: f32,
    /// the place I stood still at, and how long I have wanted to go without getting PROGRESS m from it
    pub anchor: V2,
    pub stuck_t: f32,
    /// A. keeping right past a car facing me: I am the one moving and must back off first (face); a car faces me close
    /// ahead at all (face_pair: the nose-to-nose rule is in charge - no generic escapes, no loop rule)
    pub face: bool,
    pub face_pair: bool,
    /// A. back-offs done (or found impossible) for this pair: after one, the mover tries its line from where it is
    pub face_backs: u8,
    /// A / E. too close to swing out past car `knot_for`: back off first, the nose swinging to this side (+1 right,
    /// -1 left, 0 straight); 0 + backoff false = no back-off wanted
    pub backoff: bool,
    pub backoff_swing: f32,
    /// E. passing a dead queue in the other lane: its head (0 = not passing) and where the pass ends (the head's place)
    pub pass_head: u32,
    pub pass_end: V2,
    /// D. the pace while going round (m/s), from the room beside the car passed; the car I go round (0 = none)
    pub around_v: f32,
    pub around_for: u32,
    /// C. escapes that did not move me (rocking gets stronger and changes direction), the last one's direction and start
    pub esc_fail: u8,
    pub esc_rev: bool,
    pub esc_from: V2,
    /// B. backing out of the way of this car (0 = none); a knot back-out done in this stuck spell
    pub knot_for: u32,
    pub knot_done: bool,
    /// F. turning around: the planned legs, and after it the glue asks the game for a new route (reroute)
    pub turn: Turn,
    pub reroute: bool,
    pub turn_tries: u8,
    pub turn_cool: f32,
    /// a turn whose legs ran out before I faced back (the real car moves unlike the plan): plan the rest at once (its
    /// moves reset the stuck timer - it stood across the road waiting 20 s more)
    pub turn_resume: bool,
    /// my heading before the whole turn-around (a resumed turn still has to face back against THIS)
    pub turn_from: V2,
    /// H. the move-over was called for at this look
    pub dodge_kept: bool,
    /// leaving a jam: the pile pace holds this much longer (s)
    pub pile_t: f32,
    /// H. how long (s) the move-over has not been called for, looks in a row
    pub dodge_miss: f32,
    /// TESTS ONLY (the game never sets it): the rules before 2026-11-29 for this car, per part - 1 A, 2 B, 4 C, 8 D,
    /// 16 E, 32 F, 64 G, 128 H (a per-car switch: tests run in parallel, a global would leak between them)
    pub old: u32,
}

/// F. a turn-around: up to TURN_LEGS legs, each (reverse, steering -1..1, how far it turns me (rad, + = left), the
/// longest it may take (s)); `i` = the leg being driven, `t` its time so far, `h0` my heading when it started, `hold`
/// waiting mid-turn for a car to pass (s), `from` my heading before the whole turn
#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    pub legs: [(bool, f32, f32, f32); TURN_LEGS],
    pub n: u8,
    pub i: u8,
    pub t: f32,
    pub h0: V2,
    pub from: V2,
    pub hold: f32,
}

impl Turn {
    pub const NONE: Turn = Turn { legs: [(false, 0.0, 0.0, 0.0); TURN_LEGS], n: 0, i: 0, t: 0.0, h0: [0.0, 1.0],
                                  from: [0.0, 1.0], hold: 0.0 };
    pub fn active(&self) -> bool {
        self.i < self.n
    }
}

/// the 2026-11-29 parts, for Mem.old (tests)
pub const OLD_A: u32 = 1;
pub const OLD_B: u32 = 2;
pub const OLD_C: u32 = 4;
pub const OLD_D: u32 = 8;
pub const OLD_E: u32 = 16;
pub const OLD_F: u32 = 32;
pub const OLD_G: u32 = 64;
pub const OLD_H: u32 = 128;
/// the pile pace (tests)
pub const OLD_P: u32 = 256;
/// every part old: the rules before 2026-11-29 (tests)
pub const OLD_ALL: u32 = 511;

pub const WHY_NONE: u8 = 0;
pub const WHY_RULE: u8 = 1;
pub const WHY_BODY: u8 = 2;

impl Mem {
    /// const: the per-car slots live in a static table (lib.rs)
    pub const fn new() -> Self {
        Mem { eval_t: 0.0, ray_t: 0.0, gap: f32::MAX, gap_v: 0.0, waiting_for: 0, holding: false, wait_t: 0.0,
              wedged_t: 0.0, escape: Escape { left: 0.0, reverse: false, steer: 0.0, nudge: false }, humble: 0.0,
              honk_t: HONK_AGAIN, offset: 0.0, offset_t: 0.0, blocked_by_player: 0.0, static_ahead: f32::MAX,
              boxed_in: false, last_plan: 0.0, ghost: 0.0, why: WHY_NONE, first: 0.0, dodging: false,
              seen: [[0.0; 2]; 4], seen_t: [0.0; 4], brace: 0.0, around: false, threat: 0, threat_t: 0.0,
              threat_lat: 0.0, dodge_side: 0.0, dodge_to: 0.0, dodge_lat: 0.0, dodge_holding: false,
              yield_fast: false, v_last: 0.0, anchor: [0.0; 2], stuck_t: 0.0, face: false, face_pair: false,
              face_backs: 0, backoff: false, backoff_swing: 0.0, pass_head: 0,
              pass_end: [0.0; 2], around_v: AROUND_V, around_for: 0, esc_fail: 0, esc_rev: false, esc_from: [0.0; 2], knot_for: 0,
              knot_done: false,
              turn: Turn::NONE, reroute: false, turn_tries: 0, turn_cool: 0.0, turn_resume: false, turn_from: [0.0, 1.0], dodge_kept: false, pile_t: 0.0, dodge_miss: 0.0,
              old: 0 }
    }
}

// ------------------------------------------------------------------ paths

/// a polyline with its point count; walking it by arc length
#[derive(Clone, Copy)]
pub(crate) struct Path {
    pts: [V2; MAX_PTS],
    n: usize,
}

impl Path {
    pub(crate) fn of(c: &Car) -> Path {
        let mut p = Path { pts: [[0.0; 2]; MAX_PTS], n: 0 };
        if c.role == ROLE_TRAFFIC && c.path_n >= 2 {
            p.pts[..c.path_n].copy_from_slice(&c.path[..c.path_n]);
            p.n = c.path_n;
        } else {
            // a straight line along its velocity (or heading when standing)
            let d = if c.speed() > 0.5 { norm(c.vel) } else { c.fwd };
            p.pts[0] = c.pos;
            p.pts[1] = add(c.pos, mul(d, 400.0));
            p.n = 2;
        }
        p
    }
    /// a polyline from points (at most MAX_PTS)
    pub(crate) fn from_pts(pts: &[V2]) -> Path {
        let n = if pts.len() < MAX_PTS { pts.len() } else { MAX_PTS };
        let mut p = Path { pts: [[0.0; 2]; MAX_PTS], n };
        p.pts[..n].copy_from_slice(&pts[..n]);
        p
    }
    /// a car's own route when it has one (traffic, racers), else a straight line along its velocity: the racer logic
    /// (racer.rs) drives a RACER along its route; Path::of keeps racers on their velocity for traffic's predictions
    pub(crate) fn route(c: &Car) -> Path {
        if c.path_n >= 2 {
            let mut p = Path { pts: [[0.0; 2]; MAX_PTS], n: c.path_n };
            p.pts[..c.path_n].copy_from_slice(&c.path[..c.path_n]);
            p
        } else {
            Path::of(c)
        }
    }
    /// position and unit tangent at arc length s (clamped to the ends; past the end: straight on)
    pub(crate) fn at(&self, s: f32) -> (V2, V2) {
        let mut left = if s < 0.0 { 0.0 } else { s };
        for i in 0..self.n.saturating_sub(1) {
            let d = sub(self.pts[i + 1], self.pts[i]);
            let l = len(d);
            if l < 1e-4 {
                continue;
            }
            let t = norm(d);
            if left <= l || i + 2 == self.n {
                return (add(self.pts[i], mul(t, left)), t);
            }
            left -= l;
        }
        (self.pts[0], [0.0, 1.0])
    }
    /// arc length of the point of the path nearest to q
    pub(crate) fn s_of(&self, q: V2) -> f32 {
        let (mut best, mut best_s, mut acc) = (f32::MAX, 0.0, 0.0);
        for i in 0..self.n.saturating_sub(1) {
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            let d = sub(b, a);
            let l2 = dot(d, d);
            let l = crate::water::libm_sqrt(l2);
            let t = if l2 > 1e-8 { clamp(dot(sub(q, a), d) / l2, 0.0, 1.0) } else { 0.0 };
            let p = add(a, mul(d, t));
            let e = len(sub(q, p));
            if e < best {
                best = e;
                best_s = acc + t * l;
            }
            acc += l;
        }
        best_s
    }
    /// how much the path turns over the next `ahead` metres: + = right, - = left (radians-ish: sum of cross products)
    fn turn_over(&self, ahead: f32) -> f32 {
        let (_, t0) = self.at(0.5);
        let (_, t1) = self.at(ahead);
        cross(t0, t1)
    }
}

/// two circles per car (front and rear), radius = half width
fn circles(pos: V2, h: V2, half_len: f32, half_wid: f32) -> [V2; 2] {
    let k = if half_len > half_wid { half_len - half_wid } else { 0.0 };
    [add(pos, mul(h, k)), sub(pos, mul(h, k))]
}

pub(crate) fn min_gap(pa: V2, ha: V2, a: &Car, pb: V2, hb: V2, b: &Car) -> f32 {
    let ca = circles(pa, ha, a.half_len, a.half_wid);
    let cb = circles(pb, hb, b.half_len, b.half_wid);
    let mut m = f32::MAX;
    for x in ca.iter() {
        for y in cb.iter() {
            let d = len(sub(*x, *y)) - a.half_wid - b.half_wid;
            if d < m {
                m = d;
            }
        }
    }
    m
}

/// a predicted meeting: when (s), where along MY path (m) and along THEIRS
#[derive(Clone, Copy, Debug)]
struct Meet {
    t: f32,
    s_me: f32,
    s_them: f32,
    same_way: bool,
}

/// both moving: me at vm along pm, them at vt along pt (vt = 0: standing)
fn meet(me: &Car, pm: &Path, vm: f32, them: &Car, pt: &Path, vt: f32) -> Option<Meet> {
    let mut t = 0.0;
    while t <= HORIZON + 1e-4 {
        let (a, ha) = pm.at(vm * t);
        let (b, hb) = if vt > 0.0 { pt.at(vt * t) } else { (them.pos, them.fwd) };
        if min_gap(a, ha, me, b, hb, them) < MARGIN {
            return Some(Meet { t, s_me: vm * t, s_them: vt * t, same_way: dot(ha, hb) > 0.5 });
        }
        t += STEP;
    }
    None
}

/// distance from p to the segment a..b
fn seg_dist(p: V2, a: V2, b: V2) -> f32 {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 1e-8 { clamp(dot(sub(p, a), d) / l2, 0.0, 1.0) } else { 0.0 };
    len(sub(p, add(a, mul(d, t))))
}

/// a FAST car on its straight path (Path::of: its velocity), the stretch it covers from `t0` to `t1` s from now, as a
/// body-wide segment (its body length added at both ends): the gap from my body at `pa` / `ha` to it (m)
fn swept_gap(pa: V2, ha: V2, me: &Car, them: &Car, pt: &Path, vt: f32, t0: f32, t1: f32) -> f32 {
    let k = if them.half_len > them.half_wid { them.half_len - them.half_wid } else { 0.0 };
    let s0 = vt * t0;
    let (p0, h0) = pt.at(if s0 > 0.0 { s0 } else { 0.0 });
    let (p1, h1) = pt.at(vt * t1);
    let (p0, p1) = (sub(p0, mul(h0, k)), add(p1, mul(h1, k)));
    let ca = circles(pa, ha, me.half_len, me.half_wid);
    let d = seg_dist(ca[0], p0, p1).min(seg_dist(ca[1], p0, p1));
    d - me.half_wid - them.half_wid
}

/// `meet` for a FAST car crossing my path, with CROSS_BUF s of slack either way: where along my path I would be in its
/// way within CROSS_BUF s of it passing there
fn meet_swept(me: &Car, pm: &Path, vm: f32, them: &Car, pt: &Path, vt: f32) -> Option<Meet> {
    let mut t = 0.0;
    while t <= HORIZON + 1e-4 {
        let (a, ha) = pm.at(vm * t);
        if swept_gap(a, ha, me, them, pt, vt, t - CROSS_BUF, t + CROSS_BUF) < MARGIN {
            let (_, hb) = pt.at(vt * t);
            return Some(Meet { t, s_me: vm * t, s_them: vt * t, same_way: dot(ha, hb) > 0.5 });
        }
        t += STEP;
    }
    None
}

/// who goes first at a crossing between two TRAFFIC cars, computed the same way by both: true = `a` gives way
fn a_gives_way(a: &Car, pa: &Path, b: &Car, pb: &Path) -> bool {
    // where the two paths meet: the first predicted contact, both "going now"
    let va = if a.speed() > V_PLAN { a.speed() } else { V_PLAN };
    let vb = if b.speed() > V_PLAN { b.speed() } else { V_PLAN };
    let m = match meet(a, pa, va, b, pb, vb) {
        Some(m) => m,
        None => return false,
    };
    let (za, _) = pa.at(m.s_me);
    let (zb, _) = pb.at(m.s_them);
    let z = mul(add(za, zb), 0.5);
    let (sa, sb) = (pa.s_of(z), pb.s_of(z));
    // already in the crossing
    let (ina, inb) = (sa < a.half_len + 1.0, sb < b.half_len + 1.0);
    if ina != inb {
        return inb;
    }
    // both standing at the crossing: FIRST COME, FIRST SERVED. Waiting time orders all cars one way, so it can never
    // form a ring - "give way to the right" does at a 4-way junction (a 6-car ring locked a busy junction in the sim
    // for 60 s+, 2026-11-14 evening)
    if v2(4) && a.speed() < 0.5 && b.speed() < 0.5 && fabs(a.waited - b.waited) > FIFO_TIE {
        return a.waited < b.waited;
    }
    let (ta, tb) = (sa / va, sb / vb);
    if fabs(ta - tb) > 1.0 {
        return ta > tb;
    }
    // a left-turner gives way (right-hand traffic: oncoming is on the left)
    let (la, lb) = (pa.turn_over(20.0) < -0.5, pb.turn_over(20.0) < -0.5);
    if la != lb {
        return la;
    }
    // give way to the right
    let (ra, rb) = (cross(a.fwd, sub(b.pos, a.pos)) > 0.0, cross(b.fwd, sub(a.pos, b.pos)) > 0.0);
    if ra != rb {
        return ra;
    }
    mix(a.id) < mix(b.id)
}

// ------------------------------------------------------------------ the decision

/// IDM acceleration (m/s2) with a leader `gap` m ahead (bumper to bumper) moving at `lv`; v0 = desired speed
pub fn idm(v: f32, v0: f32, gap: f32, lv: f32) -> f32 {
    let v0 = if v0 > 0.5 { v0 } else { 0.5 };
    let r = v / v0;
    let free = 1.0 - r * r * r * r;
    if gap >= f32::MAX / 2.0 {
        return IDM_A * free;
    }
    let s = if gap > 0.1 { gap } else { 0.1 };
    let dv = v - lv;
    let mut star = IDM_S0 + v * IDM_T + v * dv / (2.0 * crate::water::libm_sqrt(IDM_A * IDM_B));
    if star < IDM_S0 {
        star = IDM_S0;
    }
    IDM_A * (free - (star / s) * (star / s))
}

/// the stock brain's own wish: its target speed from throttle = (1 - v / vt) x 2000 (or pedal for slowing)
fn stock_target(v: f32, c: &Ctrl) -> f32 {
    if c.pedal > 0.5 && v > 0.5 {
        return v * (1.0 - clamp(c.pedal / 100.0, 0.0, 1.0));
    }
    if c.throttle <= 0.5 {
        return v;
    }
    let k = c.throttle / 2000.0;
    if k >= 0.95 || v < 1.0 { 16.0 } else { v / (1.0 - k) }
}

/// one traffic car's decision. `nb` = cars within ~45 m (any role); `waits` = what the glue knows about car X (whom it
/// waits for, why, how long it is stuck, moving?), for the gridlock loop and dead queues beyond the neighbours
pub fn decide(me: &Car, mem: &mut Mem, nb: &[Car], stock: Ctrl, dt: f32, rays: &mut dyn Rays,
              waits: &dyn Fn(u32) -> Wait) -> (Ctrl, Out) {
    let v = me.vfwd();
    let pm = Path::of(me);
    mem.v_last = v;
    // progress (2026-11-29): stuck = wanting to go without getting PROGRESS m from where I stood (escapes included)
    let wants_go_now = stock.throttle > 0.5 || stock_target(if v > 0.0 { v } else { 0.0 }, &stock) > 0.8;
    if len(sub(me.pos, mem.anchor)) > PROGRESS {
        mem.anchor = me.pos;
        mem.stuck_t = 0.0;
        mem.turn_tries = 0;
        mem.esc_fail = 0;
        mem.knot_done = false;
    } else if wants_go_now || mem.turn.active() || mem.escape.left > 0.0 {
        mem.stuck_t += dt;
    }
    if mem.turn_cool > 0.0 {
        mem.turn_cool -= dt;
    }
    // F. a turn-around in progress drives itself; one whose legs ran out holds still until the rest is planned (else the
    // brain drove off on the OLD route, aiming behind it)
    if mem.turn.active() {
        return drive_turn(me, mem, nb, dt);
    }
    if mem.turn_resume && mem.turn_tries < 4 && mem.turn_cool > 0.0 && mem.old & OLD_F == 0 {
        return (Ctrl { handbrake: true, ..Default::default() }, Out::Handled);
    }
    mem.eval_t += dt;
    mem.ray_t += dt;
    if mem.humble > 0.0 {
        mem.humble -= dt;
    }
    if mem.offset_t > 0.0 {
        mem.offset_t -= dt;
        if mem.offset_t <= 0.0 {
            mem.offset = 0.0;
            mem.dodging = false;
            mem.dodge_side = 0.0;
            mem.dodge_holding = false;
        }
    }
    mem.honk_t += dt;
    if mem.ghost > 0.0 {
        mem.ghost -= dt;
    }
    if mem.first > 0.0 {
        mem.first -= dt;
    }

    // an escape in progress drives itself
    if mem.escape.left > 0.0 {
        return drive_escape(me, mem, nb, dt);
    }

    // ---- full evaluation (staggered)
    if mem.eval_t >= EVAL_EVERY {
        mem.eval_t = 0.0;
        evaluate(me, &pm, mem, nb, stock, rays, waits);
    }

    // ---- controls from the evaluation
    let v0 = stock_target(v, &stock);
    let a = idm(if v > 0.0 { v } else { 0.0 }, v0, mem.gap, mem.gap_v);
    let mut c = stock;
    let wants_go = stock.throttle > 0.5 || v0 > 0.8;
    if mem.gap < f32::MAX / 2.0 && a < 0.0 {
        // slow down / stop
        c.throttle = 0.0;
        if v > 0.4 {
            c.pedal = clamp(-a / PEDAL_DECEL * 100.0, 0.0, 100.0);
            c.handbrake = false;
        } else {
            c.pedal = 0.0;
            c.handbrake = true; // hold still (the pedal would reverse)
        }
    } else if mem.gap < f32::MAX / 2.0 {
        let free = idm(if v > 0.0 { v } else { 0.0 }, v0, f32::MAX, 0.0);
        if free > 0.05 && stock.throttle > 0.0 {
            c.throttle = stock.throttle * clamp(a / free, 0.0, 1.0);
        }
        c.handbrake = false;
    } else {
        c.handbrake = false;
    }
    // going round a standing car: steer along my route shifted sideways, at the pace the room allows (2026-11-29, the
    // player: ~25 km/h, ~12 within a metre of it; was walking pace AROUND_V everywhere: "a snail's pace")
    let around_v = if mem.around_v > 0.5 { mem.around_v } else { AROUND_V };
    if mem.around && mem.offset != 0.0 {
        c.steer = crate::racer::steer_line_look(me, &crate::racer::route_line(me), mem.offset, if v > 0.0 { v } else { 0.0 },
                                                AROUND_LOOK);
        if mem.gap >= f32::MAX / 2.0 {
            // the way is clear: the stock brain's throttle law toward the pace, at least a crawl's throttle
            c.handbrake = false;
            if v < around_v {
                c.pedal = 0.0;
                let want = (1.0 - (if v > 0.0 { v } else { 0.0 }) / around_v) * 2000.0;
                c.throttle = clamp(want, 700.0, 2000.0);
            } else {
                // over the pace: brake in proportion (a car arriving at 29 km/h for a 12 km/h squeeze was still at
                // 15 km/h level with the wreck on the old fixed 25 % pedal)
                c.throttle = 0.0;
                c.pedal = if v > around_v + 0.5 { clamp((v - around_v) * 15.0, 0.0, 60.0) } else { 0.0 };
            }
        } else if v > around_v && c.pedal < 25.0 {
            // something ahead (the braking above stays): no faster than walking pace either
            c.throttle = 0.0;
            c.pedal = 25.0;
        }
    } else if mem.dodging && mem.dodge_side != 0.0 {
        // a dodge aims across my LANE line (where it moves to, or where it holds), never across a path that starts at me
        // the look is DODGE_LOOK at any speed (v = 0 here), and a move aims DODGE_AIM_PAST beyond its spot: as quick as
        // the 11-16 steer_to, whose aim slid out with the car (it came to rest ~3.7 m out; side_clear checks to 4.7 m).
        // A hold aims at where the car is
        // - only while still more than DODGE_NEAR short of the spot (aiming past all the way took a car 4.9 m aside,
        // replay case 4): then at the spot itself
        let rl = crate::racer::route_line(me);
        let (_, lat_now) = road_coords(&rl, me.pos);
        let short = (mem.dodge_to - lat_now) * mem.dodge_side;
        let aim = if mem.dodge_holding {
            mem.dodge_lat
        } else if short > DODGE_NEAR {
            mem.dodge_to + mem.dodge_side * DODGE_AIM_PAST
        } else {
            mem.dodge_to
        };
        c.steer = crate::racer::steer_line_look(me, &rl, aim, 0.0, DODGE_LOOK);
    } else if mem.offset != 0.0 {
        c.steer = steer_to(me, &pm, mem.offset, if mem.dodging { DODGE_LOOK } else if v > 5.0 { v } else { 5.0 });
    }
    // a fast car passes close: hold my lane, ease off
    if mem.brace > 0.0 {
        mem.brace -= dt;
        if !mem.dodging {
            c.throttle = 0.0;
            if v > 2.0 && c.pedal < BRACE_PEDAL {
                c.pedal = BRACE_PEDAL;
            }
        }
    }
    // dodging: get out of the way NOW - roll on, steering to the side (player 2026-11-14: "they do it a bit slow ...
    // make it throttle a bit to the side"). A car only moves sideways while it moves forward; a hold (queue, giving
    // way) used to win and kept it standing in the racer's lane. Not when something stands close ahead of me, or the
    // car ahead needs hard braking
    if mem.dodging && mem.gap > DODGE_ROOM && a > -IDM_B {
        c.handbrake = false;
        c.pedal = 0.0;
        if v < DODGE_V && c.throttle < DODGE_THROTTLE {
            c.throttle = DODGE_THROTTLE;
        }
    }

    // ---- leaving a jam: creep past cars close to my path (the pile pace)
    if mem.stuck_t > PILE_STUCK {
        mem.pile_t = PILE_T;
    } else if mem.pile_t > 0.0 {
        mem.pile_t -= dt;
    }
    if mem.pile_t > 0.0 && mem.old & OLD_P == 0 && close_to_path(me, &pm, nb) {
        if v > PILE_V {
            c.throttle = 0.0;
            let p = clamp((v - PILE_V) * 20.0, 0.0, 60.0);
            if p > c.pedal {
                c.pedal = p;
            }
        } else if c.throttle > 700.0 {
            c.throttle = 700.0;
        }
    }

    // ---- standing while wanting to go
    let standing = fabs(v) < 0.5;
    if standing && wants_go {
        mem.wait_t += dt;
    } else if !standing {
        mem.wait_t = 0.0;
    }
    if standing && wants_go && mem.gap >= f32::MAX / 2.0 && !c.handbrake && c.throttle > 0.0 {
        mem.wedged_t += dt;
    } else {
        mem.wedged_t = 0.0;
    }
    if mem.blocked_by_player > 0.0 && standing {
        mem.blocked_by_player += dt;
    }

    // ---- escape decisions (physics cars: they can be wedged; kinematic cars never touch anything)
    let mut want_escape = false;
    // A: nose to nose, the face rule is in charge (the generic loop escape drove the HOLDER forward into the mover) - for
    // FACE_OWN s; then the old escapes again (in a 5-car pile neither of a pair could back off or keep right, and with
    // the escapes held off for good the pile never cleared: the sim's pile stood 90 s)
    if me.physics && mem.humble <= 0.0 && mem.last_plan > 0.5 && (!mem.face_pair || mem.stuck_t > FACE_OWN) {
        if mem.wedged_t > WEDGED {
            want_escape = true;
        }
        if mem.wait_t > GRID_MIN + (mix(me.id) % 1000) as f32 / 1000.0 * GRID_SPREAD && mem.waiting_for != 0 {
            if in_loop(me.id, mem.waiting_for, waits) && lowest_in_loop(me.id, waits) {
                if mem.why == WHY_RULE {
                    // a right-of-way loop (4 cars each giving way to the right): I go first, the others keep their rules
                    mem.first = 3.0;
                    mem.wait_t = 0.0;
                    mem.eval_t = EVAL_EVERY; // re-evaluate now
                } else {
                    want_escape = true;
                }
            }
        }
        if mem.wait_t > STALE_BLOCK && (!mem.around || mem.old & OLD_E != 0) {
            // the blocker never waits for anyone (parked, wrecked, standing racer) or a static thing. Not while going
            // round (2026-11-29): picking a line clears whom I wait for, and after 9 s of waiting that read as "blocked
            // by nobody" - an escape started instead of the pass just picked
            let w = mem.waiting_for;
            if w == 0 || waits(w).for_id == 0 && !nb.iter().any(|b| b.id == w && b.speed() > 0.5) {
                want_escape = true;
            }
        }
    }
    if mem.last_plan <= 0.5 {
        mem.last_plan += dt;
    }
    // G (2026-11-29). far kinematic cars cannot collide: any one blocked GHOST_WAIT s slips through the other traffic for
    // GHOST_T s (was: only the lowest of a waiting loop, after STALE_BLOCK s - far piles stood for minutes)
    let ghost_new = mem.old & OLD_G == 0 && mem.stuck_t > GHOST_WAIT && mem.ghost <= 0.0;
    if !me.physics && mem.waiting_for != 0
        && (ghost_new || mem.wait_t > STALE_BLOCK && in_loop(me.id, mem.waiting_for, waits) && lowest_in_loop(me.id, waits)) {
        mem.ghost = if ghost_new { GHOST_T } else { 4.0 };
        mem.gap = f32::MAX;
        mem.holding = false;
        mem.waiting_for = 0;
        mem.wait_t = 0.0;
        c = stock;
        c.handbrake = false;
    }
    // F (2026-11-29, the player's pick). BLOCKED FOR GOOD: TURN_WAIT s without getting anywhere, held up by something
    // that will not move (a dead queue / a loop / a wall / my own wedge), no way round, no pass -> turn around (a U-turn,
    // else a 3-point turn, planned against the cars, walls and drops), then the game builds a new route (lib.rs)
    if mem.turn_tries >= 4 {
        mem.turn_resume = false;
    }
    if me.physics && standing && mem.old & OLD_F == 0 && mem.turn_cool <= 0.0 && mem.turn_tries < 4 && !mem.around
        && (mem.turn_resume || mem.stuck_t > TURN_WAIT && blocked_for_good(me, mem, nb, waits)) {
        mem.turn_cool = if mem.turn_resume { 1.5 } else { 6.0 };
        if !mem.turn_resume {
            mem.turn_from = me.fwd;
        }
        if no_traffic_coming(me, nb) {
            mem.turn_tries += 1;
            if let Some(t) = plan_turn(me, nb, rays, mem.turn_from) {
                mem.turn = t;
                mem.turn.h0 = me.fwd;
                mem.turn.from = mem.turn_from;
                mem.escape = Escape::default();
                mem.offset = 0.0;
                mem.offset_t = 0.0;
                mem.dodging = false;
                mem.dodge_side = 0.0;
                mem.face = false;
                mem.pass_head = 0;
                return drive_turn(me, mem, nb, 0.0);
            }
        }
    }
    // A + B (2026-11-29). backing up out of someone's way: nose to nose with no room to my right yet (A), or a car waiting
    // ACROSS my body, its path blocked by me while my own path is blocked too (B: 16 % of the jams were such knots)
    if me.physics && standing && mem.humble <= 0.0 && mem.last_plan > 0.5 && mem.escape.left <= 0.0 {
        let spread = (mix(me.id) % 1000) as f32 / 1000.0;
        // (backing up only where nothing near me moves - a car coming up behind would meet my reverse)
        let still = safe_to_reverse(me, nb);
        let back_ready = mem.backoff && mem.wait_t > 1.5 + spread * 1.5 && still;
        // (one knot back-out per stuck spell: in a pile, backing out of one car's way into another's, again and again,
        // kept the sim's pile standing 90 s)
        let knot_ready = mem.old & OLD_B == 0 && mem.wait_t > KNOT_WAIT + spread * KNOT_SPREAD && still && !mem.knot_done;
        let target = if back_ready {
            nb.iter().find(|b| b.id == mem.knot_for).copied().map(|b| (b, false))
        } else if knot_ready {
            knot_victim(me, mem, nb).map(|b| (b, true))
        } else {
            None
        };
        if let Some((b, clear_path)) = target {
            mem.last_plan = 0.0;
            if let Some(e) = plan_backout(me, nb, rays, &b, clear_path, mem.backoff_swing) {
                if clear_path {
                    mem.knot_done = true;
                }
                mem.knot_for = b.id;
                mem.escape = e;
                mem.esc_from = me.pos;
                mem.esc_rev = true;
                mem.boxed_in = false;
                return drive_escape(me, mem, nb, 0.0);
            }
            if !clear_path {
                mem.face_backs = mem.face_backs.saturating_add(1); // no room behind: try the line from here
                mem.backoff = false;
            }
        }
    }
    if want_escape {
        mem.last_plan = 0.0;
        if let Some(e) = plan_escape(me, &pm, mem, nb, rays) {
            mem.escape = e;
            mem.esc_from = me.pos;
            mem.esc_rev = e.reverse;
            mem.boxed_in = false;
            return drive_escape(me, mem, nb, 0.0);
        }
        mem.boxed_in = true;
    }

    // ---- honking (player: only when stuck long)
    let mut out = Out::Handled;
    let honk_reason = (mem.wait_t > HONK_WAIT) || mem.boxed_in && mem.wait_t > 2.0 || mem.blocked_by_player > PLAYER_HONK;
    if honk_reason && mem.honk_t > HONK_AGAIN {
        mem.honk_t = 0.0;
        out = Out::Honk;
    }
    (c, out)
}

/// steering toward my route shifted sideways by `offset` (m, + = right), the stock way: local direction x 1.6;
/// aiming `look` m ahead (at least 5: shorter = sharper)
fn steer_to(me: &Car, pm: &Path, offset: f32, look: f32) -> f32 {
    let look = if look > DODGE_LOOK { look } else { DODGE_LOOK };
    let s = pm.s_of(me.pos) + look;
    let (p, t) = pm.at(s);
    let aim = add(p, mul(right(t), offset));
    let d = norm(sub(aim, me.pos));
    clamp(dot(d, right(me.fwd)) * 1.6, -1.0, 1.0)
}

/// the full evaluation: leader / stop point, waiting, dodging, static things ahead
fn evaluate(me: &Car, pm: &Path, mem: &mut Mem, nb: &[Car], stock: Ctrl, rays: &mut dyn Rays,
            waits: &dyn Fn(u32) -> Wait) {
    mem.threat = 0;
    mem.yield_fast = false;
    mem.dodge_kept = false;
    mem.backoff = false;
    let v = me.vfwd();
    let vm = if v > V_PLAN { v } else { V_PLAN };
    let mut gap = f32::MAX;
    let mut gap_v = 0.0;
    let mut wait_for = 0u32;
    let mut by_player = false;
    let mut why = WHY_NONE;
    let my_len = me.half_len;
    for b in nb.iter() {
        if b.id == me.id {
            continue;
        }
        if mem.ghost > 0.0 && b.role == ROLE_TRAFFIC {
            continue;
        }
        let pb = Path::of(b);
        let fast_other = b.role != ROLE_TRAFFIC;
        // a fast racer / police / player car ON MY LINE (behind me, or head-on), up to DODGE_HORIZON s away: move over
        // early. A car only moves sideways while rolling forward (2 m aside = ~6 m of road): from a standstill that takes
        // over 2 s, longer than the 3 s look below leaves (player 2026-11-14: "they do it a bit slow")
        // WHERE it passes (player 2026-11-14 evening: "the traffic usually swerve to the location where I going to instead
        // of going away from me"): its track run on with its turning rate, the side it passes me on at the closest
        // point. It would hit me -> move to the OTHER side; it will miss me -> hold my lane (ease off if it is close)
        let way = dot(norm(b.vel), me.fwd);
        // only a fast car coming ALONG my line (behind / head-on, within DODGE_WAY) is dodged; one crossing at an angle is
        // met by the paths below (braking): moving over for it moved INTO where it went on to (replay case 0, 11-22)
        #[cfg(test)]
        let way_min = if v2(64) { 0.5 } else { DODGE_WAY };
        #[cfg(not(test))]
        let way_min = DODGE_WAY;
        // H (2026-11-29, the player: "read my car to where I am heading ... like real drivers do"): where the fast car is
        // going against MY ROAD - sweeping across it (no side-step beats that: brake or go on, below), or keeping to the
        // next lane (no move-over: it goes past)
        let fast = fast_other && b.speed() > FAST && b.speed() > v + FAST_DIFF;
        // (side_road: where it is across MY ROAD, + = right of me - not across my heading, which swings while I step)
        let (sweeping, next_lane, side_road) = if fast && mem.old & OLD_H == 0 { road_read(me, b) } else { (false, false, 0.0) };
        // only the diagonals the move-over rule took as "along my line" (within DODGE_WAY): wider crossings keep the
        // 11-28 crossing rule below (brake if I can stop short, else go on through). And only one AHEAD of me: one coming
        // up from behind and drifting into my lane is overtaking me - the move-over rules (the replay of the player's
        // 1471 s bookmark: read as "crossing", then dropped as "already behind me" - he hit it)
        let sweeping = sweeping && (way >= way_min || way <= -way_min) && dot(sub(b.pos, me.pos), me.fwd) > 0.0;
        if sweeping {
            // it sweeps across my road (the player's two 0-key crashes: 22-35 deg off head-on, 10-17 m/s sideways; the
            // move-over side came from a prediction that flipped as he steered - a coin toss). Read it like a driver:
            // where its line crosses my path, and in time? I can stop short: brake. Too close: step BEHIND it - toward
            // the side it comes FROM (it is leaving that side) - never toward where it is heading
            let from_side = side_road; // + = it comes from my right
            if mem.dodging && mem.dodge_side * from_side > 0.0 {
                // already stepping behind it and it has not crossed my line yet: keep going (one look's timing test
                // missing it must not stop the step half way - that left the car 1 m short, and hit)
                let lat = if from_side > 0.0 { -1.0 } else { 1.0 };
                let _ = dodge(me, pm, mem, nb, lat, from_side, rays);
                mem.dodge_kept = true;
                continue;
            }
            let pb = Path::of(b);
            let s_line = line_cross_s(me, pm, b);
            let soon = meet_swept(me, pm, vm, b, &pb, b.speed()).is_some();
            if let (Some(s), true) = (s_line, soon) {
                if dot(sub(b.pos, me.pos), me.fwd) < -my_len {
                    continue; // already behind me
                }
                let stop = v * v / (2.0 * PEDAL_DECEL);
                if mem.threat == 0 {
                    mem.threat = b.id;
                    mem.threat_t = s / (if v > 1.0 { v } else { 1.0 });
                    mem.threat_lat = cross(me.fwd, sub(b.pos, me.pos));
                }
                if v < 2.0 || s - my_len >= stop * CROSS_COMMIT {
                    let g = s - my_len - 1.0;
                    if g < gap {
                        gap = if g > 0.0 { g } else { 0.0 };
                        gap_v = 0.0;
                        wait_for = b.id;
                        why = WHY_RULE;
                        by_player = b.role == ROLE_PLAYER;
                    }
                } else {
                    let lat = if from_side > 0.0 { -1.0 } else { 1.0 }; // dodge() steps AWAY from lat
                    let _ = dodge(me, pm, mem, nb, lat, from_side, rays);
                    if mem.dodging {
                        mem.dodge_kept = true;
                    }
                }
            }
            continue;
        }
        if fast && (way >= way_min || way <= -way_min) {
            let rel = sub(b.pos, me.pos);
            let behind = dot(rel, me.fwd) < -my_len;
            if !behind || attentive(me.id) {
                #[cfg(test)]
                let pass = if v2(8) { old_pass(me, b) } else { pass_of(me, b) };
                #[cfg(test)]
                let pass = if v2(16) { pass } else if v2(64) { pass_road(me, b).or(pass) } else if v2(8) { pass } else { pass_for(me, b) };
                #[cfg(not(test))]
                let pass = pass_for(me, b);
                if let Some((t, lat, _)) = pass {
                    let reach = me.half_wid + b.half_wid;
                    if t > DODGE_REACT && !mem.dodging {
                        continue; // seen, not acted on yet: it reaches me later than DODGE_REACT
                    }
                    if mem.threat == 0 || t < mem.threat_t {
                        mem.threat = b.id;
                        mem.threat_t = t;
                        mem.threat_lat = lat;
                    }
                    if next_lane && !mem.dodging {
                        // H: it keeps to the next lane - it goes past; ease off only if it passes close (as below)
                        if fabs(lat) < reach + BRACE_CLEAR && t < BRACE_T {
                            mem.brace = BRACE_HOLD;
                        }
                        continue;
                    }
                    if fabs(lat) < reach + DODGE_CLEAR {
                        // too slow to get out of its way in time: STAY PUT (brake / hold), never a dodge that rolls me
                        // forward into its path (2026-11-28; tests: bit 128 = the 11-22 rules)
                        if v < DODGE_MIN_V && !mem.dodging && !v2(128) {
                            if gap > 0.0 {
                                gap = 0.0;
                                gap_v = 0.0;
                                wait_for = b.id;
                                why = WHY_RULE;
                                by_player = false;
                            }
                            mem.yield_fast = true;
                            continue;
                        }
                        let cur_side = side_road;
                        let moving = dodge(me, pm, mem, nb, lat, cur_side, rays);
                        if mem.dodging {
                            mem.dodge_kept = true; // H: still called for (moving or holding)
                        }
                        if moving {
                            continue;
                        }
                    } else {
                        if fabs(lat) < reach + BRACE_CLEAR && t < BRACE_T && !mem.dodging {
                            mem.brace = BRACE_HOLD;
                        }
                        continue; // it misses me: no dodge, no stop for it
                    }
                } else {
                    continue; // not coming nearer
                }
            }
        }
        // how the other is predicted: traffic that is holding (and anything slow) stands; traffic otherwise "goes";
        // racers / police / the player by their velocity
        let vb = if fast_other {
            b.speed()
        } else if b.holding && b.waiting_for == me.id {
            0.0
        } else if b.speed() > V_PLAN {
            b.speed()
        } else {
            V_PLAN
        };
        // aware of it? front and sides always; behind only attentive drivers (or very close)
        let rel = sub(b.pos, me.pos);
        let behind = dot(rel, me.fwd) < -my_len;
        let aware = !behind || attentive(me.id) || len(rel) < 6.0;
        if !aware {
            continue;
        }
        // 1. a STANDING car ahead of me (not behind or level: in a pile those touch me, and my forward path cannot hit
        //    them): my own path running into its body = in my way, follow it to a stop. Going round (2026-11-29): the
        //    path I really drive - my route shifted to my line (the car I pass sits on my route, not on my line: it
        //    stopped me level with it)
        let slow_other = fast_other && b.speed() < AROUND_SLOW;
        if b.speed() < 0.5 || slow_other {
            let vb_slow = if b.speed() < 0.5 { 0.0 } else { b.speed() };
            let hit = if dot(rel, me.fwd) > 0.0 { meet(me, pm, vm, b, &pb, vb_slow) } else { None };
            if let Some(m) = hit {
                let g = m.s_me - 0.2;
                if g < gap {
                    gap = g;
                    gap_v = 0.0;
                    wait_for = b.id;
                    why = WHY_BODY;
                    by_player = b.role == ROLE_PLAYER;
                }
                continue;
            }
            // my path passes it. A standing car is predicted "going now" below - except (player 2026-11-14: right-turners
            // stopped dead for a car standing on their right near the junction) one level with me facing my way (parked
            // at the kerb, side by side: it gives way to me, I am ahead), and a traffic car that waits for nobody (parked,
            // wrecked, stuck - or just starting: the next look, 0.1 s on, sees it moving). Cars at an angle beside me
            // stay "going now": in a pile that is what lets the right of way untangle it (a body loop only escapes)
            let level_same_way = dot(rel, me.fwd) <= my_len && dot(b.fwd, me.fwd) > 0.5;
            let waits_for_nobody = b.role == ROLE_TRAFFIC && b.waiting_for == 0 && !b.holding;
            if level_same_way || waits_for_nobody || slow_other {
                continue;
            }
        }
        // a fast car CROSSING my path (not along it: those are dodged above): the meeting with CROSS_BUF s of slack
        let fast_cross = fast_other && b.speed() > FAST && way < way_min && way > -way_min && !v2(128);
        let met = if fast_cross { meet_swept(me, pm, vm, b, &pb, vb) } else { meet(me, pm, vm, b, &pb, vb) };
        let m = match met {
            Some(m) => m,
            None => continue,
        };
        if fast_cross && v > 2.0 && dot(rel, me.fwd) >= -my_len {
            // committed: its path already runs through where I am, or I can no longer stop short of it - keep going and
            // clear it (braking would leave me standing in its way)
            let in_path = swept_gap(me.pos, me.fwd, me, b, &pb, vb, 0.0, HORIZON) < MARGIN;
            let stop = v * v / (2.0 * PEDAL_DECEL);
            if in_path || m.s_me - my_len < stop * CROSS_COMMIT {
                continue;
            }
        }
        if fast_other {
            // a racer / police / the player: they go first. Coming fast from behind or across: move over if clear
            if b.speed() > FAST && b.speed() > v + FAST_DIFF && m.t <= HORIZON {
                // from behind, the same way, or HEAD-ON in my lane (a menace on the wrong side: braking alone leaves me
                // standing in its way). Across my path: braking for it (below) is right, moving over would meet it
                // along my line it was handled above (where it passes); across my path: brake for it, below
                let _ = m.same_way;
            }
            if behind {
                continue; // braking for a car behind only makes it worse
            }
            let g = m.s_me - my_len;
            if g < gap {
                gap = if g > 0.0 { g } else { 0.0 };
                gap_v = 0.0;
                wait_for = b.id;
                why = WHY_RULE;
                by_player = b.role == ROLE_PLAYER;
            }
            continue;
        }
        if m.same_way {
            // following: the leader's rear along my path
            let s_b = pm.s_of(b.pos) - b.half_len - my_len;
            let lv = dot(b.vel, me.fwd);
            if s_b < gap && dot(rel, me.fwd) > 0.0 {
                gap = if s_b > 0.0 { s_b } else { 0.0 };
                gap_v = if lv > 0.0 { lv } else { 0.0 };
                wait_for = if b.speed() < 0.5 { b.id } else { 0 };
                why = if b.speed() < 0.5 { WHY_BODY } else { WHY_NONE };
            }
            continue;
        }
        // a crossing / head-on between traffic: one gives way (unless I am breaking a loop by going first)
        let give = mem.first <= 0.0 && (mem.humble > 0.0 || a_gives_way(me, pm, b, &pb));
        if give {
            // wait at the STOP LINE: before the first place my path crosses ANY other car's path, not at the meeting
            // point (a westbound car giving way 5 m into the junction stood in the northbound lane and started the
            // knot that locked a busy junction, 2026-11-14 evening). Already past that line: at the meeting point
            let mut g = m.s_me - my_len - 1.0;
            if let Some((z0, _)) = if v2(2) { zones(me, pm, nb, 0, m.s_me) } else { None } {
                let line = z0 - my_len - 0.5;
                if line >= 0.0 && line < g {
                    g = line;
                }
            }
            if g < gap {
                gap = if g > 0.0 { g } else { 0.0 };
                gap_v = 0.0;
                wait_for = b.id;
                why = WHY_RULE;
            }
        }
    }
    // H: a move-over that is no longer called for (the fast car slowed down, turned away or keeps to its lane - the
    // player's 1085 s bookmark: it went on 2 s after he braked to 24 km/h): no further aside - hold where I am a moment,
    // then back to my lane
    // (only after DODGE_MISS s of looks in a row without it: a fast car whose pass hovers at the edge of the trigger
    // flipped every other look between "move" and "stop here" - the move went on, but in jerks: replay 11-29 case 1)
    if mem.dodging && !mem.dodge_kept {
        mem.dodge_miss += EVAL_EVERY;
    } else {
        mem.dodge_miss = 0.0;
    }
    if mem.dodging && mem.dodge_side != 0.0 && mem.dodge_miss >= DODGE_MISS && mem.old & OLD_H == 0 {
        if !mem.dodge_holding {
            let (_, lat_now) = road_coords(&crate::racer::route_line(me), me.pos);
            mem.dodge_lat = lat_now;
            mem.dodge_holding = true;
            mem.offset = lat_now;
        }
        if mem.offset_t > DODGE_STOP {
            mem.offset_t = DODGE_STOP;
        }
    }
    // keep the junction clear: no entering a crossing I cannot get out of (behind a queue that reaches back to it)
    if mem.first <= 0.0 && v2(1) {
        if let Some((g, lead)) = box_stop(me, pm, nb) {
            if g < gap {
                gap = if g > 0.0 { g } else { 0.0 };
                gap_v = 0.0;
                wait_for = lead;
                why = WHY_RULE;
            }
        }
    }
    // static things ahead: a forward ray along my path
    if me.physics && mem.ray_t >= RAY_EVERY {
        mem.ray_t = 0.0;
        let look = 5.0 + if v > 0.0 { v * 2.0 } else { 0.0 };
        let look = if look > 40.0 { 40.0 } else { look };
        let front = add(me.pos, mul(me.fwd, me.half_len + 0.2));
        let s0 = pm.s_of(me.pos);
        let (p_end, _) = pm.at(s0 + look);
        mem.static_ahead = rays.cast(front, p_end).unwrap_or(f32::MAX);
        if mem.static_ahead < look && mem.offset == 0.0 {
            // go around: right first (away from oncoming), then left
            for side in [1.0f32, -1.0] {
                let o = mul(right(me.fwd), side * BYPASS);
                if rays.cast(add(front, o), add(p_end, o)).is_none() && side_clear(me, nb, side, rays) {
                    mem.offset = side * BYPASS;
                    mem.offset_t = (mem.static_ahead + 2.0 * me.half_len) / (if v > 2.0 { v } else { 2.0 }) + 1.0;
                    break;
                }
            }
        }
    }
    if mem.static_ahead < f32::MAX / 2.0 && mem.offset == 0.0 {
        let g = mem.static_ahead - 1.5;
        if g < gap {
            gap = if g > 0.0 { g } else { 0.0 };
            gap_v = 0.0;
            wait_for = 0;
            why = WHY_BODY;
        }
    }
    // GO AROUND a car standing in my way that will not move for me: the player, a stopped racer / police car, a
    // parked / wrecked / stuck traffic car (waiting for nobody). Never a car waiting in a queue (no queue jumping)
    let blocker = if why == WHY_BODY && wait_for != 0 && gap < AROUND_NEAR {
        nb.iter().find(|b| b.id == wait_for).copied()
    } else {
        None
    };
    // A (2026-11-29). NOSE TO NOSE: a traffic car facing me close ahead in my way - each of us waited for the other, and
    // the rule below (never round a car that waits) kept BOTH standing (25 % of the player's jams). ONE moves (backs off
    // if too close, then keeps right), the other holds; both pick the same one. Found on its own (not only as the
    // blocker): while the mover backs off it still holds the other
    let facing = if mem.old & OLD_A == 0 && me.physics { face_partner(me, pm, nb) } else { None };
    let face = facing.is_some();
    mem.face_pair = face;
    if !face && mem.stuck_t < DEAD_WAIT {
        mem.face_backs = 0; // (also counts the back-offs of a dead-queue pass, while stuck)
    }
    let parked = !face && blocker.map_or(false, |b| {
        if b.role == ROLE_TRAFFIC { b.speed() < 0.5 && b.waiting_for == 0 && !b.holding } else { b.speed() < AROUND_SLOW }
    });
    // E. passing a DEAD queue (the player's pick: only a queue nobody in it got anywhere for DEAD_WAIT s, held up by
    // something that never moves - never a working junction queue): on the other lane, past its head
    let passing = mem.pass_head != 0 && blocker.map_or(false, |b| b.role == ROLE_TRAFFIC && b.speed() < 0.5);
    let mut dead_head: Option<Car> = None;
    let mut face_hold = false;
    // (not while cross traffic moves near me: a pass into a junction still flowing met it - 5 -> 11 crashes in the sim)
    let cross_moving = nb.iter().any(|o| o.id != me.id && o.speed() > 1.0 && len(sub(o.pos, me.pos)) < 25.0
        && fabs(dot(o.fwd, me.fwd)) < 0.9);
    if mem.old & OLD_E == 0 && !parked && !face && mem.pass_head == 0 && v < 0.5 && mem.stuck_t >= DEAD_WAIT && !cross_moving {
        if let Some(b) = blocker {
            if b.role == ROLE_TRAFFIC && b.speed() < 0.5 {
                if let (Chain::Dead, _, Some(far)) = chain(me, b.id, nb, waits) {
                    dead_head = Some(far);
                }
            }
        }
    }
    if parked || face || passing || dead_head.is_some() {
        let b = if let Some(f) = facing { f } else { blocker.unwrap() };
        // my distance to it (nose to nose: along my heading; else the blocker's gap)
        let gap_b = if face { dot(sub(b.pos, me.pos), me.fwd) - my_len - b.half_len } else { gap };
        // the side it is on (+ = right); dead ahead counts as right: a stopped car is passed on the LEFT (right-hand
        // traffic; the first try went round on the kerb side)
        let lat = cross(me.fwd, sub(b.pos, me.pos));
        let side = if lat < -0.5 { -1.0 } else { 1.0 };
        // look until I am past it: its length and mine beyond the gap (the 2.5 s look found a 1 m shift 'clean' 14 m
        // short of a car dead in my lane, then had to widen it to 3 m too late); a queue pass: past its head
        let rl = crate::racer::route_line(me);
        let pass_to = if let Some(h) = dead_head { Some(h.pos) } else if passing { Some(mem.pass_end) } else { None };
        let reach = match pass_to {
            Some(q) => road_coords(&rl, q).0 - road_coords(&rl, me.pos).0 + 2.0 * me.half_len + 4.0,
            None => gap_b + 2.0 * (b.half_len + me.half_len) + 2.0,
        };
        let horizon = if pass_to.is_some() { clamp(reach / PASS_V + 1.0, 2.5, PASS_MAX / PASS_V + 1.0) } else {
            clamp(reach / AROUND_V, 2.5, 6.0)
        };
        // the line I am on, while it stays clean; else the best other clean one; else NONE: then I stay on my line
        // and brake for it (never swing back to my route, toward the car I am passing: the first try did, 2026-11-14)
        let on_line = mem.around && mem.offset != 0.0;
        let v_plan = if pass_to.is_some() { PASS_V } else { AROUND_V };
        // nose to nose, already level with it and not touching: go on past (the 0.5 m margin of a fresh line cannot hold
        // there, and stopping beside it only started the back-off again)
        let level = face && fabs(dot(sub(b.pos, me.pos), me.fwd)) < me.half_len + b.half_len + 1.0
            && min_gap(me.pos, me.fwd, me, b.pos, b.fwd, &b) > 0.1;
        let keep = on_line && (level || crate::racer::line_clean(me, mem, nb, rays, v_plan, mem.offset, horizon));
        // never START going round something that stands BEYOND a bend (2026-11-29: a car parked just round a corner was
        // "gone round" on a line shifted 3 m through the 90 deg turn - it looped and came back into it; faster going round
        // made that a crash): my route must stay within 35 deg of my heading up to it (a queue pass: up to its head; a
        // short squeeze past a car facing me: 60). Something at the START of my turn (the player standing at the mouth,
        // 11-14) is still gone round
        let upto = if pass_to.is_some() { reach } else { gap_b + b.half_len };
        let bend_ok = on_line || mem.old & OLD_D != 0 || bend_min(me.fwd, pm, upto) > if face { 0.5 } else { 0.82 };
        let pick = if keep {
            Some(mem.offset)
        } else if !bend_ok {
            None
        } else if pass_to.is_some() {
            if reach <= PASS_MAX { crate::racer::first_clean(me, mem, nb, rays, PASS_V, &PASS_LANE, horizon) } else { None }
        } else if face {
            // ONE moves, the other holds (both moving danced: back off, pull forward on the route, meet again). Both
            // pick the same mover from the two addresses; if it has no room for FACE_SWAP s the other one goes.
            // The mover: closer than FACE_BACK it backs off first (a car cannot move sideways without rolling forward -
            // from 3 m it drove straight into the other's nose on a line the planner's quick sideways ease called
            // clean), then keeps right
            let swap = ((mem.stuck_t / FACE_SWAP) as u32) & 1 == 1;
            let i_move = (mix(me.id) < mix(b.id)) != swap;
            if !i_move || b.speed() > 0.5 && !on_line {
                // the holder - or the mover while the other one still moves: wait for it to stand
                face_hold = true;
                None
            } else if gap_b < FACE_BACK && !on_line && mem.face_backs == 0 {
                None
            } else {
                // 2 m first: 1 m "clean" by the planner's quick ease drew level 0.2 m off the other car
                crate::racer::first_clean(me, mem, nb, rays, AROUND_V, &[2.0, 3.0, 1.0], horizon)
            }
        } else {
            crate::racer::around_line(me, mem, nb, rays, AROUND_V, side, horizon)
        };
        if pick.is_none() && on_line {
            mem.offset_t = AROUND_HOLD; // hold the line; the gap below stops me
        }
        // A: no room to my right yet - back off (decide: a short reverse away from it), then keep right; the one holding
        // stands still (no back-off, no creeping)
        mem.face = face && pick.is_none() && !face_hold;
        // a dead-queue pass with no clean line from here, too close to swing out: back off first, nose to the left
        // (queue cars stand ~2.5 m apart: from there no car can pull out into the other lane without touching)
        let pass_backoff = dead_head.is_some() && pick.is_none() && gap_b < FACE_BACK && mem.face_backs == 0;
        mem.backoff = mem.face || pass_backoff;
        mem.backoff_swing = if mem.face { 1.0 } else if pass_backoff { -1.0 } else { 0.0 };
        if mem.backoff {
            mem.knot_for = b.id;
        }
        if face && pick.is_none() {
            // hold where I am (both the holder and a mover with no line yet): creeping forward only closes the gap the
            // back-off opened (the mover rolled straight back to 2.5 m)
            gap = 0.0;
            gap_v = 0.0;
        }
        if let Some(o) = pick {
            mem.offset = o;
            mem.offset_t = AROUND_HOLD;
            mem.around = true;
            mem.around_for = b.id;
            mem.dodging = false;
            mem.dodge_side = 0.0;
            mem.dodge_holding = false;
            if let Some(h) = dead_head {
                mem.pass_head = h.id;
                mem.pass_end = h.pos;
            }
            // D. the pace by the room beside what I pass: the player's ~25 km/h, ~12 within a metre of it
            // (the line was judged clean at the walking pace; faster only shortens my time on it - unless a car is moving
            // near that line ahead of me: then the walking pace it was judged at. A second full line check at the fast
            // pace cost the heaviest call 30 % more: over the DLL check's 200,000-instruction budget)
            let mover_on_line = nb.iter().any(|x| {
                x.id != me.id && x.speed() > 1.0 && {
                    let (sx, lx) = road_coords(&rl, x.pos);
                    let ds = sx - road_coords(&rl, me.pos).0;
                    ds > -me.half_len && ds < 30.0 && fabs(lx - o) < me.half_wid + x.half_wid + 1.0
                }
            });
            mem.around_v = if mem.old & OLD_D != 0 {
                AROUND_V
            } else if around_room(&rl, me, &b, o) >= AROUND_ROOM && !mover_on_line {
                AROUND_V_FAST
            } else if around_room(&rl, me, &b, o) >= AROUND_ROOM {
                AROUND_V
            } else {
                AROUND_V_TIGHT
            };
            // the car I go round no longer stops me (the shifted line was checked against it)
            gap = f32::MAX;
            gap_v = 0.0;
            wait_for = 0;
            why = WHY_NONE;
            by_player = false;
        }
    } else if mem.around && mem.offset != 0.0 {
        // past it: back to my route once that is clean; until then stay on the shifted line. A queue pass ends only past
        // its head, and on the other lane an oncoming car stops me (my route's own checks cannot see that lane)
        let rl = crate::racer::route_line(me);
        let s_me = road_coords(&rl, me.pos).0;
        // past it: a dead-queue pass beyond its head; else beyond the car I went round (2026-11-29: that car no longer
        // stops me while I go round it - its absence is not "past", and the short route look said "clean" 12 m before it)
        // (or it has driven off - your car leaving: it is no obstacle any more, the queue behind followed me out)
        let past_for = mem.old & OLD_A != 0 || mem.around_for == 0 || nb.iter().find(|o| o.id == mem.around_for)
            .map_or(true, |o| o.speed() > 1.0 || road_coords(&rl, o.pos).0 + o.half_len + me.half_len < s_me);
        let past = if mem.pass_head != 0 { s_me > road_coords(&rl, mem.pass_end).0 + 2.0 * me.half_len + 1.0 } else { past_for };
        if past && crate::racer::route_clean(me, mem, nb, rays, AROUND_V) {
            mem.offset = 0.0;
            mem.offset_t = 0.0;
            mem.around = false;
            mem.pass_head = 0;
            mem.around_for = 0;
        } else {
            mem.offset_t = AROUND_HOLD;
            // passing a dead queue on the other lane: an oncoming car on that line stops me (my route's own checks do not
            // see that lane)
            if mem.pass_head != 0 && !crate::racer::line_clean(me, mem, nb, rays, PASS_V, mem.offset, 2.5) && gap > 2.0 {
                gap = 2.0;
                gap_v = 0.0;
                why = WHY_BODY;
            }
        }
    } else if mem.offset == 0.0 {
        mem.around = false;
        mem.pass_head = 0;
    }
    if !face {
        mem.face = false;
    }
    // a go-round that has not moved me for AROUND_GIVEUP s: drop it (its line held the car on it for good - the escapes,
    // the back-outs and the turn-around all wait while I go round; 2026-11-29 hard-knot scene)
    if mem.around && mem.old & OLD_E == 0 && fabs(v) < 0.3 && mem.wait_t > AROUND_GIVEUP {
        mem.around = false;
        mem.offset = 0.0;
        mem.offset_t = 0.0;
        mem.pass_head = 0;
        mem.around_for = 0;
    }
    let _ = stock;
    mem.why = why;
    mem.gap = gap;
    mem.gap_v = gap_v;
    mem.waiting_for = wait_for;
    mem.holding = gap < 3.0 && fabs(v) < 1.0;
    mem.blocked_by_player = if by_player { if mem.blocked_by_player > 0.0 { mem.blocked_by_player } else { 0.001 } } else { 0.0 };
}

/// where fast car `b` passes me: its track run on at its speed and turning rate (0.05 s steps, DODGE_HORIZON s) against
/// me going on at mine; at the closest point: (time, its sideways place from me in MY frame (+ = it passes on my right),
/// distance). None: it is not coming nearer
/// a point in my ROAD's terms (my route's lane line, racer.rs route_line): (along, across: + = right). Past the
/// line's ends the road goes on straight
fn road_coords(rl: &Path, q: V2) -> (f32, f32) {
    let mut total = 0.0;
    for i in 0..rl.n.saturating_sub(1) {
        total += len(sub(rl.pts[i + 1], rl.pts[i]));
    }
    let s = rl.s_of(q);
    // s_of clamps to the line's ends, so a point past an end projects exactly ONTO it: past the ends, add how far
    // along the straight extension it is (the first version compared at == s, which is true exactly then: a car 187 m
    // away read as 47 m, 2026-11-16)
    let past = s >= total - 1e-3 || s <= 1e-3;
    let at = if s >= total - 1e-3 { total } else if s <= 1e-3 { 0.0 } else { s };
    let (p, h) = rl.at(at);
    let d = sub(q, p);
    if past {
        (at + dot(d, h), cross(h, d))
    } else {
        (s, cross(h, d))
    }
}

/// what holds a queue up (2026-11-29), followed from `first` (the car I wait for) through whom each waits for:
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Chain {
    /// someone in it moves, or got somewhere a moment ago (a slow queue, not a jam)
    Moving,
    /// its head gives way by the rules, not for long yet (a working junction: never passed, never turned from)
    Working,
    /// nobody in it got anywhere for DEAD_WAIT s and its head never moves: parked / wrecked / wedged / a wall, a waiting
    /// loop, a give-way that lasted RULE_DEAD s, or a standing racer / police car / the player
    Dead,
}

/// (what holds it up, the head (0 = a loop or unknown), the member farthest along my route that I can see - the end of a
/// pass). Up to 16 links; anything I cannot judge counts as Moving (no pass, no turn-around on a guess)
pub(crate) fn chain(me: &Car, first: u32, nb: &[Car], waits: &dyn Fn(u32) -> Wait) -> (Chain, u32, Option<Car>) {
    let mut x = first;
    let mut far: Option<Car> = None;
    let rl = crate::racer::route_line(me);
    let s_me = road_coords(&rl, me.pos).0;
    for _ in 0..16 {
        if x == 0 {
            return (Chain::Moving, 0, far);
        }
        if x == me.id {
            return (Chain::Dead, 0, far); // a loop: nobody in it will ever go first
        }
        let seen = nb.iter().find(|b| b.id == x).copied();
        if let Some(b) = seen {
            let s = road_coords(&rl, b.pos).0;
            if s > s_me && far.map_or(true, |f| s > road_coords(&rl, f.pos).0) {
                far = Some(b);
            }
        }
        // a racer / police car / the player: never read as traffic (a racer keeps a slot, but not traffic's timers)
        let w = if seen.map_or(false, |b| b.role != ROLE_TRAFFIC) { Wait::default() } else { waits(x) };
        let moving = seen.map_or(w.known && w.moving, |b| b.speed() > 0.5);
        if moving {
            return (Chain::Moving, x, far);
        }
        if !w.known {
            // not a traffic car I can read (the player, a racer, a police car, a wreck no longer driving): standing where
            // I see it = it will not move for me
            return (if seen.is_some() { Chain::Dead } else { Chain::Moving }, x, far);
        }
        if w.stuck < DEAD_WAIT {
            return (Chain::Moving, x, far);
        }
        if w.for_id == 0 {
            let working = w.why == WHY_RULE && w.stuck < RULE_DEAD;
            return (if working { Chain::Working } else { Chain::Dead }, x, far);
        }
        x = w.for_id;
    }
    (Chain::Dead, 0, far)
}

/// the straightest my route stays up to `upto` m ahead, against MY HEADING (mid-turn the route's first leg already points
/// out of the bend): the smallest cos (1 = straight on; 0.82 = 35 deg; 0.5 = 60 deg)
fn bend_min(h: V2, pm: &Path, upto: f32) -> f32 {
    let t0 = h;
    let mut m = 1.0f32;
    let mut s = 2.0;
    while s <= upto {
        let (_, t) = pm.at(s);
        let d = dot(t0, t);
        if d < m {
            m = d;
        }
        s += 2.0;
    }
    m
}

/// H. how far along my path (m, my centre) my body first comes within reach of fast car b's straight line ahead of it
/// (its velocity): where it crosses my path. None: it does not, within 60 m
fn line_cross_s(me: &Car, pm: &Path, b: &Car) -> Option<f32> {
    let reach = me.half_wid + b.half_wid + MARGIN;
    let d = norm(b.vel);
    let mut s = 0.0;
    while s <= 60.0 {
        let (q, h) = pm.at(s);
        for c in circles(q, h, me.half_len, me.half_wid) {
            let rel = sub(c, b.pos);
            if dot(rel, d) > -b.half_len && fabs(cross(d, rel)) < reach {
                return Some(s);
            }
        }
        s += 0.5;
    }
    None
}

/// D. the room (m, past both half widths) between my route shifted `o` m and car `b`'s body, across the road
fn around_room(rl: &Path, me: &Car, b: &Car, o: f32) -> f32 {
    let mut room = f32::MAX;
    for c in circles(b.pos, b.fwd, b.half_len, b.half_wid) {
        let (_, l) = road_coords(rl, c);
        let r = fabs(l - o) - me.half_wid - b.half_wid;
        if r < room {
            room = r;
        }
    }
    room
}

/// H. how a fast car moves against MY ROAD (2026-11-29, the player: "read my car to where I am heading"): (sweeping:
/// it crosses the road faster than CROSS_W toward my place or through it - a side-step cannot beat that; next lane: it
/// is NEXT_LANE m or more off my lane line and drifts toward it slower than NEXT_W - it goes past). Across = against the
/// road's direction where IT is, so a car following a bend is not "crossing"
fn road_read(me: &Car, b: &Car) -> (bool, bool, f32) {
    if me.path_n < 2 {
        return (false, false, cross(me.fwd, sub(b.pos, me.pos)));
    }
    let rl = crate::racer::route_line(me);
    let (sb, lb) = road_coords(&rl, b.pos);
    let (_, lm) = road_coords(&rl, me.pos);
    let (_, hb) = rl.at(if sb > 0.0 { sb } else { 0.0 });
    let w = cross(hb, b.vel); // its speed across the road (+ = toward the road's right)
    let d = lb - lm; // where it is from me across the road (+ = right of me)
    let toward = if d > 0.0 { -w } else { w }; // + = closing in on my line
    let reach = me.half_wid + b.half_wid;
    let sweeping = fabs(w) >= CROSS_W && (toward > 0.0 || fabs(d) < reach);
    let next_lane = fabs(d) >= NEXT_LANE && toward < NEXT_W;
    (sweeping, next_lane, d)
}

/// WHERE a fast car passes me, the way a driver judges it (player 2026-11-16): it FOLLOWS THE ROAD, drifting across
/// it as fast as it drifts now (its velocity against the road's direction where it is) - no turning rate run on: a
/// wheel moved in a bend or a correction, run on for seconds, curled its path across lanes it never entered, and at
/// 150 km/h even a 1.7 degree guess is 3 m in 2 s. A bend is followed because "across" is measured against the road.
/// (when we meet along the road (s), how far right of me it is then (m), that distance); None: not closing / no road
pub(crate) fn pass_road(me: &Car, b: &Car) -> Option<(f32, f32, f32)> {
    if me.path_n < 2 || b.speed() < 1.0 {
        return None;
    }
    let rl = crate::racer::route_line(me);
    let (sm, lm) = road_coords(&rl, me.pos);
    let (sb, lb) = road_coords(&rl, b.pos);
    let (_, hb) = rl.at(if sb > 0.0 { sb } else { 0.0 });
    let (_, hm) = rl.at(if sm > 0.0 { sm } else { 0.0 });
    let u = dot(b.vel, hb); // its speed along the road (- = toward my start: head-on)
    let w = cross(hb, b.vel); // its drift across it (+ = toward the road's right)
    let um = dot(me.vel, hm);
    let du = u - um;
    if fabs(du) < 0.5 {
        return None;
    }
    let t = -(sb - sm) / du;
    if t <= 0.0 {
        return None; // moving apart, or already past
    }
    let lat = lb + w * t - lm;
    Some((t, lat, fabs(lat)))
}

fn pass_of(me: &Car, b: &Car) -> Option<(f32, f32, f32)> {
    let v = b.speed();
    if v < 1.0 {
        return None;
    }
    let (mut p, mut h) = (b.pos, norm(b.vel));
    let (mut best_d, mut best_t, mut best_rel) = (f32::MAX, 0.0f32, [0.0f32; 2]);
    let mut t = 0.0;
    while t <= DODGE_HORIZON + 1e-4 {
        let rel = sub(p, add(me.pos, mul(me.vel, t)));
        let d = len(rel);
        if d < best_d {
            best_d = d;
            best_t = t;
            best_rel = rel;
        } else if d > best_d + 5.0 {
            break;
        }
        let fade = if t < YAW_FADE { 1.0 - t / YAW_FADE } else { 0.0 };
        h = turn(h, b.yaw * fade * PASS_STEP);
        p = add(p, mul(h, v * PASS_STEP));
        t += PASS_STEP;
    }
    if best_t <= 0.0 {
        return None;
    }
    Some((best_t, dot(best_rel, right(me.fwd)), best_d))
}

/// tests (JUNCTION_V2 bit 8): the installed build's view - its CURRENT straight line, my side of it, always "a hit"
/// when within reach (no holding) - in pass_of's terms, to measure the new rule against
#[cfg(test)]
fn old_pass(me: &Car, b: &Car) -> Option<(f32, f32, f32)> {
    let head_on = dot(norm(b.vel), me.fwd) < -0.5;
    let dir = if head_on { mul(norm(b.vel), -1.0) } else { norm(b.vel) };
    let rel = sub(me.pos, b.pos);
    let along = dot(rel, norm(b.vel));
    let closing = b.speed() - dot(me.vel, norm(b.vel));
    let lat_mine = cross(dir, rel); // + = I am right of its line
    if !(along > 0.0 && closing > 1.0 && along < closing * DODGE_HORIZON
        && fabs(lat_mine) < me.half_wid + b.half_wid + DODGE_CLEAR) {
        return None;
    }
    // old side: right unless I was clearly left of its line; as "where it passes": the opposite side, 0 = in line
    Some((0.0, if lat_mine < -0.5 { 1.0 } else { -1.0 }, 0.0))
}

/// a dodge only ever goes AWAY from where the fast car passes; dead in line (closer than this, m) either side, right first
pub const DODGE_INLINE: f32 = 0.3;
/// a fast car is dodged only when it comes along my line: |cos| of the angle between us at least this (30 degrees; was
/// 0.5 = 60 until 11-22). Wider angles cross my lane: braking for the crossing, not moving over, is what a driver does
pub const DODGE_WAY: f32 = 0.866;
/// a move aims this far past its spot (m): the 11-16 overshoot (3.7 m for 2.6), its quickness kept
pub const DODGE_AIM_PAST: f32 = 1.1;
pub const DODGE_NEAR: f32 = 0.6;

/// move over out of a fast car's way (2026-11-22, the player's 8 bookmarks replayed: replay_bookmarks):
/// - only AWAY from where it passes (`lat`: + = it passes on my right); dead in line (|lat| < DODGE_INLINE) either side,
///   right first. Never toward its side: with the away side taken (a car, a wall, a drop) I stay in my lane and the
///   caller brakes - the 11-16 second choice moved INTO the player's track (replay case 1: 1.9 m toward him, contact)
/// - the side is kept for the whole dodge (Mem.dodge_side), and where it moves to / holds is measured across my LANE
///   line (racer::route_line), not a path that starts at me (that read 0 = "no dodge" after every hold, and the next look
///   chose again: the -2.6 / 0 / +2.6 flips of the log)
/// - the fast car now heads for my side, or a traffic car fills the spot: hold where I am (the caller brakes), and move
///   on to the same side once that clears. True: moving; false: no move (hold, or no room away from it)
fn dodge(me: &Car, pm: &Path, mem: &mut Mem, nb: &[Car], lat: f32, cur_side: f32, rays: &mut dyn Rays) -> bool {
    #[cfg(test)]
    if v2(64) {
        return dodge_1116(me, pm, mem, nb, lat, rays);
    }
    let _ = pm;
    let rl = crate::racer::route_line(me);
    let (s_me, lat_me) = road_coords(&rl, me.pos);
    if mem.dodging && mem.dodge_side != 0.0 {
        let side = mem.dodge_side;
        let (p, h) = rl.at(if s_me > 0.0 { s_me } else { 0.0 });
        let target = add(p, mul(right(h), mem.dodge_to));
        let mut hold = lat * side > DODGE_INLINE;
        for b in nb.iter() {
            if b.id != me.id && b.role == ROLE_TRAFFIC && len(sub(b.pos, target)) < me.half_len + b.half_len {
                hold = true;
            }
        }
        mem.offset_t = DODGE_TIME;
        if hold {
            if !mem.dodge_holding {
                mem.dodge_lat = lat_me; // stay where I am in the lane: never back across its track
            }
            mem.dodge_holding = true;
            mem.offset = mem.dodge_lat;
            return false;
        }
        mem.dodge_holding = false;
        mem.dodge_lat = mem.dodge_to;
        mem.offset = mem.dodge_to;
        return true;
    }
    // dead in line: away from the side it is on NOW (2026-11-29, H: "right first" stepped toward the player coming in
    // from the right, 1476 s bookmark); straight behind / ahead: right first
    let sides: &[f32] = if lat > DODGE_INLINE {
        &[-1.0]
    } else if lat < -DODGE_INLINE {
        &[1.0]
    } else if cur_side > DODGE_INLINE {
        &[-1.0, 1.0]
    } else {
        &[1.0, -1.0]
    };
    for &side in sides {
        if side_clear(me, nb, side, rays) {
            mem.dodge_side = side;
            mem.dodge_to = lat_me + side * DODGE_OFFSET;
            mem.dodge_lat = mem.dodge_to;
            mem.dodge_holding = false;
            mem.offset = mem.dodge_to;
            mem.offset_t = DODGE_TIME;
            mem.dodging = true;
            return true;
        }
    }
    false
}

/// which prediction of where a fast car passes me (2026-11-22): ON my road and along it (within ALONG_SIN of its
/// direction, ALONG_BAND across) -> pass_road (it follows the road, 11-16: no wobble read as a lane change); coming
/// at an ANGLE or off the road -> pass_of (its own velocity, the turning rate faded over YAW_FADE). The player's 62 s
/// bookmark: coming in from 60 m to the side, the road rule timed the meeting along the road and saw him pass 14-33 m
/// away until 0.7 s before the hit
pub const ALONG_SIN: f32 = 0.42; // 25 degrees
pub const ALONG_BAND: f32 = 8.0;

fn along_road(me: &Car, b: &Car) -> bool {
    if me.path_n < 2 || b.speed() < 1.0 {
        return false;
    }
    let rl = crate::racer::route_line(me);
    let (sb, lb) = road_coords(&rl, b.pos);
    let (_, lm) = road_coords(&rl, me.pos);
    let (_, hb) = rl.at(if sb > 0.0 { sb } else { 0.0 });
    fabs(cross(hb, norm(b.vel))) < ALONG_SIN && fabs(lb - lm) < ALONG_BAND
}

pub(crate) fn pass_for(me: &Car, b: &Car) -> Option<(f32, f32, f32)> {
    if along_road(me, b) {
        pass_road(me, b).or_else(|| pass_of(me, b))
    } else {
        pass_of(me, b)
    }
}

/// the 11-16 dodge (tests: JUNCTION_V2 bit 64), to measure the 11-22 one against
#[cfg(test)]
fn dodge_1116(me: &Car, pm: &Path, mem: &mut Mem, nb: &[Car], lat: f32, rays: &mut dyn Rays) -> bool {
    if mem.dodging && mem.offset != 0.0 {
        // a move under way keeps its side and NEVER crosses back over the fast car's path. Its room was judged once,
        // from the lane; judging it again from the half-moved car looked 2.6 m further out - past the bridge rail /
        // over the river bank - and swerved back at the player (2026-11-16). Only a car now in the spot stops it:
        // then hold where I am (the braking below)
        let s = pm.s_of(me.pos);
        let (p, h) = pm.at(s);
        let target = add(p, mul(right(h), mem.offset));
        let side = if mem.offset > 0.0 { 1.0 } else { -1.0 };
        // the fast car now heads for the side I am moving to (its drift shows it): stop moving over, brake where I am
        // - never on into it, never back across it
        let mut hold = lat * side > 0.3;
        for b in nb.iter() {
            if b.id != me.id && b.role == ROLE_TRAFFIC && len(sub(b.pos, target)) < me.half_len + b.half_len {
                hold = true;
            }
        }
        if hold {
            mem.offset = cross(h, sub(me.pos, p));
            mem.offset_t = DODGE_TIME;
            return false;
        }
        mem.offset_t = DODGE_TIME;
        return true;
    }
    let first = if lat > 0.3 { -1.0 } else { 1.0 };
    for side in [first, -first] {
        if side_clear(me, nb, side, rays) {
            mem.offset = side * DODGE_OFFSET;
            mem.offset_t = DODGE_TIME;
            mem.dodging = true;
            return true;
        }
    }
    false
}

/// KEEP THE JUNCTION CLEAR (player 2026-11-14 evening: "they meet each other, still causing traffics ... avoid other
/// cars more so this won't happen again"). A busy junction in the sim (a car per arm every 3-4 s) locked solid: cars
/// drove into the crossing behind a queue that reached back to it, stopped inside, nosed into each other at angles, and
/// the queues behind them left no room to back out. A car now enters the stretch of its path that crosses another
/// car's path (a crossing ZONE) only when the slow / standing queue ahead leaves room for its whole body beyond the
/// zone; otherwise it waits before the zone. Returns (the gap to stop at, the queue's last car) or None.
fn box_stop(me: &Car, pm: &Path, nb: &[Car]) -> Option<(f32, u32)> {
    // the queue ahead on my path: the nearest slow / standing car in my lane, going my way
    let mut s_lead = f32::MAX;
    let mut lead = 0u32;
    for b in nb.iter() {
        if b.id == me.id || b.speed() > BOX_SLOW {
            continue;
        }
        let s = pm.s_of(b.pos);
        if s <= 0.5 || s > BOX_LOOK {
            continue;
        }
        let (p, h) = pm.at(s);
        if len(sub(b.pos, p)) < me.half_wid + b.half_wid && dot(b.fwd, h) > 0.5 {
            let rear = s - b.half_len;
            if rear < s_lead {
                s_lead = rear;
                lead = b.id;
            }
        }
    }
    if s_lead == f32::MAX {
        return None;
    }
    let (z0, z1) = zones(me, pm, nb, lead, s_lead)?;
    let stop = z0 - me.half_len - 0.5;
    if stop < 0.0 || s_lead - z1 >= 2.0 * me.half_len + BOX_ROOM {
        return None; // already in it (go on through), or room for me beyond it
    }
    Some((stop, lead))
}

/// the crossing zone on my path up to `until` m: where it runs within reach of another traffic car's path at an angle
/// (its first and last metre), `skip` left out
fn zones(me: &Car, pm: &Path, nb: &[Car], skip: u32, until: f32) -> Option<(f32, f32)> {
    let (mut z0, mut z1) = (f32::MAX, f32::MIN);
    for b in nb.iter() {
        if b.id == me.id || b.id == skip || b.role != ROLE_TRAFFIC || b.path_n < 2 {
            continue;
        }
        let pb = Path::of(b);
        let reach = me.half_wid + b.half_wid + 0.5;
        let mut s = 0.0;
        while s < until {
            let (q, h) = pm.at(s);
            let (r, hr) = pb.at(pb.s_of(q));
            if len(sub(q, r)) < reach && dot(h, hr) < 0.7 {
                if s < z0 {
                    z0 = s;
                }
                if s > z1 {
                    z1 = s;
                }
            }
            s += 1.0;
        }
    }
    if z0 == f32::MAX { None } else { Some((z0, z1)) }
}

/// is the strip beside me (side + = right) free of cars and static things?
fn side_clear(me: &Car, nb: &[Car], side: f32, rays: &mut dyn Rays) -> bool {
    let r = mul(right(me.fwd), side);
    let mid = add(me.pos, mul(r, DODGE_OFFSET));
    for b in nb.iter() {
        if b.id != me.id && len(sub(b.pos, mid)) < me.half_len + b.half_len {
            return false;
        }
    }
    let f = mul(me.fwd, me.half_len);
    if rays.cast(add(me.pos, f), add(add(me.pos, f), mul(r, DODGE_OFFSET + me.half_wid))).is_some()
        || rays.cast(sub(me.pos, f), add(sub(me.pos, f), mul(r, DODGE_OFFSET + me.half_wid))).is_some() {
        return false;
    }
    // the GROUND where I would drive while moving over: road level, no drop, no bank (rays cannot see a drop: traffic
    // swerved into the river by bridges, and on a bridge into the rail, 2026-11-16). On a bridge deck the height map
    // below is the river bed, so traffic on a bridge never moves over: it holds its lane and slows
    if let Some(g_here) = rays.ground(me.pos[0], me.pos[1]) {
        let level = if g_here > me.y - RIDE_MAX { g_here } else { me.y - RIDE_MAX };
        for along in [0.0f32, 4.0, 8.0] {
            // out to where the move really ends: it overshoots the aim by ~1.1 m (traces 2026-11-16: 3.7 m for 2.6)
            for out in [DODGE_OFFSET - me.half_wid, DODGE_OFFSET + me.half_wid, DODGE_OFFSET + me.half_wid + 1.2] {
                let q = add(add(me.pos, mul(me.fwd, along)), mul(r, out));
                match rays.ground(q[0], q[1]) {
                    Some(g) if g >= level - DROP_OK && g <= level + RISE_OK => {}
                    _ => return false,
                }
            }
        }
    }
    true
}

fn in_loop(me: u32, first: u32, waits: &dyn Fn(u32) -> Wait) -> bool {
    let mut x = first;
    for _ in 0..8 {
        if x == 0 {
            return false;
        }
        if x == me {
            return true;
        }
        x = waits(x).for_id;
    }
    false
}

/// am I the lowest (by the mixed address) of my waiting loop? (exactly one member of a loop escapes)
fn lowest_in_loop(me: u32, waits: &dyn Fn(u32) -> Wait) -> bool {
    let mut x = waits(me).for_id;
    let k = mix(me);
    for _ in 0..8 {
        if x == 0 || x == me {
            return true;
        }
        if mix(x) < k {
            return false;
        }
        x = waits(x).for_id;
    }
    true
}

// ------------------------------------------------------------------ the escape planner

/// the candidate manoeuvres: (reverse, steering)
const CANDIDATES: [(bool, f32); 6] = [(true, -1.0), (true, 1.0), (true, 0.0), (false, -1.0), (false, 1.0), (false, 0.0)];

/// try each manoeuvre in the head; the best clean one, or (after NUDGE_AFTER) the best one that only touches cars
/// standing still
fn plan_escape(me: &Car, pm: &Path, mem: &Mem, nb: &[Car], rays: &mut dyn Rays) -> Option<Escape> {
    let goal = pm.at(pm.s_of(me.pos) + 12.0).0;
    let d0 = len(sub(goal, me.pos));
    let wheelbase = me.half_len * 1.6;
    let mut best: Option<(f32, Escape)> = None;
    let nudge_ok = mem.wait_t > NUDGE_AFTER;
    let alone = mem.old & OLD_C == 0 && !nb.iter().any(|b| b.id != me.id && len(sub(b.pos, me.pos)) < 6.0);
    for &(rev, steer) in CANDIDATES.iter() {
        let v = if rev { -ESC_SPEED } else { ESC_SPEED };
        let (mut p, mut h) = (me.pos, me.fwd);
        let mut clear = f32::MAX;
        let mut touches_moving = false;
        let mut touches_any = false;
        let mut hit_static = false;
        let mut t = 0.0;
        while t < ESC_TIME {
            // bicycle model: yaw = v / L x tan(angle), small angles
            let ang = steer * STEER_RAD;
            let yaw = v / wheelbase * (ang + ang * ang * ang / 3.0) * ESC_STEP;
            h = turn(h, yaw);
            let np = add(p, mul(h, v * ESC_STEP));
            // the leading corners sweep: rays from where they were to where they go (+ a margin)
            let lead = if rev { -1.0 } else { 1.0 };
            for side in [-1.0f32, 1.0] {
                let corner = |c: V2| add(add(c, mul(h, lead * me.half_len)), mul(right(h), side * me.half_wid * 0.9));
                let (a, b) = (corner(p), corner(np));
                let dir = norm(sub(b, a));
                if rays.cast(a, add(b, mul(dir, 0.35))).is_some() {
                    hit_static = true;
                }
            }
            p = np;
            for b in nb.iter() {
                if b.id == me.id {
                    continue;
                }
                let g = min_gap(p, h, me, b.pos, b.fwd, b);
                if g < clear {
                    clear = g;
                }
                if g < 0.15 {
                    touches_any = true;
                    if b.speed() > 0.5 {
                        touches_moving = true;
                    }
                }
            }
            if hit_static {
                break;
            }
            t += ESC_STEP;
        }
        if hit_static || touches_moving || touches_any && !nudge_ok {
            continue;
        }
        let progress = (d0 - len(sub(goal, p))) / ESC_TIME;
        let room = if clear > 2.0 { 2.0 } else { clear };
        // C (2026-11-29): the last escape went nowhere (a dip, a kerb, on top of something) - ROCK: the other way first
        // (it must outweigh the forward-progress bonus: 1.5 x ~2 m/s each way). Only a car standing ALONE (the player's
        // wedged cars were lone cars; in a pile the other way is usually another car - the sim's longest stand grew)
        let rock = if alone && mem.esc_fail > 0 && rev == mem.esc_rev { 8.0 } else { 0.0 };
        let score = room + 1.5 * progress - if rev { 0.3 } else { 0.0 } - if touches_any { 3.0 } else { 0.0 } - rock;
        let e = Escape { left: ESC_TIME, reverse: rev, steer, nudge: touches_any };
        if best.map_or(true, |(s, _)| score > s) {
            best = Some((score, e));
        }
    }
    best.map(|(_, e)| e)
}

/// tests: the escape planner alone (no cars, no walls)
#[cfg(test)]
pub(crate) fn plan_escape_for_test(me: &Car, pm: &Path, mem: &Mem) -> Option<Escape> {
    plan_escape(me, pm, mem, &[], &mut NoRays)
}

/// drive the chosen manoeuvre; abort if something starts moving into it
fn drive_escape(me: &Car, mem: &mut Mem, nb: &[Car], dt: f32) -> (Ctrl, Out) {
    mem.escape.left -= dt;
    let v = me.vfwd();
    let lim = if mem.escape.nudge { NUDGE_SPEED } else { ESC_SPEED };
    let mut c = Ctrl { throttle: 0.0, pedal: 0.0, steer: mem.escape.steer, handbrake: false };
    // C (2026-11-29): each escape that went nowhere pushes harder (a quarter of the throttle could not climb out of a dip
    // or off a kerb: a car stood 200 s alone with its road clear, escaping every 5 s)
    let f = if mem.old & OLD_C == 0 { mem.esc_fail as f32 } else { 0.0 };
    if mem.escape.reverse {
        // the pedal reverses at a standstill and keeps reversing; ease off above the creep speed
        c.pedal = if -v < lim { clamp(45.0 + 18.0 * f, 0.0, 100.0) } else { 0.0 };
    } else {
        c.throttle = if v < lim { clamp(500.0 + 450.0 * f, 0.0, 2000.0) } else { 0.0 };
    }
    // a car closing in on me: stop the manoeuvre (2026-11-29: backing up, already a slow car coming up behind me within
    // 3 m - the old 2 m/s / 1.5 m test let a creeping car and my reverse meet at 2+ m/s)
    for b in nb.iter() {
        if b.id == me.id {
            continue;
        }
        let closing = dot(b.vel, sub(me.pos, b.pos)) > 0.0;
        let g = min_gap(me.pos, me.fwd, me, b.pos, b.fwd, b);
        let behind = dot(sub(b.pos, me.pos), me.fwd) < 0.0;
        // (and going forward: a car moving at all just in front of where I creep - an escape bumped a slow car
        // crossing ahead at 1.6 m/s in the sim's knot)
        let in_my_way = if mem.escape.reverse { behind } else { !behind };
        if b.speed() > 2.0 && closing && g < 1.5
            || mem.old & OLD_B == 0 && mem.escape.reverse && behind && b.speed() > 0.3 && closing && g < 3.0
            || mem.old & OLD_B == 0 && in_my_way && b.speed() > 0.3 && g < 2.0 {
            mem.escape.left = 0.0;
        }
    }
    if mem.escape.left <= 0.0 {
        // C: did it get me anywhere? (no, and I stand alone: the next one rocks the other way, harder; in a pile the
        // harder push only meets the other cars harder)
        let alone = !nb.iter().any(|b| b.id != me.id && len(sub(b.pos, me.pos)) < 6.0);
        if len(sub(me.pos, mem.esc_from)) < 0.4 && alone {
            mem.esc_fail = if mem.esc_fail < 4 { mem.esc_fail + 1 } else { 4 };
        } else {
            mem.esc_fail = 0;
        }
        mem.knot_for = 0;
        mem.escape = Escape::default();
        // let the others through first (backed off to make room for my own pass: only a moment - I move on)
        mem.humble = if mem.backoff { 0.8 } else { 3.0 };
        if mem.backoff {
            mem.face_backs = mem.face_backs.saturating_add(1);
            mem.backoff = false;
        }
        mem.wait_t = 0.0;
        mem.wedged_t = 0.0;
        c = Ctrl { throttle: 0.0, pedal: 0.0, steer: 0.0, handbrake: true };
    }
    (c, Out::Handled)
}

// ------------------------------------------------------------------ 2026-11-29: backing out (A, B), turning around (F)

/// how far my body (at p, h) is from car b's path over its next 15 m (m past both half widths; at most 1.5)
fn path_clear(p: V2, h: V2, me: &Car, b: &Car, pb: &Path) -> f32 {
    let mut best = 1.5f32;
    let s0 = pb.s_of(b.pos);
    for c in circles(p, h, me.half_len, me.half_wid) {
        let mut s = 0.0;
        while s <= 15.0 {
            let (q, _) = pb.at(s0 + s);
            let d = len(sub(c, q)) - me.half_wid - b.half_wid;
            if d < best {
                best = d;
            }
            s += 1.0;
        }
    }
    best
}

/// the pile pace: another car's body (not behind me) within PILE_GAP m of my path over the next 8 m
fn close_to_path(me: &Car, pm: &Path, nb: &[Car]) -> bool {
    for b in nb.iter() {
        if b.id == me.id || dot(sub(b.pos, me.pos), me.fwd) < -me.half_len || len(sub(b.pos, me.pos)) > 14.0 {
            continue;
        }
        let cb = circles(b.pos, b.fwd, b.half_len, b.half_wid);
        let mut s = 0.0;
        while s <= 8.0 {
            let (q, h) = pm.at(s);
            for c in circles(q, h, me.half_len, me.half_wid) {
                for d in cb.iter() {
                    if len(sub(c, *d)) - me.half_wid - b.half_wid < PILE_GAP {
                        return true;
                    }
                }
            }
            s += 2.0;
        }
    }
    false
}

/// A. the traffic car facing me close ahead in my way (nose to nose): heading against mine (FACE_COS), ahead of me
/// within FACE_NEAR m, ON MY ROUTE (my path runs into its body where it stands - measured along my heading, a car
/// waiting at the cross street's stop line looked "in my way" to a right-turner mid-turn), slower than 3 m/s
/// (standing, creeping, or backing off). Nearest
fn face_partner(me: &Car, pm: &Path, nb: &[Car]) -> Option<Car> {
    let mut best: Option<(f32, Car)> = None;
    for b in nb.iter() {
        if b.id == me.id || b.role != ROLE_TRAFFIC || b.speed() > 3.0 || dot(b.fwd, me.fwd) >= FACE_COS {
            continue;
        }
        let rel = sub(b.pos, me.pos);
        let along = dot(rel, me.fwd);
        if along <= 0.0 || along > FACE_NEAR {
            continue;
        }
        match meet(me, pm, FACE_NEAR / HORIZON, b, &Path::of(b), 0.0) {
            Some(m) if m.s_me < FACE_NEAR + me.half_len => {}
            _ => continue,
        }
        if best.map_or(true, |(d, _)| along < d) {
            best = Some((along, *b));
        }
    }
    best.map(|(_, b)| b)
}

/// B. a KNOT: a standing traffic car that waits for me, ACROSS my body (not along my line: that is a queue or nose to
/// nose), whose path my body blocks - while my own way is blocked too (else I simply go on and clear it)
fn knot_victim(me: &Car, mem: &Mem, nb: &[Car]) -> Option<Car> {
    if mem.gap > 3.0 {
        return None;
    }
    for b in nb.iter() {
        if b.id == me.id || b.role != ROLE_TRAFFIC || b.speed() > 0.5 || b.waiting_for != me.id {
            continue;
        }
        if fabs(dot(b.fwd, me.fwd)) >= KNOT_COS {
            continue;
        }
        if path_clear(me.pos, me.fwd, me, b, &Path::of(b)) < 0.3 {
            return Some(*b);
        }
    }
    None
}

/// A / B. a short REVERSE out of car b's way: `clear_path` (B) = my body off b's path; else (A, nose to nose) = more room
/// from b, the nose swinging to my RIGHT (reversing with the wheel left) so the next try keeps right. The trailing
/// corners are swept against walls (rays), the body against every car (never closer to one than it already is below
/// 0.25 m). None: no reverse helps (a queue right behind me, a wall)
fn plan_backout(me: &Car, nb: &[Car], rays: &mut dyn Rays, b: &Car, clear_path: bool, swing_to: f32) -> Option<Escape> {
    let wheelbase = me.half_len * 1.6;
    let pb = Path::of(b);
    let score_at = |p: V2, h: V2| if clear_path { path_clear(p, h, me, b, &pb) } else { min_gap(p, h, me, b.pos, b.fwd, b) };
    let s0 = score_at(me.pos, me.fwd);
    let mut best: Option<(f32, Escape)> = None;
    // making room (nose to nose / a queue pass): a STRAIGHT back-off, the nose swinging a little to the side I will pass
    // on at most (reversing with the wheel left swings the nose right) - full lock for 2.5 s turned a car 90 deg across
    // the road; a knot: any steering that takes my body off its path
    let steers: &[f32] = if clear_path {
        &[-1.0, -0.5, 0.0, 0.5, 1.0]
    } else if swing_to > 0.0 {
        &[0.0, -0.35]
    } else if swing_to < 0.0 {
        &[0.0, 0.35]
    } else {
        &[0.0]
    };
    let t_max = if clear_path { BACK_TIME } else { 2.0 };
    for &steer in steers.iter() {
        let v = -BACK_SPEED;
        let (mut p, mut h) = (me.pos, me.fwd);
        let mut t = 0.0;
        while t < t_max {
            let ang = steer * STEER_RAD;
            let yaw = v / wheelbase * (ang + ang * ang * ang / 3.0) * ESC_STEP;
            let nh = turn(h, yaw);
            let np = add(p, mul(nh, v * ESC_STEP));
            let mut bad = false;
            for side in [-1.0f32, 1.0] {
                let corner = |c: V2, hh: V2| add(add(c, mul(hh, -me.half_len)), mul(right(hh), side * me.half_wid * 0.9));
                let (a, e) = (corner(p, h), corner(np, nh));
                if rays.cast(a, add(e, mul(norm(sub(e, a)), 0.35))).is_some() {
                    bad = true;
                }
            }
            for o in nb.iter() {
                if o.id == me.id {
                    continue;
                }
                let g = min_gap(np, nh, me, o.pos, o.fwd, o);
                if g < 0.25 && g < min_gap(p, h, me, o.pos, o.fwd, o) {
                    bad = true;
                }
            }
            if bad {
                break;
            }
            p = np;
            h = nh;
            t += ESC_STEP;
        }
        if t < 0.6 {
            continue; // not even a metre
        }
        let s = score_at(p, h);
        let gain = s - s0;
        if gain < 0.5 && !(clear_path && s >= 0.3) {
            continue;
        }
        let swing = cross(me.fwd, h); // + = my nose turned right
        let score = gain + if clear_path { 0.0 } else { 0.5 * clamp(swing * swing_to, 0.0, 0.3) };
        let e = Escape { left: t, reverse: true, steer, nudge: false };
        if best.map_or(true, |(sc, _)| score > sc) {
            best = Some((score, e));
        }
    }
    best.map(|(_, e)| e)
}

/// F. blocked for good: what I wait for will not move (a dead queue, a loop, a wall / pole, or nothing and I still do not
/// move = wedged). A working junction (its head giving way, not for long) is NOT blocked for good
fn blocked_for_good(me: &Car, mem: &Mem, nb: &[Car], waits: &dyn Fn(u32) -> Wait) -> bool {
    if mem.waiting_for == 0 {
        return true;
    }
    chain(me, mem.waiting_for, nb, waits).0 == Chain::Dead
}

/// nothing near me moves: no car within `r` m faster than `v` m/s. The moves meant for a jam that is STUCK FOR GOOD
/// (turning round, backing out) wait for this: in a busy junction (traffic still flowing round the knot) they were hit
/// by the cars still moving - turning round alone took the sim's busy junction from 5 crashes to 68 (2026-11-29)
fn frozen_around(me: &Car, nb: &[Car], r: f32, v: f32) -> bool {
    !nb.iter().any(|b| b.id != me.id && b.speed() > v && len(sub(b.pos, me.pos)) < r)
}

/// backing up: nothing near me moving even slowly (a car creeping at 0.6 m/s behind met my reverse at 2.3 m/s), and
/// nothing coming up from behind within 30 m (a new arrival hit a car backing off)
fn safe_to_reverse(me: &Car, nb: &[Car]) -> bool {
    if !frozen_around(me, nb, 20.0, 0.3) {
        return false;
    }
    !nb.iter().any(|b| {
        let rel = sub(b.pos, me.pos);
        b.id != me.id && b.speed() > 0.3 && dot(rel, me.fwd) < 0.0 && len(rel) < 30.0 && dot(b.vel, sub(me.pos, b.pos)) > 0.0
    })
}

/// F. no moving car coming my way near me (a turn blocks the road for a few seconds), and nothing near me moving at all
/// (frozen_around: a jam stuck for good, not a busy junction; the car beside me turning round too: one at a time)
fn no_traffic_coming(me: &Car, nb: &[Car]) -> bool {
    if !frozen_around(me, nb, 25.0, 1.0) {
        return false;
    }
    for b in nb.iter() {
        if b.id == me.id {
            continue;
        }
        let rel = sub(me.pos, b.pos);
        let d = len(rel);
        if d < 9.0 && b.speed() > 0.4 {
            return false;
        }
        if b.speed() < 2.0 {
            continue;
        }
        if d < 30.0 && dot(b.vel, rel) > 0.0 && fabs(cross(norm(b.vel), rel)) < 8.0 {
            return false;
        }
    }
    true
}

/// F. can my body go from (p, h) to (np, nh)? Cars: not closer than TURN_ROOM (unless I am already that close and get
/// no closer); walls: the leading corners' rays; the ground: no drop (a river bank, off a bridge deck)
fn turn_free(me: &Car, p: V2, h: V2, np: V2, nh: V2, rev: bool, nb: &[Car], rays: &mut dyn Rays, level: Option<f32>) -> bool {
    for o in nb.iter() {
        if o.id == me.id {
            continue;
        }
        let g = min_gap(np, nh, me, o.pos, o.fwd, o);
        if g < TURN_ROOM && g < min_gap(p, h, me, o.pos, o.fwd, o) - 1e-3 {
            return false;
        }
    }
    let lead = if rev { -1.0 } else { 1.0 };
    for side in [-1.0f32, 1.0] {
        let corner = |c: V2, hh: V2| add(add(c, mul(hh, lead * me.half_len)), mul(right(hh), side * me.half_wid * 0.95));
        let (a, e) = (corner(p, h), corner(np, nh));
        if rays.cast(a, add(e, mul(norm(sub(e, a)), TURN_ROOM + 0.1))).is_some() {
            return false;
        }
        if let Some(lv) = level {
            match rays.ground(e[0], e[1]) {
                Some(g) if g >= lv - DROP_OK && g <= lv + RISE_OK => {}
                Some(_) => return false,
                None => {}
            }
        }
    }
    true
}

/// F. plan a turn-around: legs turning me LEFT - forward with the wheel full left, reverse with it full right - each
/// driven until something is near, TURN_LEG_MAX s, or I face back (TURN_DONE_COS); a U-turn is one leg, a 3-point
/// turn three. Both starts (forward first / reverse first) are tried; the fewest legs wins. None: no room
fn plan_turn(me: &Car, nb: &[Car], rays: &mut dyn Rays, from: V2) -> Option<Turn> {
    let wheelbase = me.half_len * 1.6;
    let level = rays.ground(me.pos[0], me.pos[1]).map(|g| if g > me.y - RIDE_MAX { g } else { me.y - RIDE_MAX });
    let mut best: Option<Turn> = None;
    for first_rev in [false, true] {
        let (mut p, mut h) = (me.pos, me.fwd);
        let mut plan = Turn::NONE;
        let mut rev = first_rev;
        let mut done = false;
        for leg in 0..TURN_LEGS {
            let steer = if rev { 1.0 } else { -1.0 };
            let v = if rev { -TURN_V } else { TURN_V };
            let h_start = h;
            let mut t = 0.0;
            while t < TURN_LEG_MAX {
                let ang = steer * STEER_RAD;
                let yaw = v / wheelbase * (ang + ang * ang * ang / 3.0) * ESC_STEP;
                let nh = turn(h, yaw);
                let np = add(p, mul(nh, v * ESC_STEP));
                if !turn_free(me, p, h, np, nh, rev, nb, rays, level) {
                    break;
                }
                p = np;
                h = nh;
                t += ESC_STEP;
                if dot(h, from) < TURN_DONE_COS {
                    done = true;
                    break;
                }
            }
            if t < 3.0 * ESC_STEP {
                break; // no room for this leg: this start fails
            }
            plan.legs[leg] = (rev, steer, dot(h_start, h), t * 1.6 + 1.0);
            plan.n = leg as u8 + 1;
            if done {
                break;
            }
            rev = !rev;
        }
        if done && best.map_or(true, |b| plan.n < b.n) {
            best = Some(plan);
        }
    }
    best
}

/// F. turned round: the glue lets the game build a new route from here along my heading (Mem.reroute)
fn turn_done(me: &Car, mem: &mut Mem) -> (Ctrl, Out) {
    mem.turn = Turn::NONE;
    mem.turn_resume = false;
    mem.reroute = true;
    mem.stuck_t = 0.0;
    mem.anchor = me.pos;
    mem.wait_t = 0.0;
    mem.humble = 2.0;
    mem.turn_tries = 0;
    mem.waiting_for = 0;
    mem.holding = false;
    mem.gap = f32::MAX;
    mem.eval_t = EVAL_EVERY;
    (Ctrl { handbrake: true, ..Default::default() }, Out::Handled)
}

/// F. drive the planned turn: each leg until I have turned as planned (or its time is up, or something is right in
/// front of my motion), stopping between legs; a car coming near: wait mid-turn (wheels set), give up after 10 s.
/// Facing back: done - the glue lets the game build a new route from here (Mem.reroute)
fn drive_turn(me: &Car, mem: &mut Mem, nb: &[Car], dt: f32) -> (Ctrl, Out) {
    let v = me.vfwd();
    if dot(me.fwd, mem.turn.from) < TURN_DONE_COS {
        return turn_done(me, mem);
    }
    let i = mem.turn.i as usize;
    let (rev, steer, cos_end, tmax) = mem.turn.legs[i];
    let closing = nb.iter().any(|b| b.id != me.id && b.speed() > 1.5 && dot(b.vel, sub(me.pos, b.pos)) > 0.0
        && min_gap(me.pos, me.fwd, me, b.pos, b.fwd, b) < 6.0);
    if closing {
        mem.turn.hold += dt;
        if mem.turn.hold > 10.0 {
            mem.turn = Turn::NONE;
            mem.turn_cool = 6.0;
        }
        return (Ctrl { steer, handbrake: true, ..Default::default() }, Out::Handled);
    }
    mem.turn.hold = 0.0;
    mem.turn.t += dt;
    let lead = if rev { -1.0 } else { 1.0 };
    let probe = add(me.pos, mul(me.fwd, lead * 0.4));
    let bump = nb.iter().any(|b| b.id != me.id && min_gap(probe, me.fwd, me, b.pos, b.fwd, b) < 0.1);
    let turned = dot(mem.turn.h0, me.fwd) <= cos_end + 0.01;
    if turned || mem.turn.t > tmax || bump && mem.turn.t > 0.3 {
        mem.turn.i += 1;
        mem.turn.t = 0.0;
        mem.turn.h0 = me.fwd;
        if mem.turn.i >= mem.turn.n {
            // the legs are used up: most of the way round (127 deg+) counts - the new route along my heading takes it
            // from here (a car 9 deg short drove off on its OLD route, aiming behind it); else plan the rest soon
            if dot(me.fwd, mem.turn.from) < TURN_NEAR_COS {
                return turn_done(me, mem);
            }
            mem.turn = Turn::NONE;
            mem.turn_cool = 1.0;
            mem.turn_resume = true;
        }
        return (Ctrl { steer, handbrake: true, ..Default::default() }, Out::Handled);
    }
    let mut c = Ctrl { throttle: 0.0, pedal: 0.0, steer, handbrake: false };
    if rev {
        // the pedal brakes a forward roll, then reverses at a standstill
        c.pedal = if v > 0.3 { 60.0 } else if -v < TURN_V { 45.0 } else { 0.0 };
    } else {
        c.throttle = if v < TURN_V { 600.0 } else { 0.0 };
    }
    (c, Out::Handled)
}
