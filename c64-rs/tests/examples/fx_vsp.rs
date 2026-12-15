//! fx::vsp: the screen begins 13 characters further on in its memory. All 1024 bytes of the screen hold
//! characters @, A, B, ... (screen codes 0 to 39 again and again), so each row shows the same 40, from
//! the 14th on (M), and the colours (colour RAM, read at the same places) go with them.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static TABLE: [Raster; 1] = [fx::vsp(K)];
const K: u8 = 13;

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    // The VIC's bank 2: its last byte $BFFF is what it shows where it begins no row, far above the program.
    // SAFETY: $8400 to $87FF and $BFFF lie above the program and below its stack.
    unsafe { core::ptr::write_volatile(0xBFFF as *mut u8, 0) };
    let screen = 0x8400 as *mut u8;
    for j in 0..1024u16 {
        // SAFETY: the screen's 1024 bytes, and the colour RAM's 1024 (the VIC reads them all here).
        unsafe {
            screen.add(j as usize).write_volatile((j % 40) as u8);
            ((0xD800 + j) as *mut u8).write_volatile(if j % 40 < 20 { 1 } else { 7 });
        }
    }
    VideoLayout::text(0x8400, 0x9000).apply();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {}
}
