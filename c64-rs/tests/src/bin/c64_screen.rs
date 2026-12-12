//! c64: text on the screen (screen.rs). What arrives in screen and colour RAM,
//! the end of a row, scrolling, both character sets.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sys::cia::{CIA2, ControlA, ControlB};
use c64::color_ram;
use c64_test::log;

const W: u16 = 40;

/// Like assert_eq!, without its formatting code: this program prints and checks so much
/// that it wouldn't fit into memory otherwise.
#[track_caller]
#[inline(never)]
fn same(got: u16, want: u16) {
    if got != want {
        panic!("{got} instead of {want}");
    }
}

#[inline(never)]
fn code(column: u16, row: u16) -> u8 {
    // SAFETY: reads the screen.
    unsafe { core::ptr::read_volatile((0x0400 + row * W + column) as *const u8) }
}

fn color(column: u16, row: u16) -> Color {
    color_ram::read(row * W + column)
}

#[track_caller]
#[inline(never)]
fn cursor_is(column: u8, row: u8) {
    let (c, r) = screen::cursor();
    same(c as u16, column as u16);
    same(r as u16, row as u16);
}

/// The row has this text (letters, digits and what else has the same code) and
/// nothing else.
#[track_caller]
#[inline(never)]
fn row_is(n: u16, text: &str) {
    for c in 0..W {
        let want = text.as_bytes().get(c as usize).copied().unwrap_or(b' ');
        let got = match code(c, n) {
            c @ 1..=26 => c + 0x60,
            c => c,
        };
        if got != want {
            panic!("row {n}, column {c}: {got}, not {want}");
        }
    }
}

fn clear_and_colors() {
    same(screen::COLUMNS as u16 * screen::ROWS as u16, 1000);
    screen::set_text_color(Color::Cyan);
    // Behind the screen's 1000 characters: the sprite pointers.
    let behind = 0x07E8 as *mut u8;
    // SAFETY: not used here.
    unsafe { behind.write_volatile(0x77) };
    screen::clear();
    // SAFETY: as above.
    same(unsafe { behind.read_volatile() } as u16, 0x77);
    for r in 0..25 {
        row_is(r, "");
    }
    assert!(color(0, 0) == Color::Cyan && color(39, 24) == Color::Cyan && color(17, 12) == Color::Cyan);
    cursor_is(0, 0);
    screen::set_text_color(Color::Red);
    screen::print("ab");
    row_is(0, "ab");
    assert!(color(0, 0) == Color::Red && color(1, 0) == Color::Red && color(2, 0) == Color::Cyan);
}

fn every_character() {
    screen::clear();
    // Lower and upper case set, and what the C64 doesn't have: ?
    screen::print("aZ09 !?@[\\]^_|~`{}£↑←ä€");
    let want = [1, 0x5A, 0x30, 0x39, 0x20, 0x21, 0x3F, 0, 0x1B, 0x1C, 0x1D, 0x1E, 0x64, 0x5D, 0x3F, 0x3F, 0x3F, 0x3F, 0x1C, 0x1E, 0x1F, 0x3F, 0x3F];
    for (i, w) in want.into_iter().enumerate() {
        same(code(i as u16, 0) as u16, w);
    }
    cursor_is(23, 0);
    // The set with capitals only: small and big letters look the same.
    let old = VideoLayout::current();
    VideoLayout::text(0x0400, 0x1000).apply();
    screen::move_to(0, 1);
    screen::print("aZ");
    old.apply();
    same(code(0, 1) as u16, 1);
    same(code(1, 1) as u16, 26);
}

fn rows_and_cursor() {
    screen::clear();
    println!("one");
    println!();
    print!("two\nthree");
    row_is(0, "one");
    row_is(1, "");
    row_is(2, "two");
    row_is(3, "three");
    cursor_is(5, 3);
    screen::move_to(38, 10);
    print!("abc");
    row_is(11, "c");
    cursor_is(1, 11);
    // A character in the last column ends the row; the new line after it makes
    // an empty one.
    screen::move_to(39, 15);
    print!("x");
    cursor_is(0, 16);
    print!("\ny");
    row_is(16, "");
    row_is(17, "y");
}

fn numbers() {
    screen::clear();
    println!("{} {} {:04x} {:5}!", 65535u16, -12, 0xAB, 7);
    row_is(0, "65535 -12 00ab     7!");
    use core::fmt::Write;
    let _ = write!(screen::Screen, "{}", 4_000_000_000u32);
    row_is(1, "4000000000");
}

fn scrolls() {
    screen::set_text_color(Color::White);
    screen::clear();
    for i in 0..24 {
        println!("row {i}");
    }
    screen::set_text_color(Color::Green);
    screen::print("0123456789012345678901234567890123456789");
    // The bottom right corner is written, nothing has moved.
    row_is(0, "row 0");
    row_is(24, "0123456789012345678901234567890123456789");
    cursor_is(0, 25);
    CIA2.set_timer_a(0xFFFF);
    CIA2.control_b().write(ControlB::empty());
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
    screen::print("end");
    CIA2.control_a().write(ControlA::empty());
    let cycles = 0xFFFF - CIA2.timer_a();
    for i in 0..23 {
        same(code(4, i) as u16, if i < 9 { 0x31 + i } else { 0x30 + (i + 1) / 10 });
    }
    row_is(0, "row 1");
    row_is(22, "row 23");
    row_is(23, "0123456789012345678901234567890123456789");
    row_is(24, "end");
    assert!(color(39, 23) == Color::Green && color(39, 22) == Color::White && color(39, 24) == Color::Green);
    cursor_is(3, 24);
    log!("scrolling: {} cycles\n", cycles);
    assert!(cycles < 45000);
}

c64_test::tests!(clear_and_colors, every_character, rows_and_cursor, numbers, scrolls);
