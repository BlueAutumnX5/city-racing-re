//! StaticObjects.obj, one per 120 m part of the map. The game's reader (0x00429470) is FIXED WIDTH: a 32 character label,
//! then exactly 8 characters of X, 1 skipped, exactly 8 of Y, 1 skipped, the rest of the line is Z; the same for the
//! orientation, which is a look-at point (position + forward x 100). A `////` line ends the list, so nothing after it loads.

pub const RULE: &str = "///////////////////////////////////////////////////////////";
const TITLE: &str = "// Static objects list                                   //";
const L_NAME: &str = "Object file name:               ";
const L_POS: &str = "Object position:                ";
const L_LOOK: &str = "Object orientation:             ";
/// the fourth line of a block: blank in every shipped file and ignored by the stock loader (read at 0x0042968e, then dropped).
/// The `objup` extra reads this one, so an object can roll.
pub const L_UP: &str = "Object up direction:            ";
const FIRST: usize = 32;
const EOL: &str = "\r\n";

pub const PART_M: f32 = 120.0;
pub const PARTS: i32 = 20;
const WORLD: f32 = 1200.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub pos: [f32; 3],
    pub look: [f32; 3],
    /// the object's three lines exactly as the file had them, kept until the object is edited
    pub raw: Option<String>,
    /// its own up direction when it is rolled; None = the game's (0, 1, 0), written as the blank fourth line
    pub up: Option<[f32; 3]>,
}

/// exactly the 8 characters the reader takes
pub fn n8(v: f32) -> String {
    let mut s = format!("{v:.6}");
    s.truncate(8);
    s
}

fn triple(l: &str) -> [f32; 3] {
    let at = |a: usize, b: usize| l.get(a..b.min(l.len())).and_then(|s| s.trim().parse().ok()).unwrap_or(0.0);
    [at(FIRST, FIRST + 8), at(FIRST + 9, FIRST + 17), at(FIRST + 18, l.len())]
}

fn nums(v: [f32; 3]) -> String {
    format!("{},{},{}", n8(v[0]), n8(v[1]), n8(v[2]))
}

pub fn parse(text: &[u8]) -> Vec<Entry> {
    let s: String = text.iter().map(|&b| b as char).collect(); // one byte, one char: names stay byte exact
    let lines: Vec<&str> = s.split(EOL).collect();
    let mut out = Vec::new();
    let mut i = 3;
    while i + 2 < lines.len() && !lines[i].starts_with("////") {
        let (a, b, c) = (lines[i], lines[i + 1], lines[i + 2]);
        let up = lines.get(i + 3).filter(|l| l.starts_with(L_UP.trim_end())).map(|l| triple(l));
        out.push(Entry {
            name: a.get(FIRST..).unwrap_or("").to_string(),
            pos: triple(b),
            look: triple(c),
            raw: Some(format!("{a}{EOL}{b}{EOL}{c}{EOL}")),
            up,
        });
        i += 4;
    }
    out
}

pub fn write(list: &[Entry]) -> Vec<u8> {
    let mut s = format!("{RULE}{EOL}{TITLE}{EOL}{RULE}{EOL}");
    for e in list {
        match &e.raw {
            Some(r) => s += r,
            None => {
                s += &format!("{L_NAME}{}{EOL}{L_POS}{}{EOL}{L_LOOK}{}{EOL}", e.name, nums(e.pos), nums(e.look));
            }
        }
        if let Some(u) = e.up {
            s += &format!("{L_UP}{}", nums(u));
        }
        s += EOL;
    }
    s += RULE;
    s += EOL;
    s.chars().map(|c| c as u8).collect()
}

/// the part a world point falls in
pub fn part_of(x: f32, z: f32) -> (i32, i32) {
    let xx = ((x + WORLD) / PART_M).floor() as i32;
    let zz = ((WORLD - z) / PART_M).floor() as i32;
    (xx.clamp(0, PARTS - 1), zz.clamp(0, PARTS - 1))
}

pub fn part_file(xx: i32, zz: i32) -> String {
    format!("Data/Landscape/{xx:02}_{zz:02}/StaticObjects.obj")
}

/// the look-at point after turning an object about its vertical axis
pub fn turned(pos: [f32; 3], look: [f32; 3], degrees: f32) -> [f32; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    let (dx, dz) = (look[0] - pos[0], look[2] - pos[2]);
    [pos[0] + dx * c + dz * s, look[1], pos[2] - dx * s + dz * c]
}

/// compass-style heading of an object in degrees, 0 = +Z
pub fn heading(pos: [f32; 3], look: [f32; 3]) -> f32 {
    (look[0] - pos[0]).atan2(look[2] - pos[2]).to_degrees().rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak;

    const DATA: &str = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data";

    fn entry(name: &str, pos: [f32; 3], look: [f32; 3]) -> Entry {
        Entry { name: name.into(), pos, look, raw: None, up: None }
    }

    #[test]
    fn an_up_line_is_written_only_when_an_object_rolls_and_reads_back() {
        let mut e = entry("Data/Static/JumpSites/01/Main01.obj", [10.0, 20.0, 30.0], [10.0, 20.0, 130.0]);
        let plain = write(core::slice::from_ref(&e));
        e.up = Some([0.5, 0.866025, 0.0]);
        let rolled = write(core::slice::from_ref(&e));
        let t = String::from_utf8(rolled.clone()).unwrap();
        assert!(t.contains("Object up direction:            0.500000,0.866025,0.000000\r\n"), "{t}");
        // the same file with the blank line filled: one line, nothing else moves
        assert_eq!(rolled.len(), plain.len() + 32 + 26);
        let back = parse(&rolled);
        assert_eq!(back.len(), 1);
        let u = back[0].up.unwrap();
        assert!((u[0] - 0.5).abs() < 1e-4 && (u[1] - 0.866025).abs() < 1e-4 && u[2].abs() < 1e-6);
        assert_eq!(parse(&plain)[0].up, None);
        // an object read with its up line keeps it when it is written again unedited
        assert_eq!(write(&back), rolled);
    }

    #[test]
    fn numbers_are_always_exactly_eight_characters() {
        for v in [0.0, -0.0, 5.0, -5.25, 17.47723, 225.0, -640.0, 1011.2, -1011.2, -1199.999, 80.0] {
            let s = n8(v);
            assert_eq!(s.len(), 8, "{s}");
            assert!((s.parse::<f32>().unwrap() - v).abs() < 0.01, "{s}");
        }
    }

    #[test]
    fn a_written_object_reads_back_where_it_was_put() {
        let e = entry("Data/Static/Decors/Lamps/Main01.obj", [-640.25, 16.0, -1100.5], [-640.25, 16.0, -1000.5]);
        let back = parse(&write(core::slice::from_ref(&e)));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, e.name);
        for k in 0..3 {
            assert!((back[0].pos[k] - e.pos[k]).abs() < 0.01);
            assert!((back[0].look[k] - e.look[k]).abs() < 0.01);
        }
    }

    #[test]
    fn the_list_ends_with_the_rule_after_every_object() {
        let t = write(&[entry("a", [1.0; 3], [2.0; 3])]);
        assert!(t.ends_with(format!("\r\n\r\n{RULE}\r\n").as_bytes()));
        assert_eq!(parse(&write(&[])).len(), 0);
    }

    #[test]
    fn parts_match_the_folders() {
        assert_eq!(part_of(-1200.0, 1199.0), (0, 0));
        assert_eq!(part_of(-1011.2, 1039.4), (1, 1));
        assert_eq!(part_of(0.0, 0.5), (10, 9));
        assert_eq!(part_of(1199.0, -1199.0), (19, 19));
        assert_eq!(part_file(1, 8), "Data/Landscape/01_08/StaticObjects.obj");
    }

    #[test]
    fn turning_keeps_the_distance_and_the_height() {
        let (p, l) = ([10.0, 5.0, 20.0], [10.0, 7.0, 120.0]);
        let t = turned(p, l, 90.0);
        assert!((t[0] - 110.0).abs() < 1e-3 && (t[2] - 20.0).abs() < 1e-3, "{t:?}");
        assert_eq!(t[1], 7.0);
        assert!((heading(p, t) - 90.0).abs() < 1e-3);
        let back = turned(p, t, -90.0);
        assert!((back[0] - l[0]).abs() < 1e-3 && (back[2] - l[2]).abs() < 1e-3);
    }

    #[test]
    fn every_real_file_survives_a_round_trip_byte_for_byte() {
        let (Ok(h), Ok(p)) = (std::fs::read(format!(r"{DATA}\Objects.hdr")), std::fs::read(format!(r"{DATA}\Objects.pak"))) else { return };
        let (mut files, mut objects) = (0, 0);
        for r in pak::index(&h) {
            if !r.name.to_ascii_lowercase().ends_with(b"staticobjects.obj") {
                continue;
            }
            let t: Vec<u8> = p[r.off as usize..(r.off + r.size) as usize].iter().map(|b| b ^ 0x80).collect();
            let list = parse(&t);
            objects += list.len();
            files += 1;
            assert_eq!(write(&list), t);
            // and a rewrite of every number lands within a centimetre of the shipped one
            let again: Vec<Entry> = list.iter().map(|e| Entry { raw: None, ..e.clone() }).collect();
            for (a, b) in parse(&write(&again)).iter().zip(&list) {
                assert_eq!(a.name, b.name);
                for k in 0..3 {
                    assert!((a.pos[k] - b.pos[k]).abs() < 0.011, "{:?} {:?}", a.pos, b.pos);
                    assert!((a.look[k] - b.look[k]).abs() < 0.011);
                }
            }
        }
        assert_eq!((files, objects), (167, 2882));
    }
}
