// An address book on disk. Each friend has a card with a number; the drive finds card 60 as fast as card 1.
#![no_std]
#![no_main]

use c64::drive::Records;
use c64::prelude::*;

c64::main!(start);

/// A card: 20 characters for the name, 16 for the town.
const NAME: usize = 20;
const TOWN: usize = 16;
const CARDS: u16 = 60;

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    match work() {
        Ok(()) => println!("Everything is on the disk. Bye!"),
        Err(e) => println!("The disk: {e}."),
    }
}

fn work() -> Result<(), disk::Error> {
    // Makes the file if there is none.
    let mut book = Records::open("friends", (NAME + TOWN) as u8)?;
    let mut card = [0; NAME + TOWN];
    let mut line = [0; NAME + 1];
    loop {
        print!("Card 1-{CARDS}, or RETURN to end: ");
        let number = match screen::read_line(&mut line) {
            "" => return book.close(),
            text => text.parse().unwrap_or(0),
        };
        if !(1..=CARDS).contains(&number) {
            println!("There is no such card.");
            continue;
        }

        if book.read(number, &mut card)? {
            println!("  {} in {}\n", text(&card[..NAME]), text(&card[NAME..]));
            continue;
        }

        print!("  It's empty. Name: ");
        let name = screen::read_line(&mut line);
        if name.is_empty() {
            continue;
        }
        // The card has only zeros now, so behind the name they are already right.
        let n = name.len().min(NAME);
        card[..n].copy_from_slice(&name.as_bytes()[..n]);

        print!("  Town: ");
        let town = screen::read_line(&mut line);
        let n = town.len().min(TOWN);
        card[NAME..NAME + n].copy_from_slice(&town.as_bytes()[..n]);

        book.write(number, &card)?;
        println!("  Written.\n");
    }
}

/// The text up to the first zero.
fn text(field: &[u8]) -> &str {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    core::str::from_utf8(&field[..end]).unwrap_or("?")
}
