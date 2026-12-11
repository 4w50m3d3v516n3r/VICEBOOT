//! Linear framebuffer (UEFI GOP / VBE via Limine). Phase 1: pixel access + test pattern.
//! Double buffering, scaling and frame pacing come in Phase 5.

use spin::Once;

use crate::boot::FbInfo;
use testpattern::Rgb;

/// The framebuffer the kernel draws on (the first usable one Limine reported).
pub static FB: Once<Fb> = Once::new();

/// Pick the first usable framebuffer. Returns false if there is none (headless PC).
pub fn init() -> bool {
    for f in &crate::boot::info().framebuffers {
        if let Ok(fb) = Fb::new(f) {
            FB.call_once(|| fb);
            return true;
        }
    }
    false
}

/// Glyph size in pixels before scaling (font8x8).
pub const GLYPH: u32 = 8;

#[derive(Clone, Copy)]
struct Channel {
    size: u8,
    shift: u8,
}

impl Channel {
    fn encode(self, v: u8) -> u32 {
        if self.size == 0 {
            return 0;
        }
        let max = (1u32 << self.size) - 1;
        ((v as u32 * max + 127) / 255) << self.shift
    }
    fn decode(self, px: u32) -> u8 {
        if self.size == 0 {
            return 0;
        }
        let max = (1u32 << self.size) - 1;
        let v = (px >> self.shift) & max;
        ((v * 255 + max / 2) / max) as u8
    }
}

pub struct Fb {
    base: *mut u8,
    pub width: u32,
    pub height: u32,
    pub pitch: usize,
    pub bpp: u16,
    r: Channel,
    g: Channel,
    b: Channel,
}

const LIMINE_FRAMEBUFFER_RGB: u8 = 1;

// SAFETY: Fb only holds the address of the framebuffer mapping, which stays valid
// for the kernel's lifetime. Concurrent pixel writes are harmless (last one wins).
unsafe impl Send for Fb {}
unsafe impl Sync for Fb {}

impl Fb {
    pub fn new(f: &FbInfo) -> Result<Fb, &'static str> {
        if f.memory_model != LIMINE_FRAMEBUFFER_RGB {
            return Err("framebuffer memory model is not RGB");
        }
        if !matches!(f.bpp, 16 | 24 | 32) {
            return Err("unsupported framebuffer depth (need 16/24/32 bpp)");
        }
        if f.width == 0 || f.height == 0 || f.pitch < f.width * (f.bpp as u64 / 8) {
            return Err("inconsistent framebuffer geometry");
        }
        for (size, shift) in [f.red, f.green, f.blue] {
            if size == 0 || size > 16 || size as u16 + shift as u16 > f.bpp {
                return Err("invalid colour mask");
            }
        }
        Ok(Fb {
            base: f.address as *mut u8,
            width: f.width as u32,
            height: f.height as u32,
            pitch: f.pitch as usize,
            bpp: f.bpp,
            r: Channel { size: f.red.0, shift: f.red.1 },
            g: Channel { size: f.green.0, shift: f.green.1 },
            b: Channel { size: f.blue.0, shift: f.blue.1 },
        })
    }

    fn encode(&self, c: Rgb) -> u32 {
        self.r.encode(c.0) | self.g.encode(c.1) | self.b.encode(c.2)
    }

    /// Same geometry and pixel format, drawing into `base` instead (e.g. a RAM
    /// shadow buffer for the console).
    ///
    /// # Safety
    /// `base` must point to `byte_len()` writable bytes that outlive the returned Fb.
    pub unsafe fn with_base(&self, base: *mut u8) -> Fb {
        Fb { base, ..*self }
    }

    /// Bytes covered by the framebuffer (pitch × height).
    pub fn byte_len(&self) -> usize {
        self.pitch * self.height as usize
    }

    /// Move pixel rows [top+dy, height) up by `dy` and fill the freed bottom rows with `bg`.
    /// Reads the buffer: only use on RAM (a shadow buffer), never on video memory.
    pub fn scroll_up(&self, top: u32, dy: u32, bg: Rgb) {
        if dy == 0 || top + dy >= self.height {
            return;
        }
        let (src, dst) = ((top + dy) as usize * self.pitch, top as usize * self.pitch);
        let len = (self.height - top - dy) as usize * self.pitch;
        // SAFETY: both ranges lie within the buffer; ptr::copy handles the overlap.
        unsafe { core::ptr::copy(self.base.add(src), self.base.add(dst), len) };
        self.fill_rect(0, self.height - dy, self.width, dy, bg);
    }

    /// Copy pixel rows [y0, y1) from `src` (same geometry, e.g. a shadow buffer) into this buffer.
    pub fn copy_rows_from(&self, src: &Fb, y0: u32, y1: u32) {
        let y1 = y1.min(self.height);
        if y0 >= y1 {
            return;
        }
        let (off, len) = (y0 as usize * self.pitch, (y1 - y0) as usize * self.pitch);
        // SAFETY: same geometry; the ranges are inside both buffers and don't overlap.
        unsafe { core::ptr::copy_nonoverlapping(src.base.add(off), self.base.add(off), len) };
    }

    /// True if a pixel `0x00RRGGBB` is already in this framebuffer's format
    /// (32 bpp, 8-bit channels at 16/8/0: what practically every GOP gives).
    pub fn is_xrgb8888(&self) -> bool {
        self.bpp == 32
            && (self.r.size, self.r.shift, self.g.size, self.g.shift, self.b.size, self.b.shift) == (8, 16, 8, 8, 8, 0)
    }

    /// Copies the rectangle (`x`, `y`, `w`, `h`) of `src` (`0x00RRGGBB` pixels,
    /// rows of `stride`, same coordinates as the screen) to the framebuffer.
    /// XRGB8888 framebuffers get whole rows copied (fast on write-combined
    /// memory); other formats are converted pixel by pixel.
    pub fn blit_xrgb(&self, src: &[u32], stride: usize, x: u32, y: u32, w: u32, h: u32) {
        let (w, h) = (w.min(self.width.saturating_sub(x)), h.min(self.height.saturating_sub(y)));
        if w == 0 || h == 0 {
            return;
        }
        let fast = self.is_xrgb8888();
        for row in y..y + h {
            let s = &src[row as usize * stride + x as usize..][..w as usize];
            if fast {
                // SAFETY: the row segment lies inside the framebuffer (clipped above).
                unsafe { core::ptr::copy_nonoverlapping(s.as_ptr() as *const u8, self.base.add(self.offset(x, row)), w as usize * 4) };
            } else {
                for (i, &p) in s.iter().enumerate() {
                    self.put(x + i as u32, row, Rgb((p >> 16) as u8, (p >> 8) as u8, p as u8));
                }
            }
        }
    }

    /// Reads a pixel back as `0x00RRGGBB` (tests; slow on video memory).
    pub fn get_xrgb(&self, x: u32, y: u32) -> u32 {
        let c = self.get(x, y);
        (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
    }

    fn offset(&self, x: u32, y: u32) -> usize {
        y as usize * self.pitch + x as usize * (self.bpp as usize / 8)
    }

    pub fn put(&self, x: u32, y: u32, c: Rgb) {
        if x >= self.width || y >= self.height {
            return;
        }
        let px = self.encode(c);
        // SAFETY: (x, y) is inside the framebuffer that Limine mapped for us; volatile
        // because this is device memory (write-combining).
        unsafe {
            let p = self.base.add(self.offset(x, y));
            match self.bpp {
                32 => (p as *mut u32).write_volatile(px),
                24 => {
                    p.write_volatile(px as u8);
                    p.add(1).write_volatile((px >> 8) as u8);
                    p.add(2).write_volatile((px >> 16) as u8);
                }
                _ => (p as *mut u16).write_volatile(px as u16),
            }
        }
    }

    pub fn get(&self, x: u32, y: u32) -> Rgb {
        // SAFETY: see `put`.
        let px = unsafe {
            let p = self.base.add(self.offset(x, y));
            match self.bpp {
                32 => (p as *const u32).read_volatile(),
                24 => p.read_volatile() as u32 | (p.add(1).read_volatile() as u32) << 8 | (p.add(2).read_volatile() as u32) << 16,
                _ => (p as *const u16).read_volatile() as u32,
            }
        };
        Rgb(self.r.decode(px), self.g.decode(px), self.b.decode(px))
    }

    pub fn fill_rect(&self, x0: u32, y0: u32, w: u32, h: u32, c: Rgb) {
        for y in y0..(y0 + h).min(self.height) {
            for x in x0..(x0 + w).min(self.width) {
                self.put(x, y, c);
            }
        }
    }

    pub fn fill(&self, c: Rgb) {
        self.fill_rect(0, 0, self.width, self.height, c);
    }

    /// Draw one character cell (font8x8, ASCII 0x00-0x7F; others as '?') at pixel (x, y).
    pub fn draw_char(&self, x: u32, y: u32, ch: char, fg: Rgb, bg: Rgb, scale: u32) {
        // ASCII, and Latin-1 (umlauts for the German ROM instructions, ADR 0035).
        let glyph = match ch as u32 {
            c @ 0..=127 => font8x8::legacy::BASIC_LEGACY[c as usize],
            c @ 0xA0..=0xFF => font8x8::legacy::LATIN_LEGACY[(c - 0xA0) as usize],
            _ => font8x8::legacy::BASIC_LEGACY[b'?' as usize],
        };
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..GLYPH {
                let on = bits & (1 << col) != 0; // bit 0 = leftmost pixel
                let c = if on { fg } else { bg };
                self.fill_rect(x + col * scale, y + row as u32 * scale, scale, scale, c);
            }
        }
    }

    pub fn draw_test_pattern(&self) {
        for y in 0..self.height {
            for x in 0..self.width {
                self.put(x, y, testpattern::color_at(x, y, self.width, self.height));
            }
        }
    }

    /// Read back the probe points of the test pattern. Returns the number of mismatches.
    pub fn verify_test_pattern(&self) -> usize {
        let mut pts = [(0, 0, testpattern::BLACK); 512];
        let n = testpattern::sample_points(self.width, self.height, &mut pts);
        pts[..n].iter().filter(|&&(x, y, want)| !testpattern::close(self.get(x, y), want)).count()
    }
}
