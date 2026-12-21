//! The bus sequence of `Loader::install` again and again, against a true 1541 in drive 8 (drives 9 and 10 on the same
//! bus): `drive::kind` (the KERNAL's TALK after c64-kernal's question whether the drive answers), `disk::command("i")`,
//! the program into the drive's memory, `M-E`. `Drop` resets the drive, as a power cycle does. Once, under load, the
//! acceptance demo stayed in the KERNAL's TKSA here (2026-12-21).
#![no_std]
#![no_main]

use c64::drive::{self, Kind};
use c64::loader::Loader;
use c64::prelude::*;
use c64_test::{Log, log};

/// Install and drop, 30 times; a dot every ten.
fn installs() {
    for i in 0..30u16 {
        let loader = Loader::install();
        if loader.is_err() {
            log!("install ");
            Log::number(i);
            panic!("failed");
        }
        drop(loader);
        if i % 10 == 9 {
            log!(".");
        }
    }
}

/// `drive::kind` alone, 300 times: three channel-15 reads and an M-R each.
fn kinds() {
    for i in 0..300u16 {
        if drive::kind(8) != Ok(Kind::C1541) {
            log!("kind ");
            Log::number(i);
            panic!("not a 1541");
        }
        if i % 50 == 49 {
            log!(".");
        }
    }
}

c64_test::tests_small!(kinds, installs);
