//! police.rs tests (2026-11-22): racers that kill pedestrians / ram cops get chased by every cop in sight, escape by
//! getting away, or are caught = out of the race; the player's own chases untouched.
use crate::echo::V3;
use crate::police::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
struct Car {
    role: u32,
    state: u32,
    prev: u32,
    pos: V3,
    kmh: f32,
    alive: bool,
    parked: bool,
}

#[derive(Default)]
struct World {
    cars: HashMap<u32, Car>,
    sets: u32,
}

impl World {
    fn add(&mut self, id: u32, role: u32, state: u32, x: f32) {
        self.cars.insert(id, Car { role, state, prev: state, pos: [x, 0.0, 0.0], kmh: 80.0, alive: true, parked: false });
    }
}

impl Cars for World {
    fn alive(&self, car: u32) -> bool {
        self.cars.get(&car).is_some_and(|c| c.alive)
    }
    fn role(&self, car: u32) -> u32 {
        self.cars.get(&car).map_or(99, |c| c.role)
    }
    fn state(&self, car: u32) -> u32 {
        self.cars.get(&car).map_or(0, |c| c.state)
    }
    fn pos(&self, car: u32) -> V3 {
        self.cars.get(&car).map_or([1e9; 3], |c| c.pos)
    }
    fn kmh(&self, car: u32) -> f32 {
        self.cars.get(&car).map_or(0.0, |c| c.kmh)
    }
    fn prev(&self, car: u32) -> u32 {
        self.cars.get(&car).map_or(0, |c| c.prev)
    }
    fn set_prev(&mut self, car: u32, s: u32) {
        if let Some(c) = self.cars.get_mut(&car) {
            c.prev = s;
        }
    }
    fn set_state(&mut self, car: u32, s: u32) {
        // the game's setter: the old state to +0x1e78
        if let Some(c) = self.cars.get_mut(&car) {
            c.prev = c.state;
            c.state = s;
        }
        self.sets += 1;
    }
    fn park(&mut self, car: u32) {
        if let Some(c) = self.cars.get_mut(&car) {
            c.parked = true;
            c.kmh = 0.0;
        }
    }
}

const CFG: Cfg = Cfg { racers: true, traffic: false, never_you: false, sight: 100.0, evade: 80.0 };
const RACER: u32 = 0x1000;
const COP_NEAR: u32 = 0x2000;
const COP_NEAR2: u32 = 0x2100;
const COP_FAR: u32 = 0x3000;
const TRAFFIC: u32 = 0x4000;

fn world() -> World {
    let mut w = World::default();
    w.add(RACER, ROLE_RACER, 3, 0.0);
    w.add(COP_NEAR, ROLE_POLICE, ST_PATROL, 50.0);
    w.add(COP_NEAR2, ROLE_POLICE, ST_PATROL, -70.0);
    w.add(COP_FAR, ROLE_POLICE, ST_PATROL, 150.0);
    w.add(TRAFFIC, ROLE_TRAFFIC, ST_PATROL, 10.0);
    w
}

/// one frame: every AI car's door, in list order
fn frame(p: &mut Police, w: &mut World, dt: f32) {
    let mut ids: Vec<u32> = w.cars.keys().copied().collect();
    ids.sort();
    for id in ids {
        p.ai(&CFG, w, id, dt);
    }
}

#[test]
fn a_racer_that_kills_a_pedestrian_is_chased_by_every_cop_in_sight_but_not_the_far_one() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    assert!((p.wanted[0].heat - 0.4).abs() < 1e-6, "one pedestrian: 0.4 (the player's wantedhits)");
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert_eq!(w.cars[&COP_NEAR].state, ST_CHASE, "50 m: in sight");
    assert_eq!(w.cars[&COP_NEAR2].state, ST_CHASE, "70 m: in sight too (every cop in sight joins)");
    assert_eq!(w.cars[&COP_FAR].state, ST_PATROL, "150 m: out of sight");
    assert_eq!(p.target_of(COP_NEAR), Some(RACER));
    assert!(!p.chases_player(&CFG, COP_NEAR), "busy with the racer: never counts as chasing the player");
    assert!(p.chases_player(&CFG, COP_FAR), "any other chase is the player's (stock)");
    // the chase brain asks: chase the racer
    assert_eq!(p.cop(&CFG, &mut w, COP_NEAR), Some(RACER));
    assert_eq!(p.cop(&CFG, &mut w, COP_FAR), None, "not ours: the stock chase");
}

#[test]
fn ramming_a_cop_counts_and_traffic_the_player_and_switched_off_kinds_do_not() {
    let (mut p, w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_RAM);
    assert_eq!(p.wanted[0].heat, 0.5);
    p.blame(&CFG, &w, TRAFFIC, BLAME_PED);
    assert!(p.wanted.iter().all(|x| x.car != TRAFFIC), "traffic off on the panel: not blamed");
    let mut w2 = world();
    w2.add(0x5000, 0, 0, 0.0);
    p.blame(&CFG, &w2, 0x5000, BLAME_PED);
    assert!(p.wanted.iter().all(|x| x.car != 0x5000), "the player (role 0): the game's own wanted meter");
    let cfg_t = Cfg { traffic: true, ..CFG };
    p.blame(&cfg_t, &w, TRAFFIC, BLAME_PED);
    assert!(p.wanted.iter().any(|x| x.car == TRAFFIC), "traffic on: blamed like a racer");
}

#[test]
fn a_racer_that_gets_away_is_forgiven_and_its_cops_go_back_on_patrol() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    // the racer pulls away: 200 m from both cops (past the 80 m evade)
    w.cars.get_mut(&RACER).unwrap().pos = [-300.0, 0.0, 0.0];
    let mut t = 0.0f32;
    while p.target_of(COP_NEAR).is_some() && t < 30.0 {
        frame(&mut p, &mut w, 0.1);
        let _ = p.cop(&CFG, &mut w, COP_NEAR);
        let _ = p.cop(&CFG, &mut w, COP_NEAR2);
        t += 0.1;
    }
    // 0.4 -> 0.25 at 0.025 a second = 6 s
    assert!((t - 6.0).abs() < 0.25, "forgiven after {t:.1} s");
    for cop in [COP_NEAR, COP_NEAR2] {
        let c = w.cars[&cop];
        assert_eq!(c.state, ST_PATROL, "back on patrol");
        assert_eq!(c.prev, ST_PATROL, "set twice: no 'was chasing' left for the player's busted search");
    }
}

#[test]
fn a_caught_racer_is_out_of_the_race_for_good() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    // a cop right behind it, the racer nearly stopped
    w.cars.get_mut(&COP_NEAR).unwrap().pos = [5.0, 0.0, 0.0];
    w.cars.get_mut(&RACER).unwrap().kmh = 4.0;
    let mut t = 0.0f32;
    while !p.wanted[0].out && t < 10.0 {
        frame(&mut p, &mut w, 0.1);
        t += 0.1;
    }
    assert!((t - CAUGHT_S).abs() < 0.15, "caught after {t:.1} s (5 s, like the player's busted)");
    let r = w.cars[&RACER];
    assert!(r.parked && r.state == ST_WAIT, "out: no brain (state 1), handbrake");
    assert_eq!(w.cars[&COP_NEAR].state, ST_PATROL, "its cops back on patrol");
    assert_eq!(p.caught, 1);
    // it stays out: the race (or anything) setting it racing again is undone next frame
    w.cars.get_mut(&RACER).unwrap().state = 3;
    w.cars.get_mut(&RACER).unwrap().parked = false;
    frame(&mut p, &mut w, 0.1);
    assert!(w.cars[&RACER].state == ST_WAIT && w.cars[&RACER].parked);
    // no new chase for an out racer
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 0.1);
    assert_eq!(w.cars[&COP_NEAR].state, ST_PATROL);
}

#[test]
fn a_new_race_wipes_the_last_ones_crimes() {
    // the GO: an out racer and a wanted racer with its cops chasing -> all forgotten, cops on patrol, racers free
    let (mut p, mut w) = (Police::NEW, world());
    w.add(0x1100, ROLE_RACER, 3, 20.0);
    p.blame(&CFG, &w, RACER, BLAME_PED);
    p.blame(&CFG, &w, 0x1100, BLAME_RAM);
    frame(&mut p, &mut w, 1.0 / 60.0);
    p.wanted[0].out = true;
    assert_eq!(w.cars[&COP_NEAR].state, ST_CHASE);
    p.new_race(&mut w);
    assert!(p.wanted.iter().all(|x| x.car == 0) && p.chases.iter().all(|c| c.cop == 0), "nothing left");
    for cop in [COP_NEAR, COP_NEAR2] {
        assert_eq!((w.cars[&cop].state, w.cars[&cop].prev), (ST_PATROL, ST_PATROL), "cop {cop:#x} on patrol");
    }
    // the game sets the racers going: nobody parks them
    w.cars.get_mut(&RACER).unwrap().parked = false;
    frame(&mut p, &mut w, 0.1);
    assert!(w.cars[&RACER].state == 3 && !w.cars[&RACER].parked);
}

#[test]
fn a_wanted_racer_waiting_at_a_start_line_is_forgiven() {
    // no GO door reached (quit mid-race, new race): a NOT-out wanted car the game put in state 1 is a new racer
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert_eq!(w.cars[&COP_NEAR].state, ST_CHASE);
    w.cars.get_mut(&RACER).unwrap().state = ST_WAIT;
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert!(p.wanted.iter().all(|x| x.car == 0), "forgiven");
    assert_eq!(w.cars[&COP_NEAR].state, ST_PATROL, "its cops back on patrol");
    assert!(!w.cars[&RACER].parked, "not parked: it races when the game says GO");
}

#[test]
fn a_chase_whose_racer_left_the_game_ends() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    w.cars.get_mut(&RACER).unwrap().alive = false;
    assert_eq!(p.cop(&CFG, &mut w, COP_NEAR), Some(0), "skip the brain this frame: the chase is over");
    assert_eq!(w.cars[&COP_NEAR].state, ST_PATROL);
    p.purge(&mut w);
    assert!(p.wanted.iter().all(|x| x.car == 0) && p.chases.iter().all(|c| c.cop == 0), "nothing left behind");
}

// ---- 2026-11-26 live report: "GHOST" cops. The lightbar / busted search 0x00441b70 counts a car whose state OR
// remembered state [+0x1e78] is 4 (and the door asks chases_player); the bar lights when the player's wanted > 0 and
// such a car is within 60 m. A cop's chase brain keeps 4 remembered when it gets STUCK (state 5, 0x0043d563) or
// WRECKED (now traffic, 0x0043d69d); the unstick 0x0043872c goes back to the remembered state.

/// the game's search + our door: does this car count as "a cop chasing the player" (lightbar, busted, no drain)
fn counted(p: &Police, cfg: &Cfg, w: &World, car: u32) -> bool {
    let c = w.cars[&car];
    (c.state == ST_CHASE || c.prev == ST_CHASE) && p.chases_player(cfg, car)
}

fn frame_with(cfg: &Cfg, p: &mut Police, w: &mut World, dt: f32) {
    let mut ids: Vec<u32> = w.cars.keys().copied().collect();
    ids.sort();
    for id in ids {
        p.ai(cfg, w, id, dt);
    }
}

/// the chase brain's stuck: state 5 written directly, the chase remembered
fn stuck(w: &mut World, car: u32) {
    let c = w.cars.get_mut(&car).unwrap();
    c.prev = c.state;
    c.state = 5;
}

/// the police unstick: back to the remembered state through the setter
fn unstick(w: &mut World, car: u32) {
    let s = w.cars[&car].prev;
    w.set_state(car, s);
}

#[test]
fn a_cop_stuck_when_its_racer_chase_ends_goes_back_on_patrol_not_after_the_player() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert_eq!(w.cars[&COP_NEAR].state, ST_CHASE);
    stuck(&mut w, COP_NEAR);
    assert!(!counted(&p, &CFG, &w, COP_NEAR), "stuck but still ours: not the player's");
    // the racer finishes (state 1): forgiven while its cop is stuck
    w.cars.get_mut(&RACER).unwrap().state = ST_WAIT;
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert!(p.target_of(COP_NEAR).is_none(), "the chase is over");
    let c = w.cars[&COP_NEAR];
    assert_eq!((c.state, c.prev), (5, ST_PATROL), "still stuck, but it no longer remembers a chase");
    assert!(!counted(&p, &CFG, &w, COP_NEAR), "BEFORE: a ghost chaser near the player (lightbar on after any bump)");
    unstick(&mut w, COP_NEAR);
    assert_eq!(w.cars[&COP_NEAR].state, ST_PATROL, "BEFORE: back to 4 = the stock brain chased the PLAYER");
    assert!(!counted(&p, &CFG, &w, COP_NEAR));
}

#[test]
fn a_wrecked_cop_never_counts_as_chasing_the_player() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    // the chase brain wrecks it: it becomes traffic, 4 remembered, a new state written directly
    {
        let c = w.cars.get_mut(&COP_NEAR).unwrap();
        c.role = ROLE_TRAFFIC;
        c.prev = ST_CHASE;
        c.state = 0;
    }
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert!(p.target_of(COP_NEAR).is_none(), "a wreck is no chaser of ours");
    assert_ne!(w.cars[&COP_NEAR].prev, ST_CHASE, "no chase remembered");
    assert!(!counted(&p, &CFG, &w, COP_NEAR), "BEFORE: once the racer's chase ended, the wreck lit the lightbar for good");
    assert_eq!(w.cars[&COP_NEAR2].state, ST_CHASE, "the other cop chases on");
}

#[test]
fn a_cop_the_game_put_back_on_patrol_lets_go_of_its_chase() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    // the game itself sends it on patrol, out of sight of the racer (no new chase)
    w.cars.get_mut(&COP_NEAR).unwrap().pos = [150.0, 0.0, 0.0];
    w.set_state(COP_NEAR, ST_PATROL);
    assert_eq!(w.cars[&COP_NEAR].prev, ST_CHASE);
    frame(&mut p, &mut w, 1.0 / 60.0);
    assert!(p.target_of(COP_NEAR).is_none(), "its slot is free");
    assert_eq!((w.cars[&COP_NEAR].state, w.cars[&COP_NEAR].prev), (ST_PATROL, ST_PATROL));
    assert!(!counted(&p, &CFG, &w, COP_NEAR));
}

#[test]
fn with_you_off_no_cop_chases_busts_or_lights_the_bar_for_the_player() {
    let cfg = Cfg { never_you: true, ..CFG };
    let (mut p, mut w) = (Police::NEW, world());
    // whatever put a cop in state 4 without us (the unstick of an old chase, anything): it is the player's chase
    w.set_state(COP_FAR, ST_CHASE);
    assert!(!counted(&p, &cfg, &w, COP_FAR), "no lightbar, no busted, the player's wanted drains");
    assert_eq!(p.cop(&cfg, &mut w, COP_FAR), Some(0), "the stock brain does not run");
    assert_eq!((w.cars[&COP_FAR].state, w.cars[&COP_FAR].prev), (ST_PATROL, ST_PATROL), "back on patrol, nothing remembered");
    // racers are still chased
    p.blame(&cfg, &w, RACER, BLAME_PED);
    frame_with(&cfg, &mut p, &mut w, 1.0 / 60.0);
    assert_eq!(p.cop(&cfg, &mut w, COP_NEAR), Some(RACER));
    // and with "You" on, the same unknown cop is the stock chase of the player
    w.set_state(COP_FAR, ST_CHASE);
    assert_eq!(p.cop(&CFG, &mut w, COP_FAR), None);
    assert!(counted(&p, &CFG, &w, COP_FAR));
}

#[test]
fn the_events_tell_the_story_for_the_debug_recorder() {
    let (mut p, mut w) = (Police::NEW, world());
    p.blame(&CFG, &w, RACER, BLAME_PED);
    frame(&mut p, &mut w, 1.0 / 60.0);
    stuck(&mut w, COP_NEAR);
    w.cars.get_mut(&RACER).unwrap().state = ST_WAIT;
    frame(&mut p, &mut w, 1.0 / 60.0);
    let ev = &p.ev[..p.nev];
    assert!(matches!(ev[0], PEv::Blame { car: RACER, kind: BLAME_PED, .. }), "{ev:?}");
    assert!(ev.contains(&PEv::Chase { cop: COP_NEAR, car: RACER, dist: 50.0 }), "{ev:?}");
    assert!(ev.contains(&PEv::Forgive { car: RACER, why: WHY_WAITING }), "{ev:?}");
    assert!(ev.contains(&PEv::End { cop: COP_NEAR, car: RACER, why: WHY_WAITING }), "{ev:?}");
    assert!(ev.contains(&PEv::Ghost { cop: COP_NEAR, state: 5 }), "the stuck cop's remembered chase cleared: {ev:?}");
    assert_eq!(WHY_NAMES[WHY_WAITING as usize], "waiting at a start / finished");
    // a full queue never panics and never grows
    for _ in 0..40 {
        p.blame(&CFG, &w, COP_FAR, BLAME_RAM);
        p.blame(&CFG, &w, TRAFFIC, BLAME_RAM);
    }
    assert!(p.nev <= MAX_EV);
}
