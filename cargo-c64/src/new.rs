//! `cargo c64 new`: a folder with a complete small program, to be changed.

use std::path::{Path, PathBuf};

use crate::{R, mkdirs, write};

pub struct Template {
    pub name: &'static str,
    /// For the help.
    pub about: &'static str,
    /// `src/main.rs`.
    pub main: &'static str,
}

pub const TEMPLATES: [Template; 4] = [
    Template { name: "hello", about: "text, colours and the keyboard: a small start", main: include_str!("../templates/hello/main.rs") },
    Template { name: "demo", about: "colour bars, sprites, a running text and music", main: include_str!("../templates/demo/main.rs") },
    Template { name: "game", about: "catch the apples, with joystick or keys", main: include_str!("../templates/game/main.rs") },
    Template { name: "app", about: "a list of notes, kept on the disk", main: include_str!("../templates/app/main.rs") },
];

/// Where the SDK (`c64-rs`) is: `C64_SDK` if set; else `../c64-rs` beside this program, where the installer puts it
/// (ADR 0078); else the repository this tool was built in.
pub fn sdk() -> PathBuf {
    let installed = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.join("c64-rs")));
    find_sdk(std::env::var_os("C64_SDK").map(PathBuf::from), installed)
}

fn find_sdk(set: Option<PathBuf>, installed: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = set.filter(|d| !d.as_os_str().is_empty()) {
        return dir;
    }
    match installed {
        Some(dir) if dir.join("c64/Cargo.toml").exists() => dir,
        _ => sdk_in_repo(),
    }
}

fn sdk_in_repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("is in the repository").join("c64-rs")
}

/// What cargo accepts as a package's name, with a hint for the usual mistakes.
fn check_name(name: &str) -> R<()> {
    if name.is_empty() {
        return Err("the program needs a name: cargo c64 new my-program".into());
    }
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if !name.chars().all(ok) || !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        let mut hint: String = name.to_lowercase().chars().map(|c| if ok(c) { c } else { '-' }).collect();
        hint = hint.trim_matches(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit()).trim_start_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_').into();
        let hint = if hint.is_empty() { "my-program".into() } else { hint };
        return Err(format!("\"{name}\" can't be a program's name: use small letters, digits and -, and begin with a letter. For example: {hint}"));
    }
    // Crates and words that mean something else.
    const TAKEN: &[&str] = &["alloc", "c64", "c64-data", "c64-expansion", "c64-gfx", "c64-iec", "c64-irq", "c64-kernal", "c64-mem", "c64-sound", "c64-sys", "c64-test", "c64-ui", "c64lib-common", "c64lib-copper64", "c64lib-text", "core", "deps", "examples", "build", "incremental", "std", "test", "fn", "loop", "match", "move", "mod", "type", "use", "self", "super", "crate", "in", "if", "for", "while", "let", "pub", "ref", "return", "static", "struct", "enum", "const", "dyn", "impl", "trait", "true", "false", "unsafe", "where", "as", "async", "await", "break", "continue", "else", "extern", "mut", "final", "try", "yield", "abstract", "become", "box", "do", "macro", "override", "priv", "typeof", "unsized", "virtual"];
    if TAKEN.contains(&name) || TAKEN.contains(&name.replace('_', "-").as_str()) {
        return Err(format!("\"{name}\" already means something else in Rust or in the SDK. Take another name, for example my-{name}"));
    }
    Ok(())
}

/// Makes the folder `parent/name`. `sdk`: where `c64-rs` is.
pub fn create(parent: &Path, name: &str, template: &str, sdk: &Path) -> R<PathBuf> {
    check_name(name)?;
    let t = TEMPLATES
        .iter()
        .find(|t| t.name == template)
        .ok_or_else(|| format!("there is no template \"{template}\"; there are {}", TEMPLATES.map(|t| t.name).join(", ")))?;
    if !sdk.join("c64/Cargo.toml").exists() {
        return Err(format!("the SDK isn't in {} any more. Install it again (its installer, or in its repository: cargo install --path cargo-c64), or set C64_SDK to its folder", sdk.display()));
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} exists already. Take another name, or delete it first", dir.display()));
    }
    mkdirs(&dir.join("src"))?;
    write(&dir.join("Cargo.toml"), manifest(name, sdk))?;
    write(&dir.join("src/main.rs"), t.main)?;
    write(&dir.join(".gitignore"), "/target\n")?;
    write(&dir.join("README.md"), readme(name))?;
    Ok(dir)
}

fn manifest(name: &str, sdk: &Path) -> String {
    // Quoted as TOML wants it: \ and " in a folder's name.
    let path = format!("{:?}", toml_path(&sdk.join("c64")));
    format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
rust-version = "1.100" # the compiler for the C64; cargo chooses crates that fit it

[dependencies]
c64 = {{ path = {path} }}

# How the disk looks that `cargo c64 build --d64` makes.
[package.metadata.c64]
disk-name = "{disk}"
disk-id = "01"

# More files for the disk: pictures, levels, music. Your program reads them with
# file::load("level1", ...). With type = "text": for File::open and read_line.
# [[package.metadata.c64.files]]
# path = "data/level1.bin"
# name = "level1"

# The compiler for the C64 needs these.
[profile.release]
panic = "abort"
opt-level = "s" # the smallest programs; 3 doesn't work with this compiler
lto = true
codegen-units = 1
overflow-checks = true # a number that gets too big stops the program with a message

# Keeps the project independent of other Rust projects in the folders above.
[workspace]
"#,
        disk = name.chars().take(16).collect::<String>()
    )
}

fn readme(name: &str) -> String {
    format!(
        "# {name}\n\n\
         A program for the Commodore 64.\n\n\
         ```sh\n\
         cargo c64 run            # builds it and starts it in VICE\n\
         cargo c64 build          # makes target/c64/{name}.prg and shows how big it is\n\
         cargo c64 build --d64    # also target/c64/{name}.d64, a disk with the program\n\
         ```\n\n\
         Drop the `.prg` or the `.d64` file onto the window of VICE, the C64 emulator. The program is\n\
         in `src/main.rs`.\n"
    )
}

/// A path for `Cargo.toml`: with `/` on Windows too (cargo takes both), so that the file reads the same
/// everywhere and needs no `\\`.
pub fn toml_path(p: &Path) -> String {
    let s = p.display().to_string();
    if cfg!(windows) { s.replace('\\', "/") } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in ["a", "my-game", "demo2", "big_one"] {
            check_name(ok).unwrap();
        }
        assert!(check_name("My Game").unwrap_err().ends_with("For example: my-game"));
        assert!(check_name("2048").unwrap_err().ends_with("For example: my-program"));
        assert!(check_name("3d-maze!").unwrap_err().ends_with("For example: d-maze"));
        for taken in ["test", "core", "c64", "c64_sys", "match"] {
            assert!(check_name(taken).unwrap_err().contains(&format!("for example my-{taken}")), "{taken}");
        }
        assert!(check_name("").is_err());
    }

    #[test]
    fn finds_the_sdk() {
        let tmp = std::env::temp_dir().join(format!("cargo-c64-sdk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let repo = sdk_in_repo();
        // Installed: only where there is one.
        assert_eq!(find_sdk(None, Some(tmp.clone())), repo);
        std::fs::create_dir_all(tmp.join("c64")).unwrap();
        std::fs::write(tmp.join("c64/Cargo.toml"), "").unwrap();
        assert_eq!(find_sdk(None, Some(tmp.clone())), tmp);
        // C64_SDK before everything; empty counts as not set.
        assert_eq!(find_sdk(Some("/elsewhere".into()), Some(tmp.clone())), PathBuf::from("/elsewhere"));
        assert_eq!(find_sdk(Some("".into()), None), repo);
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn makes_a_folder_once() {
        let tmp = std::env::temp_dir().join(format!("cargo-c64-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        assert!(create(&tmp, "x", "unknown", &sdk()).unwrap_err().contains("there are hello, demo, game, app"));
        assert!(create(&tmp, "x", "hello", &tmp).unwrap_err().contains("Install it again"));
        assert!(!tmp.join("x").exists(), "nothing half done");
        let d = create(&tmp, "x", "hello", &sdk()).unwrap();
        let m = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        assert!(m.contains("disk-name = \"x\"") && m.contains("/c64\" }"), "{m}");
        std::fs::write(d.join("src/main.rs"), "mine").unwrap();
        assert!(create(&tmp, "x", "hello", &sdk()).unwrap_err().contains("exists already"));
        assert_eq!(std::fs::read_to_string(d.join("src/main.rs")).unwrap(), "mine");
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    /// The projects are built with the SDK's own settings.
    #[test]
    fn the_profile_is_the_sdks() {
        let sdks = std::fs::read_to_string(sdk().join("Cargo.toml")).unwrap();
        let sdks = &sdks[sdks.find("[profile.release]").unwrap()..];
        let ours = manifest("x", &sdk());
        for key in ["panic", "opt-level", "lto", "codegen-units", "overflow-checks"] {
            let value = |t: &str| t.lines().find_map(|l| l.strip_prefix(&format!("{key} = "))).map(|v| v.split(" #").next().unwrap().to_string());
            assert!(value(&ours).is_some() && value(&ours) == value(sdks), "{key}");
        }
    }
}
