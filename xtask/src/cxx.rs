//! C++ for user programs (Phase 8c, ADR 0017): LLVM libc++, libc++abi and
//! libunwind 18.1.3 (the version of our clang) built static against musl
//! into the cache, and the compiler driver for C++ programs.
//!
//! The source tarball's SHA-256 was taken after verifying its GPG signature
//! (key 474E 2231 6ABF 4785 A88C 6E8E A2C7 94A9 8641 9D8A, Tom Stellard, LLVM
//! release manager; expired since, valid when it signed) on 2026-12-01.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::musl::{self, TARGET};
use crate::util::{R, cache, mkdirs, output, root, run};

pub const VERSION: &str = "18.1.3";
const SHA256: &str = "2929f62d69dec0379e529eb632c40e15191e36f3bd58c2cb2df0413a0dc48651";

/// The install prefix (include/c++/v1, lib/libc++.a, libc++abi.a, libunwind.a).
pub fn ensure() -> R<PathBuf> {
    let base = cache().join(format!("libcxx-{VERSION}"));
    let prefix = base.join("install");
    let stamp = base.join(".built");
    if stamp.exists() && prefix.join("lib/libc++.a").exists() {
        return Ok(prefix);
    }
    let sysroot = musl::ensure()?;
    eprintln!("xtask: building libc++ {VERSION} for musl (once, a few minutes)");
    let _ = std::fs::remove_dir_all(&base);
    mkdirs(&base)?;
    let dl = cache().join("llvm-dl");
    mkdirs(&dl)?;
    let tarball = dl.join(format!("llvm-project-{VERSION}.src.tar.xz"));
    if !tarball.exists() {
        run(Command::new("curl")
            .args(["-sSfL", "-o"])
            .arg(&tarball)
            .arg(format!("https://github.com/llvm/llvm-project/releases/download/llvmorg-{VERSION}/llvm-project-{VERSION}.src.tar.xz")))?;
    }
    let sum = output(Command::new("sha256sum").arg(&tarball))?;
    let got = sum.split_whitespace().next().unwrap_or("");
    if got != SHA256 {
        return Err(format!("LLVM source SHA-256 mismatch: expected {SHA256}, got {got}. Not using it."));
    }
    let top = format!("llvm-project-{VERSION}.src");
    // Only what the runtimes build needs.
    let parts = ["runtimes", "cmake", "libcxx", "libcxxabi", "libunwind", "llvm/cmake", "llvm/utils/llvm-lit", "llvm/utils/lit", "third-party"];
    run(Command::new("tar").arg("-xJf").arg(&tarball).arg("-C").arg(&base).args(parts.iter().map(|p| format!("{top}/{p}"))))?;
    let res = PathBuf::from(output(Command::new("clang").arg("-print-resource-dir"))?.trim());
    // userland/include: the few Linux kernel header bits libc++ wants (musl ships none).
    let flags = format!(
        "-nostdlibinc -isystem {} -isystem {} -isystem {} -fno-pic -O2 -g",
        sysroot.join("include").display(),
        root().join("userland/include").display(),
        res.join("include").display()
    );
    let build = base.join("build");
    run(Command::new("cmake")
        .arg("-G")
        .arg("Ninja")
        .arg("-S")
        .arg(base.join(&top).join("runtimes"))
        .arg("-B")
        .arg(&build)
        .arg("-DLLVM_ENABLE_RUNTIMES=libcxx;libcxxabi;libunwind")
        .arg("-DCMAKE_BUILD_TYPE=Release")
        .arg("-DCMAKE_C_COMPILER=clang")
        .arg("-DCMAKE_CXX_COMPILER=clang++")
        .arg("-DCMAKE_AR=/usr/bin/llvm-ar")
        .arg("-DCMAKE_RANLIB=/usr/bin/llvm-ranlib")
        .arg(format!("-DCMAKE_C_COMPILER_TARGET={TARGET}"))
        .arg(format!("-DCMAKE_CXX_COMPILER_TARGET={TARGET}"))
        .arg(format!("-DCMAKE_ASM_COMPILER_TARGET={TARGET}"))
        .arg(format!("-DCMAKE_C_FLAGS={flags}"))
        .arg(format!("-DCMAKE_CXX_FLAGS={flags}"))
        .arg(format!("-DCMAKE_ASM_FLAGS={flags}"))
        .arg("-DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY")
        .arg(format!("-DCMAKE_INSTALL_PREFIX={}", prefix.display()))
        .arg("-DLIBCXX_HAS_MUSL_LIBC=ON")
        .arg("-DLIBCXX_ENABLE_SHARED=OFF")
        .arg("-DLIBCXXABI_ENABLE_SHARED=OFF")
        .arg("-DLIBUNWIND_ENABLE_SHARED=OFF")
        .arg("-DLIBCXX_USE_COMPILER_RT=ON")
        .arg("-DLIBCXXABI_USE_COMPILER_RT=ON")
        .arg("-DLIBUNWIND_USE_COMPILER_RT=ON")
        .arg("-DLIBCXXABI_USE_LLVM_UNWINDER=ON")
        .arg("-DLIBCXX_INCLUDE_TESTS=OFF")
        .arg("-DLIBCXX_INCLUDE_BENCHMARKS=OFF")
        .arg("-DLIBCXXABI_INCLUDE_TESTS=OFF")
        .arg("-DLIBUNWIND_INCLUDE_TESTS=OFF"))?;
    run(Command::new("ninja").arg("-C").arg(&build).arg("install-cxx").arg("install-cxxabi").arg("install-unwind"))?;
    std::fs::write(&stamp, SHA256).map_err(|e| e.to_string())?;
    Ok(prefix)
}

/// Compiles C++ (and C) sources into one static executable: libc++ headers
/// before musl's, then libc++ + libc++abi + libunwind + musl.
pub fn build_cxx(sources: &[&Path], out: &Path, extra_flags: &[&str]) -> R<()> {
    let sysroot = musl::ensure()?;
    let cxx = ensure()?;
    let res = PathBuf::from(output(Command::new("clang").arg("-print-resource-dir"))?.trim());
    let rt = res.join("lib/linux");
    let lib = sysroot.join("lib");
    if let Some(d) = out.parent() {
        mkdirs(d)?;
    }
    let mut c = Command::new("clang++");
    c.arg(format!("--target={TARGET}"))
        .args(["-std=c++17", "-static", "-fno-pic", "-O2", "-g", "-Wall", "-Werror", "-fuse-ld=lld", "-nostdinc", "-nostdinc++", "-nostdlib"])
        .arg("-isystem")
        .arg(cxx.join("include/c++/v1"))
        .arg("-isystem")
        .arg(sysroot.join("include"))
        .arg("-isystem")
        .arg(root().join("userland/include"))
        .arg("-isystem")
        .arg(res.join("include"))
        .args(extra_flags)
        .arg(lib.join("crt1.o"))
        .arg(lib.join("crti.o"))
        .arg(rt.join("clang_rt.crtbegin-x86_64.o"))
        .args(sources)
        .arg(cxx.join("lib/libc++.a"))
        .arg(cxx.join("lib/libc++abi.a"))
        .arg(cxx.join("lib/libunwind.a"))
        .arg(lib.join("libc.a"))
        .arg(rt.join("libclang_rt.builtins-x86_64.a"))
        .arg(rt.join("clang_rt.crtend-x86_64.o"))
        .arg(lib.join("crtn.o"))
        .arg("-o")
        .arg(out);
    run(&mut c)
}
