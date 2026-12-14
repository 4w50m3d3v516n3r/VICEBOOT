//! Assembles the hand-written 6502 code in `asm/` with llvm-mos clang
//! (`mos-c64-clang`, on PATH when built through `cargo xtask`) into a static
//! library. rust-mos has no inline assembly (ADR 0037), so this is how 6502
//! code gets into a c64-rs program.
//!
//! It also turns the font, `font/desk.txt`, into bytes.

use std::path::PathBuf;
use std::process::Command;

fn run(c: &mut Command) {
    let st = c.status().unwrap_or_else(|e| panic!("{c:?}: {e} (is the llvm-mos SDK on PATH?)"));
    assert!(st.success(), "{c:?} failed: {st}");
}

/// The lines of a letter, and the characters of the font: space to `~`, and `£` behind them.
const HEIGHT: usize = 9;
const LETTERS: usize = 96;

/// A line for each character: the character, a space, and its rows from the top, with `/` between them.
fn font(text: &str) -> String {
    let mut shapes = vec![[0u8; HEIGHT]; LETTERS];
    let mut widths = vec![0u8; LETTERS];
    widths[0] = 3; // the space
    for line in text.lines() {
        let c = line.chars().next().expect("an empty line in the font");
        let at = if c == '£' { 95 } else { c as usize - 32 };
        let rows: Vec<&str> = line[c.len_utf8() + 1..].split('/').collect();
        assert!(widths[at] == 0 && rows.len() <= HEIGHT && rows[0].len() <= 7, "the font: {c}");
        widths[at] = rows[0].len() as u8;
        for (row, dots) in rows.iter().enumerate() {
            assert!(dots.len() == rows[0].len(), "the font: {c}, row {row}");
            for (i, dot) in dots.bytes().enumerate() {
                shapes[at][row] |= match dot {
                    b'#' => 0x80 >> i,
                    b'.' => 0,
                    _ => panic!("the font: {c}, row {row}"),
                };
            }
        }
    }
    assert!(widths.iter().all(|w| *w != 0), "the font: a character is missing");
    format!("static SHAPES: [[u8; {HEIGHT}]; {LETTERS}] = {shapes:?};\nstatic WIDTHS: [u8; {LETTERS}] = {widths:?};\n")
}

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=font/desk.txt");
    std::fs::write(out.join("font.rs"), font(&std::fs::read_to_string("font/desk.txt").unwrap())).unwrap();
    let mut objs = Vec::new();
    let mut srcs: Vec<PathBuf> = std::fs::read_dir("asm").unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "s")).collect();
    srcs.sort();
    for src in srcs {
        println!("cargo:rerun-if-changed={}", src.display());
        let obj = out.join(src.file_stem().unwrap()).with_extension("o");
        run(Command::new("mos-c64-clang").arg("-c").arg(&src).arg("-o").arg(&obj));
        objs.push(obj);
    }
    let lib = out.join("libc64ui.a");
    let _ = std::fs::remove_file(&lib);
    run(Command::new("llvm-ar").arg("rcs").arg(&lib).args(&objs));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=c64ui");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=asm"); // a new file in it
}
