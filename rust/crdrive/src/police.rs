//! police.rs - the police chase RACERS (and traffic) too (player 2026-11-22: "the police will chase other cars too
//! that plow through peds or ramming hard to the police car. We focus on racers first ... traffic after").
//! Player's choices (modal): a caught racer is OUT OF THE RACE (stops for good); ALL cops in sight join; crimes as the
//! player's own (a pedestrian +0.4, ramming a cop hard +0.5, a chase above 0.25, draining when away from the cops);
//! panel checkboxes "Police chase: You / Racers / Traffic".
//!
//! The game: every AI car's brain runs from the dispatcher 0x0043fa90 by its state [car+0x1e74] (2 patrol / traffic,
//! 3 racer, 4 chase, ...; 1 = no brain: waiting). The chase brain 0x0043cda0 chases "the player" [0x012D0C88] - racemod
//! `racerchase` hands it this module's target for one call (swap, call, swap back). Blame comes from two doors: a car
//! that kills a pedestrian (0x00421357 pair contact -> die 0x0044b670) and a non-player car ramming a cop hard
//! (0x0043a851). The player's busted / wanted-drain search 0x00441b70 asks chases_player() so a cop busy with a racer
//! never counts as chasing the player.
//!
//! Pure core (`Police` over the `Cars` view) + the glue (game memory, the setter 0x004363d0) below.

use crate::echo::{len, sub, V3};

/// a pedestrian killed: heat += 0.4, at least 0.26 (the player's `wantedhits` values: one is enough for a chase)
pub const HEAT_PED: f32 = 0.4;
pub const HEAT_PED_FLOOR: f32 = 0.26;
/// a cop rammed hard: heat at least 0.5
pub const HEAT_RAM: f32 = 0.5;
/// a chase starts / goes on above this
pub const CHASE_AT: f32 = 0.25;
/// heat lost per second with no chasing cop within the evade distance (the player's wanted drain)
pub const DRAIN: f32 = 0.025;
/// caught: a chasing cop this near (m) while the car is this slow (km/h) for this long (s) - the player's busted
pub const CAUGHT_M: f32 = 8.0;
pub const CAUGHT_KMH: f32 = 10.0;
pub const CAUGHT_S: f32 = 5.0;
/// car roles [car+0xc8c]
pub const ROLE_RACER: u32 = 1;
pub const ROLE_POLICE: u32 = 2;
pub const ROLE_TRAFFIC: u32 = 3;
/// AI states [car+0x1e74]
pub const ST_WAIT: u32 = 1;
pub const ST_PATROL: u32 = 2;
pub const ST_CHASE: u32 = 4;
/// what blamed a car (racemod's doors)
pub const BLAME_PED: u32 = 1;
pub const BLAME_RAM: u32 = 2;

pub const MAX_WANTED: usize = 64;
pub const MAX_COPS: usize = 64;

/// what this module needs of the game's cars (the glue reads / writes game memory; the tests a fake world)
pub trait Cars {
    fn alive(&self, car: u32) -> bool;
    fn role(&self, car: u32) -> u32;
    fn state(&self, car: u32) -> u32;
    fn pos(&self, car: u32) -> V3;
    fn kmh(&self, car: u32) -> f32;
    /// the remembered state [car+0x1e78]: the player's busted / lightbar search 0x00441b70 counts a car whose state OR
    /// remembered state is 4, and a cop's unstick (0x0043872c) goes back to it
    fn prev(&self, car: u32) -> u32;
    fn set_prev(&mut self, car: u32, s: u32);
    /// the game's state setter (old state to +0x1e78, timers cleared)
    fn set_state(&mut self, car: u32, s: u32);
    /// an out car: no gas, no brake pedal (at a standstill that is reverse), handbrake on
    fn park(&mut self, car: u32);
}

/// the player's switches (panel) and distances
#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    pub racers: bool,
    pub traffic: bool,
    /// the panel's "You" box is OFF: no cop ever chases (or busts, or lights the lightbar for) the player
    pub never_you: bool,
    /// a cop sees an offender within this (m) - the `policeeyes` sight
    pub sight: f32,
    /// an offender with no chasing cop within this (m) is getting away (heat drains) - the `evade` distance
    pub evade: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wanted {
    pub car: u32,
    pub heat: f32,
    pub out: bool,
    pub caught_t: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chase {
    pub cop: u32,
    pub target: u32,
}

/// why a chase ended / a car was forgiven (the debug recorder's POL lines)
pub const WHY_ESCAPED: u8 = 0;
pub const WHY_WAITING: u8 = 1;
pub const WHY_SWITCHED_OFF: u8 = 2;
pub const WHY_CAUGHT: u8 = 3;
pub const WHY_NEW_RACE: u8 = 4;
pub const WHY_GONE: u8 = 5;
pub const WHY_GAME_PATROL: u8 = 6;
pub const WHY_WRECKED: u8 = 7;
pub const WHY_LEFT: u8 = 8;
pub const WHY_NAMES: [&str; 9] = ["escaped (heat drained)", "waiting at a start / finished", "switched off on the panel",
                                  "caught", "new race", "target gone / out / forgiven", "the game put the cop on patrol",
                                  "the cop was wrecked", "left the game"];

/// what happened (the glue hands these to the debug recorder; nothing else reads them)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PEv {
    #[default]
    None,
    Blame { car: u32, kind: u32, heat: f32 },
    Chase { cop: u32, car: u32, dist: f32 },
    End { cop: u32, car: u32, why: u8 },
    Forgive { car: u32, why: u8 },
    Caught { car: u32 },
    /// a stuck / wrecked cop's remembered chase cleared (it had state `state`)
    Ghost { cop: u32, state: u32 },
    /// "You" off: a cop about to run the stock chase of the player was put on patrol
    StrayYou { cop: u32 },
}

pub const MAX_EV: usize = 16;

pub struct Police {
    pub wanted: [Wanted; MAX_WANTED],
    pub chases: [Chase; MAX_COPS],
    /// tools: offences, chases started, cars caught
    pub offences: u32,
    pub started: u32,
    pub caught: u32,
    /// events since the glue last took them
    pub ev: [PEv; MAX_EV],
    pub nev: usize,
}

impl Police {
    pub const NEW: Police = Police { wanted: [Wanted { car: 0, heat: 0.0, out: false, caught_t: 0.0 }; MAX_WANTED],
                                     chases: [Chase { cop: 0, target: 0 }; MAX_COPS], offences: 0, started: 0,
                                     caught: 0, ev: [PEv::None; MAX_EV], nev: 0 };

    fn note(&mut self, e: PEv) {
        if self.nev < MAX_EV {
            self.ev[self.nev] = e;
            self.nev += 1;
        }
    }

    fn eligible(cfg: &Cfg, role: u32) -> bool {
        (role == ROLE_RACER && cfg.racers) || (role == ROLE_TRAFFIC && cfg.traffic)
    }

    fn find(&self, car: u32) -> Option<usize> {
        self.wanted.iter().position(|w| w.car == car && car != 0)
    }

    /// a door blamed `car` (BLAME_PED / BLAME_RAM)
    pub fn blame(&mut self, cfg: &Cfg, cars: &dyn Cars, car: u32, kind: u32) {
        if car == 0 || !cars.alive(car) || !Self::eligible(cfg, cars.role(car)) {
            return;
        }
        let i = match self.find(car) {
            Some(i) => i,
            None => {
                // a free slot (or one whose car is gone)
                let Some(i) = self.wanted.iter().position(|w| w.car == 0 || !cars.alive(w.car)) else { return };
                self.wanted[i] = Wanted { car, heat: 0.0, out: false, caught_t: 0.0 };
                i
            }
        };
        let w = &mut self.wanted[i];
        if w.out {
            return;
        }
        match kind {
            BLAME_PED => w.heat = (w.heat + HEAT_PED).clamp(HEAT_PED_FLOOR, 1.0),
            BLAME_RAM => w.heat = w.heat.max(HEAT_RAM),
            _ => return,
        }
        let heat = w.heat;
        self.offences = self.offences.wrapping_add(1);
        self.note(PEv::Blame { car, kind, heat });
    }

    /// is `cop` on a chase of ours (not the player's)
    pub fn target_of(&self, cop: u32) -> Option<u32> {
        self.chases.iter().find(|c| c.cop == cop && cop != 0).map(|c| c.target)
    }

    /// the player's busted / wanted-drain / lightbar search: does this chasing cop chase the PLAYER ("You" off: none does)
    pub fn chases_player(&self, cfg: &Cfg, cop: u32) -> bool {
        !cfg.never_you && self.target_of(cop).is_none()
    }

    fn end_chase(&mut self, cars: &mut dyn Cars, k: usize, why: u8) {
        let Chase { cop, target } = self.chases[k];
        self.chases[k] = Chase::default();
        self.note(PEv::End { cop, car: target, why });
        if !cars.alive(cop) {
            return;
        }
        let s = cars.state(cop);
        if s == ST_CHASE {
            // back on patrol, twice: the second clears the "was chasing" (+0x1e78 = 4) the player's busted search reads
            cars.set_state(cop, ST_PATROL);
            cars.set_state(cop, ST_PATROL);
        } else if cars.prev(cop) == ST_CHASE {
            // not chasing this moment (live 2026-11-26: a GHOST cop): STUCK (state 5, the chase brain 0x0043d563 keeps 4
            // to go back to: the unstick would restore a chase of the PLAYER) or WRECKED (0x0043d69d: now traffic, 4
            // remembered for good: the lightbar search counted it near the player). Its memory of the chase goes.
            cars.set_prev(cop, if cars.role(cop) == ROLE_POLICE { ST_PATROL } else { s });
            self.note(PEv::Ghost { cop, state: s });
        }
    }

    /// once a frame for each AI car, before its brain runs (the dispatcher door)
    pub fn ai(&mut self, cfg: &Cfg, cars: &mut dyn Cars, car: u32, dt: f32) {
        let role = cars.role(car);
        if let Some(k) = self.chases.iter().position(|c| c.cop == car && car != 0) {
            let s = cars.state(car);
            // a chase of ours the GAME ended: put on patrol by itself, or wrecked (no longer a police car)
            if role != ROLE_POLICE || s == ST_PATROL {
                self.end_chase(cars, k, if role != ROLE_POLICE { WHY_WRECKED } else { WHY_GAME_PATROL });
            }
        }
        if role == ROLE_POLICE {
            if cars.state(car) == ST_PATROL && self.target_of(car).is_none() {
                self.dispatch(cfg, cars, car);
            }
            return;
        }
        let Some(i) = self.find(car) else { return };
        if !self.wanted[i].out && cars.state(car) == ST_WAIT {
            // a wanted car the GAME put in state 1: waiting at a start line (a new race - the old car's memory may
            // hold a new racer) or finished; either way its old crimes are over
            self.forgive(cars, i, WHY_WAITING);
            return;
        }
        if !Self::eligible(cfg, role) && !self.wanted[i].out {
            // switched off on the panel: forgive, end its chases
            self.forgive(cars, i, WHY_SWITCHED_OFF);
            return;
        }
        if self.wanted[i].out {
            if cars.state(car) != ST_WAIT {
                cars.set_state(car, ST_WAIT);
            }
            cars.park(car);
            return;
        }
        // its chasers: the nearest one, and how near
        let p = cars.pos(car);
        let mut nearest = f32::MAX;
        for c in self.chases.iter() {
            if c.target == car && c.cop != 0 && cars.alive(c.cop) {
                nearest = nearest.min(len(sub(cars.pos(c.cop), p)));
            }
        }
        let w = &mut self.wanted[i];
        if nearest <= CAUGHT_M && cars.kmh(car).abs() < CAUGHT_KMH {
            w.caught_t += dt;
        } else {
            w.caught_t = 0.0;
        }
        if w.caught_t >= CAUGHT_S {
            // caught: out of the race (the player's choice), its cops back on patrol
            w.out = true;
            self.caught = self.caught.wrapping_add(1);
            cars.set_state(car, ST_WAIT);
            cars.park(car);
            self.note(PEv::Caught { car });
            self.end_chases_of(cars, car, WHY_CAUGHT);
            return;
        }
        if nearest > cfg.evade {
            w.heat -= DRAIN * dt;
        }
        if w.heat < CHASE_AT {
            self.forgive(cars, i, WHY_ESCAPED);
        }
    }

    /// the race's GO (racemod door on the game's "every racer: state 3" 0x00440f60, once per race start): the last
    /// race's crimes, out cars and chases are over - a new racer may sit in an old racer's memory
    pub fn new_race(&mut self, cars: &mut dyn Cars) {
        for k in 0..MAX_COPS {
            if self.chases[k].cop != 0 {
                self.end_chase(cars, k, WHY_NEW_RACE);
            }
        }
        self.wanted = [Wanted::default(); MAX_WANTED];
    }

    fn end_chases_of(&mut self, cars: &mut dyn Cars, target: u32, why: u8) {
        for k in 0..MAX_COPS {
            if self.chases[k].target == target && self.chases[k].cop != 0 {
                self.end_chase(cars, k, why);
            }
        }
    }

    /// heat gone (or switched off): its record freed, its chases ended
    fn forgive(&mut self, cars: &mut dyn Cars, i: usize, why: u8) {
        let car = self.wanted[i].car;
        self.wanted[i] = Wanted::default();
        self.note(PEv::Forgive { car, why });
        self.end_chases_of(cars, car, why);
    }

    /// a cop on patrol: the nearest wanted car within sight -> chase it (every cop in sight joins: player's choice)
    fn dispatch(&mut self, cfg: &Cfg, cars: &mut dyn Cars, cop: u32) {
        let cp = cars.pos(cop);
        let mut best = (cfg.sight, 0u32);
        for w in self.wanted.iter() {
            if w.car == 0 || w.out || w.heat < CHASE_AT || !cars.alive(w.car) || !Self::eligible(cfg, cars.role(w.car)) {
                continue;
            }
            let d = len(sub(cars.pos(w.car), cp));
            if d < best.0 {
                best = (d, w.car);
            }
        }
        if best.1 == 0 {
            return;
        }
        let Some(k) = self.chases.iter().position(|c| c.cop == 0) else { return };
        self.chases[k] = Chase { cop, target: best.1 };
        self.started = self.started.wrapping_add(1);
        self.note(PEv::Chase { cop, car: best.1, dist: best.0 });
        cars.set_state(cop, ST_CHASE);
    }

    /// the chase brain is about to run for `cop`: Some(target) = chase that car this frame; None = not ours (the
    /// player's chase, as stock). A chase of ours whose target is gone / out / forgiven ends here (the cop is put back
    /// on patrol; returns Some(0) = skip the brain this frame)
    pub fn cop(&mut self, cfg: &Cfg, cars: &mut dyn Cars, cop: u32) -> Option<u32> {
        let Some(k) = self.chases.iter().position(|c| c.cop == cop && cop != 0) else {
            if cfg.never_you && cop != 0 {
                // "You" off: the stock brain would chase the player - whatever put this cop in state 4, it patrols
                cars.set_state(cop, ST_PATROL);
                cars.set_state(cop, ST_PATROL);
                self.note(PEv::StrayYou { cop });
                return Some(0);
            }
            return None;
        };
        let t = self.chases[k].target;
        let ok = cars.alive(t) && self.find(t).is_some_and(|i| !self.wanted[i].out && self.wanted[i].heat >= CHASE_AT);
        if !ok {
            self.end_chase(cars, k, WHY_GONE);
            return Some(0);
        }
        Some(t)
    }

    /// cars that left the game: their records and chases go (once in a while)
    pub fn purge(&mut self, cars: &mut dyn Cars) {
        for k in 0..MAX_COPS {
            let c = self.chases[k];
            if c.cop != 0 && !cars.alive(c.cop) {
                self.chases[k] = Chase::default();
            }
        }
        for i in 0..MAX_WANTED {
            let car = self.wanted[i].car;
            if car != 0 && !cars.alive(car) {
                self.wanted[i] = Wanted::default();
                self.end_chases_of(cars, car, WHY_LEFT);
            }
        }
    }
}

// ---- the glue: game memory, the setter, the door's entry (x86 game build only)

#[cfg(all(not(test), target_arch = "x86"))]
mod glue {
    use super::*;
    use crate::{rf, ru};

    const SETTINGS: u32 = 0x0270_6300;
    const SETTINGS_MAGIC: u32 = u32::from_le_bytes(*b"CRDV");
    /// racemod `racerchase` writes: +48 racers (1), +52 traffic (1), +56 never the player (1), +60 sight (m), +72 evade (m)
    const S_RACERS: u32 = SETTINGS + 48;
    const S_TRAFFIC: u32 = SETTINGS + 52;
    const S_NEVER_YOU: u32 = SETTINGS + 56;
    const S_SIGHT: u32 = SETTINGS + 60;
    const S_EVADE: u32 = SETTINGS + 72;
    const FRAME_DT: u32 = 0x012D_04A8;
    const MGR: u32 = 0x0264_9368;
    const CL_LIST_VA: u32 = 0x0271_1000 + 0x15_3000;
    const SETTER: usize = 0x0043_63D0;
    /// racemod PC_HEAT (.crhl zero tail): the chased car's heat, which the chase door puts in the player's wanted
    /// [0x012d044c] for that one call (the brain's target speed reads it)
    const PC_HEAT: u32 = 0x0271_1000 + 0x15_8010; // past the drive log (TD_TABLE +0x153600 .. +0x155600)

    struct Game;

    fn ok(p: u32) -> bool {
        (0x10000..0xFFFF_0000).contains(&p) && p & 3 == 0
    }

    impl Cars for Game {
        fn alive(&self, car: u32) -> bool {
            if !ok(car) {
                return false;
            }
            let list = if ru(CL_LIST_VA) != 0 { CL_LIST_VA } else { MGR + 0x28 };
            let n = ru(MGR + 0x128).min(1024);
            (0..n).any(|i| ru(list + 4 * i) == car)
        }
        fn role(&self, car: u32) -> u32 {
            ru(car + 0xc8c)
        }
        fn state(&self, car: u32) -> u32 {
            ru(car + 0x1e74)
        }
        fn pos(&self, car: u32) -> V3 {
            [rf(car + 0xa18), rf(car + 0xa1c), rf(car + 0xa20)]
        }
        fn kmh(&self, car: u32) -> f32 {
            rf(car + 0x7f70)
        }
        fn prev(&self, car: u32) -> u32 {
            ru(car + 0x1e78)
        }
        fn set_prev(&mut self, car: u32, s: u32) {
            crate::wu(car + 0x1e78, s);
        }
        fn set_state(&mut self, car: u32, s: u32) {
            let f: extern "thiscall" fn(u32, u32) = unsafe { core::mem::transmute(SETTER) };
            f(car, s);
        }
        fn park(&mut self, car: u32) {
            crate::wf(car + 0x7f8c, 0.0); // throttle
            crate::wf(car + 0x7f94, 0.0); // brake pedal (at a standstill: reverse)
            crate::wu(car + 0x7f98, 1); // handbrake
        }
    }

    static mut P: Police = Police::NEW;
    static mut TICK: u32 = 0;

    #[allow(static_mut_refs)]
    fn p() -> &'static mut Police {
        unsafe { &mut *core::ptr::addr_of_mut!(P) }
    }

    fn cfg() -> Option<Cfg> {
        if ru(SETTINGS) != SETTINGS_MAGIC {
            return None;
        }
        let (racers, traffic) = (ru(S_RACERS) == 1, ru(S_TRAFFIC) == 1);
        if !racers && !traffic {
            return None;
        }
        Some(Cfg { racers, traffic, never_you: ru(S_NEVER_YOU) == 1, sight: rf(S_SIGHT).clamp(20.0, 400.0), evade: rf(S_EVADE).clamp(10.0, 400.0) })
    }

    /// racemod `racerchase`'s doors: op 1 blame(a = car, b = kind); op 2 ai(a = car, once a frame before its brain);
    /// op 3 cop(a = cop) -> 0 the player's chase (stock) / 1 skip the brain (ended) / else the target to chase;
    /// op 4 chases_player(a = cop) -> 1 / 0. Switched off (panel): everything stock (0 / 1 for op 4).
    pub fn entry(op: u32, a: u32, b: u32) -> u32 {
        let Some(c) = cfg() else {
            return if op == 4 { 1 } else { 0 };
        };
        let mut g = Game;
        let pol = p();
        let r = match op {
            1 => {
                pol.blame(&c, &g, a, b);
                0
            }
            2 => {
                // once in a while (every ~256 AI-car calls): forget cars that left
                unsafe {
                    TICK = TICK.wrapping_add(1);
                    if TICK & 255 == 0 {
                        pol.purge(&mut g);
                    }
                }
                pol.ai(&c, &mut g, a, rf(FRAME_DT).clamp(0.0, 0.25));
                0
            }
            3 => match pol.cop(&c, &mut g, a) {
                None => 0,
                Some(0) => 1,
                Some(t) => {
                    let heat = pol.wanted.iter().find(|w| w.car == t).map_or(CHASE_AT, |w| w.heat);
                    crate::wf(PC_HEAT, heat);
                    t
                }
            },
            4 => pol.chases_player(&c, a) as u32,
            5 => {
                pol.new_race(&mut g);
                0
            }
            _ => 0,
        };
        events(&g, pol);
        r
    }

    /// what happened in this door call -> the debug recorder's POL lines (the queue is always emptied)
    fn events(g: &Game, pol: &mut Police) {
        use crate::recorder::{glue, role_name, F};
        if glue::live() {
            // a car's role is read only while it is still one of the game's cars (a freed one is never touched)
            let who = |c: u32| if g.alive(c) { role_name(ru(c + 0xc8c)) } else { "gone" };
            for e in pol.ev[..pol.nev].iter().copied() {
                match e {
                    PEv::None => {}
                    PEv::Blame { car, kind, heat } => glue::ev("POL", format_args!(
                        "blame {car:08x} {} for {} heat {}", who(car),
                        if kind == BLAME_PED { "a pedestrian" } else { "ramming a cop" }, F(heat, 2))),
                    PEv::Chase { cop, car, dist } => glue::ev("POL", format_args!(
                        "chase cop {cop:08x} -> {car:08x} {} at {} m", who(car), F(dist, 0))),
                    PEv::End { cop, car, why } => glue::ev("POL", format_args!(
                        "end cop {cop:08x} on {car:08x}: {}", WHY_NAMES[(why as usize).min(WHY_NAMES.len() - 1)])),
                    PEv::Forgive { car, why } => glue::ev("POL", format_args!(
                        "forgive {car:08x}: {}", WHY_NAMES[(why as usize).min(WHY_NAMES.len() - 1)])),
                    PEv::Caught { car } => glue::ev("POL", format_args!("caught {car:08x} {} (out of the race)", who(car))),
                    PEv::Ghost { cop, state } => glue::ev("POL", format_args!(
                        "ghost cop {cop:08x} (state {state}, {}): its remembered chase cleared", who(cop))),
                    PEv::StrayYou { cop } => glue::ev("POL", format_args!(
                        "you-off: cop {cop:08x} was about to chase you -> patrol")),
                }
            }
        }
        pol.nev = 0;
    }

    /// tools: (offences, chases started, caught, wanted cars, cops chasing)
    pub fn info() -> (u32, u32, u32, u32, u32) {
        let pol = p();
        (pol.offences, pol.started, pol.caught, pol.wanted.iter().filter(|w| w.car != 0).count() as u32,
         pol.chases.iter().filter(|c| c.cop != 0).count() as u32)
    }
}

#[cfg(all(not(test), target_arch = "x86"))]
pub use glue::{entry, info};
