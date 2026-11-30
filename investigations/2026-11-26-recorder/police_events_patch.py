r"""police_events_patch.py - thread the WHY of every chase end through police.rs and note events for the debug recorder
(2026-11-26). Every replacement must match exactly once; nothing is written unless all do."""
import shutil

P = r"D:\Projects Overflow\City Racing Work\rust\crdrive\src\police.rs"
s = open(P, encoding="utf-8").read()
R = [
    # blame: note it
    ("""            _ => return,
        }
        self.offences = self.offences.wrapping_add(1);
    }""",
     """            _ => return,
        }
        let heat = w.heat;
        self.offences = self.offences.wrapping_add(1);
        self.note(PEv::Blame { car, kind, heat });
    }"""),
    # end_chase(k) -> end_chase(k, why) + notes
    ("""    fn end_chase(&mut self, cars: &mut dyn Cars, k: usize) {
        let cop = self.chases[k].cop;
        self.chases[k] = Chase::default();
        if !cars.alive(cop) {
            return;
        }""",
     """    fn end_chase(&mut self, cars: &mut dyn Cars, k: usize, why: u8) {
        let Chase { cop, target } = self.chases[k];
        self.chases[k] = Chase::default();
        self.note(PEv::End { cop, car: target, why });
        if !cars.alive(cop) {
            return;
        }"""),
    ("""            cars.set_prev(cop, if cars.role(cop) == ROLE_POLICE { ST_PATROL } else { s });
        }""",
     """            cars.set_prev(cop, if cars.role(cop) == ROLE_POLICE { ST_PATROL } else { s });
            self.note(PEv::Ghost { cop, state: s });
        }"""),
    # ai: the game ended it
    ("""            if role != ROLE_POLICE || s == ST_PATROL {
                self.end_chase(cars, k);
            }""",
     """            if role != ROLE_POLICE || s == ST_PATROL {
                self.end_chase(cars, k, if role != ROLE_POLICE { WHY_WRECKED } else { WHY_GAME_PATROL });
            }"""),
    ("""            // hold a new racer) or finished; either way its old crimes are over
            self.forgive(cars, i);""",
     """            // hold a new racer) or finished; either way its old crimes are over
            self.forgive(cars, i, WHY_WAITING);"""),
    ("""            // switched off on the panel: forgive, end its chases
            self.forgive(cars, i);""",
     """            // switched off on the panel: forgive, end its chases
            self.forgive(cars, i, WHY_SWITCHED_OFF);"""),
    ("""            cars.park(car);
            self.end_chases_of(cars, car);
            return;""",
     """            cars.park(car);
            self.note(PEv::Caught { car });
            self.end_chases_of(cars, car, WHY_CAUGHT);
            return;"""),
    ("""        if w.heat < CHASE_AT {
            self.forgive(cars, i);
        }""",
     """        if w.heat < CHASE_AT {
            self.forgive(cars, i, WHY_ESCAPED);
        }"""),
    ("""            if self.chases[k].cop != 0 {
                self.end_chase(cars, k);
            }
        }
        self.wanted = [Wanted::default(); MAX_WANTED];""",
     """            if self.chases[k].cop != 0 {
                self.end_chase(cars, k, WHY_NEW_RACE);
            }
        }
        self.wanted = [Wanted::default(); MAX_WANTED];"""),
    ("""    fn end_chases_of(&mut self, cars: &mut dyn Cars, target: u32) {
        for k in 0..MAX_COPS {
            if self.chases[k].target == target && self.chases[k].cop != 0 {
                self.end_chase(cars, k);
            }""",
     """    fn end_chases_of(&mut self, cars: &mut dyn Cars, target: u32, why: u8) {
        for k in 0..MAX_COPS {
            if self.chases[k].target == target && self.chases[k].cop != 0 {
                self.end_chase(cars, k, why);
            }"""),
    ("""    fn forgive(&mut self, cars: &mut dyn Cars, i: usize) {
        let car = self.wanted[i].car;
        self.wanted[i] = Wanted::default();
        self.end_chases_of(cars, car);
    }""",
     """    fn forgive(&mut self, cars: &mut dyn Cars, i: usize, why: u8) {
        let car = self.wanted[i].car;
        self.wanted[i] = Wanted::default();
        self.note(PEv::Forgive { car, why });
        self.end_chases_of(cars, car, why);
    }"""),
    ("""        self.chases[k] = Chase { cop, target: best.1 };
        self.started = self.started.wrapping_add(1);""",
     """        self.chases[k] = Chase { cop, target: best.1 };
        self.started = self.started.wrapping_add(1);
        self.note(PEv::Chase { cop, car: best.1, dist: best.0 });"""),
    ("""                cars.set_state(cop, ST_PATROL);
                cars.set_state(cop, ST_PATROL);
                return Some(0);
            }
            return None;""",
     """                cars.set_state(cop, ST_PATROL);
                cars.set_state(cop, ST_PATROL);
                self.note(PEv::StrayYou { cop });
                return Some(0);
            }
            return None;"""),
    ("""        if !ok {
            self.end_chase(cars, k);
            return Some(0);""",
     """        if !ok {
            self.end_chase(cars, k, WHY_GONE);
            return Some(0);"""),
    ("""            if car != 0 && !cars.alive(car) {
                self.wanted[i] = Wanted::default();
                self.end_chases_of(cars, car);""",
     """            if car != 0 && !cars.alive(car) {
                self.wanted[i] = Wanted::default();
                self.end_chases_of(cars, car, WHY_LEFT);"""),
]
for old, new in R:
    n = s.count(old)
    assert n == 1, f"{n} matches for:\n{old}"
    s = s.replace(old, new)
assert "end_chase(cars, k);" not in s and "self.forgive(cars, i);" not in s and "end_chases_of(cars, car);" not in s
shutil.copy2(P, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-26-recorder\police_before_events.rs")
open(P, "w", encoding="utf-8").write(s)
print("police.rs: events + reasons in", len(R), "places")
