//! c64::gfx::Canvas: its beginning, its colours, two pictures in turn, and drawing on a loaded one.
#![no_std]
#![no_main]

use c64::gfx::{PLACE, SECOND_PLACE};
use c64::prelude::*;

/// The canvas just made: its colours, its mode, and empty dots.
fn beginning() {
    vic::BORDER.write(Color::Red);
    // The first and the last byte of the dots, and the one behind them.
    let bytes = [0xE000, 0xFF00, 0xFF3F, 0xFF40];
    for at in bytes {
        mem::ram_write(at, 0x5A);
    }
    let canvas = Canvas::multicolor(Color::Blue, [Color::Red, Color::Green, Color::White]);
    assert!(bytes.map(mem::ram_read) == [0, 0, 0, 0x5A]);
    assert!(canvas.width() == 160 && canvas.height() == 200);
    assert!(VideoLayout::current() == PLACE && vic::BACKGROUND0.read() == Color::Blue && vic::BORDER.read() == Color::Red);
    assert!(mem::ram_read(0xC000) == 0x25 && mem::ram_read(0xC000 + 999) == 0x25 && color_ram::read(999) == Color::White);
    assert!(vic::CONTROL2.read().contains(vic::Control2::MULTICOLOR));
    let canvas = Canvas::hires(Color::White, Color::Black);
    assert!(canvas.width() == 320 && mem::ram_read(0xC000 + 999) == 0x10);
    assert!(!vic::CONTROL2.read().contains(vic::Control2::MULTICOLOR) && vic::CONTROL1.read().contains(vic::Control1::BITMAP | vic::Control1::DISPLAY_ON));
}

fn colors() {
    let mut canvas = Canvas::multicolor(Color::Blue, [Color::Red, Color::Green, Color::White]);
    canvas.set_colors(38, 23, 2, 2, Color::Yellow, Color::Black);
    canvas.set_third_color(0, 1, 40, 1, Color::Cyan);
    let screen = |at: u16| mem::ram_read(0xC000 + at);
    assert!(screen(957) == 0x25 && screen(958) == 0x70 && screen(959) == 0x70 && screen(960) == 0x25 && screen(998) == 0x70 && screen(999) == 0x70);
    assert!(color_ram::read(39) == Color::White && color_ram::read(40) == Color::Cyan && color_ram::read(79) == Color::Cyan && color_ram::read(80) == Color::White);
}

fn two_pictures() {
    let mut canvas = Canvas::hires(Color::White, Color::Black);
    canvas.set_colors(0, 0, 1, 1, Color::Red, Color::Blue);
    canvas.dot(0, 0);
    canvas.double(SECOND_PLACE);
    // Nothing to see yet, and the colours are the same.
    assert!(VideoLayout::current() == PLACE && canvas.dot_at(0, 0) == 0 && mem::ram_read(0x8C00) == 0x26 && mem::ram_read(0x8C01) == 0x10);
    canvas.line(0, 5, 319, 5);
    assert!(mem::ram_read(0xA005) == 0xFF && mem::ram_read(0xE005) == 0 && mem::ram_read(0xE000) == 0x80);
    canvas.flip();
    assert!(VideoLayout::current() == SECOND_PLACE && canvas.dot_at(0, 0) == 1 && canvas.dot_at(0, 5) == 0);
    canvas.set_colors(39, 24, 1, 1, Color::Green, Color::Blue);
    assert!(mem::ram_read(0x8C00 + 999) == 0x56 && mem::ram_read(0xC000 + 999) == 0x56);
    canvas.clear();
    canvas.flip();
    assert!(VideoLayout::current() == PLACE && canvas.dot_at(319, 5) == 1 && mem::ram_read(0xE000) == 0);
}

fn on_a_picture() {
    let canvas = Canvas::hires_at(SECOND_PLACE, Color::Yellow, Color::Black);
    assert!(canvas.width() == 320 && VideoLayout::current() == SECOND_PLACE && mem::ram_read(0x8C00) == 0x70);
    Canvas::multicolor_at(SECOND_PLACE, Color::Blue, [Color::Red, Color::Green, Color::White]).fill_rect(0, 0, 160, 200);
    let mut canvas = Canvas::on_screen();
    assert!(canvas.width() == 160 && canvas.dot_at(159, 199) == 1);
    canvas.set_pen(Pen::Erase);
    canvas.dot(159, 199);
    assert!(mem::ram_read(0xA000 + 7999) == 0x54 && mem::ram_read(0xC001) == 0x10);
}

c64_test::tests!(beginning, colors, two_pictures, on_a_picture);
