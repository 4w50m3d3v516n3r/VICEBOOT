//! The readable panic screen (SPEC Phase 2). Draws directly on the
//! framebuffer, without taking any lock, so it works from any context.

use core::fmt::Write;
use core::panic::PanicInfo;

use testpattern::Rgb;

use crate::console::TextWriter;
use crate::fb::{FB, GLYPH};

pub const BG: Rgb = Rgb(0x27, 0x24, 0xC4); // C64 blue
pub const FG: Rgb = Rgb(0xFF, 0xFF, 0xFF);
pub const TITLE_BG: Rgb = Rgb(0x96, 0x28, 0x2E); // C64 red
pub const TITLE: &str = "VICEBOOT KERNEL PANIC";

fn title_height(scale: u32) -> u32 {
    GLYPH * scale * 3
}

pub fn show(info: &PanicInfo) {
    let Some(fb) = FB.get() else { return };
    let scale = crate::console::scale_for(fb);
    let th = title_height(scale);
    fb.fill(BG);
    fb.fill_rect(0, 0, fb.width, th, TITLE_BG);
    let mut t = TextWriter::new(fb, FG, TITLE_BG, GLYPH * scale);
    t.col = 1;
    let _ = t.write_str(TITLE);

    let mut w = TextWriter::new(fb, FG, BG, th + GLYPH * scale);
    w.margin = 1;
    w.col = 1;
    let _ = writeln!(w, "{}", info.message());
    if let Some(loc) = info.location() {
        let _ = writeln!(w, "\n at {}:{}:{}", loc.file(), loc.line(), loc.column());
    }
    let _ = writeln!(w, "\nThe system is halted. The same text is on the serial port (COM1).");
}

/// Check that the panic screen is really on the framebuffer: the title bar has
/// both text pixels and title background, and the body has the body colour.
/// Used by expected-panic tests.
pub fn verify_drawn() -> bool {
    verify_drawn_title(TITLE)
}

/// The same check for any screen in this style with the title `title`
/// (also `vicerun`'s error screen).
pub fn verify_drawn_title(title: &str) -> bool {
    let Some(fb) = FB.get() else { return false };
    let scale = crate::console::scale_for(fb);
    let (mut text, mut bar) = (0u32, 0u32);
    let row_y = GLYPH * scale;
    for y in row_y..row_y + GLYPH * scale {
        for x in 0..(title.len() as u32 + 2) * GLYPH * scale {
            let c = fb.get(x, y);
            if testpattern::close(c, FG) {
                text += 1;
            } else if testpattern::close(c, TITLE_BG) {
                bar += 1;
            }
        }
    }
    let body_ok = testpattern::close(fb.get(fb.width - 2, fb.height - 2), BG);
    text > 100 && bar > 100 && body_ok
}
