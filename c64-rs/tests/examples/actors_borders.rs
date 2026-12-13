//! Eight actors: cut off at each corner of the screen, on both sides of X 255, behind the text, and one in
//! multicolor; with characters of our own.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A frame with a dot in the middle: each missing line or column shows.
static FRAME: [[u8; 63]; 2] = [
    {
        let mut s = [0; 63];
        let mut i = 0;
        while i < 21 {
            (s[3 * i], s[3 * i + 2]) = (0x80, 0x01);
            i += 1;
        }
        (s[0], s[1], s[2], s[60], s[61], s[62]) = (0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF);
        s[31] = 0x18;
        s
    },
    [0x1B; 63],
];

fn start() {
    vic::BORDER.write(Color::DarkGray);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    for _ in 0..12 {
        println!("#a#b#c#d#e#f#g#h#i#j#k#l#m#n#o#p#q#r#s#");
    }
    let mut characters = Characters::start();
    characters.set('#', &[0xFF, 0x81, 0xBD, 0xA5, 0xA5, 0xBD, 0x81, 0xFF]);
    let shapes = Shapes::load(&FRAME);
    vic::SPRITE_MULTICOLOR0.write(Color::Red);
    vic::SPRITE_MULTICOLOR1.write(Color::Green);
    for (s, (x, y)) in Sprite::ALL.into_iter().zip([(-12, -10), (308, -10), (-12, 190), (308, 190), (231, 120), (232, 150), (100, 30), (100, 130)]) {
        let mut actor = Actor::new(s, shapes, Color::White);
        actor.set_behind(y == 30);
        actor.set_multicolor(y == 130);
        actor.set_frame((y == 130) as u8);
        actor.show_at(x, y);
    }
    loop {}
}
