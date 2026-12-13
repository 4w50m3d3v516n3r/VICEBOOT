//! Scrolls a map in all eight directions, from all places within a tile. After each step the
//! screen and the colours must be what the map says.
#![no_std]
#![no_main]

use c64::prelude::*;

const W: usize = 48;
const H: usize = 30;
/// Any numbers, without a pattern that could hide a mistake.
static MAP: [[u8; W]; H] = {
    let (mut m, mut i, mut n) = ([[0; W]; H], 0, 1u16);
    while i < W * H {
        n = n >> 1 ^ if n & 1 != 0 { 0xB400 } else { 0 };
        m[i / W][i % W] = (n >> 3 & 15) as u8;
        i += 1;
    }
    m
};
static TILES: Tiles<16> = {
    let (mut t, mut i) = ([Tile::four(0, Color::Black); 16], 0);
    while i < 16 {
        t[i] = Tile::four(i as u8 * 4, COLORS[i]);
        i += 1;
    }
    Tiles::new(t)
};
const COLORS: [Color; 16] = [
    Color::Black, Color::White, Color::Red, Color::Cyan, Color::Purple, Color::Green, Color::Blue, Color::Yellow,
    Color::Orange, Color::Brown, Color::LightRed, Color::DarkGray, Color::Gray, Color::LightGreen, Color::LightBlue, Color::LightGray,
];
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];

/// Compares what is on the screen with the map. Its own way: cell by cell, from `MAP`.
fn check(view: &View<16>, rows: u8) {
    let (x, y) = view.position();
    let s = VideoLayout::current().screen();
    let (column, row) = ((x / 8) as u8, (y / 8) as u8);
    let mut have = [0; 40];
    for r in 0..rows {
        let at = screen::cell(0, r);
        mem::ram_copy_out(s + at, &mut have);
        let cells = &MAP[((row + r) / 2).min(H as u8 - 1) as usize];
        let lower = (row + r & 1) * 2;
        for (c, &code) in (0u8..).zip(&have) {
            let tile = cells[((column + c) / 2).min(W as u8 - 1) as usize];
            let color = color_ram::read(at + c as u16) as u8;
            let right = column + c & 1;
            assert!(code == tile * 4 + lower + right && color == tile, "({}, {}) wrong at {}, {}", x, y, c, r);
        }
    }
}

const DIRECTIONS: [(i16, i16); 8] = [(8, 0), (8, 8), (0, 8), (-8, 8), (-8, 0), (-8, -8), (0, -8), (8, -8)];

/// From both halves of a tile in each direction: one step, and then two more.
fn eight_directions() {
    let mut view = View::new(Map::new(&MAP), &TILES, SCREENS);
    for (dx, dy) in DIRECTIONS {
        for (sx, sy) in [(160, 96), (168, 104)] {
            let (mut x, mut y) = (sx as u16, sy as u16);
            view.draw(x, y);
            for step in 0..3 {
                (x, y) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                view.scroll_to(x, y);
                if step == 0 || step == 2 && sx == 160 {
                    check(&view, 25);
                }
            }
            assert_eq!(view.position(), (x, y));
        }
    }
    view.leave();
}

/// To the corners of the map and not further.
fn corners() {
    let mut view = View::new(Map::new(&MAP), &TILES, SCREENS);
    const END: (u16, u16) = (W as u16 * 16 - 304, H as u16 * 16 - 192);
    view.draw(END.0 - 9, END.1 - 9);
    for _ in 0..3 {
        let (x, y) = view.position();
        view.scroll_to(x + 5, y + 5);
    }
    assert_eq!(view.position(), END);
    check(&view, 25);
    // Far away: drawn anew.
    view.scroll_to(9, 9);
    for _ in 0..3 {
        let (x, y) = view.position();
        view.scroll_to(x.saturating_sub(5), y.saturating_sub(5));
    }
    assert_eq!(view.position(), (0, 0));
    check(&view, 25);
    view.leave();
}

/// With a panel: its rows stay, and the picture is prepared while the beam is in it.
fn panel() {
    SCREENS[0].apply();
    screen::set_text_color(Color::White);
    screen::clear();
    screen::move_to(0, 21);
    print!("Score");
    let mut view = View::new(Map::new(&MAP), &TILES, SCREENS).with_panel(4);
    view.draw(0, 40);
    for x in 1..=7 {
        view.scroll_to(x * 4, 40 + x);
    }
    assert_eq!(view.position(), (28, 40));
    check(&view, 21);
    let s = VideoLayout::current().screen() + 840;
    assert!(mem::ram_read(s) == b'S' && mem::ram_read(s + 4) == 5 && mem::ram_read(s + 5) == b' ');
    assert!((840..1000).all(|i| color_ram::read(i) == Color::White));
    view.leave();
}

c64_test::tests!(eight_directions, corners, panel);
