fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // Absolute path, so the link works no matter which directory cargo runs from.
    println!("cargo:rustc-link-arg=-T{dir}/linker-x86_64.ld");
    println!("cargo:rustc-link-arg=--gc-sections");
    println!("cargo:rerun-if-changed=linker-x86_64.ld");
}
