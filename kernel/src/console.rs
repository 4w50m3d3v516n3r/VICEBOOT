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
    /// Scroll up when the text area is full (needs a RAM buffer: `Fb::scroll_up`
    /// reads it). Without it, the text wraps to the top (panic screen: never full).
    pub scroll: bool,
    /// Pixel rows changed since the last `take_dirty`.
    dirty: Option<(u32, u32)>,
}

/// Empty pixel rows between text lines (before scaling); the 8x8 font has no spacing.
pub const LINE_GAP: u32 = 2;

impl<'a> TextWriter<'a> {
    pub fn new(fb: &'a Fb, fg: Rgb, bg: Rgb, top: u32) -> Self {
        TextWriter { fb, scale: scale_for(fb), col: 0, row: 0, fg, bg, top, margin: 0, scroll: false, dirty: None }
    }
    fn mark(&mut self, y0: u32, y1: u32) {
        self.dirty = Some(match self.dirty {
            Some((a, b)) => (a.min(y0), b.max(y1)),
            None => (y0, y1),
        });
    }
    /// Pixel rows changed since the last call.
    pub fn take_dirty(&mut self) -> Option<(u32, u32)> {
        self.dirty.take()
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
            if self.scroll {
                self.row = self.rows() - 1;
                self.fb.scroll_up(self.top, self.cell_h(), self.bg);
            } else {
                self.row = 0;
                self.fb.fill_rect(0, self.top, self.fb.width, self.fb.height - self.top, self.bg);
            }
            self.mark(self.top, self.fb.height);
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
                self.mark(y, y + self.cell_h());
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

/// Start mirroring the kernel log to the screen (clears it). The text is drawn
/// into a RAM shadow of the screen and scrolls there; only changed rows are
/// copied to video memory (reading video memory to scroll it would be very slow).
/// Needs the heap.
pub fn enable() -> bool {
    let Some(fb) = FB.get() else { return false };
    let shadow_mem: &'static mut [u8] = alloc::vec![0u8; fb.byte_len()].leak();
    // SAFETY: the leaked buffer has exactly byte_len() bytes and lives forever.
    let shadow: &'static Fb = alloc::boxed::Box::leak(alloc::boxed::Box::new(unsafe { fb.with_base(shadow_mem.as_mut_ptr()) }));
    shadow.fill(BG);
    fb.copy_rows_from(shadow, 0, fb.height);
    let mut w = TextWriter::new(shadow, FG, BG, 0);
    w.scroll = true;
    *CONSOLE.lock() = Some(w);
    ENABLED.store(true, Ordering::SeqCst);
    true
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Stop mirroring the log to the screen (debug mode, before VICE takes it over).
pub fn disable() {
    ENABLED.store(false, Ordering::SeqCst);
}

/// Called by the kernel log. `try_lock`: a panic inside console code must not deadlock.
pub fn write_fmt(args: fmt::Arguments) {
    if !enabled() {
        return;
    }
    if let Some(mut g) = CONSOLE.try_lock() {
        if let Some(w) = g.as_mut() {
            let _ = fmt::Write::write_fmt(w, args);
            if let (Some((y0, y1)), Some(fb)) = (w.take_dirty(), FB.get()) {
                fb.copy_rows_from(w.fb, y0, y1);
            }
        }
    }
}
