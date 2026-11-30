//! Read-only vehicle roster parsing shared by the Rust Car Tuner tools.

use crpak::{latin1, load_archive, xor80};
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
