// Five rows of text wave like a flag, the rest of the screen stands still.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// How far each line of the picture moves to the right: waves of 32 lines. There are more than the
// 40 lines we need, so that each picture can begin at another place.
const ONE: [u8; 32] = [4, 4, 5, 6, 6, 7, 7, 7, 7, 7, 7, 7, 6, 6, 5, 4, 3, 3, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 3];
static WAVE: [u8; 72] = {
    let mut lines = [0; 72];
    let mut i = 0;
    while i < 72 {
        lines[i] = ONE[i % 32];
        i += 1;
    }
    lines
};

// The flag: rows 8 to 12.
const TOP: u16 = vic::FIRST_LINE + 8 * 8;
static LIST: Copper<3> = Copper::new([
    copper::background(TOP - 10, Color::Blue),
    copper::nothing(TOP), // here comes the wave
    copper::background(TOP + 50, Color::Black),
]);

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::Yellow);
    screen::clear();
    for row in 8..13 {
        screen::move_to(0, row);
        print!(" * * * * *   H E L L O   F L A G   * * *");
    }
    screen::set_text_color(Color::LightGray);
    screen::move_to(8, 20);
    print!("This line stands still.");
    LIST.start();

    let mut begin = 0;
    loop {
        // In every second picture the wave goes up by one line.
        vic::wait_line(251);
        LIST.set(1, copper::wave(TOP, &WAVE[begin..begin + 40]));
        vic::wait_frames(1);
        begin = (begin + 1) % 32;
    }
}
