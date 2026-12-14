# ADR 0055: `data`: databases on disk, safe against power cuts

Date: 2026-12-14 · Status: accepted · Step 2, SPEC §6 (`c64-data`), step S7b

## Context

SPEC asks for a "record/table layer" for business apps: typed records, indexes, databases that go over several drives, caching,
journaling, import and export. A 1541 needs about a second for a block, holds 664 of them, and is an unreliable partner: people open
its door, and pull plugs. The C64 has perhaps 45 KB for a program with everything it needs.

## Decision

A crate `c64-data`, in programs `c64::data`, on top of `drive::Records`.

**For the programmer**: a `struct` in `data::table!` with `#[index]` and `#[unique]` is a table. `add`, `get`, `update`, `remove`,
`find`, `all`, `from`, `equal` do what their names say, typed: `shop.find(Item::number, 1541)`. No query language.

**On the disk**: one relative file per drive with records of 254 bytes, so each is a block ("page"). Every drive's own DOS can
copy and validate it. A page's number has 16 bits: 2 for the drive, 14 for the record.

- **Indexes are B+ trees** with fixed-length keys; the key ends with the record's number, so every key exists once, and
  a doubled one for `#[unique]` is found on the same page.
- **Journal**: changes are made in memory and written down as byte ranges in 24 journal pages, one after the other. A mark says "until
  here it is complete". Only then pages go to their places, when their room in memory is needed or the journal gets full.
- **The catalogue** (tables, roots, free pages) exists twice and is written in turns with a rising number. Writing it makes
  the whole journal invalid with a single block: before it, the old state and the journal count; after it, the new one.
- **Several drives**: indexes on the last one, records in turns on the others. That gives room. It was meant to be faster, too, but measured
  it is not: the bytes on the cable take longer than the ways of the heads.

**In memory**: `data::Memory<N>`, N blocks, chosen by the program. The one that wasn't used for the longest time goes. What the journal doesn't
know yet has to stay.

## For the 6502

The first version, written as for a PC, had 42 KB of code for the crate alone. Now a program with a table, two indexes, searching and
lists has 16 KB of it, because:

- **All state is in statics.** The price: only one database can be open at a time. A second one stops the program with a message that says so.
- **One piece of code for all tables**, with a description of the fields that `table!` makes, instead of one per type.
- **Errors jump** (`asm/try.s`): inside of the crate, an error goes back directly to the API's function, instead of from call to
  call. Nothing on the way may need cleaning up: no open file, no blocked interrupts. The API itself gives `Result`s as everywhere.

The details are in `docs/c64-notes.md`. With it came shorter serial loops in assembly for `c64-kernal` and `c64-iec` (`asm/serial.s`, 2.2 KB less
for each program with files), and `c64_test::tests_small!` for test programs without Rust's formatting (9 KB less).

## Faster writing of whole blocks

`Records` had to read four blocks for nothing after every write, because of a bug in the drive (ADR 0054). With cards of 254 bytes the worse
half of it can't happen, and going to the next card twice is enough: 1.45 instead of 1.88 seconds per block. `iec_records_blocks` checks that
with random steps near the last card; without the cure it fails at once.

## Alternatives

- **Own blocks (`U1`, `U2`) instead of a relative file**: measured, 1.1 to 1.3 seconds per block, hardly faster. "Validate" would give the blocks
  free, and the database would be lost.
- **Undo journal** (write the old bytes first): two writes before every page. Ours needs one for many changes.
- **Hash tables**: one access instead of two or three, but no sorted lists, and sorted lists are what business programs consist of.
- **Generic code per table**, as Rust libraries do it: 3 to 4 KB more for each table.
- **A journal of 12 or 36 pages**: 50 records more took 128 block writes with 12, 87 with 24, 80 with 36.
- **Compressed or variable-length records**: more records per block, but an update could need another place. Perhaps later.

## Limits

- 8 tables per database, 1 to 4 drives, records up to 240 bytes, indexed fields up to 40.
- **A page (not the journal, not the catalogue) that is physically being written when the power goes can be lost.** The drive needs some hundredths
  of a second for that. Protection would need a second copy of every page first.
- Tested with 1541s. Not with 1571, 1581, an SD2IEC or a real drive.
- A new file grows by two blocks per second, so making a database takes 27 seconds, and adding many records some seconds each.
- Changing the fields of a table means making a new one; `export` and `import` help.

## Tests

On the PC (`c64-data/host`, case `host-c64-data`): the same source with drives that exist only in memory. 15 tests: thousands of random steps against a
model, also with the power going at any write (the block lost, written or torn), full disks, drives that refuse to work, forgotten disks.
Forty deliberate breakages of the source are all noticed.

In VICE with exact 1541s: `data_database` (one drive and three), `data_power` (the drives are reset in the middle), `data_open` (wrong
disks and files), `data_export`, `data_import` (files for and from a PC, compared byte by byte in the disk's image), `data_speed`.

**Random tests need many seeds.** The normal run uses few. Thirty more found a lost change: writing a record again without changing it, right after a
`save` and before `close`, threw away what was saved before. 250 more found that `together` had less room if there were unsaved changes before
it; now it saves first. And 400 more that a single `add` could be too much for the memory, if full index pages had to be split on every
level; now they are split one by one before (`tree::make_room`), so 12 blocks are enough to add to every table, and 16 to change
four indexed fields at once. All three have tests of their own (`the_same_once_more`, `survives_power_cuts`, `little_memory`).

The PC had believed that a drive refuses to open a relative file as a normal one. A 1541 opens it. Every second opening of a database failed, with all
tests on the PC green: so the tests on the exact drive stay, slow as they are.
