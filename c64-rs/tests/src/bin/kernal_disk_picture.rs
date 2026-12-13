//! c64::gfx: pictures from a disk. The program writes the files first.
#![no_std]
#![no_main]

use c64::gfx::{self, LoadError, PLACE};
use c64::prelude::*;
use c64_test::log;

#[path = "../gfx_files.rs"]
mod gfx_files;
use gfx_files::{KINDS, Kind};

fn write(f: &mut File, kind: &Kind, from: u16, to: u16) {
    let mut at = from;
    while at < to {
        let mut part = [0; 100];
        let n = (to - at).min(100);
        for (i, b) in part.iter_mut().enumerate() {
            *b = kind.byte(at + i as u16);
        }
        f.write(&part[..n as usize]).unwrap();
        at += n;
    }
}

// The KERNAL's clock stands still while the drive works; a CIA timer doesn't.
fn start_ms() {
    use c64::cia::{CIA2, ControlA, ControlB};
    CIA2.set_timer_a(984);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
}

fn ms() -> u16 {
    0xFFFF - cia::CIA2.timer_b()
}

fn errors() {
    // Nothing changes on the screen.
    assert!(gfx::load("town") == Err(LoadError::Disk(file::Error::NotFound)));
    assert!(gfx::load("test") == Err(LoadError::NotAPicture));
    assert!(gfx::load("") == Err(LoadError::Disk(file::Error::BadName)));
    assert!(VideoLayout::current() == VideoLayout::START && !vic::CONTROL1.read().contains(vic::Control1::BITMAP));
}

fn all_formats() {
    const OTHER: VideoLayout = VideoLayout::bitmap(0xC800, 0xE000);
    for (i, (kind, name)) in KINDS.iter().zip(["koala", "advanced", "art studio", "doodle"]).enumerate() {
        let mut f = File::create(name).unwrap();
        write(&mut f, kind, 0, kind.len);
        f.close().unwrap();
        let place = if i % 2 == 0 { PLACE } else { OTHER };
        start_ms();
        let r = if i % 2 == 0 { gfx::load(name) } else { gfx::load_at(name, OTHER) };
        log!("{} bytes in {} ms ... ", kind.len, ms());
        assert!(r == Ok(kind.format));
        kind.check(place);
    }
}

fn wrong_contents() {
    gfx::show_text();
    // As long as a Koala, but with the address of a Doodle.
    let mut f = File::append("doodle").unwrap();
    write(&mut f, &KINDS[3], KINDS[3].len, 10003);
    f.close().unwrap();
    assert!(gfx::load("doodle") == Err(LoadError::NotAPicture));
    assert!(!vic::CONTROL1.read().contains(vic::Control1::BITMAP));
}

c64_test::tests!(errors, all_formats, wrong_contents);
