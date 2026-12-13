// A boat on the sea. Hundreds of waves move, but only one character changes: 8 bytes.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static WAVE: [u8; 8] = shape::character([
    "........",
    "..##....",
    ".####...",
    "######.#",
    "########",
    "########",
    "########",
    "########",
]);
static WATER: [u8; 8] = [0xFF; 8];

static BOAT: [[u8; 63]; 1] = [shape::sprite([
    "...........#............",
    "...........##...........",
    "...........###..........",
    "...........####.........",
    ".........#.#####........",
    "........##.######.......",
    ".......###.#######......",
    "......####.########.....",
    ".....#####.#########....",
    "....######.##########...",
    "...#######.###########..",
    "...........#............",
    "...........#............",
    "########################",
    "########################",
    ".######################.",
    "..####################..",
    "...##################...",
    "....################....",
    "........................",
    "........................",
])];

fn start() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::LightBlue);
    screen::set_text_color(Color::Blue);
    screen::clear();

    // From now on `^` is a wave, and `=` is water.
    let mut characters = Characters::start();
    characters.set('^', &WAVE);
    characters.set('=', &WATER);
    screen::move_to(0, 14);
    for _ in 0..40 {
        print!("^");
    }
    for _ in 0..10 * 40 {
        print!("=");
    }

    let mut boat = Actor::new(Sprite::S0, Shapes::load(&BOAT), Color::White);
    boat.set_behind(true); // the waves are in front of it
    boat.show_at(-24, 97);

    let mut wave = WAVE;
    loop {
        // Up and down, and slowly to the right; then in from the left again.
        for height in [0, 1, 2, 2, 1, 0] {
            for _ in 0..8 {
                vic::wait_frames(2);
                shape::rotate_right(&mut wave);
                characters.set('^', &wave);
            }
            let x = if boat.x() < 320 { boat.x() + 4 } else { -24 };
            boat.move_to(x, 97 + height);
        }
    }
}
