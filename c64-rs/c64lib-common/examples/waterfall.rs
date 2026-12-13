// A waterfall under moving stars. Only 24 bytes change, but half of the screen moves.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// Screen and characters of our own, see the example own_characters.
const LAYOUT: VideoLayout = VideoLayout::text(0xC000, 0xE000);

// The characters we draw ourselves, and the codes they get.
const STAR: u8 = 128;
const WATER: u8 = 129;
const RIVER: u8 = 130;
const ROCK: u8 = 131;

static ROCKS: [u8; 8] = shape::character([
    "###.####",
    "########",
    "#####.##",
    ".#######",
    "########",
    "###.####",
    "######.#",
    "########",
]);

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);

    let mut star = shape::character([
        "........",
        "........",
        "...#....",
        "........",
        "........",
        "........",
        "........",
        "........",
    ]);
    let mut water = shape::character([
        ".##..#.#",
        ".##..#.#",
        ".#..##.#",
        "##..##..",
        "##.##..#",
        "#..##.##",
        "#.##..##",
        ".##..#.#",
    ]);
    let mut river = shape::character([
        "........",
        ".###....",
        "##.##..#",
        "....####",
        "........",
        "###...##",
        "..#####.",
        "########",
    ]);

    mem::copy_char_rom(mem::CharSet::LowerUpper, LAYOUT.chars());
    mem::ram_copy_in(LAYOUT.chars() + 8 * ROCK as u16, &ROCKS);
    LAYOUT.apply();
    screen::set_text_color(Color::White);
    screen::clear();

    // The sky: a star in every seventh place.
    for place in (3..screen::cell(0, 10)).step_by(7) {
        put(place, STAR, Color::LightGray);
    }
    // Rocks with a gap, the water in it, and the river below.
    for row in 10..25 {
        for column in 0..40 {
            let place = screen::cell(column, row);
            match (row, column) {
                (21.., _) => put(place, RIVER, Color::LightBlue),
                (_, 14..26) => put(place, WATER, Color::Cyan),
                _ => put(place, ROCK, Color::Brown),
            }
        }
    }
    screen::move_to(15, 4);
    print!("Waterfall");

    loop {
        vic::wait_frames(1);
        mem::ram_copy_in(LAYOUT.chars() + 8 * STAR as u16, &star);
        mem::ram_copy_in(LAYOUT.chars() + 8 * WATER as u16, &water);
        mem::ram_copy_in(LAYOUT.chars() + 8 * RIVER as u16, &river);
        vic::wait_frames(2);
        shape::rotate_left(&mut star);
        shape::rotate_down(&mut water);
        shape::rotate_right(&mut river);
    }
}

fn put(place: u16, character: u8, color: Color) {
    mem::ram_write(LAYOUT.screen() + place, character);
    color_ram::write(place, color);
}
