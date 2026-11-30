//! Shared City Racing .hdr/.pak index routines.
//!
//! Index records contain an XOR-0x80 name, a NUL byte, then little-endian size and
//! offset u32 values. A little-endian u32 entry count follows the final record.

#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub name: Vec<u8>,
    pub size: u32,
    pub off: u32,
}

/// Find a case-insensitive archive path. Both slash styles are treated as equivalent.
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

/// Decode every complete record, stopping at the trailing entry-count word or malformed data.
pub fn index(hdr: &[u8]) -> Vec<Rec> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 < hdr.len() {
        let Some(n) = hdr[i..].iter().position(|&b| b == 0) else {
            break;
        };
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

/// Encode an index and derive the trailing count from the supplied records.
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

/// Point a name at new bytes, inserting new names in case-insensitive sorted order.
pub fn put(list: &mut Vec<Rec>, name: &str, size: u32, off: u32) {
    let key = name.to_ascii_lowercase().into_bytes();
    let of = |r: &Rec| r.name.to_ascii_lowercase();
    match list.binary_search_by(|r| of(r).cmp(&key)) {
        Ok(i) => {
            list[i].size = size;
            list[i].off = off;
        }
        Err(i) => list.insert(
            i,
            Rec {
                name: name.as_bytes().to_vec(),
                size,
                off,
            },
        ),
    }
}
