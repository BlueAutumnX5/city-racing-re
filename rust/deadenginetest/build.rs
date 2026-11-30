// the game's fixed addresses (0x00590000 .. 0x02707000) must exist in this process: a fixed-base image (no ASLR)
// whose zero-filled ARENA covers them (main.rs)
fn main() {
    for a in ["/DYNAMICBASE:NO", "/FIXED", "/BASE:0x400000"] {
        println!("cargo:rustc-link-arg={a}");
    }
}
