//! c64::sound::SidTune: the speed, the memory, the timer, on PAL and NTSC. The tune is
//! tests/tunes/test.s.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::log;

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

fn peek(a: u16) -> u8 {
    mem::ram_read(a)
}

/// How often the tune has been called.
fn calls() -> u16 {
    mem::without_irqs(|| peek(0xA007) as u16 | (peek(0xA008) as u16) << 8)
}

fn jiffies() -> u16 {
    mem::without_irqs(|| peek(0xA2) as u16 | (peek(0xA1) as u16) << 8)
}

/// The clock cycles of 100 calls, and how many interrupts the KERNAL had meanwhile.
fn speed(t: &SidTune, song: u16) -> (u32, u16) {
    use c64::cia::{CIA2, ControlA, ControlB};
    t.play_song(song);
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    let c = calls();
    while calls() == c {}
    let (c, j) = (calls(), jiffies());
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    while calls() < c + 100 {}
    CIA2.control_a().write(ControlA::empty());
    let j = jiffies() - j;
    (((0xFFFF - CIA2.timer_b()) as u32) << 16 | (0xFFFF - CIA2.timer_a()) as u32, j)
}

fn at_its_speed() {
    static AMERICAN: [u8; FILE.len()] = with([(0x77, 8)]);
    static EVERYWHERE: [u8; FILE.len()] = with([(0x77, 12)]);
    static NTSC: SidTune = SidTune::new(&AMERICAN);
    static BOTH: SidTune = SidTune::new(&EVERYWHERE);
    let pal = kernal::is_pal();
    // Cycles of a frame where the tune comes from, in this C64's cycles; of the KERNAL's interrupt.
    let (europe, america, sixty) = if pal { (19656, 16469, 16422) } else { (20404, 17095, 17046) };
    for (t, song, want) in [(&TUNE, 1, europe), (&NTSC, 1, america), (&BOTH, 1, if pal { europe } else { america }), (&TUNE, 2, 8193)] {
        let (cycles, kernal) = speed(t, song);
        log!("{} {} ... ", cycles, kernal);
        assert!(cycles.abs_diff(want * 100) < 1000, "{}, not {}00", cycles, want);
        assert!((kernal as u32 * sixty).abs_diff(cycles) < 2 * sixty, "KERNAL: {}", kernal);
    }
    sound::stop();
}

fn songs_and_memory() {
    TUNE.play(); // the header says: the second song
    assert!(peek(0xA006) == 1 && sound::is_tune_playing() && calls() >= 1);
    TUNE.play_song(4);
    assert!(peek(0xA006) == 3);
    // The last song there can be: 256, the tune gets 255 (it overflowed once: `256 as u8 - 1`).
    static MANY: [u8; FILE.len()] = with([(0x0E, 1), (0x0F, 0)]);
    static ALL_SONGS: SidTune = SidTune::new(&MANY);
    assert!(ALL_SONGS.songs() == 256);
    ALL_SONGS.play_song(256);
    assert!(peek(0xA006) == 255);
    TUNE.play_song(4);
    // BASIC's ROM is out of the way when it plays, and the memory is taken.
    assert!(peek(0xA009) & 1 == 0 && mem::free_low() < 0xA000 - mem::program_end() + 1);
    let from = mem::program_end();
    assert!(mem::free_low() == 0xA000 - from);
    vic::wait_frames(3);
    let before = calls();
    sound::stop_tune();
    assert!(!sound::is_tune_playing());
    vic::wait_frames(6);
    let c = calls();
    assert!(c - before <= 2 && sid::ENV3.read() == 0);
    vic::wait_frames(4);
    assert!(calls() == c);
    // The program's own stays what it was, when the tune has the zero page's end.
    static PRG: [u8; FILE.len() - 0x7C] = {
        let f = *include_bytes!("../../tunes/test.sid");
        let mut p = [0; FILE.len() - 0x7C];
        let mut i = 0;
        while i < p.len() {
            p[i] = f[0x7C + i];
            i += 1;
        }
        p
    };
    static SAME: SidTune = SidTune::from_prg(&PRG);
    assert!(SAME.address() == 0xA000 && SAME.songs() == 256);
    SAME.play();
    assert!(peek(0xA006) == 0 && sound::is_tune_playing());
}

/// Stopped at any time after its beginning, no note hangs.
fn stops_at_once() {
    for frames in 0..5 {
        TUNE.play_song(1);
        vic::wait_frames(frames);
        while sid::ENV3.read() == 0 {}
        sound::stop_tune();
        vic::wait_frames(6);
        assert!(sid::ENV3.read() == 0, "it hangs, stopped after {} frames", frames);
    }
}

/// The KERNAL's timer is as before.
fn the_timer_comes_back() {
    let sixty = || {
        let j = jiffies();
        let frames = if kernal::is_pal() { 100 } else { 120 };
        vic::wait_frames(frames);
        jiffies() - j
    };
    TUNE.play_song(2);
    vic::wait_frames(5);
    sound::stop_tune();
    vic::wait_frames(5);
    let n = sixty();
    assert!(n >= 117 && n <= 121, "{}", n);
    TUNE.play_song(2);
    irq::uninstall();
    let n = sixty();
    assert!(n >= 117 && n <= 121, "{}", n);
}

/// A tune of ours after it, and it after a tune of ours.
fn one_after_the_other() {
    static OURS: Tune = Tune::new(120, &[Part::new(Instrument::ORGAN, notes!("C4:10"))]).once();
    TUNE.play_song(1);
    sound::play_tune(&OURS);
    vic::wait_frames(3);
    let c = calls();
    vic::wait_frames(3);
    assert!(sound::is_tune_playing() && calls() == c);
    sound::play(Effect::BEEP);
    sound::stop_tune(); // in the queue, when the next one begins
    TUNE.play_song(1);
    vic::wait_frames(10);
    assert!(sound::is_tune_playing() && calls() >= 8);
    sound::stop();
    vic::wait_frames(2);
    assert!(!sound::is_tune_playing());
}

c64_test::tests!(at_its_speed, songs_and_memory, stops_at_once, the_timer_comes_back, one_after_the_other);
