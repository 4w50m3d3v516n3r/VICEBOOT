// A title picture that takes no room from the program: it lies under the KERNAL.
#![no_std]
#![no_main]

use c64::prelude::*;

// No KERNAL: there are 8 KB of memory under it.
mem::prepare!(mem::Config::Io);
c64::main!(start);

mem::under_kernal! {
    // Seven rows with 40 characters each. The b makes bytes of the text.
    static TITLE: [[u8; 40]; 7] = [
        *b"####    ###    ####  #   #  #####  #####",
        *b"#   #  #   #  #      #  #   #        #  ",
        *b"#   #  #   #  #      # #    #        #  ",
        *b"####   #   #  #      ##     ####     #  ",
        *b"# #    #   #  #      # #    #        #  ",
        *b"#  #   #   #  #      #  #   #        #  ",
        *b"#   #   ###    ####  #   #  #####    #  ",
    ];
    static COLORS: [Color; 7] = [
        Color::Red, Color::Orange, Color::Yellow, Color::White,
        Color::Yellow, Color::Orange, Color::Red,
    ];

    // This function lies there, too.
    fn draw_title() {
        for (row, text) in TITLE.iter().enumerate() {
            screen::set_text_color(COLORS[row]);
            for (column, c) in text.iter().enumerate() {
                if *c == b'#' {
                    screen::move_to(column as u8, 3 + row as u8);
                    print!("*");
                }
            }
        }
    }
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    draw_title();

    screen::set_text_color(Color::LightBlue);
    screen::move_to(1, 13);
    println!("The title is at ${:04X}", &raw const TITLE as usize);
    println!(" and the program ends at ${:04X}.", mem::program_end());
    println!("\n {} bytes are free, and", mem::free_low());
    println!(" {} more under the KERNAL.", mem::claim_under_kernal().region().len);

    // The title should stay on the screen.
    loop {}
}
