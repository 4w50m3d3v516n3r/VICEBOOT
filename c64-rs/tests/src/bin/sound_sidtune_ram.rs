//! c64::sound::SidTune at $E000, in a program without the KERNAL.
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io);

static TUNE: SidTune = SidTune::new(include_bytes!("../../tunes/test_e000.sid"));

fn calls() -> u8 {
    mem::ram_read(0xE007)
}

fn under_the_kernal() {
    for song in [1, 2] {
        TUNE.play_song(song);
        assert!(mem::ram_read(0xE006) == song as u8 - 1 && sound::is_tune_playing());
        // Start at a frame's beginning: from somewhere inside one, 50 frames would be 49 to 50 frames long
        // (117.6 to 120 calls of song 2).
        vic::wait_frames(1);
        let before = calls();
        vic::wait_frames(50);
        let n = calls() - before;
        // Once per frame on PAL; every 8193 cycles.
        c64_test::log!("{} calls ... ", n);
        assert!(if song == 1 { n >= 49 && n <= 51 } else { n >= 118 && n <= 121 });
    }
    sound::stop_tune();
    vic::wait_frames(6);
    let c = calls();
    vic::wait_frames(5);
    assert!(calls() == c && sid::ENV3.read() == 0);
    // Nobody else gets that memory now.
    assert!(mem::try_claim_under_kernal().is_none());
}

c64_test::tests!(under_the_kernal);
