//! c64::drive::Records while another file is written, with a drive whose ROM makes its mistake in decimal mode 100 times
//! as often (as in `iec_records_decimal`; docs/c64-notes.md). When the other file's block is written while the drive answers
//! us, the job ends with an error, and the 1541 won't lend that buffer any more: the card index can't get its second one
//! and says "70, no channel", the first time often for a command whose message nobody reads.
#![no_std]
#![no_main]

use c64::prelude::*;

const SIZE: usize = 20;
const CARDS: u16 = 40;
const STEPS: u8 = 120;

fn card(n: u16, version: u8) -> [u8; SIZE] {
    core::array::from_fn(|i| (i as u8).wrapping_mul(7) ^ n as u8 ^ version.wrapping_mul(29))
}

fn with_another_file() {
    disk::select(8);
    let mut r = drive::Records::open("cards", SIZE as u8).ok().expect("no file");
    // All cards first: the file can't grow while another one is open.
    for n in 1..=CARDS {
        assert!(r.write(n, &card(n, 0)).is_ok(), "first cards");
    }
    let mut version = [0u8; CARDS as usize + 1];
    let mut log = File::create("log").ok().expect("no log");
    let mut b = [0; SIZE];
    for step in 0..STEPS {
        // 23 bytes each time: a block of the log is full every 11 steps.
        assert!(log.write(&[step; 23]).is_ok(), "log");
        let n = (step as u16 * 17) % CARDS + 1;
        if step % 3 == 0 {
            assert!(r.read(n, &mut b) == Ok(true) && b == card(n, version[n as usize]), "read");
        } else {
            version[n as usize] += 1;
            match r.write(n, &card(n, version[n as usize])) {
                Ok(()) => {}
                Err(e) => {
                    c64_test::log!("step {} card {}: {:?}\n", step, n, e);
                    panic!("write");
                }
            }
        }
    }
    r.close().ok().expect("not closed");
    log.close().ok().expect("log not closed");
    c64_test::expect_file(8, "LOG", 0x81, (0..STEPS).flat_map(|step| [step; 23]));
    let mut r = drive::Records::open("cards", SIZE as u8).ok().expect("no file");
    for n in 1..=CARDS {
        assert!(r.read(n, &mut b) == Ok(true) && b == card(n, version[n as usize]), "at the end");
    }
}

c64_test::tests!(with_another_file);
