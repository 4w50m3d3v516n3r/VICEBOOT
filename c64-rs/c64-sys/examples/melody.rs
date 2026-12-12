// Sound: the beginning of Beethoven's "Ode to Joy".
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sid::VoiceControl;

c64::main!(start);

// The tones: the compiler works out the numbers for the SID.
const C: u16 = sid::frequency(262, PAL_HZ);
const D: u16 = sid::frequency(294, PAL_HZ);
const E: u16 = sid::frequency(330, PAL_HZ);
const F: u16 = sid::frequency(349, PAL_HZ);
const G: u16 = sid::frequency(392, PAL_HZ);

// Each note: its name, its tone and how long it lasts (in frames, 1/50 second).
static MELODY: [(&str, u16, u16); 15] = [
    ("E", E, 20), ("E", E, 20), ("F", F, 20), ("G", G, 20),
    ("G", G, 20), ("F", F, 20), ("E", E, 20), ("D", D, 20),
    ("C", C, 20), ("C", C, 20), ("D", D, 20), ("E", E, 20),
    ("E", E, 30), ("D", D, 10), ("D", D, 40),
];

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    println!("Ode to Joy");
    println!();

    sid::set_volume(15);
    sid::set_envelope(Voice::V1, 1, 8, 6, 8); // quick start, then it fades a little

    for (name, tone, length) in MELODY {
        print!("{name} ");
        sid::start_note(Voice::V1, tone, VoiceControl::TRIANGLE);
        vic::wait_frames(length - 2);
        sid::end_note(Voice::V1, VoiceControl::TRIANGLE);
        vic::wait_frames(2);
    }
    println!();
}
