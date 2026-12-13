// A picture that the compiler packs: 720 bytes become 125.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const WIDTH: usize = 40;
const ROWS: usize = 18;

// Every character is one place on the screen.
#[rustfmt::skip]
const PICTURE: [[u8; WIDTH]; ROWS] = [
    *b"                   ########             ",
    *b"                 ####....####           ",
    *b"                ###........###          ",
    *b"                ##..........##          ",
    *b"                ###........###          ",
    *b"                 ####....####           ",
    *b"                   ########             ",
    *b"                                        ",
    *b"        ##                          ##  ",
    *b"       ####                        #### ",
    *b"      ######         ##           ######",
    *b"     ########       ####         #######",
    *b"    ##########     ######       ########",
    *b"   ############   ########     #########",
    *b"  ############## ##########   ##########",
    *b"########################################",
    *b"########################################",
    *b"########################################",
];

// This is all that gets into the program.
static PACKED: &[u8] = rle::pack!(PICTURE.as_flattened());

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::Yellow);
    screen::clear();

    // Straight to the screen, which begins at $0400.
    let bytes = rle::unpack_to(PACKED, 0x0400);

    // The mountains are green: their part of the colours, from row 8 on.
    mem::fill(0xD800 + 8 * 40, 10 * 40, Color::Green as u8);

    screen::set_text_color(Color::LightBlue);
    screen::move_to(0, 20);
    println!("{} bytes are on the screen,", bytes);
    println!("{} in the program.", PACKED.len());
    loop {}
}
