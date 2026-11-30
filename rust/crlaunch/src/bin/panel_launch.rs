//! "RE Control Panel.exe": starts crpanel.py with pythonw, from the folder this exe sits in. No console window.
#![windows_subsystem = "windows"]

fn main() {
    let here = crlaunch::here();
    let script = here.join("crpanel.py");
    crlaunch::start(
        "RE Control Panel",
        &crlaunch::pythonw(),
        &[script.as_path()],
        &here,
    );
}
