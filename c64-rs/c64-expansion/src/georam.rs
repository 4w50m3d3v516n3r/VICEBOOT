//! The GeoRAM's registers, for experts: the rest of this crate uses them for you.
//!
//! A GeoRAM (Berkeley Softworks' memory for GEOS, and its clones like the NeoRAM) has no chip that copies by itself.
//! Instead it shows one **page** of 256 bytes of its memory at [`WINDOW`], `$DE00`–`$DEFF`, where the processor reads
//! and writes it like ordinary memory. Two registers choose the page: [`BLOCK`], a block of 16 KB, and [`PAGE`],
//! one of the 64 pages in it. That is bank switching in its purest form: nothing is copied, the memory itself
//! changes. Both registers can only be written; reading them gives nothing useful.
//!
//! ```ignore
//! use c64::expansion::georam;
//! georam::BLOCK.write(2); // from 32 KB on
//! georam::PAGE.write(5);  // + 5 × 256 bytes
//! // SAFETY: the window is memory of the GeoRAM.
//! unsafe { core::ptr::write_volatile(georam::WINDOW as *mut u8, 64) };
//! ```

use c64_sys::reg::WO;

use crate::region::{FETCH, SEEN, STASH, SWAP};

/// `$DE00`: where the chosen page appears, 256 bytes.
///
/// ```ignore
/// let first = unsafe { core::ptr::read_volatile(c64::expansion::georam::WINDOW as *const u8) };
/// ```
pub const WINDOW: u16 = 0xDE00;
/// `$DFFE`, write only: which page of the block appears in the window, 0 to 63.
///
/// ```ignore
/// c64::expansion::georam::PAGE.write(63); // the last page of the block
/// ```
pub const PAGE: WO<u8> = unsafe { WO::at(0xDFFE) };
/// `$DFFF`, write only: which block of 16 KB, 0 to 31 on a GeoRAM of 512 KB, 0 to 255 on one of 4 MB.
///
/// ```ignore
/// c64::expansion::georam::BLOCK.write(0);
/// ```
pub const BLOCK: WO<u8> = unsafe { WO::at(0xDFFF) };

unsafe extern "C" {
    fn c64_xp_copy(src: *const u8, dst: *mut u8, n: u8, flip: u8);
    fn c64_xp_swap(window: *mut u8, ram: *mut u8, n: u8, flip: u8);
    fn c64_xp_compare(window: *const u8, ram: *const u8, n: u8, flip: u8) -> u8;
    fn c64_xp_fill(dst: *mut u8, n: u8, value: u8);
    fn c64_xp_enter(ram: u8) -> u16;
    fn c64_xp_leave(p: u8, before: u8);
}

/// Shows the page of `at` in the window.
pub(crate) fn select(at: u32) {
    PAGE.write((at >> 8) as u8 & 63);
    BLOCK.write((at >> 14) as u8);
}

/// Moves `len` bytes between GeoRAM address `at` and C64 address `c64`, a page at a time. `ram`: the C64 side is RAM,
/// also under the ROMs and the chips. `true` unless a verify found a difference.
#[inline(never)]
pub(crate) fn transfer(at: u32, mut c64: u16, mut len: u16, op: u8) -> bool {
    let ram = op & SEEN == 0;
    // Pages count to 16,384 on a GeoRAM of 4 MB: 16 bits are enough, and much faster than 32.
    let mut page = (at >> 8) as u16;
    let mut off = at as u8;
    // SAFETY: interrupts off (and RAM under the ROMs) until `c64_xp_leave`.
    let before = unsafe { c64_xp_enter(ram as u8) };
    let mut same = true;
    while len > 0 {
        let n = (256 - off as u16).min(len);
        PAGE.write(page as u8 & 63);
        BLOCK.write((page >> 6) as u8);
        let window = (WINDOW + off as u16) as *mut u8;
        // Only the RAM at $D000-$DFFF needs $01 switched for each byte.
        let under = ram && c64 < 0xE000 && c64 as u32 + n as u32 > 0xD000;
        let flip = if under { 2 } else { 0 };
        let place = c64 as *mut u8;
        // SAFETY: both places hold n bytes: the window from `off`, the C64 side as checked by the caller.
        unsafe {
            match op & 3 {
                STASH => c64_xp_copy(place, window, n as u8, if under { 1 } else { 0 }),
                FETCH => c64_xp_copy(window, place, n as u8, flip),
                SWAP => c64_xp_swap(window, place, n as u8, flip),
                _ => same &= c64_xp_compare(window, place, n as u8, flip) == 0,
            }
        }
        page = page.wrapping_add(1);
        off = 0;
        c64 = c64.wrapping_add(n);
        len -= n;
    }
    // SAFETY: what `c64_xp_enter` gave.
    unsafe { c64_xp_leave(before as u8, (before >> 8) as u8) };
    same
}

/// Fills `len` bytes from `at` with `value`.
pub(crate) fn fill(at: u32, mut len: u32, value: u8) {
    let mut page = (at >> 8) as u16;
    let mut off = at as u8;
    // SAFETY: interrupts off until `c64_xp_leave`; only the window is written.
    let before = unsafe { c64_xp_enter(0) };
    while len > 0 {
        let n = (256 - off as u16).min(len.min(256) as u16);
        PAGE.write(page as u8 & 63);
        BLOCK.write((page >> 6) as u8);
        // SAFETY: n bytes of the window from `off`.
        unsafe { c64_xp_fill((WINDOW + off as u16) as *mut u8, n as u8, value) };
        page = page.wrapping_add(1);
        off = 0;
        len -= n as u32;
    }
    // SAFETY: what `c64_xp_enter` gave.
    unsafe { c64_xp_leave(before as u8, (before >> 8) as u8) };
}
