//! Two looks for business programs: a **desk** of windows drawn with dots, and a **terminal** of text panels, as on
//! the big computers. Both have menus, forms and lists.
//!
//! **New to the C64?** Begin with the crate `c64`: it has the first program, and everything here as `ui`.
//!
//! The desk, clean and quiet, with letters of different widths:
//!
//! ```ignore
#![doc = include_str!("../examples/desk.rs")]
//! ```
//!
//! The terminal, in colours on black, with an action bar, a command line and the function keys at the bottom:
//!
//! ```ignore
#![doc = include_str!("../examples/terminal.rs")]
//! ```
//!
//! A program uses one of them at a time. The menus ([`Menu`], [`Entry`]), the fields of forms ([`field`],
//! [`checked`], [`choice`]) and the rows of lists ([`Row`]) are the same in both.
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | switch from the text screen to the desk | [`Desk::open`] |
//! | or to the terminal, in its colours | [`Terminal::open`], [`Theme`] |
//! | the terminal in 80 columns | [`Terminal::open_wide`], [`Terminal::columns`] |
//! | a program that runs in either look | [`Screen`] |
//! | a list of thousands of rows from an REU or a GeoRAM | [`Desk::browse_records`], [`Terminal::browse_records`] |
//! | keep what boxes cover in an REU or a GeoRAM, and switch between whole screens kept there | [`Desk::use_expansion`], [`Desk::keep`], [`Desk::show`] |
//! | panels, notes, messages in the terminal | [`Terminal::window`], [`Terminal::text`], [`Terminal::note`], [`Terminal::say`] |
//! | a window with lines of text | [`Desk::window`], [`Desk::text`] |
//! | menus in the bar at the top | [`Menu`], [`Entry`], [`Desk::choose`] |
//! | a message, or a question before something gets lost | [`Desk::message`], [`Desk::confirm`] |
//! | let people fill in your variables | [`Desk::form`], with [`field`], [`checked`] and [`choice`] |
//! | a list of records from a database, with menus | [`Desk::browse`] and its [`Row`] |
//! | memory for the database that costs nothing | [`Desk::text_memory`] |
//!
//! # How it works
//!
//! **The terminal** is the C64's own text screen at `$0400`, with the lower-case letters of its ROM, lines and corners
//! for the menus and boxes, and a line at the bottom of each empty place of a field. Each character has its own
//! colour. It costs your program no memory; what a menu or box covers is kept in the RAM under the I/O chips, as on
//! the desk.
//!
//! **In 80 columns** ([`Terminal::open_wide`]) the terminal is drawn into the desk's picture instead (see below), with
//! letters of its own, 4 dots wide. Two characters share a cell of 8 × 8 dots, and so its colour. Its letters are kept
//! in the text screen meanwhile. A character takes about 330 cycles to draw, a whole row of 80 about 26,000, and 80
//! columns make the program about 3.4 KB bigger than 40.
//!
//! The rest of this section is about the desk.
//!
//! The desk is a picture of 320 × 200 dots in the VIC's bitmap mode, black dots on white, with letters of different
//! widths, 9 lines high. The picture lies where it costs your program no memory: its dots at `$E000`–`$FF3F`, in the RAM under the KERNAL's
//! ROM, and its colours at `$D000`–`$D3E7`, in the RAM under the I/O chips. The VIC sees RAM there, the processor sees
//! the ROM and the chips. While a menu or a box is open, what it covers is kept at `$D400`–`$DFFF`, 3 KB, and put back
//! when it closes. With an REU or a GeoRAM ([`Desk::use_expansion`]) it is kept there instead, with room for many boxes
//! on each other, and whole pictures can wait there to be shown again in a moment ([`Desk::keep`], [`Desk::show`]).
//!
//! People use the keyboard, a joystick in port 2, or a 1351 mouse in port 1. The pointer is made of the sprites 0
//! and 1; it appears as soon as somebody moves the joystick or the mouse, and fire or the left button clicks.
//!
//! There is no interrupt of its own: the keys come from the KERNAL's interrupt, and the pointer moves only while a
//! menu, a box, a form or a list waits for people.
//!
//! # Good to know
//!
//! - **One of each at a time**: one desk, one form, one list, one open menu. They keep what they need at fixed places
//!   in memory: that makes the code much smaller on the 6502.
//! - **The text screen isn't seen** while the desk is open. `println!` still writes into it; [`Desk::text_memory`]
//!   gives it to a database instead.
//! - **The terminal is the text screen**: `println!` would write over its panel, so write with [`Terminal::text`].
//!   A database needs memory of its own there: a `static mut` [`data::Memory`](c64_data::Memory) of 4 blocks is 1 KB.
//!   In 80 columns, the text screen keeps the terminal's letters: `println!` would spoil them.
//! - **Texts are ASCII**, and the font also has `£`. Every other character is shown as `?`.
//! - The desk, and the terminal in 80 columns, can't be shown together with a picture of `c64-gfx` at its usual place,
//!   nor with a SID tune or a part of your program under the KERNAL: see [`Desk::open`].
#![no_std]

mod browse;
mod desk;
mod keep;
mod look;
mod dialog;
mod form;
mod input;
mod line;
mod menu;
mod paint;
mod term;

pub use browse::Row;
pub use desk::Desk;
pub use look::Screen;
pub use form::{Field, checked, choice, field};
#[doc(hidden)]
pub use input::{Lines, play_lines};
pub use menu::{Entry, Menu};
pub use term::{Terminal, Theme};
