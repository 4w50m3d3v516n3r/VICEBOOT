//! fx::agsp: the screen begins at character 517 of its 1024, the rows one line lower than with fine 0.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static TABLE: [Raster; 1] = [fx::agsp(START, FINE)];
const START: u16 = 40;
const FINE: u8 = 0;

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    // SAFETY: $8400 to $87FF and $BFFF lie above the program and below its stack.
    unsafe { core::ptr::write_volatile(0xBFFF as *mut u8, 0) };
    let screen = 0x8400 as *mut u8;
    for j in 0..1024u16 {
        // SAFETY: the screen's 1024 bytes, and the colour RAM's 1024.
        unsafe {
            screen.add(j as usize).write_volatile(if j % 40 == 0 { (j / 40 + 1) as u8 } else { (j % 61) as u8 });
            ((0xD800 + j) as *mut u8).write_volatile(if j % 40 < 20 { 1 } else { 7 });
        }
    }
    VideoLayout::text(0x8400, 0x9000).apply();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {}
}
