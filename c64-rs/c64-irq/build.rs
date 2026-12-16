//! Assembles `asm/*.s` like c64-mem's build script, and refuses to build a
//! program whose functions would share static stack frames with its
//! interrupt handlers.

use std::path::PathBuf;
use std::process::Command;

fn run(c: &mut Command) {
    let st = c.status().unwrap_or_else(|e| panic!("{c:?}: {e} (is the llvm-mos SDK on PATH?)"));
    assert!(st.success(), "{c:?} failed: {st}");
}

fn main() {
    // With static frames, a function called by the main program and by a
    // handler has its local variables at the same addresses both times: the
    // handler overwrites those of the interrupted call. rust-mos has no
    // attribute to mark a handler, so the compiler can't know (ADR 0040).
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");
    let flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    // Building the documentation on a PC needs no 6502 flags.
    let for_6502 = std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "mos");
    assert!(
        !for_6502 || flags.contains("-static-stack"),
        "c64-irq needs static stack frames off. In .cargo/config.toml:\n\
         [target.mos-unknown-none]\nrustflags = [\"-C\", \"target-feature=-static-stack\"]"
    );

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut objs = Vec::new();
    let mut srcs: Vec<PathBuf> = std::fs::read_dir("asm").unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "s")).collect();
    srcs.sort();
    for src in srcs {
        println!("cargo:rerun-if-changed={}", src.display());
        let obj = out.join(src.file_stem().unwrap()).with_extension("o");
        run(Command::new(if cfg!(windows) { "mos-c64-clang.bat" } else { "mos-c64-clang" }).arg("-c").arg(&src).arg("-o").arg(&obj));
        check_opcodes(&obj, &src);
        objs.push(obj);
    }
    let lib = out.join("libc64irq.a");
    let _ = std::fs::remove_file(&lib);
    run(Command::new("llvm-ar").arg("rcs").arg(&lib).args(&objs));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=c64irq");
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
