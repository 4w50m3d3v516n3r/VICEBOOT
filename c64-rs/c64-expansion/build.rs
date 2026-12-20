//! Assembles the hand-written 6502 code in `asm/` with llvm-mos clang
//! (`mos-c64-clang`, on PATH when built through `cargo xtask`) into a static
//! library. rust-mos has no inline assembly (ADR 0037), so this is how 6502
//! code gets into a c64-rs program.

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(c: &mut Command) {
    let st = c.status().unwrap_or_else(|e| panic!("{c:?}: {e} (is the llvm-mos SDK on PATH?)"));
    assert!(st.success(), "{c:?} failed: {st}");
}

fn main() {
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
    drive(&out);
    let lib = out.join("libc64expansion.a");
    let _ = std::fs::remove_file(&lib);
    run(Command::new("llvm-ar").arg("rcs").arg(&lib).args(&objs));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=c64expansion");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=asm"); // a new file in it
}

/// A tool of the llvm-mos SDK, from the folder of its `mos-c64-clang`: the system may have an `ld.lld` of its own that
/// doesn't know the 6502, and the site's rustdoc puts the system's PATH first.
fn mos_tool(name: &str) -> PathBuf {
    let clang = if cfg!(windows) { "mos-c64-clang.bat" } else { "mos-c64-clang" };
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).find(|d| d.join(clang).is_file()))
        .map(|d| d.join(&exe))
        .filter(|t| t.is_file())
        .unwrap_or_else(|| PathBuf::from(exe))
}

fn assemble(src: &Path, obj: &Path) {
    println!("cargo:rerun-if-changed={}", src.display());
    run(Command::new(if cfg!(windows) { "mos-c64-clang.bat" } else { "mos-c64-clang" }).arg("-c").arg(src).arg("-o").arg(obj));
    check_opcodes(obj, src);
}

/// The RAM disk's KERNAL drive (ADR 0083, addendum 2): `asm/ramdisk.s` and `asm/drive/*.s` linked for their fixed
/// places with `asm/drive/drive.ld`, once with each `kind_<kind>.s` (the resident part's code for an REU, a GeoRAM).
/// Into `OUT_DIR`: the work area's image (`drive-work.bin`, the same in both links: checked), the resident part's
/// (`drive-resident-reu.bin`, `drive-resident-geo.bin`), and the addresses the installer needs as Rust constants
/// (`drive_syms.rs`: each global symbol of the REU's link, in capitals; everything but the kind's code has the same
/// address in both).
fn drive(out: &Path) {
    let dir = out.join("drive");
    std::fs::create_dir_all(&dir).unwrap();
    let mut common = vec![dir.join("ramdisk.o")];
    assemble(Path::new("asm/ramdisk.s"), &common[0]);
    let mut kinds = Vec::new();
    let mut srcs: Vec<PathBuf> = std::fs::read_dir("asm/drive").unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "s")).collect();
    srcs.sort();
    for src in srcs {
        let stem = src.file_stem().unwrap().to_string_lossy().into_owned();
        let obj = dir.join(&stem).with_extension("o");
        assemble(&src, &obj);
        match stem.strip_prefix("kind_") {
            Some(kind) => kinds.push((kind.to_string(), obj)),
            None => common.push(obj),
        }
    }
    assert!(kinds.iter().map(|(k, _)| k.as_str()).eq(["geo", "reu"]), "asm/drive: kind_geo.s and kind_reu.s");
    let mut work: Option<Vec<u8>> = None;
    for (kind, obj) in &kinds {
        let elf = dir.join(format!("drive-{kind}.elf"));
        run(Command::new(mos_tool("ld.lld")).arg("-T").arg("asm/drive/drive.ld").arg("-o").arg(&elf).args(&common).arg(obj));
        let image = dir.join(format!("work-{kind}.bin"));
        run(Command::new(mos_tool("llvm-objcopy")).args(["-O", "binary", "--only-section", ".work"]).arg(&elf).arg(&image));
        let resident = out.join(format!("drive-resident-{kind}.bin"));
        run(Command::new(mos_tool("llvm-objcopy")).args(["-O", "binary", "--only-section", ".resident"]).arg(&elf).arg(&resident));
        let image = std::fs::read(&image).unwrap();
        match &work {
            Some(first) => assert!(*first == image, "the drive's work area differs between the links with kind_*.s: is code of a kind before the common part?"),
            None => work = Some(image),
        }
        if kind == "reu" {
            symbols(&elf, &out.join("drive_syms.rs"));
        }
    }
    std::fs::write(out.join("drive-work.bin"), work.unwrap()).unwrap();
    println!("cargo:rerun-if-changed=asm/drive");
}

/// The global symbols of `elf` as Rust constants, in capitals: code, data, and what the link script sets (`A`).
fn symbols(elf: &Path, to: &Path) {
    let nm = Command::new(mos_tool("llvm-nm")).arg(elf).output().unwrap_or_else(|e| panic!("llvm-nm: {e} (is the llvm-mos SDK on PATH?)"));
    assert!(nm.status.success(), "llvm-nm {}: {}", elf.display(), String::from_utf8_lossy(&nm.stderr));
    let mut rs = String::from("// Made by build.rs from the drive's link: the addresses of its global symbols.\n");
    for line in String::from_utf8_lossy(&nm.stdout).lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if let [address, kind, name] = f[..] {
            if matches!(kind, "T" | "B" | "D" | "A") && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                let address = u32::from_str_radix(address, 16).unwrap();
                rs += &format!("pub const {}: u16 = 0x{address:04X};\n", name.to_uppercase());
            }
        }
    }
    std::fs::write(to, rs).unwrap();
}

/// The assembler takes some modes that the 6502 doesn't have (`sty abs,x`) and writes another
/// opcode, which the processor then runs (c64-notes, 6502). Code it can't decode again is such a
/// case. Without llvm-objdump (not on PATH) there is no check.
fn check_opcodes(obj: &std::path::Path, src: &std::path::Path) {
    let Ok(out) = Command::new(mos_tool("llvm-objdump")).arg("-d").arg(obj).output() else {
        println!("cargo:warning=llvm-objdump not found: {} not checked for opcodes the 6502 doesn't have", src.display());
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let bad: Vec<&str> = text.lines().filter(|l| l.contains("<unknown>")).collect();
    assert!(bad.is_empty(), "{}: code the 6502 doesn't have (an addressing mode it lacks?):\n{}", src.display(), bad.join("\n"));
}
