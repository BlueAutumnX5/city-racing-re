//! Starts the World Editor's own copy of the game. No console window.
#![windows_subsystem = "windows"]
use std::env;
use std::path::{Path, PathBuf};

fn main() {
    let root = env::var_os("CR_PROJECT_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().and_then(find_project_root))
        })
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let editor = crpaths::Paths::resolve(root).editor_dir.path;
    crlaunch::start("World Editor", &editor.join("game.exe"), &[], &editor);
}

fn find_project_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|path| path.join("crpaths.py").is_file())
        .map(Path::to_path_buf)
}
