//! Maps of tiles, with the cases of c64lib's 64spec files for `decodeTile`, the functions that
//! need no moving picture, and `shape::tile`.
#![no_std]
#![no_main]

use c64::prelude::*;

/// c64lib's map for `decodeTile`: 25 tiles wide, each one is its place.
static NUMBERS: [[u8; 25]; 10] = {
    let mut m = [[0; 25]; 10];
    let mut i = 0;
    while i < 250 {
        m[i / 25][i % 25] = i as u8;
        i += 1;
    }
    m
};

fn decode_tile() {
    let map = Map::new(&NUMBERS);
    assert_eq!((map.columns(), map.rows()), (25, 10));
    for (x, y, want) in [(0, 0, 0), (1, 0, 1), (24, 0, 24), (0, 1, 25), (1, 1, 26), (24, 1, 49), (5, 2, 55), (6, 2, 56), (5, 3, 80), (6, 3, 81)] {
        assert_eq!(map.tile(x, y), want);
        for (dx, dy) in [(0, 0), (15, 15)] {
            assert_eq!(map.tile_at(x as u16 * 16 + dx, y as u16 * 16 + dy), want);
        }
    }
    // Outside.
    assert_eq!((map.tile(25, 0), map.tile(0, 10), map.tile(255, 255), map.tile_at(9999, 0)), (24, 225, 249, 24));
}

fn from_text() {
    static M: [[u8; 4]; 2] = tiles::map_from_text(" #~", ["# ~#", "~~  "]);
    assert!(*core::hint::black_box(&M) == [[1, 0, 2, 1], [2, 2, 0, 0]]);
}

/// c64lib's tiles for `_t2_decodeScreenRight`: "*1q75", ",2w86", "+3e96", "-4r05".
static TILES: Tiles<5> = Tiles::new([
    Tile::new(*b"*,+-", Color::LightRed),
    Tile::new(*b"1234", Color::DarkGray),
    Tile::new(*b"qwer", Color::Gray),
    Tile::new(*b"7890", Color::LightGreen),
    Tile::new(*b"5665", Color::Black),
]);
static RIGHT: [[u8; 22]; 11] = {
    const ENDS: [[u8; 3]; 11] = [[1, 2, 1], [2, 2, 2], [3, 2, 3], [0, 2, 3], [1, 2, 3], [1, 1, 3], [1, 2, 3], [1, 3, 3], [1, 2, 3], [1, 2, 3], [1, 2, 3]];
    let mut m = [[4; 22]; 11];
    let mut r = 0;
    while r < 11 {
        m[r][19] = ENDS[r][0];
        m[r][20] = ENDS[r][1];
        m[r][21] = ENDS[r][2];
        r += 1;
    }
    m
};
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];

/// Its columns at the right edge, from (0, 0), (0.5, 0), (1, 0) and (1.5, 0), as the spec has
/// them.
fn right_edge() {
    let mut view = View::new(Map::new(&RIGHT), &TILES, SCREENS);
    for (x, want) in [(0, b"24wr80,-24242424242424"), (8, b"qeqeqeqeqe13qe79qeqeqe"), (16, b"wrwrwrwrwr24wr80wrwrwr"), (24, b"13qe797979797979797979")] {
        view.draw(x, 0);
        for (r, &w) in want.iter().enumerate() {
            let at = screen::cell(39, r as u8);
            assert_eq!(mem::ram_read(0xC000 + at), w, "x {}, row {}", x, r);
            let color = match w {
                b'1'..=b'4' => Color::DarkGray,
                b'7'..=b'9' | b'0' => Color::LightGreen,
                b'*'..=b'-' => Color::LightRed,
                _ => Color::Gray,
            };
            assert_eq!(color_ram::read(at), color);
        }
    }
    view.leave();
}

fn places() {
    let mut view = View::new(Map::new(&RIGHT), &TILES, SCREENS);
    view.draw(500, 500);
    // 22 * 16 - 304; the map is lower than the screen.
    assert_eq!(view.position(), (48, 0));
    // The first dot we see, the last one, and just outside.
    assert_eq!(view.sprite_pos(48, 0), Some((31, 54)));
    assert_eq!(view.sprite_pos(48 + 303, 191), Some((31 + 303, 54 + 191)));
    assert_eq!(view.sprite_pos(48 - 23, 0), Some((8, 54)));
    assert!(view.sprite_pos(48 - 24, 0).is_none() && view.sprite_pos(48 + 304, 0).is_none() && view.sprite_pos(48, 192).is_none());
    view.leave();
    let mut view = View::new(Map::new(&RIGHT), &TILES, SCREENS).with_panel(5);
    view.draw(3, 13);
    assert_eq!(view.position(), (3, 8));
    assert_eq!(view.sprite_pos(3, 8), Some((31, 50)));
    assert!(view.sprite_pos(3, 8 + 160).is_none());
    view.leave();
    assert_eq!(vic::CONTROL1.read().bits() & 0x7F, 0x1B);
    assert_eq!(vic::CONTROL2.read().bits() & 0x1F, 8);
    assert_eq!(VideoLayout::current(), VideoLayout::START);
}

fn shape_tile() {
    static T: [u8; 32] = shape::tile([
        "#.......########", "................", "................", "................",
        "................", "................", "................", ".......##.......",
        "#.#.#.#..#.#.#.#", "................", "................", "................",
        "................", "................", "................", "....########....",
    ]);
    let mut want = [0; 32];
    (want[0], want[8], want[7], want[15]) = (0x80, 0xFF, 1, 0x80);
    (want[16], want[24], want[23], want[31]) = (0xAA, 0x55, 0x0F, 0xF0);
    assert!(*core::hint::black_box(&T) == want);
    static FOUR: Tiles<1> = Tiles::new([Tile::four(252, Color::Red)]);
    static ONE: [[u8; 1]; 1] = [[0]];
    let mut view = View::new(Map::new(&ONE), &FOUR, SCREENS);
    view.draw(0, 0);
    // A map of one tile fills the screen with it.
    assert_eq!([0, 1, 40, 41, 998, 999].map(|i| mem::ram_read(0xC000 + i)), [252, 253, 254, 255, 252, 253]);
    view.leave();
}

c64_test::tests!(decode_tile, from_text, right_edge, places, shape_tile);
