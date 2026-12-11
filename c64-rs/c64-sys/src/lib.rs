//! C64 hardware for Rust on the 6502 (rust-mos): VIC-II, SID, CIA 1/2, the
//! CPU port, colour RAM and the memory map, as typed volatile registers.
//!
//! ```ignore
//! use c64_sys::vic::{self, Color, Sprite};
//! vic::BORDER.write(Color::Black);
//! vic::set_sprite_pos(Sprite::S0, 160, 100);
//! let line = vic::raster_line();
//! ```
//!
//! - Every register is a `const` with its address: an access is one `lda`
//!   or `sta` with an absolute address, no pointer, no reference to I/O
//!   memory (see [`reg`]).
//! - Values are typed: colours are [`vic::Color`], bit registers are
//!   `bitflags`, groups of registers are indexed by enums ([`vic::Sprite`],
//!   [`sid::Voice`]) so no index is ever out of range.
//! - Safe, except the CPU port ([`cpu::set_port`]), which can switch away
//!   the memory the program runs from.
//!
//! The examples (marked `ignore`: rustdoc can't run 6502 code) are the
//! calls the test programs in `c64-rs/tests/src/bin/sys_*.rs` make; those
//! run in VICE (`cargo xtask test quick --area c64`).
//!
//! Why our own crate and not mos-hardware: ADR 0037.

#![no_std]

pub mod cia;
pub mod color_ram;
pub mod cpu;
pub mod map;
pub mod reg;
pub mod sid;
pub mod vic;
