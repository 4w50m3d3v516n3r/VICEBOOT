// The keyboard: ask for a name, then for a key.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightGreen);
    screen::clear();

    print!("What is your name? ");
    let mut buffer = [0; 15];
    let name = screen::read_line(&mut buffer);
    println!("Hello, {name}! That's {} letters.", name.len());

    println!();
    println!("Steer the star with the cursor keys.");
    println!("RETURN ends the program.");

    let (mut x, mut y) = (20, 12);
    loop {
        screen::move_to(x, y);
        print!("*");
        match keyboard::wait_key() {
            Key::Left if x > 0 => x -= 1,
            Key::Right if x < 39 => x += 1,
            Key::Up if y > 5 => y -= 1,
            Key::Down if y < 23 => y += 1,
            Key::Return => break,
            Key::Char(c) => {
                screen::move_to(0, 23);
                print!("You pressed {c}");
            }
            _ => {}
        }
    }
}
