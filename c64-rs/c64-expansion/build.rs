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
    // The folder of the source for its `.include`s (asm/drive/drive.inc).
    run(Command::new(if cfg!(windows) { "mos-c64-clang.bat" } else { "mos-c64-clang" }).arg("-I").arg(src.parent().unwrap()).arg("-c").arg(src).arg("-o").arg(obj));
    check_opcodes(obj, src);
}

/// The RAM disk's KERNAL drive (ADR 0083, addendum 2): `asm/ramdisk.s` and `asm/drive/*.s` linked for their fixed
/// places with `asm/drive/drive.ld`, for each `kind_<kind>.s` (the resident part's code for an REU, a GeoRAM) and each
/// overlay `ovl_<name>.s` (what only some operations need, in the work area after its common part). Into `OUT_DIR`:
/// the common part's image (`drive-work.bin`), the resident part's (`drive-resident-reu.bin`,
/// `drive-resident-geo.bin`), each overlay's (`drive-ovl-<name>.bin`, in the order of their names), and the addresses
/// the installer needs as Rust constants (`drive_syms.rs`: the global symbols of the common and the resident part in
/// the REU's links, in capitals, and the GeoRAM's own (`r_swap_geo`)). The common part is the same in every link, the
/// resident part in every link of its kind, an overlay in every link with it: checked.
fn drive(out: &Path) {
    let dir = out.join("drive");
    std::fs::create_dir_all(&dir).unwrap();
    let mut common = vec![dir.join("ramdisk.o")];
    assemble(Path::new("asm/ramdisk.s"), &common[0]);
    let (mut kinds, mut overlays) = (Vec::new(), Vec::new());
    let mut srcs: Vec<PathBuf> = std::fs::read_dir("asm/drive").unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "s")).collect();
    srcs.sort();
    for src in srcs {
        let stem = src.file_stem().unwrap().to_string_lossy().into_owned();
        let obj = dir.join(&stem).with_extension("o");
        assemble(&src, &obj);
        if let Some(kind) = stem.strip_prefix("kind_") {
            kinds.push((kind.to_string(), obj));
        } else if let Some(name) = stem.strip_prefix("ovl_") {
            overlays.push((name.to_string(), obj));
        } else {
            common.push(obj);
        }
    }
    assert!(kinds.iter().map(|(k, _)| k.as_str()).eq(["geo", "reu"]), "asm/drive: kind_geo.s and kind_reu.s");
    // OVL_COMMAND, OVL_LOAD and OVL_OPEN in drive.inc, and the installer's order.
    assert!(overlays.iter().map(|(o, _)| o.as_str()).eq(["command", "load", "open"]), "asm/drive: the overlays of drive.inc");
    let section = |elf: &Path, name: &str| {
        let bin = elf.with_extension(name.trim_start_matches('.'));
        run(Command::new(mos_tool("llvm-objcopy")).args(["-O", "binary", "--only-section", name]).arg(elf).arg(&bin));
        std::fs::read(&bin).unwrap()
    };
    let mut work: Option<Vec<u8>> = None;
    let mut ovl_images: Vec<Option<Vec<u8>>> = vec![None; overlays.len()];
    let mut syms = Vec::new();
    for (kind, kobj) in &kinds {
        let mut resident: Option<Vec<u8>> = None;
        for (i, (name, oobj)) in overlays.iter().enumerate() {
            let elf = dir.join(format!("drive-{kind}-{name}.elf"));
            run(Command::new(mos_tool("ld.lld")).arg("-T").arg("asm/drive/drive.ld").arg("-o").arg(&elf).args(&common).arg(kobj).arg(oobj));
            for (part, image, what) in [(".work", &mut work, "the common part differs between links: is code of a kind or an overlay in a section of the common part?"),
                (".resident", &mut resident, "the resident part differs between the links with the overlays"),
                (".ovl", &mut ovl_images[i], "an overlay differs between the links with kind_*.s")]
            {
                let bytes = section(&elf, part);
                if let Some(first) = image.as_ref() {
                    assert!(*first == bytes, "{what}");
                } else {
                    *image = Some(bytes);
                }
            }
            if i == 0 {
                syms.push(symbols(&elf));
            }
        }
        std::fs::write(out.join(format!("drive-resident-{kind}.bin")), resident.unwrap()).unwrap();
    }
    for ((name, _), image) in overlays.iter().zip(ovl_images) {
        std::fs::write(out.join(format!("drive-ovl-{name}.bin")), image.unwrap()).unwrap();
    }
    // The overlay's symbols are not the installer's; the GeoRAM's link (first) has its own only where the REU's has
    // nothing of the name (r_swap_geo).
    let (geo, reu) = (&syms[0], &syms[1]);
    let at = |n: &str| reu.iter().find(|(r, _)| r == n).map(|(_, a)| *a).unwrap();
    let ovl = at("drv_common_top")..at("drv_work_top");
    let mut rs = String::from("// Made by build.rs from the drive's links: the addresses of their global symbols.\n");
    for (name, address) in reu.iter().chain(geo.iter().filter(|(n, _)| !reu.iter().any(|(r, _)| r == n))) {
        // The overlay's own lie after its start (only drv_common_top is there: the jump table has no labels).
        if !(ovl.start < *address && *address < ovl.end) {
            rs += &format!("pub const {}: u16 = 0x{address:04X};\n", name.to_uppercase());
        }
    }
    std::fs::write(out.join("drive_syms.rs"), rs).unwrap();
    std::fs::write(out.join("drive-work.bin"), work.unwrap()).unwrap();
    println!("cargo:rerun-if-changed=asm/drive");
}

/// The global symbols of `elf` with their addresses: code, data, and what the link script sets (`A`).
fn symbols(elf: &Path) -> Vec<(String, u32)> {
    let nm = Command::new(mos_tool("llvm-nm")).arg(elf).output().unwrap_or_else(|e| panic!("llvm-nm: {e} (is the llvm-mos SDK on PATH?)"));
    assert!(nm.status.success(), "llvm-nm {}: {}", elf.display(), String::from_utf8_lossy(&nm.stderr));
    let mut syms = Vec::new();
    for line in String::from_utf8_lossy(&nm.stdout).lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if let [address, kind, name] = f[..] {
            if matches!(kind, "T" | "B" | "D" | "A") && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                let address = u32::from_str_radix(address, 16).unwrap();
                syms.push((name.to_string(), address));
            }
        }
    }
    syms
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
