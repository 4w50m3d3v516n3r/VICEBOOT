//! c64::sound: what reaches the SID, on PAL and NTSC. The runner compares the writes with VICE's record.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::{expect_sid_writes, log};

fn jiffy() -> u8 {
    mem::ram_read(0xA2)
}

/// `n` ticks of the player, and it is done with the last one.
fn ticks(n: u8) {
    for _ in 0..n {
        let j = jiffy();
        while jiffy() == j {}
    }
}

/// The SID's number for a tone.
fn f(hz: u32) -> (u8, u8) {
    // In hundredths of a Hertz: sid::frequency has whole ones only.
    let n = (hz as u64 * 16_777_216 / 100 * 2 / kernal::clock_hz() as u64 + 1) / 2;
    (n as u8, (n >> 8) as u8)
}

const REED: Instrument = Instrument::new(Wave::Pulse).pulse_width(0x234).envelope(1, 2, 3, 2);

fn first_sound() {
    let (lo, hi) = f(88000);
    let mut all = [(0, 0); 25 + 1 + 7 + 1 + 3];
    for (r, w) in all.iter_mut().enumerate().take(25) {
        w.0 = r as u8;
    }
    all[25] = (24, 15);
    all[26..].copy_from_slice(&[(14, lo), (15, hi), (16, 0), (17, 8), (19, 0), (20, 0xF5), (18, 0x11), (18, 0x10), (19, 0), (20, 0), (18, 0x10)]);
    expect_sid_writes(&all);
    sound::play(Effect::BEEP);
    ticks(25);
}

/// All tones, against numbers in hundredths of a Hertz.
fn tones() {
    // An octave: C4 to B4, and down and up from there.
    const OCTAVE: [u32; 12] = [26163, 27718, 29366, 31113, 32963, 34923, 36999, 39200, 41530, 44000, 46616, 49388];
    let c4 = Note::new("C4");
    for octave in 0..8u8 {
        for (i, &hz) in OCTAVE.iter().enumerate() {
            let n = 12 * octave as i8 + i as i8 - 48;
            if n + 48 > 94 {
                break;
            }
            let hz = if octave >= 4 { hz << (octave - 4) } else { hz >> (4 - octave) };
            sound::start_note(Voice::V3, Instrument::new(Wave::Sawtooth).envelope(0, 0, 15, 0), c4.up(n));
            ticks(1);
            while sid::ENV3.read() < 0xF0 {}
            // The number itself can't be read. OSC3 shows bits 16 to 23 of what the SID adds it to: they go around `hz` times per second.
            let turns = count_turns();
            // In 20,000 cycles.
            let want = (hz as u64 * 20_000 / kernal::clock_hz() as u64) as u16;
            assert!(turns.abs_diff(want) <= 10 + want / 200, "octave {} note {}: {} and not {} hundredths", octave, i, turns, want);
            sound::end_note(Voice::V3);
        }
    }
    sound::stop();
    ticks(4);
}

/// How many waves the sawtooth of voice 3 has in 20,000 cycles, in hundredths.
fn count_turns() -> u16 {
    mem::without_irqs(|| {
        use c64::cia::{CIA2, ControlA};
        CIA2.set_timer_a(20_000);
        let (first, mut last, mut sum) = (sid::OSC3.read(), 0u8, 0u32);
        last += first;
        CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
        while CIA2.control_a().read().contains(ControlA::START) {
            let now = sid::OSC3.read();
            sum += now.wrapping_sub(last) as u32;
            last = now;
        }
        (sum * 100 / 256) as u16
    })
}

fn slide_and_then() {
    const E: Effect = Effect::new(REED, Note::new("A4"), 3).slide(-0x100).then(Note::new("A5"), 2);
    let (lo, hi) = f(44000);
    let (lo5, hi5) = f(88000);
    expect_sid_writes(&[
        (14, lo), (15, hi), (16, 0x34), (17, 2), (19, 0x12), (20, 0x32), (18, 0x41), // the note
        (14, lo), (15, hi - 1), (14, lo), (15, hi - 2), // the slide
        (14, lo5), (15, hi5), (14, lo5), (15, hi5 - 1), // the second note
        (18, 0x40), (19, 0), (20, 0), (18, 0x40),
    ]);
    sound::play(E);
    ticks(15);
}

/// A tone that slides stops at the SID's highest and lowest number.
fn slide_to_the_end() {
    const UP: Effect = Effect::new(REED, Note::new("A7"), 3).slide(0x3000);
    const DOWN: Effect = Effect::new(REED, Note::new("C1"), 3).slide(-0x7FFF);
    for (e, hz, end) in [(UP, 352000, 0xFF), (DOWN, 3270, 0)] {
        let (lo, hi) = f(hz);
        expect_sid_writes(&[
            (14, lo), (15, hi), (16, 0x34), (17, 2), (19, 0x12), (20, 0x32), (18, 0x41), //
            (14, end), (15, end), (14, end), (15, end), //
            (18, 0x40), (19, 0), (20, 0), (18, 0x40),
        ]);
        sound::play(e);
        ticks(12);
    }
}

fn notes_by_hand() {
    let (lo, hi) = f(44000);
    expect_sid_writes(&[(0, lo), (1, hi), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41)]);
    sound::start_note(Voice::V1, REED, Note::new("A4"));
    ticks(20); // it holds
    // Again: first the envelope goes to zero.
    expect_sid_writes(&[(5, 0), (6, 0), (4, 0x40), (0, lo), (1, hi), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41)]);
    sound::start_note(Voice::V1, REED, Note::new("A4"));
    ticks(5);
    expect_sid_writes(&[(4, 0x40), (5, 0), (6, 0), (4, 0x40)]);
    sound::end_note(Voice::V1);
    sound::end_note(Voice::V2); // nothing there
    ticks(8);
    // On and off in the same tick: one tick long.
    expect_sid_writes(&[(7, lo), (8, hi), (9, 0x34), (10, 2), (12, 0x12), (13, 0x32), (11, 0x41), (11, 0x40), (12, 0), (13, 0), (11, 0x40)]);
    sound::start_note(Voice::V2, REED, Note::new("A4"));
    sound::end_note(Voice::V2);
    ticks(10);
}

fn a_tune() {
    // 300 beats per minute: 12 ticks are a beat.
    static TUNE: Tune = Tune::new(300, &[Part::new(REED, notes!("A4 | -:1/2 A5:1/2")), Part::new(REED, notes!("A4:2"))]).once();
    assert!(!sound::is_tune_playing());
    let (lo, hi) = f(44000);
    let (lo5, hi5) = f(88000);
    expect_sid_writes(&[
        (0, lo), (1, hi), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41), //
        (7, lo), (8, hi), (9, 0x34), (10, 2), (12, 0x12), (13, 0x32), (11, 0x41), //
        (4, 0x40), (5, 0), (6, 0), (4, 0x40), // the pause
        (0, lo5), (1, hi5), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41), //
        (4, 0x40), (11, 0x40), (5, 0), (6, 0), (4, 0x40), (12, 0), (13, 0), (11, 0x40),
    ]);
    ticks(1);
    sound::play_tune(&TUNE);
    assert!(sound::is_tune_playing());
    let start = jiffy();
    while sound::is_tune_playing() {}
    let took = jiffy().wrapping_sub(start);
    log!("{} ticks ... ", took);
    assert!(took == 26 || took == 27); // 2 beats, and 2 ticks before the first
    ticks(8);
}

/// A short part begins again by itself, here with a pause: the note before it fades and isn't cut off.
fn a_short_part() {
    static TUNE: Tune = Tune::new(300, &[Part::new(REED, notes!("- A4")), Part::new(REED, notes!("A4:4"))]).once();
    let (lo, hi) = f(44000);
    let one = [(0, lo), (1, hi), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41)];
    let two = [(7, lo), (8, hi), (9, 0x34), (10, 2), (12, 0x12), (13, 0x32), (11, 0x41)];
    let mut want = [(0, 0); 7 + 7 + 4 + 7 + 8];
    want[..7].copy_from_slice(&two);
    want[7..14].copy_from_slice(&one);
    want[14..18].copy_from_slice(&[(4, 0x40), (5, 0), (6, 0), (4, 0x40)]);
    want[18..25].copy_from_slice(&one);
    want[25..].copy_from_slice(&[(4, 0x40), (11, 0x40), (5, 0), (6, 0), (4, 0x40), (12, 0), (13, 0), (11, 0x40)]);
    expect_sid_writes(&want);
    sound::play_tune(&TUNE);
    while sound::is_tune_playing() {}
    ticks(8);
}

fn round_and_round() {
    static TUNE: Tune = Tune::new(300, &[Part::new(REED, notes!("A4:1/2 A5:1/2"))]);
    let a4 = { let (lo, hi) = f(44000); [(0, lo), (1, hi), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41)] };
    let a5 = { let (lo, hi) = f(88000); [(0, lo), (1, hi), (2, 0x34), (3, 2), (5, 0x12), (6, 0x32), (4, 0x41)] };
    let rest = [(5, 0), (6, 0), (4, 0x40)];
    let mut want = [(0, 0); 5 * 7 + 5 * 3 + 1];
    let mut n = 0;
    for i in 0..5 {
        want[n..n + 7].copy_from_slice(if i % 2 == 0 { &a4 } else { &a5 });
        n += 7;
        if i == 4 {
            want[n] = (4, 0x40);
            n += 1;
        }
        want[n..n + 3].copy_from_slice(&rest);
        n += 3;
    }
    expect_sid_writes(&want);
    sound::play_tune(&TUNE);
    ticks(3 + 4 * 6 + 2);
    sound::stop_tune();
    assert!(!sound::is_tune_playing());
    ticks(8);
}

/// An effect takes the voice of the last part, and the tune takes it back.
fn borrowing() {
    const LOW: Instrument = Instrument::new(Wave::Triangle).envelope(0, 0, 15, 0);
    static TUNE: Tune = Tune::new(300, &[Part::new(LOW, notes!("A4:4")), Part::new(LOW, notes!("A4:4")), Part::new(LOW, notes!("A4 A4 A4 A4"))]).once();
    let (lo, hi) = f(44000);
    let (lo5, hi5) = f(88000);
    let note = |v: u8, ctrl: u8| [(v, lo), (v + 1, hi), (v + 2, 0), (v + 3, 8), (v + 5, 0), (v + 6, 0xF0), (v + 4, ctrl)];
    let rest = [(19, 0), (20, 0), (18, 0x10)];
    let mut want = [(0, 0); 21 + 3 + 7 + 4 + 14 + 3 + 3 + 9];
    let mut n = 0;
    let mut add = |w: &[(u8, u8)]| {
        want[n..n + w.len()].copy_from_slice(w);
        n += w.len();
    };
    add(&note(0, 0x11));
    add(&note(7, 0x11));
    add(&note(14, 0x11));
    add(&rest); // the effect wants it
    add(&[(14, lo5), (15, hi5), (16, 0), (17, 8), (19, 0), (20, 0xF5), (18, 0x11)]);
    add(&[(18, 0x10), (19, 0), (20, 0), (18, 0x10)]); // it is over; beat 2 went by without us
    add(&note(14, 0x11));
    add(&rest);
    add(&note(14, 0x11));
    add(&[(4, 0x10), (11, 0x10), (18, 0x10)]);
    add(&[(5, 0), (6, 0), (4, 0x10), (12, 0), (13, 0), (11, 0x10), (19, 0), (20, 0), (18, 0x10)]);
    assert!(n == want.len());
    expect_sid_writes(&want);
    sound::play_tune(&TUNE);
    ticks(8);
    sound::play(Effect::BEEP);
    while sound::is_tune_playing() {}
    ticks(5);
}

/// Effects don't interrupt the program's notes; stop() ends everything, also what waits.
fn held_and_stopped() {
    const LOW: Instrument = Instrument::new(Wave::Triangle).envelope(0, 0, 15, 0);
    for v in Voice::ALL {
        sound::start_note(v, LOW, Note::new("A4"));
    }
    ticks(2);
    expect_sid_writes(&[(24, 7), (5, 0), (6, 0), (4, 0x10), (12, 0), (13, 0), (11, 0x10), (19, 0), (20, 0), (18, 0x10)]);
    for _ in 0..20 {
        sound::play(Effect::BEEP); // more than the queue holds, and no voice for them
    }
    sound::set_volume(7);
    ticks(2);
    sound::play(Effect::BEEP);
    sound::stop();
    ticks(8);
}

/// The sound goes on without the KERNAL's clock, and ends with the interrupts.
fn to_the_end() {
    sound::start_note(Voice::V3, Instrument::ORGAN, Note::new("A4"));
    irq::set_kernal_tick(false);
    let j = jiffy();
    vic::wait_frames(4);
    assert!(sid::ENV3.read() > 0x40 && jiffy() == j);
    irq::set_kernal_tick(true);
    ticks(1);
    irq::uninstall();
    vic::wait_frames(5); // the envelope bug: the release can be late
    assert!(sid::ENV3.read() == 0 && !sound::is_tune_playing());
    // And it begins again by itself.
    sound::start_note(Voice::V3, Instrument::ORGAN, Note::new("A4"));
    ticks(4);
    assert!(sid::ENV3.read() > 0x40);
}

c64_test::tests!(first_sound, tones, slide_and_then, slide_to_the_end, notes_by_hand, a_tune, a_short_part, round_and_round, borrowing, held_and_stopped, to_the_end);
