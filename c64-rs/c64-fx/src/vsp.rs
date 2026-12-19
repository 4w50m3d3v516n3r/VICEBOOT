//! VSP: the screen begun further on in its memory, sideways without moving a byte (`asm/vsp.s`,
//! `docs/sdk/en/effects/vsp.md`).

use c64_irq::Raster;

unsafe extern "C" {
    safe fn c64_fx_vsp();
    static mut c64_fx_vsp_late: u8;
}

/// The interrupt comes 8 lines before line 48: the routine waits for its cycle with the timer.
const VSP_LEAD: u8 = 8;

/// An entry that lets the screen begin `chars` characters further on in its memory (0 to 39): the
/// whole screen moves that many characters to the left, every row flowing into the one above, and the
/// colours move along. Not a byte is copied, neither of the screen nor of the colour RAM. "Variable
/// Screen Position", the trick behind the fastest sideways scrolling of the C64; with
/// [`agsp`](crate::agsp) the screen begins anywhere in its 1024 bytes.
///
/// The trick, "DMA delay": in the line just above the first row the VIC is idle, and in the middle of
/// it the entry makes the vertical scrolling fit the line. The VIC begins to show a row there, late:
/// it reads fewer than 40 characters before the line ends, and the next row begins where it stopped.
/// The write must land in the right one of 40 cycles; the entry waits for it with the timer, so it
/// needs [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` starts it). The
/// line (47 + the vertical scrolling: 50 with the usual 3) shows black; with a scrolling of 0 the
/// entry does nothing, there is no line above the first row. `chars` 0 does nothing either.
///
/// **THE RISK.** On some C64s this switch of the VIC in the middle of a line corrupts memory: in
/// each page of the RAM the bytes at `$xx07`, `$xx0F`, ... `$xxFF` can take bits of each other. It
/// depends on the machine, its VIC, its temperature, even on the power-on; on many machines it never
/// happens. VICE shows it with `-VICIIvspbug`: on two of six emulated machines the corruption stopped
/// our test picture's VSP after 6 and after 22 pictures. The article *VSP* in the guide explains it
/// and how demos protect themselves: keep the bytes at those addresses equal in every page, or nothing
/// of worth at them. Use it in a demo; not in a program whose data must survive.
///
/// No sprites in the lines of the entry. It costs the main program's time from line 40 to the
/// VSP line. Pictures in which the interrupt came too late show without VSP: [`vsp_late`] counts
/// them. The lines are the same on PAL and NTSC.
///
/// Panics (in a `const`: doesn't compile) if `chars` is 40 or more.
///
/// ```ignore
/// # use c64::prelude::*;
/// // The screen runs to the left, one character a picture.
/// static LIST: Copper<1> = Copper::new([fx::vsp(0)]);
/// LIST.start();
/// let mut x = 0u8;
/// loop {
///     vic::wait_line(251);
///     LIST.set(0, fx::vsp(x));
///     x = (x + 1) % 40;
/// }
/// ```
pub const fn vsp(chars: u8) -> Raster {
    assert!(chars < 40, "fx::vsp: 0 to 39 characters");
    let n = if chars == 0 { 0 } else { 40 - chars };
    // SAFETY: c64_fx_vsp is a direct routine (asm/vsp.s): it reads its argument at (c64_irq_cur) + 4,
    // works up to line 54 at the latest and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(48, VSP_LEAD, c64_fx_vsp, [n, 0], 7) }
}

/// How many pictures [`vsp`] has missed since the start, because its interrupt came too late
/// (another interrupt held it up); counts on from 255 to 0.
///
/// ```ignore
/// # use c64::prelude::*;
/// if fx::vsp_late() > 0 {
///     vic::BORDER.write(Color::Red);
/// }
/// ```
pub fn vsp_late() -> u8 {
    // SAFETY: a byte that only the interrupt writes; reading it is atomic.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_vsp_late) }
}
