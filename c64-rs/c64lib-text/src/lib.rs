//! Big scrolling worlds for the C64, made of tiles: [`tiles`]. A map of up to 255 × 255 tiles of
//! 2 × 2 characters scrolls smoothly, dot by dot, in all eight directions, on two screens that
//! take turns.
//!
//! With the crate `c64` you have it as `c64::tiles`, and [`Tile`](tiles::Tile),
//! [`Tiles`](tiles::Tiles), [`Map`](tiles::Map) and [`View`](tiles::View) are in `c64::prelude`.
//!
//! ```ignore
//! static TILES: Tiles<2> = Tiles::new([Tile::new([b' '; 4], Color::Black), Tile::new([b'*'; 4], Color::Yellow)]);
//! static SKY: [[u8; 24]; 14] = [[0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0]; 14];
//! const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
//! mem::copy_char_rom(mem::CharSet::LowerUpper, 0xE000);
//! let mut view = View::new(Map::new(&SKY), &TILES, SCREENS);
//! view.draw(0, 0);
//! for x in 0..80 {
//!     view.scroll_to(x, x / 2); // to the right and down
//! }
//! ```
//!
//! It is a port of the [`text`](https://github.com/c64lib/text) library of c64lib by Maciej
//! Malecki (MIT). What that library has for text and numbers is in `c64::screen`.
#![no_std]

pub mod tiles;
