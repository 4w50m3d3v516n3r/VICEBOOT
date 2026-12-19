//! FLD and line crunch: rows of text moved down and up without moving a byte (`asm/fld.s`,
//! `docs/sdk/en/effects/fld.md`).

use c64_irq::Raster;

unsafe extern "C" {
    safe fn c64_fx_fld();
    safe fn c64_fx_line_crunch();
    static mut c64_fx_line_crunch_late: u8;
}

/// [`fld`]'s interrupt comes 8 lines before its gap (`asm/fld.s`, FLD_LEAD).
const FLD_LEAD: u8 = 8;
/// [`line_crunch`]'s 8 lines before its first line: it waits for its cycle with the timer.
const CRUNCH_LEAD: u8 = 8;

/// An entry that opens a gap of `lines` lines from `line` on: the VIC begins no row of text there,
/// and the next one at line `line + lines`. Everything below the gap moves down, not a byte moves in
/// memory: "Flexible Line Distance".
///
/// The trick: the VIC begins a row where the lowest three bits of the line equal the vertical
/// scrolling (`$D011` bits 0 to 2, in lines 48 to 247), and the entry changes the scrolling in every
/// line of the gap, so that it never fits. A row that has begun before `line` is shown to its end;
/// best let the gap begin with a row, at 51, 59, ... 243 (with the scrolling at 3). In the gap the VIC shows the background, and the
/// last byte of its memory (`$3FFF` in the first bank) as a pattern of black dots (a 0 there:
/// [`clean_gaps`](crate::clean_gaps)); in bitmap mode black.
///
/// `line` is 16 to 247, `line + lines` at most 248 (no row begins after 247), and `lines` may be 0:
/// then the entry does nothing, for a gap that changes from picture to picture (see below).
///
/// **The vertical scrolling stays changed** to the end of the picture, so that the rows below the
/// gap go on every 8 lines: put it back for the next picture with `copper::scroll_y(258, 3)` in the
/// same table (or in the main program, after `vic::wait_line(251)`).
///
/// It costs the main program's time from line `line - 8` to the end of the gap. Unlike the other
/// effects it needs no exact cycle: sprites may be anywhere, and the entry itself needs no
/// [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`copper::scroll_y` does, `Copper::start`
/// starts it). The test `fx_fld` measured a gap of 150 lines from line 51: 483 per mille of an
/// ordinary text screen's time left on PAL, 377 and 374 on the two NTSC machines.
///
/// Panics (in a `const`: doesn't compile) if `line` isn't 16 to 247 or `line + lines` is more than
/// 248. A [`line_crunch`] can't come right after the gap, nor a gap right after a crunch: each
/// entry's interrupt comes 8 lines before its line, while the one before still runs.
///
/// The article *FLD and line crunch* in the guide explains how the VIC begins a row, and both tricks.
///
/// ```ignore
/// # use c64::prelude::*;
/// // A logo in rows 0 to 4 that bounces: a gap above it, 0 to 40 lines.
/// static LIST: Copper<2> = Copper::new([fx::fld(51, 0), copper::scroll_y(258, 3)]);
/// LIST.start();
/// let mut t = 0u8;
/// loop {
///     vic::wait_line(251);
///     LIST.set(0, fx::fld(51, BOUNCE[t as usize % BOUNCE.len()]));
///     t = t.wrapping_add(1);
/// }
/// # static BOUNCE: [u8; 2] = [0, 40];
/// ```
pub const fn fld(line: u16, lines: u8) -> Raster {
    assert!(line >= 16 && line <= 247, "fx::fld: the gap begins at line 16 to 247");
    assert!(line + lines as u16 <= 248, "fx::fld: line + lines can be 248 at most: no row of text begins after line 247");
    // SAFETY: c64_fx_fld is a direct routine (asm/fld.s): it reads its argument at (c64_irq_cur) + 4,
    // works up to the gap's last line and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(line, FLD_LEAD, c64_fx_fld, [lines, 0], lines) }
}

/// An entry that crunches `rows` rows of text from `line` on to one line each: the rows below come
/// up, 7 lines for each crunched row, and the screen shows what lies `rows` rows further on in its
/// memory. Scrolling up, without moving a byte.
///
/// `line` must be the first line of a row (51, 59, ... 243 with the vertical scrolling at 3; else the
/// entry does nothing), and `line + rows` at most 248. The crunched lines are black (the VIC is
/// switched to an invalid mode for them), and the row after them is an ordinary one.
///
/// The trick: in each crunched line the VIC finds the vertical scrolling fitting, begins to show a
/// row, and in cycle 4 the scrolling no longer fits, before the VIC has asked for the bus. It shows
/// one line, the last of a row, and goes on 40 characters further. The rows below come every 8 lines
/// from `line + rows` on: **the vertical scrolling stays changed**, as with [`fld`]; put it back with
/// `copper::scroll_y(258, 3)`. At the bottom the screen goes beyond its 1000 characters: the 24 bytes
/// after them (the sprite pointers among them) and its beginning again. A gap of [`fld`] there hides
/// that.
///
/// No sprites in the crunched lines and the line before them: they take the cycles the trick needs.
/// It costs the main program's time from line `line - 8` to `line + rows`. The write must land in
/// one of 12 cycles at the beginning of each crunched line, so the entry waits with the timer and
/// needs [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` starts it); its loop
/// takes exactly one line on PAL and on both NTSC machines, and the lines are the same on all three.
/// Pictures in which the interrupt came too late (another one held it up) show without the crunch:
/// [`line_crunch_late`] counts them.
///
/// Panics (in a `const`: doesn't compile) if `line` isn't 48 to 247, `rows` is 0, or `line + rows`
/// is more than 248.
///
/// The article *FLD and line crunch* in the guide explains it, with the cycles measured one by one.
///
/// ```ignore
/// # use c64::prelude::*;
/// // Rows 0 to 2 crunched: row 3 comes at line 54, row 24 ends at line 229. From line 230 on the VIC
/// // would show what lies beyond the screen: a gap there, to line 247.
/// static TABLE: [Raster; 3] = [fx::line_crunch(51, 3), fx::fld(230, 18), copper::scroll_y(258, 3)];
/// irq::start_stable_timer();
/// irq::set_rasters(&TABLE);
/// ```
pub const fn line_crunch(line: u16, rows: u8) -> Raster {
    assert!(line >= 48 && line <= 247, "fx::line_crunch: rows begin at lines 48 to 247");
    assert!(rows >= 1 && line + rows as u16 <= 248, "fx::line_crunch: 1 row or more, and line + rows 248 at most");
    // SAFETY: c64_fx_line_crunch is a direct routine (asm/fld.s): it waits with c64_beam_wait, reads its
    // argument at (c64_irq_cur) + 4, works up to the last crunched line and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(line, CRUNCH_LEAD, c64_fx_line_crunch, [rows, 0], rows) }
}

/// How many pictures showed without [`line_crunch`] since the program started: its interrupt came too
/// late. For tests; it counts to 255 and begins at 0 again.
///
/// ```ignore
/// assert_eq!(fx::line_crunch_late(), 0);
/// ```
pub fn line_crunch_late() -> u8 {
    // SAFETY: a byte that only the interrupt writes.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_line_crunch_late) }
}
