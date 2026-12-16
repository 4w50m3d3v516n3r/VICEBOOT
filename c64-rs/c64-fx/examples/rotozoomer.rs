// A rotozoomer: a floor of tiles that turns and swoops towards you and away again, 25 pictures a second.
//
// The tile is 16 × 16 texels: a chessboard of blue and light blue with a white ring. fx::Rotozoomer
// writes a routine for 40 × 18 cells that reads, for each cell, the texel under it, turned and scaled:
// 33 cycles a cell. That is more than a picture, so it draws into one of two screens while the VIC shows
// the other, and the main program shows the new one below the screen. Each cell is one character of a
// tiny character set: four solid blocks in the four colours of multicolour mode.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::{Control2, MemoryPointers};

c64::main!(start);
// The BASIC ROM off: the two routines at $A000 and $B000.
mem::prepare!(mem::Config::Io);

/// Two screens and the characters, in the VIC's bank 2 ($8000-$BFFF).
const SCREENS: [u16; 2] = [0x8000, 0x8400];
const CHARSET: u16 = 0x8800;
const AREAS: [u16; 2] = [0xA000, 0xB000];
/// Rows 3 to 20.
const ROW: u16 = 3;
const ROWS: u8 = 18;

static SINE: [u8; 256] = fx::sine(128, 127);

/// The tile: 1 and 2 (blue, light blue) in squares of 4 × 4 texels, 3 (white) where the ring is.
static TILE: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let (u, v) = ((i % 16) as i32, (i / 16) as i32);
        // Twice the distance from the tile's middle (7.5, 7.5), squared.
        let (du, dv) = (2 * u - 15, 2 * v - 15);
        let d = du * du + dv * dv;
        t[i] = if d >= 14 * 14 && d < 19 * 19 { 3 } else if ((u >> 2) ^ (v >> 2)) & 1 == 0 { 1 } else { 2 };
        i += 1;
    }
    t
};

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    vic::BACKGROUND1.write(Color::Blue);
    vic::BACKGROUND2.write(Color::LightBlue);
    // The characters: 0 the background, 1 and 2 the two shared colours, 3 the colour RAM's.
    for (code, byte) in [0x00u8, 0x55, 0xAA, 0xFF].into_iter().enumerate() {
        mem::fill(CHARSET + 8 * code as u16, 8, byte);
    }
    for s in SCREENS {
        mem::fill(s, 1000, 0);
    }
    // White, and bit 3 for multicolour.
    mem::fill(0xD800 + 40 * ROW, 40 * ROWS as u16, 8 | Color::White as u8);
    let mut rotos = [0, 1].map(|k| {
        let mut r = fx::Rotozoomer::new(SCREENS[k] + 40 * ROW, 40, ROWS, mem::Region { start: AREAS[k], len: 0x1000 });
        r.texture().copy_from_slice(&TILE);
        r
    });
    const LAYOUT: VideoLayout = VideoLayout::text(SCREENS[0], CHARSET);
    LAYOUT.apply();
    vic::CONTROL2.modify(|c| c | Control2::MULTICOLOR);
    let mut angle = 0u8;
    let mut hidden = 1;
    loop {
        // Scale: 3 to 18 sixteenths of a texel a cell (a tile 85 to 14 cells wide), twice a turn.
        let step = SINE[angle.wrapping_mul(2) as usize] / 16 + 3;
        rotos[hidden].draw(angle, step, angle, 0x80);
        // Below the screen: show the new picture (the VIC's addresses count from its bank, $8000).
        vic::wait_line(251);
        vic::MEMORY.write(MemoryPointers::new(SCREENS[hidden] - 0x8000, CHARSET - 0x8000));
        hidden ^= 1;
        angle = angle.wrapping_add(3);
    }
}
