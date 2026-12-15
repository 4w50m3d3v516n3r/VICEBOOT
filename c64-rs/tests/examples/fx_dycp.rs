//! fx::Dycp: a line of text in a band of 6 rows (rows 8 to 13), each character at its own height: column c
//! at (c * 7) % 41 lines below the band's top, from 0 to 40. The font is a copy of the C64's characters
//! with lower case (screen::codes gives capitals as 65 to 90).
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const TEXT: [u8; 40] = screen::codes("DIFFERENT Y CHARACTER POSITION, 01234567", 0);

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
    VideoLayout::text(0x8800, 0xA000).apply();
    let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
    // The rest of the screen: character 255, never drawn (6 rows use 0 to 239), so empty.
    // SAFETY: the screen at $8800, above the program (show checks it, too).
    unsafe { core::ptr::write_bytes(0x8800 as *mut u8, 255, 1000) };
    // SAFETY: character 255's 8 bytes in the band's set, never touched by it.
    unsafe { core::ptr::write_bytes((0xA000 + 8 * 255) as *mut u8, 0, 8) };
    dycp.show(0x8800, 8);
    for i in 0..1000u16 {
        // SAFETY: the colour RAM.
        unsafe { ((0xD800 + i) as *mut u8).write_volatile(if i % 40 < 20 { 1 } else { 7 }) };
    }
    let heights: [u8; 40] = core::array::from_fn(|c| (c * 7 % 41) as u8);
    dycp.draw(&TEXT, &heights);
    loop {}
}
