//! The .hdr index of a .pak archive: [name XOR 0x80][0][u32 size][u32 offset]... then a u32 count. Payloads are not
//! compressed, so a file of unchanged size can be rewritten in place inside the .pak.

pub fn find(hdr: &[u8], name: &str) -> Option<(u32, u32)> {
    let want: Vec<u8> = name.bytes().map(|c| c.to_ascii_lowercase()).collect();
    let mut i = 0;
    while i < hdr.len() {
        let end = i + hdr[i..].iter().position(|&b| b == 0)?;
        if end + 9 > hdr.len() {
            return None;
        }
        let size = u32::from_le_bytes(hdr[end + 1..end + 5].try_into().ok()?);
        let off = u32::from_le_bytes(hdr[end + 5..end + 9].try_into().ok()?);
        let same = end - i == want.len()
            && hdr[i..end].iter().zip(&want).all(|(&a, &b)| {
                let c = (a ^ 0x80).to_ascii_lowercase();
                c == b || (c == b'\\' && b == b'/')
            });
        if same {
            return Some((size, off));
        }
        i = end + 9;
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub name: Vec<u8>,
    pub size: u32,
    pub off: u32,
}

/// the whole index, names decoded
pub fn index(hdr: &[u8]) -> Vec<Rec> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 < hdr.len() {
        let Some(n) = hdr[i..].iter().position(|&b| b == 0) else { break };
        let end = i + n;
        if end + 9 > hdr.len() {
            break;
        }
        out.push(Rec {
            name: hdr[i..end].iter().map(|b| b ^ 0x80).collect(),
            size: u32::from_le_bytes([hdr[end + 1], hdr[end + 2], hdr[end + 3], hdr[end + 4]]),
            off: u32::from_le_bytes([hdr[end + 5], hdr[end + 6], hdr[end + 7], hdr[end + 8]]),
        });
        i = end + 9;
    }
    out
}

pub fn build(list: &[Rec]) -> Vec<u8> {
    let mut v = Vec::new();
    for r in list {
        v.extend(r.name.iter().map(|b| b ^ 0x80));
        v.push(0);
        v.extend_from_slice(&r.size.to_le_bytes());
        v.extend_from_slice(&r.off.to_le_bytes());
    }
    v.extend_from_slice(&(list.len() as u32).to_le_bytes());
    v
}

/// point a name at new bytes. A new name goes where the shipped index would have it: sorted, ignoring case.
pub fn put(list: &mut Vec<Rec>, name: &str, size: u32, off: u32) {
    let key = name.to_ascii_lowercase().into_bytes();
    let of = |r: &Rec| r.name.to_ascii_lowercase();
    match list.binary_search_by(|r| of(r).cmp(&key)) {
        Ok(i) => {
            list[i].size = size;
            list[i].off = off;
        }
        Err(i) => list.insert(i, Rec { name: name.as_bytes().to_vec(), size, off }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size: u32, off: u32) -> Vec<u8> {
        let mut v: Vec<u8> = name.bytes().map(|c| c ^ 0x80).collect();
        v.push(0);
        v.extend_from_slice(&size.to_le_bytes());
        v.extend_from_slice(&off.to_le_bytes());
        v
    }

    #[test]
    fn finds_entries_in_any_case() {
        let mut h = entry("Data/A.dat", 5, 0);
        h.extend(entry("Data/Landscape/GlobalRoute.dat", 77, 5));
        h.extend_from_slice(&2u32.to_le_bytes());
        assert_eq!(find(&h, "data/landscape/globalroute.dat"), Some((77, 5)));
        assert_eq!(find(&h, "Data/A.dat"), Some((5, 0)));
        assert_eq!(find(&h, "Data/B.dat"), None);
    }

    #[test]
    fn the_index_rebuilds_byte_for_byte_and_new_names_stay_sorted() {
        let Ok(h) = std::fs::read(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data\Objects.hdr") else { return };
        let mut v = index(&h);
        assert_eq!(v.len(), 284);
        assert_eq!(build(&v), h);
        let was = v.iter().position(|r| r.name == b"Data/Landscape/01_08/StaticObjects.obj").unwrap();
        put(&mut v, "Data/Landscape/01_08/StaticObjects.obj", 9, 800_000);
        assert_eq!(v.len(), 284);
        assert_eq!((v[was].size, v[was].off), (9, 800_000));
        put(&mut v, "Data/Landscape/00_00/StaticObjects.obj", 5, 800_009);
        assert_eq!(v.len(), 285);
        assert!(v.windows(2).all(|w| w[0].name.to_ascii_lowercase() < w[1].name.to_ascii_lowercase()));
        let rebuilt = build(&v);
        assert_eq!(find(&rebuilt, "Data/Landscape/00_00/StaticObjects.obj"), Some((5, 800_009)));
        assert_eq!(u32::from_le_bytes(rebuilt[rebuilt.len() - 4..].try_into().unwrap()), 285);
    }

    #[test]
    fn the_real_archive_holds_the_route_files_at_the_right_size() {
        let Ok(h) = std::fs::read(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data\World.hdr") else { return };
        assert_eq!(find(&h, "Data/Landscape/GlobalRoute.dat").map(|e| e.0), Some(17_280_000));
        assert_eq!(find(&h, "Data/Landscape/WayPointsMap.dat").map(|e| e.0), Some(360_000));
    }
}
