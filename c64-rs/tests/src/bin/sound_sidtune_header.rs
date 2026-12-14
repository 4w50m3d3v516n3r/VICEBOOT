//! c64::sound::SidTune: what is in the file, and which ones can't play.
#![no_std]
#![no_main]

use c64::prelude::*;
use core::fmt::Write;

static FILE: [u8; include_bytes!("../../tunes/test.sid").len()] = *include_bytes!("../../tunes/test.sid");
static TUNE: SidTune = SidTune::new(&FILE);

/// The test tune with other bytes in the header.
const fn with<const N: usize>(changes: [(usize, u8); N]) -> [u8; FILE.len()] {
    let mut f = *include_bytes!("../../tunes/test.sid");
    let mut i = 0;
    while i < N {
        f[changes[i].0] = changes[i].1;
        i += 1;
    }
    f
}

struct Text([u8; 32], usize);

impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            self.0[self.1] = b;
            self.1 += 1;
        }
        Ok(())
    }
}

fn header() {
    assert!(TUNE.songs() == 4 && TUNE.address() == 0xA000);
    let text = |t: sound::SidText| {
        let mut w = Text([0; 32], 0);
        write!(w, "{t}").unwrap();
        w
    };
    assert!(text(TUNE.title()).0.starts_with(b"Test\0") && text(TUNE.author()).0.starts_with(b"VICEBOOT\0") && text(TUNE.released()).0.starts_with(b"2026 c64-rs\0"));
    // The files that can't play.
    let says = |f: &'static [u8], word: &str| match SidTune::parse(f) {
        Ok(_) => false,
        // `contains` would cost 5 KB.
        Err(why) => why.as_bytes().windows(word.len()).any(|w| w == word.as_bytes()),
    };
    static REAL: [u8; FILE.len()] = with([(0, b'R')]);
    static NOTES: [u8; FILE.len()] = with([(0x77, 5)]);
    static AMIGA: [u8; FILE.len()] = with([(0x77, 6)]);
    static STEREO: [u8; FILE.len()] = with([(5, 3), (0x7A, 0x42)]);
    static NO_PLAY: [u8; FILE.len()] = with([(12, 0), (13, 0)]);
    static OTHER: [u8; FILE.len()] = with([(3, b'X')]);
    assert!(says(&REAL, "RSID") && says(&NOTES, "Sidplayer") && says(&AMIGA, "Amiga") && says(&STEREO, "three SIDs"));
    assert!(says(&NO_PLAY, "interrupt of its own") && says(&OTHER, "isn't a .sid file") && says(&FILE[..0x50], "isn't") && says(&[], "isn't"));
}

c64_test::tests!(header);
