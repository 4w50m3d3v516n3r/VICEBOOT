//! The VICEBOOT framebuffer test pattern, defined once for the kernel (which
//! draws it) and the test harness (which checks screenshots against it).
//!
//! Layout for a `w`×`h` framebuffer (resolution independent):
//! - a white frame `FRAME` pixels wide around the edge (catches wrong width/height),
//! - top 3/4: 16 vertical bars in the C64 palette (catches wrong channel order/masks),
//! - bottom 1/4: a black/white checkerboard of `CHECK`-pixel squares (catches pitch/stride bugs,
//!   which skew the squares).
//!
//! `sample_points` lists the pixels to compare. They sit at least 3 pixels from
//! any colour edge, so off-by-one rounding can't flip a result.

#![no_std]

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// C64 palette, VICE 3.10 `data/C64/colodore.vpl` (colour index 0–15).
pub const C64_PALETTE: [Rgb; 16] = [
    Rgb(0x00, 0x00, 0x00), // black
    Rgb(0xFF, 0xFF, 0xFF), // white
    Rgb(0x96, 0x28, 0x2E), // red
    Rgb(0x5B, 0xD6, 0xCE), // cyan
    Rgb(0x9F, 0x2D, 0xAD), // purple
    Rgb(0x41, 0xB9, 0x36), // green
    Rgb(0x27, 0x24, 0xC4), // blue
    Rgb(0xEF, 0xF3, 0x47), // yellow
    Rgb(0x9F, 0x48, 0x15), // orange
    Rgb(0x5E, 0x35, 0x00), // brown
    Rgb(0xDA, 0x5F, 0x66), // light red
    Rgb(0x47, 0x47, 0x47), // dark grey
    Rgb(0x78, 0x78, 0x78), // grey
    Rgb(0x91, 0xFF, 0x84), // light green
    Rgb(0x68, 0x64, 0xFF), // light blue
    Rgb(0xAE, 0xAE, 0xAE), // light grey
];

pub const WHITE: Rgb = Rgb(0xFF, 0xFF, 0xFF);
pub const BLACK: Rgb = Rgb(0x00, 0x00, 0x00);
pub const FRAME: u32 = 4;
pub const CHECK: u32 = 16;

/// Smallest framebuffer the pattern (and its sample points) is defined for.
pub const MIN_W: u32 = 320;
pub const MIN_H: u32 = 200;

fn bars_end(h: u32) -> u32 {
    h * 3 / 4
}

/// Colour of pixel (x, y) in a w×h pattern.
pub fn color_at(x: u32, y: u32, w: u32, h: u32) -> Rgb {
    if x < FRAME || y < FRAME || x >= w - FRAME || y >= h - FRAME {
        return WHITE;
    }
    if y < bars_end(h) {
        let i = (x as u64 * 16 / w as u64) as usize;
        C64_PALETTE[i]
    } else if ((x / CHECK) + (y / CHECK)) % 2 == 0 {
        BLACK
    } else {
        WHITE
    }
}

/// Fixed set of probe points for w×h; each returns its expected colour.
/// Returns how many points were written into `out`.
pub fn sample_points(w: u32, h: u32, out: &mut [(u32, u32, Rgb)]) -> usize {
    let mut n = 0;
    let mut push = |x: u32, y: u32| {
        if n < out.len() {
            out[n] = (x, y, color_at(x, y, w, h));
            n += 1;
        }
    };
    // Frame: middle of each edge, 1 px in.
    push(1, h / 2);
    push(w - 2, h / 2);
    push(w / 2, 1);
    push(w / 2, h - 2);
    // Bars: centre of every bar at three heights.
    let be = bars_end(h);
    for i in 0..16u64 {
        let x = (((2 * i + 1) * w as u64) / 32) as u32;
        for y in [be / 6, be / 2, be * 5 / 6] {
            push(x, y);
        }
    }
    // Checkerboard: centres of whole squares, inside the frame, below the bars.
    let first_row = be.div_ceil(CHECK) + 1;
    let last_row = (h - FRAME) / CHECK - 1;
    let last_col = (w - FRAME) / CHECK - 1;
    let mut row = first_row;
    while row <= last_row {
        let mut col = 1;
        while col <= last_col {
            push(col * CHECK + CHECK / 2, row * CHECK + CHECK / 2);
            col += 7;
        }
        row += 2;
    }
    n
}

/// Colours of the kernel's on-screen log (debug mode), C64 light grey on black.
pub const CONSOLE_FG: Rgb = Rgb(0xAE, 0xAE, 0xAE);
pub const CONSOLE_BG: Rgb = Rgb(0x00, 0x00, 0x00);

/// Max per-channel difference accepted (covers 16-bpp quantisation).
pub const TOLERANCE: u8 = 8;

pub fn close(a: Rgb, b: Rgb) -> bool {
    a.0.abs_diff(b.0) <= TOLERANCE && a.1.abs_diff(b.1) <= TOLERANCE && a.2.abs_diff(b.2) <= TOLERANCE
}

// ---------------------------------------------------------------- selftest module

/// Path of the selftest module on the boot filesystem, and the string Limine passes with it.
pub const SELFTEST_MODULE_PATH: &str = "/boot/selftest.bin";
pub const SELFTEST_MODULE_STRING: &str = "viceboot-selftest";
/// Deliberately not a multiple of the page size, so a rounded-up length shows.
pub const SELFTEST_MODULE_LEN: usize = 65_537;

/// Content byte `i` of the selftest module (xorshift-ish, no long runs of equal bytes).
pub fn selftest_byte(i: usize) -> u8 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B1) ^ 0xA5A5_5A5A;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x as u8
}

// ---------------------------------------------------------------- ramdisk fixture

/// Files xtask puts under `/selftest/` in every ramdisk (Phase 4a), and the kernel
/// test reads back: edge cases of the archive format (empty, exactly one block,
/// odd size, multi-page, a path longer than ustar's 100-byte name field).
pub const RAMDISK_FIXTURE: &[(&str, usize)] = &[
    ("selftest/empty", 0),
    ("selftest/one-block", 512),
    ("selftest/odd", 1234),
    ("selftest/big.bin", 300_001),
    ("selftest/sub/dir/deep.txt", 77),
    (
        "selftest/a-directory-name-that-is-quite-long-on-purpose/another-long-directory-name-for-the-prefix-field/file-with-a-long-name.bin",
        4096,
    ),
];

/// Byte `i` of fixture file number `file` (index into `RAMDISK_FIXTURE`).
pub fn ramdisk_fixture_byte(file: usize, i: usize) -> u8 {
    selftest_byte(i.wrapping_add(file.wrapping_mul(0x1_0001)))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn sample_points_are_away_from_edges() {
        for (w, h) in [(320, 200), (640, 480), (800, 600), (1024, 768), (1280, 800), (1920, 1080), (3840, 2160)] {
            let mut pts = [(0, 0, BLACK); 512];
            let n = sample_points(w, h, &mut pts);
            assert!(n > 40, "{w}x{h}: only {n} points");
            for &(x, y, c) in &pts[..n] {
                assert!(x < w && y < h);
                // Neighbourhood that must have the same colour: ±3 px in both directions for
                // interior points. Frame points are 1 px from the edge of a 4 px frame, so
                // across the edge only ±1 px is checked, along it ±3 px.
                let vertical_edge = x == 1 || x == w - 2;
                let horizontal_edge = y == 1 || y == h - 2;
                let rx: i32 = if vertical_edge { 1 } else { 3 };
                let ry: i32 = if horizontal_edge { 1 } else { 3 };
                for dy in -ry..=ry {
                    for dx in -rx..=rx {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        assert_eq!(color_at(nx as u32, ny as u32, w, h), c, "{w}x{h} point ({x},{y}) near ({nx},{ny})");
                    }
                }
            }
        }
    }

    #[test]
    fn bars_cover_all_16_colours() {
        let mut seen = [false; 16];
        for x in 0..1024 {
            let c = color_at(x, 300, 1024, 768);
            if let Some(i) = C64_PALETTE.iter().position(|&p| p == c) {
                seen[i] = true;
            }
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn selftest_bytes_vary() {
        let distinct = (0..256).map(selftest_byte).collect::<std::collections::BTreeSet<_>>().len();
        assert!(distinct > 150);
    }
}
