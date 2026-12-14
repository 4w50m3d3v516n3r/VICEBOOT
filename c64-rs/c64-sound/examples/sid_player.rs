// A tune from a .sid file, as music programs write it. SPACE fires a laser, and the music goes on.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// The file lies beside this one. Its tune is made for $A000, where a program has nothing. (aurora.s shows how it works.)
static MUSIC: SidTune = SidTune::new(include_bytes!("aurora.sid")).with_effects();

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightGreen);
    screen::clear();
    println!("Title:    {}", MUSIC.title());
    println!("Author:   {}", MUSIC.author());
    println!("Released: {}", MUSIC.released());
    println!("Songs:    {}", MUSIC.songs());
    println!("Address:  ${:04X}", MUSIC.address());
    println!();
    println!("SPACE  a laser");
    println!("+ -    louder, quieter");
    println!("S      stop");
    println!("P      play");

    MUSIC.play();

    let mut volume = 15;
    loop {
        match keyboard::wait_key() {
            Key::Char(' ') => sound::play(Effect::LASER),
            Key::Char('+') if volume < 15 => volume += 1,
            Key::Char('-') if volume > 0 => volume -= 1,
            Key::Char('s') => sound::stop_tune(),
            Key::Char('p') => MUSIC.play(),
            _ => {}
        }
        sound::set_volume(volume);
    }
}
