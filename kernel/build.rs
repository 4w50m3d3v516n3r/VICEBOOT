fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // Absolute path, so the link works no matter which directory cargo runs from.
    println!("cargo:rustc-link-arg=-T{dir}/linker-x86_64.ld");
    println!("cargo:rustc-link-arg=--gc-sections");
    // Also absolute: cargo's hashes don't depend on where the checkout is, so a run from another folder (a worktree)
    // shares this script's output, path and all. Watched by its absolute path, a script that has gone from there (the
    // worktree deleted) counts as changed, and this runs again with the path of this checkout.
    println!("cargo:rerun-if-changed={dir}/linker-x86_64.ld");
}
