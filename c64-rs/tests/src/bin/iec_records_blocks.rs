//! c64::drive::Records with 254 bytes, a block for each card: random steps against a model, mostly near the last card. There,
//! the drive's bug waits (docs/c64-notes.md), and `Records` has a quicker cure for this size. `c64-data` depends on it.
#![no_std]
#![no_main]

use c64::prelude::*;

const CARDS: u16 = 24;
const STEPS: u16 = 170;

/// What stands on a card: its number, how often it was written, and bytes made of both.
fn byte(card: u16, version: u8, i: u8) -> u8 {
    match i {
        0 => card as u8,
        1 => version,
        _ => i.wrapping_mul(version | 1).wrapping_add(card as u8),
    }
}

fn neighbours() {
    let mut versions = [0u8; CARDS as usize + 1];
    let mut b = [0u8; 254];
    disk::select(8);
    let mut f = drive::Records::open("blocks", 254).ok().expect("no file");
    for card in 1..=CARDS {
        write(&mut f, &mut b, card, 0);
    }
    let mut random = 0x5A17u16;
    let mut card = 1u16;
    for step in 0..STEPS {
        random ^= random << 7;
        random ^= random >> 9;
        random ^= random << 8;
        // Up to 3 on or back, or anywhere.
        card = if random & 7 == 7 { (random >> 4) % CARDS + 1 } else { (card + CARDS + (random & 7) - 4) % CARDS + 1 };
        let v = versions.get_mut(card as usize).expect("a card");
        match random >> 12 {
            0..=6 => {
                *v = v.wrapping_add(1);
                let v = *v;
                write(&mut f, &mut b, card, v);
            }
            // Read only the beginning.
            7 => check(&mut f, &mut b, card, *v, 5, step),
            _ => check(&mut f, &mut b, card, *v, 254, step),
        }
    }
    f.close().ok().expect("not closed");
    let mut f = drive::Records::open("blocks", 254).ok().expect("no file");
    for card in 1..=CARDS {
        check(&mut f, &mut b, card, versions.get(card as usize).copied().expect("a card"), 254, STEPS);
    }
    f.close().ok().expect("not closed");
}

#[inline(never)]
fn write(f: &mut drive::Records, b: &mut [u8; 254], card: u16, version: u8) {
    for (i, b) in b.iter_mut().enumerate() {
        *b = byte(card, version, i as u8);
    }
    assert!(f.write(card, b).is_ok(), "not written");
}

#[inline(never)]
fn check(f: &mut drive::Records, b: &mut [u8; 254], card: u16, version: u8, most: usize, step: u16) {
    let part = b.get_mut(..most).expect("a part");
    let good = f.read(card, part) == Ok(true) && part.iter().enumerate().all(|(i, b)| *b == byte(card, version, i as u8));
    if !good {
        c64_test::log!("step ");
        c64_test::Log::number(step);
        c64_test::log!(", card ");
        c64_test::Log::number(card);
        panic!("another card, or an old one");
    }
}

c64_test::tests_small!(neighbours);
