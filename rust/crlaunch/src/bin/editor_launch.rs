//! "World Editor.exe": starts the World Editor's own copy of the game (the same as World Editor.bat). No console window.
#![windows_subsystem = "windows"]
use std::path::Path;

const EDITOR: &str = r"D:\Projects Overflow\City Racing Editor";

fn main() {
    let dir = Path::new(EDITOR);
    crlaunch::start("World Editor", &dir.join("game.exe"), &[], dir);
}
