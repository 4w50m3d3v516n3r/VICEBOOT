// A game: catch the apples. Joystick in port 2, or the cursor keys.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sid::VoiceControl;

c64::main!(start);

// The pictures. Every 1 is a dot.
#[rustfmt::skip]
static BASKET: [u8; 63] = [
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b11111111, 0b11111111, 0b11111111,
    0b11111111, 0b11111111, 0b11111111,
    0b01100110, 0b01100110, 0b01100110,
    0b01100110, 0b01100110, 0b01100110,
    0b01111111, 0b11111111, 0b11111110,
    0b00110011, 0b00110011, 0b00111100,
    0b00110011, 0b00110011, 0b00111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00011001, 0b10011001, 0b10011000,
    0b00011001, 0b10011001, 0b10011000,
    0b00011111, 0b11111111, 0b11111000,
    0b00001100, 0b11001100, 0b11110000,
    0b00001111, 0b11111111, 0b11110000,
    0b00000000, 0b00000000, 0b00000000,
];
#[rustfmt::skip]
static APPLE: [u8; 63] = [
    0b00000000, 0b00000110, 0b00000000,
    0b00000000, 0b00001100, 0b00000000,
    0b00000000, 0b00011000, 0b00000000,
    0b00000011, 0b11011011, 0b11000000,
    0b00001111, 0b11111111, 0b11110000,
    0b00011111, 0b11111111, 0b11111000,
    0b00111100, 0b11111111, 0b11111100,
    0b00111001, 0b11111111, 0b11111100,
    0b00111011, 0b11111111, 0b11111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00011111, 0b11111111, 0b11111000,
    0b00011111, 0b11111111, 0b11111000,
    0b00001111, 0b11111111, 0b11110000,
    0b00000111, 0b11111111, 0b11100000,
    0b00000011, 0b11100111, 0b11000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
];

// Sprites can be at 24 to 320 from left to right and at 50 to 229 from top to bottom.
const LEFT: u16 = 24;
const RIGHT: u16 = 320;
const BASKET_Y: u8 = 224;

const DING: u16 = sid::frequency(1047, PAL_HZ);
const THUD: u16 = sid::frequency(70, PAL_HZ);

struct Apple {
    sprite: Sprite,
    x: u16,
    y: u8,
    speed: u8,
}

/// Numbers that look random. Each one is made from the last.
struct Dice(u16);

impl Dice {
    fn roll(&mut self) -> u16 {
        self.0 ^= self.0 << 7;
        self.0 ^= self.0 >> 9;
        self.0 ^= self.0 << 8;
        self.0
    }
}

impl Apple {
    /// Back to the top, somewhere else. The higher the score, the faster.
    fn start_again(&mut self, dice: &mut Dice, score: u16) {
        self.x = LEFT + 16 + dice.roll() % 256;
        self.y = 50;
        self.speed = if score < 10 { 1 } else if score < 30 { 2 } else { 3 };
    }
}

fn start() {
    vic::BORDER.write(Color::Green);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::White);

    VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &BASKET);
    vic::set_sprite_color(Sprite::S0, Color::Orange);
    VideoLayout::START.load_sprite(Sprite::S1, 0x0380, &APPLE);
    VideoLayout::START.set_sprite_data(Sprite::S2, 0x0380); // a second apple
    vic::set_sprite_color(Sprite::S1, Color::Red);
    vic::set_sprite_color(Sprite::S2, Color::LightGreen);

    sid::set_volume(15);
    sid::set_envelope(Voice::V1, 0, 8, 0, 0);
    keyboard::set_repeat(keyboard::Repeat::All);

    let mut best = 0;
    loop {
        let score = play();
        if score > best {
            best = score;
        }
        screen::move_to(11, 10);
        print!("Game over: {score} apples");
        screen::move_to(11, 12);
        print!("The best so far: {best}");
        screen::move_to(8, 15);
        print!("Fire or SPACE: play again");
        wait_for_fire();
    }
}

/// One game, until three apples have hit the ground. Gives the score.
fn play() -> u16 {
    screen::clear();
    screen::move_to(0, 0);
    print!("Apples: 0");
    screen::move_to(31, 0);
    print!("Lives: 3");

    // The clock is different in every game, and never 0 here.
    let mut dice = Dice(clock::ticks() as u16 | 1);
    let mut apples = [
        Apple { sprite: Sprite::S1, x: 100, y: 50, speed: 1 },
        Apple { sprite: Sprite::S2, x: 220, y: 140, speed: 1 },
    ];
    let mut x = 160;
    let (mut score, mut lives) = (0, 3);

    for s in [Sprite::S0, Sprite::S1, Sprite::S2] {
        vic::show_sprite(s);
    }

    while lives > 0 {
        vic::wait_frames(1);
        vic::set_sprite_pos(Sprite::S0, x, BASKET_Y);

        let stick = joystick::port2();
        let key = keyboard::key();
        if stick.left() {
            x -= 3;
        } else if key == Some(Key::Left) {
            x -= 12;
        }
        if stick.right() {
            x += 3;
        } else if key == Some(Key::Right) {
            x += 12;
        }
        x = x.clamp(LEFT, RIGHT);

        for apple in &mut apples {
            apple.y += apple.speed;
            vic::set_sprite_pos(apple.sprite, apple.x, apple.y);

            if apple.y >= BASKET_Y - 8 && apple.x.abs_diff(x) < 18 {
                score += 1;
                screen::move_to(8, 0);
                print!("{score}");
                sid::start_note(Voice::V1, DING, VoiceControl::TRIANGLE);
                apple.start_again(&mut dice, score);
            } else if apple.y >= 235 {
                lives -= 1;
                screen::move_to(38, 0);
                print!("{lives}");
                sid::start_note(Voice::V1, THUD, VoiceControl::SAWTOOTH);
                apple.start_again(&mut dice, score);
            }
        }
    }

    for s in [Sprite::S0, Sprite::S1, Sprite::S2] {
        vic::hide_sprite(s);
    }
    score
}

fn wait_for_fire() {
    // Let go first: somebody may still hold the button from the game.
    while joystick::port2().fire() {}
    keyboard::clear();
    while !joystick::port2().fire() && keyboard::key() != Some(Key::Char(' ')) {}
}
