//! c64::drive::Records: each card is written and read again at once. A 1541 that still has a block to write can read it
//! again before that, and then it gives the old card (docs/c64-notes.md). It happens mostly with the last block on a
//! track, because the drive has loaded the one behind it as well, and its head is on the next track. 45 cards of 254 bytes are on three tracks.
#![no_std]
#![no_main]

use c64::prelude::*;

const CARDS: u16 = 45;

#[inline(never)]
fn write(f: &mut drive::Records, b: &mut [u8; 254], card: u16, version: u8) {
    b.fill(version);
    b[0] = card as u8;
    assert!(f.write(card, b).is_ok(), "not written");
}

fn at_once() {
    let mut b = [0u8; 254];
    disk::select(8);
    let mut f = drive::Records::open("blocks", 254).ok().expect("no file");
    for card in 1..=CARDS {
        write(&mut f, &mut b, card, 200);
    }
    let mut old = 0u16;
    // Every 7th, until all have had their turn: in order, the drive would have the next one in its memory already, and
    // stay on its track.
    let mut card = 1;
    for _ in 0..CARDS {
        card = (card + 6) % CARDS + 1;
        write(&mut f, &mut b, card, 7);
        assert!(f.read(card, &mut b) == Ok(true) && b[0] == card as u8, "another card");
        if b[1] != 7 {
            old += 1;
            c64_test::log!("an old card: ");
            c64_test::Log::number(card);
            c64_test::log!("\n");
        }
    }
    f.close().ok().expect("not closed");
    assert!(old == 0, "old cards");
}

c64_test::tests_small!(at_once);
