//! Shared project and game path resolution for the City Racing RE tools.
//!
//! Resolution matches `crpaths.py`: environment, `local.ini`, platform auto-detect,
//! then the historical default. The caller supplies the project root so the library
//! works both in the repository and in a future packaged application.

use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};

pub const GAME_DIR_NAME: &str = "City Racing RE";
pub const STOCK_NAME: &str = "2026-09-20_original-native";
pub const DEFAULT_GAME_DIR: &str = r"C:\Program Files (x86)\GameTop.com\City Racing RE";
pub const DEFAULT_EDITOR_DIR: &str = r"D:\Projects Overflow\City Racing Editor";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub path: PathBuf,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub work: PathBuf,
    pub retools: PathBuf,
    pub local: PathBuf,
    pub local_ini: PathBuf,
    pub editor_dir: Setting,
    pub game_dir: Setting,
    pub backups: Setting,
    pub music: Setting,
    pub game_exe: PathBuf,
    pub live_data: PathBuf,
    pub gametop: PathBuf,
    pub stock_dir: PathBuf,
    pub stock_exe: PathBuf,
    pub stock_data: PathBuf,
    pub racemod_backup: PathBuf,
    pub assets_out: PathBuf,
}

impl Paths {
    pub fn resolve(work: impl AsRef<Path>) -> Self {
        let work = work.as_ref().to_path_buf();
        let local = work.join("local");
        let local_ini = work.join("local.ini");
        let ini = read_paths_ini(&local_ini);
        let editor_dir = setting(
            "editor",
            "CR_EDITOR_DIR",
            &ini,
            || None,
            PathBuf::from(DEFAULT_EDITOR_DIR),
        );
        let game_dir = setting(
            "game",
            "CR_GAME_DIR",
            &ini,
            find_game,
            PathBuf::from(DEFAULT_GAME_DIR),
        );
        let backups = setting(
            "backups",
            "CR_BACKUPS",
            &ini,
            || None,
            local.join("backups"),
        );
        let music = setting("music", "CR_MUSIC", &ini, || None, local.join("music"));

        let game_dir_path = game_dir.path.clone();
        let backup_path = backups.path.clone();
        let stock_dir = backup_path.join(STOCK_NAME);
        Self {
            retools: work.join("re-tools"),
            local: local.clone(),
            local_ini,
            editor_dir,
            game_exe: game_dir_path.join("game.exe"),
            live_data: game_dir_path.join("Data"),
            gametop: game_dir_path
                .parent()
                .unwrap_or(Path::new(""))
                .to_path_buf(),
            stock_exe: stock_dir.join("game.exe"),
            stock_data: stock_dir.join("Data"),
            racemod_backup: backup_path.join("game.exe.racemod-original"),
            assets_out: local.join("City Racing Assets"),
            work,
            game_dir,
            backups,
            music,
            stock_dir,
        }
    }

    pub fn work_path(&self, parts: &[&str]) -> PathBuf {
        join_parts(&self.work, parts)
    }
    pub fn game_path(&self, parts: &[&str]) -> PathBuf {
        join_parts(&self.game_dir.path, parts)
    }
    pub fn stock_path(&self, parts: &[&str]) -> PathBuf {
        join_parts(&self.stock_dir, parts)
    }
    pub fn backups_path(&self, parts: &[&str]) -> PathBuf {
        join_parts(&self.backups.path, parts)
    }
}

fn join_parts(base: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

fn setting<F>(
    key: &str,
    env_name: &str,
    ini: &HashMap<String, String>,
    auto: F,
    default: PathBuf,
) -> Setting
where
    F: FnOnce() -> Option<PathBuf>,
{
    if let Some(value) = env::var_os(env_name).filter(|v| !v.is_empty()) {
        return Setting {
            path: PathBuf::from(value),
            source: format!("env {env_name}"),
        };
    }
    if let Some(value) = ini.get(key).filter(|v| !v.trim().is_empty()) {
        return Setting {
            path: expand_path(value.trim()),
            source: "local.ini".into(),
        };
    }
    if let Some(path) = auto() {
        return Setting {
            path,
            source: "auto-detected".into(),
        };
    }
    Setting {
        path: default,
        source: "default".into(),
    }
}

fn read_paths_ini(path: &Path) -> HashMap<String, String> {
    let Ok(contents) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let mut in_paths = false;
    let mut result = HashMap::new();
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_paths = line[1..line.len() - 1].trim().eq_ignore_ascii_case("paths");
            continue;
        }
        if !in_paths {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_ascii_lowercase();
            if matches!(key.as_str(), "editor" | "game" | "backups" | "music") {
                result.insert(key, value.trim().to_string());
            }
        }
    }
    result
}

fn expand_path(value: &str) -> PathBuf {
    let mut expanded = value.to_string();
    for (key, val) in env::vars() {
        expanded = expanded.replace(&format!("${{{key}}}"), &val);
        expanded = expanded.replace(&format!("${key}"), &val);
        #[cfg(windows)]
        {
            expanded = expanded.replace(&format!("%{key}%"), &val);
        }
    }
    if expanded == "~" || expanded.starts_with("~/") || expanded.starts_with("~\\") {
        if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
            expanded = format!("{}{}", home.to_string_lossy(), &expanded[1..]);
        }
    }
    PathBuf::from(expanded)
}

fn find_game() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(found) = find_game_registry() {
            return Some(found);
        }
        for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = env::var_os(variable) {
                let candidate = PathBuf::from(base).join("GameTop.com").join(GAME_DIR_NAME);
                if candidate.join("game.exe").is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn find_game_registry() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let roots = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];
    let mut hits = Vec::new();
    for (hive, path) in roots {
        let Ok(root) = RegKey::predef(hive).open_subkey(path) else {
            continue;
        };
        for name in root.enum_keys().flatten() {
            let Ok(subkey) = root.open_subkey(name) else {
                continue;
            };
            let display_name: Result<String, _> = subkey.get_value("DisplayName");
            let location: Result<String, _> = subkey.get_value("InstallLocation");
            if display_name
                .as_deref()
                .is_ok_and(|s| s.to_ascii_lowercase().contains("city racing"))
            {
                if let Ok(location) = location {
                    let candidate = PathBuf::from(location.trim_end_matches(['\\', '/']));
                    if candidate.join("game.exe").is_file() {
                        hits.push(candidate);
                    }
                }
            }
        }
    }
    hits.sort_by_key(|path| {
        !path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(GAME_DIR_NAME))
    });
    hits.into_iter().next()
}
