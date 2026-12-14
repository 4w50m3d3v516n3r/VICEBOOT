//! c64::drive::Records with a drive whose ROM makes its mistake in decimal mode 100 times as often (xtask makes that ROM;
//! docs/c64-notes.md): if the disk controller gets its turn while a message is made, it doesn't find the block, and the block
//! isn't written. Without the cure, 6 of 30 blocks are lost here, and nobody says so.
#![no_std]
#![no_main]

use c64::prelude::*;

const CARDS: u16 = 30;

#[inline(never)]
fn write(f: &mut drive::Records, b: &mut [u8; 254], card: u16, version: u8) {
    b.fill(version);
    b[0] = card as u8;
    assert!(f.write(card, b).is_ok(), "not written");
}

fn every_block_arrives() {
    let mut b = [0u8; 254];
    disk::select(8);
    let mut f = drive::Records::open("blocks", 254).ok().expect("no file");
    for card in 1..=CARDS {
        write(&mut f, &mut b, card, 200);
    }
    let mut lost = 0u16;
    let mut card = 1;
    for _ in 0..CARDS {
        card = (card + 6) % CARDS + 1;
        write(&mut f, &mut b, card, 7);
        assert!(f.read(card, &mut b) == Ok(true) && b[0] == card as u8, "another card");
        if b[1] != 7 || b[253] != 7 {
            lost += 1;
        }
    }
    f.close().ok().expect("not closed");
    c64_test::Log::number(lost);
    c64_test::log!(" lost\n");
    assert!(lost == 0, "lost blocks");
}

c64_test::tests_small!(every_block_arrives);
