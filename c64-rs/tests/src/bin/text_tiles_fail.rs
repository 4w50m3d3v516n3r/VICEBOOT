//! Must fail in test 2: a map with a tile that doesn't exist.
#![no_std]
#![no_main]

use c64::prelude::*;

const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
static TILES: Tiles<2> = Tiles::new([Tile::four(0, Color::Red), Tile::four(4, Color::Blue)]);

fn all_tiles_exist() {
    static MAP: [[u8; 3]; 1] = [[0, 1, 1]];
    View::new(Map::new(&MAP), &TILES, SCREENS);
}

fn tile_2_does_not() {
    static MAP: [[u8; 3]; 1] = [[0, 1, 2]];
    View::new(Map::new(&MAP), &TILES, SCREENS);
}

c64_test::tests!(all_tiles_exist, tile_2_does_not);
