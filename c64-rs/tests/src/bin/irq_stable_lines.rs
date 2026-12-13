//! Raster::stable: always in its line, in all 8 positions to the bad lines, in the middle and at the
//! end of the table, and also when the KERNAL's interrupt comes just before it. That one takes
//! about 90 cycles, a bad line 43: the interrupt must come early enough for both together.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::{log, wait_frames};

zero_page! {
    static EXPECTED: u8 = 0;
    static LATE: u8 = 0;
    static CALLS: u8 = 0;
}

// 25 lines apart: each of the eight is in another position to the bad lines.
const FIRST: u16 = 60;
const STEP: u16 = 25;

extern "C" fn note() {
    // First of all, so that the beam is still in the line in which the function starts.
    // SAFETY: $D012 is the VIC's.
    let line = unsafe { (0xD012 as *const u8).read_volatile() };
    // Right after a bad line it is always the next one (see the documentation of Raster::stable).
    let after_bad_line = EXPECTED.get() & 7 == 4;
    if line != EXPECTED.get() + after_bad_line as u8 {
        LATE.set(LATE.get().wrapping_add(1));
    }
    EXPECTED.set(EXPECTED.get().wrapping_add(STEP as u8));
    CALLS.set(CALLS.get().wrapping_add(1));
}
extern "C" fn top() {
    EXPECTED.set(OFFSET.get() + FIRST as u8);
}
zero_page! {
    static OFFSET: u8 = 0;
}

const fn table(offset: u16) -> [Raster; 9] {
    let mut t = [Raster::new(20, top); 9];
    let mut i = 0;
    while i < 8 {
        t[i + 1] = Raster::stable(FIRST + offset + STEP * i as u16, note);
        i += 1;
    }
    t
}
// The last entry takes a longer way through the interrupt: so each position comes last once, too.
static TABLES: [[Raster; 9]; 8] = [table(0), table(1), table(2), table(3), table(4), table(5), table(6), table(7)];

fn always_in_its_line() {
    irq::start_stable_timer();
    let mut late = [0u8; 8];
    let mut calls = [0u8; 8];
    for (i, t) in TABLES.iter().enumerate() {
        OFFSET.set(i as u8);
        vic::wait_line(251);
        irq::set_rasters(t);
        wait_frames(2);
        vic::wait_line(251);
        LATE.set(0);
        CALLS.set(0);
        // The KERNAL's 60 interrupts in a second drift past all lines.
        for _ in 0..31 {
            vic::wait_line(251);
        }
        (late[i], calls[i]) = (LATE.get(), CALLS.get());
        irq::set_rasters(&[]);
    }
    log!("late: {:?} ", late);
    assert_eq!(calls, [248; 8]);
    assert_eq!(late, [0; 8]);
}

c64_test::tests!(always_in_its_line);
