//! fx::open_sides, its end: a band from line 75 (row 3) to line 234, with all eight sprites in its last 21 lines, the most
//! cycles the VIC takes (19 of a line), to its last line. Each row of the sprites must reach from the left
//! edge of the picture to the right one; a line that misses its cycle shows the border. Above the band rows 0 to
//! 2, below it rows 3 and 4 of the screen, from line 236 on.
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

static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);

fn start() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    for row in 0..24u8 {
        print!("Row {row:2} #################################");
    }
    print!("Row 24 ################################"); // 39: no scrolling
    // The last byte of the VIC's memory, shown in the band: a 0 if it is free. Otherwise its dots are black on black.
    fx::clean_gaps();
    let shapes = Shapes::load(&BAR);
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        let _ = Actor::new(s, shapes, Color::ALL[i + 1]);
        vic::set_sprite_pos(s, i as u16 * 48, 213);
        vic::show_sprite(s);
    }
    // Twice as wide: 48 dots each, X 0 to 383, from the left border to the right one.
    vic::SPRITE_EXPAND_X.write(vic::Sprites::all());
    LIST.start();
    loop {}
}
