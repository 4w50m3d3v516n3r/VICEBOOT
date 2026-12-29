//! VICE x64sc for VICEBOOT (Phase 9, ADR 0018): a static x86_64-linux-musl
//! build of the pristine `vice/` tree with our arch overlay (`vice-port/`).
//!
//! - `vice/` is never modified. It is mirrored into the cache, then the
//!   overlay files replace their counterparts in `src/arch/headless/`.
//! - VICE's autoconf build runs with two compiler wrappers (`vb-cc`,
//!   `vb-c++`) that compile and link against musl, libc++ and zlib from the
//!   cache, so `./configure` treats it as a normal cross build.
//! - zlib (VICE needs it: compressed disk images, snapshots) is built from
//!   the pinned release. The tarball's SHA-256 was taken after verifying its
//!   GPG signature (key 5ED4 6A67 21D3 6558 7791 E2AA 783F CD8E 58BC AFBA,
//!   Mark Adler) on 2026-12-01.
//!
//! - The settings menu (Phase 10, ADR 0019) is `libvbui.a`: our engine
//!   (`vice-port/vbui/`) plus VICE's own SDL menu definitions, copied
//!   unchanged from the pristine tree (`vice-port/vbui/sdl-files.txt`) into
//!   `src/arch/headless/vbui/`, built with the headless library's flags and
//!   linked into x64sc.
//!
//! The same binary runs on Linux (WSL) and on VICEBOOT; tests compare both.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::musl::{self, TARGET};
use crate::util::{R, cache, mkdirs, output, root, run};

const ZLIB_VERSION: &str = "1.3.1";
const ZLIB_SHA256: &str = "9a93b2b7dfdac77ceba5a558a580e74667dd6fede4585b91eefb60f03b72df23";
/// TLS for curl (WiC64 HTTPS). 3.6 is the LTS line; dual Apache-2.0 OR
/// GPL-2.0-or-later. SHA-256 from the release's checksum file (docs/resources.md).
const MBEDTLS_VERSION: &str = "3.6.8";
const MBEDTLS_SHA256: &str = "bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b";
/// libcurl for VICE's WiC64 emulation. GPG signature checked once
/// (Daniel Stenberg, 27ED EAF2 2F3A BCEB 50DB 9A12 5CC9 08FD B71E 12C2),
/// pinned by SHA-256 (docs/resources.md).
const CURL_VERSION: &str = "8.23.0";
/// curl configure overrides. No alarm(): without the threaded resolver curl
/// would bound name lookups with SIGALRM (setitimer), which VICEBOOT doesn't
/// deliver; musl's resolver timeout bounds them instead (ADR 0020).
const CURL_CACHE_VARS: &[&str] = &["curl_disallow_alarm=yes"];
const CURL_SHA256: &str = "e3de77cfa6367083c776a26647fc9f633b538c06c3baa73d931a252ac8f72b49";

/// configure options. Everything VICEBOOT has no use for, or that needs
/// libraries we don't build, is off. Sound goes through our own device
/// (`-sounddev viceboot`, registered by the overlay's ui.c).
const CONFIGURE_ARGS: &[&str] = &[
    "--enable-headlessui",
    "--without-alsa",
    "--without-pulse",
    "--without-png",
    "--without-gif",
    // WiC64 (docs/vice-features.md F2/F3): curl + mbedTLS built below.
    "--with-libcurl",
    "--disable-html-docs",
    "--disable-pdf-docs",
    // Real drives through a USB adapter (Phase 11.1, ADR 0031): OpenCBM is vbui/opencbm_vb.c, found by
    // vice-port/arch/shared/dynlib.c.
    "--enable-realdevice",
    "--disable-hardsid",
    "--disable-ethernet",
    "--disable-ipv6",
    "--disable-openmp",
];
const CFLAGS: &str = "-O2 -g";

/// Source files VICE's build rewrites (from svn/git information).
const REGENERATED: &[&str] = &["src/debug.h", "src/version.h"];

/// Files of VICE's `data/C64` the emulator loads at start (palettes, symbols,
/// default keyboard is not needed: input arrives as C64 matrix positions).
/// The palettes are the ones the settings menu offers (vice-port/vbui/vbui_main.c).
const DATA_C64: &[&str] = &[
    "pepto-pal.vpl",
    "pepto-palold.vpl",
    "pepto-ntsc.vpl",
    "pepto-ntsc-sony.vpl",
    "colodore.vpl",
    "community-colors.vpl",
    "vice.vpl",
    "ccs64.vpl",
    "frodo.vpl",
    "godot.vpl",
    "pc64.vpl",
    "palette_6569R5_v1r.vpl",
    "palette_C64_amber.vpl",
    "palette_C64_green.vpl",
    "default.vrs",
    "c64mem.sym",
];

fn clang_res() -> R<PathBuf> {
    Ok(PathBuf::from(output(Command::new("clang").arg("-print-resource-dir"))?.trim()))
}

/// zlib, static, built against musl. Returns its install prefix.
pub fn zlib() -> R<PathBuf> {
    let base = cache().join(format!("zlib-{ZLIB_VERSION}"));
    let prefix = base.join("install");
    let stamp = base.join(".built");
    if stamp.exists() && prefix.join("lib/libz.a").exists() {
        return Ok(prefix);
    }
    let sysroot = musl::ensure()?;
    eprintln!("xtask: building zlib {ZLIB_VERSION} for musl (once)");
    let _ = std::fs::remove_dir_all(&base);
    mkdirs(&base)?;
    let dl = cache().join("zlib-dl");
    mkdirs(&dl)?;
    let tarball = dl.join(format!("zlib-{ZLIB_VERSION}.tar.gz"));
    if !tarball.exists() {
        run(Command::new("curl")
            .args(["-sSfL", "-o"])
            .arg(&tarball)
            .arg(format!("https://github.com/madler/zlib/releases/download/v{ZLIB_VERSION}/zlib-{ZLIB_VERSION}.tar.gz")))?;
    }
    let sum = output(Command::new("sha256sum").arg(&tarball))?;
    let got = sum.split_whitespace().next().unwrap_or("");
    if got != ZLIB_SHA256 {
        return Err(format!("zlib tarball SHA-256 mismatch: expected {ZLIB_SHA256}, got {got}. Not using it."));
    }
    run(Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&base))?;
    let src = base.join(format!("zlib-{ZLIB_VERSION}"));
    let res = clang_res()?;
    run(Command::new("./configure")
        .current_dir(&src)
        .env("CC", format!("clang --target={TARGET}"))
        .env("AR", "llvm-ar")
        .env("RANLIB", "llvm-ranlib")
        .env("CFLAGS", format!("-O2 -g -fno-pic -nostdinc -isystem {} -isystem {}", sysroot.join("include").display(), res.join("include").display()))
        .arg(format!("--prefix={}", prefix.display()))
        .arg("--static"))?;
    let jobs = jobs();
    run(Command::new("make").current_dir(&src).arg(format!("-j{jobs}")).arg("libz.a"))?;
    run(Command::new("make").current_dir(&src).arg("install"))?;
    std::fs::write(&stamp, ZLIB_SHA256).map_err(|e| e.to_string())?;
    Ok(prefix)
}

/// Downloads `url` into `cache/<dl>/` once and checks its SHA-256.
pub fn fetch_pinned(dl: &str, url: &str, sha256: &str) -> R<PathBuf> {
    let dir = cache().join(dl);
    mkdirs(&dir)?;
    let name = url.rsplit('/').next().ok_or("bad url")?;
    let file = dir.join(name);
    if !file.exists() {
        run(Command::new("curl").args(["-sSfL", "-o"]).arg(&file).arg(url))?;
    }
    let sum = output(Command::new("sha256sum").arg(&file))?;
    let got = sum.split_whitespace().next().unwrap_or("");
    if got != sha256 {
        let _ = std::fs::remove_file(&file);
        return Err(format!("{name}: SHA-256 mismatch: expected {sha256}, got {got}. Not using it."));
    }
    Ok(file)
}

/// mbedTLS for musl (static libraries + headers); returns the install prefix.
pub fn mbedtls() -> R<PathBuf> {
    let base = cache().join(format!("mbedtls-{MBEDTLS_VERSION}"));
    let prefix = base.join("install");
    let stamp = base.join(".built");
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(MBEDTLS_SHA256) && prefix.join("lib/libmbedtls.a").exists() {
        return Ok(prefix);
    }
    let bin = wrappers()?;
    let tarball = fetch_pinned(
        "mbedtls-dl",
        &format!("https://github.com/Mbed-TLS/mbedtls/releases/download/mbedtls-{MBEDTLS_VERSION}/mbedtls-{MBEDTLS_VERSION}.tar.bz2"),
        MBEDTLS_SHA256,
    )?;
    eprintln!("xtask: building mbedTLS {MBEDTLS_VERSION} for musl (once)");
    let _ = std::fs::remove_dir_all(&base);
    mkdirs(&base)?;
    run(Command::new("tar").arg("-xjf").arg(&tarball).arg("-C").arg(&base))?;
    let src = base.join(format!("mbedtls-{MBEDTLS_VERSION}"));
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    run(Command::new("make")
        .current_dir(src.join("library"))
        .env("PATH", &path)
        .arg(format!("-j{}", jobs()))
        .args(["CC=vb-cc", "AR=llvm-ar", "CFLAGS=-O2 -g"])
        .args(["libmbedcrypto.a", "libmbedx509.a", "libmbedtls.a"]))?;
    mkdirs(&prefix.join("lib"))?;
    for l in ["libmbedcrypto.a", "libmbedx509.a", "libmbedtls.a"] {
        std::fs::copy(src.join("library").join(l), prefix.join("lib").join(l)).map_err(|e| format!("copy {l}: {e}"))?;
    }
    run(Command::new("cp").arg("-r").arg(src.join("include")).arg(&prefix))?;
    std::fs::write(&stamp, MBEDTLS_SHA256).map_err(|e| e.to_string())?;
    Ok(prefix)
}

/// libcurl for musl with mbedTLS and zlib, no threads (the threaded resolver
/// needs them; VICEBOOT has none), IPv4 only; returns the install prefix.
pub fn curl() -> R<PathBuf> {
    let base = cache().join(format!("curl-{CURL_VERSION}"));
    let prefix = base.join("install");
    let stamp = base.join(".built");
    let tls = mbedtls()?;
    let want = format!("{CURL_SHA256} {MBEDTLS_SHA256} {CURL_CACHE_VARS:?}");
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(want.as_str()) && prefix.join("lib/libcurl.a").exists() {
        return Ok(prefix);
    }
    let bin = wrappers()?;
    let z = zlib()?;
    let tarball = fetch_pinned("curl-dl", &format!("https://curl.se/download/curl-{CURL_VERSION}.tar.gz"), CURL_SHA256)?;
    eprintln!("xtask: building curl {CURL_VERSION} for musl (once)");
    let _ = std::fs::remove_dir_all(&base);
    mkdirs(&base)?;
    run(Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&base))?;
    let src = base.join(format!("curl-{CURL_VERSION}"));
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    run(Command::new("./configure")
        .current_dir(&src)
        .env("PATH", &path)
        .env("PKG_CONFIG_LIBDIR", "/nonexistent")
        .env("PKG_CONFIG_PATH", "")
        .arg(format!("--host={TARGET}"))
        .args(["CC=vb-cc", "AR=llvm-ar", "RANLIB=llvm-ranlib", "CFLAGS=-O2 -g"])
        .args(CURL_CACHE_VARS)
        .arg(format!("--prefix={}", prefix.display()))
        .arg(format!("--with-mbedtls={}", tls.display()))
        .arg(format!("--with-zlib={}", z.display()))
        .args([
            "--disable-shared",
            "--enable-static",
            "--disable-threaded-resolver",
            "--disable-ipv6",
            "--disable-ldap",
            "--disable-ldaps",
            "--disable-docs",
            "--disable-manual",
            "--without-ca-bundle",
            "--without-ca-path",
            "--without-libpsl",
            "--without-brotli",
            "--without-zstd",
            "--without-libidn2",
            "--without-nghttp2",
            "--without-nghttp3",
            "--without-ngtcp2",
            "--without-libssh2",
            "--without-librtmp",
        ]))?;
    run(Command::new("make").current_dir(src.join("lib")).env("PATH", &path).arg(format!("-j{}", jobs())).arg("libcurl.la"))?;
    run(Command::new("make").current_dir(src.join("lib")).env("PATH", &path).arg("install"))?;
    run(Command::new("make").current_dir(src.join("include")).env("PATH", &path).arg("install"))?;
    std::fs::write(&stamp, &want).map_err(|e| e.to_string())?;
    Ok(prefix)
}

fn jobs() -> String {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).to_string()
}

/// Writes `path` only if its content differs (keeps mtimes stable for make).
fn write_if_changed(path: &Path, data: &[u8]) -> R<bool> {
    if std::fs::read(path).ok().as_deref() == Some(data) {
        return Ok(false);
    }
    if let Some(d) = path.parent() {
        mkdirs(d)?;
    }
    std::fs::write(path, data).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(true)
}

/// The `vb-cc` / `vb-c++` wrappers; returns their directory.
fn wrappers() -> R<PathBuf> {
    let sysroot = musl::ensure()?;
    let cxx = crate::cxx::ensure()?;
    let z = zlib()?;
    let res = clang_res()?;
    let rt = res.join("lib/linux");
    let lib = sysroot.join("lib");
    let d = |p: &Path| p.display().to_string();
    let c_inc = format!(
        "-isystem {} -isystem {} -isystem {} -isystem {}",
        d(&sysroot.join("include")),
        d(&z.join("include")),
        d(&root().join("userland/include")),
        d(&res.join("include"))
    );
    let start = format!("{} {} {}", d(&lib.join("crt1.o")), d(&lib.join("crti.o")), d(&rt.join("clang_rt.crtbegin-x86_64.o")));
    let end = format!(
        "{} {} {} {}",
        d(&lib.join("libc.a")),
        d(&rt.join("libclang_rt.builtins-x86_64.a")),
        d(&rt.join("clang_rt.crtend-x86_64.o")),
        d(&lib.join("crtn.o"))
    );
    let link = format!("-static -fuse-ld=lld -nostdlib -L{} -L{}", d(&lib), d(&z.join("lib")));
    let script = |drv: &str, inc: &str, libs: &str| {
        format!(
            "#!/bin/sh\n# VICEBOOT cross compiler wrapper (generated by xtask/src/vice.rs): static {TARGET}.\nlink=1\nfor a in \"$@\"; do case \"$a\" in -c|-E|-S|-M|-MM) link=0;; esac; done\nif [ $link = 1 ]; then\n  exec {drv} --target={TARGET} -fno-pic {inc} {link} {start} \"$@\" {libs}{end}\nelse\n  exec {drv} --target={TARGET} -fno-pic {inc} \"$@\"\nfi\n"
        )
    };
    let cxx_inc = format!("-nostdinc -nostdinc++ -isystem {} {c_inc}", d(&cxx.join("include/c++/v1")));
    let cxx_libs = format!("{} {} {} ", d(&cxx.join("lib/libc++.a")), d(&cxx.join("lib/libc++abi.a")), d(&cxx.join("lib/libunwind.a")));
    let bin = cache().join("vbtool/bin");
    for (name, body) in [("vb-cc", script("clang", &format!("-nostdinc {c_inc}"), "")), ("vb-c++", script("clang++", &cxx_inc, &cxx_libs))] {
        let p = bin.join(name);
        write_if_changed(&p, body.as_bytes())?;
        run(Command::new("chmod").arg("+x").arg(&p))?;
    }
    Ok(bin)
}

/// The files `vice-port/patches/*.patch` change (unified diffs, `-p1` against
/// `vice/`, applied in name order), with their patched contents: (path under
/// the VICE tree, contents). Small fixes stay patches instead of whole-file
/// overlays, so they can go upstream. The pristine `vice/` is never touched.
fn patched_files() -> R<Vec<(PathBuf, Vec<u8>)>> {
    let dir = root().join("vice-port/patches");
    let mut patches: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "patch")).collect(),
        Err(_) => return Ok(Vec::new()),
    };
    patches.sort();
    let work = cache().join("vice-patched");
    let _ = std::fs::remove_dir_all(&work);
    let mut files: Vec<PathBuf> = Vec::new();
    for p in &patches {
        let text = std::fs::read_to_string(p).map_err(|e| format!("read {}: {e}", p.display()))?;
        for l in text.lines().filter_map(|l| l.strip_prefix("+++ b/")) {
            let f = PathBuf::from(l.split('\t').next().unwrap_or(l).trim());
            if !files.contains(&f) {
                let dst = work.join(&f);
                mkdirs(dst.parent().unwrap())?;
                crate::util::copy(&root().join("vice").join(&f), &dst)?;
                files.push(f);
            }
        }
        run(Command::new("patch").args(["-p1", "--quiet", "--forward", "--no-backup-if-mismatch", "-d"]).arg(&work).arg("-i").arg(p))
            .map_err(|e| format!("patch {} does not apply: {e}", p.display()))?;
    }
    files
        .into_iter()
        .map(|f| {
            let d = std::fs::read(work.join(&f)).map_err(|e| format!("read patched {}: {e}", f.display()))?;
            Ok((f, d))
        })
        .collect()
}

/// Overlay files: (path under vice-port/, path under the VICE tree).
fn overlay() -> Vec<(PathBuf, PathBuf)> {
    let p = root().join("vice-port");
    let mut v = Vec::new();
    for f in ["archdep.h", "video.c", "vsyncarch.c", "ui.c", "videoarch.h", "mousedrv.c"] {
        v.push((p.join("arch/headless").join(f), PathBuf::from("src/arch/headless").join(f)));
    }
    v.push((p.join("include/viceboot.h"), PathBuf::from("src/arch/headless/viceboot.h")));
    // VICE's OpenCBM functions on /dev/iec0 (`vbui/opencbm_vb.c`, Phase 11.1, ADR 0031).
    v.push((p.join("include/opencbm_vb.h"), PathBuf::from("src/arch/headless/opencbm_vb.h")));
    // ... and its 13 functions handed to VICE's src/opencbmlib.c in place of a library (VICE is static).
    v.push((p.join("arch/shared/dynlib.c"), PathBuf::from("src/arch/shared/dynlib.c")));
    v
}

/// Settings UI files (ADR 0019): (source, path under the VICE tree). Our
/// engine from `vice-port/vbui/`, and the pristine VICE files listed in
/// `vice-port/vbui/sdl-files.txt`, all into `src/arch/headless/vbui/`.
fn vbui_files() -> R<Vec<(PathBuf, PathBuf)>> {
    let dir = root().join("vice-port/vbui");
    let to = PathBuf::from("src/arch/headless/vbui");
    let mut v = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for n in names {
        if n.ends_with(".c") || n.ends_with(".h") || n.ends_with(".mk") {
            v.push((dir.join(&n), to.join(&n)));
        }
    }
    let list = std::fs::read_to_string(dir.join("sdl-files.txt")).map_err(|e| e.to_string())?;
    for l in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let name = Path::new(l).file_name().ok_or_else(|| format!("sdl-files.txt: bad line {l}"))?;
        if v.iter().any(|(_, t): &(PathBuf, PathBuf)| t.file_name() == Some(name)) {
            return Err(format!("sdl-files.txt: {l} clashes with a file of the same name"));
        }
        v.push((root().join("vice/src").join(l), to.join(name)));
    }
    Ok(v)
}

/// Builds x64sc (incremental) and returns the stripped binary.
pub fn x64sc() -> R<PathBuf> {
    crate::util::require_linux()?;
    let bin = wrappers()?;
    let base = cache().join("vice-build");
    let tree = base.join("src");
    mkdirs(&tree)?;
    // Mirror the pristine source. rsync keeps mtimes, so make rebuilds only
    // what changed; files the build generates aren't in the source and stay.
    // The overlay's targets are left out, so they keep the overlay version.
    let mut rs = Command::new("rsync");
    rs.args(["-a", "--omit-dir-times", "--itemize-changes"]);
    for (_, to) in overlay() {
        rs.arg(format!("--exclude=/{}", to.display()));
    }
    let patched = patched_files()?;
    for (to, _) in &patched {
        rs.arg(format!("--exclude=/{}", to.display()));
    }
    // In the source tree, but rewritten by VICE's build: copied only when missing.
    for f in REGENERATED {
        rs.arg(format!("--exclude=/{f}"));
    }
    let changes = output(rs.arg(format!("{}/", root().join("vice").display())).arg(&tree))?;
    for f in REGENERATED {
        if !tree.join(f).exists() {
            crate::util::copy(&root().join("vice").join(f), &tree.join(f))?;
        }
    }
    // Only transferred files count (">f..."), not directory timestamps the build changed.
    let mut changed = changes.lines().any(|l| l.starts_with(">f"));
    let vbui = vbui_files()?;
    mkdirs(&tree.join("src/arch/headless/vbui"))?;
    // A changed overlay header (archdep.h, videoarch.h) is included all over
    // VICE, and its incremental build left stale objects behind (a crash at
    // start-up, 2026-12-03): such a change means a clean build.
    let mut clean = false;
    for (to, data) in &patched {
        changed |= write_if_changed(&tree.join(to), data)?;
    }
    for (from, to) in overlay().into_iter().chain(vbui.iter().cloned()) {
        // vbui builds its own copies of VICE's SDL menus (sdl-files.txt): a patch to one of them must reach the copy.
        let patch = from.strip_prefix(root().join("vice")).ok().and_then(|rel| patched.iter().find(|(f, _)| f == rel));
        let data = match patch {
            Some((_, d)) => d.clone(),
            None => std::fs::read(&from).map_err(|e| format!("read {}: {e}", from.display()))?,
        };
        let c = write_if_changed(&tree.join(&to), &data)?;
        clean |= c && to.extension().is_some_and(|e| e == "h") && to.starts_with("src/arch/headless") && !to.starts_with("src/arch/headless/vbui");
        changed |= c;
    }
    // A file dropped from the list must not stay in the library.
    if let Ok(rd) = std::fs::read_dir(tree.join("src/arch/headless/vbui")) {
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name();
            let s = n.to_string_lossy();
            let source = s.ends_with(".c") || s.ends_with(".h") || s.ends_with(".mk");
            if source && !vbui.iter().any(|(_, t)| t.file_name() == Some(n.as_os_str())) {
                let _ = std::fs::remove_file(e.path());
                let _ = std::fs::remove_file(e.path().with_extension("o"));
                let _ = std::fs::remove_file(e.path().with_extension("d"));
                changed = true;
            }
        }
    }
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    // libcurl for WiC64: given to configure directly (no pkg-config for the
    // target), static, with what it links against.
    let (curl, tls, z) = (curl()?, mbedtls()?, zlib()?);
    let curl_cflags = format!("-I{} -DCURL_STATICLIB", curl.join("include").display());
    let curl_libs = format!(
        "{} {} {} {} {}",
        curl.join("lib/libcurl.a").display(),
        tls.join("lib/libmbedtls.a").display(),
        tls.join("lib/libmbedx509.a").display(),
        tls.join("lib/libmbedcrypto.a").display(),
        z.join("lib/libz.a").display()
    );
    let conf_line = format!("{CONFIGURE_ARGS:?} CFLAGS={CFLAGS} curl={CURL_VERSION} {CURL_CACHE_VARS:?} mbedtls={MBEDTLS_VERSION}");
    let conf_stamp = base.join(".configured");
    if std::fs::read_to_string(&conf_stamp).ok().as_deref() != Some(conf_line.as_str()) || !tree.join("config.status").exists() {
        eprintln!("xtask: configuring VICE (a minute)");
        run(Command::new("./configure")
            .current_dir(&tree)
            .env("PATH", &path)
            // Never pick up the host's libraries.
            .env("PKG_CONFIG_LIBDIR", "/nonexistent")
            .env("PKG_CONFIG_PATH", "")
            .env("libcurl_CFLAGS", &curl_cflags)
            .env("libcurl_LIBS", &curl_libs)
            .arg(format!("--host={TARGET}"))
            .args(["CC=vb-cc", "CXX=vb-c++", "AR=llvm-ar", "RANLIB=llvm-ranlib"])
            .arg(format!("CFLAGS={CFLAGS}"))
            .arg(format!("CXXFLAGS={CFLAGS}"))
            .args(CONFIGURE_ARGS))?;
        std::fs::write(&conf_stamp, &conf_line).map_err(|e| e.to_string())?;
        changed = true;
    }
    let exe = tree.join("src/x64sc");
    let stripped = base.join("x64sc");
    // Change detection compares the sources with their copies in the tree, which
    // a failed build has already updated: until a build succeeds, this marker
    // says the binary is stale.
    let pending = base.join(".build-pending");
    if changed || pending.exists() || !exe.exists() || !stripped.exists() {
        std::fs::write(&pending, "").map_err(|e| e.to_string())?;
        if clean {
            eprintln!("xtask: an overlay header changed: clean VICE build");
            run(Command::new("make").current_dir(&tree).env("PATH", &path).args(["-s", "-C", "src", "clean"]))?;
            // libvbui (built by our own makefile) includes it too.
            if let Ok(rd) = std::fs::read_dir(tree.join("src/arch/headless/vbui")) {
                for e in rd.filter_map(|e| e.ok()) {
                    if e.path().extension().is_some_and(|x| x == "o" || x == "a") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
        eprintln!("xtask: building VICE x64sc");
        let j = format!("-j{}", jobs());
        // src/Makefile builds a library only when it is missing: a changed
        // header (e.g. the overlay's archdep.h) would leave stale objects. So
        // every library x64sc links is brought up to date by its own Makefile,
        // which tracks dependencies.
        let libs = output(Command::new("make").current_dir(tree.join("src")).args(["-s", "--no-print-directory", "--eval=vb-print-libs: ; @echo $(x64sc_libs)", "vb-print-libs"]))?;
        let src = tree.join("src");
        run(Command::new("make").current_dir(&tree).env("PATH", &path).arg(&j).arg("-s").arg("-C").arg("src/lib"))?;
        for lib in libs.split_whitespace() {
            let p = src.join(lib);
            let p = p.canonicalize().unwrap_or(p);
            let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { continue };
            run(Command::new("make").current_dir(dir).env("PATH", &path).arg(&j).arg("-s").arg(name))?;
        }
        // The settings UI library, with the headless library's compile command.
        let headless = src.join("arch/headless");
        let compile = output(Command::new("make").current_dir(&headless).env("PATH", &path).args(["-s", "--no-print-directory", "--eval=vb-print-compile: ; @echo $(COMPILE)", "vb-print-compile"]))?;
        run(Command::new("make")
            .current_dir(&headless)
            .env("PATH", &path)
            .arg(&j)
            .arg("-s")
            .args(["-f", "vbui/vbui.mk", "AR=llvm-ar", "RANLIB=llvm-ranlib"])
            .arg(format!("VBCOMPILE={}", compile.trim()))
            .arg("vbui/libvbui.a"))?;
        let libs = output(Command::new("make").current_dir(&src).env("PATH", &path).args(["-s", "--no-print-directory", "--eval=vb-print-libs2: ; @echo $(LIBS)", "vb-print-libs2"]))?;
        let _ = std::fs::remove_file(&exe); // relink against the fresh libraries
        run(Command::new("make")
            .current_dir(&tree)
            .env("PATH", &path)
            .arg(&j)
            .arg("-s")
            .arg("-C")
            .arg("src")
            // lld resolves archive members in any order.
            .arg(format!("LIBS={} {}", libs.trim(), headless.join("vbui/libvbui.a").display()))
            .arg("x64sc"))?;
        run(Command::new("llvm-strip").arg("-o").arg(&stripped).arg(&exe))?;
        std::fs::remove_file(&pending).map_err(|e| e.to_string())?;
    }
    Ok(stripped)
}

/// VICE's system directory (`/vice` in the ramdisk): its palettes and symbol
/// files, and the ROMs from `roms/` under the names VICE looks for by default
/// (C64 ROMs in `C64/`, drive ROMs in `DRIVES/`). Paths are relative to it.
pub fn data_files() -> R<Vec<(String, Vec<u8>)>> {
    data_files_with(true)
}

/// `data_files` without any ROM: what a release image carries (ADR 0035).
pub fn data_files_without_roms() -> R<Vec<(String, Vec<u8>)>> {
    data_files_with(false)
}

fn data_files_with(roms: bool) -> R<Vec<(String, Vec<u8>)>> {
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("read {}: {e}", p.display()));
    let mut v = Vec::new();
    for f in DATA_C64 {
        v.push((format!("C64/{f}"), read(&root().join("vice/data/C64").join(f))?));
    }
    if !roms {
        return Ok(v);
    }
    if let Ok(rd) = std::fs::read_dir(root().join("roms")) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            let dir = if name.starts_with("kernal-") || name.starts_with("basic-") || name.starts_with("chargen-") {
                "C64"
            } else if name.starts_with("dos") {
                "DRIVES"
            } else {
                continue;
            };
            v.push((format!("{dir}/{name}"), read(&f)?));
        }
    }
    Ok(v)
}

/// VICE's system directory and a home directory for runs on Linux (the
/// reference runs): `cache/vice-ref/{vice,home}`.
pub fn stage_linux() -> R<(PathBuf, PathBuf)> {
    let base = cache().join("vice-ref");
    let sys = base.join("vice");
    for (name, data) in data_files()? {
        write_if_changed(&sys.join(name), &data)?;
    }
    let home = base.join("home");
    for d in [".cache/vice", ".config/vice", ".local/state/vice", ".local/share/vice"] {
        mkdirs(&home.join(d))?;
    }
    Ok((sys, home))
}

/// The arguments of the reference run (`ktest-vice`): 3 C64 seconds after
/// power-on, fixed random seed, no sound output. No warp (`-warp`, or the
/// fast cold start `+vbfastboot` switches off): in warp mode VICE skips
/// rendering frames by wall-clock time, so the last frame drawn would depend
/// on the host's speed.
pub const REFERENCE_ARGS: &[&str] = &["-default", "+vbfastboot", "-seed", "1", "-sounddev", "dummy", "-limitcycles", "2955744"];

/// Runs x64sc on Linux with `REFERENCE_ARGS` and returns the frame it dumped
/// (`VICEBOOT_LASTFRAME`), or None without C64 ROMs. The kernel test runs the
/// same binary with the same arguments and must dump the same bytes. The run
/// takes 3 s, so the result is kept until binary, data or arguments change.
pub fn reference_frame(x64sc: &Path) -> R<Option<Vec<u8>>> {
    use std::hash::{Hash, Hasher};
    let files = data_files()?;
    if !files.iter().any(|(n, _)| n.starts_with("C64/kernal-")) {
        return Ok(None);
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(x64sc).map_err(|e| format!("read {}: {e}", x64sc.display()))?.hash(&mut h);
    files.hash(&mut h);
    REFERENCE_ARGS.hash(&mut h);
    let key = format!("{:016x}", h.finish());
    let base = cache().join("vice-ref");
    let (kept, kept_key) = (base.join("kept.frame"), base.join("kept.key"));
    if std::fs::read_to_string(&kept_key).ok().as_deref() == Some(key.as_str()) {
        if let Ok(f) = std::fs::read(&kept) {
            return Ok(Some(f));
        }
    }
    let (sys, home) = stage_linux()?;
    let frame = base.join("last.frame");
    let _ = std::fs::remove_file(&frame);
    let out = Command::new(x64sc)
        .env_clear()
        .env("HOME", &home)
        .env("VICEBOOT_LASTFRAME", &frame)
        // After the others: -default would reset it.
        .args(REFERENCE_ARGS)
        .arg("-directory")
        .arg(&sys)
        .output()
        .map_err(|e| format!("run {}: {e}", x64sc.display()))?;
    let log = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if !log.contains("cycle limit reached") {
        return Err(format!("x64sc reference run on Linux did not reach the cycle limit (status {:?}):\n{log}", out.status.code()));
    }
    let f = std::fs::read(&frame).map_err(|e| format!("x64sc reference run wrote no frame ({e}):\n{log}"))?;
    std::fs::write(&kept, &f).map_err(|e| e.to_string())?;
    std::fs::write(&kept_key, &key).map_err(|e| e.to_string())?;
    Ok(Some(f))
}

/// Settings menu screens (Phase 10, ADR 0019) compared byte for byte between
/// Linux and VICEBOOT: (name, key script for `-vbuiscript`). Every top-level
/// section whose content doesn't depend on the machine: network (IP,
/// monitor default), the file browser (directory contents) and system info
/// are checked by their text on VICEBOOT instead (ktest-vice).
/// The main menu's row of *Real floppy drive (USB)*, counted from 0.
pub const REAL_MENU_ROW: usize = 15;

pub fn ui_screens() -> Vec<(&'static str, String)> {
    let section = |n: usize| format!("{}RET", "DOWN,".repeat(n));
    vec![
        ("main", "DOWN,UP".to_string()),
        ("drives", section(0)),
        ("cartridges", section(1)),
        ("datasette", section(2)),
        ("userport", section(3)),
        ("joysticks", section(4)),
        ("keyboard", section(5)),
        ("video", section(6)),
        ("audio", section(7)),
        ("machine", section(8)),
        ("snapshots", section(10)),
        ("printers", section(11)),
        ("rs232", section(12)),
        ("media", section(13)),
        // the real floppy drive's menu (ADR 0086): the same without an adapter
        ("real", section(REAL_MENU_ROW)),
        // one level deeper: VICE's own SID and model menus
        ("audio-sid", format!("{},DOWN,DOWN,DOWN,DOWN,RET", section(7))),
        ("machine-model", format!("{},RET", section(8))),
        // VICE's own video controls (Video rows 5, 6) and Machine's RAM, ROM
        // and memory-hack menus (rows 5-7)
        ("video-color", format!("{},DOWN,DOWN,DOWN,DOWN,DOWN,RET", section(6))),
        ("video-crt", format!("{},DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,RET", section(6))),
        ("machine-ram", format!("{},DOWN,DOWN,DOWN,DOWN,DOWN,RET", section(8))),
        ("machine-rom", format!("{},DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,RET", section(8))),
        ("machine-memhacks", format!("{},DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,RET", section(8))),
    ]
}

/// Arguments of the settings menu runs, before `-vbuiscript <keys>`.
pub const UI_ARGS: &[&str] = &["-default", "-seed", "1", "-sounddev", "dummy"];

/// Runs every `ui_screens()` script with x64sc on Linux; returns (name,
/// script, frame). Kept until binary, data or scripts change.
pub fn ui_reference_frames(x64sc: &Path) -> R<Vec<(String, String, Vec<u8>)>> {
    use std::hash::{Hash, Hasher};
    let files = data_files()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(x64sc).map_err(|e| format!("read {}: {e}", x64sc.display()))?.hash(&mut h);
    files.hash(&mut h);
    UI_ARGS.hash(&mut h);
    let screens = ui_screens();
    screens.hash(&mut h);
    let key = format!("{:016x}", h.finish());
    let base = cache().join("vice-ref").join("ui");
    mkdirs(&base)?;
    let kept_key = base.join("kept.key");
    let mut out = Vec::new();
    if std::fs::read_to_string(&kept_key).ok().as_deref() == Some(key.as_str()) {
        for (name, script) in &screens {
            match std::fs::read(base.join(format!("{name}.frame"))) {
                Ok(f) => out.push((name.to_string(), script.clone(), f)),
                Err(_) => break,
            }
        }
        if out.len() == screens.len() {
            return Ok(out);
        }
        out.clear();
    }
    let (sys, home) = stage_linux()?;
    for (name, script) in &screens {
        let frame = base.join(format!("{name}.frame"));
        let _ = std::fs::remove_file(&frame);
        let run = Command::new(x64sc)
            .env_clear()
            .env("HOME", &home)
            .env("VICEBOOT_LASTFRAME", &frame)
            .args(UI_ARGS)
            .arg("-vbuiscript")
            .arg(script)
            .arg("-directory")
            .arg(&sys)
            .output()
            .map_err(|e| format!("run {}: {e}", x64sc.display()))?;
        let log = String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr);
        if !log.contains("VICEBOOT: UI script done") {
            return Err(format!("settings menu run `{name}` on Linux did not finish its script (status {:?}):\n{log}", run.status.code()));
        }
        let f = std::fs::read(&frame).map_err(|e| format!("settings menu run `{name}` wrote no frame ({e})"))?;
        out.push((name.to_string(), script.clone(), f));
    }
    std::fs::write(&kept_key, &key).map_err(|e| e.to_string())?;
    Ok(out)
}
