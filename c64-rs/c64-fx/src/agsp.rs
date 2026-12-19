//! AGSP: the screen begins at any of its 1024 characters, scrolling in every direction without moving
//! a byte (`asm/agsp.s`, `docs/sdk/en/effects/agsp.md`).

use c64_irq::Raster;

unsafe extern "C" {
    safe fn c64_fx_agsp();
    static mut c64_fx_agsp_late: u8;
}

/// n / 5 for n from 0 to 127.
const FIFTHS: [u8; 128] = {
    let mut t = [0u8; 128];
    let mut n = 0;
    while n < 128 {
        t[n] = (n / 5) as u8;
        n += 1;
    }
    t
};

/// The interrupt comes 14 lines before line 48: the gap, the crunch and the VSP after it.
const AGSP_LEAD: u8 = 8 + 6;
/// The line of the first row with `fine` 0 (`asm/agsp.s`, FIRST): with [`agsp`]`(start, fine)` the
/// rows begin at line `AGSP_FIRST_LINE + fine`, every 8 lines.
///
/// ```ignore
/// # use c64::prelude::*;
/// // A colour change for the third row of text (row 2), whatever the fine scrolling is.
/// let fine = 5;
/// let line = fx::AGSP_FIRST_LINE + fine + 2 * 8;
/// assert_eq!(line, 96);
/// ```
pub const AGSP_FIRST_LINE: u16 = 75;

/// An entry that lets the screen begin at character `start` of its 1024 (0 to 1023), with its first
/// row `fine` lines lower (0 to 7): the screen and its colours scroll in every direction, by whole
/// characters, and not a byte is copied. "Any Given Screen Position", the trick of the big scrolling
/// games of the late C64 years. The first row is at line 75 + `fine` ([`AGSP_FIRST_LINE`]); with the
/// fine horizontal scrolling (`vic::set_scroll_x`, 38 columns) the screen moves smoothly.
///
/// The trick: three others in the black band above the first row (lines 48 to 74 + `fine`). A gap
/// ([`fld`](crate::fld)) where no row begins, then `start / 40` lines of
/// [`line_crunch`](crate::line_crunch), 40 characters further each, then one line of
/// [`vsp`](crate::vsp) for the rest. The VIC's counter has 10 bits: after character 1023 comes 0, on the screen as in the colour
/// RAM, which also has 1024 places. When the screen moves one character, the characters coming in at
/// one side are those going out at the other, one row away: the program writes those, 22 characters
/// for a step to the side, 40 for a step up or down, and their colours.
///
/// **THE RISK of VSP** ([`vsp`](crate::vsp)) is the same, with one exception: when `start` is a
/// multiple of 40 no VSP happens, the entry only crunches lines.
///
/// Best with 24 rows (`vic::Control1::ROWS25` off): with 25, `fine` 5 to 7 leave lines 248 to 250
/// without a row (none can begin after line 247), and the VIC shows its idle byte there.
///
/// The vertical scrolling stays at `(3 + fine) & 7` after it; the entry needs no
/// `copper::scroll_y` for the next picture. No sprites in the band. It costs the main program's time
/// from line 34 to the first row: the test `fx_vsp` measured 855 per mille of an ordinary text
/// screen's time left on PAL, 825 and 824 on the two NTSC machines. It needs
/// [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` starts it). Pictures in
/// which the interrupt came too late show the screen from character 0: [`agsp_late`] counts them.
///
/// Change `start`, `fine` and the fine scrolling to the side together, below the screen
/// (`vic::wait_line(251)`, then `Copper::set`), or the picture tears. Panics (in a `const`: doesn't
/// compile) if `start` is 1024 or more or `fine` 8 or more.
///
/// The article *AGSP* in the guide explains the three tricks, their cycles, and which characters to
/// write before and after a step.
///
/// ```ignore
/// # use c64::prelude::*;
/// // The screen and its colours run through the 1024 characters, one line and one character a picture.
/// static LIST: Copper<1> = Copper::new([fx::agsp(0, 0)]);
/// LIST.start();
/// let mut t = 0u16;
/// loop {
///     vic::wait_line(251);
///     LIST.set(0, fx::agsp(t / 8 * 41 % 1024, 7 - (t % 8) as u8));
///     t = t.wrapping_add(1);
/// }
/// ```
pub const fn agsp(start: u16, fine: u8) -> Raster {
    assert!(start < 1024, "fx::agsp: start is 0 to 1023");
    assert!(fine < 8, "fx::agsp: fine is 0 to 7");
    // start / 40 is (start / 8) / 5: a table of 128 bytes instead of a division, which took about 800
    // cycles in a program that moves its screen in every picture (the example wander).
    let rows = FIFTHS[(start >> 3) as usize];
    let v = 40 - (start - ((rows as u16) << 5) - ((rows as u16) << 3)) as u8;
    // SAFETY: c64_fx_agsp is a direct routine (asm/agsp.s): it reads its arguments at (c64_irq_cur) + 4
    // and + 5, works up to line 74 + fine and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(48, AGSP_LEAD, c64_fx_agsp, [rows | fine << 5, v], 27 + fine) }
}

/// How many pictures [`agsp`] has missed since the start, because its interrupt came too late
/// (another interrupt held it up); counts on from 255 to 0.
///
/// ```ignore
/// # use c64::prelude::*;
/// if fx::agsp_late() > 0 {
///     vic::BORDER.write(Color::Red);
/// }
/// ```
pub fn agsp_late() -> u8 {
    // SAFETY: a byte that only the interrupt writes; reading it is atomic.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_agsp_late) }
}
