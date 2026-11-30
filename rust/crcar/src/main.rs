use crcar::{
    build_overrides, build_preset, overlay_object_layer, read_roster, short_name, TUNABLES,
};
use crpaths::Paths;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};

const PRESETS: [(&str, &[(&str, &str)]); 6] = [
    ("stock", &[]),
    (
        "police",
        &[
            ("Base Engine Force", "2500"),
            ("Base Acceleration", "2.5"),
            ("Base Steering", "2.5"),
            ("Front Tyre Friction", "2.5"),
            ("Rear  Tyre Friction", "2.5"),
        ],
    ),
    (
        "fast",
        &[
            ("Base Weight (kg)", "1200"),
            ("Base Engine Force", "6000"),
            ("Base Acceleration", "5.0"),
            ("Base Steering", "2.0"),
            ("Front Tyre Driving", "1"),
            ("Rear  Tyre Driving", "1"),
            ("Front Tyre Friction", "2.5"),
            ("Rear  Tyre Friction", "2.5"),
            ("Suspension Stiffness", "60.f"),
            ("Suspension Damping", "2.0"),
        ],
    ),
    (
        "op",
        &[
            ("Base Weight (kg)", "900"),
            ("Base Engine Force", "6000"),
            ("Base Acceleration", "5.0"),
            ("Base Steering", "3.0"),
            ("Front Tyre Driving", "1"),
            ("Rear  Tyre Driving", "1"),
            ("Front Tyre Friction", "4.0"),
            ("Rear  Tyre Friction", "4.0"),
            ("Suspension Stiffness", "45.f"),
            ("Suspension Damping", "1.5"),
        ],
    ),
    (
        "flip",
        &[
            ("Base Weight (kg)", "600"),
            ("Base Engine Force", "8000"),
            ("Base Acceleration", "6.0"),
            ("Base Steering", "5.0"),
            ("Front Tyre Driving", "1"),
            ("Rear  Tyre Driving", "1"),
            ("Front Tyre Friction", "7.0"),
            ("Rear  Tyre Friction", "7.0"),
            ("Suspension Stiffness", "15.f"),
            ("Suspension Damping", "0.2"),
        ],
    ),
    (
        "insane",
        &[
            ("Base Weight (kg)", "500"),
            ("Base Engine Force", "25000"),
            ("Base Acceleration", "12.0"),
            ("Base Steering", "6.0"),
            ("Front Tyre Driving", "1"),
            ("Rear  Tyre Driving", "1"),
            ("Front Tyre Friction", "8.0"),
            ("Rear  Tyre Friction", "8.0"),
            ("Front Tyre Rolling", "2.0"),
            ("Rear  Tyre Rolling", "2.0"),
            ("Suspension Stiffness", "80.f"),
            ("Suspension Damping", "3.0"),
        ],
    ),
];

fn main() {
    if let Err(error) = run() {
        eprintln!("crcar: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");
    match command {
        "list" => {
            let (mode, data_arg) = parse_list_args(&args[1..])?;
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let paths = Paths::resolve(root);
            let (data_dir, label) = match (mode.as_str(), data_arg) {
                ("live", Some(path)) => (PathBuf::from(path), "live install".to_string()),
                ("stock", Some(path)) => (PathBuf::from(path), "pristine backup".to_string()),
                ("live", None) => (paths.live_data, "live install".to_string()),
                ("stock", None) => (paths.stock_data, "pristine backup".to_string()),
                _ => return Err(format!("unknown list mode {mode:?}; use live or stock").into()),
            };
            print_roster(&data_dir, &label)?;
        }
        "presets" => print_presets(),
        "preview" => {
            let preset_name = args
                .get(1)
                .ok_or("usage: crcar preview <preset> [--cars all|players|01,08] [data-dir]")?;
            let (preset, fields) = PRESETS
                .iter()
                .find(|(name, _)| name == preset_name)
                .ok_or_else(|| format!("unknown preset {preset_name:?}"))?;
            let mut cars = "all".to_string();
            let mut data_arg = None;
            let mut emit_dir = None;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--cars" {
                    i += 1;
                    cars = args.get(i).ok_or("--cars requires a selection")?.clone();
                } else if args[i] == "--emit" {
                    i += 1;
                    emit_dir = Some(PathBuf::from(
                        args.get(i).ok_or("--emit requires a directory")?,
                    ));
                } else {
                    data_arg = Some(args[i].as_str());
                }
                i += 1;
            }
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let paths = Paths::resolve(root);
            let data_dir = data_arg.map(PathBuf::from).unwrap_or(paths.stock_data);
            print_preview(&data_dir, preset, fields, &cars, emit_dir.as_deref())?;
        }
        "apply" => {
            let preset_name = args.get(1).ok_or("usage: crcar apply <preset> [--cars selection] [--source Data] [--target Data] [--layer objects]")?;
            let (preset, fields) = PRESETS
                .iter()
                .find(|(name, _)| name == preset_name)
                .ok_or_else(|| format!("unknown preset {preset_name:?}"))?;
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let paths = Paths::resolve(&root);
            let mut cars = "all".to_string();
            let mut source = paths.stock_data;
            let mut target = paths.live_data;
            let mut layer = root.join("mods").join("World edits").join("objects");
            let mut i = 2;
            while i < args.len() {
                if i + 1 >= args.len() {
                    return Err(format!("{} requires a value", args[i]).into());
                }
                match args[i].as_str() {
                    "--cars" => cars = args[i + 1].clone(),
                    "--source" => source = PathBuf::from(&args[i + 1]),
                    "--target" => target = PathBuf::from(&args[i + 1]),
                    "--layer" => layer = PathBuf::from(&args[i + 1]),
                    option => return Err(format!("unknown option {option:?}").into()),
                }
                i += 2;
            }
            apply_preset(&source, &target, &layer, preset, fields, &cars)?;
        }
        "apply-json" => {
            let input = args.get(1).ok_or("usage: crcar apply-json <overrides.json> [--source Data] [--target Data] [--layer objects]")?;
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let paths = Paths::resolve(&root);
            let mut source = paths.stock_data;
            let mut target = paths.live_data;
            let mut layer = root.join("mods").join("World edits").join("objects");
            let mut i = 2;
            while i < args.len() {
                if i + 1 >= args.len() {
                    return Err(format!("{} requires a value", args[i]).into());
                }
                match args[i].as_str() {
                    "--source" => source = PathBuf::from(&args[i + 1]),
                    "--target" => target = PathBuf::from(&args[i + 1]),
                    "--layer" => layer = PathBuf::from(&args[i + 1]),
                    option => return Err(format!("unknown option {option:?}").into()),
                }
                i += 2;
            }
            let json = std::fs::read(input)?;
            let overrides: BTreeMap<String, BTreeMap<String, String>> =
                serde_json::from_slice(&json)?;
            apply_overrides(&source, &target, &layer, &overrides)?;
        }
        _ => {
            println!("Rust City Racing Car Tuner data tools\n\nusage:\n  crcar list [live|stock] [data-dir]\n  crcar presets\n  crcar preview <preset> [--cars all|players|01,08] [--emit output-dir] [data-dir]\n  crcar apply <preset> [--cars selection] [--source Data] [--target Data] [--layer objects]\n  crcar apply-json <overrides.json> [--source Data] [--target Data] [--layer objects]");
        }
    }
    Ok(())
}

fn apply_preset(
    source: &Path,
    target: &Path,
    layer: &Path,
    preset: &str,
    fields: &[(&str, &str)],
    cars: &str,
) -> Result<(), Box<dyn Error>> {
    if game_running()? {
        return Err("game.exe is running; close it before applying car changes".into());
    }
    let built = build_preset(source, fields, cars)?;
    println!(
        "preset '{preset}' on cars '{cars}' - {} field changes",
        built.changes.len()
    );
    if preset == "stock" {
        let original_hdr = std::fs::read(source.join("Objects.hdr"))?;
        let original_pak = std::fs::read(source.join("Objects.pak"))?;
        if built.hdr != original_hdr || built.pak != original_pak {
            return Err(
                "stock rebuild is not byte-identical to the source archive; refusing apply".into(),
            );
        }
    }
    install_built(target, layer, built)?;
    println!("applied preset '{preset}' to {}", target.display());
    Ok(())
}

fn apply_overrides(
    source: &Path,
    target: &Path,
    layer: &Path,
    overrides: &BTreeMap<String, BTreeMap<String, String>>,
) -> Result<(), Box<dyn Error>> {
    if game_running()? {
        return Err("game.exe is running; close it before applying car changes".into());
    }
    let built = build_overrides(source, overrides)?;
    println!("per-cell overrides - {} field changes", built.changes.len());
    install_built(target, layer, built)?;
    println!("applied per-cell overrides to {}", target.display());
    Ok(())
}

fn install_built(
    target: &Path,
    layer: &Path,
    mut built: crcar::BuiltPreset,
) -> Result<(), Box<dyn Error>> {
    overlay_object_layer(&mut built.names, &mut built.payloads, layer)?;
    let (hdr, pak) = crpak::build_archive(&built.names, &built.payloads)?;
    atomic_replace(&target.join("Objects.hdr"), &hdr)?;
    atomic_replace(&target.join("Objects.pak"), &pak)?;
    let (entries, stored) = crpak::read_index(target.join("Objects.hdr"))?;
    let installed_pak = std::fs::read(target.join("Objects.pak"))?;
    if stored != Some(entries.len() as u32) {
        return Err(format!(
            "read-back index count mismatch: {stored:?} for {} entries",
            entries.len()
        )
        .into());
    }
    if let Some(last) = entries.last() {
        let end = u64::from(last.off) + u64::from(last.size);
        if end != installed_pak.len() as u64 {
            return Err(format!(
                "read-back payload size mismatch: index ends at {end}, file has {} bytes",
                installed_pak.len()
            )
            .into());
        }
    }
    let vehicles = read_roster(target)?;
    for change in &built.changes {
        let Some(expected) = change.old.as_ref().map(|_| change.new.as_str()) else {
            continue;
        };
        let car = vehicles
            .iter()
            .find(|car| car.archive_name == change.archive_name)
            .ok_or("applied vehicle missing on read-back")?;
        let index = TUNABLES
            .iter()
            .position(|field| *field == change.field)
            .ok_or("unknown tunable field")?;
        if car.values[index].as_deref() != Some(expected) {
            return Err(format!(
                "read-back mismatch: {} {}",
                change.archive_name, change.field
            )
            .into());
        }
    }
    println!(
        "wrote and verified Objects.hdr ({} bytes) and Objects.pak ({} bytes) in {}",
        hdr.len(),
        pak.len(),
        target.display()
    );
    Ok(())
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let from: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let ok = unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(windows))]
    std::fs::rename(tmp, path)?;
    Ok(())
}

fn game_running() -> Result<bool, Box<dyn Error>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq game.exe"])
            .creation_flags(0x08000000)
            .output()?;
        return Ok(String::from_utf8_lossy(&output.stdout).contains("game.exe"));
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

fn print_preview(
    data_dir: &Path,
    preset: &str,
    fields: &[(&str, &str)],
    cars: &str,
    emit_dir: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    let built = build_preset(data_dir, fields, cars)?;
    let mut grouped: Vec<(String, String, Vec<&crcar::FieldChange>)> = Vec::new();
    for change in &built.changes {
        if let Some((_, _, changes)) = grouped
            .iter_mut()
            .find(|(name, _, _)| name == &change.archive_name)
        {
            changes.push(change);
        } else {
            grouped.push((
                change.archive_name.clone(),
                change.model.clone(),
                vec![change],
            ));
        }
    }
    let mut rows = Vec::new();
    for (name, model, changes) in &grouped {
        let mut row = format!("  {}  ({model})\n", short_name(name));
        for change in changes {
            let (old, absent) = change
                .old
                .as_deref()
                .map_or(("(absent)", true), |v| (v, false));
            row.push_str(&format!(
                "      {:<22} {:>8}  ->  {}{}\n",
                change.field,
                old,
                change.new,
                if absent {
                    "   <-- FIELD NOT FOUND, skipped"
                } else {
                    ""
                }
            ));
        }
        rows.push(row);
    }
    if rows.is_empty() {
        let reason = if preset == "stock" {
            "exact restore of the original archive"
        } else {
            "values already match"
        };
        println!("preset '{preset}' on cars '{cars}': no changes ({reason})");
    } else {
        println!(
            "preset '{preset}' on cars '{cars}' - {} vehicles affected\n",
            rows.len()
        );
        for row in rows {
            print!("{row}\n");
        }
        println!("(preview only - game files unchanged)");
    }
    println!(
        "built Objects.pak {} bytes, Objects.hdr {} bytes",
        built.pak.len(),
        built.hdr.len()
    );
    if let Some(out) = emit_dir {
        std::fs::create_dir_all(out)?;
        std::fs::write(out.join("Objects.hdr"), &built.hdr)?;
        std::fs::write(out.join("Objects.pak"), &built.pak)?;
        println!("preview archive written to {}", out.display());
    }
    Ok(())
}

fn parse_list_args(args: &[String]) -> Result<(String, Option<&str>), Box<dyn Error>> {
    match args {
        [] => Ok(("live".into(), None)),
        [first] if first == "live" || first == "stock" => Ok((first.clone(), None)),
        [path] => Ok(("live".into(), Some(path.as_str()))),
        [mode, path] if mode == "live" || mode == "stock" => {
            Ok((mode.clone(), Some(path.as_str())))
        }
        _ => Err("usage: crcar list [live|stock] [data-dir]".into()),
    }
}

fn print_roster(data_dir: &Path, label: &str) -> Result<(), Box<dyn Error>> {
    let vehicles = read_roster(data_dir)?;
    println!("=== vehicle stats: {label} ===");
    print!("{:<12} {:<22}", "car", "model");
    for field in TUNABLES {
        let short = field.split_whitespace().last().unwrap_or(field);
        print!(" {:>7}", &short[..short.len().min(6)]);
    }
    println!();
    for car in vehicles {
        print!("{:<12} {:<22}", short_name(&car.archive_name), car.model);
        for value in car.values {
            print!(" {:>7}", value.as_deref().unwrap_or("-"));
        }
        println!();
    }
    Ok(())
}

fn print_presets() {
    for index in [0, 1, 3, 2, 4, 5] {
        let (name, fields) = PRESETS[index];
        println!("\n[{name}]");
        if fields.is_empty() {
            println!("  (exact restore)");
        }
        for (field, value) in fields {
            println!("  {field:<22} = {value}");
        }
    }
}
