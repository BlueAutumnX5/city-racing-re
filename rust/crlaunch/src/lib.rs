//! Windowless launchers. The player's Windows Terminal keeps every console window open after its script ends
//! (closeOnExit "never"), so a .bat that only starts pythonw still leaves a window to close by hand. These exes are
//! GUI-subsystem programs: Windows opens no console for them; they start the tool and exit at once.
use std::path::{Path, PathBuf};
use std::process::Command;

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(
        hwnd: *mut core::ffi::c_void,
        text: *const u16,
        caption: *const u16,
        kind: u32,
    ) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// a message box, the only thing a launcher can show when something is missing
pub fn fail(what: &str, why: &str) -> ! {
    let (t, c) = (wide(why), wide(what));
    unsafe { MessageBoxW(core::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10) };
    std::process::exit(1)
}

/// the folder this exe sits in
pub fn here() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| ".".into())
}

/// start `exe args` in `dir` and return without waiting
pub fn start(what: &str, exe: &Path, args: &[&Path], dir: &Path) {
    for p in std::iter::once(exe).chain(args.iter().copied()) {
        if !p.exists() {
            fail(what, &format!("Not found:\n{}", p.display()));
        }
    }
    if let Err(e) = Command::new(exe).args(args).current_dir(dir).spawn() {
        fail(what, &format!("Could not start {}:\n{e}", exe.display()));
    }
}

/// pythonw.exe of the Python 3.14 install (bare `python` on this PC is the Microsoft Store stub)
pub fn pythonw() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join(r"Programs\Python\Python314\pythonw.exe")
}

#[cfg(test)]
mod tests {
    #[test]
    fn wide_strings_end_in_a_zero() {
        assert_eq!(super::wide("ab"), vec![97, 98, 0]);
    }
}
