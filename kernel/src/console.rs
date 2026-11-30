//! On-screen text console (debug mode). Real PCs have no serial port, so with
//! `debug` on the kernel command line everything that goes to the kernel log is
//! also drawn on the framebuffer (SPEC §4).

use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};

use spin::Mutex;
use testpattern::Rgb;

use crate::fb::{FB, Fb, GLYPH};

pub const FG: Rgb = testpattern::CONSOLE_FG;
pub const BG: Rgb = testpattern::CONSOLE_BG;

/// 2× scaling (16×16 px cells) on screens at least 1024 px wide.
pub fn scale_for(fb: &Fb) -> u32 {
    if fb.width >= 1024 { 2 } else { 1 }
}

/// A text cursor on the framebuffer. Not locked itself; see `CONSOLE`.
pub struct TextWriter<'a> {
    pub fb: &'a Fb,
    pub scale: u32,
    pub col: u32,
    pub row: u32,
    pub fg: Rgb,
    pub bg: Rgb,
    /// First pixel row of the text area (lets the panic screen keep a title bar).
    pub top: u32,
    /// Column that a new line starts at.
    pub margin: u32,
}

/// Empty pixel rows between text lines (before scaling); the 8x8 font has no spacing.
pub const LINE_GAP: u32 = 2;

impl<'a> TextWriter<'a> {
    pub fn new(fb: &'a Fb, fg: Rgb, bg: Rgb, top: u32) -> Self {
        TextWriter { fb, scale: scale_for(fb), col: 0, row: 0, fg, bg, top, margin: 0 }
    }
    fn cell_w(&self) -> u32 {
        GLYPH * self.scale
    }
    fn cell_h(&self) -> u32 {
        (GLYPH + LINE_GAP) * self.scale
    }
    pub fn cols(&self) -> u32 {
        self.fb.width / self.cell_w()
    }
    pub fn rows(&self) -> u32 {
        (self.fb.height - self.top) / self.cell_h()
    }
    fn newline(&mut self) {
        self.col = self.margin;
        self.row += 1;
        if self.row >= self.rows() {
            // No scrollback: wrap to the top and clear (cheap, and the full log is on serial / in the log file).
            self.row = 0;
            self.fb.fill_rect(0, self.top, self.fb.width, self.fb.height - self.top, self.bg);
        }
    }
    pub fn put_char(&mut self, ch: char) {
        match ch {
            '\n' => self.newline(),
            '\r' => self.col = self.margin,
            _ => {
                if self.col >= self.cols() {
                    self.newline();
                }
                let (x, y) = (self.col * self.cell_w(), self.top + self.row * self.cell_h());
                self.fb.draw_char(x, y, ch, self.fg, self.bg, self.scale);
                // The gap rows below the glyph belong to the cell too.
                self.fb.fill_rect(x, y + GLYPH * self.scale, self.cell_w(), LINE_GAP * self.scale, self.bg);
                self.col += 1;
            }
        }
    }
}

impl fmt::Write for TextWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for ch in s.chars() {
            self.put_char(ch);
        }
        Ok(())
    }
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static CONSOLE: Mutex<Option<TextWriter<'static>>> = Mutex::new(None);

/// Start mirroring the kernel log to the screen (clears it).
pub fn enable() -> bool {
    let Some(fb) = FB.get() else { return false };
    fb.fill(BG);
    *CONSOLE.lock() = Some(TextWriter::new(fb, FG, BG, 0));
    ENABLED.store(true, Ordering::SeqCst);
    true
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Called by the kernel log. `try_lock`: a panic inside console code must not deadlock.
pub fn write_fmt(args: fmt::Arguments) {
    if !enabled() {
        return;
    }
    if let Some(mut g) = CONSOLE.try_lock() {
        if let Some(w) = g.as_mut() {
            let _ = fmt::Write::write_fmt(w, args);
        }
    }
}
