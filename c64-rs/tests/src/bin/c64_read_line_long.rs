//! c64's `screen::read_line` with a line longer than the screen: 1,000 letters typed, then deleted back past the
//! top left corner, where the line began before it scrolled away. Delete there once overflowed (`at - 1` with the
//! cursor at 0). The keys come from a CIA timer's handler, a few at a time, as fast as `read_line` takes them: one a
//! picture, so this program runs about 40 seconds of C64 time (its own limit in `xtask/src/c64rs.rs`).
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_irq::{Timer, set_cia1_handler};
use c64_sys::cia::CiaInterrupts;

const LETTERS: u16 = 1000;
/// 960 take the cursor from row 24 back to the top left corner; the 961st is the one that overflowed.
const DELETES: u16 = 961;

static mut SENT: u16 = 0;

fn peek(a: u16) -> u8 {
    // SAFETY: a memory read.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn poke(a: u16, v: u8) {
    // SAFETY: the KERNAL's keyboard buffer.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

/// One more key into the KERNAL's buffer (`$0277`, count at `$C6`) while it has room.
extern "C" fn feed(_: CiaInterrupts) {
    // SAFETY: only this handler writes SENT while the timer runs; interrupts don't nest.
    let sent = unsafe { SENT };
    let waiting = peek(0xC6);
    if waiting < 8 && sent <= LETTERS + DELETES {
        let key = if sent < LETTERS { b'A' } else if sent < LETTERS + DELETES { 0x14 } else { 0x0D };
        poke(0x0277 + waiting as u16, key);
        poke(0xC6, waiting + 1);
        unsafe { SENT = sent + 1 };
    }
}

fn deleted_past_the_corner() {
    screen::clear();
    keyboard::clear();
    let buffer = c64_mem::claim(LETTERS + 1).into_slice(0);
    set_cia1_handler(Some(feed));
    Timer::B1.start(5000, true);
    let line = screen::read_line(buffer);
    Timer::B1.stop();
    set_cia1_handler(None);
    // 1,000 letters less 961 deletes: the last one took a letter that had scrolled away.
    assert!(line.len() == (LETTERS - DELETES) as usize && line.bytes().all(|b| b == b'a'), "{} letters", line.len());
    assert!(unsafe { SENT } == LETTERS + DELETES + 1);
}

c64_test::tests!(deleted_past_the_corner);
