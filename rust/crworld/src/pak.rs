//! World Editor access to the shared City Racing archive-index implementation.

pub use crpak::{build, find, index, put, Rec};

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
