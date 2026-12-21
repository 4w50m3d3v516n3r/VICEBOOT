//! Databases on disk: customers, a stock, orders, a record collection. Searched and sorted in a second or two, on one to four
//! drives, and safe when somebody pulls the plug.
//!
//! You describe a record as a `struct`, and the rest is done for you:
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//! use c64::prelude::*;
//!
//! c64::main!(start);
//!
//! data::table! {
//!     /// Something we sell.
//!     struct Item in "items" {
//!         #[unique] number: u16,
//!         #[index] name: Text<20>,
//!         pieces: u16,
//!         price: Money,
//!     }
//! }
//!
//! fn start() {
//!     if let Err(e) = work() {
//!         println!("That didn't work: {e}");
//!     }
//! }
//!
//! fn work() -> Result<(), data::Error> {
//!     let mut memory = data::Memory::<12>::new();
//!     let mut shop = Database::open("shop", &mut memory)?;
//!
//!     // Put something into it, the first time.
//!     if shop.count::<Item>()? == 0 {
//!         shop.add(&Item { number: 64, name: "Computer".into(), pieces: 3, price: Money::new(59500) })?;
//!         shop.add(&Item { number: 1541, name: "Disk drive".into(), pieces: 2, price: Money::new(39900) })?;
//!     }
//!
//!     // Find one, and change it.
//!     if let Some((id, mut item)) = shop.find(Item::number, 1541)? {
//!         item.pieces -= 1;
//!         shop.update(id, &item)?;
//!     }
//!
//!     // All of them, sorted by name.
//!     let mut list = shop.all(Item::name);
//!     while let Some((_, item)) = list.next(&mut shop)? {
//!         println!("{:5} {:20} {:3} {:8}", item.number, item.name, item.pieces, item.price);
//!     }
//!     shop.close()
//! }
//! ```
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | describe a record | [`table!`], and [`Field`] for the types its fields can have |
//! | open a database, on one drive or several, or on a RAM disk | [`Database::open`], [`Database::open_on`], [`Database::open_on_ram_disk`] |
//! | add, change, remove | [`add`](Database::add), [`update`](Database::update), [`remove`](Database::remove) |
//! | search | [`find`](Database::find), [`from`](Database::from), [`equal`](Database::equal) |
//! | show a sorted list, forwards and backwards | [`all`](Database::all), [`List`] |
//! | connect tables: an order knows its customer | [`Id`] |
//! | make sure that it is on the disk | [`save`](Database::save), [`together`](Database::together) |
//! | exchange data with a PC | [`export`](Database::export), [`import`](Database::import) |
//! | make it faster | [`Memory`], and [how long things take](Database#how-long-does-it-take) |
//! | know what went wrong | [`Error`] |
//! | show records in a window, with forms to change them | the crate `c64-ui`: `Desk::browse` and `Desk::form` |
//!
//! # How it works
//!
//! A disk drive sends about 400 bytes per second, so looking through 500 records would take minutes. An **index** is like the one at
//! the end of a book: sorted, with the page where you find each thing. And because that is still long, it has an index of its own, on a
//! single block of the disk. So the C64 reads this one block, then the right block of the index, then the record: three blocks of hundreds.
//! What it has read stays in the [`Memory`], and mostly only the last one or two have to come from the disk.
//!
//! Changes first go into a **journal**: a list of what is to be changed where. Only when that is safe on the disk, the
//! blocks themselves get changed. If the power goes in the middle, the journal knows how to finish the work, the next time the database
//! is opened.
//!
//! # Good to know
//!
//! - **One file on each disk**, of the type REL, with all tables and indexes in it. Don't delete it with other programs, and make a copy of
//!   your disks from time to time: disks get old.
//! - **The drives work one after the other**, not at the same time: they all hang on one cable.
//! - **How much fits?** A 1541 disk has 664 blocks for it. With records of 60 bytes, four fit into a block; an index on a name of 20
//!   characters needs a block for 7 to 10 of them. That is more than 1,500 records with one index on one disk.
//! - **A block that is being written when the power goes is lost**: the drive needs some hundredths of a second for that. The journal and
//!   the catalogue are safe even then, all others aren't. It is a very small risk: only while the drive moves changes to their final place.
//! - **One database at a time**: opening a second one while the first is open panics. A database can have 8 tables.
//! - Interrupts stop while the drive works: see "Good to know" in [`file`](c64_kernal::file).

#![no_std]
#![warn(missing_docs)]

mod database;
mod error;
mod field;
mod pages;
mod store;
mod table;
mod tree;

pub use database::{Database, List};
#[doc(hidden)]
pub use database::Untyped;
#[doc(hidden)]
pub use database::power_cut;
pub use error::Error;
pub use field::{Date, Field, Fixed, Id, Money, Text};
pub use pages::Memory;
pub use table::{Index, Table};
#[doc(hidden)]
pub use table::{Column, Info, index_of, load, place_of, store};
