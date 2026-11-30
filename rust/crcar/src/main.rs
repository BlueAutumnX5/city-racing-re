use crcar::{read_roster, short_name, TUNABLES};
use crpaths::Paths;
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
        _ => {
            println!("Rust City Racing Car Tuner data tools\n\nusage:\n  crcar list [live|stock] [data-dir]\n  crcar presets");
        }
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
