use crpaths::Paths;
use crpe::PeImage;
use iced_x86::{Decoder, DecoderOptions, Formatter, IntelFormatter};
use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("pdis: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        println!("usage: pdis <hex-va> [instruction-count] [exe-path]\n       default exe: crpaths.RACEMOD_BACKUP");
        return Ok(());
    }
    let va_text = args[0]
        .strip_prefix("0x")
        .or_else(|| args[0].strip_prefix("0X"))
        .unwrap_or(&args[0]);
    let va = u32::from_str_radix(va_text, 16)?;
    let count = args.get(1).map_or(Ok(60usize), |n| n.parse())?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let paths = Paths::resolve(root);
    let exe = args
        .get(2)
        .map(PathBuf::from)
        .unwrap_or(paths.racemod_backup);
    let image = PeImage::read(&exe)?;
    let raw = image.va_to_raw(va, 1)?;
    let bytes = &image.data[raw..];
    let mut decoder = Decoder::with_ip(32, bytes, u64::from(va), DecoderOptions::NONE);
    let mut formatter = IntelFormatter::new();
    formatter.options_mut().set_hex_prefix("0x");
    formatter.options_mut().set_hex_suffix("");
    formatter.options_mut().set_uppercase_hex(false);
    formatter.options_mut().set_uppercase_registers(false);
    formatter.options_mut().set_uppercase_mnemonics(false);
    formatter.options_mut().set_leading_zeros(false);
    formatter.options_mut().set_branch_leading_zeros(false);
    formatter
        .options_mut()
        .set_displacement_leading_zeros(false);
    let mut cursor = 0;
    for _ in 0..count {
        if !decoder.can_decode() {
            break;
        }
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            break;
        }
        let len = instruction.len();
        let raw_bytes = &bytes[cursor..cursor + len];
        cursor += len;
        let mut formatted = String::new();
        formatter.format(&instruction, &mut formatted);
        let (mnemonic, operands) = formatted.split_once(' ').unwrap_or((&formatted, ""));
        println!(
            "  {:08x}  {:<22} {}{}",
            instruction.ip(),
            hex(raw_bytes),
            mnemonic,
            if operands.is_empty() {
                String::new()
            } else {
                format!(" {operands}")
            }
        );
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
