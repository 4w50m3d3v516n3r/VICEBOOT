//! The acceptance of c64-rs (SPEC §6, ADR 0075): the three projects in `acceptance/`, each built
//! with one `cargo c64 build` and started with `cargo c64 run --target`, as a user does:
//!
//! - `demo`: stable raster, sprites in the open borders, a FLI picture that the IRQ loader brings
//!   while the music plays, 32 sprites on 8. Its third part comes only when the music has played
//!   that long and the picture has come from the disk.
//! - `game`: the title, the computer playing by itself, then a game started with fire.
//! - `shop`: the database on two drives; its list of articles, compared with `articles.png`.
//!
//! `c64rs-acceptance-linux`: our x64sc on this PC. `c64rs-acceptance-viceboot-bios`: a whole
//! VICEBOOT machine in QEMU, over its network card.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::c64examples::cargo_c64;
use crate::util::{R, root};
use crate::vicemon::{self, Bank, Monitor};

pub const PROJECTS: [&str; 3] = ["demo", "game", "shop"];

/// Builds the three, one command each. Gives their folders.
pub fn build() -> R<Vec<PathBuf>> {
    PROJECTS
        .iter()
        .map(|p| {
            let dir = root().join("acceptance").join(p);
            cargo_c64(&dir, &["build"]).map_err(|e| format!("cargo c64 build in acceptance/{p}: {e}"))?;
            Ok(dir)
        })
        .collect()
}

/// Sends each to the VICE at `addr` and checks that it runs. `connect`: VICE may need a moment.
pub fn deploy(addr: &str, dirs: &[PathBuf], connect: impl Fn(&str) -> R<Monitor>) -> R<String> {
    let mut said = Vec::new();
    for (name, dir) in PROJECTS.iter().zip(dirs) {
        let t = Instant::now();
        let r = match *name {
            "demo" => demo(addr, dir, &connect),
            "game" => game(addr, dir, &connect),
            _ => shop(addr, dir, &connect),
        };
        said.push(format!("{name}: {} after {:.0} s", r.map_err(|e| format!("{name}: {e}"))?, t.elapsed().as_secs_f64()));
    }
    Ok(said.join("; "))
}

fn demo(addr: &str, dir: &Path, connect: &impl Fn(&str) -> R<Monitor>) -> R<String> {
    cargo_c64(dir, &["run", "--target", addr])?;
    let mut m = connect(addr)?;
    // 60 s: twice, under the quick suite's load, the first screen took longer than 30 s, and alone it came at once
    // (2026-12-21, on our x64sc and on VICEBOOT in QEMU).
    wait_for(&mut m, &mut vicemon::screen, "STABLE RASTER, OPEN BORDERS", Duration::from_secs(60))?;
    // 2,200 of the music's steps (44 s) and the picture from the disk.
    wait_for(&mut m, &mut vicemon::screen, "32 BALLS ON 8", Duration::from_secs(120))?;
    // The multiplexer: all eight sprites on, and they move. The text is at $0400 before the part starts (its
    // `prepare` writes it while the VIC still shows the picture), so first wait for the sprites: once, under load,
    // the test looked in between (2026-12-19).
    let until = Instant::now() + Duration::from_secs(20);
    let first = loop {
        let now = m.read(Bank::Cpu, 0xD000, 0xD015)?;
        m.resume()?;
        if now[0x15] == 0xFF || Instant::now() > until {
            break now;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    std::thread::sleep(Duration::from_millis(300));
    let then = m.read(Bank::Cpu, 0xD000, 0xD015)?;
    m.resume()?;
    if then[0x15] != 0xFF || first[..16] == then[..16] {
        return Err(format!("the sprites: on {:#04x}, places {:02x?} and then {:02x?}", then[0x15], &first[..16], &then[..16]));
    }
    Ok("its third part, the balls move".into())
}

fn game(addr: &str, dir: &Path, connect: &impl Fn(&str) -> R<Monitor>) -> R<String> {
    // A joystick that the monitor can move (37), with its switches open.
    let mut m = connect(addr)?;
    m.set_resource("JoyPort2Device", 37)?;
    m.joystick(2, 0)?;
    m.resume()?;
    drop(m);
    cargo_c64(dir, &["run", "--target", addr])?;
    let mut m = connect(addr)?;
    wait_for(&mut m, &mut shown_screen, "S K Y W A R D", Duration::from_secs(30))?;
    // After 8 seconds of the title the computer plays.
    wait_for(&mut m, &mut shown_screen, "DEMO: FIRE TO PLAY YOURSELF", Duration::from_secs(30))?;
    // It shoots saucers.
    wait_until(&mut m, &mut shown_screen, |r| r.contains("SCORE") && !r.contains("SCORE     0"), "a score", Duration::from_secs(40))?;
    m.joystick(2, 16)?;
    m.resume()?;
    std::thread::sleep(Duration::from_millis(500));
    m.joystick(2, 0)?;
    m.resume()?;
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let rows = shown_screen(&mut m)?;
        if rows.iter().any(|r| r.contains("LIVES 3")) && !rows.iter().any(|r| r.contains("DEMO")) {
            break;
        }
        if Instant::now() > until {
            return Err(format!("fire didn't start a game: {:?}", rows.iter().filter(|r| !r.is_empty()).collect::<Vec<_>>()));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok("title, the computer played and scored, fire started a game".into())
}

fn shop(addr: &str, dir: &Path, connect: &impl Fn(&str) -> R<Monitor>) -> R<String> {
    cargo_c64(dir, &["run", "--target", addr])?;
    let mut m = connect(addr)?;
    let reference = dir.join("articles.png");
    // The first time it puts its records into the database, on two drives.
    let until = Instant::now() + Duration::from_secs(300);
    let wanted = read_picture(&reference);
    loop {
        let d = m.display()?;
        m.resume()?;
        let inner = d.inner();
        match &wanted {
            Ok(w) if *w == inner => return Ok("its list of articles, as articles.png".into()),
            _ if Instant::now() > until => {
                let palette = m.palette()?;
                m.resume()?;
                let path = match wanted {
                    // The first time: here it is, to be looked at.
                    Err(_) => reference.clone(),
                    Ok(_) => crate::util::cache().join("c64rs-acceptance-shop.png"),
                };
                write_picture(&path, &inner, &palette)?;
                return Err(format!("the screen isn't as {} after 300 s; what it is: {}", reference.display(), path.display()));
            }
            _ => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

/// The screen the VIC shows (its bank in $DD00, its place in $D018), as `vicemon::screen`.
fn shown_screen(m: &mut Monitor) -> R<Vec<String>> {
    let cia = m.read(Bank::Cpu, 0xDD00, 0xDD00)?[0];
    let vic = m.read(Bank::Cpu, 0xD018, 0xD018)?[0];
    let at = (3 - (cia as u16 & 3)) * 0x4000 + (vic as u16 >> 4) * 0x400;
    let mem = m.read(Bank::Ram, at, at + 999)?;
    m.resume()?;
    Ok(vicemon::screen_text(&mem))
}

/// Waits until a row of `screen` contains `text`.
fn wait_for(m: &mut Monitor, screen: &mut impl FnMut(&mut Monitor) -> R<Vec<String>>, text: &str, time: Duration) -> R<()> {
    wait_until(m, screen, |r| r.contains(text), &format!("{text:?}"), time)
}

/// Waits until a row of `screen` is as `wanted` says.
fn wait_until(m: &mut Monitor, screen: &mut impl FnMut(&mut Monitor) -> R<Vec<String>>, wanted: impl Fn(&str) -> bool, what: &str, time: Duration) -> R<()> {
    let until = Instant::now() + time;
    loop {
        let rows = screen(m)?;
        if rows.iter().any(|r| wanted(r)) {
            return Ok(());
        }
        if Instant::now() > until {
            let rows: Vec<_> = rows.iter().filter(|r| !r.is_empty()).collect();
            return Err(format!("the screen doesn't show {what}: {rows:?}; {}", where_it_is(m)));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Where the C64's processor and drive 8's are, five times 100 ms apart: for a test that waited in vain (the demo's
/// first screen, three times under load, never alone, 2026-12-21).
fn where_it_is(m: &mut Monitor) -> String {
    let mut seen = Vec::new();
    for _ in 0..5 {
        let at = |r: R<u16>| r.map_or_else(|e| format!("? ({e})"), |a| format!("${a:04X}"));
        let (c64, drive) = (at(m.register("PC")), at(m.drive_register("PC")));
        let _ = m.resume();
        seen.push(format!("C64 {c64}, drive 8 {drive}"));
        std::thread::sleep(Duration::from_millis(100));
    }
    // Which call waits (the return addresses on the stack), the KERNAL's bus (status, file, channel, device) and the
    // drive's zero page (its jobs, whether it saw ATN).
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
    let more = (|| -> R<String> {
        let sp = m.register("SP")?;
        let stack = m.read(Bank::Ram, 0x0100 + (sp & 0xFF), 0x01FF)?;
        let kernal = [m.read(Bank::Ram, 0x90, 0x90)?, m.read(Bank::Ram, 0xB8, 0xBA)?].concat();
        let drive = m.drive_read(0x00, 0x7F)?;
        let _ = m.resume();
        Ok(format!("C64 SP ${sp:02X}, stack {}; $90 {}, $B8-$BA {}; drive $00-$7F {}", hex(&stack[1.min(stack.len())..]), hex(&kernal[..1]), hex(&kernal[1..]), hex(&drive)))
    })()
    .unwrap_or_else(|e| format!("? ({e})"));
    format!("processors: {}; {more}", seen.join("; "))
}

/// 320 x 200 dots, a colour's number each, with the palette in the file: the numbers are compared, not the colours,
/// which another VICE may show differently.
fn write_picture(path: &Path, dots: &[u8], palette: &[[u8; 3]]) -> R<()> {
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), 320, 200);
    e.set_color(png::ColorType::Indexed);
    e.set_depth(png::BitDepth::Eight);
    e.set_palette(palette.iter().take(256).flatten().copied().collect::<Vec<_>>());
    e.set_compression(png::Compression::High);
    e.write_header().and_then(|mut w| w.write_image_data(dots)).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_picture(path: &Path) -> R<Vec<u8>> {
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut d = png::Decoder::new(std::io::BufReader::new(f));
    d.set_transformations(png::Transformations::IDENTITY);
    let mut r = d.read_info().map_err(|e| format!("{}: {e}", path.display()))?;
    let mut dots = vec![0; r.output_buffer_size().ok_or("too big")?];
    let info = r.next_frame(&mut dots).map_err(|e| format!("{}: {e}", path.display()))?;
    if (info.width, info.height, info.color_type, info.bit_depth) != (320, 200, png::ColorType::Indexed, png::BitDepth::Eight) {
        return Err(format!("{} isn't 320 x 200 dots with 256 colours", path.display()));
    }
    dots.truncate(info.buffer_size());
    Ok(dots)
}
