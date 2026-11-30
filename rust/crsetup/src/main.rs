use crpak::{latin1, load_archive};
use crpaths::Paths;
use sha2::{Digest, Sha256};
use std::env;
use std::error::Error;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "docs/MANIFEST-sha256_2026-09-20.txt";
const STOCK_NAME: &str = "2026-09-20_original-native";
const ARCHIVES: [&str; 4] = ["Objects", "Textures", "World", "SD"];
const MUTABLE_PREFIXES: [&str; 3] = ["Save\\", "Game.ini", "unins000.dat"];
const NOADS_RAW: usize = 0x16920C;
const BASELINE_SHA256: &str = "8ceeb06a2c629d8eb379c18ddc5b70890e858063f7fdba2076f54ccaa21216c2";

#[derive(Clone, Debug)]
struct ManifestEntry {
    sha256: String,
    size: u64,
    path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileStatus {
    Ok,
    Missing,
    Differs,
}

impl FileStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::Differs => "differs",
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("crsetup: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = project_root();
    let paths = Paths::resolve(&root);
    match args.first().map(String::as_str).unwrap_or("help") {
        "paths" => print_paths(&paths),
        "verify-live" => verify_command(&paths.game_dir.path, &root),
        "verify-stock" => verify_command(&paths.stock_dir, &root),
        "backup" => backup(&paths, &root),
        "baseline" => create_racemod_baseline(&paths),
        "unpack" => unpack_archives(&paths, &root),
        _ => {
            println!("City Racing Rust setup\n\nusage:\n  crsetup paths\n  crsetup verify-live\n  crsetup verify-stock\n  crsetup backup\n  crsetup baseline\n  crsetup unpack");
            Ok(())
        }
    }
}

fn unpack_archives(paths: &Paths, project: &Path) -> Result<(), Box<dyn Error>> {
    println!("== Unpacked archives (extracted\\)");
    for archive in ARCHIVES {
        let outdir = project.join("extracted").join(archive);
        if outdir.join("_index.json").is_file() {
            println!("  {archive:9} already there");
            continue;
        }

        let (entries, _, payloads, _) = load_archive(&paths.stock_data, archive)?;
        let mut names = Vec::with_capacity(entries.len());
        for (entry, payload) in entries.iter().zip(&payloads) {
            let name = latin1(&entry.name);
            let relative = safe_archive_path(&name)?;
            let destination = outdir.join("files").join(relative);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(destination, payload)?;
            names.push(name);
        }

        std::fs::create_dir_all(&outdir)?;
        let index = serde_json::json!({ "archive": archive, "names": names });
        std::fs::write(
            outdir.join("_index.json"),
            serde_json::to_vec_pretty(&index)?,
        )?;
        println!("  {archive:9} {} files", entries.len());
    }
    Ok(())
}

fn safe_archive_path(name: &str) -> io::Result<PathBuf> {
    let portable = name.replace('\\', "/");
    let path = Path::new(&portable);
    if path.as_os_str().is_empty()
        || path.is_absolute()
        || portable.contains(':')
        || path.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsafe archive path {name:?}"),
        ));
    }
    Ok(path.to_path_buf())
}

fn project_root() -> PathBuf {
    if let Some(path) = env::var_os("CR_PROJECT_DIR") {
        return PathBuf::from(path);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn print_paths(paths: &Paths) -> Result<(), Box<dyn Error>> {
    println!(
        "game     {}   [{}]",
        paths.game_dir.path.display(),
        paths.game_dir.source
    );
    println!(
        "backups  {}   [{}]",
        paths.backups.path.display(),
        paths.backups.source
    );
    println!(
        "music    {}   [{}]",
        paths.music.path.display(),
        paths.music.source
    );
    println!("work     {}", paths.work.display());
    println!(
        "game.exe {}; pristine copy {}",
        if paths.game_exe.is_file() {
            "found"
        } else {
            "MISSING"
        },
        if paths.stock_exe.is_file() {
            "found"
        } else {
            "MISSING"
        }
    );
    Ok(())
}

fn verify_command(root: &Path, project: &Path) -> Result<(), Box<dyn Error>> {
    let entries = read_manifest(project.join(MANIFEST))?;
    let mut failed = false;
    for name in required_files() {
        let entry = find_entry(&entries, &name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("manifest is missing {name}"),
            )
        })?;
        let status = check_file(root, entry)?;
        println!("  {:8} {}", status.label(), entry.path);
        failed |= status != FileStatus::Ok;
    }
    if failed {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "required files do not match the 2026-09-20 manifest",
        )
        .into());
    }
    println!("Required game files match the pristine manifest.");
    Ok(())
}

fn backup(paths: &Paths, project: &Path) -> Result<(), Box<dyn Error>> {
    let entries = read_manifest(project.join(MANIFEST))?;
    let required = required_files();
    println!("== Pristine backup (manifest checked)");
    fs_create_dir(&paths.backups.path)?;

    if paths.stock_exe.is_file() {
        let bad = check_required(&paths.stock_dir, &required, &entries)?;
        if bad.is_empty() {
            println!("  OK - {} matches the manifest", paths.stock_dir.display());
            return Ok(());
        }
        println!("  WARNING - {} does not match:", paths.stock_dir.display());
        for (name, status) in bad {
            println!("     {:8} {name}", status.label());
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "existing pristine backup is incomplete or changed; it was left untouched",
        )
        .into());
    }

    let live_bad = check_required(&paths.game_dir.path, &required, &entries)?;
    if !live_bad.is_empty() {
        println!("  The installed game is not the untouched 2026-09-20 version; it cannot be used as a backup:");
        for (name, status) in live_bad {
            println!("     {:8} {name}", status.label());
        }
        println!("  Copy {STOCK_NAME} from the original PC's backups into {} or set backups in local.ini.", paths.stock_dir.display());
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "installed game does not match required pristine files",
        )
        .into());
    }

    let mut copied = 0usize;
    for entry in &entries {
        let source = join_manifest_path(&paths.game_dir.path, &entry.path);
        if !source.is_file() || check_file(&paths.game_dir.path, entry)? != FileStatus::Ok {
            if !is_mutable(&entry.path) {
                println!("     skipped {} (missing or changed)", entry.path);
            }
            continue;
        }
        let destination = join_manifest_path(&paths.stock_dir, &entry.path);
        if let Some(parent) = destination.parent() {
            fs_create_dir(parent)?;
        }
        std::fs::copy(&source, &destination)?;
        copied += 1;
    }

    let bad = check_required(&paths.stock_dir, &required, &entries)?;
    if !bad.is_empty() {
        println!(
            "  FAILED - copied {copied} untouched files to {}",
            paths.stock_dir.display()
        );
        for (name, status) in bad {
            println!("     {:8} {name}", status.label());
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "copied backup failed manifest verification",
        )
        .into());
    }
    println!(
        "  OK - copied {copied} manifest files to {}",
        paths.stock_dir.display()
    );
    Ok(())
}

fn create_racemod_baseline(paths: &Paths) -> Result<(), Box<dyn Error>> {
    println!("== racemod baseline (pristine game.exe plus the verified no-phone-home byte)");
    if paths.racemod_backup.is_file() {
        let (_, hash) = hash_file(&paths.racemod_backup)?;
        if hash == BASELINE_SHA256 {
            println!("  OK - baseline already matches the expected SHA-256");
        } else {
            println!("  present, but not the first-laptop baseline (kept unchanged)");
        }
        return Ok(());
    }

    let mut bytes = std::fs::read(&paths.stock_exe)?;
    if bytes.get(NOADS_RAW..NOADS_RAW + 4) != Some(&b"http"[..]) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the pristine game.exe does not contain the expected URL at the known offset; baseline not created",
        )
        .into());
    }
    bytes[NOADS_RAW] = 0;
    let hash = sha256_bytes(&bytes);
    if hash != BASELINE_SHA256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("baseline SHA-256 {hash} differs from expected; baseline not created"),
        )
        .into());
    }

    if let Some(parent) = paths.racemod_backup.parent() {
        fs_create_dir(parent)?;
    }
    std::fs::write(&paths.racemod_backup, &bytes)?;
    println!("  OK - {}", paths.racemod_backup.display());
    Ok(())
}

fn fs_create_dir(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

fn check_required(
    root: &Path,
    required: &[String],
    manifest: &[ManifestEntry],
) -> Result<Vec<(String, FileStatus)>, Box<dyn Error>> {
    let mut bad = Vec::new();
    for name in required {
        let entry = find_entry(manifest, name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("manifest is missing {name}"),
            )
        })?;
        let status = check_file(root, entry)?;
        if status != FileStatus::Ok {
            bad.push((name.clone(), status));
        }
    }
    Ok(bad)
}

fn required_files() -> Vec<String> {
    let mut required = vec!["game.exe".to_owned()];
    for archive in ARCHIVES {
        for extension in ["hdr", "pak"] {
            required.push(format!("Data\\{archive}.{extension}"));
        }
    }
    required
}

fn read_manifest(path: impl AsRef<Path>) -> io::Result<Vec<ManifestEntry>> {
    let text = std::fs::read_to_string(path)?;
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        let Some((hash, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((size, path)) = rest.split_once(char::is_whitespace) else {
            continue;
        };
        let path = path.trim_start();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(size) = size.parse::<u64>() else {
            continue;
        };
        entries.push(ManifestEntry {
            sha256: hash.to_ascii_lowercase(),
            size,
            path: path.to_owned(),
        });
    }
    if entries.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "manifest contains no file entries",
        ));
    }
    Ok(entries)
}

fn find_entry<'a>(entries: &'a [ManifestEntry], path: &str) -> Option<&'a ManifestEntry> {
    entries
        .iter()
        .find(|entry| entry.path.eq_ignore_ascii_case(path))
}

fn check_file(root: &Path, entry: &ManifestEntry) -> io::Result<FileStatus> {
    let path = join_manifest_path(root, &entry.path);
    if !path.is_file() {
        return Ok(FileStatus::Missing);
    }
    let (size, hash) = hash_file(&path)?;
    if size == entry.size && hash == entry.sha256 {
        Ok(FileStatus::Ok)
    } else {
        Ok(FileStatus::Differs)
    }
}

fn hash_file(path: &Path) -> io::Result<(u64, String)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((size, digest_hex(hasher.finalize().as_slice())))
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    digest_hex(hasher.finalize().as_slice())
}

fn digest_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn join_manifest_path(root: &Path, relative: &str) -> PathBuf {
    let normalized = relative.replace('\\', std::path::MAIN_SEPARATOR_STR);
    root.join(normalized)
}

fn is_mutable(path: &str) -> bool {
    MUTABLE_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
}
