//! Read-only vehicle roster parsing shared by the Rust Car Tuner tools.

use crpak::{build_archive, latin1, load_archive, xor80};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

pub const TUNABLES: [&str; 13] = [
    "Base Health",
    "Base Weight (kg)",
    "Base Engine Force",
    "Base Acceleration",
    "Base Steering",
    "Front Tyre Driving",
    "Rear  Tyre Driving",
    "Front Tyre Friction",
    "Rear  Tyre Friction",
    "Front Tyre Rolling",
    "Rear  Tyre Rolling",
    "Suspension Stiffness",
    "Suspension Damping",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vehicle {
    pub archive_name: String,
    pub model: String,
    pub values: Vec<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldChange {
    pub archive_name: String,
    pub model: String,
    pub field: String,
    pub old: Option<String>,
    pub new: String,
}

#[derive(Clone, Debug)]
pub struct BuiltPreset {
    pub changes: Vec<FieldChange>,
    pub names: Vec<String>,
    pub payloads: Vec<Vec<u8>>,
    pub hdr: Vec<u8>,
    pub pak: Vec<u8>,
}

/// Apply preset values to an archive in memory and rebuild its sequential .hdr/.pak pair.
/// The source files are never changed.
pub fn build_preset(
    data_dir: impl AsRef<Path>,
    fields: &[(&str, &str)],
    cars: &str,
) -> io::Result<BuiltPreset> {
    let (entries, _, mut payloads, _) = load_archive(data_dir, "Objects")?;
    let names: Vec<String> = entries.iter().map(|entry| latin1(&entry.name)).collect();
    let mut changes = Vec::new();
    for (name, payload) in names.iter().zip(payloads.iter_mut()) {
        if !selected(name, cars) {
            continue;
        }
        let plain = xor80(payload);
        let mut edited = plain.clone();
        for (field, new) in fields {
            match replace_field(&mut edited, field.as_bytes(), new.as_bytes()) {
                Some(Some(old)) => changes.push(FieldChange {
                    archive_name: name.clone(),
                    model: model_name(&latin1(&plain)),
                    field: (*field).to_string(),
                    old: Some(latin1(&old)),
                    new: (*new).to_string(),
                }),
                Some(None) => changes.push(FieldChange {
                    archive_name: name.clone(),
                    model: model_name(&latin1(&plain)),
                    field: (*field).to_string(),
                    old: None,
                    new: (*new).to_string(),
                }),
                None => {}
            }
        }
        if edited != plain {
            *payload = xor80(&edited);
        }
    }
    let (hdr, pak) = build_archive(&names, &payloads)?;
    Ok(BuiltPreset {
        changes,
        names,
        payloads,
        hdr,
        pak,
    })
}

/// Apply the Car Tuner's per-cell edits to an archive in memory.
///
/// `overrides` maps exact archive member names to tunable field/value pairs.
/// Values are trimmed; blank cells leave the factory value untouched, matching
/// the existing Python Car Tuner. Unknown cars, unsupported fields, and fields
/// absent from a car payload are ignored. Source files are never changed.
pub fn build_overrides(
    data_dir: impl AsRef<Path>,
    overrides: &BTreeMap<String, BTreeMap<String, String>>,
) -> io::Result<BuiltPreset> {
    let (entries, _, mut payloads, _) = load_archive(data_dir, "Objects")?;
    let names: Vec<String> = entries.iter().map(|entry| latin1(&entry.name)).collect();
    let mut changes = Vec::new();
    for (name, payload) in names.iter().zip(payloads.iter_mut()) {
        let Some(car_overrides) = overrides.get(name) else {
            continue;
        };
        if !is_vehicle(name) {
            continue;
        }
        let plain = xor80(payload);
        let mut edited = plain.clone();
        let model = model_name(&latin1(&plain));
        for field in TUNABLES {
            let Some(value) = car_overrides.get(field) else {
                continue;
            };
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            if let Some(Some(old)) = replace_field(&mut edited, field.as_bytes(), value.as_bytes())
            {
                changes.push(FieldChange {
                    archive_name: name.clone(),
                    model: model.clone(),
                    field: field.to_string(),
                    old: Some(latin1(&old)),
                    new: value.to_string(),
                });
            }
        }
        if edited != plain {
            *payload = xor80(&edited);
        }
    }
    let (hdr, pak) = build_archive(&names, &payloads)?;
    Ok(BuiltPreset {
        changes,
        names,
        payloads,
        hdr,
        pak,
    })
}

/// Overlay the World Editor's object-layer files onto a rebuilt Objects archive.
pub fn overlay_object_layer(
    names: &mut Vec<String>,
    payloads: &mut Vec<Vec<u8>>,
    layer_dir: impl AsRef<Path>,
) -> io::Result<()> {
    let layer_dir = layer_dir.as_ref();
    if !layer_dir.is_dir() {
        return Ok(());
    }
    let mut files: Vec<_> = std::fs::read_dir(layer_dir)?.collect::<Result<_, _>>()?;
    files.sort_by_key(|entry| entry.file_name());
    for entry in files {
        if !entry.file_type()?.is_file() {
            continue;
        }
        let file = entry.file_name().to_string_lossy().into_owned();
        let name = layer_archive_name(&file);
        let payload = xor80(&std::fs::read(entry.path())?);
        if let Some(index) = names.iter().position(|n| n == &name) {
            payloads[index] = payload;
        } else {
            names.push(name);
            payloads.push(payload);
        }
    }
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by_key(|&i| names[i].to_lowercase());
    let old_names = std::mem::take(names);
    let old_payloads = std::mem::take(payloads);
    for i in order {
        names.push(old_names[i].clone());
        payloads.push(old_payloads[i].clone());
    }
    Ok(())
}

fn layer_archive_name(file: &str) -> String {
    if let Some(name) = file.strip_prefix("custom__") {
        format!("Data/Static/Custom/{name}")
    } else if let Some(name) = file.strip_prefix("bridge__") {
        format!("Data/Static/Bridges/Custom/{name}")
    } else {
        let stem = file.strip_suffix(".obj").unwrap_or(file);
        format!("Data/Landscape/{stem}/StaticObjects.obj")
    }
}

fn selected(name: &str, spec: &str) -> bool {
    if !is_vehicle(name) {
        return false;
    }
    let rest = name.strip_prefix("Data/Vehicles/").unwrap_or(name);
    let (number, kind) = rest.split_once('/').unwrap_or(("", ""));
    match spec {
        "all" => true,
        "players" => kind == "Main.obj",
        _ => spec.split(',').any(|item| {
            item.trim()
                .parse::<u8>()
                .ok()
                .is_some_and(|n| format!("{n:02}") == number)
        }),
    }
}

/// Returns `None` when unchanged, `Some(None)` when absent/empty, and `Some(Some(old))`
/// when a value was changed.
fn replace_field(text: &mut Vec<u8>, field: &[u8], new: &[u8]) -> Option<Option<Vec<u8>>> {
    let mut start = 0;
    while start < text.len() {
        let end = text[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map(|n| start + n)
            .unwrap_or(text.len());
        let line_end = if end > start && text[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        if text[start..line_end].starts_with(field) && text.get(start + field.len()) == Some(&b':')
        {
            let mut value_start = start + field.len() + 1;
            while value_start < line_end && matches!(text[value_start], b' ' | b'\t') {
                value_start += 1;
            }
            let mut value_end = value_start;
            while value_end < line_end && !text[value_end].is_ascii_whitespace() {
                value_end += 1;
            }
            if value_start == value_end {
                return Some(None);
            }
            let old = text[value_start..value_end].to_vec();
            if old == new {
                return None;
            }
            text.splice(value_start..value_end, new.iter().copied());
            return Some(Some(old));
        }
        start = if end < text.len() {
            end + 1
        } else {
            text.len()
        };
    }
    Some(None)
}

/// Read the vehicle records from an Objects archive.
pub fn read_roster(data_dir: impl AsRef<Path>) -> io::Result<Vec<Vehicle>> {
    let (entries, _, payloads, _blob) = load_archive(data_dir, "Objects")?;
    let mut vehicles = Vec::new();
    for (entry, payload) in entries.iter().zip(payloads) {
        let name = latin1(&entry.name);
        if !is_vehicle(&name) {
            continue;
        }
        let plain = xor80(&payload);
        let text = latin1(&plain);
        let values = TUNABLES
            .iter()
            .map(|field| field_value(&text, field))
            .collect();
        vehicles.push(Vehicle {
            archive_name: name,
            model: model_name(&text),
            values,
        });
    }
    Ok(vehicles)
}

pub fn is_vehicle(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("Data/Vehicles/") else {
        return false;
    };
    let Some((number, file)) = rest.split_once('/') else {
        return false;
    };
    number.len() == 2
        && number.bytes().all(|b| b.is_ascii_digit())
        && matches!(file, "Main.obj" | "Police.obj")
}

/// Match the first non-whitespace value following `Field:` on a line.
pub fn field_value(text: &str, field: &str) -> Option<String> {
    let prefix = format!("{field}:");
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(rest) = line.strip_prefix(&prefix) else {
            continue;
        };
        let value = rest.trim_start_matches([' ', '\t']);
        let end = value.find(char::is_whitespace).unwrap_or(value.len());
        if end > 0 {
            return Some(value[..end].to_string());
        }
    }
    None
}

/// Match the whole `Vehicle model:` value, retaining internal spaces and hyphens.
pub fn model_name(text: &str) -> String {
    const PREFIX: &str = "Vehicle model:";
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(value) = line.strip_prefix(PREFIX) {
            return value
                .trim_start_matches([' ', '\t'])
                .trim_end_matches([' ', '\t'])
                .to_string();
        }
    }
    "?".into()
}

pub fn short_name(name: &str) -> String {
    name.strip_prefix("Data/Vehicles/")
        .unwrap_or(name)
        .strip_suffix(".obj")
        .unwrap_or(name)
        .to_string()
}
