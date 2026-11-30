// game.exe has no ASLR: its fixed addresses are free because the process heap and stacks are laid out bottom-up at
// low addresses. With ASLR this test process put its heap reservation over 0x012d0000 (2026-11-26) - so, like the game:
fn main() {
    println!("cargo:rustc-link-arg=/DYNAMICBASE:NO");
    // the image at 0x400000 like the game's: its 2 MB PAD then covers the import table (0x0056805c) and RUNNING
    println!("cargo:rustc-link-arg=/BASE:0x400000");
}
