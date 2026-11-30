use crpaths::Paths;
use std::env;
use std::path::{Path, PathBuf};

fn main() {
    let paths = Paths::resolve(project_root());
    println!(
        "editor   {}   [{}]",
        paths.editor_dir.path.display(),
        paths.editor_dir.source
    );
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
            "MISSING (run setup.bat)"
        }
    );
}

fn project_root() -> PathBuf {
    if let Some(path) = env::var_os("CR_PROJECT_DIR") {
        return PathBuf::from(path);
    }
    env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::parent)
        .and_then(find_project_root)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn find_project_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|path| path.join("crpaths.py").is_file())
        .map(Path::to_path_buf)
}
