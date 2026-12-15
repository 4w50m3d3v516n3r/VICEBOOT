//! fx::open_borders with side borders over the most lines: eight sprites in every part of the border. The one
//! at the right in the middle of the screen must stay hidden: there the side borders stay closed.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A frame with a dot in the middle: each missing line or column shows.
static FRAME: [[u8; 63]; 1] = [{
    let mut s = [0; 63];
    let mut i = 0;
    while i < 21 {
        (s[3 * i], s[3 * i + 2]) = (0x80, 0x01);
        i += 1;
    }
    (s[0], s[1], s[2], s[60], s[61], s[62]) = (0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF);
    s[31] = 0x18;
    s
}];

static TABLE: [Raster; 1] = [fx::open_borders(fx::MOST_SIDE_LINES)];

fn start() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    for _ in 0..24 {
        print!("########################################");
    }
    print!("border below, to the sides, above");
    let shapes = Shapes::load(&FRAME);
    // Sprite positions as the VIC counts them: the screen begins at X 24, Y 50.
    let places: [(u16, u8, Color); 8] = [
        (0, 255, Color::White),       // left, below
        (344, 255, Color::Yellow),    // right, below
        (160, 255, Color::Green),     // below
        (160, 12, Color::Cyan),       // above
        (0, 20, Color::Orange),       // left, above
        (344, 100, Color::Red),       // right of the text: stays hidden
        (100, 100, Color::LightGreen), // on the screen
        (300, 240, Color::Purple),    // from the screen into the border below
    ];
    for (s, (x, y, color)) in Sprite::ALL.into_iter().zip(places) {
        let _ = Actor::new(s, shapes, color);
        vic::set_sprite_pos(s, x, y);
        vic::show_sprite(s);
    }
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {}
}
