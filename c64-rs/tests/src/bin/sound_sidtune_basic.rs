//! c64::sound::SidTune at $A000, under BASIC's ROM, while the program calculates with BASIC.
#![no_std]
#![no_main]

use c64::prelude::*;

static TUNE: SidTune = SidTune::new(include_bytes!("../../tunes/test.sid"));

fn calls() -> u8 {
    mem::ram_read(0xA007)
}

/// BASIC's calculations and the tune under its ROM at the same time.
fn beside_basic() {
    // (BASIC's roots aren't exact: SQR(9) isn't 3. So the same without music says what is right.)
    let quiet: [Float; 60] = core::array::from_fn(|i| Float::from(i as i16).sqrt());
    TUNE.play_song(2);
    for (i, q) in quiet.iter().enumerate() {
        assert!(Float::from(i as i16).sqrt() == *q, "{}", i);
    }
    assert!(calls() > 20);
    sound::stop();
}

/// The same while the program has BASIC's ROM before the tune.
fn with_basic_switched_in() {
    TUNE.play_song(2);
    let (c, changed) = (calls(), mem::ram_read(0xA009));
    // As after mem::prepare!(mem::Config::BasicIoKernal).
    // SAFETY: the program ends below $A000, checked by the tune.
    unsafe { mem::switch(mem::Config::BasicIoKernal) };
    vic::wait_frames(10);
    assert!(mem::current() == mem::Config::BasicIoKernal);
    unsafe { mem::switch(mem::Config::IoKernal) };
    // 9 to 10 frames of 2.4 calls. $A009: what $01 was for the tune.
    assert!(calls().wrapping_sub(c) >= 20 && changed & 1 == 0 && mem::ram_read(0xA009) & 1 == 0);
    sound::stop();
}

/// What starts a song says which address of the program's zero page it has changed, and repairs it.
fn the_zero_page_is_repaired() {
    unsafe extern "C" {
        static mut c64_sound_init: u16;
        static mut c64_sound_play: u16;
        fn c64_sound_first(song: u8) -> u8;
    }
    // init: inc $8f, rts. play: inc $80, dec $8e, rts. No program of ours reaches that far.
    let code = [0xE6, 0x8F, 0x60, 0xE6, 0x80, 0xC6, 0x8E, 0x60];
    sound::stop();
    vic::wait_frames(3);
    mem::ram_copy_in(0xA000, &code);
    for a in [0x80, 0x8E, 0x8F] {
        // SAFETY: nothing of ours is there. (mem::ram_write refuses the zero page.)
        unsafe { core::ptr::write_volatile(a as *mut u8, 0x55) };
    }
    // SAFETY: no music plays; the routines are these.
    let first = mem::without_irqs(|| unsafe {
        (c64_sound_init, c64_sound_play) = (0xA000, 0xA003);
        c64_sound_first(0)
    });
    assert!(first == 0x80, "{}", first);
    for a in [0x80, 0x8E, 0x8F] {
        assert!(mem::ram_read(a) == 0x55, "{}", a);
    }
}

c64_test::tests!(beside_basic, with_basic_switched_in, the_zero_page_is_repaired);
