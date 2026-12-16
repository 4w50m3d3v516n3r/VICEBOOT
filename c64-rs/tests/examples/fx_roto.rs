//! fx::Rotozoomer over the whole screen, 40 × 25 cells, in the C64's own characters (the set with lower
//! case, as the test starts): a tile of 16 × 16 texels, a chessboard of 4 × 4 squares, full blocks (160)
//! and checker characters (102), with a ring of code 81 (Q) and codes 1 to 16 (a to p) along its top row.
//! Turned by 20 of 256 (28 degrees) against the clock: the row of letters climbs to the right. 10
//! sixteenths of a texel a cell, the texture's middle (8, 8) in the middle cell (20, 12).
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);
mem::prepare!(mem::Config::Io);

static TILE: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let (u, v) = ((i % 16) as i32, (i / 16) as i32);
        let (du, dv) = (2 * u - 15, 2 * v - 15);
        let d = du * du + dv * dv;
        t[i] = if v == 0 {
            (u + 1) as u8
        } else if d >= 9 * 9 && d < 13 * 13 {
            81
        } else if ((u >> 2) ^ (v >> 2)) & 1 == 0 {
            160
        } else {
            102
        };
        i += 1;
    }
    t
};

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    color_ram::fill(Color::LightBlue);
    let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x8000, len: 0x1900 });
    roto.texture().copy_from_slice(&TILE);
    roto.draw(20, 10, 0x88, 0x88);
    loop {}
}
