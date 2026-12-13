// Characters of your own: '#' becomes a heart and '$' a little rocket.
#![no_std]
#![no_main]

use c64::mem::CharSet;
use c64::prelude::*;

// No KERNAL: the 8 KB at 0xE000 are free for the screen and the characters.
mem::prepare!(mem::Config::Io);
c64::main!(start);

// The compiler checks that the VIC can see these addresses.
const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);

// A character has 8 rows of 8 dots. The compiler makes 8 bytes of them.
static HEART: [u8; 8] = shape::character([
    ".##..##.",
    "########",
    "########",
    "########",
    ".######.",
    "..####..",
    "...##...",
    "........",
]);
static ROCKET: [u8; 8] = shape::character([
    "...##...",
    "..####..",
    "..#..#..",
    "..####..",
    "..####..",
    ".######.",
    "##.##.##",
    "..#..#..",
]);

fn start() {
    // Begin with the built-in characters, then replace two of them.
    mem::copy_char_rom(CharSet::LowerUpper, GAME.chars());
    mem::ram_copy_in(GAME.chars() + 8 * b'#' as u16, &HEART);
    mem::ram_copy_in(GAME.chars() + 8 * b'$' as u16, &ROCKET);
    GAME.apply();

    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightRed);
    screen::clear();
    print!("\n    I # my C64\n\n");

    screen::set_text_color(Color::Yellow);
    for row in 0..4 {
        screen::move_to(8 + row * 3, 6 + row * 2);
        print!("$    $    $");
    }

    // This program has no KERNAL and its own screen, so it doesn't end.
    loop {}
}
