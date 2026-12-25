//! Gives the program for Windows an icon, and says in its properties what it is. And has a
//! library wait until somebody needs it.
//!
//! Microsoft has a compiler for such resources. It would be one more thing to
//! install, and the file that the linker wants from it is simple.

use std::{env, error::Error, fs, path::Path};

const ICO: &str = "../../packaging/windows/oriel.ico";

/// The numbers for the kinds of resources.
const ICON: u16 = 3;
const ICONS: u16 = 14;
const VERSION: u16 = 16;
/// American English. The system takes it for everybody if there is nothing else.
const ENGLISH: u16 = 0x0409;
/// Text is in UTF-16.
const UNICODE: u16 = 1200;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICO}");
    // Other linkers do not know these files.
    if env::var("CARGO_CFG_WINDOWS").is_err() || env::var("CARGO_CFG_TARGET_ENV")? != "msvc" {
        return Ok(());
    }
    let mut all = resource(0, 0, &[]);
    let ico = fs::read(ICO)?;
    let mut icons = ico[..6].to_vec();
    for (number, about) in (1..).zip(ico[6..].chunks(16).take(usize::from(ico[4]))) {
        let place = |at: usize| u32::from_le_bytes(about[at..at + 4].try_into().unwrap()) as usize;
        let (length, start) = (place(8), place(12));
        all.extend(resource(ICON, number, &ico[start..start + length]));
        icons.extend(&about[..12]);
        icons.extend(number.to_le_bytes());
    }
    all.extend(resource(ICONS, 1, &icons));
    all.extend(resource(VERSION, 1, &version()?));
    let file = Path::new(&env::var("OUT_DIR")?).join("oriel.res");
    fs::write(&file, all)?;
    println!("cargo:rustc-link-arg-bins={}", file.display());
    // Only screen readers need this one.
    for arg in ["/DELAYLOAD:uiautomationcore.dll", "delayimp.lib"] {
        println!("cargo:rustc-link-arg-bins={arg}");
    }
    Ok(())
}

/// One resource. Files begin with an empty one.
fn resource(kind: u16, number: u16, data: &[u8]) -> Vec<u8> {
    let mut all = Vec::new();
    all.extend((data.len() as u32).to_le_bytes());
    // The length of this head.
    all.extend(32_u32.to_le_bytes());
    // Both would be names without the first number.
    for id in [0xFFFF, kind, 0xFFFF, number] {
        all.extend(id.to_le_bytes());
    }
    all.extend(0_u32.to_le_bytes());
    all.extend(0_u16.to_le_bytes());
    all.extend(if kind == 0 { 0 } else { ENGLISH }.to_le_bytes());
    all.extend([0; 8]);
    all.extend(data);
    pad(&mut all);
    all
}

/// Everything begins at a multiple of four.
fn pad(all: &mut Vec<u8>) {
    all.resize(all.len().next_multiple_of(4), 0);
}

/// What the properties of the file say.
fn version() -> Result<Vec<u8>, Box<dyn Error>> {
    let version = env::var("CARGO_PKG_VERSION")?;
    let part = |name: &str| {
        env::var(format!("CARGO_PKG_VERSION_{name}"))?
            .parse::<u32>()
            .map_err(Box::<dyn Error>::from)
    };
    let high = part("MAJOR")? << 16 | part("MINOR")?;
    let low = part("PATCH")? << 16;
    let mut numbers = Vec::new();
    // What this is, its own version, the version of the file and of the product, that
    // it is a program for Windows, and no date.
    for number in [
        0xFEEF_04BD,
        0x0001_0000,
        high,
        low,
        high,
        low,
        0x3F,
        0,
        0x0004_0004,
        1,
        0,
        0,
        0,
    ] {
        numbers.extend(u32::to_le_bytes(number));
    }
    let texts = [
        ("FileDescription", "Oriel"),
        ("FileVersion", &version),
        ("InternalName", "oriel"),
        ("LegalCopyright", "MIT license"),
        ("OriginalFilename", "oriel.exe"),
        ("ProductName", "Oriel"),
        ("ProductVersion", &version),
    ];
    let texts = texts.map(|(name, text)| {
        let text = wide(text);
        block(name, 1, text.len() / 2, &text, &[])
    });
    let language = format!("{ENGLISH:04X}{UNICODE:04X}");
    let table = block(&language, 1, 0, &[], &texts);
    let mut translation = ENGLISH.to_le_bytes().to_vec();
    translation.extend(UNICODE.to_le_bytes());
    let translation = block("Translation", 0, translation.len(), &translation, &[]);
    let parts = [
        block("StringFileInfo", 1, 0, &[], &[table]),
        block("VarFileInfo", 1, 0, &[], &[translation]),
    ];
    Ok(block("VS_VERSION_INFO", 0, numbers.len(), &numbers, &parts))
}

/// A part of what the properties say, with a name, a value and parts of its own.
/// The kind is one for text. Its length is counted in letters, and not in bytes.
fn block(name: &str, kind: u16, length: usize, value: &[u8], parts: &[Vec<u8>]) -> Vec<u8> {
    let mut all = vec![0; 2];
    all.extend((length as u16).to_le_bytes());
    all.extend(kind.to_le_bytes());
    all.extend(wide(name));
    pad(&mut all);
    all.extend(value);
    for part in parts {
        pad(&mut all);
        all.extend(part);
    }
    let length = (all.len() as u16).to_le_bytes();
    all[..2].copy_from_slice(&length);
    all
}

/// Text the way Windows has it, with a zero at the end.
fn wide(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}
