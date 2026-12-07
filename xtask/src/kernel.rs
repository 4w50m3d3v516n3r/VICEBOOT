//! Building the kernel (separate cargo workspace in kernel/, target x86_64-unknown-none).

use std::path::PathBuf;
use std::process::Command;

use crate::util::{R, cache, root};

fn cargo(features: &[&str]) -> (Command, PathBuf) {
    // Separate target dir per feature set, so switching doesn't rebuild everything.
    let tag = if features.is_empty() { "default".to_string() } else { features.join("+") };
    let target_dir = cache().join(format!("target-kernel-{tag}"));
    let mut c = Command::new("cargo");
    c.current_dir(root().join("kernel")).env("CARGO_TARGET_DIR", &target_dir);
    // Don't leak the outer `cargo xtask` invocation's settings into the kernel build.
    c.env_remove("CARGO_ENCODED_RUSTFLAGS").env_remove("RUSTFLAGS");
    (c, target_dir)
}

fn feature_args(c: &mut Command, features: &[&str]) {
    if !features.is_empty() {
        c.arg("--features").arg(features.join(","));
    }
}

/// Build the kernel ELF, return its path.
pub fn build(release: bool, features: &[&str]) -> R<PathBuf> {
    crate::timing::time(crate::timing::Phase::KernelBuild, "kernel", || build_now(release, features))
}

fn build_now(release: bool, features: &[&str]) -> R<PathBuf> {
    let (mut c, target_dir) = cargo(features);
    c.arg("build");
    if release {
        c.arg("--release");
    }
    feature_args(&mut c, features);
    let st = c.status().map_err(|e| format!("cannot run cargo: {e}"))?;
    if !st.success() {
        return Err("kernel build failed".into());
    }
    let profile = if release { "release" } else { "debug" };
    Ok(target_dir.join("x86_64-unknown-none").join(profile).join("kernel"))
}

/// Build the kernel's test binaries (`cargo test --no-run`, one per file in
/// kernel/tests/), return (name, path) pairs.
pub fn build_tests() -> R<Vec<(String, PathBuf)>> {
    crate::timing::time(crate::timing::Phase::KernelBuild, "kernel tests", build_tests_now)
}

fn build_tests_now() -> R<Vec<(String, PathBuf)>> {
    let (mut c, _) = cargo(&[]);
    c.args(["test", "--no-run", "--message-format=json-render-diagnostics"]);
    c.stderr(std::process::Stdio::inherit());
    let out = c.output().map_err(|e| format!("cannot run cargo: {e}"))?;
    if !out.status.success() {
        return Err("kernel test build failed".into());
    }
    let mut exes = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v["reason"] == "compiler-artifact" && v["profile"]["test"] == true {
            if let (Some(exe), Some(name)) = (v["executable"].as_str(), v["target"]["name"].as_str()) {
                exes.push((name.to_string(), PathBuf::from(exe)));
            }
        }
    }
    if exes.is_empty() {
        return Err("cargo test --no-run reported no test executables".into());
    }
    Ok(exes)
}
