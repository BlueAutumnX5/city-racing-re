//! Checked PE32 image access shared by City Racing executable diagnostics and patchers.

use std::fs;
use std::io;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub virtual_address: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
}

#[derive(Clone, Debug)]
pub struct PeImage {
    pub data: Vec<u8>,
    pub image_base: u32,
    pub sections: Vec<Section>,
}

impl PeImage {
    pub fn read(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::parse(fs::read(path)?)
    }

    pub fn parse(data: Vec<u8>) -> io::Result<Self> {
        if data.get(..2) != Some(b"MZ") {
            return Err(invalid("missing DOS MZ signature"));
        }
        let pe = read_u32(&data, 0x3c)? as usize;
        if data.get(pe..pe.saturating_add(4)) != Some(b"PE\0\0") {
            return Err(invalid("missing PE signature"));
        }
        let section_count = read_u16(&data, pe + 6)? as usize;
        let optional_size = read_u16(&data, pe + 20)? as usize;
        let optional = pe
            .checked_add(24)
            .ok_or_else(|| invalid("PE header overflow"))?;
        if optional_size < 32 {
            return Err(invalid("truncated PE32 optional header"));
        }
        if read_u16(&data, optional)? != 0x10b {
            return Err(invalid("expected a 32-bit PE32 optional header"));
        }
        let image_base = read_u32(&data, optional + 28)?;
        let section_table = optional
            .checked_add(optional_size)
            .ok_or_else(|| invalid("section table overflow"))?;
        let section_table_end = section_table
            .checked_add(
                section_count
                    .checked_mul(40)
                    .ok_or_else(|| invalid("section count overflow"))?,
            )
            .ok_or_else(|| invalid("section table overflow"))?;
        if section_table_end > data.len() {
            return Err(invalid("truncated PE section table"));
        }
        let mut sections = Vec::with_capacity(section_count);
        for i in 0..section_count {
            let off = section_table + i * 40;
            let name_bytes = &data[off..off + 8];
            let name_end = name_bytes
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(name_bytes.len());
            let name = String::from_utf8_lossy(&name_bytes[..name_end]).into_owned();
            let section = Section {
                name,
                virtual_size: read_u32(&data, off + 8)?,
                virtual_address: read_u32(&data, off + 12)?,
                raw_size: read_u32(&data, off + 16)?,
                raw_offset: read_u32(&data, off + 20)?,
            };
            section
                .virtual_address
                .checked_add(section.virtual_size.max(section.raw_size))
                .ok_or_else(|| {
                    invalid(format!(
                        "virtual range overflow in section {}",
                        section.name
                    ))
                })?;
            let raw_end = section
                .raw_offset
                .checked_add(section.raw_size)
                .ok_or_else(|| {
                    invalid(format!("file range overflow in section {}", section.name))
                })?;
            if raw_end as usize > data.len() {
                return Err(invalid(format!(
                    "section {} extends beyond the PE file",
                    section.name
                )));
            }
            sections.push(section);
        }
        Ok(Self {
            data,
            image_base,
            sections,
        })
    }

    /// Convert a loaded virtual address into a file offset using the PE section table.
    /// The whole requested range must exist in the section's raw data and file bytes.
    pub fn va_to_raw(&self, va: u32, len: usize) -> io::Result<usize> {
        let rva = va
            .checked_sub(self.image_base)
            .ok_or_else(|| invalid(format!("VA {va:#x} is below the PE image base")))?;
        let len_u32 = u32::try_from(len).map_err(|_| invalid("requested range too large"))?;
        for section in &self.sections {
            let extent = section.virtual_size.max(section.raw_size);
            let Some(end) = rva.checked_add(len_u32) else {
                return Err(invalid("requested VA range overflow"));
            };
            if rva >= section.virtual_address && end <= section.virtual_address + extent {
                let delta = rva - section.virtual_address;
                let raw_end = delta
                    .checked_add(len_u32)
                    .ok_or_else(|| invalid("raw range overflow"))?;
                if raw_end > section.raw_size {
                    return Err(invalid(format!(
                        "VA {va:#x} maps beyond raw data in section {}",
                        section.name
                    )));
                }
                let raw = (section.raw_offset as usize)
                    .checked_add(delta as usize)
                    .ok_or_else(|| invalid("file offset overflow"))?;
                if raw
                    .checked_add(len)
                    .map_or(true, |end| end > self.data.len())
                {
                    return Err(invalid(format!("VA {va:#x} maps beyond the PE file")));
                }
                return Ok(raw);
            }
        }
        Err(invalid(format!("VA {va:#x} is outside PE sections")))
    }

    pub fn read_va(&self, va: u32, len: usize) -> io::Result<&[u8]> {
        let off = self.va_to_raw(va, len)?;
        Ok(&self.data[off..off + len])
    }

    /// Apply a patch only when the current bytes exactly match the expected original.
    pub fn patch_va(&mut self, va: u32, expected: &[u8], replacement: &[u8]) -> io::Result<()> {
        if expected.len() != replacement.len() {
            return Err(invalid("expected and replacement patch lengths differ"));
        }
        let off = self.va_to_raw(va, expected.len())?;
        if &self.data[off..off + expected.len()] != expected {
            return Err(invalid(format!(
                "original bytes do not match at VA {va:#x}"
            )));
        }
        self.data[off..off + replacement.len()].copy_from_slice(replacement);
        Ok(())
    }
}

fn read_u16(data: &[u8], off: usize) -> io::Result<u16> {
    let bytes = data
        .get(
            off..off
                .checked_add(2)
                .ok_or_else(|| invalid("offset overflow"))?,
        )
        .ok_or_else(|| invalid("truncated PE field"))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], off: usize) -> io::Result<u32> {
    let bytes = data
        .get(
            off..off
                .checked_add(4)
                .ok_or_else(|| invalid("offset overflow"))?,
        )
        .ok_or_else(|| invalid("truncated PE field"))?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
