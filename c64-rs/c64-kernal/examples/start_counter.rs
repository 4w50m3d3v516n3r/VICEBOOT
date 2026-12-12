// A file on disk: how often was this program started?
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    println!("Looking at drive {} ...", disk::selected());

    let mut count = [0];
    match file::load("counter", &mut count) {
        Ok(_) => {}
        Err(file::Error::NotFound) => println!("No file yet: this is the first time."),
        Err(e) => {
            println!("This didn't work: {e}.");
            return;
        }
    }

    count[0] += 1;
    match file::replace("counter", &count) {
        Ok(()) => println!("Start number {}. Saved.", count[0]),
        Err(e) => println!("Not saved: {e}."),
    }
}
