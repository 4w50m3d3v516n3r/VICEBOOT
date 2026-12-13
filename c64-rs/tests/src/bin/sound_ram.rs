//! c64::sound in a program without the KERNAL.
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io);

fn a_tune_without_the_kernal() {
    static TUNE: Tune = Tune::new(300, &[Part::new(Instrument::ORGAN, notes!("C4:10"))]).once();
    sound::play_tune(&TUNE);
    sound::start_note(Voice::V3, Instrument::ORGAN, Note::new("A4"));
    let mut frames = 0;
    while sound::is_tune_playing() && frames < 200 {
        vic::wait_frames(1);
        frames += 1;
    }
    // 10 beats of 12 ticks: 2 seconds, and a little.
    c64_test::log!("{} frames ... ", frames);
    assert!(frames >= 100 && frames <= 106 && sid::ENV3.read() > 0xC0);
    irq::uninstall();
    vic::wait_frames(5); // the envelope bug: the release can be late
    assert!(sid::ENV3.read() == 0);
    sound::play(Effect::COIN);
    vic::wait_frames(5);
    assert!(sid::ENV3.read() != 0);
}

c64_test::tests!(a_tune_without_the_kernal);
