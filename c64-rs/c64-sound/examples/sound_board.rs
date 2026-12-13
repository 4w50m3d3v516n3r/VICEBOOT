// Press a key, and hear a sound: the ready-made effects, and three of our own. The drums play on all the time.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A ball: two wooden tones.
const BALL: Effect = Effect::new(Instrument::new(Wave::Triangle).envelope(0, 6, 0, 6), Note::new("C4"), 6).then(Note::new("G4"), 8);
// Somebody whistles.
const WHISTLE: Effect = Effect::new(Instrument::FLUTE, Note::new("E6"), 25).slide(250);
// An engine that starts.
const ENGINE: Effect = Effect::new(Instrument::new(Wave::Sawtooth).envelope(3, 0, 15, 8), Note::new("C1"), 120).slide(12);

static SOUNDS: [(&str, Effect); 10] = [
    ("a ball", BALL),
    ("a coin", Effect::COIN),
    ("a jump", Effect::JUMP),
    ("a laser", Effect::LASER),
    ("an explosion", Effect::EXPLOSION),
    ("a hit", Effect::HIT),
    ("a beep", Effect::BEEP),
    ("wrong!", Effect::WRONG),
    ("a whistle", WHISTLE),
    ("an engine", ENGINE),
];

static DRUMS: Tune = Tune::new(110, &[Part::new(Instrument::DRUM, notes!("C4 A6:1/2 A6:1/2 | E5 A6:1/2 C4:1/2"))]);

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Blue);
    screen::set_text_color(Color::White);
    screen::clear();
    println!("Press a key from 0 to 9!");
    println!();
    for (key, (name, _)) in SOUNDS.iter().enumerate() {
        println!("  {key}  {name}");
    }

    sound::play_tune(&DRUMS);
    loop {
        if let Key::Char(c) = keyboard::wait_key() {
            if let Some(number) = c.to_digit(10) {
                let (name, effect) = SOUNDS[number as usize];
                sound::play(effect);
                screen::move_to(0, 14);
                print!("You hear {name}.        ");
            }
        }
    }
}
