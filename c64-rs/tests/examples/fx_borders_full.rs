//! fx::open_borders with all eight sprites in the same lines, from line 251 on: the most cycles the VIC
//! takes (19 of a line). Each row of the sprites must reach from the left edge of the picture to the
//! right one; a line that misses its cycle shows the border.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// Full rows with a gap in the middle: each line shows on its own.
static BAR: [[u8; 63]; 1] = [{
    let mut s = [0; 63];
    let mut i = 0;
    while i < 21 {
        (s[3 * i], s[3 * i + 1], s[3 * i + 2]) = (0xFF, if i % 2 == 0 { 0xE7 } else { 0xFF }, 0xFF);
        i += 1;
    }
    s
}];

static TABLE: [Raster; 1] = [fx::open_borders(40)];

fn start() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    println!("eight sprites side by side, line 251");
    let shapes = Shapes::load(&BAR);
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        let _ = Actor::new(s, shapes, Color::ALL[i + 1]);
        vic::set_sprite_pos(s, i as u16 * 48, 250);
        vic::show_sprite(s);
    }
    // Twice as wide: 48 dots each, X 0 to 383, from the left border to the right one.
    vic::SPRITE_EXPAND_X.write(vic::Sprites::all());
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {}
}
