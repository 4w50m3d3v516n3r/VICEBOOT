//! Scrolling a map, on a PAL C64 and on two NTSC ones: a picture for each step, and the colours
//! are ready before the raster beam needs them.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::log;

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

static FRAMES: mem::ZeroPage<u8> = mem::ZeroPage::new(0);
extern "C" fn count() {
    FRAMES.set(FRAMES.get().wrapping_add(1));
}

/// A picture for each step, and the beam doesn't overtake the colours.
fn in_time() {
    static TABLE: [Raster; 1] = [Raster::new(100, count)];
    let pal = kernal::is_pal();
    let lines = if pal { vic::PAL_LINES } else { vic::NTSC_LINES };
    let mut view = View::new(Map::new(&MAP), &TILES, SCREENS);
    view.draw(0, 0);
    irq::set_rasters(&TABLE);
    for dots in [1, 2, 4] {
        for (dx, dy) in [(dots, 0), (0, dots), (dots, dots), (-dots, 0), (0, -dots), (-dots, -dots)] {
            // Not at the edge of a character: it needs a picture's time to prepare the next one.
            let (mut x, mut y) = (164, 124);
            view.draw(x, y);
            vic::wait_line(200);
            FRAMES.set(0);
            let mut latest = 0;
            for _ in 0..16 {
                (x, y) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                view.scroll_to(x, y);
                let line = vic::raster_line();
                // Lines since the beam left the map.
                latest = latest.max(if line >= 248 { line - 248 } else { line + lines - 248 });
            }
            let frames = FRAMES.get();
            log!("{:?}: {} pictures, {} lines\n", (dx, dy), frames, latest);
            // What the documentation of `scroll_to` promises. 16 steps, and one picture more for
            // the beginning.
            let diagonal = dx != 0 && dy != 0;
            let all = match (pal, diagonal) {
                (true, false) => 4,
                (true, true) | (false, false) => 2,
                (false, true) => 0,
            };
            if dots <= all {
                assert!(frames <= 16, "{} pictures for 16 steps", frames);
            } else if dots == 1 {
                // NTSC diagonally: one more for each character.
                assert!(frames <= 18, "{} pictures for 16 steps", frames);
            }
            // The last row of the map is drawn from line 240 on.
            // The last row of the map is drawn from line 240 on. `latest` is a little later than
            // the last colour.
            assert!(!pal && diagonal || latest < lines - 248 + 240, "the colours come too late: {} lines", latest);
        }
    }
    irq::uninstall();
    view.leave();
}

c64_test::tests!(in_time);
