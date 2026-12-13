//! c64::gfx: pictures in the program, in all four formats, byte by byte.
#![no_std]
#![no_main]

use c64::gfx::{self, Format, PLACE};
use c64::prelude::*;

#[path = "../gfx_files.rs"]
mod gfx_files;
use gfx_files::KINDS;

fn buffer() -> &'static mut [u8] {
    // One for all tests: 10 KB are there only once.
    static mut START: u16 = 0;
    // SAFETY: single-threaded, and only one test at a time uses it.
    unsafe {
        if START == 0 {
            START = mem::claim(10018).into_slice(0).as_ptr() as u16;
        }
        core::slice::from_raw_parts_mut(START as *mut u8, 10018)
    }
}

fn all_formats() {
    vic::BORDER.write(Color::Green);
    for kind in &KINDS {
        let file = &mut buffer()[..kind.len as usize];
        for (i, b) in file.iter_mut().enumerate() {
            *b = kind.byte(i as u16);
        }
        let picture = Picture::new(file);
        assert_eq!(picture.format(), kind.format);
        // The bytes around the two areas must stay as they are.
        mem::ram_write(0xC3E8, 0x5A);
        mem::ram_write(0xFF40, 0xA5);
        picture.show();
        kind.check(PLACE);
        assert!(mem::ram_read(0xC3E8) == 0x5A && mem::ram_read(0xFF40) == 0xA5);
        assert_eq!(vic::BORDER.read(), Color::Green);
    }
}

fn another_place() {
    let kind = &KINDS[0];
    let file = &mut buffer()[..kind.len as usize];
    for (i, b) in file.iter_mut().enumerate() {
        *b = kind.byte(i as u16);
    }
    // Screen and dots in another order, and not at the beginning of the bank.
    const OTHER: VideoLayout = VideoLayout::bitmap(0xC800, 0xE000);
    Picture::new(file).show_at(OTHER);
    kind.check(OTHER);
}

fn back_to_text() {
    gfx::show_text();
    let (c1, c2) = (vic::CONTROL1.read(), vic::CONTROL2.read());
    assert!(!c1.contains(vic::Control1::BITMAP) && c1.contains(vic::Control1::DISPLAY_ON) && !c2.contains(vic::Control2::MULTICOLOR));
    assert_eq!(VideoLayout::current(), VideoLayout::START);
}

fn other_lengths() {
    // Files of programs that write a few bytes more or less.
    for (len, format) in [(10006, Format::Koala), (9002, Format::ArtStudio), (9217, Format::Doodle), (9026, Format::Doodle)] {
        assert_eq!(Picture::new(&buffer()[..len]).format(), format);
    }
}

c64_test::tests!(all_formats, another_place, back_to_text, other_lengths);
