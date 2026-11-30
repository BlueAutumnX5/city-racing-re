use crpak::{build_archive, latin1, load_archive, read_index};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

const ARCHIVES: [&str; 4] = ["Objects", "Textures", "World", "SD"];
const DEFAULT_GAME_DATA: &str = r"C:\Program Files (x86)\GameTop.com\City Racing RE\Data";

#[derive(Serialize, Deserialize)]
struct Manifest {
    archive: String,
    names: Vec<String>,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("crpak: {e}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("diag");
    match cmd {
        "diag" => cmd_diag(data_dir_arg(&args, 1)?)?,
        "rt-mem" => cmd_roundtrip_mem(data_dir_arg(&args, 1)?)?,
        "rt-disk" => {
            let work = args
                .get(1)
                .ok_or("usage: crpak rt-disk <workdir> [data-dir]")?;
            cmd_roundtrip_disk(Path::new(work), data_dir_arg(&args, 2)?)?;
        }
        "unpack" => {
            let archive = args
                .get(1)
                .ok_or("usage: crpak unpack <archive> <outdir> [data-dir]")?;
            let out = args
                .get(2)
                .ok_or("usage: crpak unpack <archive> <outdir> [data-dir]")?;
            cmd_unpack(data_dir_arg(&args, 3)?, archive, Path::new(out))?;
        }
        "pack" => {
            let input = args
                .get(1)
                .ok_or("usage: crpak pack <input-dir> <out.hdr> <out.pak>")?;
            let hdr = args
                .get(2)
                .ok_or("usage: crpak pack <input-dir> <out.hdr> <out.pak>")?;
            let pak = args
                .get(3)
                .ok_or("usage: crpak pack <input-dir> <out.hdr> <out.pak>")?;
            cmd_pack(Path::new(input), Path::new(hdr), Path::new(pak))?;
        }
        _ => {
            eprintln!("usage: crpak [diag [data-dir] | rt-mem [data-dir] | rt-disk <workdir> [data-dir] | unpack <archive> <outdir> [data-dir] | pack <input-dir> <out.hdr> <out.pak>]");
            return Err(format!("unknown command {cmd:?}").into());
        }
    }
    Ok(())
}

fn data_dir_arg(args: &[String], index: usize) -> Result<PathBuf, Box<dyn Error>> {
    if let Some(path) = args.get(index) {
        return Ok(PathBuf::from(path));
    }
    if let Some(path) = std::env::var_os("CR_GAME_DATA") {
        return Ok(PathBuf::from(path));
    }
    if let Some(path) = std::env::var_os("CR_GAME_DIR") {
        return Ok(PathBuf::from(path).join("Data"));
    }
    Ok(PathBuf::from(DEFAULT_GAME_DATA))
}

fn cmd_diag(data_dir: PathBuf) -> Result<(), Box<dyn Error>> {
    for archive in ARCHIVES {
        let (entries, stored) = read_index(data_dir.join(format!("{archive}.hdr")))?;
        let pak_len = fs::metadata(data_dir.join(format!("{archive}.pak")))?.len();
        let last_end = entries.last().map(|r| u64::from(r.off) + u64::from(r.size));
        let gaps: Vec<_> = {
            let mut expected = 0u64;
            let mut out = Vec::new();
            for r in &entries {
                if u64::from(r.off) != expected {
                    out.push((latin1(&r.name), expected, u64::from(r.off)));
                }
                expected = u64::from(r.off) + u64::from(r.size);
            }
            out
        };
        let mut seen = HashSet::new();
        let duplicates: Vec<String> = entries
            .iter()
            .filter_map(|r| {
                if seen.insert(r.name.clone()) {
                    None
                } else {
                    Some(latin1(&r.name))
                }
            })
            .collect();
        let odd: Vec<u8> = entries
            .iter()
            .flat_map(|r| r.name.iter().copied())
            .filter(|b| {
                matches!(*b, b'<' | b'>' | b':' | b'"' | b'\\' | b'|' | b'?' | b'*')
                    || *b < 32
                    || *b > 126
            })
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let mut odd = odd;
        odd.sort_unstable();
        let zeros = entries.iter().filter(|r| r.size == 0).count();
        println!("=== {archive} ===");
        println!("  entries        : {}", entries.len());
        println!(
            "  stored count   : {:?}   match={}",
            stored,
            stored == Some(entries.len() as u32)
        );
        println!("  pak size       : {pak_len}");
        println!(
            "  last off+size  : {}   match={}",
            last_end.map_or_else(|| "none".into(), |n| n.to_string()),
            last_end == Some(pak_len)
        );
        println!(
            "  gaps/overlaps  : {}{}",
            gaps.len(),
            gaps.first()
                .map_or_else(String::new, |g| format!("  first={g:?}"))
        );
        println!(
            "  duplicate names: {}{}",
            duplicates.len(),
            if duplicates.is_empty() {
                String::new()
            } else {
                format!("  e.g. {:?}", &duplicates[..duplicates.len().min(3)])
            }
        );
        println!(
            "  odd chars      : {}",
            if odd.is_empty() {
                "none (safe for disk)".to_string()
            } else {
                format!(
                    "{:?}",
                    odd.iter().map(|&b| char::from(b)).collect::<Vec<_>>()
                )
            }
        );
        println!("  zero-length    : {zeros}");
        println!();
    }
    Ok(())
}

fn cmd_roundtrip_mem(data_dir: PathBuf) -> Result<(), Box<dyn Error>> {
    let mut all_ok = true;
    for archive in ARCHIVES {
        let hdr_orig = fs::read(data_dir.join(format!("{archive}.hdr")))?;
        let (entries, _, payloads, pak_orig) = load_archive(&data_dir, archive)?;
        let names: Vec<String> = entries.iter().map(|e| latin1(&e.name)).collect();
        let (hdr_new, pak_new) = build_archive(&names, &payloads)?;
        let hdr_ok = hdr_new == hdr_orig;
        let pak_ok = pak_new == pak_orig;
        all_ok &= hdr_ok && pak_ok;
        println!(
            "  {archive:9} hdr {:6} pak {:6}   {} entries",
            if hdr_ok { "MATCH" } else { "DIFFER" },
            if pak_ok { "MATCH" } else { "DIFFER" },
            entries.len()
        );
        if !hdr_ok {
            print_first_difference("hdr", &hdr_orig, &hdr_new);
        }
        if !pak_ok {
            print_first_difference("pak", &pak_orig, &pak_new);
        }
    }
    println!(
        "\nIN-MEMORY ROUND TRIP: {}",
        if all_ok { "PASS" } else { "FAIL" }
    );
    if all_ok {
        Ok(())
    } else {
        Err("one or more archive pairs changed during in-memory rebuild".into())
    }
}

fn cmd_unpack(data_dir: PathBuf, archive: &str, outdir: &Path) -> Result<(), Box<dyn Error>> {
    let (entries, _, payloads, _) = load_archive(data_dir, archive)?;
    let mut names = Vec::with_capacity(entries.len());
    for (entry, payload) in entries.iter().zip(&payloads) {
        let name = latin1(&entry.name);
        let relative = safe_relative_path(&name)?;
        let dst = outdir.join("files").join(relative);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dst, payload)?;
        names.push(name);
    }
    fs::create_dir_all(outdir)?;
    let manifest = Manifest {
        archive: archive.to_string(),
        names,
    };
    fs::write(
        outdir.join("_index.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    println!("  unpacked {:>4} files from {archive}", entries.len());
    Ok(())
}

fn cmd_pack(indir: &Path, out_hdr: &Path, out_pak: &Path) -> Result<(), Box<dyn Error>> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(indir.join("_index.json"))?)?;
    let mut payloads = Vec::with_capacity(manifest.names.len());
    for name in &manifest.names {
        payloads.push(fs::read(
            indir.join("files").join(safe_relative_path(name)?),
        )?);
    }
    let (hdr, pak) = build_archive(&manifest.names, &payloads)?;
    if let Some(parent) = out_hdr.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    if let Some(parent) = out_pak.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(out_hdr, hdr)?;
    fs::write(out_pak, &pak)?;
    println!(
        "  packed   {:>4} files -> {} ({} bytes)",
        payloads.len(),
        out_pak.file_name().unwrap_or_default().to_string_lossy(),
        pak.len()
    );
    Ok(())
}

fn cmd_roundtrip_disk(workdir: &Path, data_dir: PathBuf) -> Result<(), Box<dyn Error>> {
    let mut all_ok = true;
    for archive in ARCHIVES {
        let unpacked = workdir.join("extracted").join(archive);
        cmd_unpack(data_dir.clone(), archive, &unpacked)?;
        let out_hdr = workdir.join("rebuilt").join(format!("{archive}.hdr"));
        let out_pak = workdir.join("rebuilt").join(format!("{archive}.pak"));
        cmd_pack(&unpacked, &out_hdr, &out_pak)?;
        let hdr_orig = fs::read(data_dir.join(format!("{archive}.hdr")))?;
        let pak_orig = fs::read(data_dir.join(format!("{archive}.pak")))?;
        let hdr_new = fs::read(out_hdr)?;
        let pak_new = fs::read(out_pak)?;
        let hdr_ok = hdr_orig == hdr_new;
        let pak_ok = pak_orig == pak_new;
        all_ok &= hdr_ok && pak_ok;
        println!(
            "  {archive:9} hdr {:6} pak {:6}",
            if hdr_ok { "MATCH" } else { "DIFFER" },
            if pak_ok { "MATCH" } else { "DIFFER" }
        );
    }
    println!(
        "\nVIA-DISK ROUND TRIP: {}",
        if all_ok { "PASS" } else { "FAIL" }
    );
    if all_ok {
        Ok(())
    } else {
        Err("one or more archive pairs changed during disk round trip".into())
    }
}

fn safe_relative_path(name: &str) -> io::Result<PathBuf> {
    let portable = name.replace('\\', "/");
    let path = Path::new(&portable);
    if path.is_absolute()
        || portable.contains(':')
        || path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsafe archive path {name:?}"),
        ));
    }
    if path.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "empty archive path",
        ));
    }
    Ok(path.to_path_buf())
}

fn print_first_difference(kind: &str, original: &[u8], rebuilt: &[u8]) {
    let at = original
        .iter()
        .zip(rebuilt)
        .position(|(a, b)| a != b)
        .unwrap_or(original.len().min(rebuilt.len()));
    eprintln!(
        "      {kind} differs at byte {at}; original length {}, rebuilt length {}",
        original.len(),
        rebuilt.len()
    );
}
