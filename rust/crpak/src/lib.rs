//! Shared City Racing `.hdr` / `.pak` archive operations.
//!
//! The header stores XOR-0x80 names terminated by NUL, followed by little-endian
//! size and offset words. A final little-endian word stores the number of records.
//! Payload bytes are concatenated without compression or padding.

use std::fs;
use std::io;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    /// Archive path bytes after XOR-0x80 decoding. Game archives use Latin-1 names.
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

/// Decode every complete record, stopping at the count word or malformed data.
pub fn index(hdr: &[u8]) -> Vec<Rec> {
    read_index_bytes(hdr).0
}

/// Decode records and the trailing count using the archive tool's historical rules.
pub fn read_index_bytes(hdr: &[u8]) -> (Vec<Rec>, Option<u32>) {
    let mut entries = Vec::new();
    let mut i = 0;
    loop {
        let Some(nul) = hdr[i..].iter().position(|&b| b == 0) else {
            break;
        };
        let end = i + nul;
        if end + 9 > hdr.len() {
            break;
        }
        entries.push(Rec {
            name: hdr[i..end].iter().map(|b| b ^ 0x80).collect(),
            size: u32::from_le_bytes(hdr[end + 1..end + 5].try_into().unwrap()),
            off: u32::from_le_bytes(hdr[end + 5..end + 9].try_into().unwrap()),
        });
        i = end + 9;
    }
    let rest = &hdr[i..];
    let stored_count = if rest.len() == 4 {
        Some(u32::from_le_bytes(rest.try_into().unwrap()))
    } else {
        None
    };
    (entries, stored_count)
}

/// Read an index file and return its entries plus the stored count, if validly present.
pub fn read_index(path: impl AsRef<Path>) -> io::Result<(Vec<Rec>, Option<u32>)> {
    let bytes = fs::read(path)?;
    Ok(read_index_bytes(&bytes))
}

/// Encode records and derive the trailing count from the supplied entries.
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

/// XOR-0x80 obfuscation used by index names and `Objects.pak` object payloads.
pub fn xor80(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|b| b ^ 0x80).collect()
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

/// Read an archive pair and extract the indexed payloads in index order.
pub fn load_archive(
    data_dir: impl AsRef<Path>,
    archive: &str,
) -> io::Result<(Vec<Rec>, Option<u32>, Vec<Vec<u8>>, Vec<u8>)> {
    let data_dir = data_dir.as_ref();
    let (entries, stored_count) = read_index(data_dir.join(format!("{archive}.hdr")))?;
    let blob = fs::read(data_dir.join(format!("{archive}.pak")))?;
    let mut payloads = Vec::with_capacity(entries.len());
    for entry in &entries {
        let start = entry.off as usize;
        let end = start.checked_add(entry.size as usize).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "archive entry range overflow")
        })?;
        let payload = blob.get(start..end).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("entry {} lies outside {archive}.pak", latin1(&entry.name)),
            )
        })?;
        payloads.push(payload.to_vec());
    }
    Ok((entries, stored_count, payloads, blob))
}

/// Rebuild an archive pair, assigning tightly packed sequential offsets.
pub fn build_archive(names: &[String], payloads: &[Vec<u8>]) -> io::Result<(Vec<u8>, Vec<u8>)> {
    if names.len() != payloads.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "archive names and payloads must have the same length",
        ));
    }
    let mut entries = Vec::with_capacity(names.len());
    let mut pak = Vec::new();
    let mut offset: u32 = 0;
    for (name, payload) in names.iter().zip(payloads) {
        let name = encode_latin1(name)?;
        if name.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "archive names cannot contain NUL bytes",
            ));
        }
        let size = u32::try_from(payload.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "archive entry exceeds 4 GiB")
        })?;
        entries.push(Rec {
            name,
            size,
            off: offset,
        });
        offset = offset
            .checked_add(size)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "archive exceeds 4 GiB"))?;
        pak.extend_from_slice(payload);
    }
    Ok((build(&entries), pak))
}

/// Convert decoded archive name bytes to the same Unicode mapping as Python's Latin-1 codec.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn encode_latin1(name: &str) -> io::Result<Vec<u8>> {
    name.chars()
        .map(|c| {
            u8::try_from(c as u32).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("archive name contains non-Latin-1 character {c:?}"),
                )
            })
        })
        .collect()
}
