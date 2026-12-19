//! Sound for the C64: tunes and sound effects that play by themselves while your program does something else.
//!
//! With the crate `c64` you have it as `c64::sound`.
//!
//! # One line for a sound
//!
//! ```ignore
//! sound::play(Effect::COIN);
//! ```
//!
//! That is all. Your program goes on at once, and the sound plays beside it. There are more ready-made ones in
//! [`Effect`], and [`Effect::new`] makes your own.
//!
//! # A tune
//!
//! Write down the notes with their names. This is a complete program:
//!
//! ```ignore
#![doc = include_str!("../examples/music_box.rs")]
//! ```
//!
//! [`notes!`] explains how to write notes, [`Instrument`] what they sound like. A tune has up to three parts, for
//! example a melody, a bass and a rhythm.
//!
//! # Three voices
//!
//! The C64's sound chip, the SID, has three voices: three tones can sound at the same time. A tune with two parts
//! leaves one free for effects. If all are busy, an effect borrows the voice of a tune's last part, and gives it back
//! afterwards.
//!
//! # Music from a music program
//!
//! Whole songs are written in a music program, a "tracker", with effects that go far beyond notes. A [`SidTune`]
//! plays its file:
//!
//! ```text
//! static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
//! MUSIC.play();
//! ```
//!
//! # Good to know
//!
//! - It sounds the same on every C64: the SID of an American one (NTSC) runs 4 % faster, and the tones are
//!   corrected for that. Tunes have the same speed, too.
//! - You can call everything here from interrupt handlers as well, except [`SidTune::play`] and
//!   [`SidTune::play_song`].
//! - While a disk drive works, the KERNAL blocks interrupts again and again: tunes get slower and stumble. Many
//!   games are silent while they load.
//! - The sounds end with the program.
//!
//! # For experts
//!
//! The player runs 60 times per second from CIA 1's timer A, before the KERNAL's handler, and with interrupts
//! allowed: raster interrupts stay on time. A voice that you drive with [`c64_sys::sid`] yourself can't be used here at
//! the same time. A new note begins up to 1/60 second after its call; on a voice that still sounds 2/60 later, because
//! the SID's envelope needs that time to begin reliably ("hard restart").
//!
//! The functions don't touch the SID themselves: they leave a wish in a small queue (eight places), and the player
//! fulfils it in its next tick. Only the player writes to the voices, so nothing gets in each other's way.
//!
//! What the player costs, from the cycle counts in `asm/player.s`: with nothing to do, 232 cycles per tick with the
//! interrupt around it (222 of them measured, 10 counted); with a tune of three parts, 560 on average. A
//! [`SidTune`] needs what its own play routine needs, plus 82 cycles, and 280 more
//! [`with_effects`](SidTune::with_effects). The player is switched on by the first function here that plays, stops
//! or sets the volume.

#![no_std]
#![warn(missing_docs)]

mod notes;
mod player;
mod sidtune;

pub use notes::{Effect, Instrument, Note, Part, Step, Tune, Wave};
#[doc(hidden)]
pub use notes::{count_notes, parse_notes};
pub use player::{end_note, is_tune_playing, play, play_tune, set_volume, start_note, stop, stop_tune};
pub use sidtune::{SidText, SidTune, music_time};
