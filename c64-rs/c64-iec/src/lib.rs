//! More from a disk drive: what is on the disk, card indexes, single blocks, and the computer inside the drive.
//!
//! For saving and loading, [`file`](c64_kernal::file) is enough. This module is for programs that do more with disks:
//!
//! | You want to | Look at |
//! |---|---|
//! | show what is on a disk, let somebody choose a file | [`Directory`] |
//! | keep a card index: addresses, a stock, customers | [`Records`] |
//! | know which drives there are, and what they are | [`all`], [`kind`] |
//! | read and write single blocks of the disk | [`Sectors`] |
//! | look into the drive's memory, or run a program there | [`read_memory`], [`write_memory`], [`run`] |
//!
//! Everything here uses the drive that is [selected](c64_kernal::disk::select), as `file` does: at first, the one your
//! program came from. What is open stays with its drive, so a program can work with several at the same time.
//!
//! ```ignore
//! let mut directory = drive::Directory::open()?;
//! while let Some(file) = directory.next()? {
//!     println!("{:4} {}", file.blocks, file.name);
//! }
//! println!("{} blocks free", directory.free_blocks());
//! # Ok::<(), disk::Error>(())
//! ```
//!
//! # A drive is a computer
//!
//! A 1541 has a 6502 of its own, as the C64 has, with 2 KB of RAM and a ROM that knows everything about disks. The C64
//! only sends it sentences over a thin cable, the serial bus, and the drive answers. That is why a drive needs no memory
//! of yours, and why it is so slow: about 400 bytes per second.
//!
//! All drives hang on the same cable, and only one can talk at a time. Two drives give you twice the room, but
//! not twice the speed.
//!
//! Most of what is here are the drive's own commands, sent over its channel 15 (the drive's manual lists them):
//! `M-R` and `M-W` read and write its memory, `M-E` runs a program there, `U1` and `U2` read and write a block, `P`
//! goes to a card of a card index. The functions here send them, read the drive's answer, and turn it into an
//! [`Error`](c64_kernal::disk::Error).
//!
//! While the C64 listens to a drive, interrupts stop again and again: see "Good to know" in
//! [`file`](c64_kernal::file).

#![no_std]
#![warn(missing_docs)]

mod channel;
mod directory;
mod find;
mod memory;
mod records;
mod sectors;

pub use directory::{Directory, Entry, FileKind, Name};
pub use find::{Kind, all, kind};
pub use memory::{read_memory, run, write_memory};
pub use records::Records;
pub use sectors::Sectors;
