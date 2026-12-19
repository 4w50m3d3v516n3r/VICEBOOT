//! Tech-tech: every line of a logo at its own place to the side (`asm/techtech.s`,
//! `docs/sdk/en/effects/techtech.md`, ADR 0070).

use c64_irq::Raster;
use c64_mem as mem;
use c64_sys::vic;

unsafe extern "C" {
    safe fn c64_fx_techtech();
    static mut c64_fx_techtech_tables: [u8; 512];
    static mut c64_fx_techtech_sel: u8;
    static mut c64_fx_techtech_shown: u8;
    static mut c64_fx_techtech_late: u8;
    static c64_fx_techtech_first: u8;
    static c64_fx_techtech_limit: u8;
    static mut c64_fx_techtech_look: [u8; 128];
    fn c64_fx_techtech_fill(places: *const u8, count: u8, reach: u8) -> u8;
}

/// The interrupt comes 13 lines before the band: the routine checks its tables and waits with the
/// timer, as `copper::wave` does (11 lines were too few for it on PAL).
const TECH_LEAD: u8 = 13;

/// The most lines of a band: the tables have 128 places, and the routine puts the old values of the
/// registers behind the band, twice.
///
/// ```ignore
/// # use c64::prelude::*;
/// static LIST: Copper<1> = Copper::new([fx::tech_tech(60, fx::TECH_TECH_LINES)]); // lines 60 to 179
/// ```
pub const TECH_TECH_LINES: u8 = 120;

/// Dots of room left and right of a row of the logo, while the character sets are built: the most a set
/// moves it.
const ROOM: usize = 56;

/// An entry for a tech-tech band of `lines` lines from `line` on: in each of its lines the VIC shows
/// the logo of [`TechTech`] at the place that [`TechTech::set`] gave this line. Below the band
/// everything is as before.
///
/// `line` is 16 to 250, `lines` 1 to [`TECH_TECH_LINES`], and the band ends in line 250 at the latest.
/// It needs [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` starts it). It
/// costs the main program's time from line `line - 13` to the end of the band. Pictures in which the
/// band began late (another interrupt held it up) or lost a line are counted by [`tech_tech_late`].
/// One band at a time: the line tables are the entry's.
///
/// Sprites take cycles in the band's lines that it needs. Keep them out of the band and the two lines
/// before it; one sprite in the band does no harm, except, on PAL, sprite 5, 6 or 7 in a bad line right
/// before it (measured in the test `fx_techtech_band`).
///
/// The test `fx_techtech_band` ran bands at the top, at the bottom, of 120 lines, and beginning in a
/// bad line, on PAL and both NTSC machines: no picture late.
///
/// Panics (in a `const`: doesn't compile) if `line` isn't 16 to 250, `lines` isn't 1 to
/// [`TECH_TECH_LINES`], or the band goes past line 250.
///
/// The article *Tech-tech* in the guide explains the routine, 22 cycles a line, and its timing.
///
/// ```ignore
/// # use c64::prelude::*;
/// // A logo of 6 rows from row 8 on: lines 115 to 162.
/// static LIST: Copper<1> = Copper::new([fx::tech_tech(51 + 8 * 8, 48)]);
/// LIST.start();
/// ```
pub const fn tech_tech(line: u16, lines: u8) -> Raster {
    assert!(line >= 16 && line <= 250, "fx::tech_tech: the band begins in line 16 to 250");
    assert!(lines >= 1 && lines <= TECH_TECH_LINES, "fx::tech_tech: a band has 1 to 120 lines");
    assert!(line + lines as u16 <= 251, "fx::tech_tech: the band ends with the screen, at line 250");
    // SAFETY: c64_fx_techtech is a direct routine (asm/techtech.s): it waits with c64_beam_wait, reads
    // its argument at (c64_irq_cur) + 4, works up to the line after the band (or the one after that)
    // and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(line, TECH_LEAD, c64_fx_techtech, [lines, 0], lines + 1) }
}

/// How many pictures [`tech_tech`] began too late since the start (another interrupt held it up), or
/// in which a line came too late (sprites); counts on from 255 to 0.
///
/// ```ignore
/// # use c64::prelude::*;
/// if fx::tech_tech_late() > 0 {
///     vic::BORDER.write(Color::Red);
/// }
/// ```
pub fn tech_tech_late() -> u8 {
    // SAFETY: a byte that only the interrupt writes; reading it is atomic.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_techtech_late) }
}

/// A logo in character sets of its own, one for each 8 dots that it can move: the tech-tech of
/// [`tech_tech`].
///
/// Each line of the VIC's picture takes its dots from the character set that `$D018` names at that
/// moment, while the characters' codes come from the screen once in 8 lines. So the entry changes the
/// character set in every line, and with it the place of that line of the logo by 8 dots, and the fine
/// scrolling (`$D016`) for the 0 to 7 dots in between. With 8 sets a line can move by 0 to 63 dots.
///
/// The sets hold the same logo, each one 8 dots further right; the screen shows it through codes of
/// its own: [`show`](TechTech::show) writes both. [`set`](TechTech::set) gives each line its place.
/// Until the first `set` the entry leaves the band alone, and for a picture or two after that and after a
/// change of the vertical scrolling: `set` marks the bad lines where the entry saw them in the picture
/// before, and the entry shows only what was marked for its own.
///
/// Memory: the 1 to 8 character sets (2 KB each) and the screen, all in one bank of the VIC; the
/// logo takes the first `8 × (1 + characters)` bytes of each set. Time: [`show`](TechTech::show) once,
/// [`set`](TechTech::set) once a picture, and the entry from 13 lines before the band to its end. The
/// article *Tech-tech* in the guide explains it.
///
/// ```ignore
/// # use c64::prelude::*;
/// # static FONT: [u8; 16] = [0; 16];
/// # static LOGO: [u8; 48] = [1; 48];
/// static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 16)]);
/// let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
/// tech.show(&FONT, &LOGO, 24, 8, 5);
/// LIST.start();
/// tech.set(&[0, 2, 4, 6, 8, 10, 12, 14, 15, 13, 11, 9, 7, 5, 3, 1]);
/// ```
pub struct TechTech {
    /// `$D018` for each set.
    sets: [u8; 8],
    /// How many there are.
    count: u8,
    /// The screen.
    screen: u16,
    /// `$D016` without its fine scrolling.
    base: u8,
}

impl TechTech {
    /// A tech-tech whose sets of characters are at `sets` (1 to 8 of them, each at a multiple of $800)
    /// and whose screen is at `screen`. All must be in one bank of the VIC, and not at $1000-$1FFF or
    /// $9000-$9FFF, where it sees its own characters.
    ///
    /// The screen may begin in a set's second half, if the logo leaves it free ([`show`](TechTech::show)
    /// checks it): so 8 sets and the screen fit into the 16 KB of a bank. More sets give more room to
    /// move ([`reach`](TechTech::reach), 8 dots each) and take 2 KB each. `new` writes nothing yet.
    ///
    /// Panics if there are no sets or more than 8, if the screen isn't at a multiple of $400 or a set
    /// at a multiple of $800, if one lies at $1000-$1FFF or $9000-$9FFF, if a set is in another bank
    /// than the screen, or if two sets are the same.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let tech = fx::TechTech::new(&[0x8000, 0x8800, 0xA000, 0xA800], 0x8400);
    /// assert_eq!(tech.reach(), 32);
    /// ```
    pub fn new(sets: &[u16], screen: u16) -> TechTech {
        let count = sets.len();
        assert!(count >= 1 && count <= 8, "fx::TechTech::new: 1 to 8 character sets");
        // The VIC's rules (as VideoLayout::text's, without its code): $1000-$1FFF and $9000-$9FFF hold the
        // built-in characters for it.
        assert!(screen & 0x3FF == 0 && screen & 0x7000 != 0x1000, "fx::TechTech::new: the screen at a multiple of $400, not at $1000-$1FFF or $9000-$9FFF");
        let mut tech = TechTech { sets: [0; 8], count: count as u8, screen, base: 0 };
        for i in 0..count {
            let set = sets[i];
            assert!(set & 0x7FF == 0 && set & 0x7000 != 0x1000 && set >> 14 == screen >> 14, "fx::TechTech::new: each set at a multiple of $800, in the screen's 16 KB, not at $1000-$1FFF or $9000-$9FFF");
            let p = (screen >> 6) as u8 & 0xF0 | (set >> 10) as u8 & 0x0E;
            for j in 0..i {
                assert!(tech.sets[j] != p, "fx::TechTech::new: each set at its own address");
            }
            tech.sets[i] = p;
        }
        tech
    }

    /// The places a line can have: 0 to `reach() - 1` dots to the right, 8 for each set.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
    /// assert_eq!(tech.reach(), 16);
    /// ```
    pub const fn reach(&self) -> u8 {
        self.count * 8
    }

    /// Writes the logo into the sets and its codes into rows `row` and on of the screen, from column
    /// `column` on, and puts all lines at place 0.
    ///
    /// The logo is `logo`, codes of `font` (8 bytes each) in rows of `width`. A row of the screen gets
    /// `width + sets - 1` codes of its own, the other columns the code 0, an empty character. So the logo
    /// has `rows × (width + sets - 1)` characters, 255 at most: with 8 sets, 6 rows of 35 or 8 rows of
    /// 24. In the sets these take the first `8 × (1 + characters)` bytes.
    ///
    /// The colours are the colour RAM's: write it yourself. The fine scrolling of the band is added to
    /// `$D016` as it is now: switch 38 columns and multicolour on or off first.
    ///
    /// It writes the sets with `mem::ram_copy_in`, also under the chips and the KERNAL (interrupts
    /// wait during each copy): 271,745 cycles for 8 sets of a logo of 4 rows of 24 (measured:
    /// `fx_techtech`).
    /// Call it once, not in every picture.
    ///
    /// Panics if the logo doesn't fit, a code of it isn't in `font`, the screen lies in the part of a
    /// set that the logo uses, or something would lie in the program.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # static FONT: [u8; 16] = [0; 16];
    /// let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
    /// // Two rows of 3: a 3 × 2 block of the font's character 1.
    /// tech.show(&FONT, &[1, 1, 1, 1, 1, 1], 3, 10, 0);
    /// ```
    pub fn show(&mut self, font: &[u8], logo: &[u8], width: u8, row: u8, column: u8) {
        assert!(width >= 1 && width <= 40, "fx::TechTech::show: the logo is 1 to 40 characters wide");
        let rows = (logo.len() / width as usize) as u8;
        assert!(rows >= 1 && logo.len() == rows as usize * width as usize, "fx::TechTech::show: the logo has whole rows of `width` codes");
        let span = width + self.count - 1;
        assert!(column as u16 + span as u16 <= 40, "fx::TechTech::show: the logo and its room to move must end in column 39");
        assert!(row as u16 + rows as u16 <= 25, "fx::TechTech::show: the logo must end in row 24");
        assert!(rows as u16 * span as u16 <= 255, "fx::TechTech::show: the logo needs more than 255 characters");
        // The last byte the logo uses in a set; at $F800 that is $FFFF at most.
        let last = 8 * (1 + rows as u16 * span as u16) - 1;
        for &p in &self.sets[..self.count as usize] {
            let set = self.set_address(p);
            assert!(self.screen + 1000 <= set || set + last < self.screen, "fx::TechTech::show: the screen lies in the logo's part of a set");
        }
        let glyphs = font.len() / 8;
        for &code in logo {
            assert!((code as usize) < glyphs, "fx::TechTech::show: a code of the logo isn't in the font");
        }
        // A row of the logo, with room on both sides: set k takes its bytes from ROOM - 8k on.
        let mut buf = [0u8; ROOM + 40 * 8 + ROOM];
        let mut line = [0u8; 40];
        let bytes = 8 * span as usize;
        let mut code = 1;
        for r in 0..rows {
            // SAFETY: the codes are in the font (checked above), the logo has `rows` rows of `width` codes,
            // and a row fits into the buffer and the line: width <= 40, column + span <= 40.
            unsafe {
                let from = logo.as_ptr().add(r as usize * width as usize);
                for c in 0..width as usize {
                    let glyph = font.as_ptr().add(8 * *from.add(c) as usize);
                    core::ptr::copy_nonoverlapping(glyph, buf.as_mut_ptr().add(ROOM + 8 * c), 8);
                }
                let first = 8 * code as u16;
                for k in 0..self.count as usize {
                    let row = core::slice::from_raw_parts(buf.as_ptr().add(ROOM - 8 * k), bytes);
                    mem::ram_copy_in(self.set_address(self.sets[k]) + first, row);
                }
                let at = line.as_mut_ptr().add(column as usize);
                for c in 0..span as usize {
                    *at.add(c) = code;
                    code = code.wrapping_add(1); // 256 after the last of 255
                }
            }
            mem::ram_copy_in(self.screen + 40 * (row + r) as u16, &line);
        }
        for &p in &self.sets[..self.count as usize] {
            mem::ram_copy_in(self.set_address(p), &[0; 8]);
        }
        // 38 or 40 columns, multicolour and bit 5; bits 6 and 7 read as 1 and mean nothing.
        self.base = vic::CONTROL2.read().bits() & 0x38;
        // The values of each place, for `set` (asm/techtech.s).
        // SAFETY: plain bytes, read only by c64_fx_techtech_fill, which runs in `set`.
        unsafe {
            let look = &mut *(&raw mut c64_fx_techtech_look);
            for p in 0..64 {
                look[p] = self.base | p as u8 & 7;
                look[64 + p] = self.sets[p >> 3 & 7];
            }
        }
        // Both buffers at place 0, with a tag that fits no band: until the first `set` the routine leaves
        // the band alone.
        // SAFETY: plain bytes, and the routine only reads the buffer it took.
        unsafe {
            let t = &raw mut c64_fx_techtech_tables as *mut u8;
            for b in 0..2 {
                core::ptr::write_bytes(t.add(256 * b), self.base, 128);
                core::ptr::write_bytes(t.add(256 * b + 128), self.sets[0], 128);
                t.add(256 * b + 127).write(0);
                t.add(256 * b + 255).write(0);
            }
        }
    }

    /// The address of a set, from its value for `$D018`.
    fn set_address(&self, p: u8) -> u16 {
        (self.screen & 0xC000) | (p as u16 & 0x0E) << 10
    }

    /// Gives the lines of the band their places for the next picture: line `i` moves `places[i]` dots to
    /// the right, 0 to [`reach`](TechTech::reach) − 1.
    ///
    /// Waits until the band has begun with the places of the last call: once a picture. The entry
    /// [`tech_tech`] must run, or the second call waits forever: [`ready`](TechTech::ready) says
    /// whether it would wait. `places` has as many entries as the band has lines; with fewer, the lines
    /// below keep places of earlier pictures. Besides the wait, 1,907 cycles for 48 places and 4,269
    /// for 120 (measured: `fx_techtech`).
    ///
    /// Panics if there are more than [`TECH_TECH_LINES`] places, or one is too far.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
    /// let mut places = [0u8; 48];
    /// fx::sample(&fx::sine(7, 7), 0, 4, &mut places); // 0 to 14 dots
    /// tech.set(&places);
    /// ```
    pub fn set(&mut self, places: &[u8]) {
        assert!(places.len() <= TECH_TECH_LINES as usize, "fx::TechTech::set: 120 places at most");
        while !self.ready() {}
        // SAFETY: the buffer the routine doesn't read: it took the other one, and takes this one only
        // when `c64_fx_techtech_sel` names it, after the loop.
        unsafe {
            let sel = core::ptr::read_volatile(&raw const c64_fx_techtech_sel) ^ 1;
            let t = (&raw mut c64_fx_techtech_tables as *mut u8).add(256 * sel as usize);
            if !places.is_empty() {
                let far = c64_fx_techtech_fill(places.as_ptr(), places.len() as u8, self.reach());
                assert!(far == 0, "fx::TechTech::set: a place beyond reach()");
            }
            // Bit 6 for the bad lines, where the routine saw them in the last picture, and the two values
            // as the tag that it checks (asm/techtech.s).
            let first = core::ptr::read_volatile(&raw const c64_fx_techtech_first);
            let limit = core::ptr::read_volatile(&raw const c64_fx_techtech_limit);
            let mut i = first;
            while i < places.len() as u8 && i < limit {
                *t.add(i as usize) |= 0x40;
                i += 8;
            }
            t.add(127).write(first);
            t.add(255).write(limit);
            core::ptr::write_volatile(&raw mut c64_fx_techtech_sel, sel);
        }
    }

    /// Whether [`set`](TechTech::set) can go on at once: the band has begun with the places of the last
    /// call.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
    /// if tech.ready() {
    ///     tech.set(&[3; 48]);
    /// }
    /// ```
    pub fn ready(&self) -> bool {
        // SAFETY: two bytes; the interrupt writes only `shown`, a byte at a time.
        unsafe { core::ptr::read_volatile(&raw const c64_fx_techtech_shown) == core::ptr::read_volatile(&raw const c64_fx_techtech_sel) }
    }
}
