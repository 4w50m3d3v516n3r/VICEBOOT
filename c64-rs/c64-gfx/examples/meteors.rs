// A small game: fly between the meteors, with the joystick in port 2. How long can you do it?
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// Two pictures of the ship: the fire behind it flickers.
static SHIP: [[u8; 63]; 2] = [ship([
    "...........##...........",
    "..........#..#..........",
    "...........##...........",
    "........................",
]), ship([
    "..........####..........",
    "...........##...........",
    "..........#..#..........",
    "...........##...........",
])];

// The upper part is the same in both, so it stands here only once.
const fn ship(fire: [&str; 4]) -> [u8; 63] {
    shape::sprite([
        "...........##...........",
        "...........##...........",
        "..........####..........",
        "..........####..........",
        ".........##..##.........",
        ".........#....#.........",
        ".........##..##.........",
        "........########........",
        "........########........",
        ".......##########.......",
        ".....##############.....",
        "...##################...",
        ".######################.",
        "########################",
        "####....########....####",
        "##.......######.......##",
        ".........##..##.........",
        fire[0], fire[1], fire[2], fire[3],
    ])
}

static METEOR: [[u8; 63]; 1] = [shape::sprite([
    "........................",
    ".......########.........",
    ".....###########........",
    "....####..########......",
    "...####....########.....",
    "..#####....#########....",
    "..######..###########...",
    ".####################...",
    ".#####################..",
    ".##############..#####..",
    "..############....####..",
    "..############....####..",
    ".##############..####...",
    ".###..###############...",
    ".##....#############....",
    "..##...############.....",
    "..###.############......",
    "....#############.......",
    "......########..........",
    "........####............",
    "........................",
])];

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::DarkGray);
    screen::clear();
    let (ship_shapes, meteor_shape) = (Shapes::load(&SHIP), Shapes::load(&METEOR));
    let mut random = Random(7);
    loop {
        play(ship_shapes, meteor_shape, &mut random);
    }
}

fn play(ship_shapes: Shapes, meteor_shape: Shapes, random: &mut Random) {
    // The stars: a dot at 40 places.
    screen::clear();
    for _ in 0..40 {
        screen::move_to(random.below(40) as u8, random.below(24) as u8);
        print!(".");
    }

    let mut ship = Actor::new(Sprite::S0, ship_shapes, Color::White);
    ship.show_at(148, 160);

    // The first ones fall to the left and right of the ship: time to get used to it.
    let first = [(60, Color::Brown), (210, Color::Gray), (100, Color::Orange), (250, Color::LightRed), (20, Color::LightGray)];
    let mut meteors = [Sprite::S1, Sprite::S2, Sprite::S3, Sprite::S4, Sprite::S5].map(|s| Actor::new(s, meteor_shape, Color::Gray));
    for (i, (meteor, (x, color))) in meteors.iter_mut().zip(first).enumerate() {
        meteor.set_color(color);
        meteor.show_at(x, -21 - 40 * i as i16); // above the screen, one after the other
    }

    let mut time = 0u16;
    loop {
        vic::wait_frames(1);
        let stick = joystick::port2();
        if stick.left() && ship.x() > 0 {
            ship.move_by(-3, 0);
        }
        if stick.right() && ship.x() < 296 {
            ship.move_by(3, 0);
        }
        if time % 4 == 0 {
            ship.next_frame();
        }

        for (i, meteor) in meteors.iter_mut().enumerate() {
            meteor.move_by(0, 1 + i as i16 % 3); // not all are equally fast
            if meteor.y() > 200 {
                meteor.move_to(random.below(296) as i16, -21); // a new one, somewhere at the top
            }
        }
        time += 1;

        if meteors.iter().any(|meteor| meteor.touches(&ship)) {
            break;
        }
    }

    ship.set_color(Color::Red);
    sound::play(Effect::EXPLOSION);
    screen::set_text_color(Color::Yellow);
    screen::move_to(8, 11);
    print!("You flew for {} seconds.", time / 50);
    screen::move_to(8, 13);
    print!("Once more? Press fire!");
    screen::set_text_color(Color::DarkGray);
    while !joystick::port2().fire() {
        random.below(1); // nobody knows how long you wait: the next round is another one
    }
}

// Numbers that look like chance: each one is calculated from the one before.
struct Random(u16);

impl Random {
    fn below(&mut self, end: u16) -> u16 {
        self.0 = if self.0 & 1 == 1 { (self.0 >> 1) ^ 0xB400 } else { self.0 >> 1 };
        self.0 % end
    }
}
