//! c64::drive: which drives there are. 8 is a 1541-II, 9 a 1540 (xtask), which a C64 understands only with its
//! screen off: otherwise the VIC takes 40 cycles away in the middle of a bit.
#![no_std]
#![no_main]

use c64::drive::Kind;
use c64::prelude::*;

fn two_old_ones() {
    vic::CONTROL1.write(vic::Control1::empty());
    vic::wait_frames(2);
    assert!(drive::all().eq(8..=9));
    assert!(drive::kind(8) == Ok(Kind::C1541) && drive::kind(9) == Ok(Kind::C1540));
}

c64_test::tests!(two_old_ones);
