//! c64::drive::Records: two cards in each block. The second one is written, then the first one. If the drive took the old
//! block for that (see iec_records_again.rs), it would write it back, and the second card would be lost for good.
#![no_std]
#![no_main]

use c64::prelude::*;

const BLOCKS: u16 = 42;

#[inline(never)]
fn write(f: &mut drive::Records, b: &mut [u8; 127], card: u16, version: u8) {
    b.fill(version);
    b[0] = card as u8;
    assert!(f.write(card, b).is_ok(), "not written");
}

fn nothing_gets_lost() {
    let mut b = [0u8; 127];
    disk::select(8);
    let mut f = drive::Records::open("pairs", 127).ok().expect("no file");
    // The last one makes all of them.
    write(&mut f, &mut b, 2 * BLOCKS, 1);
    let mut block = 0;
    for _ in 0..BLOCKS {
        block = (block + 11) % BLOCKS;
        write(&mut f, &mut b, 2 * block + 2, 7);
        write(&mut f, &mut b, 2 * block + 1, 8);
    }
    let mut lost = 0u16;
    for card in 1..=2 * BLOCKS {
        let there = f.read(card, &mut b) == Ok(true) && b[0] == card as u8;
        if !there || b[1] != 8 - (card as u8 + 1) % 2 || b[1] != b[126] {
            lost += 1;
            c64_test::log!("lost: ");
            c64_test::Log::number(card);
            c64_test::log!("\n");
        }
    }
    f.close().ok().expect("not closed");
    assert!(lost == 0, "lost cards");
}

c64_test::tests_small!(nothing_gets_lost);
