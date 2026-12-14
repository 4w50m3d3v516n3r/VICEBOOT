//! c64::sound beside raster interrupts: it doesn't delay them, and it bears calls from a handler. Notes begin
//! reliably.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::log;

zero_page! {
    static EARLIEST: u8 = 255;
    static LATEST: u8 = 0;
    static CALLS: u8 = 0;
    static PLAY: bool = false;
}

extern "C" fn watch() {
    let line = vic::RASTER.read();
    EARLIEST.set(EARLIEST.get().min(line));
    LATEST.set(LATEST.get().max(line));
    let n = CALLS.get().wrapping_add(1);
    CALLS.set(n);
    if PLAY.get() && n % 2 == 0 {
        sound::play(Effect::HIT);
    }
}
static TABLE: [Raster; 4] = [Raster::new(50, watch), Raster::new(100, watch), Raster::new(150, watch), Raster::new(200, watch)];
static ONE: [Raster; 1] = [Raster::new(100, watch)];

static TUNE: Tune = Tune::new(300, &[
    Part::new(Instrument::PIANO, notes!("C4:1/6 E4:1/6 G4:1/6")),
    Part::new(Instrument::BASS, notes!("C2:1/4 C3:1/4")),
    Part::new(Instrument::DRUM, notes!("C4:1/4")),
]);

fn on_time() {
    irq::set_rasters(&ONE);
    vic::wait_frames(200);
    let (from, to) = (EARLIEST.get(), LATEST.get());
    EARLIEST.set(255);
    LATEST.set(0);
    sound::play_tune(&TUNE);
    for _ in 0..40 {
        sound::play(Effect::LASER);
        vic::wait_frames(10);
    }
    let (from2, to2) = (EARLIEST.get(), LATEST.get());
    log!("line {} to {}, with music {} to {} ... ", from, to, from2, to2);
    assert!(to2 <= to + 1 && from2 >= from);

    // A tune from a file: 4000 cycles per call, 60 lines. Only while it starts, interrupts are blocked.
    static SID: SidTune = SidTune::new(include_bytes!("../../tunes/test.sid")).with_effects();
    SID.play_song(4);
    vic::wait_frames(2);
    EARLIEST.set(255);
    LATEST.set(0);
    for _ in 0..40 {
        sound::play(Effect::LASER);
        vic::wait_frames(10);
    }
    let (from3, to3) = (EARLIEST.get(), LATEST.get());
    log!("a SID tune {} to {} ... ", from3, to3);
    assert!(to3 <= to + 1 && from3 >= from);
    sound::stop();
}

/// Wishes from the program and a handler that interrupts it and the player.
fn everybody_at_once() {
    irq::set_rasters(&TABLE);
    PLAY.set(true);
    for i in 0..1500u16 {
        match i % 8 {
            0 => sound::play_tune(&TUNE),
            1 => sound::start_note(Voice::V1, Instrument::PIANO, Note::new("C4")),
            2 => sound::end_note(Voice::V1),
            3 if i % 64 == 3 => sound::stop(),
            _ => sound::play(Effect::LASER),
        }
        for _ in 0..i % 37 {
            core::hint::black_box(i);
        }
    }
    PLAY.set(false);
    irq::set_rasters(&[]);
    sound::stop();
    vic::wait_frames(10);
    // The queue still works, and nothing sounds.
    assert!(sid::ENV3.read() == 0 && !sound::is_tune_playing());
}

/// Each note is there 2 ticks after its call is seen, whatever sounded before: the SID's envelope bug would
/// make some of them up to 33 ms late.
fn reliable() {
    let jiffy = || mem::ram_read(0xA2);
    let sounds = [Instrument::PIANO, Instrument::STRINGS, Instrument::BELL, Instrument::BASS, Instrument::DRUM];
    let mut late = 0;
    for i in 0..120u16 {
        // Attack 0: full loudness after 2 ms. We look about 6 ms after the note.
        sound::start_note(Voice::V3, Instrument::new(Wave::Triangle).envelope(0, 0, 15, 0), Note::new("C4"));
        let j = jiffy();
        while jiffy().wrapping_sub(j) < 3 {}
        for _ in 0..400 {
            core::hint::black_box(sid::ENV3.read());
        }
        late += (sid::ENV3.read() < 0xE0) as u8;
        sound::start_note(Voice::V3, sounds[i as usize % 5], Note::new("C4"));
        vic::wait_frames(i % 7 + 4);
        if i % 2 == 0 {
            sound::end_note(Voice::V3);
            vic::wait_frames(i % 5);
        }
    }
    log!("{} late ... ", late);
    assert!(late == 0);
}

c64_test::tests!(on_time, everybody_at_once, reliable);
