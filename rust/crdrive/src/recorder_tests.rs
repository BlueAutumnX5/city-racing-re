//! recorder.rs tests (2026-11-26): the debug recorder's lines, timers, snapshots, stuck spots, the ring.
use crate::recorder::*;
use std::cell::RefCell;

struct Fake {
    you: Option<You>,
    cars: RefCell<Vec<CarRec>>,
}

impl View for Fake {
    fn you(&self) -> Option<You> {
        self.you
    }
    fn cars(&self, out: &mut [CarRec]) -> usize {
        let c = self.cars.borrow();
        let n = c.len().min(out.len());
        out[..n].copy_from_slice(&c[..n]);
        n
    }
    fn ground(&self, _x: f32, _z: f32) -> f32 {
        10.0
    }
    fn road(&self, x: f32, _z: f32) -> (u8, u8) {
        if x < 100.0 { (1, 2) } else { (0, 0) }
    }
}

fn you() -> You {
    You { pos: [0.0, 10.5, 0.0], kmh: 88.0, gear: 3, eng: 0.61, throttle: 1.0, brake: 0.0, wanted: 0.0, bar: 0,
          arrest: 0.0, dmg: 0.1 }
}

fn car(id: u32, role: u32, state: u32, x: f32, kmh: f32) -> CarRec {
    CarRec { id, role, state, prev: state, pos: [x, 10.0, 0.0], kmh }
}

fn world() -> Fake {
    Fake { you: Some(you()),
           cars: RefCell::new(vec![car(0x1000, ROLE_PLAYER, 0, 0.0, 88.0), car(0x2000, ROLE_POLICE, 2, 50.0, 60.0),
                                   car(0x3000, ROLE_TRAFFIC, 2, 120.0, 40.0), car(0x4000, ROLE_RACER, 3, 900.0, 150.0)]) }
}

/// the lines written, as text
fn run<F: FnMut(&mut Rec, &mut dyn FnMut(&[u8]))>(r: &mut Rec, mut f: F) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    {
        let mut out = |b: &[u8]| lines.push(String::from_utf8_lossy(b).into_owned());
        f(r, &mut out);
    }
    lines
}

fn tags(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| l.split_whitespace().nth(1).unwrap_or("").to_string()).collect()
}

/// steps at 144 Hz (7 ms) from `t0` for `ms`
fn steps(r: &mut Rec, w: &Fake, t0: u32, ms: u32) -> Vec<String> {
    run(r, |r, out| {
        let mut t = t0;
        while t < t0 + ms {
            r.step(t, w, out);
            t += 7;
        }
    })
}

#[test]
fn a_session_starts_with_a_header_and_writes_your_driving_twice_a_second_and_cars_once() {
    let (mut r, w) = (Rec::NEW, world());
    let l = run(&mut r, |r, out| r.start(5000, 42, "2026-11-26 23:00:00", out));
    assert_eq!(l.len(), 1);
    assert!(l[0].starts_with("0.000 HDR ") && l[0].contains("crdrive v42") && l[0].ends_with('\n'), "{}", l[0]);
    let l = steps(&mut r, &w, 5000, 3000);
    let t = tags(&l);
    assert_eq!(t.iter().filter(|x| *x == "YOU").count(), 6, "2 a second for 3 s: {t:?}");
    assert_eq!(t.iter().filter(|x| *x == "SEC").count(), 2, "at 1 s and 2 s (3 s is the next step): {t:?}");
    // the near cars, nearest first; the racer 900 m away is not in the snapshot; you are never a CAR
    let cars: Vec<&String> = l.iter().filter(|x| x.contains(" CAR ")).collect();
    assert_eq!(cars.len(), 4, "cop + traffic, twice");
    assert!(cars[0].contains("00002000 cop state 2/2") && cars[0].contains("50 m") && cars[0].contains("road 1/2"),
            "{}", cars[0]);
    assert!(cars[1].contains("00003000 traffic") && cars[1].contains("road 0/0") && cars[1].contains("above ground 0.0"));
    let y = l.iter().find(|x| x.contains(" YOU ")).unwrap();
    assert!(y.contains("88.0 km/h gear 3") && y.contains("wanted 0.00 bar 0") && y.contains("above ground 0.5"), "{y}");
    let s = l.iter().find(|x| x.contains(" SEC ")).unwrap();
    assert!(s.contains("worst 7 ms") && s.contains("hitches 0"), "{s}");
}

#[test]
fn a_slow_step_is_a_hitch_and_a_long_one_a_gap_that_restarts_the_timers() {
    let (mut r, w) = (Rec::NEW, world());
    run(&mut r, |r, out| r.start(0, 1, "-", out));
    let l = run(&mut r, |r, out| {
        r.step(7, &w, out);
        r.step(90, &w, out); // 83 ms
        r.step(97, &w, out);
        r.step(5000, &w, out); // a pause
    });
    assert!(l.iter().any(|x| x.contains("HITCH 83 ms")), "{l:?}");
    assert!(l.iter().any(|x| x.contains("GAP 4903 ms")), "{l:?}");
    assert!(!l.iter().any(|x| x.contains("HITCH 4903")), "a pause is not a hitch");
    // after the gap: your driving at once, the snapshot a second later
    assert!(l.last().unwrap().contains(" YOU "), "{l:?}");
}

#[test]
fn a_car_standing_5_s_is_stuck_once_with_its_ground_and_moved_when_it_goes() {
    let (mut r, w) = (Rec::NEW, world());
    run(&mut r, |r, out| r.start(0, 1, "-", out));
    w.cars.borrow_mut()[1].kmh = 0.5; // the cop stands
    let l = steps(&mut r, &w, 0, 8000);
    let stuck: Vec<&String> = l.iter().filter(|x| x.contains(" STUCK ")).collect();
    assert_eq!(stuck.len(), 1, "told once: {l:?}");
    assert!(stuck[0].contains("00002000 cop state 2/2 for 5 s at 50.0,10.0,0.0 above ground 0.0 road 1/2"), "{}", stuck[0]);
    w.cars.borrow_mut()[1].kmh = 30.0;
    let l = steps(&mut r, &w, 8000, 1500);
    assert!(l.iter().any(|x| x.contains("MOVED 00002000 cop after")), "{l:?}");
    // a racer WAITING at the start (state 1) is not stuck
    w.cars.borrow_mut()[3] = car(0x4000, ROLE_RACER, 1, 30.0, 0.0);
    let l = steps(&mut r, &w, 9500, 7000);
    assert!(!l.iter().any(|x| x.contains("STUCK 00004000")), "{l:?}");
}

#[test]
fn a_state_change_and_a_remembered_state_change_are_lines() {
    let (mut r, w) = (Rec::NEW, world());
    run(&mut r, |r, out| r.start(0, 1, "-", out));
    steps(&mut r, &w, 0, 1100);
    {
        let mut c = w.cars.borrow_mut();
        c[1].state = 4; // the cop starts a chase
        c[2].prev = 4; // a ghost: only the remembered state
    }
    let l = steps(&mut r, &w, 1100, 1000);
    assert!(l.iter().any(|x| x.contains("STATE 00002000 cop 2/2 -> cop 4/2")), "{l:?}");
    assert!(l.iter().any(|x| x.contains("STATE 00003000 traffic 2/2 -> traffic 2/4")), "{l:?}");
    // a wrecked cop becomes traffic
    w.cars.borrow_mut()[1].role = ROLE_TRAFFIC;
    let l = steps(&mut r, &w, 2100, 1000);
    assert!(l.iter().any(|x| x.contains("STATE 00002000") && x.contains("(was cop)")), "{l:?}");
}

#[test]
fn ai_decisions_are_lines_only_when_they_change_and_f9_marks_where_you_are() {
    let (mut r, w) = (Rec::NEW, world());
    run(&mut r, |r, out| r.start(0, 1, "-", out));
    let l = run(&mut r, |r, out| {
        r.ai(100, 0x3000, ROLE_TRAFFIC, 0, [1.0, 2.0, 3.0], 40.0, out); // nothing yet: no line
        r.ai(200, 0x3000, ROLE_TRAFFIC, 8 | (2 << 8), [1.0, 2.0, 3.0], 0.0, out); // holds, why 2
        r.ai(300, 0x3000, ROLE_TRAFFIC, 8 | (2 << 8), [1.0, 2.0, 3.0], 0.0, out); // same: no line
        r.ai(400, 0x3000, ROLE_TRAFFIC, 1, [1.0, 2.0, 3.0], 30.0, out); // dodges
    });
    assert_eq!(l.len(), 2, "{l:?}");
    assert!(l[0].contains("AI traffic 00003000 - -> H2") && l[1].contains("H2 -> D"), "{l:?}");
    let l = run(&mut r, |r, out| {
        let n = r.mark(500, &w, out);
        assert_eq!(n, 1);
    });
    assert!(l[0].starts_with("0.500 MARK #1 at 0.0,10.5,0.0"), "{l:?}");
    assert!(String::from_utf8_lossy(r.last_ev.text()).starts_with("MARK #1"), "the on-screen line holds it");
}

#[test]
fn a_clean_exit_is_the_last_line_and_nothing_is_written_before_a_start() {
    let (mut r, w) = (Rec::NEW, world());
    let l = run(&mut r, |r, out| {
        r.step(0, &w, out);
        r.event(0, "POL", format_args!("x"), out);
        r.exit(0, 0, out);
    });
    assert!(l.is_empty(), "off / not started: silent");
    run(&mut r, |r, out| r.start(0, 1, "-", out));
    let l = run(&mut r, |r, out| r.exit(61_250, 3, out));
    assert_eq!(l, vec!["61.250 EXIT clean (marks 0, hitches 0, lines dropped 3)\n".to_string()]);
}

#[test]
fn the_ring_keeps_lines_whole_across_the_wrap_and_drops_when_full() {
    let ring = Box::new(Ring::new());
    let line = [b'x'; 1000];
    let mut out = vec![0u8; RING];
    // fill and drain past the end several times: every byte comes back in order
    let mut total = 0usize;
    for k in 0..700 {
        let mut l = line;
        l[0] = (k % 251) as u8;
        assert!(ring.push(&l));
        if k % 3 == 2 {
            let n = ring.drain(&mut out);
            assert_eq!(n % 1000, 0);
            for c in out[..n].chunks(1000) {
                assert_eq!(c[0], (total % 251) as u8, "order");
                total += 1;
            }
        }
    }
    let n = ring.drain(&mut out);
    total += n / 1000;
    assert_eq!(total, 700);
    // full: the whole line or nothing
    while ring.push(&line) {}
    assert_eq!(ring.dropped.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert!(RING - ring.used() < 1000);
}

#[test]
fn a_long_line_is_cut_and_a_newline_inside_never_splits_a_record() {
    let mut l = Line::new();
    use std::fmt::Write;
    write!(l, "a\nb").unwrap();
    assert_eq!(l.text(), b"a b");
    for _ in 0..100 {
        write!(l, "0123456789").unwrap();
    }
    let d = l.done().to_vec();
    assert_eq!(d.len(), LINE);
    assert_eq!(*d.last().unwrap(), b'\n');
    assert_eq!(libm_sqrt(2500.0).round(), 50.0);
}

#[test]
fn floats_are_written_without_core_float_formatting() {
    let s = |x: f32, d: u8| format!("{}", F(x, d));
    assert_eq!(s(88.0, 1), "88.0");
    assert_eq!(s(0.456, 2), "0.46");
    assert_eq!(s(-12.34, 1), "-12.3");
    assert_eq!(s(-0.04, 1), "0.0", "no minus on a zero");
    assert_eq!(s(149.6, 0), "150");
    assert_eq!(s(3.0e9, 0), "big");
    assert_eq!(s(f32::MAX, 0), "big", "no player: distance unknown");
    assert_eq!(s(f32::NAN, 1), "nan");
    assert_eq!(s(1.0006, 3), "1.001"); // (1.0005 is 1.00049996 in f32: "1.000" is right)
    assert_eq!(format!("{}", P([-555.04, 12.0, 468.25])), "-555.0,12.0,468.3");
}

/// the game's small font: printable ASCII except '~' and '@' (the bytes that crashed the World Editor's text)
fn font(c: u8) -> bool {
    (0x20..0x7F).contains(&c) && c != b'~' && c != b'@'
}

fn hud(ev: &[u8], glyph: &dyn Fn(u8) -> bool) -> (Vec<u8>, [u8; HUD_CHARS + 1]) {
    let mut out = [0xAAu8; HUD_CHARS + 1];
    let n = hud_text(ev, glyph, &mut out);
    (out[..n].to_vec(), out)
}

#[test]
fn the_on_screen_line_is_the_last_event_and_never_hands_the_game_a_byte_without_a_glyph() {
    // the very last event, as the recorder keeps it
    let mut r = Rec::default();
    let mut sink = |_: &[u8]| {};
    r.start(1000, 2, "2026-11-26", &mut sink);
    r.event(2000, "POL", format_args!("chase cop 2a3b4c48 -> racer 2a3b5980"), &mut sink);
    r.event(2500, "AI", format_args!("racer 2a3b5980 - -> D  88 km/h at 1.0,2.0,3.0"), &mut sink);
    let (t, raw) = hud(r.last_ev.text(), &font);
    assert_eq!(t, b"REC  AI racer 2a3b5980 - -> D  88 km/h at 1.0,2.0,3.0".to_vec());
    assert_eq!(raw[t.len()], 0, "0-terminated for the game's draw");

    // nothing yet
    assert_eq!(hud(b"", &font).0, b"REC  on".to_vec());

    // bytes the font lacks: '~' '@', a newline, a tab, UTF-8, DEL -> '-'
    let (t, _) = hud(b"a~b@c\nd\te\xc3\xa9f\x7f", &font);
    assert_eq!(t, b"REC  a-b-c-d-e--f-".to_vec());
    assert!(t.iter().all(|&c| c == b' ' || font(c)));
    // a font without '-' too: a blank instead
    let no_dash = |c: u8| font(c) && c != b'-';
    assert_eq!(hud(b"x~y", &no_dash).0, b"REC  x y".to_vec());
    // a font with no glyphs at all: only blanks reach the game
    assert!(hud(b"anything", &|_| false).0.iter().all(|&c| c == b' '));

    // long: cut at HUD_CHARS, still 0-terminated inside the buffer
    let long = [b'x'; 400];
    let (t, raw) = hud(&long, &font);
    assert_eq!(t.len(), HUD_CHARS);
    assert_eq!(raw[HUD_CHARS], 0);
}

#[test]
fn the_on_screen_line_sits_right_under_the_overlays_last_line() {
    // 17 overlay lines (FPS .. Active objects) + 3 with a player car (wheels, EngineForce, BrakingForce): rows 0..19
    assert_eq!(hud_row(true), 20.0);
    assert_eq!(hud_row(false), 17.0);
}
