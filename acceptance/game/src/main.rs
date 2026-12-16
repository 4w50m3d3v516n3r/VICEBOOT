// The skeleton of a game, for c64-rs's acceptance (SPEC §6): what nearly every action game on the C64 has, ready to
// grow into a game of your own. A shooter over a landscape that scrolls by:
//
// - four states: the title (music, the landscape drifts by, fire starts), a game that the computer plays by itself
//   when nobody presses fire (the "attract mode" of the arcades), the game, game over (the score, the best);
// - a map of tiles that scrolls smoothly (c64::tiles), two screens in turn, and a panel below it that stands still
//   (two raster interrupts);
// - sprites: the ship on the joystick in port 2, two shots, five saucers that come in waves;
// - collisions: shot and saucer, saucer and ship (by their boxes), ship and landscape (by the map's tiles);
// - sound: a tune on the title, effects in the game;
// - lives, a score, points that get harder to earn.
//
// Each piece is a function of its own: change the world, the shapes, the rules.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// ---- The world: tiles of 16 x 16 dots, from characters 128 on --------------------------------------------------

const STARS: [u8; 32] = shape::tile([
    "................",
    "..........#.....",
    "................",
    "................",
    "...#............",
    "................",
    "................",
    "................",
    "............#...",
    "................",
    "................",
    ".....#..........",
    "................",
    "................",
    "..............#.",
    "................",
]);
const CLOUD: [u8; 32] = shape::tile([
    "................",
    "................",
    ".....####.......",
    "...########.....",
    "..###########...",
    ".##############.",
    "################",
    "################",
    ".##############.",
    "...##########...",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
]);
const EARTH: [u8; 32] = shape::tile([
    "################",
    "################",
    ".##.###..####.##",
    "...#......##....",
    "................",
    "....#......#....",
    "..........##....",
    ".#..............",
    "......##........",
    ".......#......#.",
    "...#........##..",
    "................",
    ".........#......",
    "..##.....##.....",
    "...#..........#.",
    "................",
]);
const TOWER: [u8; 32] = shape::tile([
    "################",
    "#......##......#",
    "#.####.##.####.#",
    "#.#..#.##.#..#.#",
    "#.#..#.##.#..#.#",
    "#.####.##.####.#",
    "#......##......#",
    "################",
    "################",
    "#......##......#",
    "#.####.##.####.#",
    "#.#..#.##.#..#.#",
    "#.#..#.##.#..#.#",
    "#.####.##.####.#",
    "#......##......#",
    "################",
]);
static PICTURES: [[u8; 32]; 4] = [STARS, CLOUD, EARTH, TOWER];

static TILES: Tiles<5> = Tiles::new([
    Tile::new([b' '; 4], Color::Black),
    Tile::four(128, Color::Gray),
    Tile::four(132, Color::LightGray),
    Tile::four(136, Color::Orange),
    Tile::four(140, Color::LightRed),
]);
/// This tile and the next are solid: the ship must not touch them.
const EARTH_TILE: u8 = 3;

// * stars, o cloud, = earth, # tower
static WORLD: [[u8; 96]; 11] = tiles::map_from_text(" *o=#", [
    "*            *            *            *            *            *            *            *    ",
    "   oo  *            *            *   oo       *            *           oo            *          ",
    " *            *     oo     *            *            *oo          *            *        oo  *   ",
    "        *            *            *     #      *            *            *            *         ",
    "  *            *        #   *           ##            *            *            *       ##   *  ",
    "                        ##              ##                              ##              ##      ",
    "                        ##              ##              ##              ##              ##      ",
    "                      ===#           ====#           ===##           == ##              ##===   ",
    "                 == ======          ======          ======          ==========      ==========  ",
    "               ===========     ============  ==    ============    ============    ============ ",
    "================================================================================================",
]);

// ---- The sprites --------------------------------------------------------------------------------------------

static SHIP: [u8; 63] = shape::sprite([
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "..##....................",
    "..####..................",
    "..######................",
    "..########..............",
    "#.##############........",
    ".######################.",
    "#.######################",
    ".######################.",
    "#.##############........",
    "..########..............",
    "..######................",
    "..####..................",
    "..##....................",
    "........................",
    "........................",
]);
static SHOT: [u8; 63] = shape::sprite([
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........##########......",
    "......##############....",
    "........##########......",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
]);
static SAUCER: [u8; 63] = shape::sprite([
    "........................",
    "........................",
    "........................",
    "..........####..........",
    "........########........",
    ".......##..##..##.......",
    ".......##########.......",
    "...##################...",
    ".######################.",
    "########################",
    ".##..##..##..##..##..##.",
    "..####################..",
    ".....##############.....",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
    "........................",
]);

// ---- The screens: two for the map in turn, the characters and the sprites' shapes in the VIC's bank 3 ---------

const CHARS: u16 = 0xE000;
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, CHARS), VideoLayout::text(0xC400, CHARS)];
/// The three shapes where the characters 232 to 255 would be (the tiles need 128 to 143).
const SHAPES: [u16; 3] = [CHARS + 8 * 232, CHARS + 8 * 240, CHARS + 8 * 248];
const SHIP_SHAPE: usize = 0;
const SHOT_SHAPE: usize = 1;
const SAUCER_SHAPE: usize = 2;

/// The lowest three rows are the panel. Two raster interrupts: one above the map switches its scrolling on, one at
/// its end switches it off.
const PANEL: u8 = 3;
const END: u16 = vic::FIRST_LINE + 8 * (25 - PANEL) as u16;
static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(END - 5, tiles::show_panel)];

/// Sprite places on the screen: X 24 to 343, Y from 50 to the panel.
const LEFT: i16 = 24;
const RIGHT: i16 = 344;
const TOP: i16 = 50;
const BOTTOM: i16 = END as i16 - 21;

// ---- Sound --------------------------------------------------------------------------------------------------

static TITLE_TUNE: Tune = Tune::new(140, &[
    Part::new(Instrument::PIANO, notes!("E4 G4 B4 E5 | D5:2 B4:2 | C5 A4 E4 A4 | B4:4 | E4 G4 B4 E5 | G5:2 F#5:2 | E5 B4 G4 B4 | E5:4")),
    Part::new(Instrument::BASS, notes!("E2:2 E2:2 | G2:2 G2:2 | A2:2 A2:2 | B2:2 B2:2 | E2:2 E2:2 | G2:2 G2:2 | A2:2 B2:2 | E2:4")),
]);

// ---- The game -----------------------------------------------------------------------------------------------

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

/// What the pilot wants in this picture: from the joystick, or from the computer.
#[derive(Clone, Copy, Default)]
struct Input {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    fire: bool,
}

impl Input {
    fn joystick() -> Input {
        let stick = joystick::port2();
        Input { up: stick.up(), down: stick.down(), left: stick.left(), right: stick.right(), fire: stick.fire() }
    }
}

/// Something that flies: a sprite with a place on the screen, in sprite coordinates.
#[derive(Clone, Copy)]
struct Flyer {
    sprite: Sprite,
    x: i16,
    y: i16,
    alive: bool,
}

impl Flyer {
    const fn new(sprite: Sprite) -> Flyer {
        Flyer { sprite, x: 0, y: 0, alive: false }
    }

    /// Shows it where it is, or hides it.
    fn show(&self) {
        if self.alive && self.x > 0 && self.x < RIGHT + 24 {
            vic::set_sprite_pos(self.sprite, self.x as u16, self.y as u8);
            vic::show_sprite(self.sprite);
        } else {
            vic::hide_sprite(self.sprite);
        }
    }

    /// Do the boxes of the two touch? `w` and `h`: how close their corners may come.
    fn touches(&self, other: &Flyer, w: i16, h: i16) -> bool {
        self.alive && other.alive && (self.x - other.x).abs() < w && (self.y - other.y).abs() < h
    }
}

/// Everything a game needs to know.
struct Game {
    view: View<5>,
    dice: Dice,
    ship: Flyer,
    shots: [Flyer; 2],
    saucers: [Flyer; 5],
    /// Where the map is, in dots from its left edge.
    x: u16,
    score: u16,
    lives: u8,
    /// Pictures in which the ship can't be hit (after a hit: it blinks).
    safe: u8,
    /// Fire must be let go before the next shot.
    fired: bool,
    /// The pictures so far: when the next wave comes, how the saucers swing.
    time: u16,
}

impl Game {
    fn new() -> Game {
        let mut view = View::new(Map::new(&WORLD), &TILES, SCREENS).with_panel(PANEL);
        view.draw(0, 0);
        let mut saucers = [Flyer::new(Sprite::S3); 5];
        for (i, s) in saucers.iter_mut().enumerate() {
            s.sprite = Sprite::ALL[3 + i];
        }
        Game {
            view,
            dice: Dice(1),
            ship: Flyer::new(Sprite::S0),
            shots: [Flyer::new(Sprite::S1), Flyer::new(Sprite::S2)],
            saucers,
            x: 0,
            score: 0,
            lives: 3,
            safe: 0,
            fired: false,
            time: 0,
        }
    }

    /// The map one step further, at the end of the world from the beginning.
    fn scroll(&mut self, speed: u16) {
        self.x = if self.view.position().0 < self.x { 0 } else { self.x + speed };
        self.view.scroll_to(self.x, 0);
    }

    fn hide_all(&self) {
        for s in Sprite::ALL {
            vic::hide_sprite(s);
        }
    }

    /// A new game: three lives, no points, the ship on the left.
    fn begin(&mut self) {
        self.dice = Dice(clock::ticks() as u16 | 1);
        (self.score, self.lives, self.safe, self.time) = (0, 3, 50, 0);
        self.ship = Flyer { x: LEFT + 40, y: 120, alive: true, ..self.ship };
        for f in self.shots.iter_mut().chain(self.saucers.iter_mut()) {
            f.alive = false;
        }
        self.show_score();
    }

    /// One picture of the game. False when the last life is gone.
    fn step(&mut self, input: Input) -> bool {
        self.scroll(2);
        self.time = self.time.wrapping_add(1);
        self.move_ship(input);
        self.move_shots();
        self.move_saucers();
        self.collide();
        self.ship.alive = self.lives > 0;
        // Blinking while it can't be hit.
        let ship_seen = self.safe == 0 || self.safe & 4 != 0;
        Flyer { alive: self.ship.alive && ship_seen, ..self.ship }.show();
        for f in self.shots.iter().chain(self.saucers.iter()) {
            f.show();
        }
        self.lives > 0
    }

    fn move_ship(&mut self, stick: Input) {
        let ship = &mut self.ship;
        if stick.up && ship.y > TOP {
            ship.y -= 2;
        }
        if stick.down && ship.y < BOTTOM {
            ship.y += 2;
        }
        if stick.left && ship.x > LEFT {
            ship.x -= 2;
        }
        if stick.right && ship.x < RIGHT - 120 {
            ship.x += 2;
        }
        if stick.fire && !self.fired {
            if let Some(shot) = self.shots.iter_mut().find(|s| !s.alive) {
                *shot = Flyer { x: ship.x + 16, y: ship.y, alive: true, ..*shot };
                sound::play(Effect::LASER);
            }
        }
        self.fired = stick.fire;
        self.safe = self.safe.saturating_sub(1);
    }

    fn move_shots(&mut self) {
        for shot in self.shots.iter_mut().filter(|s| s.alive) {
            shot.x += 8;
            shot.alive = shot.x < RIGHT;
        }
    }

    /// Saucers come from the right, five in a wave, and swing up and down on their way.
    fn move_saucers(&mut self) {
        let wave_over = self.saucers.iter().all(|s| !s.alive);
        if wave_over && self.time % 64 == 0 {
            let height = TOP + 20 + (self.dice.roll() % 100) as i16;
            for (i, s) in self.saucers.iter_mut().enumerate() {
                (s.x, s.y, s.alive) = (RIGHT + 30 * i as i16, height, true);
            }
        }
        // Faster with more points.
        let speed = 1 + (self.score / 500).min(3) as i16;
        let t = self.time as i16;
        for (i, s) in self.saucers.iter_mut().filter(|s| s.alive).enumerate() {
            s.x -= speed;
            s.y += if (t / 16 + i as i16) % 4 < 2 { 1 } else { -1 };
            s.alive = s.x > 0;
        }
    }

    fn collide(&mut self) {
        let mut hits = 0;
        for shot in self.shots.iter_mut() {
            for s in self.saucers.iter_mut() {
                if shot.touches(s, 20, 12) {
                    (shot.alive, s.alive) = (false, false);
                    hits += 1;
                }
            }
        }
        if hits > 0 {
            self.score += 50 * hits;
            sound::play(Effect::EXPLOSION);
            self.show_score();
        }
        if self.safe > 0 {
            return;
        }
        let saucer_hit = self.saucers.iter().any(|s| self.ship.touches(s, 20, 14));
        // The ship's tip in the map: sprite coordinates back to the world's dots.
        let tip_x = self.view.position().0 + (self.ship.x - LEFT + 24) as u16;
        let tip_y = (self.ship.y - TOP + 12) as u16;
        let crashed = self.view_tile(tip_x, tip_y) >= EARTH_TILE;
        if saucer_hit || crashed {
            self.lives -= 1;
            self.safe = 100;
            sound::play(Effect::HIT);
            self.show_score();
        }
    }

    /// The computer as the pilot: towards the next saucer's height, over the towers, and fire every 12 pictures.
    fn autopilot(&self) -> Input {
        let target = self.saucers.iter().find(|s| s.alive).map_or(90, |s| s.y);
        // What lies 40 dots ahead of the tip, and a little below it?
        let ahead_x = self.view.position().0 + (self.ship.x - LEFT + 64) as u16;
        let wall = self.view_tile(ahead_x, (self.ship.y - TOP + 20) as u16) >= EARTH_TILE;
        Input {
            up: wall || target < self.ship.y - 2,
            down: !wall && target > self.ship.y + 2,
            left: false,
            right: self.ship.x < LEFT + 60,
            fire: self.time % 12 == 0,
        }
    }

    fn view_tile(&self, x: u16, y: u16) -> u8 {
        Map::new(&WORLD).tile_at(x, y)
    }

    fn show_score(&self) {
        screen::move_to(1, 23);
        print!("Score {:5}    Lives {}              ", self.score, self.lives);
    }
}

/// A line of text in the panel's last row.
fn panel_text(text: &str) {
    screen::move_to(0, 24);
    print!("{text}");
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    mem::copy_char_rom(mem::CharSet::LowerUpper, CHARS);
    mem::ram_copy_in(CHARS + 8 * 128, PICTURES.as_flattened());
    // The panel: from here on `print!` writes to our own screen.
    SCREENS[0].apply();
    screen::set_text_color(Color::Yellow);
    screen::clear();
    // The shapes, and which sprite has which; both screens must know.
    for s in SCREENS {
        s.load_sprite(Sprite::S0, SHAPES[SHIP_SHAPE], &SHIP);
        s.load_sprite(Sprite::S1, SHAPES[SHOT_SHAPE], &SHOT);
        s.load_sprite(Sprite::S3, SHAPES[SAUCER_SHAPE], &SAUCER);
        s.set_sprite_data(Sprite::S2, SHAPES[SHOT_SHAPE]);
        for n in 4..8 {
            s.set_sprite_data(Sprite::ALL[n], SHAPES[SAUCER_SHAPE]);
        }
    }
    vic::set_sprite_color(Sprite::S0, Color::Cyan);
    for s in [Sprite::S1, Sprite::S2] {
        vic::set_sprite_color(s, Color::Yellow);
    }
    for s in &Sprite::ALL[3..] {
        vic::set_sprite_color(*s, Color::LightGreen);
    }

    let mut game = Game::new();
    irq::set_rasters(&TABLE);
    let mut best = 0;
    loop {
        if !title(&mut game, best) {
            // Nobody pressed fire: the computer plays for 20 seconds, or until somebody does.
            game.begin();
            panel_text("  Demo: fire to play yourself           ");
            let mut pictures = 0u16;
            while pictures < 1000 && !joystick::port2().fire() && game.step(game.autopilot()) {
                pictures += 1;
            }
            if !joystick::port2().fire() {
                continue;
            }
            release_fire(&mut game);
        }
        game.begin();
        panel_text("                                        ");
        while game.step(Input::joystick()) {}
        best = best.max(game.score);
        game_over(&mut game, best);
    }
}

/// The landscape drifts by until fire is let go.
fn release_fire(game: &mut Game) {
    while joystick::port2().fire() {
        game.scroll(1);
    }
}

/// The title: the landscape drifts by, the tune plays. True when fire was pressed (and let go), false after 8 seconds
/// without.
fn title(game: &mut Game, best: u16) -> bool {
    game.hide_all();
    screen::move_to(1, 23);
    print!("S K Y W A R D             Best {best:5}  ");
    panel_text("  Fire to start, joystick in port 2     ");
    sound::play_tune(&TITLE_TUNE);
    let mut pressed = false;
    for _ in 0..400 {
        game.scroll(1);
        if joystick::port2().fire() {
            pressed = true;
            break;
        }
    }
    if pressed {
        release_fire(game);
    }
    sound::stop_tune();
    pressed
}

/// The score for three seconds, and the best so far.
fn game_over(game: &mut Game, best: u16) {
    game.hide_all();
    sound::play(Effect::WRONG);
    screen::move_to(1, 23);
    print!("Game over   Score {:5}   Best {:5} ", game.score, best);
    panel_text("                                        ");
    for _ in 0..150 {
        game.scroll(1);
    }
}
