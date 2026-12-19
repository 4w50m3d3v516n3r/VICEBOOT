//! The C64's chips for Rust: picture (VIC-II), sound (SID), keyboard lines and
//! timers (CIA 1 and 2), colour RAM and the processor's memory switch.
//!
//! **New to the C64?** Begin with the crate `c64`: it has the first program, and
//! everything here under shorter names (`vic`, `sid`, `cia`, `color_ram`).
//!
//! # A sprite in a few lines
//!
//! A **sprite** is a small picture the VIC draws on top of the screen, wherever
//! you want. This complete program makes a ball bounce around:
//!
//! ```ignore
#![doc = include_str!("../examples/bouncing_ball.rs")]
//! ```
//!
//! # What is where
//!
//! | Module | The chip or memory | For |
//! |---|---|---|
//! | [`vic`] | VIC-II, `$D000` | colours, sprites, scrolling, text or bitmap, the raster beam |
//! | [`sid`] | SID, `$D400` | three voices, the filter, paddles |
//! | [`color_ram`] | colour RAM, `$D800` | the colour of each character |
//! | [`cia`] | CIA 1 `$DC00`, CIA 2 `$DD00` | timers, the time of day, keyboard and joystick lines, the VIC's bank |
//! | [`cpu`] | the processor's port, `$00` and `$01` | which ROMs the processor sees; the clock speeds |
//! | [`map`] | all of it | the addresses of the memory map |
//! | [`reg`] | any register | the types the registers have: read, write, or both |
//!
//! # How registers look here
//!
//! The chips are controlled through **registers**: addresses that aren't memory
//! but switches. Each one is a constant with a name, and you `read()` and
//! `write()` it:
//!
//! ```ignore
//! vic::BORDER.write(Color::Black);        // the same as POKE 53280,0 in BASIC
//! let color = vic::BACKGROUND0.read();
//! vic::SPRITE_ENABLE.write(vic::Sprites::S0 | vic::Sprites::S1);
//! ```
//!
//! - The compiler checks the values: a colour register takes a
//!   [`Color`](vic::Color), not just any number, and there is no sprite 8.
//! - For what needs several registers there are functions, such as
//!   [`vic::set_sprite_pos`] and [`sid::start_note`]. Look for those first.
//! - It costs nothing: `vic::BORDER.write(Color::Black)` becomes the two
//!   instructions you would write in assembly, `lda #0` and `sta $d020`.
//! - Everything is safe to call, except the memory switch
//!   ([`cpu::set_port`]): it can take away the memory your program is in. The
//!   crate `c64-mem` does that safely.
//!
//! The short examples in this documentation go inside a program that begins
//! like the one above. All of them are compiled by the SDK's tests; the complete
//! programs in `examples/` are also run, and their pictures compared.

#![no_std]
#![warn(missing_docs)]

pub mod cia;
pub mod color_ram;
pub mod cpu;
pub mod map;
pub mod reg;
#[doc(hidden)]
pub mod screen_codes;
pub mod sid;
pub mod vic;
