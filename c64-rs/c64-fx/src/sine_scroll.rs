//! The sine scroller (`asm/sine.s`, ADR 0069, docs/sdk/en/effects/sine.md).

use c64_mem::Region;

unsafe extern "C" {
    fn c64_fx_sine_draw(state: *mut State);
    fn c64_fx_sine_tables(area: u8);
    fn c64_fx_sine_letter(letter: *mut Letter);
    /// The zero-page address of the strip pointer the letters' code works with.
    static c64_fx_sine_zp: u8;
}

/// The columns of the band.
const COLUMNS: usize = 40;
/// The work area's pages (asm/sine.s): the least and the most height of 8 dot columns from each index at
/// +$000 and +$100 (only the routines use them), each screen code's letter code, the wave, then the letters' code.
const LO: u16 = 0x200;
const HI: u16 = 0x300;
const WAVE: u16 = 0x400;
const CODE: u16 = 0x508;

/// What `asm/sine.s` reads.
#[repr(C)]
struct State {
    strips: u16,
    stride: u8,
    font: u8,
    text: *const u8,
    spans: *mut u8,
    phase: u8,
    area: u8,
}

/// What `c64_fx_sine_letter` reads: a letter to write code for.
#[repr(C)]
struct Letter {
    glyph: [u8; 8],
    at: u16,
    wave: u16,
    zp: u8,
    /// Bit 7: only count the bytes.
    count: u8,
}

/// A line of text on a wave, dot column by dot column: the classic sine scroller of demos. Where a
/// [`Dycp`](crate::Dycp) lifts whole characters, this one gives each of the 320 columns of dots its
/// own height, so the letters bend smoothly along the wave.
///
/// The band is the DYCP's: 2 to 6 rows in which every place has a character of its own, column c the
/// codes `c × rows` to `c × rows + rows − 1`, one strip of `8 × rows` bytes per column. Dot column k
/// of screen column c stands `wave[phase + 8 × c + k]` lines low (the index wraps at 256).
///
/// How it is fast: `new` writes a little program for each letter of the text, which sets only the
/// dots the letter has (`lda (strip),y : ora #dot : sta (strip),y`, 13 cycles a dot): about 420 cycles
/// for a capital of the C64's font, whatever the wave. Where all 8 dot columns of a character stand at
/// one height it copies the character's 8 bytes instead, as the DYCP does. A picture of 40 letters
/// takes 16,000 to 27,000 cycles for a smooth wave, 37,461 when every column jumps from top to bottom
/// (measured: `fx_sine`): more than a picture has (19,656 cycles on PAL). So the scroller draws into
/// one of **two character sets** while the VIC shows the other, and [`flip`](SineScroller::flip)
/// swaps them: 25 pictures a second. The test `fx_sine` ran three smooth waves that way on PAL and
/// both NTSC machines, without a late picture.
///
/// What it needs:
/// - two **character sets for the band**, where the VIC can show them (2048 bytes each, at a multiple
///   of `$800`, in the screen's bank); the band uses their first `40 × rows` codes.
/// - a **font** in RAM that the processor can read, at a multiple of 256: 8 bytes for each screen code.
///   `mem::copy_char_rom` makes one.
/// - a **wave**: 256 heights from 0 to [`lowest`](SineScroller::lowest); [`sine`](crate::sine) makes one.
/// - a **work area** at a multiple of 256: 1,288 bytes of tables, then the letters' code, 160 to 260
///   bytes for each letter of the C64's font (the 26 capitals, space, full stop and comma: 5,411
///   bytes, measured by `fx_sine`). [`free`](SineScroller::free) tells what is left.
///
/// Keep the work area and the sets away from where the stack can grow (down from `$D000`, or the
/// program's `stack_top`): `new` checks the stack pointer of the moment only, and deeper calls later
/// would write into the tables. The RAM under the KERNAL (`mem::claim_under_kernal`) is a good place
/// for the work area.
///
/// The article *Sine scroller* in the guide explains the little programs, the measurements and the
/// mistakes worth not repeating.
///
/// ```ignore
/// # use c64::prelude::*;
/// static WAVE: [u8; 256] = fx::sine(16, 16);
/// const TEXT: [u8; 40] = screen::codes("HELLO FROM THE SINE SCROLLER, DOT BY DOT", 0);
/// mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
/// let area = mem::Region { start: 0xB000, len: 0x1000 };
/// let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 5, 0x8000, &WAVE, &TEXT, area);
/// scroller.show(0x8800, 10);
/// let mut phase = 0u8;
/// loop {
///     scroller.draw(&TEXT, phase);
///     vic::wait_line(251);
///     VideoLayout::text(0x8800, scroller.flip()).apply();
///     phase = phase.wrapping_add(2);
/// }
/// ```
pub struct SineScroller {
    state: State,
    chars: [u16; 2],
    /// For each set: each column's first byte of dots, then the byte after its last.
    spans: [[u8; 2 * COLUMNS]; 2],
    /// The set the VIC shows: 0 or 1.
    shown: u8,
    font: u16,
    area: Region,
    /// Where the next letter's code goes.
    end: u16,
}

impl SineScroller {
    /// A band of `rows` rows (2 to 6), drawn into the two character sets `chars`, with the characters
    /// of the font at `font`, the heights of `wave`, and code for each screen code in `letters` (a
    /// scroll text itself will do: each letter gets its code once). Letters that aren't there leave
    /// their column empty. Writes the tables and the code into `area`: about 22,000 cycles a letter
    /// (29 letters: 640,000, two thirds of a second; measured: `fx_sine`). Do it once, at the start.
    ///
    /// Panics if `rows` isn't 2 to 6, if a character set doesn't begin at a multiple of `$800` or both
    /// are the same, if `font` or `area` doesn't begin at a multiple of 256, if a height of the wave is
    /// below the [`lowest`](SineScroller::lowest) place, `8 × rows − 8`, if the area is too small for
    /// the letters, or if it would lie in the program or in the part of the stack in use now
    /// (`mem::check_target`).
    ///
    /// ```ignore
    /// static WAVE: [u8; 256] = fx::sine(20, 20); // 0 to 40: 6 rows
    /// let letters: [u8; 30] = screen::codes("ABCDEFGHIJKLMNOPQRSTUVWXYZ .,!", 0);
    /// let area = mem::Region { start: 0xB000, len: 0x1C00 };
    /// let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &letters, area);
    /// ```
    pub fn new(chars: [u16; 2], rows: u8, font: u16, wave: &[u8; 256], letters: &[u8], area: Region) -> SineScroller {
        assert!((2..=6).contains(&rows), "fx::SineScroller: 2 to 6 rows (40 columns of 6 rows take 240 of the 256 characters)");
        assert!(chars[0] % 0x800 == 0 && chars[1] % 0x800 == 0, "fx::SineScroller: the character sets must begin at a multiple of $800");
        assert!(chars[0] != chars[1], "fx::SineScroller: two different character sets");
        assert!(font % 256 == 0 && font >= 256, "fx::SineScroller: the font must begin at a multiple of 256 ($xx00)");
        assert!(area.start % 256 == 0 && area.start >= 256, "fx::SineScroller: the work area must begin at a multiple of 256 ($xx00)");
        assert!(area.len >= CODE, "fx::SineScroller: the work area needs 1,288 bytes of tables and the letters' code");
        c64_mem::check_target(area.start, area.len);
        let mut s = SineScroller {
            state: State { strips: chars[1], stride: 8 * rows, font: (font >> 8) as u8, text: core::ptr::null(), spans: core::ptr::null_mut(), phase: 0, area: (area.start >> 8) as u8 },
            chars,
            spans: [[0; 2 * COLUMNS]; 2],
            shown: 0,
            font,
            area,
            end: area.start + CODE,
        };
        // SAFETY: the LO and HI pages of the area, checked above.
        unsafe { core::ptr::write_bytes((area.start + LO) as *mut u8, 0, 512) };
        s.set_wave(wave);
        for &code in letters {
            s.add_letter(code);
        }
        s
    }

    /// The rows of the band.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// assert_eq!(scroller.rows(), 6);
    /// ```
    pub const fn rows(&self) -> u8 {
        self.state.stride / 8
    }

    /// The lowest place of a column of dots: `8 × rows − 8` lines below the band's top, the largest
    /// height a wave may have.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// assert_eq!(scroller.lowest(), 40); // 6 rows
    /// ```
    pub const fn lowest(&self) -> u8 {
        self.state.stride - 8
    }

    /// The bytes of the work area that are still free: after the tables and the letters' code.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// println!("{} bytes free", scroller.free());
    /// ```
    pub const fn free(&self) -> u16 {
        // In u32: an area that ends at $FFFF ends at $10000 (Region::end).
        (self.area.end() - self.end as u32) as u16
    }

    /// Another wave from now on, for example one with a different height: 56,596 cycles (measured:
    /// `fx_sine`), not for every picture. To make a wave travel, change `phase` in
    /// [`draw`](SineScroller::draw) instead.
    ///
    /// Panics if a height is below the [`lowest`](SineScroller::lowest) place.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// static FLAT: [u8; 256] = fx::sine(20, 4);
    /// scroller.set_wave(&FLAT);
    /// ```
    pub fn set_wave(&mut self, wave: &[u8; 256]) {
        let lowest = self.lowest();
        assert!(wave.iter().all(|&h| h <= lowest), "fx::SineScroller: a height of the wave is below the lowest place, 8 × rows − 8");
        let w = (self.area.start + WAVE) as *mut u8;
        // SAFETY: the area's WAVE page and the 8 bytes after it, checked by `new`; then the MIN and MAX
        // pages, which c64_fx_sine_tables fills from them.
        unsafe {
            core::ptr::copy_nonoverlapping(wave.as_ptr(), w, 256);
            core::ptr::copy_nonoverlapping(wave.as_ptr(), w.add(256), 8);
            c64_fx_sine_tables(self.state.area);
        }
    }

    /// Writes the code of the letter with screen code `code`, once (`c64_fx_sine_letter`).
    fn add_letter(&mut self, code: u8) {
        let a = self.area.start;
        let hi = (a + HI + code as u16) as *mut u8;
        // SAFETY: the HI page of the area, checked by `new`.
        if unsafe { hi.read() } != 0 {
            return;
        }
        // SAFETY: the symbol's value, set by the assembler.
        let zp = unsafe { core::ptr::addr_of!(c64_fx_sine_zp).read() };
        let mut letter = Letter { glyph: [0; 8], at: self.end, wave: a + WAVE, zp, count: 0x80 };
        for (r, g) in letter.glyph.iter_mut().enumerate() {
            // SAFETY: the font, 8 bytes for each of the 256 codes.
            *g = unsafe { ((self.font + 8 * code as u16 + r as u16) as *const u8).read() };
        }
        // SAFETY: counting only, it writes nothing but `letter.at`.
        unsafe { c64_fx_sine_letter(&mut letter) };
        // The area under the KERNAL ends at $FFFA: a letter's code that would go on past $FFFF counts on
        // from $0000, which `letter.at < self.end` shows.
        let len = letter.at.wrapping_sub(self.end);
        assert!(letter.at >= self.end && len <= self.free(), "fx::SineScroller: the work area is too small for the letters (about 200 bytes each)");
        (letter.at, letter.count) = (self.end, 0);
        // SAFETY: `len` bytes from `self.end`, inside the area (checked above).
        unsafe { c64_fx_sine_letter(&mut letter) };
        // SAFETY: the LO and HI pages.
        unsafe {
            ((a + LO + code as u16) as *mut u8).write(self.end as u8);
            hi.write((self.end >> 8) as u8);
        }
        self.end = letter.at;
    }

    /// Clears both character sets and writes the band's codes into rows `row` to `row + rows − 1` of
    /// the screen at `screen`. The colours of the band's places are yours (colour RAM). Show the
    /// set [`shown`](SineScroller::shown) returns.
    ///
    /// Panics if the band would end below row 24, or if a character set or the screen's rows would lie
    /// in the program or its stack (`mem::check_target`).
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// scroller.show(0x8800, 8); // rows 8 to 13
    /// VideoLayout::text(0x8800, scroller.shown()).apply();
    /// ```
    pub fn show(&mut self, screen: u16, row: u8) {
        let rows = self.rows();
        assert!(row as u16 + rows as u16 <= 25, "fx::SineScroller::show: the band must end in row 24 at most");
        let len = COLUMNS as u16 * self.state.stride as u16;
        for set in self.chars {
            c64_mem::check_target(set, len);
        }
        c64_mem::check_target(screen + 40 * row as u16, 40 * rows as u16);
        // SAFETY: checked above: none lies in the program or its stack.
        unsafe {
            for set in self.chars {
                core::ptr::write_bytes(set as *mut u8, 0, len as usize);
            }
            for r in 0..rows {
                let line = (screen + 40 * (row + r) as u16) as *mut u8;
                for c in 0..COLUMNS as u8 {
                    line.add(c as usize).write_volatile(c * rows + r);
                }
            }
        }
        self.spans = [[0; 2 * COLUMNS]; 2];
    }

    /// Draws the 40 characters of `text` (screen codes) into the set the VIC doesn't show, each dot
    /// column at its height: dot column k of column c at `wave[phase + 8 × c + k]`.
    ///
    /// For text that scrolls sideways with the fine scrolling (`vic::set_scroll_x(s)`, the text `s`
    /// dots to the right), the wave stands still on the screen with `phase = p + s`.
    ///
    /// 16,000 to 27,000 cycles for a smooth wave (see [`SineScroller`]); then [`flip`](SineScroller::flip)
    /// below the band. Not from an interrupt while the main program draws: the routine writes into its
    /// own code.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// let text = screen::codes("     HELLO, WORLD OF THE C64!           ", 0);
    /// scroller.draw(&text, 0);
    /// ```
    pub fn draw(&mut self, text: &[u8; COLUMNS], phase: u8) {
        let hidden = (self.shown ^ 1) as usize;
        self.state.strips = self.chars[hidden];
        self.state.text = text.as_ptr();
        self.state.spans = self.spans[hidden].as_mut_ptr();
        self.state.phase = phase;
        // SAFETY: the state lays out what asm/sine.s reads; the work area holds the tables and code
        // `new` wrote (heights at most `lowest`), so the routine writes only into the hidden set's strips.
        unsafe { c64_fx_sine_draw(&mut self.state) }
    }

    /// The character set the VIC shows now.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// assert_eq!(scroller.shown(), 0xA000); // the first set, until the first flip
    /// ```
    pub const fn shown(&self) -> u16 {
        self.chars[self.shown as usize]
    }

    /// The set last drawn is to be shown from now on: returns its address, for the VIC's `$D018`
    /// (`VideoLayout::text(screen, set).apply()`, or a raster split). Swap between two pictures, when
    /// the beam is below the band, so that no picture shows half of each.
    ///
    /// ```ignore
    /// # static WAVE: [u8; 256] = [0; 256];
    /// # let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
    /// vic::wait_line(251);
    /// VideoLayout::text(0x8800, scroller.flip()).apply();
    /// ```
    pub fn flip(&mut self) -> u16 {
        self.shown ^= 1;
        self.shown()
    }
}
