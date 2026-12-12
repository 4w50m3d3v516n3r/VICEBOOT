// A small program to begin with. Change something and start it again: cargo c64 run
#![no_std]
#![no_main]

use c64::prelude::*;

// The C64 starts with this function.
c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);

    screen::set_text_color(Color::Yellow);
    screen::clear();
    println!("Hello! What is your name?");

    let mut buffer = [0; 20];
    let name = screen::read_line(&mut buffer);

    for n in 1..=5u8 {
        println!("{n}. Nice to meet you, {name}!");
        vic::wait_frames(10); // 50 frames are one second
    }

    println!();
    println!("Any key changes the border.");
    println!("RETURN ends the program.");
    while keyboard::wait_key() != Key::Return {
        // The 16 colours have the numbers 0 to 15.
        let next = vic::BORDER.read() as u8 + 1;
        vic::BORDER.write(Color::from_nibble(next)); // after 15 comes 0 again
    }
}
