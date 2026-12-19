//! The program's side of the player. The player itself is asm/player.s: c64-irq calls it 60 times per second, and
//! only it writes to the voices. The program leaves its wishes in a queue.

use crate::notes::{Effect, Instrument, Note, TONES, Tune};
use c64_irq::critical;
use c64_sys::sid::{self, Voice};

unsafe extern "C" {
    static mut c64_sound_slots: [Slot; ROOM as usize];
    static mut c64_sound_done: u8;
    static mut c64_sound_over: u8;
    fn c64_sound_tick();
    fn c64_sound_reset(ntsc: bool);
    static mut c64_sound_music: u8;
    static mut c64_sound_volume: u8;
    fn c64_sound_kernal_timer();
}

/// The SID's numbers for B6 to A#7, on PAL and NTSC; each octave lower is half of it.
const HIGH: [[u16; 12]; 2] = [
    [33640, 35641, 37760, 40005, 42384, 44904, 47574, 50403, 53401, 56576, 59940, 63504],
    [32407, 34334, 36376, 38539, 40831, 43259, 45831, 48556, 51444, 54503, 57743, 61177],
];

/// All tones for the player: the low bytes of PAL, the high ones, then those of NTSC.
#[unsafe(no_mangle)]
static c64_sound_tones: [[u8; TONES]; 4] = {
    let mut t = [[0; TONES]; 4];
    let mut n = 0;
    while n < TONES {
        let (down, tone) = (7 - (n + 1) / 12, (n + 1) % 12);
        let mut s = 0;
        while s < 2 {
            let f = (HIGH[s][tone] as u32 * 2 >> down).div_ceil(2); // rounded
            t[2 * s][n] = f as u8;
            t[2 * s + 1][n] = (f >> 8) as u8;
            s += 1;
        }
        n += 1;
    }
    t
};

#[derive(Clone, Copy)]
enum Wish {
    Play(Effect),
    Start(Voice, Effect),
    End(Voice),
    /// With its number, see [`STARTED`].
    Tune(Option<&'static Tune>, u8),
    Silence,
}

/// The queue's size, a power of two.
const ROOM: u8 = 8;
/// So many effects at most: the rest is for the other wishes.
const ROOM_FOR_EFFECTS: u8 = 5;

/// A wish as the player reads it.
#[repr(C)]
struct Slot {
    /// 0: empty. Written last.
    kind: u8,
    /// The voice, or the tune's number.
    who: u8,
    what: What,
    _unused: [u8; 3],
}

#[repr(C)]
union What {
    effect: Effect,
    tune: Option<&'static Tune>,
}

#[cfg(target_pointer_width = "16")] // the documentation is made on a PC
const _: () = assert!(size_of::<Slot>() == 16);

/// Counts the slots that the program has reserved; `c64_sound_done` those the player is done with. Both go round.
static mut RESERVED: u8 = 0;
/// Counts the tunes that the program has started; `c64_sound_over` is the number of the last one that is over.
static mut STARTED: u8 = 0;

/// Reads or writes a byte that the program, its handlers and the player share.
macro_rules! shared {
    ($place:expr) => {
        // SAFETY: one byte, so nobody sees half of it.
        unsafe { core::ptr::addr_of!($place).read_volatile() }
    };
    ($place:expr, $value:expr) => {{
        let value = $value;
        // SAFETY: as above.
        unsafe { core::ptr::addr_of_mut!($place).write_volatile(value) }
    }};
}

/// Puts a wish into the queue. Handlers may interrupt this and do the same, and the player may come at any time:
/// whoever writes reserves a slot first, with interrupts blocked, and fills it afterwards. So raster interrupts
/// wait only for a moment.
#[inline(never)]
fn wish(w: Wish) {
    start_player();
    let room = if let Wish::Play(_) = w { ROOM_FOR_EFFECTS } else { ROOM };
    let Some(n) = critical(|| {
        let n = shared!(RESERVED);
        if n.wrapping_sub(shared!(c64_sound_done)) >= room {
            return None;
        }
        shared!(RESERVED, n.wrapping_add(1));
        Some(n)
    }) else {
        return;
    };
    let (kind, who, what) = match w {
        Wish::Play(effect) => (1, 0, What { effect }),
        Wish::Start(v, effect) => (2, v as u8, What { effect }),
        Wish::End(v) => (3, v as u8, What { tune: None }),
        Wish::Tune(tune, number) => (4, number, What { tune }),
        Wish::Silence => (5, 0, What { tune: None }),
    };
    // SAFETY: the slot is ours until its kind is set.
    unsafe {
        let slot = core::ptr::addr_of_mut!(c64_sound_slots[(n % ROOM) as usize]);
        core::ptr::addr_of_mut!((*slot).who).write_volatile(who);
        core::ptr::addr_of_mut!((*slot).what).write_volatile(what);
        core::ptr::addr_of_mut!((*slot).kind).write_volatile(kind);
    }
}

/// For `sidtune.rs`: waits until the player has done everything it was told, so that nothing of it comes after the
/// new music. A 60th of a second at most; not for ever, if somebody has stopped timer A.
pub(crate) fn wait_for_player() {
    for _ in 0..20000u16 {
        if shared!(RESERVED) == shared!(c64_sound_done) {
            break;
        }
    }
}

/// For `sidtune.rs`: for the program, a tune plays from now on.
pub(crate) fn begin_music() {
    critical(|| shared!(STARTED, shared!(STARTED).wrapping_add(1)));
}

/// The program ends, with IRQs blocked.
fn end() {
    // SAFETY: the player doesn't run any more.
    unsafe {
        if c64_sound_music != 0 {
            c64_sound_music = 0;
            c64_sound_kernal_timer();
        }
    }
    sid::clear();
}

/// The first call switches the player on.
pub(crate) fn start_player() {
    if c64_irq::has_background() {
        return;
    }
    // A program that is started a second time with RUN finds its variables as the first time left them.
    shared!(RESERVED, 0);
    shared!(STARTED, 0);
    // SAFETY: the player doesn't run yet.
    unsafe { c64_sound_reset(!c64_kernal::is_pal()) };
    sid::clear();
    sid::set_volume(15);
    // SAFETY: as above.
    unsafe { (c64_sound_music, c64_sound_volume) = (0, 15) };
    // SAFETY: it is made for this.
    unsafe { c64_irq::set_background(c64_sound_tick, end) };
}

/// Plays a sound effect, beside everything else: a coin, a jump, a laser. The program goes on at once.
///
/// The effect waits in a queue, and the player starts it within a 60th of a second (2/60 if its voice still
/// sounds). It takes a voice by itself: a silent one if there is one, otherwise one that fades, otherwise one of the
/// tune's (that of its last part first, so write the melody as the first one), otherwise the one whose effect is over
/// first. The tune's part is silent on that voice while the effect sounds. Notes of [`start_note`] are never
/// interrupted: while all three voices hold one, effects are left out. More than five in the same 60th of a second
/// are too many: the rest is left out, too.
///
/// While a [`SidTune`](crate::SidTune) plays, effects are heard only if it plays
/// [`with_effects`](crate::SidTune::with_effects).
///
/// You may call it from an interrupt handler, too.
///
/// ```ignore
/// if joystick::port2().fire() {
///     sound::play(Effect::LASER);
/// }
/// ```
///
/// See also [`Effect`] for the ready-made ones and your own, [`start_note`] for a note that lasts as long as you
/// like.
pub fn play(effect: Effect) {
    wish(Wish::Play(effect));
}

/// Starts a note on this voice, [`V1`](Voice::V1), [`V2`](Voice::V2) or [`V3`](Voice::V3). It sounds until
/// [`end_note`]: for a piano on the keyboard, or an engine that hums while the joystick is pushed.
///
/// The voice is the program's from now on: effects don't take it, and a part of a tune that plays there is silent
/// until the note ends. The note begins within a 60th of a second, or 2/60 if the voice still sounds. While a
/// [`SidTune`](crate::SidTune) plays without [`with_effects`](crate::SidTune::with_effects), nothing happens.
///
/// For a note of a fixed length, an [`Effect`] with [`play`] is simpler. To drive the SID's registers yourself,
/// see [`c64_sys::sid`]; then don't use this voice here.
///
/// ```ignore
/// // A piano with one key.
/// loop {
///     if joystick::port2().fire() {
///         sound::start_note(Voice::V1, Instrument::PIANO, Note::new("C4"));
///         while joystick::port2().fire() {}
///         sound::end_note(Voice::V1);
///     }
/// }
/// ```
pub fn start_note(voice: Voice, instrument: Instrument, note: Note) {
    let mut e = Effect::new(instrument, note, 1);
    e.ticks = 0;
    wish(Wish::Start(voice, e));
}

/// Ends the note of [`start_note`] on this voice: it fades out as the release of its instrument says (see
/// [`Instrument::envelope`]), and then the voice is free again. Without such a note, nothing happens. A note
/// that hasn't begun yet is still heard, as short as possible.
///
/// ```ignore
/// sound::start_note(Voice::V2, Instrument::STRINGS, Note::new("D4"));
/// vic::wait_frames(100);
/// sound::end_note(Voice::V2);
/// ```
pub fn end_note(voice: Voice) {
    wish(Wish::End(voice));
}

/// Plays a tune, from its beginning. Another one that plays stops, also a [`SidTune`](crate::SidTune). Part 1
/// gets voice 1, and so on. The program goes on at once; the player plays the tune beside everything else.
/// Its first notes sound within 4/60 of a second: the player first gets the voices ready (see the crate's
/// overview, "hard restart").
///
/// It repeats until [`stop_tune`] or [`stop`], unless it was made [`once`](Tune::once). Effects of [`play`] borrow
/// the voice of its last part when no other is free. [`is_tune_playing`] says whether it is still on.
///
/// ```ignore
/// static TUNE: Tune = Tune::new(100, &[Part::new(Instrument::PIANO, notes!("C4 E4 G4 | F4 D4 B3"))]);
/// sound::play_tune(&TUNE);
/// ```
pub fn play_tune(tune: &'static Tune) {
    start_player();
    let n = critical(|| {
        let n = shared!(STARTED).wrapping_add(1);
        shared!(STARTED, n);
        n
    });
    wish(Wish::Tune(Some(tune), n));
}

/// For the program, none plays from now on.
fn no_tune() -> u8 {
    critical(|| {
        let n = shared!(STARTED);
        shared!(c64_sound_over, n);
        n
    })
}

/// Stops the tune of [`play_tune`] or a [`SidTune`](crate::SidTune), within a 60th of a second. The last
/// notes of a tune fade as their instrument does; those of a `SidTune` end at once. Effects and the notes of
/// [`start_note`] go on. [`stop`] ends everything.
///
/// ```ignore
/// # static TUNE: Tune = Tune::new(100, &[Part::new(Instrument::PIANO, notes!("C4 E4 G4"))]);
/// sound::play_tune(&TUNE);
/// keyboard::wait_key();
/// sound::stop_tune();
/// ```
pub fn stop_tune() {
    start_player();
    wish(Wish::Tune(None, no_tune()));
}

/// Whether a tune is playing: one of [`play_tune`], or a [`SidTune`](crate::SidTune). `true` from the call that
/// starts it on, `false` after [`stop_tune`] or [`stop`]. A tune that plays only [`once`](Tune::once) ends by
/// itself, and then this says `false`: wait for that, and the next thing happens when the music is over.
///
/// ```ignore
/// while sound::is_tune_playing() {
///     vic::BORDER.write(Color::Red);
///     vic::wait_frames(10);
///     vic::BORDER.write(Color::Green);
///     vic::wait_frames(10);
/// }
/// ```
pub fn is_tune_playing() -> bool {
    c64_irq::has_background() && critical(|| shared!(STARTED) != shared!(c64_sound_over))
}

/// The loudness of everything, 0 (silent) to 15. It begins with 15, and it changes at once.
///
/// The SID has one volume for all three voices: the low four bits of its register `$D418`. This writes it, and
/// the player keeps it from now on.
///
/// (A [`SidTune`](crate::SidTune) sets it as it likes, many times per second, unless it plays
/// [`with_effects`](crate::SidTune::with_effects).)
///
/// Panics above 15.
///
/// ```ignore
/// // The music disappears slowly.
/// for volume in (0..15).rev() {
///     sound::set_volume(volume);
///     vic::wait_frames(5);
/// }
/// sound::stop();
/// sound::set_volume(15); // for the next one
/// ```
pub fn set_volume(volume: u8) {
    assert!(volume < 16, "sound::set_volume: the volume goes from 0 to 15");
    start_player();
    shared!(c64_sound_volume, volume);
    sid::set_volume(volume);
}

/// Silence: ends the tune (also a [`SidTune`](crate::SidTune)), all effects and the notes of [`start_note`],
/// within a 60th of a second. Nothing fades: the voices are cut off. [`stop_tune`] ends only the tune.
///
/// The volume of [`set_volume`] stays as it is.
///
/// ```ignore
/// sound::play(Effect::EXPLOSION);
/// vic::wait_frames(10);
/// sound::stop(); // the game is paused
/// ```
pub fn stop() {
    start_player();
    no_tune();
    wish(Wish::Silence);
}
