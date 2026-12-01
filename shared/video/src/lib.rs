//! The C64 picture on a PC screen (Phase 5, ADR 0014): where it goes and how
//! big, and the scaler that puts it there.
//!
//! - **Integer scaling** by default: every C64 pixel becomes an exact s×s block,
//!   the picture is centred, the rest is black.
//! - **Pixel aspect** (optional): C64 pixels aren't square (PAL 59/63 wide per
//!   unit of height, VICE's `vicii_get_pixel_aspect`). Vertical scaling stays an
//!   integer, horizontal becomes nearest neighbour at the corrected width.
//! - **Border modes**: the crops VICE uses (`viciisc/vicii-timing.h`), as
//!   rectangles in the "debug borders" canvas, which shows everything.
//! - **Scanlines** (optional, off by default): the last output row of every
//!   C64 line at half brightness, only when each line is at least 2 rows tall.
//!
//! Pixels are `0x00RRGGBB` (`u32`) in and out; the kernel converts to the
//! framebuffer's format while copying, if it differs.
//!
//! Shared by the kernel, its host tests, and xtask (which renders the expected
//! screen to compare QEMU screenshots against, pixel for pixel).

#![no_std]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standard {
    Pal,
    Ntsc,
}

/// VICE's border modes (resource `VICIIBorderMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Borders {
    Normal,
    Full,
    Debug,
    None,
}

/// (left border, right border, first line, last line) per mode; VICE
/// `vicii-timing.h` (x64sc). `None` = only the 320×200 text window.
fn geometry(std: Standard, b: Borders) -> (u32, u32, u32, u32) {
    match (std, b) {
        (Standard::Pal, Borders::Normal) => (0x20, 0x20, 0x10, 0x11F),
        (Standard::Pal, Borders::Full) => (0x30, 0x28, 0x08, 0x12C),
        (Standard::Pal, Borders::Debug) => (0x88, 0x30, 0x00, 0x137),
        (Standard::Ntsc, Borders::Normal) => (0x20, 0x20, 0x1C, 0x112),
        (Standard::Ntsc, Borders::Full) => (0x38, 0x30, 0x16, 0x112),
        (Standard::Ntsc, Borders::Debug) => (0x88, 0x40, 0x14, 0x11A),
        (_, Borders::None) => (0, 0, 51, 250),
    }
}

/// Size of the canvas VICE renders in a border mode.
pub fn canvas_size(std: Standard, b: Borders) -> (u32, u32) {
    let (l, r, first, last) = geometry(std, b);
    (l + 320 + r, last - first + 1)
}

/// Where a border mode's picture lies in the debug-borders canvas.
pub fn border_crop(std: Standard, b: Borders) -> Rect {
    let (dl, _, dfirst, _) = geometry(std, Borders::Debug);
    let (l, _, first, _) = geometry(std, b);
    let (w, h) = canvas_size(std, b);
    Rect { x: dl - l, y: first - dfirst, w, h }
}

/// Pixel width : pixel height (VICE `vicii_get_pixel_aspect`: PAL 0.93650794 =
/// 59/63, NTSC 0.75).
pub fn pixel_aspect(std: Standard) -> (u32, u32) {
    match std {
        Standard::Pal => (59, 63),
        Standard::Ntsc => (3, 4),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Part of the source frame that is shown.
    pub src: Rect,
    /// Where it goes on the screen.
    pub out: Rect,
    /// Output rows per source row.
    pub sy: u32,
    /// Source column (absolute) for every output column.
    pub xmap: Vec<u32>,
}

impl Layout {
    /// Places `src` (a rectangle of the source frame) on a `screen_w`×`screen_h`
    /// screen. `aspect`: pixel width:height to correct for, or None for square
    /// pixels (pure integer scaling). If the screen is smaller than the
    /// picture, the middle of the picture is shown at scale 1.
    pub fn new(src: Rect, screen_w: u32, screen_h: u32, aspect: Option<(u32, u32)>) -> Layout {
        assert!(src.w > 0 && src.h > 0 && screen_w > 0 && screen_h > 0);
        let mut src = src;
        let fits = |sy: u32| -> Option<(u32, u32)> {
            let out_h = src.h * sy;
            let out_w = match aspect {
                Some((n, d)) => ((src.w as u64 * sy as u64 * n as u64 * 2 + d as u64) / (2 * d as u64)) as u32,
                None => src.w * sy,
            };
            (out_w <= screen_w && out_h <= screen_h && out_w > 0).then_some((out_w, out_h))
        };
        let mut sy = screen_h / src.h;
        let mut size = None;
        while sy > 0 {
            if let Some(s) = fits(sy) {
                size = Some(s);
                break;
            }
            sy -= 1;
        }
        let (out_w, out_h, sy) = match size {
            Some((w, h)) => (w, h, sy),
            None => {
                // Too small for even one C64 pixel per pixel: show the middle.
                let (w, h) = (src.w.min(screen_w), src.h.min(screen_h));
                src = Rect { x: src.x + (src.w - w) / 2, y: src.y + (src.h - h) / 2, w, h };
                (w, h, 1)
            }
        };
        let xmap = (0..out_w as u64).map(|ox| src.x + (((2 * ox + 1) * src.w as u64) / (2 * out_w as u64)) as u32).collect();
        Layout { src, out: Rect { x: (screen_w - out_w) / 2, y: (screen_h - out_h) / 2, w: out_w, h: out_h }, sy, xmap }
    }
}

/// Half brightness, per channel.
pub fn darken(px: u32) -> u32 {
    (px >> 1) & 0x007F_7F7F
}

/// Scales `src` (rows of `src_stride` pixels) into `dst` (rows of `dst_stride`
/// pixels, the whole screen) as `l` says. Only `l.out` is written.
pub fn scale(l: &Layout, src: &[u32], src_stride: usize, dst: &mut [u32], dst_stride: usize, scanlines: bool) {
    let (x0, w) = (l.out.x as usize, l.out.w as usize);
    for r in 0..l.src.h as usize {
        let srow = &src[(l.src.y as usize + r) * src_stride..];
        let first = (l.out.y as usize + r * l.sy as usize) * dst_stride + x0;
        {
            let line = &mut dst[first..first + w];
            for (d, &sx) in line.iter_mut().zip(l.xmap.iter()) {
                *d = srow[sx as usize];
            }
        }
        for k in 1..l.sy as usize {
            let at = first + k * dst_stride;
            dst.copy_within(first..first + w, at);
            if scanlines && k == l.sy as usize - 1 {
                for p in &mut dst[at..at + w] {
                    *p = darken(*p);
                }
            }
        }
    }
}

/// The C64 colours used by the test frame (VICE "pepto" PAL palette values).
pub const TEST_PALETTE: [u32; 16] = [
    0x000000, 0xFFFFFF, 0x68372B, 0x70A4B2, 0x6F3D86, 0x588D43, 0x352879, 0xB8C76F, 0x6F4F25, 0x433900, 0x9A6759, 0x444444, 0x6C6C6C,
    0x9AD284, 0x6C5EB5, 0x959595,
];

/// A debug-borders canvas where every part is recognisable: each border ring
/// (only visible with debug / full / normal borders) has its own colour, and the
/// 320×200 text window has a fine pattern (one-pixel grid lines, 8×8 colour
/// cells), so any scaling or cropping mistake changes pixels. Returns (w, h, pixels).
pub fn test_frame(std: Standard) -> (u32, u32, Vec<u32>) {
    let (w, h) = canvas_size(std, Borders::Debug);
    let full = border_crop(std, Borders::Full);
    let normal = border_crop(std, Borders::Normal);
    let text = border_crop(std, Borders::None);
    let inside = |r: Rect, x: u32, y: u32| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    let mut v = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let px = if inside(text, x, y) {
                let (tx, ty) = (x - text.x, y - text.y);
                if tx % 8 == 0 || ty % 8 == 0 {
                    if (tx + ty) % 2 == 0 { 0xFFFFFF } else { 0x000000 }
                } else {
                    TEST_PALETTE[((tx / 8 + ty / 8) % 16) as usize]
                }
            } else if inside(normal, x, y) {
                TEST_PALETTE[14] // light blue, the C64's border
            } else if inside(full, x, y) {
                TEST_PALETTE[8] // orange: only with full borders
            } else {
                TEST_PALETTE[11] // dark grey: only with debug borders
            };
            v[(y * w + x) as usize] = px;
        }
    }
    (w, h, v)
}

/// The whole screen as the kernel draws it: black, with the scaled picture.
pub fn render_screen(l: &Layout, src: &[u32], src_stride: usize, screen_w: u32, screen_h: u32, scanlines: bool) -> Vec<u32> {
    let mut s = vec![0u32; (screen_w * screen_h) as usize];
    scale(l, src, src_stride, &mut s, screen_w as usize, scanlines);
    s
}

#[cfg(test)]
mod tests;
