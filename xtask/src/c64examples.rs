//! The examples and the documentation of `c64-rs` (SPEC §6, first ground rule; ADR
//! 0042). Cases:
//!
//! - `c64rs-example-<name>`: an example program of a crate, run in x64sc for a fixed
//!   number of cycles; the last picture must be the one next to it
//!   (`<crate>/examples/<name>.png`), pixel by pixel. `melody`: its notes, too.
//! - `c64rs-template-<name>`: what a user does: `cargo c64 new --template <name>`, `cargo
//!   c64 build --d64`, start it from the disk. Its picture is
//!   `cargo-c64/templates/<name>/picture.png`.
//! - `c64rs-doc-samples`: every entry of the API has a sample in its documentation.
//! - `c64rs-doc-snippets`: every code block in the crates' documentation and in
//!   `c64-rs/README.md` compiles.
//! - `c64rs-docs`: the documentation builds without a warning (broken links, public items
//!   without a description).
//! - `c64rs-site`: the documentation site (ADR 0080, `xtask/src/site/`) builds, every link
//!   and picture of it leads somewhere, nothing comes from outside.
//! - `c64rs-site-js`: the logic of the site's interactive tools passes its tests under Node.
//! - `c64rs-site-browser`: the pages with tools (and some others) load in headless Chrome without an error.
//!
//! `cargo xtask c64` builds examples for people: `.prg` files and the documentation.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::c64media::d64;
use crate::c64rs::target_dir;
use crate::screenshot::Image;
use crate::util::{R, cache, mkdirs, root, run};
use crate::{CaseResult, Results, selected};

/// How long an example runs before its picture is taken: 2.3 s for the start of the
/// C64, the rest for the program. Enough for most.
const CYCLES: u32 = 9_000_000;
const LONGER: &[(&str, u32)] = &[("melody", 14_000_000), ("fast_picture", 25_000_000), ("little_demo", 26_000_000), ("aurora", 32_000_000), ("start_counter", 20_000_000), ("disk_list", 25_000_000), ("address_book", 60_000_000), ("record_shelf", 100_000_000), ("stock", 60_000_000), ("shop", 150_000_000), ("shop_terminal", 150_000_000)];
/// With `--small`, programs are slower, and these show something that moves, blinks or counts, or how much memory is free
/// (examples, and the template `demo`): see [`another_moment`].
const OTHER_MOMENT: &[&str] = &[
    "address_book", "cube", "demo", "disk_list", "dycp", "dysp", "free_memory", "meteors", "music_box", "no_borders", "plasma", "record_shelf", "roll", "scroll_text",
    "sea", "stable_split", "stopwatch", "swarm", "tech_tech", "title_under_kernal", "two_colors", "vectors", "waterfall",
];

/// A picture of [`OTHER_MOMENT`] in the `--small` run: the same size, at most half the pixels different, the border
/// (the four corners) in the same colour, and every colour that covers a fiftieth of the stored picture still there.
/// The error screen (red border, black, white) and BASIC's screen after a crash fail that; a sprite of another colour
/// somewhere doesn't.
fn another_moment(want: &Image, w: u32, h: u32, rgb: &[u8]) -> Result<String, String> {
    let dots = rgb.len() / 3;
    let others = want.rgb.chunks(3).zip(rgb.chunks(3)).filter(|(a, b)| a != b).count();
    if (want.width, want.height) != (w, h) || others > dots / 2 {
        return Err(format!("{others} of {dots} pixels differ, which is more than another moment"));
    }
    let at = |rgb: &[u8], i: usize| (rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2]);
    let corners = [0, w as usize - 1, dots - w as usize, dots - 1];
    if corners.iter().any(|&i| at(rgb, i) != at(&want.rgb, i)) {
        return Err(format!("{others} of {dots} pixels differ, and the border has another colour"));
    }
    let mut count = std::collections::BTreeMap::new();
    for i in 0..dots {
        *count.entry(at(&want.rgb, i)).or_insert(0usize) += 1;
    }
    let now: std::collections::BTreeSet<_> = (0..dots).map(|i| at(rgb, i)).collect();
    if let Some((c, n)) = count.iter().find(|(c, n)| **n >= dots / 50 && !now.contains(*c)) {
        return Err(format!("{others} of {dots} pixels differ, and the colour {c:?} of {n} pixels is gone"));
    }
    Ok(format!("{others} of {dots} pixels differ: another moment, or other numbers"))
}

/// What somebody types (VICE's notation: `\\x0d` is RETURN).
const TYPED: &[(&str, &str)] = &[("desk", "\\x0d\\x11"), ("your_name", "ada\\x0dx"), ("sound_board", "4"), ("record_shelf", "jarre\\x0d"), ("stock", "\\x11\\x11"), ("shop", "\\x11s"), ("shop_terminal", "\\x11sell\\x0d"), ("address_book", "60\\x0dada lovelace\\x0dlondon\\x0d3\\x0dgrace hopper\\x0dnew york\\x0d60\\x0d")];
/// What somebody types in the templates.
const TEMPLATE_KEYS: &[(&str, &str)] = &[("hello", "ada\\x0dx"), ("app", "amilk\\x0dabread\\x0ds")];
/// The templates start from a disk in a real 1541's time, at 400 bytes per second.
const TEMPLATE_CYCLES: &[(&str, u32)] = &[("hello", 60_000_000), ("demo", 14_000_000), ("game", 4_200_000), ("app", 130_000_000)];
/// Examples with a disk in drive 8, and its files.
/// Examples that run with an expansion: the name of a test program that would get it (`c64rs::expansion_args`).
const WITH_EXPANSION: &[(&str, &str)] = &[("screens", "reu")];

const WITH_DISK: &[(&str, &[(&str, d64::Kind, usize)])] = &[
    ("start_counter", &[("other", d64::Kind::Prg, 3)]),
    ("address_book", &[]),
    ("record_shelf", &[]),
    ("stock", &[]),
    ("shop", &[]),
    ("shop_terminal", &[]),
    ("fast_picture", &[("sunset", d64::Kind::Prg, 10_003)]),
    ("little_demo", &[("sunset dots", d64::Kind::Prg, 8_002), ("sunset colors", d64::Kind::Prg, 2_003)]),
    ("aurora", &[("aurora", d64::Kind::Prg, 17_474)]),
    ("disk_list", &[("space race", d64::Kind::Prg, 17_000), ("title picture", d64::Kind::Prg, 10_003), ("levels", d64::Kind::Seq, 4_100), ("letter to ada", d64::Kind::Seq, 1_300), ("high scores", d64::Kind::Seq, 50), ("my font", d64::Kind::Usr, 2_048)]),
];

/// Files of those disks with real contents (the others are zeros): the name on the disk, and the file in `c64-rs`.
const DISK_CONTENT: &[(&str, &str)] = &[("sunset", "c64-crunch/examples/sunset.koa"), ("aurora", "c64-fx/examples/aurora.bml")];
/// Files made of a part of a file: the name on the disk, the file in `c64-rs`, and the part (its first two bytes, the
/// address, come first). `little_demo` loads the sunset's dots and colours as two files, to put the dots in their place
/// at once.
const DISK_PARTS: &[(&str, &str, usize, usize)] = &[("sunset dots", "c64-crunch/examples/sunset.koa", 2, 8002), ("sunset colors", "c64-crunch/examples/sunset.koa", 8002, 10_003)];

/// Crate directories with documentation and examples.
fn crates() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root().join("c64-rs"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("src/lib.rs").exists() && p.join("examples").is_dir())
        .collect();
    v.sort();
    v
}

/// Name and source of every example.
pub fn examples() -> R<Vec<(String, PathBuf)>> {
    let mut v: BTreeMap<String, PathBuf> = BTreeMap::new();
    for c in crates() {
        for e in std::fs::read_dir(c.join("examples")).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "rs") {
                let name = p.file_stem().unwrap().to_string_lossy().into_owned();
                if let Some(other) = v.insert(name.clone(), p.clone()) {
                    return Err(format!("two examples named {name}: {} and {} (cargo builds them into the same file)", other.display(), p.display()));
                }
            }
        }
    }
    for (name, file) in SAME_FILE {
        let p = v.get(*file).cloned().ok_or(format!("{name}: no example {file}"))?;
        v.insert(name.to_string(), p);
    }
    Ok(v.into_iter().collect())
}

/// Examples that fit into the C64 only as `cargo c64 build --small` makes them, with their crate. Its `Cargo.toml` gives them
/// `required-features = ["small-examples"]`, so that the normal build leaves them out.
const SMALL_ONLY: &[(&str, &str)] = &[("stock", "c64-ui"), ("shop", "c64-ui"), ("shop_terminal", "c64-ui")];

/// Examples made from another one's file (an `[[example]]` with a `path` in the crate's `Cargo.toml`), and that file's
/// name. Their picture lies beside it, under their own name.
const SAME_FILE: &[(&str, &str)] = &[("shop_terminal", "shop")];

fn build() -> R<()> {
    crate::c64rs::cargo_build(&["--examples", "--workspace", "--exclude", "c64-tests"])?;
    for (name, package) in SMALL_ONLY {
        let mut c = crate::mos::ensure()?.cargo();
        c.current_dir(root().join("c64-rs")).env("CARGO_TARGET_DIR", small_only_dir());
        c.args(["build", "--release", "-p", package, "--example", name, "--features", "small-examples"]);
        // As `cargo c64 build --small` (cargo-c64/src/project.rs): every error is a call of `abort`.
        cargo_c64::shrink::smallest(&mut c);
        cargo_c64::shrink::use_for(&mut c, &tool()?);
        crate::util::run(&mut c)?;
    }
    Ok(())
}

/// Where they are built: other features of `core` than in the test programs' folders.
fn small_only_dir() -> PathBuf {
    cache().join("c64rs-target-small-only")
}

/// The finished program of an example.
pub fn example(name: &str) -> R<PathBuf> {
    build()?;
    Ok(prg(name))
}

/// Test programs whose result is a picture: `c64-rs/tests/examples/<name>.rs`, with a picture for
/// each machine: `<name>.png`, `<name>-ntsc.png`, `<name>-ntscold.png`.
fn picture_tests() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(root().join("c64-rs/tests/examples"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), p))
        .collect();
    v.sort();
    v
}

const MACHINES: [(&str, &[&str]); 3] = [("", &[]), ("-ntsc", &["-ntsc"]), ("-ntscold", &["-ntscold"])];

fn build_picture_tests() -> R<()> {
    crate::c64rs::cargo_build(&["--examples", "-p", "c64-tests"])
}

fn show_picture_test(name: &str, machine: &(&str, &[&str])) -> R<Shown> {
    let more: Vec<String> = ["-speed", "1000"].iter().chain(machine.1).map(|s| s.to_string()).collect();
    Ok(run_file(&format!("picture-{name}{}", machine.0), &prg(name), CYCLES, &more)?.0)
}

fn check_picture_test(name: &str, src: &Path, machine: &(&str, &[&str])) -> Result<String, String> {
    let s = show_picture_test(name, machine)?;
    let file = format!("{name}{}.png", machine.0);
    let actual = cache().join("c64rs-runs").join(format!("picture-{file}"));
    write_png(&actual, s.width, s.height, &s.rgb)?;
    let hint = || format!("; see {}. If it is right: cargo xtask c64 --test-pictures", actual.display());
    let stored = src.with_file_name(&file);
    if !stored.exists() {
        return Err(format!("no picture {}{}", stored.display(), hint()));
    }
    compare(&Image::load_png(&stored)?, s.width, s.height, &s.rgb).map_err(|e| e + &hint())
}

fn prg(name: &str) -> PathBuf {
    let dir = if SMALL_ONLY.iter().any(|(n, _)| *n == name) { small_only_dir() } else { target_dir() };
    dir.join("mos-unknown-none/release/examples").join(name)
}

pub struct Shown {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    sid: Vec<(u8, u8)>,
}

/// Runs an example and returns the last picture.
///
/// Without warp: with it VICE leaves out frames by the PC's clock, and the last picture
/// would depend on how busy the PC is. But only with warp (or at 100 % speed) does it
/// record the sound: `melody` runs a second time for that.
fn show(name: &str) -> R<Shown> {
    let (mut s, _) = run_vice(name, &["-speed", "1000"])?;
    if name == "melody" {
        s.sid = run_vice(name, &["-warp"])?.1;
    }
    Ok(s)
}

/// The cycles after which an example's picture is taken.
fn example_cycles(name: &str) -> u32 {
    LONGER.iter().find(|(n, _)| *n == name).map_or(CYCLES, |(_, c)| *c)
}

fn run_vice(name: &str, speed: &[&str]) -> R<(Shown, Vec<(u8, u8)>)> {
    run_vice_env(name, speed, example_cycles(name), &[])
}

/// An example in x64sc for `cycles`, with its keys and disks, and `env` for our VICE.
fn run_vice_env(name: &str, speed: &[&str], cycles: u32, env: &[(&str, String)]) -> R<(Shown, Vec<(u8, u8)>)> {
    let dir = cache().join("c64rs-runs");
    mkdirs(&dir)?;
    let mut more: Vec<String> = speed.iter().map(|s| s.to_string()).collect();
    if let Some((_, keys)) = TYPED.iter().find(|(n, _)| *n == name) {
        more.extend(["-keybuf".into(), keys.to_string()]);
    }
    if let Some((_, like)) = WITH_EXPANSION.iter().find(|(n, _)| *n == name) {
        more.extend(crate::c64rs::expansion_args(like));
    }
    if let Some((_, files)) = WITH_DISK.iter().find(|(n, _)| *n == name) {
        let disk = dir.join(format!("example-{name}.d64"));
        let mut d = d64::Disk::new("examples", "01")?;
        for (name, kind, bytes) in *files {
            let read = |path: &str| std::fs::read(root().join("c64-rs").join(path)).map_err(|e| format!("{path}: {e}"));
            let data = match (DISK_CONTENT.iter().find(|(n, _)| n == name), DISK_PARTS.iter().find(|(n, ..)| n == name)) {
                (Some((_, path)), _) => read(path)?,
                (None, Some((_, path, from, to))) => {
                    let all = read(path)?;
                    all.get(..2).into_iter().chain(all.get(*from..*to)).flatten().copied().collect()
                }
                (None, None) => vec![0; *bytes],
            };
            if data.len() != *bytes {
                return Err(format!("{name}: {} bytes, not {bytes}", data.len()));
            }
            d.add(name, *kind, &data)?;
        }
        std::fs::write(&disk, d.image()).map_err(|e| format!("{}: {e}", disk.display()))?;
        more.extend(["-drive8type".into(), "1541".into(), "-drive8truedrive".into(), "-8".into(), disk.display().to_string()]);
        if name == "disk_list" {
            // A second drive, without a disk.
            more.extend(["-drive9type".into(), "1581".into(), "-drive9truedrive".into()]);
        }
        if name == "shop" || name == "shop_terminal" {
            // The database's indexes, on a second 1541.
            let second = dir.join(format!("example-{name}-9.d64"));
            std::fs::write(&second, d64::Disk::new("examples", "02")?.image()).map_err(|e| format!("{}: {e}", second.display()))?;
            more.extend(["-drive9type".into(), "1541".into(), "-drive9truedrive".into(), "-9".into(), second.display().to_string()]);
        }
    }
    run_file_env(&format!("example-{name}"), &prg(name), cycles, &more, env)
}

/// Starts a program or a disk in x64sc for `cycles`; gives the last picture and the SID's
/// writes. `id`: for the names of the files it leaves in `c64rs-runs`.
pub fn run_file(id: &str, file: &Path, cycles: u32, more: &[String]) -> R<(Shown, Vec<(u8, u8)>)> {
    run_file_env(id, file, cycles, more, &[])
}

fn run_file_env(id: &str, file: &Path, cycles: u32, more: &[String], env: &[(&str, String)]) -> R<(Shown, Vec<(u8, u8)>)> {
    crate::c64rs::compiler_check(file)?;
    let vice = crate::c64rs::vice()?;
    let (x64sc, sys, home) = (&vice.x64sc, &vice.sys, crate::c64rs::home(id)?);
    let dir = cache().join("c64rs-runs");
    mkdirs(&dir)?;
    let frame = dir.join(format!("{id}.frame"));
    let sid = dir.join(format!("{id}.sid"));
    let _ = std::fs::remove_file(&frame);
    let _ = std::fs::remove_file(&sid);
    let out = Command::new(x64sc)
        .current_dir(&dir)
        .env_clear()
        .env("HOME", &home)
        .env("VICEBOOT_LASTFRAME", &frame)
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
        .arg("-default")
        .args(more)
        .args(["-seed", "1", "-limitcycles", &cycles.to_string()])
        .args(["-sounddev", "dump", "-soundarg"])
        .arg(&sid)
        .arg("-directory")
        .arg(sys)
        .args(["-autostartprgmode", "1", "-autostart"])
        .arg(file)
        .output()
        .map_err(|e| format!("run {}: {e}", x64sc.display()))?;
    let log = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if !log.contains("cycle limit reached") {
        return Err(format!("VICE ended early ({:?}): {}", out.status.code(), log.lines().last().unwrap_or("")));
    }
    let f = std::fs::read(&frame).map_err(|e| format!("VICE wrote no picture: {e}"))?;
    let (width, height, rgb) = parse_frame(&f)?;
    let sid = cargo_c64::testing::parse_record(&std::fs::read_to_string(&sid).unwrap_or_default()).1;
    Ok((Shown { width, height, rgb, sid: Vec::new() }, sid))
}

/// A PAL picture: 312 lines of 63 cycles.
const PAL_FRAME: u64 = 312 * 63;
/// An animation: 4 seconds, 25 pictures a second.
const ANIM_PICTURES: u32 = 100;
const ANIM_EVERY: u32 = 2;

/// Records an example from the moment its picture is taken on (ADR 0080, D3): `None` if nothing
/// moves. Fails if VICE left out a picture.
pub(crate) fn record(name: &str) -> R<Option<Vec<crate::site::apng::Frame>>> {
    let from = example_cycles(name);
    let file = cache().join("c64rs-runs").join(format!("anim-{name}.frames"));
    let _ = std::fs::remove_file(&file);
    let env = [
        ("VICEBOOT_FRAMES", file.display().to_string()),
        ("VICEBOOT_FRAMES_FROM", from.to_string()),
        ("VICEBOOT_FRAMES_EVERY", ANIM_EVERY.to_string()),
        ("VICEBOOT_FRAMES_COUNT", ANIM_PICTURES.to_string()),
    ];
    let cycles = from + ((ANIM_PICTURES * ANIM_EVERY + 2) as u64 * PAL_FRAME) as u32;
    run_vice_env(name, &["-speed", "1000"], cycles, &env)?;
    let data = std::fs::read(&file).map_err(|e| format!("VICE recorded nothing: {e}"))?;
    let _ = std::fs::remove_file(&file);
    let frames = parse_frames(&data)?;
    if frames.len() != ANIM_PICTURES as usize {
        return Err(format!("{} pictures recorded, not {ANIM_PICTURES}", frames.len()));
    }
    for w in frames.windows(2) {
        let d = w[1].0 - w[0].0;
        if d.abs_diff(ANIM_EVERY as u64 * PAL_FRAME) > 63 {
            return Err(format!("{d} cycles between two recorded pictures, not {}: VICE left out pictures", ANIM_EVERY as u64 * PAL_FRAME));
        }
    }
    let frames: Vec<crate::site::apng::Frame> = frames.into_iter().map(|f| f.1).collect();
    let moves = frames.windows(2).any(|w| crate::site::apng::changed(&w[0], &w[1]).is_some());
    Ok(moves.then_some(frames))
}

/// Our VICE's "VBFRAME2" records: the cycle and the picture of each.
fn parse_frames(mut f: &[u8]) -> R<Vec<(u64, crate::site::apng::Frame)>> {
    let mut v = Vec::new();
    while !f.is_empty() {
        if f.len() < 24 || &f[..8] != b"VBFRAME2" {
            return Err("not a VBFRAME2 record".into());
        }
        let n = |i: usize| u32::from_le_bytes(f[i..i + 4].try_into().unwrap());
        let (w, h) = (n(8), n(12));
        let clk = u64::from_le_bytes(f[16..24].try_into().unwrap());
        let len = 24 + (w * h * 4) as usize;
        if f.len() < len {
            return Err("a VBFRAME2 record cut short".into());
        }
        let rgb = f[24..len].chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        v.push((clk, crate::site::apng::Frame { width: w, height: h, rgb }));
        f = &f[len..];
    }
    Ok(v)
}

/// Our VICE's "VBFRAME1" dump: width, height, then 0x00RRGGBB, little endian.
fn parse_frame(f: &[u8]) -> R<(u32, u32, Vec<u8>)> {
    if f.len() < 16 || &f[..8] != b"VBFRAME1" {
        return Err("not a VBFRAME1 dump".into());
    }
    let n = |i: usize| u32::from_le_bytes(f[i..i + 4].try_into().unwrap());
    let (w, h) = (n(8), n(12));
    if f.len() - 16 != (w * h * 4) as usize {
        return Err(format!("{w}x{h} frame with {} bytes", f.len() - 16));
    }
    Ok((w, h, f[16..].chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect()))
}

pub fn write_png(path: &Path, w: u32, h: u32, rgb: &[u8]) -> R<()> {
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgb).map_err(|e| e.to_string())
}

/// Every pixel must be the same, and the picture must show something.
pub fn compare(want: &Image, w: u32, h: u32, rgb: &[u8]) -> Result<String, String> {
    if (want.width, want.height) != (w, h) {
        return Err(format!("the picture is {w}x{h}, the stored one {}x{}", want.width, want.height));
    }
    let wrong: Vec<usize> = rgb.chunks_exact(3).enumerate().filter(|(i, p)| want.at(*i as u32 % w, *i as u32 / w) != testpattern::Rgb(p[0], p[1], p[2])).map(|(i, _)| i).collect();
    if let Some(&first) = wrong.first() {
        return Err(format!("{} of {} pixels differ, the first at {},{}", wrong.len(), w * h, first as u32 % w, first as u32 / w));
    }
    let colors: std::collections::HashSet<&[u8]> = rgb.chunks_exact(3).collect();
    if colors.len() < 2 {
        return Err("the picture has only one colour".into());
    }
    Ok(format!("{w}x{h} pixels as expected"))
}

/// The notes of `melody`: frequency and gate of voice 1, worked out here from the
/// tones in Hz (PAL clock).
fn check_melody(sid: &[(u8, u8)]) -> Result<String, String> {
    const HZ: [f64; 15] = [330., 330., 349., 392., 392., 349., 330., 294., 262., 262., 294., 330., 330., 294., 294.];
    let want: Vec<u16> = HZ.iter().map(|hz| (hz * 16_777_216.0 / 985_248.0).round() as u16).collect();
    let (mut regs, mut gate, mut got) = ([0u8; 32], false, Vec::new());
    for &(r, v) in sid {
        regs[r as usize & 31] = v;
        if r == 4 {
            if v & 1 != 0 && !gate {
                got.push(regs[0] as u16 | (regs[1] as u16) << 8);
            }
            gate = v & 1 != 0;
        }
    }
    if got != want {
        return Err(format!("notes {got:?}, want {want:?}"));
    }
    if regs[24] & 15 != 15 {
        return Err(format!("volume {}", regs[24] & 15));
    }
    Ok(format!("{} notes as expected", got.len()))
}

fn check_example(name: &str, src: &Path) -> Result<String, String> {
    // An example that a user builds should get no warning, and must not be refused as too big.
    crate::c64rs::stack_warning(&prg(name))?;
    let s = show(name)?;
    let stored = src.with_file_name(format!("{name}.png"));
    let actual = cache().join("c64rs-runs").join(format!("example-{name}.png"));
    write_png(&actual, s.width, s.height, &s.rgb)?;
    let hint = || format!("; see {}. If it is right: cargo xtask c64 {name} --pictures", actual.display());
    if !stored.exists() {
        return Err(format!("no picture {}{}", stored.display(), hint()));
    }
    let want = Image::load_png(&stored)?;
    let mut detail = if crate::c64rs::SMALL.load(std::sync::atomic::Ordering::Relaxed) && OTHER_MOMENT.contains(&name) {
        another_moment(&want, s.width, s.height, &s.rgb).map_err(|e| format!("{e}; see {}", actual.display()))?
    } else {
        compare(&want, s.width, s.height, &s.rgb).map_err(|e| e + &hint())?
    };
    if name == "melody" {
        detail += ", ";
        detail += &check_melody(&s.sid)?;
    }
    let size = std::fs::metadata(prg(name)).map(|m| m.len()).unwrap_or(0);
    Ok(format!("{detail} ({size} bytes)"))
}

fn templates() -> Vec<&'static str> {
    cargo_c64::new::TEMPLATES.iter().map(|t| t.name).collect()
}

fn template_picture(name: &str) -> PathBuf {
    root().join("cargo-c64/templates").join(name).join("picture.png")
}

/// `cargo c64 ...` in `dir`, as a user starts it.
pub fn cargo_c64(dir: &Path, args: &[&str]) -> R<String> {
    cargo_c64_env(dir, args, "", &[])
}

/// The program `cargo-c64`, built first.
pub fn tool() -> R<PathBuf> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    run(Command::new(cargo).current_dir(root()).args(["build", "-q", "-p", "cargo-c64"]))?;
    // Beside this program: cargo puts both into the same folder.
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(me.parent().expect("is a file").join("cargo-c64"))
}

/// The same with somebody who types `input`, and with more environment variables.
pub fn cargo_c64_env(dir: &Path, args: &[&str], input: &str, env: &[(&str, &Path)]) -> R<String> {
    let exe = tool()?;
    // From a file: a pipe would have to be written to while the output is read.
    let typed = cache().join(format!("c64-typed-{}.txt", crate::runner::port()));
    std::fs::write(&typed, input).map_err(|e| format!("{}: {e}", typed.display()))?;
    let stdin = std::fs::File::open(&typed).map_err(|e| format!("{}: {e}", typed.display()))?;
    // With a limit: `c` in `cargo c64 debug` waits for a stop as long as nobody presses Return,
    // and a program that never stops again would hold up the whole suite (8 hours once).
    let mut c = Command::new("timeout");
    c.args(["--kill-after=10", &LIMIT.as_secs().to_string()]).arg(&exe);
    let r = crate::util::output(c.current_dir(dir).env("CARGO_TARGET_DIR", target_dir()).envs(env.iter().copied()).arg("c64").args(args).stdin(stdin));
    let _ = std::fs::remove_file(&typed);
    r.map_err(|e| if e.contains("exit status: 124") { format!("no end after {} minutes: {e}", LIMIT.as_secs() / 60) } else { e })
}

/// The most a call of `cargo c64` may take here, a first build included.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(20 * 60);

#[cfg(test)]
mod limit_tests {
    #[test]
    fn exit_status_text() {
        // `output` reports the status as std shows it: the test above looks for this text.
        let s = std::process::Command::new("sh").args(["-c", "exit 124"]).status().unwrap();
        assert!(format!("{s}").contains("exit status: 124"));
    }
}

/// Makes a project from a template in `dir`, as a user does; gives its folder. `app` gets a
/// file from the PC for its disk: the C64 must find the first note in it.
pub fn new_project(dir: &Path, package: &str, template: &str) -> R<PathBuf> {
    cargo_c64(dir, &["new", package, "--template", template])?;
    let project = dir.join(package);
    if template == "app" {
        let put = |f: &str, t: String| std::fs::write(project.join(f), t).map_err(|e| format!("{f}: {e}"));
        put("first.txt", "call ada\n".into())?;
        let manifest = std::fs::read_to_string(project.join("Cargo.toml")).map_err(|e| e.to_string())?;
        put("Cargo.toml", manifest + "\n[[package.metadata.c64.files]]\npath = \"first.txt\"\nname = \"notes\"\n")?;
    }
    Ok(project)
}

/// Makes a project from a template in an empty folder, builds it and runs its disk. Gives
/// the picture, what the tool printed, and the disk after the run.
fn run_template(name: &str) -> R<(Shown, String, Vec<u8>)> {
    let dir = cache().join("c64rs-templates");
    mkdirs(&dir)?;
    let package = format!("my-{name}");
    let _ = std::fs::remove_dir_all(dir.join(&package));
    let said = cargo_c64(&new_project(&dir, &package, name)?, &["build", "--d64"])?;
    let disk = cache().join("c64rs-runs").join(format!("template-{name}.d64"));
    mkdirs(disk.parent().expect("has a folder"))?;
    crate::util::copy(&target_dir().join("c64").join(format!("{package}.d64")), &disk)?;
    let mut more: Vec<String> = ["-speed", "1000", "-drive8type", "1541", "-drive8truedrive"].map(String::from).to_vec();
    if let Some((_, keys)) = TEMPLATE_KEYS.iter().find(|(n, _)| *n == name) {
        more.extend(["-keybuf".into(), keys.to_string()]);
    }
    let cycles = TEMPLATE_CYCLES.iter().find(|(n, _)| *n == name).ok_or_else(|| format!("no time for the template {name} in TEMPLATE_CYCLES"))?.1;
    // What moves has to start at the same time in every run, and loading from the disk takes
    // longer or shorter with every change of the SDK: the game's dice then roll other numbers.
    let prg = target_dir().join("c64").join(format!("{package}.prg"));
    let moves = matches!(name, "demo" | "game");
    if moves {
        let (want, on_disk) = (std::fs::read(&prg).map_err(|e| e.to_string())?, std::fs::read(&disk).map_err(|e| e.to_string())?);
        if crate::c64media::d64::read(&on_disk, package.to_uppercase().as_bytes()) != Some((0x82, want)) {
            return Err("the program on the disk isn't the one that was built".into());
        }
    }
    let (shown, _) = run_file(&format!("template-{name}"), if moves { &prg } else { &disk }, cycles, &more)?;
    Ok((shown, said, std::fs::read(&disk).map_err(|e| e.to_string())?))
}

fn check_template(name: &str) -> Result<String, String> {
    let (s, said, disk) = run_template(name)?;
    let actual = cache().join("c64rs-runs").join(format!("template-{name}.png"));
    write_png(&actual, s.width, s.height, &s.rgb)?;
    let stored = template_picture(name);
    let hint = || format!("; see {}. If it is right: cargo xtask c64 --templates", actual.display());
    if !stored.exists() {
        return Err(format!("no picture {}{}", stored.display(), hint()));
    }
    let want = Image::load_png(&stored)?;
    let mut detail = if crate::c64rs::SMALL.load(std::sync::atomic::Ordering::Relaxed) && OTHER_MOMENT.contains(&name) {
        another_moment(&want, s.width, s.height, &s.rgb).map_err(|e| e + &hint())?
    } else {
        compare(&want, s.width, s.height, &s.rgb).map_err(|e| e + &hint())?
    };
    if name == "app" {
        // What the C64 saved, read here on the PC.
        let want: &[u8] = b"call ada\nmilk\nbread\n";
        match crate::c64media::d64::read(&disk, b"NOTES") {
            // Two bytes for an address, then the notes (c64_kernal::file::save).
            Some((0x82, got)) if got.get(2..) == Some(want) => detail += ", the notes are on the disk",
            got => return Err(format!("the file \"notes\" is {got:02X?}, want PRG with {want:02X?} from the third byte on")),
        }
    }
    let size = said.lines().find(|l| l.ends_with(" bytes") && l.starts_with("my-")).ok_or_else(|| format!("no size in the report: {said}"))?;
    if !said.contains("What takes the space") {
        return Err(format!("no report: {said}"));
    }
    if !said.contains("\n  Stack: up to ") {
        return Err(format!("the report doesn't say how deep the stack can get (cargo-c64/src/stack.rs): {said}"));
    }
    Ok(format!("{detail} ({size})"))
}

/// A code block of the documentation.
#[derive(Debug, PartialEq)]
struct Snippet {
    file: String,
    /// Marked `picture` (```` ```ignore,picture ````): the site shows what it draws (ADR 0080, D2).
    picture: bool,
    /// Line of its first line of code.
    line: usize,
    code: Vec<String>,
}

/// The code blocks in a source file's doc comments (```` ```ignore ````: the host's
/// rustdoc can't run them) or in a Markdown file (```` ```rust ````).
fn snippets(file: &str, text: &str) -> Vec<Snippet> {
    let markdown = file.ends_with(".md");
    let mut v = Vec::new();
    let mut open: Option<Snippet> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = if markdown {
            raw
        } else {
            let t = raw.trim_start();
            let Some(t) = t.strip_prefix("///").or_else(|| t.strip_prefix("//!")) else {
                // `#![doc = include_str!(...)]`: a whole example, which is built anyway.
                continue;
            };
            t.strip_prefix(' ').unwrap_or(t)
        };
        match &mut open {
            None => {
                let Some(info) = line.trim().strip_prefix("```") else { continue };
                let words: Vec<&str> = info.split(',').map(str::trim).collect();
                if words[0] == if markdown { "rust" } else { "ignore" } {
                    open = Some(Snippet { file: file.into(), line: i + 2, picture: words.contains(&"picture"), code: Vec::new() });
                }
            }
                Some(_) if line.trim() == "```" => v.extend(open.take().filter(|s| !s.code.is_empty())),
            // rustdoc doesn't show lines that begin with "# ".
            Some(s) => s.code.push(line.trim().strip_prefix("# ").unwrap_or(line).to_string()),
        }
    }
    v
}

/// A generated source file: its text, and for each line the place in the documentation.
struct Generated {
    file: String,
    src: String,
    places: Vec<Option<(String, usize)>>,
}

impl Generated {
    fn new(file: String) -> Generated {
        Generated { file, src: String::new(), places: Vec::new() }
    }

    fn push(&mut self, line: &str, at: Option<(String, usize)>) {
        self.src.push_str(line);
        self.src.push('\n');
        self.places.push(at);
    }

    fn code(&mut self, s: &Snippet) {
        for (i, l) in s.code.iter().enumerate() {
            self.push(l, Some((s.file.clone(), s.line + i)));
        }
    }
}

/// The source files with all snippets. One with `c64::main!` or `c64_test::tests!` is a program: compiled
/// exactly as it stands in the documentation. The others go into `src/lib.rs`, each in a
/// function of its own after `use c64::prelude::*;`.
fn snippet_sources(all: &[Snippet]) -> Vec<Generated> {
    let mut lib = Generated::new("src/lib.rs".into());
    lib.push("#![no_std]", None);
    lib.push("#![allow(warnings)]", None);
    let mut files = Vec::new();
    for (n, s) in all.iter().enumerate() {
        if s.code.iter().any(|l| l.starts_with("c64::main!") || l.starts_with("c64_test::tests!")) {
            let mut g = Generated::new(format!("src/bin/program_{n}.rs"));
            g.code(s);
            files.push(g);
            continue;
        }
        // `prepare!` belongs outside functions, and so does the code shown with it.
        let outside = s.code.iter().any(|l| l.starts_with("mem::prepare!"));
        lib.push(&format!("mod snippet_{n} {{"), None);
        lib.push("use c64::prelude::*;", None);
        if !outside {
            // With `?`, a snippet ends like a doc test: `# Ok::<(), Error>(())`.
            let ok = s.code.last().and_then(|l| l.strip_prefix("Ok::<")).and_then(|l| l.strip_suffix(">(())"));
            lib.push(&ok.map_or("fn snippet() {".into(), |t| format!("fn snippet() -> Result<{t}> {{")), None);
        }
        lib.code(s);
        lib.push(if outside { "}" } else { "}}" }, None);
    }
    files.push(lib);
    files
}

/// Every code block of the documentation, and the number of files they are in.
fn all_snippets() -> R<(Vec<Snippet>, usize)> {
    let rs = root().join("c64-rs");
    let mut files = vec![rs.join("README.md")];
    // The guide and the effect articles (ADR 0080), in both languages.
    for dir in ["docs/sdk/en", "docs/sdk/en/effects", "docs/sdk/en/tools", "docs/sdk/de", "docs/sdk/de/effects", "docs/sdk/de/tools"] {
        files.extend(std::fs::read_dir(root().join(dir)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")));
    }
    // c64-test has no examples of its own, but its documentation has. With the modules in folders (c64-ui's `term/`).
    for c in crates().into_iter().chain([rs.join("c64-test")]) {
        let mut folders = vec![c.join("src")];
        while let Some(d) = folders.pop() {
            for p in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?.flatten().map(|e| e.path()) {
                if p.is_dir() {
                    folders.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    files.push(p);
                }
            }
        }
    }
    files.sort();
    let mut all = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let name = f.strip_prefix(&rs).or_else(|_| f.strip_prefix(root())).unwrap_or(f);
        all.extend(snippets(&name.display().to_string(), &text));
    }
    Ok((all, files.len()))
}

/// A crate in `dir` with `sources`, which uses every crate of the SDK.
fn snippet_crate(dir: &Path, sources: &[Generated]) -> R<()> {
    let rs = root().join("c64-rs");
    let _ = std::fs::remove_dir_all(dir.join("src"));
    mkdirs(&dir.join("src/bin"))?;
    let dep = |n: &str| format!("{n} = {{ path = {:?} }}\n", rs.join(n));
    // The same settings as c64-rs: with others, rust-mos can't even compile `core`.
    let ws = std::fs::read_to_string(rs.join("Cargo.toml")).map_err(|e| e.to_string())?;
    let profile = &ws[ws.find("[profile.release]").ok_or("c64-rs/Cargo.toml has no [profile.release]")?..];
    let manifest = format!(
        "[package]\nname = \"c64-snippets\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[dependencies]\n{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}\n{profile}",
        dep("c64"),
        dep("c64-sys"),
        dep("c64-mem"),
        dep("c64-irq"),
        dep("c64-gfx"),
        dep("c64-sound"),
        dep("c64-iec"),
        dep("c64-crunch"),
        dep("c64-loader"),
        dep("c64-fx"),
        dep("c64-data"),
        dep("c64-expansion"),
        dep("c64-ui"),
        dep("c64-kernal"),
        dep("c64lib-common"),
        dep("c64lib-copper64"),
        dep("c64lib-text"),
        dep("c64-test")
    );
    let put = |p: PathBuf, s: &str| std::fs::write(&p, s).map_err(|e| format!("{}: {e}", p.display()));
    put(dir.join("Cargo.toml"), &manifest)?;
    for g in sources {
        put(dir.join(&g.file), &g.src)?;
    }
    std::fs::copy(rs.join("Cargo.lock"), dir.join("Cargo.lock")).map_err(|e| e.to_string())?;
    Ok(())
}

fn check_snippets() -> Result<String, String> {
    let rs = root().join("c64-rs");
    let (all, files) = all_snippets()?;
    let sources = snippet_sources(&all);
    let dir = cache().join("c64rs-snippets");
    snippet_crate(&dir, &sources)?;
    let tc = crate::mos::ensure()?;
    // In c64-rs, for its .cargo/config.toml.
    let out = tc
        .cargo()
        .current_dir(&rs)
        .env("CARGO_TARGET_DIR", target_dir())
        .args(["check", "--release", "--message-format", "short", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(format!("{} code blocks of {} files compile, {} of them whole programs", all.len(), files, sources.len() - 1));
    }
    let log = String::from_utf8_lossy(&out.stderr);
    let errors = snippet_errors(&log, &sources);
    Err(if errors.is_empty() { log.lines().rev().take(8).collect::<Vec<_>>().join(" / ") } else { format!("{} errors: {}", errors.len(), errors.join(" | ")) })
}

/// Where the pictures of the code blocks marked `picture` are kept: `<key>.png` (`site::picture_key`).
fn doc_pictures_dir() -> PathBuf {
    root().join("c64-rs/doc-pictures")
}

/// The code blocks marked `picture`, each as a program of its own that stays on its picture:
/// (key, source). A block that is a whole program already stays as it is.
fn picture_programs(all: &[Snippet]) -> Vec<(String, Generated)> {
    let mut v: Vec<(String, Generated)> = Vec::new();
    for s in all.iter().filter(|s| s.picture) {
        let key = crate::site::picture_key(&s.code.iter().map(String::as_str).collect::<Vec<_>>());
        if v.iter().any(|(k, _)| *k == key) {
            continue;
        }
        let mut g = Generated::new(format!("src/bin/picture_{key}.rs"));
        if s.code.iter().any(|l| l.starts_with("c64::main!")) {
            g.code(s);
        } else {
            for l in ["#![no_std]", "#![no_main]", "#![allow(warnings)]", "use c64::prelude::*;", "c64::main!(start);", "fn start() {"] {
                g.push(l, None);
            }
            // With `?`: as a closure that gives a Result.
            let ok = s.code.last().and_then(|l| l.strip_prefix("Ok::<")).and_then(|l| l.strip_suffix(">(())"));
            if let Some(t) = ok {
                g.push(&format!("let _ = (|| -> Result<{t}> {{"), None);
            }
            g.code(s);
            if ok.is_some() {
                g.push("})();", None);
            }
            // It stays on its picture: when `start` returns, the C64 goes back to BASIC.
            g.push("loop {}", None);
            g.push("}", None);
        }
        v.push((key, g));
    }
    v
}

/// Builds the programs of the code blocks marked `picture`: (key, program, place in the docs).
fn build_doc_pictures() -> R<Vec<(String, PathBuf, String)>> {
    let (all, _) = all_snippets()?;
    let progs = picture_programs(&all);
    let place = |key: &str| all.iter().find(|s| s.picture && crate::site::picture_key(&s.code.iter().map(String::as_str).collect::<Vec<_>>()) == key).map(|s| format!("{}:{}", s.file, s.line)).unwrap_or_default();
    let mut sources: Vec<Generated> = progs.iter().map(|(_, g)| Generated { file: g.file.clone(), src: g.src.clone(), places: g.places.clone() }).collect();
    let mut lib = Generated::new("src/lib.rs".into());
    lib.push("#![no_std]", None);
    sources.push(lib);
    let dir = cache().join("c64rs-doc-pictures");
    snippet_crate(&dir, &sources)?;
    let out = crate::mos::ensure()?
        .cargo()
        .current_dir(root().join("c64-rs"))
        .env("CARGO_TARGET_DIR", target_dir())
        .args(["build", "--release", "--bins", "--message-format", "short", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let log = String::from_utf8_lossy(&out.stderr);
        let errors = snippet_errors(&log, &sources);
        return Err(if errors.is_empty() { log.lines().rev().take(8).collect::<Vec<_>>().join(" / ") } else { errors.join(" | ") });
    }
    let bin = target_dir().join("mos-unknown-none/release");
    Ok(progs.into_iter().map(|(k, _)| (k.clone(), bin.join(format!("picture_{k}")), place(&k))).collect())
}

fn show_doc_picture(key: &str, prg: &Path) -> R<Shown> {
    Ok(run_file(&format!("docpic-{key}"), prg, CYCLES, &["-speed".to_string(), "1000".to_string()])?.0)
}

/// Case `c64rs-doc-pictures`: every code block marked `picture` draws what its stored picture shows,
/// and every stored picture belongs to one.
fn check_doc_pictures() -> Result<String, String> {
    let progs = build_doc_pictures()?;
    let mut errors = Vec::new();
    let dir = doc_pictures_dir();
    for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if !progs.iter().any(|(k, ..)| format!("{k}.png") == name) {
            errors.push(format!("{name}: no code block has this picture any more; delete it"));
        }
    }
    let done = crate::c64rs::side_by_side(&progs, |_| 1.0, |(key, prg, place)| -> Result<(), String> {
        let s = show_doc_picture(key, prg).map_err(|e| format!("{place}: {e}"))?;
        let actual = cache().join("c64rs-runs").join(format!("docpic-{key}.png"));
        write_png(&actual, s.width, s.height, &s.rgb)?;
        let hint = || format!(" ({place}; see {}. If it is right: cargo xtask c64 --doc-pictures)", actual.display());
        let stored = dir.join(format!("{key}.png"));
        if !stored.exists() {
            return Err(format!("no picture {}{}", stored.strip_prefix(root()).unwrap_or(&stored).display(), hint()));
        }
        compare(&Image::load_png(&stored)?, s.width, s.height, &s.rgb).map(|_| ()).map_err(|e| e + &hint())
    });
    errors.extend(done.into_iter().filter_map(|(r, _)| r.err()));
    if errors.is_empty() {
        Ok(format!("{} code blocks show what their pictures show", progs.len()))
    } else {
        Err(errors.join(" | "))
    }
}

/// Cargo's short errors with the place in the documentation: `src/lib.rs:12:5: error: …`.
fn snippet_errors(log: &str, sources: &[Generated]) -> Vec<String> {
    log.lines()
        .filter(|l| l.contains(": error"))
        .map(|l| {
            let mut p = l.splitn(4, ':');
            let (Some(file), Some(line), Some(_), Some(text)) = (p.next(), p.next().and_then(|n| n.parse::<usize>().ok()), p.next(), p.next()) else { return l.to_string() };
            let place = sources.iter().find(|g| file.ends_with(&g.file)).and_then(|g| g.places.get(line.wrapping_sub(1)));
            match place {
                Some(Some((f, n))) => format!("{f}:{n}:{text}"),
                _ => l.to_string(),
            }
        })
        .collect()
}

/// Builds the documentation with the PC's rustdoc: rust-mos has none.
/// rustdoc's JSON of every crate (`<crate>.json`), for the checks and the site.
pub(crate) fn doc_json() -> R<PathBuf> {
    // With the hidden items: what a `#[doc(inline)]` re-export shows (`rle::pack!`) is one of them.
    // The site and the check of the samples leave out the others (`site::api::Api::placed`).
    rustdoc("c64rs-docjson", "-Z unstable-options --output-format json --document-hidden-items", &[])
}

/// The documentation site (ADR 0080) into `out`; the problems it finds are errors.
pub(crate) fn build_site(out: &Path) -> R<crate::site::Report> {
    // `SITE_JSON=<folder>`: rustdoc's JSON from there, without making it again (while writing pages).
    let json = match std::env::var("SITE_JSON") {
        Ok(d) => PathBuf::from(d),
        Err(_) => doc_json()?,
    };
    let (anims, failed) = animations()?;
    let mut r = crate::site::build(&json, out, &anims)?;
    r.problems.extend(failed);
    Ok(r)
}

/// The examples that move, recorded as APNG (ADR 0080, D3): (name → file, failures). Kept in the cache
/// under the hash of the program: only a changed example is recorded again.
fn animations() -> R<(BTreeMap<String, PathBuf>, Vec<String>)> {
    build()?;
    let dir = cache().join("c64rs-anim");
    mkdirs(&dir)?;
    let mut jobs = Vec::new();
    let mut anims = BTreeMap::new();
    for (n, _) in examples()? {
        let bytes = std::fs::read(prg(&n)).map_err(|e| format!("{}: {e}", prg(&n).display()))?;
        // FNV-1a over the program.
        let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
        let (anim, still) = (dir.join(format!("{n}-{hash:016x}.png")), dir.join(format!("{n}-{hash:016x}.still")));
        // Recordings of earlier versions go.
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let f = e.path();
            let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if stem.rsplit_once('-').is_some_and(|(a, h)| a == n && h != format!("{hash:016x}")) {
                let _ = std::fs::remove_file(f);
            }
        }
        if anim.exists() {
            anims.insert(n, anim);
        } else if !still.exists() {
            jobs.push((n, anim, still));
        }
    }
    let done = crate::c64rs::side_by_side(&jobs, |_| 1.0, |(n, anim, still)| -> Result<bool, String> {
        match record(n)? {
            Some(frames) => crate::site::apng::write(anim, &frames, (ANIM_EVERY as u16, 50)).map(|()| true),
            None => std::fs::write(still, b"").map(|()| false).map_err(|e| e.to_string()),
        }
    });
    let mut failed = Vec::new();
    for ((n, anim, _), (r, _)) in jobs.into_iter().zip(done) {
        match r {
            Ok(true) => {
                anims.insert(n, anim);
            }
            Ok(false) => {}
            Err(e) => failed.push(format!("the animation of {n}: {e}")),
        }
    }
    Ok((anims, failed))
}

/// The site, built once for `c64rs-site` and `c64rs-site-browser`.
fn site_built() -> Result<(PathBuf, std::sync::Arc<crate::site::Report>), String> {
    static BUILT: std::sync::Mutex<Option<Result<std::sync::Arc<crate::site::Report>, String>>> = std::sync::Mutex::new(None);
    let out = cache().join("c64rs-site");
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    let r = built.get_or_insert_with(|| build_site(&out).map(std::sync::Arc::new)).clone()?;
    Ok((out, r))
}

fn check_site() -> Result<String, String> {
    let (_, r) = site_built()?;
    let german = format!("German: {} of {} API entries ({} out of date)", r.german_entries, r.entries, r.german_stale);
    // Both halves complete (ADR 0080): an English change needs its German in the same commit.
    if r.german_entries < r.entries || !r.untranslated.is_empty() {
        let pages: Vec<&str> = r.untranslated.iter().take(8).map(String::as_str).collect();
        return Err(format!(
            "{german}; German pages showing English: {} ({}). SITE_GERMAN_TODO=<folder> cargo xtask c64 --site lists the API entries to write, with their fingerprints",
            r.untranslated.len(),
            pages.join(", ")
        ));
    }
    if !r.problems.is_empty() {
        let n = r.problems.len();
        let shown: Vec<&String> = r.problems.iter().take(25).collect();
        return Err(format!("{n} problems: {}", shown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" | ")));
    }
    Ok(format!("{} pages in each language, {} pictures, every link leads somewhere; {german}", r.pages, r.pictures))
}

/// A program for the site's checks: Linux's own, or Windows' through WSL (then it gets Windows paths).
fn host_program(linux: &[&str], windows: &str) -> Option<(PathBuf, bool)> {
    for l in linux {
        if let Ok(o) = Command::new("sh").args(["-c", &format!("command -v {l}")]).output()
            && o.status.success()
        {
            return Some((PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()), false));
        }
    }
    let w = PathBuf::from(windows);
    w.exists().then_some((w, true))
}

/// A path as a program from Windows needs it (`wslpath -w`).
fn windows_path(p: &Path) -> Result<String, String> {
    let o = Command::new("wslpath").arg("-w").arg(p).output().map_err(|e| format!("wslpath: {e}"))?;
    if !o.status.success() {
        return Err(format!("wslpath {}: {}", p.display(), String::from_utf8_lossy(&o.stderr)));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn node() -> Result<(PathBuf, bool), String> {
    host_program(&["node"], "/mnt/c/Program Files/nodejs/node.exe").ok_or_else(|| "no Node.js (node, or Windows' C:\\Program Files\\nodejs)".into())
}

/// Case `c64rs-site-js`: the logic of the site's tools (`docs/sdk/assets/tools.js`: sprite and character shapes,
/// the raster time, the SID's envelope, register bits) passes its tests, `tools.test.js`, under Node.
fn check_site_js() -> Result<String, String> {
    let (node, _) = node()?;
    let out = Command::new(&node).current_dir(root()).args(["--test", "docs/sdk/assets/tools.test.js"]).output().map_err(|e| format!("{}: {e}", node.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let count = |w: &str| text.lines().find_map(|l| l.strip_prefix(&format!("# {w} ")).and_then(|n| n.trim().parse::<u32>().ok()));
    let (pass, fail) = (count("pass").unwrap_or(0), count("fail").unwrap_or(0));
    if !out.status.success() || fail > 0 || pass == 0 {
        let bad: Vec<&str> = text.lines().filter(|l| l.starts_with("not ok") || l.contains("Error")).take(8).collect();
        return Err(format!("{pass} passed, {fail} failed: {} {}", bad.join(" | "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(format!("{pass} tests of the tools' logic pass"))
}

/// Case `c64rs-site-browser`: the site's pages with a tool, its front pages and some API pages load in headless
/// Chrome without a script error, a console error or a file that didn't load, and every tool builds itself, in
/// the light and the dark colours (`tools/site-check.js`). Every animation moves, in the `--small` run all but those of
/// [`OTHER_MOMENT`].
fn check_site_browser() -> Result<String, String> {
    let (out, _) = site_built()?;
    let (node, windows) = node()?;
    let (chrome, chrome_windows) = host_program(&["chromium", "chromium-browser", "google-chrome"], "/mnt/c/Program Files/Google/Chrome/Application/chrome.exe")
        .ok_or("no Chrome (chromium, or Windows' Google Chrome)")?;
    if windows != chrome_windows {
        return Err("Node and Chrome must both be Linux' or both Windows'".into());
    }
    let (script, site, chrome) = if windows {
        (windows_path(&root().join("tools/site-check.js"))?, windows_path(&out)?, windows_path(&chrome)?)
    } else {
        (root().join("tools/site-check.js").display().to_string(), out.display().to_string(), chrome.display().to_string())
    };
    let mut lines = Vec::new();
    for dark in [false, true] {
        let mut c = Command::new(&node);
        c.args([&script, &chrome, &site]);
        if dark {
            c.arg("--dark");
        }
        // The `--small` run records slower programs: those that may show another moment may also stand still there.
        if crate::c64rs::SMALL.load(std::sync::atomic::Ordering::Relaxed) {
            c.args(["--may-stand", &OTHER_MOMENT.join(",")]);
        }
        let o = c.output().map_err(|e| format!("{}: {e}", node.display()))?;
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        if !o.status.success() {
            let bad: Vec<&str> = text.lines().filter(|l| !l.starts_with("ok ")).take(12).collect();
            return Err(format!("{}{} {}", if dark { "dark: " } else { "" }, bad.join(" | "), String::from_utf8_lossy(&o.stderr).trim()));
        }
        lines.push(text.lines().last().unwrap_or("").to_string());
    }
    Ok(format!("{} (light), {} (dark)", lines[0], lines[1]))
}

pub(crate) fn build_docs() -> R<PathBuf> {
    rustdoc("c64rs-doc", "-D warnings", &["--exclude", "c64-test"])
}

fn rustdoc(dir: &str, flags: &str, more: &[&str]) -> R<PathBuf> {
    let tc = crate::mos::ensure()?;
    let target = cache().join(dir);
    let doc = target.join("x86_64-unknown-linux-gnu/doc");
    let _ = std::fs::remove_dir_all(&doc);
    let mut c = Command::new("cargo");
    // Not in c64-rs: its .cargo/config.toml is for the 6502. The assembler for the
    // build scripts comes from the 6502 toolchain, but its cargo must not be first.
    let path = format!("{}:{}", std::env::var("PATH").unwrap_or_default(), tc.path().to_string_lossy());
    let out = c
        .current_dir(root())
        .env("PATH", path)
        .env("CARGO_TARGET_DIR", &target)
        .env("RUSTDOCFLAGS", flags)
        .args(["doc", "--no-deps", "--target", "x86_64-unknown-linux-gnu", "--workspace", "--exclude", "c64-tests", "--manifest-path"])
        .arg(root().join("c64-rs/Cargo.toml"))
        .args(more)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let log = String::from_utf8_lossy(&out.stderr);
        // Each error and its place; not the places that only explain a warning.
        let mut lines: Vec<&str> = Vec::new();
        for l in log.lines() {
            let t = l.trim_start();
            if l.starts_with("error") || (t.starts_with("-->") && lines.last().is_some_and(|p| p.starts_with("error"))) {
                lines.push(t);
            }
        }
        lines.truncate(60);
        return Err(format!("rustdoc: {}", lines.join(" ")));
    }
    Ok(doc)
}

/// Every entry of the API has a sample in its documentation (the owner's rule, SPEC §6).
/// rustdoc itself says what the entries are, so macros can't hide any.
fn check_samples() -> Result<String, String> {
    let doc = doc_json()?;
    // The entries are those the site shows: not hidden, or shown by a `#[doc(inline)]` re-export.
    let mut names: Vec<String> = std::fs::read_dir(&doc).map_err(|e| e.to_string())?.flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|_| e.path().extension().is_some_and(|x| x == "json"))).collect();
    names.sort();
    let site = crate::site::api::Api::load(&doc, &names)?;
    let (mut entries, mut missing) = (0, Vec::new());
    for c in crates().into_iter().chain([root().join("c64-rs/c64-test")]) {
        let name = c.file_name().unwrap_or_default().to_string_lossy().replace('-', "_");
        let file = doc.join(format!("{name}.json"));
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let api = serde_json::from_str(&text).map_err(|e| format!("{name}.json: {e}"))?;
        // A path from the workspace, or from the repository.
        let line = |f: &str, n: usize| {
            let text = [root(), root().join("c64-rs")].iter().find_map(|d| std::fs::read_to_string(d.join(f)).ok())?;
            text.lines().nth(n - 1).map(str::to_string)
        };
        let placed = |id: &str| site.placed(&name, id);
        let (n, m) = without_sample(&api, &line, &placed);
        if n == 0 {
            return Err(format!("{name}.json has no public entries: has rustdoc's format changed?"));
        }
        entries += n;
        missing.extend(m);
    }
    if missing.is_empty() {
        return Ok(format!("all {entries} entries of the API have a sample"));
    }
    Err(format!("{} of {entries} entries without a sample in their documentation: {}", missing.len(), missing.join(", ")))
}

/// The number of public entries in rustdoc's JSON, and those without a sample: a code block of
/// its own for functions, macros, types and constants; for variants, flags and fields it is
/// enough that a code block on the page of their type names them.
fn without_sample(api: &serde_json::Value, source: &dyn Fn(&str, usize) -> Option<String>, placed: &dyn Fn(&str) -> bool) -> (usize, Vec<String>) {
    use serde_json::Value;
    let empty = serde_json::Map::new();
    let index = api["index"].as_object().unwrap_or(&empty);
    let ids = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().map(Value::to_string).collect() };
    let kind = |i: &Value| i["inner"].as_object().and_then(|o| o.keys().next().cloned()).unwrap_or_default();
    // The type or trait each item belongs to, and what an `impl` of a trait repeats.
    let (mut owner, mut repeated) = (std::collections::HashMap::new(), std::collections::HashSet::new());
    for (id, i) in index {
        let inner = &i["inner"];
        if inner["impl"].is_object() {
            let im = &inner["impl"];
            for x in ids(&im["items"]) {
                if im["trait"].is_null() {
                    owner.insert(x, im["for"]["resolved_path"]["id"].to_string());
                } else {
                    repeated.insert(x);
                }
            }
        }
        for x in ids(&inner["trait"]["items"]).into_iter().chain(ids(&inner["enum"]["variants"])).chain(ids(&inner["struct"]["kind"]["plain"]["fields"])) {
            owner.insert(x, id.clone());
        }
    }
    let code = |i: &Value| {
        let (mut out, mut inside) = (String::new(), false);
        for l in i["docs"].as_str().unwrap_or_default().lines() {
            if l.trim_start().starts_with("```") {
                inside = !inside;
            } else if inside {
                out.push_str(l);
                out.push('\n');
            }
        }
        out
    };
    // All code blocks of a type's page.
    let mut pages: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    for (id, i) in index {
        let page = owner.get(id).map_or(id.as_str(), String::as_str);
        pages.entry(page).or_default().push_str(&code(i));
    }
    let (mut n, mut missing) = (0, Vec::new());
    for (id, i) in index {
        let k = kind(i);
        let own = matches!(k.as_str(), "function" | "macro" | "constant" | "assoc_const" | "struct" | "enum" | "union" | "trait" | "static" | "type_alias");
        let part = matches!(k.as_str(), "variant" | "struct_field");
        let visible = matches!(i["visibility"].as_str(), Some("public" | "default"));
        if i["crate_id"] != 0 || !visible || repeated.contains(id) || !(own || part) || !placed(id) {
            continue;
        }
        let (file, line) = (i["span"]["filename"].as_str().unwrap_or("?"), i["span"]["begin"][0].as_u64().unwrap_or(1) as usize);
        let bitflags = source(file, line).is_some_and(|l| l.trim_start().starts_with("bitflags!"));
        let name = i["name"].as_str().unwrap_or("?");
        // The methods of the crate bitflags, the same for all types, and the fields of tuples.
        if (bitflags && k == "function") || name.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        n += 1;
        let page = owner.get(id);
        let shown = if part || (bitflags && k == "assoc_const") {
            page.and_then(|p| pages.get(p.as_str())).is_some_and(|p| p.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == name))
        } else {
            !code(i).trim().is_empty()
        };
        if !shown {
            let of = page.and_then(|p| index.get(p)).and_then(|t| t["name"].as_str()).map_or(String::new(), |t| format!("{t}::"));
            missing.push(format!("{of}{name} ({file}:{line})"));
        }
    }
    missing.sort();
    (n, missing)
}

fn check_docs() -> Result<String, String> {
    let doc = build_docs()?;
    const CRATES: [&str; 17] = ["c64", "c64_crunch", "c64_expansion", "c64_loader", "c64_fx", "c64_data", "c64_ui", "c64_gfx", "c64_iec", "c64_sound", "c64_sys", "c64_mem", "c64_irq", "c64_kernal", "c64lib_common", "c64lib_copper64", "c64lib_text"];
    for c in CRATES {
        if !doc.join(c).join("index.html").exists() {
            return Err(format!("no page for {c}"));
        }
    }
    // The examples in the crates' pages come from the example files.
    let page = std::fs::read_to_string(doc.join("c64/index.html")).map_err(|e| e.to_string())?;
    if !page.contains("Hello, C64!") {
        return Err("the start page doesn't show the hello example".into());
    }
    Ok(format!("{} crates, no warnings", CRATES.len()))
}

pub fn suite(results: &mut Results) {
    // `wall`: for cases that ran side by side, their own time.
    let mut push = |name: String, r: Result<String, String>, wall: Option<std::time::Duration>| {
        let (ok, detail) = match r {
            Ok(d) => (true, d),
            Err(d) => (false, d),
        };
        let result = CaseResult { suite: "c64", name, ok, detail };
        match wall {
            Some(wall) => results.push_timed(result, wall),
            None => results.push(result),
        }
    };
    let timed = |name: &str, f: &dyn Fn() -> Result<String, String>| crate::timing::time(crate::timing::Phase::Host, name, f);
    for (name, f) in [("c64rs-doc-snippets", check_snippets as fn() -> Result<String, String>), ("c64rs-docs", check_docs), ("c64rs-doc-samples", check_samples), ("c64rs-doc-pictures", check_doc_pictures), ("c64rs-site", check_site), ("c64rs-site-js", check_site_js), ("c64rs-site-browser", check_site_browser)] {
        if selected(name) {
            push(name.into(), timed(name, &f), None);
        }
    }
    for t in templates() {
        let name = format!("c64rs-template-{t}");
        if selected(&name) {
            push(name.clone(), timed(&name, &|| check_template(t)), None);
        }
    }
    for (name, f) in [("c64rs-run-linux", crate::c64run::linux as fn() -> Result<String, String>), ("c64rs-run-pointer", crate::c64run::pointer), ("c64rs-small", crate::c64run::small), ("c64rs-debug-linux", crate::c64run::debug), ("c64rs-debug-local", crate::c64run::debug_local), ("c64rs-test-command", crate::c64run::test_command), ("c64rs-acceptance-linux", crate::c64run::acceptance_linux), ("c64rs-ramdrive-basic", crate::c64run::ramdrive_basic)] {
        if selected(name) {
            push(name.into(), timed(name, &f), None);
        }
    }
    let cases: Vec<_> = picture_tests().into_iter().flat_map(|(n, src)| MACHINES.map(|m| (format!("c64rs-picture-{n}{}", m.0), n.clone(), src.clone(), m))).filter(|c| selected(&c.0)).collect();
    if !cases.is_empty() {
        let built = timed("c64rs-pictures-build", &|| build_picture_tests().map(|()| String::new()));
        let done = crate::c64rs::side_by_side(&cases, |c| crate::c64rs::last_time(&c.0), |(name, n, src, m)| match &built {
            Ok(_) => timed(name, &|| check_picture_test(n, src, m)),
            Err(e) => Err(format!("build failed: {e}")),
        });
        for ((name, ..), (r, wall)) in cases.into_iter().zip(done) {
            push(name, r, Some(wall));
        }
    }
    let list = match examples() {
        Ok(l) => l,
        Err(e) => return push("c64rs-examples".into(), Err(e), None),
    };
    let list: Vec<_> = list.into_iter().filter(|(n, _)| selected(&format!("c64rs-example-{n}"))).collect();
    if list.is_empty() {
        return;
    }
    let built = timed("c64rs-examples-build", &|| build().map(|()| String::new()));
    let done = crate::c64rs::side_by_side(&list, |(n, _)| crate::c64rs::last_time(&format!("c64rs-example-{n}")), |(n, src)| match &built {
        Ok(_) => timed(&format!("c64rs-example-{n}"), &|| check_example(n, src)),
        Err(e) => Err(format!("build failed: {e}")),
    });
    for ((n, _), (r, wall)) in list.into_iter().zip(done) {
        push(format!("c64rs-example-{n}"), r, Some(wall));
    }
}

/// `cargo xtask c64 [<example>...] [--pictures] [--doc]`: builds examples (all
/// without names) into `out/c64/`, and the documentation into `out/c64/doc/`.
/// `--pictures` takes the examples' pictures again, `--templates` those of `cargo c64 new`,
/// `--test-pictures` those of the test programs in `c64-rs/tests/examples`.
pub fn cmd(args: &[&str]) -> R<()> {
    let all = examples()?;
    let (flags, names): (Vec<&str>, Vec<&str>) = args.iter().partition(|a| a.starts_with("--"));
    if let Some(f) = flags.iter().find(|f| !["--pictures", "--templates", "--test-pictures", "--doc-pictures", "--doc", "--site"].contains(*f)) {
        return Err(format!("c64: unknown option {f} (--pictures, --templates, --test-pictures, --doc-pictures, --doc, --site)"));
    }
    if flags.contains(&"--doc-pictures") {
        let dir = doc_pictures_dir();
        mkdirs(&dir)?;
        let progs = build_doc_pictures()?;
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if !progs.iter().any(|(k, ..)| std::ffi::OsString::from(format!("{k}.png")) == f.file_name()) {
                std::fs::remove_file(f.path()).map_err(|e| e.to_string())?;
                println!("deleted {}", f.path().display());
            }
        }
        for (key, prg, place) in &progs {
            let s = show_doc_picture(key, prg)?;
            let to = dir.join(format!("{key}.png"));
            write_png(&to, s.width, s.height, &s.rgb)?;
            println!("picture {} ({place})", to.strip_prefix(root()).unwrap_or(&to).display());
        }
        return Ok(());
    }
    if let Some(n) = names.iter().find(|n| !all.iter().any(|(a, _)| a == *n)) {
        return Err(format!("no example {n}; there are: {}", all.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let out = root().join("out/c64");
    mkdirs(&out)?;
    if flags.contains(&"--doc") {
        let doc = build_docs()?;
        let to = out.join("doc");
        let _ = std::fs::remove_dir_all(&to);
        run(Command::new("cp").arg("-r").arg(&doc).arg(&to))?;
        println!("out/c64/doc/c64/index.html");
    }
    if flags.contains(&"--site") {
        let to = out.join("site");
        let r = build_site(&to)?;
        for p in r.problems.iter().take(200) {
            println!("  problem: {p}");
        }
        println!("out/c64/site/index.html: {} pages in each language, {} problems; German: {} of {} API entries", r.pages, r.problems.len(), r.german_entries, r.entries);
        if !r.problems.is_empty() {
            return Err(format!("the site has {} problems (above)", r.problems.len()));
        }
        return Ok(());
    }
    if flags.contains(&"--templates") {
        for t in templates() {
            let (s, ..) = run_template(t)?;
            write_png(&template_picture(t), s.width, s.height, &s.rgb)?;
            println!("picture {}", template_picture(t).display());
        }
        return Ok(());
    }
    if flags.contains(&"--test-pictures") {
        build_picture_tests()?;
        for (n, src) in picture_tests() {
            for m in MACHINES {
                let s = show_picture_test(&n, &m)?;
                let to = src.with_file_name(format!("{n}{}.png", m.0));
                write_png(&to, s.width, s.height, &s.rgb)?;
                println!("picture {}", to.display());
            }
        }
        return Ok(());
    }
    build()?;
    for (n, src) in all.iter().filter(|(n, _)| names.is_empty() || names.contains(&n.as_str())) {
        let to = out.join(format!("{n}.prg"));
        let bytes = std::fs::copy(prg(n), &to).map_err(|e| format!("{}: {e}", to.display()))?;
        println!("out/c64/{n}.prg ({bytes} bytes)");
        if flags.contains(&"--pictures") {
            let s = show(n)?;
            let picture = src.with_file_name(format!("{n}.png"));
            write_png(&picture, s.width, s.height, &s.rgb)?;
            println!("  picture {}", picture.strip_prefix(root()).unwrap_or(src).display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of 40 x 30 dots: a border of 4 in colour `border`, inside colour 2, with a block (10 % of it) in colour
    /// `inner` and dot 500 in colour `dot`.
    fn picture(border: u8, inner: u8, dot: u8) -> Image {
        let (w, h) = (40u32, 30u32);
        let mut rgb = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let c = if x < 4 || y < 4 || x >= w - 4 || y >= h - 4 {
                    border
                } else if (10..22).contains(&x) && (10..20).contains(&y) {
                    inner
                } else {
                    2
                };
                rgb.extend([c, c, c]);
            }
        }
        rgb[3 * 500..3 * 501].copy_from_slice(&[dot; 3]);
        Image { width: w, height: h, rgb }
    }

    #[test]
    fn another_moment_but_no_error_screen() {
        let want = picture(1, 5, 2);
        let check = |p: Image| another_moment(&want, p.width, p.height, &p.rgb);
        assert!(check(picture(1, 5, 2)).is_ok());
        // A sprite of a new colour somewhere: another moment.
        assert!(check(picture(1, 5, 9)).is_ok());
        // Another border, as on the error screen.
        assert!(check(picture(7, 5, 2)).unwrap_err().contains("border"));
        // Only 10 % different, but a colour of the picture is gone.
        assert!(check(picture(1, 2, 2)).unwrap_err().contains("is gone"));
        // More than half different.
        assert!(check(Image { rgb: vec![1; 40 * 30 * 3], ..picture(1, 5, 2) }).unwrap_err().contains("more than"));
    }

    #[test]
    fn finds_entries_without_a_sample() {
        let item = |name: &str, vis: &str, line: u32, docs: &str, inner: serde_json::Value| serde_json::json!({"crate_id": 0, "name": name, "visibility": vis, "docs": docs, "inner": inner, "span": {"filename": "a.rs", "begin": [line, 1]}});
        let sample = "Text.\n\n```ignore\nMode::Fast; // and Mode::FLAG\n```\n";
        let f = || serde_json::json!({"function": {}});
        let api = serde_json::json!({"index": {
            "1": item("good", "public", 1, sample, f()),
            "2": item("no_docs", "public", 1, "Only text about Fast.", f()),
            "3": item("private", "crate", 1, "", f()),
            "4": item("Mode", "public", 1, sample, serde_json::json!({"enum": {"variants": [5, 6]}})),
            "5": item("Fast", "default", 1, "", serde_json::json!({"variant": {}})),
            "6": item("Slow", "default", 1, "Text.", serde_json::json!({"variant": {}})),
            "7": item("", "default", 1, "", serde_json::json!({"impl": {"trait": null, "for": {"resolved_path": {"id": 4}}, "items": [8, 9, 10]}})),
            "8": item("method", "public", 1, "", f()),
            "9": item("FLAG", "public", 2, "", serde_json::json!({"assoc_const": {}})),
            "10": item("contains", "public", 2, "", f()),
            "11": item("", "default", 1, "", serde_json::json!({"impl": {"trait": {"path": "Clone"}, "for": {"resolved_path": {"id": 4}}, "items": [12]}})),
            "12": item("clone", "default", 1, "", f()),
            "13": item("EMPTY", "public", 1, "```ignore\n```", serde_json::json!({"constant": {}})),
        }});
        // Line 2 is where bitflags! stands, which makes `contains` and the flags.
        let (n, missing) = without_sample(&api, &|_, line| Some(if line == 2 { "bitflags! {".into() } else { String::new() }), &|_| true);
        assert_eq!(missing, ["EMPTY (a.rs:1)", "Mode::Slow (a.rs:1)", "Mode::method (a.rs:1)", "no_docs (a.rs:1)"]);
        assert_eq!(n, 8);
    }

    #[test]
    fn finds_code_blocks() {
        let src = "/// Text.\n///\n/// ```ignore\n/// a();\n/// # hidden();\n///     b();\n/// ```\npub fn f() {}\n\
                   //! ```ignore\n#![doc = include_str!(\"x.rs\")]\n//! ```\n/// ```text\n/// no\n/// ```\n";
        assert_eq!(snippets("a.rs", src), [Snippet { file: "a.rs".into(), line: 4, picture: false, code: vec!["a();".into(), "hidden();".into(), "    b();".into()] }]);
        assert_eq!(snippets("a.md", "```sh\nls\n```\n```rust\nx\n```\n"), [Snippet { file: "a.md".into(), line: 5, picture: false, code: vec!["x".into()] }]);
        let s = snippets("a.rs", "/// ```ignore,picture\n/// # use x;\n/// a();\n/// ```\n");
        assert!(s[0].picture);
        // The site finds the picture by the same key from the block's text.
        assert_eq!(crate::site::picture_key(&s[0].code.iter().map(String::as_str).collect::<Vec<_>>()), crate::site::picture_key(&["# use x;", "a();"]));
    }

    #[test]
    fn errors_name_the_place_in_the_docs() {
        let all = snippets("a.rs", "/// ```ignore\n/// good();\n/// bad();\n/// ```\n//! ```ignore\n//! #![no_std]\n//! c64::main!(x);\n//! ```\n");
        let sources = snippet_sources(&all);
        let [program, lib] = &sources[..] else { panic!("{} files", sources.len()) };
        assert_eq!(program.src, "#![no_std]\nc64::main!(x);\n");
        assert_eq!(lib.src.lines().count(), lib.places.len());
        let at = lib.src.lines().position(|l| l == "bad();").unwrap();
        let log = format!("{}:2:1: error: x\nsrc/lib.rs:{}:1: error[E0425]: cannot find function\nwarning: x", program.file, at + 1);
        assert_eq!(snippet_errors(&log, &sources), ["a.rs:7: error: x", "a.rs:3: error[E0425]: cannot find function"]);
    }

    /// The check must see one wrong pixel, a wrong size and an empty picture.
    #[test]
    fn pictures_are_compared() {
        let p = std::env::temp_dir().join(format!("c64examples-{}.png", std::process::id()));
        let good: Vec<u8> = (0..4 * 3 * 3).map(|i| i as u8).collect();
        write_png(&p, 4, 3, &good).unwrap();
        let img = Image::load_png(&p).unwrap();
        assert!(compare(&img, 4, 3, &good).is_ok());
        let mut bad = good.clone();
        bad[3 * 5 + 1] ^= 1;
        assert!(compare(&img, 4, 3, &bad).unwrap_err().contains("1 of 12 pixels differ, the first at 1,1"));
        assert!(compare(&img, 3, 4, &good).is_err());
        write_png(&p, 4, 3, &[7; 36]).unwrap();
        assert!(compare(&Image::load_png(&p).unwrap(), 4, 3, &[7; 36]).is_err());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn frame_dump() {
        let mut f = b"VBFRAME1\x02\0\0\0\x01\0\0\0".to_vec();
        f.extend([3, 2, 1, 0, 6, 5, 4, 0]);
        assert_eq!(parse_frame(&f).unwrap(), (2, 1, vec![1, 2, 3, 4, 5, 6]));
        f.pop();
        assert!(parse_frame(&f).is_err());
    }

    #[test]
    fn melody_check_hears_a_wrong_note() {
        let mut sid = vec![(24, 15)];
        for hz in [330., 330., 349., 392., 392., 349., 330., 294., 262., 262., 294., 330., 330., 294., 294.] {
            let f = (hz * 16_777_216.0f64 / 985_248.0).round() as u16;
            sid.extend([(0, f as u8), (1, (f >> 8) as u8), (4, 0x10), (4, 0x11), (4, 0x10)]);
        }
        assert!(check_melody(&sid).is_ok());
        sid[1].1 ^= 1;
        assert!(check_melody(&sid).is_err());
    }
}
