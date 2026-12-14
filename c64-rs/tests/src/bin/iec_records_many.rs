//! c64::drive::Records: 90 cards of 37 bytes, across all block borders, written in any order and with any length,
//! while another file is open. REL files of old drives have a bad name: here each byte is compared, also in the disk's image.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::drive::Records;
use c64::prelude::*;
use c64_test::{expect_file, log};

const SIZE: usize = 37;
const CARDS: usize = 90;

/// A card is made from its number and a version. Version 0: empty.
fn card(number: usize, version: u8) -> [u8; SIZE] {
    if version == 0 {
        return core::array::from_fn(|i| if i == 0 { 0xFF } else { 0 });
    }
    let length = (number * 5 + version as usize * 11) % SIZE + 1;
    core::array::from_fn(|i| if i < length { (i * 3 + number) as u8 ^ version.wrapping_mul(29) } else { 0 })
}

struct Random(u16);

impl Random {
    fn next(&mut self, below: u16) -> u16 {
        for _ in 0..7 {
            self.0 = self.0 >> 1 ^ if self.0 & 1 != 0 { 0xB400 } else { 0 };
        }
        self.0 % below
    }
}

fn start_ms() {
    CIA2.set_timer_a(984);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
}

/// Starts again at 0 after 65 seconds.
fn ms() -> u16 {
    0xFFFF - CIA2.timer_b()
}

fn any_order() {
    let mut version = [0u8; CARDS + 1];
    let mut random = Random(0xACE1);
    let mut r = Records::open("many", SIZE as u8).unwrap();
    let mut other = None;
    start_ms();
    r.write(CARDS as u16 / 2, &card(CARDS / 2, 1)).unwrap();
    log!("making {} cards {} ms, ", CARDS / 2, ms());
    version[CARDS / 2] = 1;
    let mut b = [0; SIZE];
    let (mut reading, mut writing, mut reads, mut writes) = (0u32, 0u32, 0, 0);
    for step in 0..130u16 {
        // First the file has only half of them, and grows. In the second half of the time, another file is open.
        if step == 65 {
            version[CARDS] += 1;
            r.write(CARDS as u16, &card(CARDS, version[CARDS])).unwrap();
            other = Some(File::create("log").unwrap());
        }
        let n = random.next(CARDS as u16 / 2 + (step * 2).min(CARDS as u16 / 2)) as usize + 1;
        let before = ms();
        if random.next(3) != 0 {
            version[n] += 1;
            let c = card(n, version[n]);
            // Not more than there is to write: the drive has to add the zeros.
            let end = c.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1);
            r.write(n as u16, &c[..end]).unwrap();
            (writing, writes) = (writing + ms().wrapping_sub(before) as u32, writes + 1);
        } else if step % 4 == 0 {
            // Only its beginning.
            let part = random.next(SIZE as u16) as usize + 1;
            let there = r.read(n as u16, &mut b[..part]).unwrap();
            let want = if version[n] == 0 { [0; SIZE] } else { card(n, version[n]) };
            // With one byte, 255 always looks empty.
            let empty = version[n] == 0 || part == 1 && want[0] == 0xFF;
            assert!(there != empty && (empty || b[..part] == want[..part]), "step {} part of card {}", step, n);
        } else {
            let there = r.read(n as u16, &mut b).unwrap();
            (reading, reads) = (reading + ms().wrapping_sub(before) as u32, reads + 1);
            let want = if version[n] == 0 { [0; SIZE] } else { card(n, version[n]) };
            assert!(there == (version[n] != 0) && b == want, "step {} card {}", step, n);
        }
        if let Some(f) = &mut other {
            f.write(&[step as u8; 9]).unwrap();
        }
    }
    log!("read {} ms, write {} ms ... ", reading / reads, writing / writes);
    r.close().unwrap();
    other.unwrap().close().unwrap();
    expect_file(8, "LOG", 0x81, (65..130u8).flat_map(|step| [step; 9]));
    let mut r = Records::open("many", SIZE as u8).unwrap();
    let before = ms();
    for n in 1..=CARDS {
        let there = r.read(n as u16, &mut b).unwrap();
        assert!(there == (version[n] != 0) && (!there || b == card(n, version[n])), "at the end, card {}", n);
    }
    log!("in order {} ms each ... ", ms().wrapping_sub(before) / CARDS as u16);
    let room = r.room().unwrap() as usize;
    assert!(room == 96, "room for {}", room);
    drop(r);
    // The drive fills the last block with whole cards: 96 in 14 blocks of 254 bytes.
    let bytes = (CARDS * SIZE).div_ceil(254) * 254 / SIZE * SIZE;
    expect_file(8, "MANY", 0x84, (0..bytes).map(|i| {
        let n = i / SIZE + 1;
        card(n, version.get(n).copied().unwrap_or(0))[i % SIZE]
    }));
}

c64_test::tests!(any_order);
