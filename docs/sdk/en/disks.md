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

## A RAM disk

An [REU or a GeoRAM](memory.md#megabytes-more-an-reu-or-a-georam) can be a disk too, 10 to 100 times as fast as a
1541: files with names, a directory, load and save. [`expansion::ramdisk::RamDisk`] is the RAM disk for your program:

```rust
let mut found = expansion::find().expect("an REU or a GeoRAM");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.save("level", 0x4000, 2048)?;
ram.load("level")?;
# Ok::<(), disk::Error>(())
```

The files stay when your program ends or the C64 is reset; only switching it off loses them.
[`expansion::ramdisk::RamDisk::copy_to_drive`] puts a file on a real disk, and [`expansion::ramdisk::RamDisk::copy_from_drive`]
brings one from it.

**The RAM disk as a drive.** [`expansion::ramdisk::RamDisk::install_drive`] makes it a drive of the KERNAL, device 12 for
example. Then `LOAD"GAME",12`, `SAVE`, `OPEN 2,12,2,"NOTES,S,W"`, `PRINT#` and the error channel 15 work as with a
1541: from BASIC, from every program that uses the KERNAL, and from [`file`] and [`disk`] after `disk::select(12)`. A
LOAD of 8,000 bytes takes a fifteenth of a second with an REU. The drive's code lives at `$CE00`–`$CFFF`, so your
program keeps that free.

**A database on the RAM disk.** [`Database::open_on_ram_disk`] keeps a database there. As on a disk, the database
survives a program that stops in the middle of writing. Opening takes 0.04 seconds instead of 3 on a 1541, closing
0.16 instead of 17. Copy it to a disk before you switch off.

## A real floppy drive

Your program can meet a real 1541 without a C64. VICEBOOT, the bootable C64 this SDK comes with, takes a floppy
drive on a USB adapter (XU1541, ZoomFloppy) as the C64's drive 8, and `cargo c64 run --target <address>` sends
your program there as always. Then it is a real floppy that turns, with a real drive's noise and a real drive's
patience. In VICEBOOT's menu (F12, *Real floppy drive (USB)*) there are two ways, and which one fits depends on
what your program uses:

| Way | For | Speed |
|---|---|---|
| *Use the real drive as drive 8* | everything that asks the drive through the KERNAL: [`file`], [`disk`], [`drive::Records`], [`drive::Sectors`], [`data`] | 1.1 seconds a block, measured with an XU1541 (a C64: 0.6) |
| *Emulated 1541 on the floppy* | programs with a protocol of their own on the cable: [`loader::Loader`], and [`drive::run`] with a program that answers over the cable itself | each track is fetched when it is first needed |

Why two? A USB adapter answers in milliseconds, and the loader's bits are counted in microseconds: they cannot
travel through USB. On the second way VICE's emulated 1541 is the drive your program talks to, at full speed, and
the real drive only hands over and takes back blocks. If you change the floppy there, press F11.

So far this has run with BASIC programs and games, on simulated adapters in every test run and on a real XU1541
with a 1541; programs of this SDK have not been tried on a real drive yet. VICEBOOT's README has the whole story.

## Files on the PC

VICE's drives can also be a folder of your PC instead of a disk: in its settings, *Peripheral devices*, *Drive*,
*File system device*. Handy while you try things; a real C64 can do the same with an SD card adapter.
