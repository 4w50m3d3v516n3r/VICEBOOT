//! The side borders opened in a band of the screen: sprites at any height over the whole width, DYSP
//! (`asm/sides.s`, `docs/sdk/en/effects/dysp.md`).

use c64_irq::Raster;

unsafe extern "C" {
    safe fn c64_fx_open_sides();
    static mut c64_fx_open_sides_late: u8;
}

/// The interrupt comes 12 lines before the line before the band: the routine waits for its cycle with
/// the timer, and prepares 16 values for its loop.
const SIDES_LEAD: u8 = 12;

/// An entry that opens the side borders in `lines` lines from `line` on, where the screen is: sprites
/// show over the whole width of the picture there, from X 0 in the left border to X 344 in the right
/// one, at any height. No row of text begins in the band: the VIC shows its background colour
/// there, as in the gap of [`fld`](crate::fld). "Different Y Sprite Position", DYSP: the effect of
/// demos with sprites that wave through the borders.
///
/// The trick, in every line of the band: at its cycle 55 the entry switches the screen to 38 columns
/// for a moment, so that the VIC doesn't see the right edge of the 40 and never begins its border
/// ([`open_borders`](crate::open_borders) does that below the screen). And it changes the vertical
/// scrolling so that it fits no line: there are no bad lines in the band, in which the VIC would take
/// the processor's time. The sprites in a line take 0 to 19 of its cycles, depending on which of them
/// are drawn there; the entry measures the time again in every line, so the sprites may be
/// anywhere. It needs [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start`
/// starts it).
///
/// `line` is 51 to 250 and `line + lines` at most 251, the end of the screen. A row of text that has
/// begun before `line` is shown to its end in the band; best let the band begin with a row: 51, 59,
/// ... with the vertical scrolling at 3. It mustn't begin in a row's second line (52, 60, ...): there
/// the entry does nothing. The line after the band shows the background too, and the rows go on after
/// it, every 8 lines: as with [`fld`](crate::fld), **the vertical scrolling stays changed**, put it
/// back with `copper::scroll_y(258, 3)` in the same table. In text mode the VIC shows the last byte of
/// its memory (`$3FFF` in the first bank) in the band as a pattern of black dots; with a 0 there
/// ([`clean_gaps`](crate::clean_gaps)) or a black background the band is clean.
///
/// `$D016` has 40 columns and no scrolling from line `line - 1` to the end of the band, then its old
/// value again. It costs the main program's time from line `line - 13` to the end of the band: with
/// a band of 160 lines on PAL, 138 of the picture's 312 lines are left. Pictures in which the
/// interrupt came too late (another one held it up) show without the band: [`open_sides_late`]
/// counts them. The same code runs on PAL and NTSC; it measures the length of a line.
///
/// Panics (in a `const`: doesn't compile) if `line` isn't 51 to 250, `lines` is 0, or the band goes
/// past line 250.
///
/// The article *DYSP* in the guide explains the loop cycle by cycle, and how the sprites' cycles are
/// measured away.
///
/// ```ignore
/// # use c64::prelude::*;
/// // Rows 0 to 2 of text, then a band of 160 lines for sprites, then the rows go on.
/// static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
/// LIST.start();
/// vic::set_sprite_pos(Sprite::S0, 0, 120); // in the left border
/// ```
pub const fn open_sides(line: u16, lines: u8) -> Raster {
    assert!(line >= 51 && line <= 250, "fx::open_sides: the band begins in line 51 to 250, where the screen is");
    assert!(lines >= 1, "fx::open_sides: one line at least");
    assert!(line + lines as u16 <= 251, "fx::open_sides: the band ends with the screen, at line 250");
    // SAFETY: c64_fx_open_sides is a direct routine (asm/sides.s): it waits with c64_beam_wait, reads
    // its argument at (c64_irq_cur) + 4, works up to the line after the band and ends with
    // `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(line - 1, SIDES_LEAD, c64_fx_open_sides, [lines, 0], lines + 2) }
}

/// How many pictures [`open_sides`] has missed since the start, because its interrupt came too late
/// (another interrupt held it up); counts on from 255 to 0.
///
/// ```ignore
/// # use c64::prelude::*;
/// if fx::open_sides_late() > 0 {
///     vic::BORDER.write(Color::Red);
/// }
/// ```
pub fn open_sides_late() -> u8 {
    // SAFETY: a byte that only the interrupt writes; reading it is atomic.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_open_sides_late) }
}
