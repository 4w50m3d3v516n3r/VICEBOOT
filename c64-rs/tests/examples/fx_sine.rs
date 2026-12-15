//! fx::SineScroller: a line of text in a band of 6 rows (rows 8 to 13), each column of dots at its own
//! height: dot column x (0 to 319) at `fx::sine(20, 20)[3 * x % 256]`, 0 to 40 lines below the band's
//! top. Drawn into the second set and shown after `flip`. The font is a copy of the C64's characters
//! with lower case (screen::codes gives capitals as 65 to 90).
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const TEXT: [u8; 40] = screen::codes("A SINE SCROLLER, DOT BY DOT: 0123456789!", 0);

/// Three steps of the sine a dot: one wave over 85 dots.
static WAVE: [u8; 256] = {
    let sine = fx::sine(20, 20);
    let mut w = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        w[i] = sine[3 * i % 256];
        i += 1;
    }
    w
};

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
    // Tables and the code of each letter of the text: 6 KB from $B000, below the stack.
    let area = mem::Region { start: 0xB000, len: 0x1800 };
    let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &TEXT, area);
    // The rest of the screen: character 255, never drawn (6 rows use 0 to 239), so empty.
    // SAFETY: the screen at $8800, above the program (show checks it, too).
    unsafe { core::ptr::write_bytes(0x8800 as *mut u8, 255, 1000) };
    // SAFETY: character 255's 8 bytes in both sets, never touched by the scroller.
    unsafe {
        core::ptr::write_bytes((0xA000 + 8 * 255) as *mut u8, 0, 8);
        core::ptr::write_bytes((0xA800 + 8 * 255) as *mut u8, 0, 8);
    }
    scroller.show(0x8800, 8);
    for i in 0..1000u16 {
        // SAFETY: the colour RAM.
        unsafe { ((0xD800 + i) as *mut u8).write_volatile(if i % 40 < 20 { 1 } else { 7 }) };
    }
    scroller.draw(&TEXT, 0);
    VideoLayout::text(0x8800, scroller.flip()).apply();
    loop {}
}
