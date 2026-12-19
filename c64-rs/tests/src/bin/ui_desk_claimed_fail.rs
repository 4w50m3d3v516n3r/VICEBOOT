//! Must fail in test 2: `ui::Desk::open` while the program has claimed the RAM under the KERNAL
//! (`mem::claim_under_kernal`), where the desk's picture belongs. It stopped only for `under_kernal!` and a
//! `SidTune` once, and drew over the claimed memory without a word. Test 1 claims it.
//! Message: ui::Desk: the memory under the KERNAL is claimed
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io);

fn claimed() {
    let block = mem::claim_under_kernal();
    assert!(block.region().start == 0xE000);
}

fn desk_refuses() {
    let _desk = ui::Desk::open("Claimed");
}

c64_test::tests!(claimed, desk_refuses);
