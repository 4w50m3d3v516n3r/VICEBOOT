//! Two helpers for pictures: draw characters and sprites as text ([`shape`]), and pack what has
//! long runs of the same byte ([`rle`]).
//!
//! In a program they come with the crate `c64`: `shape::character(...)` and `rle::pack!(...)`
//! after `use c64::prelude::*;`.
//!
//! This is the Rust version of c64lib's library `common` for KickAssembler
//! (<https://c64lib.github.io/>, MIT licence), or rather of what is left of it: most of that
//! library gives the assembler what Rust has built in, such as calculating with 16 bits. What
//! moves memory is in the crate `c64-mem`. `docs/c64lib-coverage.md` in the repository lists
//! what took the place of each macro.

#![no_std]
#![warn(missing_docs)]

pub mod rle;
pub mod shape;
