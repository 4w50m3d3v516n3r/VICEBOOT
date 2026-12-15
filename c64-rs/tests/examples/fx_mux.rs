//! fx::Multiplexer with 32 sprites in 4 rows of 8, 42 lines apart: rows of 8 need 41 (asm/mux.s). Every
//! ball must be there, the rows in white, yellow, cyan and light green; a ball written too late is missing.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A ball of 16 dots, 21 lines high with its frame: where one row ends and the next begins shows.
static BALL: [[u8; 63]; 1] = [{
    let rows: [u16; 16] = [
        0x07E0, 0x1FF8, 0x3FFC, 0x7FFE, 0x7FFE, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0x7FFE, 0x7FFE, 0x3FFC, 0x1FF8, 0x07E0,
    ];
    let mut s = [0; 63];
    let mut i = 0;
    while i < 16 {
        s[3 * (i + 2)] = (rows[i] >> 12) as u8;
        s[3 * (i + 2) + 1] = (rows[i] >> 4) as u8;
        s[3 * (i + 2) + 2] = (rows[i] << 4) as u8;
        i += 1;
    }
    s[0] = 0xFF; // the first line and the last one: the sprite's frame
    s[1] = 0xFF;
    s[2] = 0xFF;
    s[60] = 0xFF;
    s[61] = 0xFF;
    s[62] = 0xFF;
    s
}];

static TABLE: [Raster; 1] = [fx::multiplexer(256)];

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightBlue);
    screen::clear();
    let ball = Shapes::load(&BALL);
    let mut sprites = fx::Multiplexer::new();
    let colors = [Color::White, Color::Yellow, Color::Cyan, Color::LightGreen];
    for n in 0..32u8 {
        sprites.set_shape(n, ball, 0);
        sprites.set_color(n, colors[n as usize / 8]);
        sprites.move_to(n, 8 + 40 * (n % 8) as i16, 4 + 42 * (n / 8) as i16);
    }
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    let shown = sprites.show();
    for _ in 0..22 {
        println!();
    }
    println!("32 sprites, 4 rows of 8, 42 lines apart");
    print!("shown: {shown}");
    loop {}
}
