//! Where is a place of the map on the screen? The VIC is the witness: a sprite with a single dot
//! collides with a single dot of the map if both are at the same place, and only then.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::wait_frames;

const CHARS: u16 = 0xE000;
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, CHARS), VideoLayout::text(0xC400, CHARS)];
/// Tile 1 has one dot: the sixth one of its fourth row.
static TILES: Tiles<2> = Tiles::new([Tile::new([0; 4], Color::White), Tile::new([1, 0, 0, 0], Color::White)]);
static MAP: [[u8; 40]; 25] = {
    let mut m = [[0; 40]; 25];
    m[6][10] = 1;
    m
};
const DOT: (u16, u16) = (10 * 16 + 5, 6 * 16 + 3);

fn prepare() {
    mem::fill(CHARS, 2048, 0);
    mem::ram_write(CHARS + 8 + 3, 0b0000_0100);
    let mut shape = [0; 63];
    shape[0] = 0x80;
    for s in SCREENS {
        s.load_sprite(Sprite::S0, CHARS + 8 * 248, &shape);
    }
    vic::SPRITE_ENABLE.write(vic::Sprites::S0);
}

fn hit(view: &View<2>, x: u16, y: u16) -> bool {
    let (x, y) = view.sprite_pos(x, y).unwrap();
    vic::set_sprite_pos(Sprite::S0, x, y);
    wait_frames(2);
    let _ = vic::SPRITE_BACKGROUND_COLLISION.read();
    wait_frames(2);
    vic::SPRITE_BACKGROUND_COLLISION.read().contains(vic::Sprites::S0)
}

fn meets_only_there(view: &View<2>) {
    let (x, y) = DOT;
    let have = [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].map(|(x, y)| hit(view, x, y));
    assert_eq!(have, [true, false, false, false, false], "{:?}", view.position());
}

fn whole_screen() {
    prepare();
    let mut view = View::new(Map::new(&MAP), &TILES, SCREENS);
    for (x, y) in [(0, 0), (37, 29), (40, 24), (DOT.0, DOT.1)] {
        view.draw(x, y);
        meets_only_there(&view);
    }
    // And after scrolling, on the other screen.
    view.draw(36, 28);
    for n in 1..=4 {
        view.scroll_to(36 + n, 28 + n);
    }
    meets_only_there(&view);
    view.leave();
}

/// The dot of the map is scrolled by `show_map`, and a dot in the panel is not.
fn with_panel() {
    prepare();
    static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(vic::FIRST_LINE + 160 - 5, tiles::show_panel)];
    let mut view = View::new(Map::new(&MAP), &TILES, SCREENS).with_panel(5);
    for s in SCREENS {
        mem::fill(s.screen() + 800, 200, 0);
        mem::ram_write(s.screen() + screen::cell(10, 22), 1);
    }
    view.draw(34, 24);
    irq::set_rasters(&TABLE);
    for x in 35..=43 {
        view.scroll_to(x, 24);
        if x == 37 || x == 43 {
            meets_only_there(&view);
            // Column 10 begins at sprite X 24 + 80, row 22 in line 51 + 176.
            let at = |x: u16| {
                vic::set_sprite_pos(Sprite::S0, x, 51 + 176 + 3 - 1);
                let _ = vic::SPRITE_BACKGROUND_COLLISION.read();
                wait_frames(2);
                let _ = vic::SPRITE_BACKGROUND_COLLISION.read();
                wait_frames(2);
                vic::SPRITE_BACKGROUND_COLLISION.read().contains(vic::Sprites::S0)
            };
            assert_eq!([108, 109, 110].map(at), [false, true, false], "the panel moves");
        }
    }
    irq::uninstall();
    vic::SPRITE_ENABLE.write(vic::Sprites::empty());
    view.leave();
}

c64_test::tests!(whole_screen, with_panel);
