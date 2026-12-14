//! c64::sound::SidTune and everybody else who needs memory: mem::claim, the stack's measurement. (Pictures: gfx_keep,
//! sound_sidtune_picture_fail.)
#![no_std]
#![no_main]

use c64::prelude::*;

static FILE: [u8; include_bytes!("../../tunes/test.sid").len()] = *include_bytes!("../../tunes/test.sid");
static TUNE: SidTune = SidTune::new(&FILE);

fn a_place_for_itself() {
    TUNE.play_song(1);
    assert!(mem::is_kept(0xA000, 8000) && mem::is_kept(0xA07E, 1) && !mem::is_kept(0xA07F, 1) && !mem::is_kept(0x9FFF, 1));
    assert!(mem::is_claimed(0xA000, 1));
    // claim stops before it.
    assert!(mem::free_low() == 0xA000 - mem::program_end() && mem::try_claim(mem::free_low() + 1).is_none());
    let all = mem::claim(mem::free_low()).into_slice(0xEE);
    assert!(all.last() == Some(&0xEE));
    // The measurement of the stack begins behind it.
    mem::paint_stack();
    for (i, b) in FILE[0x7E..].iter().enumerate() {
        // Except for the tune's four variables.
        assert!((6..10).contains(&i) || mem::ram_read(0xA000 + i as u16) == *b, "byte {}", i);
    }
    vic::wait_frames(5);
    let stack = mem::stack_used();
    c64_test::log!("{} bytes of stack ... ", stack);
    assert!(stack > 0 && stack < mem::STACK_RESERVE);
    assert!(sound::is_tune_playing());
    // The same one again, with everything claimed.
    TUNE.play();
    sound::stop();
}

c64_test::tests!(a_place_for_itself);
