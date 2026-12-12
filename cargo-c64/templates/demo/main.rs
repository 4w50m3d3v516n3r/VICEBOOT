// A demo: colour bars, a wave of sprites, a running text and a tune, all at once.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sid::VoiceControl;

c64::main!(start);

// ---- Change these first ----------------------------------------------------------------

// It begins and ends with 40 spaces, one row of the screen.
static TEXT: &[u8] = b"                                        \
    welcome to my first demo on the commodore 64 ... \
    eight sprites, eight colour bars, one tune and this text, all made in rust ... \
    now change the text, the colours and the tune, and show it to somebody!\
    \x20                                       ";

// The colours run through the bars from dark to bright and back.
static COLORS: [Color; 16] = [
    Color::Black, Color::Blue, Color::Blue, Color::Purple, Color::LightBlue, Color::Cyan, Color::LightGreen, Color::White,
    Color::White, Color::LightGreen, Color::Cyan, Color::LightBlue, Color::Purple, Color::Blue, Color::Blue, Color::Black,
];

const A: u16 = sid::frequency(110, PAL_HZ);
const C: u16 = sid::frequency(131, PAL_HZ);
const D: u16 = sid::frequency(147, PAL_HZ);
const E: u16 = sid::frequency(165, PAL_HZ);
const G: u16 = sid::frequency(196, PAL_HZ);
// One tone every 8 frames; 0 is a pause.
static TUNE: [u16; 16] = [A, 0, A, C, 0, A, D, 0, E, 0, D, C, 0, G, E, 0];

// ---- The picture is drawn from top to bottom, 50 times per second ----------------------
// The C64 calls `bar` at these lines of the picture, and `text_line` before the last row.
// Nothing else changes the colours: that's how one screen can have more than one.
// `stable` calls at exactly the same moment in every picture, just before the line begins.

static LINES: [Raster; 9] = [
    Raster::stable(92, bar), Raster::stable(110, bar), Raster::stable(128, bar), Raster::stable(146, bar),
    Raster::stable(164, bar), Raster::stable(182, bar), Raster::stable(200, bar), Raster::stable(218, bar),
    Raster::new(234, text_line),
];

// Variables that the functions called by the C64 share with the main program.
zero_page! {
    static COLOR: Color = Color::Black; // the next bar's colour
    static BARS: u8 = 0; // how many there were in this picture
    static FIRST: u8 = 0; // the colour of the first bar: it moves
    static SCROLL: u8 = 7; // the running text: 0 to 7 dots to the right
}

// (Where many sprites are on the same lines, they take the processor's time, and an edge can
// come a line later. The big demos write this part in assembly and count every cycle.)
extern "C" fn bar() {
    // The colour is ready: it must change at once, before the line is drawn.
    let color = COLOR.get();
    vic::BORDER.write(color);
    vic::BACKGROUND0.write(color);

    // Now there is time to prepare the next one. The eighth is black again.
    prepare_bar(BARS.get() + 1);
}

fn prepare_bar(n: u8) {
    BARS.set(n);
    COLOR.set(if n < 7 { COLORS[((n + n + FIRST.get()) % 16) as usize] } else { Color::Black });
}

extern "C" fn text_line() {
    vic::set_scroll_x(SCROLL.get());
    prepare_bar(0); // the last call in this picture: ready for the next one
}

// ---- The running text ------------------------------------------------------------------
// print! would be too slow for 40 letters between two pictures. The screen is memory: each
// place has one byte with the number of a character. Small letters have the numbers from 1.

const LAST_ROW: u16 = 0x0400 + 24 * 40;

static LETTERS: [u8; TEXT.len()] = {
    let mut l = [0; TEXT.len()];
    let mut i = 0;
    while i < l.len() {
        l[i] = if TEXT[i] >= b'a' { TEXT[i] - b'a' + 1 } else { TEXT[i] };
        i += 1;
    }
    l
};

// ---- The sprites -----------------------------------------------------------------------

#[rustfmt::skip]
static STAR: [u8; 63] = [
    0b00000000, 0b00011000, 0b00000000,
    0b00000000, 0b00011000, 0b00000000,
    0b00000000, 0b00111100, 0b00000000,
    0b00000000, 0b00111100, 0b00000000,
    0b00000000, 0b01111110, 0b00000000,
    0b00000000, 0b01111110, 0b00000000,
    0b00000000, 0b11111111, 0b00000000,
    0b11111111, 0b11111111, 0b11111111,
    0b01111111, 0b11111111, 0b11111110,
    0b00011111, 0b11111111, 0b11111000,
    0b00000111, 0b11111111, 0b11100000,
    0b00000011, 0b11111111, 0b11000000,
    0b00000011, 0b11111111, 0b11000000,
    0b00000111, 0b11111111, 0b11100000,
    0b00000111, 0b11100111, 0b11100000,
    0b00001111, 0b11000011, 0b11110000,
    0b00001111, 0b00000000, 0b11110000,
    0b00011100, 0b00000000, 0b00111000,
    0b00011000, 0b00000000, 0b00011000,
    0b00110000, 0b00000000, 0b00001100,
    0b00000000, 0b00000000, 0b00000000,
];

// A wave with 64 steps, from 0 to 64 and back. The compiler works it out: two halves of a
// parabola look like a sine.
static WAVE: [u8; 64] = {
    let mut w = [0; 64];
    let mut i = 0;
    while i < 32 {
        let hill = (i * (32 - i) / 8) as u8; // 0 to 32 and back to 0
        w[i] = 32 + hill;
        w[i + 32] = 32 - hill;
        i += 1;
    }
    w
};

fn move_sprites(time: u8) {
    for (n, s) in Sprite::ALL.into_iter().enumerate() {
        let n = n as u8;
        let height = WAVE[(time.wrapping_add(n * 6) % 64) as usize];
        vic::set_sprite_pos(s, 52 + 32 * n as u16, 112 + height);
    }
}

// ---- The main program ------------------------------------------------------------------

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::White);
    screen::clear();
    screen::move_to(15, 2);
    print!("My demo");

    VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &STAR);
    for s in Sprite::ALL {
        VideoLayout::START.set_sprite_data(s, 0x0340); // all show the same star
        vic::set_sprite_color(s, Color::Yellow);
        vic::show_sprite(s);
    }

    sid::set_volume(10);
    sid::set_envelope(Voice::V1, 0, 9, 0, 0); // like a plucked string

    // 38 columns instead of 40: the running text comes and goes behind the border.
    vic::CONTROL2.modify(|c| c - vic::Control2::COLS40);
    prepare_bar(0);
    irq::start_stable_timer(); // for `stable`
    irq::set_rasters(&LINES);

    let (mut time, mut letter) = (0u8, 0);
    loop {
        // The beam is in the empty space below the picture now: the time to change things.
        vic::wait_line(251);
        vic::set_scroll_x(0); // the rest of the screen stands still
        FIRST.set(time / 4 % 16);
        move_sprites(time);

        // The running text: 8 steps of one dot, then everything moves by one letter.
        let dots = time % 8;
        SCROLL.set(7 - dots);
        if dots == 0 {
            // 40 letters of the text into the last row of the screen. Behind the end of the
            // text there are none: then it starts again.
            match LETTERS.get(letter..letter + 40) {
                Some(row) => {
                    mem::ram_copy_in(LAST_ROW, row);
                    letter += 1;
                }
                None => letter = 0,
            }

            let tone = TUNE[(time / 8 % 16) as usize];
            if tone != 0 {
                sid::start_note(Voice::V1, tone, VoiceControl::SAWTOOTH);
            }
        }
        time = time.wrapping_add(1);
    }
}
