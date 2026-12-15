//! A desktop for business programs: windows, menus, forms and lists, drawn with dots, clean and quiet.
//!
//! **New to the C64?** Begin with the crate `c64`: it has the first program, and everything here as `ui`.
//!
//! ```ignore
#![doc = include_str!("../examples/desk.rs")]
//! ```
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
