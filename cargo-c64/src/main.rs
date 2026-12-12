//! `cargo c64 ...` starts `cargo-c64 c64 ...`.

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "c64") {
        args.remove(0);
    }
    if let Err(e) = cargo_c64::cli::main(&args) {
        eprintln!("\nerror: {e}");
        std::process::exit(1);
    }
}
