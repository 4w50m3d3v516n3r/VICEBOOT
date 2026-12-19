//! Pictures for the C64: show what you or others have painted, or let your program draw.
//!
//! With the crate `c64` you have it as `c64::gfx`.
//!
//! # Show a picture
//!
//! Put the file of the picture next to your program, and:
//!
//! ```text
//! static TOWN: Picture = Picture::new(include_bytes!("town.koa"));
//!
//! fn start() {
//!     TOWN.show();
//!     loop {}
//! }
//! ```
//!
//! That is all. The picture becomes a part of the program, and the compiler checks that it is
//! one. Its 10 KB are a fifth of the memory, though: for more than three or four, leave them on
//! the disk and bring them in one after the other with [`load`].
//!
//! # Where do I get one?
//!
//! Paint programs of the C64 wrote such files, and those for the PC still do (Multipaint and
//! Pixcen, for example). [`Format`] lists what this crate knows.
//!
//! # What the C64 can show
//!
//! There are two kinds of pictures, and both have a rule of their own:
//!
//! - **Multicolor**: 160 x 200 dots, twice as wide as high. In each field of 4 x 8 dots there can be
//!   three colours, and a fourth, the background, which is the same in the whole picture.
//! - **Hires** ("high resolution"): 320 x 200 dots, but only two colours in each field of 8 x 8.
//!
//! Good painters plan their pictures around these fields, and a paint program for the C64 keeps the
//! rule for you. Painted in another program, the picture first has to be converted.
//!
//! # Let the program draw
//!
//! A [`Canvas`] is an empty picture that your program draws on:
//!
//! ```ignore
//! let mut canvas = Canvas::hires(Color::White, Color::Blue);
//! canvas.circle(160, 100, 80);
//! canvas.text(120, 96, "Hello!");
//! ```
//!
//! With a second picture behind the first one, things move without flicker: [`Canvas::double`]. The
//! examples `chart` and `cube` are complete programs.
//!
//! # Let things move
//!
//! An [`Actor`] is a sprite with a role: a ship, a ball. It has one or several [`Shapes`], moves over text and
//! pictures, and knows whom it touches. With [`Characters`] you paint your own letters, walls and trees. The examples
//! `meteors` and `sea` show both.
//!
//! # For experts
//!
//! The dots go to $E000, under the KERNAL, and the colours of the fields to $C000 ([`PLACE`]). With
//! [`Picture::show_at`] and [`load_at`] you choose another place.
//!
//! Everything this crate puts into memory lies in the VIC's bank 3, $C000 to $FFFF, mostly where the processor
//! sees ROM or the chips and the VIC sees RAM: the shapes of sprites from $D000 on, your own characters from $D800
//! on ([`TEXT_PLACE`]), the text screen or the picture's colours at $C000. So a program up to $C000 loses only the
//! 1,000 bytes there. A second picture for [`Canvas::double`] goes to [`SECOND_PLACE`], in bank 2.
//!
//! Drawing is hand-written assembly with counted cycles; [`Canvas`] says what it costs.
#![no_std]

mod canvas;
mod characters;
mod picture;
mod sprites;

pub use canvas::{Canvas, Pen, SECOND_PLACE};
pub use characters::{Characters, TEXT_PLACE};
pub use picture::{Format, LoadError, PLACE, Picture, load, load_at, show_text};
pub use sprites::{Actor, Shapes};
