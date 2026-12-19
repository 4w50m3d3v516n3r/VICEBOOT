//! A desktop for business programs: windows, menus, forms and lists, drawn with dots, clean and quiet.
//!
//! **New to the C64?** Begin with the crate `c64`: it has the first program, and everything here as `ui`.
//!
//! ```ignore
#![doc = include_str!("../examples/desk.rs")]
//! ```
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | switch from the text screen to the desk | [`Desk::open`] |
//! | a window with lines of text | [`Desk::window`], [`Desk::text`] |
//! | menus in the bar at the top | [`Menu`], [`Entry`], [`Desk::choose`] |
//! | a message, or a question before something gets lost | [`Desk::message`], [`Desk::confirm`] |
//! | let people fill in your variables | [`Desk::form`], with [`field`], [`checked`] and [`choice`] |
//! | a list of records from a database, with menus | [`Desk::browse`] and its [`Row`] |
//! | memory for the database that costs nothing | [`Desk::text_memory`] |
//!
//! # How it works
//!
//! The desk is a picture of 320 × 200 dots in the VIC's bitmap mode, black dots on white, with letters of different
//! widths, 9 lines high. The picture lies where it costs your program no memory: its dots at `$E000`–`$FF3F`, in the RAM under the KERNAL's
//! ROM, and its colours at `$D000`–`$D3E7`, in the RAM under the I/O chips. The VIC sees RAM there, the processor sees
//! the ROM and the chips. While a menu or a box is open, what it covers is kept at `$D400`–`$DFFF`, 3 KB, and put back
//! when it closes.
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
//! - **Texts are ASCII**, and the font also has `£`. Every other character is shown as `?`.
//! - The desk can't be shown together with a picture of `c64-gfx` at its usual place, nor with a SID tune or a part of
//!   your program under the KERNAL: see [`Desk::open`].
#![no_std]

mod browse;
mod desk;
mod dialog;
mod form;
mod input;
mod line;
mod menu;
mod paint;

pub use browse::Row;
pub use desk::Desk;
pub use form::{Field, checked, choice, field};
#[doc(hidden)]
pub use input::{Lines, play_lines};
pub use menu::{Entry, Menu};
