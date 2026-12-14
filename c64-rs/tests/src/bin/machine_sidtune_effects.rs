//! c64::sound::SidTune and the SID: the music alone, and with sound effects beside it, on PAL and NTSC. The tune is
//! tests/tunes/test.s.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::expect_sid_writes;

static FILE: [u8; include_bytes!("../../tunes/test.sid").len()] = *include_bytes!("../../tunes/test.sid");
static TUNE: SidTune = SidTune::new(&FILE);

fn peek(a: u16) -> u8 {
    mem::ram_read(a)
}

/// How often the tune has been called.
fn calls() -> u16 {
    mem::without_irqs(|| peek(0xA007) as u16 | (peek(0xA008) as u16) << 8)
}

/// Without `with_effects` the music has the SID for itself.
fn alone() {
    TUNE.play_song(1);
    let c = calls();
    while calls() == c {}
    let n = calls() as u8;
    let moment = |n: u8| {
        let v = |r: u8| [(r, n), (r + 1, 8), (r + 6, 0xF0), (r + 4, 0x11)];
        let mut all = [(0, 0); 14];
        all[..4].copy_from_slice(&v(14));
        all[4..8].copy_from_slice(&v(7));
        all[8..12].copy_from_slice(&v(0));
        all[12..].copy_from_slice(&[(24, 0x1C), (22, 5)]);
        all
    };
    // Nothing in between, either. The announcement takes the time of 26 calls, so it is about later ones.
    let first = n + 60;
    let mut four = [(0, 0); 56];
    for i in 0..4 {
        four[i * 14..][..14].copy_from_slice(&moment(first + i as u8));
    }
    expect_sid_writes(&four);
    assert!((calls() as u8) < first, "announced too late: {}", calls());
    while calls() as u8 != first {}
    sound::play(Effect::BEEP);
    while calls() as u8 != first + 5 {}
    sound::stop();
    vic::wait_frames(2);
}

/// An effect takes voice 3 and gives it back; the program sets the volume.
fn with_effects() {
    static SHARED: SidTune = SidTune::new(&FILE).with_effects();
    // It is heard from its first moment on.
    vic::wait_frames(6);
    assert!(sid::ENV3.read() == 0);
    SHARED.play_song(1);
    while sid::ENV3.read() == 0 && calls() == 1 {}
    assert!(calls() == 1, "the first moment wasn't heard");
    // What only looks like it is as before.
    for (i, b) in [0x8D, 0x00, 0xD5, 0x8D, 0x19, 0xD4, 0xAD, 0x00, 0xD4].into_iter().enumerate() {
        assert!(peek(0xA00A + i as u16) == b);
    }
    sound::set_volume(7);
    let c = calls();
    while calls() == c {}
    let n = calls() as u8;
    let voice = |r: u8, n: u8| [(r + 6, 0xF0), (r + 5, 0), (r + 4, 0x11), (r + 3, 0), (r + 2, 0), (r + 1, 8), (r, n)];
    let rest = [(21, 0), (22, 5), (23, 0), (24, 0x17)];
    let mut all = [(0, 0); 25];
    all[..7].copy_from_slice(&voice(14, n + 1));
    all[7..14].copy_from_slice(&voice(7, n + 1));
    all[14..21].copy_from_slice(&voice(0, n + 1));
    all[21..].copy_from_slice(&rest);
    expect_sid_writes(&all);
    while calls() as u8 != n + 2 {}
    // The effect: the voice rests first, and the music plays on the other two.
    let mut two = [(0, 0); 18];
    let m = calls() as u8 + 1;
    two[..7].copy_from_slice(&voice(7, m));
    two[7..14].copy_from_slice(&voice(0, m));
    two[14..].copy_from_slice(&rest);
    sound::play(Effect::new(Instrument::new(Wave::Triangle).envelope(0, 0, 15, 0), Note::new("A4"), 10));
    expect_sid_writes(&[(19, 0), (20, 0), (18, 0x10)]);
    while calls() as u8 != m + 20 {}
    // It is over, and voice 3 belongs to the music again.
    let m = calls() as u8 + 1;
    let mut three = [(0, 0); 7];
    three.copy_from_slice(&voice(14, m));
    expect_sid_writes(&three);
    while calls() as u8 != m + 2 {}
    assert!(sid::ENV3.read() > 0);
    sound::stop();
    vic::wait_frames(2);
}

c64_test::tests!(alone, with_effects);
