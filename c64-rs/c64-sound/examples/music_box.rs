// A tune with two voices plays while the program counts: the Minuet in G by Christian Petzold (1725).
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static MINUET: Tune = Tune::new(132, &[
    Part::new(Instrument::PIANO, notes!("
        D5 G4:1/2 A4:1/2 B4:1/2 C5:1/2 | D5 G4 G4 | E5 C5:1/2 D5:1/2 E5:1/2 F#5:1/2 | G5 G4 G4 |
        C5 D5:1/2 C5:1/2 B4:1/2 A4:1/2 | B4 C5:1/2 B4:1/2 A4:1/2 G4:1/2 | F#4 G4:1/2 A4:1/2 B4:1/2 G4:1/2 | A4:3 |
        D5 G4:1/2 A4:1/2 B4:1/2 C5:1/2 | D5 G4 G4 | E5 C5:1/2 D5:1/2 E5:1/2 F#5:1/2 | G5 G4 G4 |
        C5 D5:1/2 C5:1/2 B4:1/2 A4:1/2 | B4 C5:1/2 B4:1/2 A4:1/2 G4:1/2 | A4 B4:1/2 A4:1/2 G4:1/2 F#4:1/2 | G4:3
    ")),
    Part::new(Instrument::FLUTE, notes!("
        G3:2 A3 | B3:3 | C4:3 | B3:3 |
        A3:3 | G3:3 | D4 B3 G3 | D4 D3:1/2 C4:1/2 B3:1/2 A3:1/2 |
        B3:2 A3 | G3 B3 G3 | C4:3 | B3 C4:1/2 B3:1/2 A3:1/2 G3:1/2 |
        A3:2 F#3 | G3:2 B3 | C4 D4 D3 | G3:2 G2
    ")),
]);

fn start() {
    vic::BORDER.write(Color::Brown);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::Yellow);
    screen::clear();
    println!("Minuet in G");
    println!("Christian Petzold, 1725");

    sound::play_tune(&MINUET);

    // The music goes on by itself. Here we could have a whole game.
    let mut number = 0u16;
    loop {
        screen::move_to(0, 12);
        print!("I can count meanwhile: {number}");
        number = number.wrapping_add(1);
    }
}
