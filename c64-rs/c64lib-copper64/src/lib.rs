//! Colours, bars, modes and scrolling at chosen lines of the picture: [`copper`]. You write a
//! list of what changes where, start it once, and the C64 makes the changes in every picture,
//! exactly between two lines, while your program does something else.
//!
//! With the crate `c64` you have it as `c64::copper`, and [`Copper`](copper::Copper) is in
//! `c64::prelude`.
//!
//! ```ignore
//! static SUNSET: Copper<3> = Copper::new([
//!     copper::background(51, Color::Blue),
//!     copper::background(120, Color::Orange),
//!     copper::background(180, Color::Brown),
//! ]);
//! SUNSET.start();
//! ```
//!
//! It is a port of the [`copper64`](https://github.com/c64lib/copper64) library of c64lib by
//! Maciej Malecki (MIT).
#![no_std]

pub mod copper;
