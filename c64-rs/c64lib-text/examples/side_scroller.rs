// The beginning of a game: a landscape runs by under your ship, and the score stands still below.
// Up and down with the joystick in port 2.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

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
const EARTH_TILE: u8 = 3; // this one and the next are solid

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

const CHARS: u16 = 0xE000;
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, CHARS), VideoLayout::text(0xC400, CHARS)];

// The lowest three rows are the panel. Two raster interrupts: one above the map switches its
// scrolling on, one at its end switches it off.
const PANEL: u8 = 3;
const END: u16 = vic::FIRST_LINE + 8 * (25 - PANEL) as u16;
static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(END - 5, tiles::show_panel)];

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    mem::copy_char_rom(mem::CharSet::LowerUpper, CHARS);
    mem::ram_copy_in(CHARS + 8 * 128, PICTURES.as_flattened());

    // The panel. From here on `print!` writes to our own screen.
    SCREENS[0].apply();
    screen::set_text_color(Color::Yellow);
    screen::clear();
    screen::move_to(1, 23);
    print!("Score");

    // The ship's dots lie in the character set, where 248 to 255 would be. Both screens must know.
    for s in SCREENS {
        s.load_sprite(Sprite::S0, CHARS + 8 * 248, &SHIP);
    }
    vic::set_sprite_color(Sprite::S0, Color::Cyan);
    vic::SPRITE_ENABLE.write(vic::Sprites::S0);

    let map = Map::new(&WORLD);
    let mut view = View::new(map, &TILES, SCREENS).with_panel(PANEL);
    view.draw(0, 0);
    irq::set_rasters(&TABLE);

    let (mut x, mut ship_y, mut score) = (0, 60, 0u16);
    loop {
        // Two dots to the right in each picture; at the end of the world from the beginning.
        x = if view.position().0 < x { 0 } else { x + 2 };
        view.scroll_to(x, 0);

        let stick = joystick::port2();
        if stick.up() && ship_y > 4 {
            ship_y -= 2;
        }
        if stick.down() && ship_y < 152 {
            ship_y += 2;
        }
        // The ship stays 60 dots from the left edge of what we see.
        let ship_x = view.position().0 + 60;
        if let Some((sx, sy)) = view.sprite_pos(ship_x, ship_y) {
            vic::set_sprite_pos(Sprite::S0, sx, sy);
        }
        // What is at its tip?
        let hit = map.tile_at(ship_x + 24, ship_y + 12) >= EARTH_TILE;
        vic::set_sprite_color(Sprite::S0, if hit { Color::Red } else { Color::Cyan });

        // A point for every tile, if nothing is in the way.
        if x % 16 == 0 && !hit {
            score += 1;
            screen::move_to(7, 23);
            print!("{score}");
        }
    }
}
