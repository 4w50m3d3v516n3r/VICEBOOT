extern crate std;

use super::*;

const PAL_NORMAL: Rect = Rect { x: 104, y: 16, w: 384, h: 272 };

#[test]
fn border_modes_match_vice_canvases() {
    // VICE x64sc canvas sizes (vicii-timing.h).
    assert_eq!(canvas_size(Standard::Pal, Borders::Normal), (384, 272));
    assert_eq!(canvas_size(Standard::Pal, Borders::Full), (408, 293));
    assert_eq!(canvas_size(Standard::Pal, Borders::Debug), (504, 312));
    assert_eq!(canvas_size(Standard::Pal, Borders::None), (320, 200));
    assert_eq!(canvas_size(Standard::Ntsc, Borders::Normal), (384, 247));
    assert_eq!(canvas_size(Standard::Ntsc, Borders::Debug), (520, 263));
    assert_eq!(border_crop(Standard::Pal, Borders::Normal), PAL_NORMAL);
    for std in [Standard::Pal, Standard::Ntsc] {
        let (dw, dh) = canvas_size(std, Borders::Debug);
        let text = border_crop(std, Borders::None);
        for b in [Borders::Normal, Borders::Full, Borders::Debug, Borders::None] {
            let r = border_crop(std, b);
            assert!(r.x + r.w <= dw && r.y + r.h <= dh, "{std:?} {b:?} {r:?}");
            // Every mode contains the text window.
            assert!(r.x <= text.x && r.y <= text.y && r.x + r.w >= text.x + 320 && r.y + r.h >= text.y + 200, "{std:?} {b:?}");
        }
    }
    // The text window starts at raster line 51, 32 pixels into the normal 384-wide picture.
    assert_eq!(border_crop(Standard::Pal, Borders::None).x - PAL_NORMAL.x, 32);
    assert_eq!(border_crop(Standard::Pal, Borders::None).y, 51);
}

#[test]
fn integer_layouts_for_common_screens() {
    let cases = [
        // screen, scale, out rect
        ((1280, 800), 2, Rect { x: 256, y: 128, w: 768, h: 544 }),
        ((1920, 1080), 3, Rect { x: 384, y: 132, w: 1152, h: 816 }),
        ((1024, 768), 2, Rect { x: 128, y: 112, w: 768, h: 544 }),
        ((800, 600), 2, Rect { x: 16, y: 28, w: 768, h: 544 }),
        ((640, 480), 1, Rect { x: 128, y: 104, w: 384, h: 272 }),
        ((3840, 2160), 7, Rect { x: 576, y: 128, w: 2688, h: 1904 }),
        ((2560, 1440), 5, Rect { x: 320, y: 40, w: 1920, h: 1360 }),
    ];
    for ((sw, sh), s, out) in cases {
        let l = Layout::new(PAL_NORMAL, sw, sh, None);
        assert_eq!((l.sy, l.out), (s, out), "{sw}x{sh}");
        assert_eq!(l.src, PAL_NORMAL);
        // Every source column exactly s times, in order.
        for (ox, &sx) in l.xmap.iter().enumerate() {
            assert_eq!(sx, PAL_NORMAL.x + ox as u32 / s, "{sw}x{sh} column {ox}");
        }
    }
}

#[test]
fn small_screens_show_the_middle() {
    let l = Layout::new(PAL_NORMAL, 320, 240, None);
    assert_eq!(l.sy, 1);
    assert_eq!(l.out, Rect { x: 0, y: 0, w: 320, h: 240 });
    assert_eq!(l.src, Rect { x: 104 + 32, y: 16 + 16, w: 320, h: 240 });
}

#[test]
fn aspect_correction() {
    let pal = Some(pixel_aspect(Standard::Pal));
    let l = Layout::new(PAL_NORMAL, 1920, 1080, pal);
    assert_eq!(l.sy, 3);
    // 384 * 3 * 59/63 = 1078.86 -> 1079.
    assert_eq!(l.out, Rect { x: 420, y: 132, w: 1079, h: 816 });
    // Nearest neighbour: monotonic, every source column used, widths 2 or 3.
    let mut widths = std::vec![0u32; 384];
    for w in l.xmap.windows(2) {
        assert!(w[1] == w[0] || w[1] == w[0] + 1);
    }
    for &sx in &l.xmap {
        widths[(sx - PAL_NORMAL.x) as usize] += 1;
    }
    assert!(widths.iter().all(|&w| w == 2 || w == 3), "{widths:?}");
    // On 1280x800 the height limits: sy 2, width 384*2*59/63 = 719.2 -> 719.
    let l = Layout::new(PAL_NORMAL, 1280, 800, pal);
    assert_eq!((l.sy, l.out.w, l.out.h), (2, 719, 544));
    // NTSC pixels are narrower (3/4): a 4:3 screen fits a bigger picture.
    let ntsc = border_crop(Standard::Ntsc, Borders::Normal);
    let l = Layout::new(ntsc, 1024, 768, Some(pixel_aspect(Standard::Ntsc)));
    assert_eq!((l.sy, l.out.w, l.out.h), (3, 864, 741));
}

#[test]
fn scaled_pixels_come_from_the_right_place() {
    let (w, h, frame) = test_frame(Standard::Pal);
    for (sw, sh, aspect) in [(1280, 800, false), (1920, 1080, true), (800, 600, false), (320, 240, false)] {
        let l = Layout::new(border_crop(Standard::Pal, Borders::Normal), sw, sh, aspect.then(|| pixel_aspect(Standard::Pal)));
        let s = render_screen(&l, &frame, w as usize, sw, sh, false);
        for y in 0..sh {
            for x in 0..sw {
                let got = s[(y * sw + x) as usize];
                let inside = x >= l.out.x && x < l.out.x + l.out.w && y >= l.out.y && y < l.out.y + l.out.h;
                let want = if inside {
                    let sx = l.xmap[(x - l.out.x) as usize];
                    let sy = l.src.y + (y - l.out.y) / l.sy;
                    frame[(sy * w + sx) as usize]
                } else {
                    0
                };
                assert_eq!(got, want, "{sw}x{sh} at {x},{y}");
            }
        }
        let _ = h;
    }
}

#[test]
fn scanlines_darken_the_last_row_of_each_line() {
    let (w, _, frame) = test_frame(Standard::Pal);
    let l = Layout::new(PAL_NORMAL, 1920, 1080, None);
    let plain = render_screen(&l, &frame, w as usize, 1920, 1080, false);
    let lines = render_screen(&l, &frame, w as usize, 1920, 1080, true);
    for y in l.out.y..l.out.y + l.out.h {
        let row = |s: &[u32]| s[(y * 1920 + l.out.x) as usize..(y * 1920 + l.out.x + l.out.w) as usize].to_vec();
        let last = (y - l.out.y) % 3 == 2;
        if last {
            assert_eq!(row(&lines), row(&plain).into_iter().map(darken).collect::<std::vec::Vec<_>>(), "row {y}");
        } else {
            assert_eq!(row(&lines), row(&plain), "row {y}");
        }
    }
    // At scale 1 there is nothing to darken.
    let l = Layout::new(PAL_NORMAL, 640, 480, None);
    assert_eq!(render_screen(&l, &frame, w as usize, 640, 480, true), render_screen(&l, &frame, w as usize, 640, 480, false));
    assert_eq!(darken(0xFFFFFF), 0x7F7F7F);
    assert_eq!(darken(0x123456), 0x091A2B);
}

#[test]
fn test_frame_regions() {
    let (w, h, f) = test_frame(Standard::Pal);
    assert_eq!((w, h), (504, 312));
    let at = |x: u32, y: u32| f[(y * w + x) as usize];
    assert_eq!(at(0, 0), TEST_PALETTE[11]); // debug-only
    assert_eq!(at(90, 10), TEST_PALETTE[8]); // full-only
    assert_eq!(at(105, 17), TEST_PALETTE[14]); // normal border
    assert_eq!(at(136, 51), 0xFFFFFF); // text window grid corner
    assert_eq!(at(137, 52), TEST_PALETTE[0]); // first cell
    assert_eq!(at(136 + 9, 52), TEST_PALETTE[1]); // second cell
}
