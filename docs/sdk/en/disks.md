# Disks and files

A floppy disk of the 1541 holds 170 KB, more than twice the C64's memory: levels, pictures, music, high scores, whole
databases. This page shows how files get onto a disk, how your program reads and writes them, and when to choose
which way.

## A disk with your program

`cargo c64 build --d64` makes `target/c64/<name>.d64`: a disk with your program on it, and the files your
`Cargo.toml` names:

```toml
[package.metadata.c64]
disk-name = "my game"            # up to 16 characters
disk-id = "26"

[[package.metadata.c64.files]]
path = "data/level1.bin"         # on the PC, seen from Cargo.toml
name = "level1"                  # on the disk

[[package.metadata.c64.files]]
path = "data/story.txt"
type = "text"                    # for File::read_line: the PC's line ends become the C64's
```

`cargo c64 run` puts the disk into drive 8 of VICE as soon as there are files for it. A file can go on the disk of
another drive (`drive = 9`), and a disk can start empty (`[[package.metadata.c64.disks]]`); the whole list is in
`cargo c64 build --help`.

## Load and save

[`file::load`] and [`file::save`] are the two lines most programs need:

```rust
let mut count = [0u8];
match file::load("counter", &mut count) {
    Ok(_) => {}
    Err(file::Error::NotFound) => println!("No file yet: this is the first time."),
    Err(e) => println!("That didn't work: {e}."),
}
count[0] += 1;
file::replace("counter", &count)?; // save, and overwrite the old one
# Ok::<(), file::Error>(())
```

[start_counter](../../../c64-rs/c64-kernal/examples/start_counter.rs) counts how often it was started, on the disk.
The drive is the one your program came from, at first; [`disk::select`] chooses another. An error is a
[`file::Error`] you can print: "the disk is full", "no disk in the drive", and the rest.

Files a byte at a time, or a line at a time: [`File::open`], [`File::create`] and [`File::append`], with
`read`, `read_line` and `write`. [`disk`] sends the drive its commands: [`disk::delete`], [`disk::rename`],
[`disk::free_blocks`].

## What is on the disk

[`drive::Directory`] lists the files, as `LOAD"$",8` does:

```rust
let mut directory = drive::Directory::open()?;
while let Some(file) = directory.next()? {
    println!("{:4} {}", file.blocks, file.name);
}
println!("{} blocks free", directory.free_blocks());
# Ok::<(), disk::Error>(())
```

[`drive`] also does what BASIC can't: card indexes with numbered records ([`drive::Records`]), single blocks of the
disk ([`drive::Sectors`]), and programs that run in the drive's own processor ([`drive::run`]).
[disk_list](../../../c64-rs/c64-iec/examples/disk_list.rs) finds the drives and lists a disk; [address_book](../../../c64-rs/c64-iec/examples/address_book.rs) keeps cards with numbers.

## A drive is a computer

A 1541 has a 6502 of its own, 2 KB of RAM, and a ROM that knows everything about disks. The C64 only sends it
sentences over a thin cable, the serial bus, and the drive answers. That is why a drive needs none of your memory,
and why it is slow: the KERNAL moves about 365 bytes a second.

All drives hang on the same cable, and only one can talk at a time. While the C64 listens, it blocks interrupts
again and again: music stumbles, and raster effects flicker. Two ways out:

- **Load before**: everything at the start, then the show begins.
- **The loader**: [`loader::Loader`] sends the drive a program of its own, about 550 bytes, that sends the file over
  the cable in a way that waits for the C64, never the other way round. Interrupts may come at any time; the bytes
  just come a little later. It is twice as fast, 790 bytes a second, and the music plays on:

```rust
use c64::loader::Loader;
let mut loader = Loader::install()?;
let picture = mem::claim(10_003).into_slice(0);
let length = loader.load("sunset", picture)?;
drop(loader); // the drive is the DOS's again
# Ok::<(), disk::Error>(())
```

It works with the 1541, 1541-II, 1570 and 1571; with other drives [`Loader::install`] says so, and `file::load`
does the work. [fast_picture](../../../c64-rs/c64-loader/examples/fast_picture.rs) loads a picture while an
interrupt changes the border's colour 50 times a second.

## A database

Customers, a stock, a record collection: [`data`] keeps them on one to four drives, finds and sorts them in a
second or two, and loses nothing when somebody pulls the plug. You describe a record as a `struct`:

```rust
data::table! {
    /// Something we sell.
    struct Item in "items" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        pieces: u16,
        price: Money,
    }
}
```

and [`Database`] does the rest: `add`, `find`, `update`, `remove`, and lists sorted by an index. [`Text`],
[`Money`] and [`Date`] are fields as a shop needs them. The [shop](../../../acceptance/shop/src/main.rs) of
`acceptance/` is a whole program with articles, customers and orders on two drives.

## Files on the PC

VICE's drives can also be a folder of your PC instead of a disk: in its settings, *Peripheral devices*, *Drive*,
*File system device*. Handy while you try things; a real C64 can do the same with an SD card adapter.
