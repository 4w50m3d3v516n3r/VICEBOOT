//! A desktop for business programs: windows, menus, forms and lists, drawn with dots, clean and quiet.
//!
//! **New to the C64?** Begin with the crate `c64`: it has the first program, and everything here as `ui`.
//!
//! ```ignore
#![doc = include_str!("../examples/desk.rs")]
//! ```
#![no_std]

mod desk;
mod dialog;
mod menu;
mod paint;

pub use desk::Desk;
pub use menu::{Entry, Menu};
