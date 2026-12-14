//! `cargo c64 ...` starts `cargo-c64 c64 ...`.

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if std::env::var_os(cargo_c64::shrink::VARIABLE).is_some() {
        // Cargo has started this instead of rustc, or rustc instead of the linker
        // (cargo c64 build --small).
        if let Err(e) = cargo_c64::shrink::between(&args) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args.first().is_some_and(|a| a == "c64") {
        args.remove(0);
    }
    if let Err(e) = cargo_c64::cli::main(&args) {
        eprintln!("\nerror: {e}");
        std::process::exit(1);
    }
}
