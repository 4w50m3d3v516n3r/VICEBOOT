//! Assembles the hand-written 6502 code in `asm/` with llvm-mos clang
//! (`mos-c64-clang`, on PATH when built through `cargo xtask`) into a static
//! library. rust-mos has no inline assembly (ADR 0037), so this is how 6502
//! code gets into a c64-rs program.
//!
//! It also turns the fonts into bytes: `font/desk.txt` for `asm/text.s`, and `font/term80.txt`, the terminal's letters
//! in 80 columns, for `asm/term80.s`.

use std::path::PathBuf;
use std::process::Command;

fn run(c: &mut Command) {
    let st = c.status().unwrap_or_else(|e| panic!("{c:?}: {e} (is the llvm-mos SDK on PATH?)"));
    assert!(st.success(), "{c:?} failed: {st}");
}

/// The lines of a letter, and the characters of the font: space to `~`, and `£` behind them.
const HEIGHT: usize = 9;
const LETTERS: usize = 96;

/// A line for each character: the character, a space, and its rows from the top, with `/` between them. Gives the font as
/// assembly: the widths, then 9 bytes for each letter.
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
    let bytes = |b: &[u8]| b.iter().map(|x| format!("${x:02x}")).collect::<Vec<_>>().join(", ");
    let mut s = String::from("; Made by build.rs from font/desk.txt.\n        .section .rodata.c64_ui_font,\"a\",@progbits\n        .globl  c64_ui_widths, c64_ui_shapes\n");
    s += &format!("c64_ui_widths:\n        .byte   {}\nc64_ui_shapes:\n", bytes(&widths));
    for shape in &shapes {
        s += &format!("        .byte   {}\n", bytes(shape));
    }
    s
}

/// The screen code of a character of `font/term80.txt`: that of the C64's lower-case set, which `c64_term_codes` in
/// `asm/term.s` gives for ASCII, and those of the lines and corners.
fn screen_code(c: char) -> u8 {
    match c {
        '@' => 0,
        'a'..='z' => c as u8 - 0x60,
        'A'..='Z' | ' '..='?' => c as u8,
        '[' => 0x1B,
        '£' => 0x1C,
        ']' => 0x1D,
        '↑' => 0x1E,
        '←' => 0x1F,
        '─' => 64,
        '│' => 93,
        '_' => 100,
        '├' => 107,
        '└' => 109,
        '┐' => 110,
        '┌' => 112,
        '┤' => 115,
        '✓' => 122,
        '┘' => 125,
        _ => panic!("font/term80.txt: {c} has no screen code"),
    }
}

/// The letters for 80 columns as assembly: 4 bytes for each of the 128 screen codes, two lines in each, the upper one
/// in bits 4 to 7. The terminal unpacks them at `$0400` when it opens.
fn term80_font(text: &str) -> String {
    let mut packed = [0u8; 512];
    let mut seen = [false; 128];
    for line in text.lines().filter(|l| !l.starts_with("//")) {
        let c = line.chars().next().expect("an empty line in font/term80.txt");
        let code = screen_code(c) as usize;
        assert!(!seen[code], "font/term80.txt: {c} twice");
        seen[code] = true;
        let rows: Vec<&str> = line[c.len_utf8() + 1..].split('/').collect();
        assert!(rows.len() == 8, "font/term80.txt: {c} needs 8 lines");
        for (row, dots) in rows.iter().enumerate() {
            assert!(dots.len() == 4, "font/term80.txt: {c}, line {row} needs 4 dots");
            let mut nibble = 0u8;
            for (i, dot) in dots.bytes().enumerate() {
                nibble |= match dot {
                    b'#' => 8 >> i,
                    b'.' => 0,
                    _ => panic!("font/term80.txt: {c}, line {row}"),
                };
            }
            packed[code * 4 + row / 2] |= if row % 2 == 0 { nibble << 4 } else { nibble };
        }
    }
    // The tests read the screen back by comparing letters: no two may look the same, and none like a space.
    for (a, glyph) in packed.chunks(4).enumerate() {
        let empty = glyph.iter().all(|b| *b == 0);
        assert!(!(seen[a] && empty && a != 0x20), "font/term80.txt: the character with the screen code {a} is empty");
        for (b, other) in packed.chunks(4).enumerate().take(a) {
            assert!(empty || glyph != other, "font/term80.txt: the characters with the screen codes {b} and {a} look the same");
        }
    }
    let mut s = String::from("; Made by build.rs from font/term80.txt.\n        .section .rodata.c64_t80_font,\"a\",@progbits\n        .globl  c64_t80_font\nc64_t80_font:\n");
    for glyph in packed.chunks(4) {
        s += &format!("        .byte   {}\n", glyph.iter().map(|x| format!("${x:02x}")).collect::<Vec<_>>().join(", "));
    }
    s
}

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=font/desk.txt");
    println!("cargo:rerun-if-changed=font/term80.txt");
    let font_s = out.join("font.s");
    std::fs::write(&font_s, font(&std::fs::read_to_string("font/desk.txt").unwrap())).unwrap();
    let term80_s = out.join("term80_font.s");
    std::fs::write(&term80_s, term80_font(&std::fs::read_to_string("font/term80.txt").unwrap())).unwrap();
    let mut objs = Vec::new();
    let mut srcs: Vec<PathBuf> = std::fs::read_dir("asm").unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "s")).collect();
    srcs.sort();
    srcs.push(font_s);
    srcs.push(term80_s);
    for src in srcs {
        println!("cargo:rerun-if-changed={}", src.display());
        let obj = out.join(src.file_stem().unwrap()).with_extension("o");
        run(Command::new(if cfg!(windows) { "mos-c64-clang.bat" } else { "mos-c64-clang" }).arg("-c").arg(&src).arg("-o").arg(&obj));
        check_opcodes(&obj, &src);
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

/// The assembler takes some modes that the 6502 doesn't have (`sty abs,x`) and writes another
/// opcode, which the processor then runs (c64-notes, 6502). Code it can't decode again is such a
/// case. Without llvm-objdump (not on PATH) there is no check.
fn check_opcodes(obj: &std::path::Path, src: &std::path::Path) {
    let Ok(out) = Command::new("llvm-objdump").arg("-d").arg(obj).output() else {
        println!("cargo:warning=llvm-objdump not found: {} not checked for opcodes the 6502 doesn't have", src.display());
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let bad: Vec<&str> = text.lines().filter(|l| l.contains("<unknown>")).collect();
    assert!(bad.is_empty(), "{}: code the 6502 doesn't have (an addressing mode it lacks?):\n{}", src.display(), bad.join("\n"));
}
