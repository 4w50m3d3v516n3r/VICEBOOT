// The first program: colours and text.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);

    screen::set_text_color(Color::Yellow);
    screen::clear();
    println!("Hello, C64!");

    screen::set_text_color(Color::White);
    println!();
    for n in 1..=5u8 {
        println!("{} times {} is {}", n, n, n * n);
    }
}
