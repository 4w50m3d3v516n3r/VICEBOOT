//! The tests of the RAM disk as a KERNAL drive (`RamDisk::install_drive`, ADR 0083 addendum 2), for every kind of
//! expansion: LOAD, VERIFY and SAVE, OPEN, CHRIN, CHROUT and CLOSE through the KERNAL's own functions on device 12,
//! checked against the RAM disk's API. The programs that call them start their stack at $CE00, below the drive.

use c64::expansion::ramdisk::FileType;
use c64::expansion::{self, RamDisk};
use c64::prelude::*;
use c64_test::{Log, log};

use crate::common::{check, cycles, fresh, pattern, reads_pattern};

static mut BUFFER: [u8; 1000] = [0; 1000];

fn buffer() -> &'static mut [u8] {
    // SAFETY: one test at a time, each asks once.
    unsafe { &mut *core::ptr::addr_of_mut!(BUFFER) }
}

/// `len` bytes of memory from `at`, which this program doesn't use (checked by the caller).
fn memory(at: u16, len: usize) -> &'static mut [u8] {
    // SAFETY: free memory between the program's end and its stack.
    unsafe { core::slice::from_raw_parts_mut(at as *mut u8, len) }
}

fn peek16(at: u16) -> u16 {
    // SAFETY: reading memory.
    unsafe { u16::from_le_bytes([core::ptr::read_volatile(at as *const u8), core::ptr::read_volatile((at + 1) as *const u8)]) }
}

/// A new RAM disk of 256 KB, and the drive as device 12.
fn installed() -> RamDisk {
    let d = fresh(256 * 1024);
    let mut e = expansion::find().expect("an expansion");
    check(d.install_drive(&mut e, 12).is_ok());
    d
}

fn fill(b: &mut [u8], salt: u8) {
    for (i, x) in b.iter_mut().enumerate() {
        *x = pattern(i as u32, salt);
    }
}

fn holds(b: &[u8], salt: u8) -> bool {
    b.iter().enumerate().all(|(i, &x)| x == pattern(i as u32, salt))
}

/// LOAD with SA 1 (or 0 to `to`): the end address it gives.
fn load(name: &[u8], sa: u8, to: u16) -> Result<u16, raw::Error> {
    raw::setlfs(1, 12, sa);
    raw::setnam(name);
    // SAFETY: the callers load into memory of their own.
    unsafe { raw::load(false, to) }
}

/// VERIFY: whether the memory is the same as the file.
fn same(name: &[u8]) -> bool {
    raw::setlfs(1, 12, 1);
    raw::setnam(name);
    // SAFETY: writes nothing.
    let r = unsafe { raw::load(true, 0) };
    check(r.is_ok());
    raw::readst() & 0x10 == 0
}

fn save(name: &[u8], from: u16, len: u16) {
    raw::setlfs(1, 12, 1);
    raw::setnam(name);
    check(raw::save(from, from + len).is_ok());
}

/// The file `name` of the RAM disk, read with its API: a program at `address`, `len` bytes of `pattern(.., salt)`.
fn stored(d: &RamDisk, name: &str, address: u16, len: u32, salt: u8) -> bool {
    let Ok(mut f) = d.open_file(name) else { return false };
    let mut two = [0u8; 2];
    f.len() == len + 2 && f.read(&mut two) == Ok(2) && u16::from_le_bytes(two) == address && reads_pattern(&mut f, 0, len, salt, 64)
}

/// SAVE and LOAD of a buffer, at its own address and at another; VERIFY; `*` and `?`; `@:`; a file of the API.
pub fn loads_and_saves() {
    let d = installed();
    let b = buffer();
    let at = b.as_ptr() as usize as u16;
    fill(b, 1);
    save(b"PATTERN", at, 1000);
    check(stored(&d, "pattern", at, 1000, 1));
    b.fill(0);
    check(load(b"PATTERN", 1, 0) == Ok(at + 1000));
    check(holds(b, 1));
    check(raw::readst() == 0x40);
    check(load(b"0:PAT*", 1, 0) == Ok(at + 1000));
    check(load(b"PATT?RN", 1, 0) == Ok(at + 1000));
    // SA 0: where we want it.
    save(b"HALF", at, 500);
    b.fill(0);
    check(load(b"HALF", 0, at + 500) == Ok(at + 1000));
    check(holds(&b[500..], 1) && b[..500].iter().all(|&x| x == 0));
    // VERIFY.
    fill(b, 1);
    check(same(b"PATTERN"));
    b[999] ^= 1;
    check(!same(b"PATTERN"));
    // A SAVE over a file that is there changes nothing, as on a 1541; with `@:` it replaces it.
    fill(b, 3);
    save(b"PATTERN", at, 1000);
    check(stored(&d, "pattern", at, 1000, 1));
    save(b"@:PATTERN", at, 1000);
    check(stored(&d, "pattern", at, 1000, 3));
    check(d.directory().count() == 2);
    // A file saved through the API, loaded through the KERNAL.
    fill(b, 4);
    check(d.save("api", at, 600) == Ok(()));
    b.fill(0);
    check(load(b"API", 1, 0) == Ok(at + 600));
    check(holds(&b[..600], 4));
}

/// The drive's work area, $8800-$9FFF, is swapped with the drive's code for each LOAD and SAVE: what a program has
/// there is saved and loaded all the same, also across its edge; the drive's own place can't be loaded over. This
/// program's own code is there (it has more than 40 KB): it is saved, compared, and loaded over itself, which only
/// works if every byte comes back as it was.
pub fn work_area() {
    let d = installed();
    check(mem::program_end() > 0x9000);
    let w = memory(0x8700, 0x700);
    save(b"WORK", 0x8700, 0x700);
    let mut f = d.open_file("work").ok().expect("the file");
    let mut piece = [0u8; 64];
    check(f.len() == 0x702 && f.read(&mut piece[..2]) == Ok(2) && piece[..2] == [0x00, 0x87]);
    for part in w.chunks(64) {
        check(f.read(&mut piece) == Ok(part.len()) && piece[..part.len()] == *part);
    }
    drop(f);
    check(same(b"WORK"));
    check(load(b"WORK", 1, 0) == Ok(0x8E00));
    check(same(b"WORK"));
    // One byte different in the file, in the work area: VERIFY sees it.
    check(d.save("other", 0x8700, 0x700) == Ok(()));
    let mut f = d.open_file("other").ok().expect("the file");
    f.seek(2 + 0x400);
    check(f.write(&[w[0x400] ^ 1]) == Ok(()));
    f.close();
    check(!same(b"OTHER"));
    // Over $CE00: ?OUT OF MEMORY, and the drive still works.
    check(d.save("high", 0xCD00, 0x200) == Ok(()));
    check(load(b"HIGH", 1, 0) == Err(raw::Error(16)));
    check(load(b"WORK", 1, 0) == Ok(0x8E00));
}

/// What isn't there, and the KERNAL's own errors.
pub fn errors() {
    let _d = installed();
    let at = buffer().as_ptr() as usize as u16;
    check(load(b"MISSING", 1, 0) == Err(raw::Error(4)));
    check(load(b"", 1, 0) == Err(raw::Error(8)));
    check(load(b"0:", 1, 0) == Err(raw::Error(8)));
    // OPEN: file 0 is the keyboard's, a file can't be opened twice.
    check(open(0, 2, b"X,S,W") == Err(raw::Error(6)));
    check(open(2, 2, b"X,S,W") == Ok(()));
    check(open(2, 3, b"Y,S,W") == Err(raw::Error(2)));
    check(raw::close(2) == Ok(()));
    // Another device still goes to the KERNAL: no drive 9 in this C64.
    raw::setlfs(1, 9, 1);
    raw::setnam(b"X");
    // SAFETY: there is no such drive.
    check(unsafe { raw::load(false, at) } == Err(raw::Error(5)));
}

/// Installed twice, the drive is there once; removed, the KERNAL's own LOAD and SAVE are back.
pub fn removed() {
    // The tests before have left one installed.
    expansion::ramdisk::remove_drive();
    // The KERNAL's own LOAD and SAVE (`nload`, `nsave`), and the vectors from OPEN on.
    let before = (peek16(0x0330), peek16(0x0332));
    check(before == (0xF4A5, 0xF5ED));
    let mut vectors = [0u16; 13];
    for (i, v) in vectors.iter_mut().enumerate() {
        *v = peek16(0x031A + 2 * i as u16);
    }
    installed();
    let d = installed();
    check(peek16(0x0330) >= 0xCE00 && peek16(0x0332) >= 0xCE00);
    check(peek16(0x031A) >= 0xCE00 && peek16(0x032C) == vectors[9]);
    save(b"TWICE", 0x0400, 40);
    check(d.open_file("twice").is_ok_and(|f| f.len() == 42));
    check(expansion::ramdisk::remove_drive());
    check((peek16(0x0330), peek16(0x0332)) == before);
    check(vectors.iter().enumerate().all(|(i, &v)| peek16(0x031A + 2 * i as u16) == v));
    check(!expansion::ramdisk::remove_drive());
}

/// How long a LOAD and a SAVE of 8,000 bytes take, logged in hundreds of cycles; `load`, `save`: the most.
pub fn speed(load_most: u32, save_most: u32) {
    let d = installed();
    check(d.save("picture", 0xE000, 8000) == Ok(()));
    let l = cycles(|| check(load(b"PICTURE", 1, 0) == Ok(0xE000 + 8000)));
    let s = cycles(|| save(b"@:PICTURE", 0xE000, 8000));
    log!("LOAD 8000: ");
    Log::number((l / 100).min(65535) as u16);
    log!("00; SAVE 8000: ");
    Log::number((s / 100).min(65535) as u16);
    log!("00; ");
    if !c64_test::SMALL {
        check(l <= load_most && s <= save_most);
    }
}

// ---- files: OPEN, CHRIN, CHROUT, CLOSE (R2b) ----------------------------------------------------------------------

/// OPEN on device 12: the KERNAL's answer (what goes wrong in the drive only shows when reading).
fn open(file: u8, sa: u8, name: &[u8]) -> Result<(), raw::Error> {
    raw::setlfs(file, 12, sa);
    raw::setnam(name);
    raw::open()
}

/// `bytes` into the open file `file` (CHKOUT, CHROUT each, CLRCHN).
fn put(file: u8, bytes: impl Iterator<Item = u8>) {
    check(raw::chkout(file).is_ok());
    bytes.for_each(raw::chrout);
    raw::clrchn();
}

/// Reads `file` as BASIC's GET# does (CHKIN, CHRIN, CLRCHN for each byte) until the status isn't 0, at most `most`
/// bytes: how many came, whether they were `pattern(.., salt)`, and the status after the last.
fn get(file: u8, salt: u8, most: u32) -> (u32, bool, u8) {
    let mut n = 0;
    let mut same = true;
    loop {
        check(raw::chkin(file).is_ok());
        let b = raw::chrin().ok().unwrap_or(0);
        let status = raw::readst();
        raw::clrchn();
        same &= b == pattern(n, salt);
        n += 1;
        if status != 0 || n >= most {
            return (n, same, status);
        }
    }
}

/// Whether reading `file` gives nothing: 13 at once, with the status $42.
fn nothing(file: u8) -> bool {
    check(raw::chkin(file).is_ok());
    let b = raw::chrin();
    let status = raw::readst();
    raw::clrchn();
    b == Ok(13) && status == 0x42
}

/// The file `name` of the RAM disk: `len` bytes of `pattern(.., salt)`, finished, of type `kind`.
fn holds_file(d: &RamDisk, name: &str, kind: FileType, len: u32, salt: u8) -> bool {
    let entry = d.directory().find(|e| e.name() == name);
    let Ok(mut f) = d.open_file(name) else { return false };
    entry.is_some_and(|e| e.file_type() == kind && e.is_finished() && e.len() == len) && reads_pattern(&mut f, 0, len, salt, 64)
}

/// Files written and read a byte at a time, ending inside a block, at its end and just after it: every byte comes back,
/// the status is $40 with the last one, and a read after it gives 13 and $42 (as the KERNAL's CHRIN once CHKIN has set
/// the status to 0 again); while the status isn't 0, CHRIN gives 13 without reading.
pub fn sequential() {
    let d = installed();
    for (i, len) in [1u32, 255, 256, 257, 600].into_iter().enumerate() {
        let salt = i as u8;
        let digit = b'0' + salt;
        check(open(2, 2, &[b'F', digit, b',', b'S', b',', b'W']) == Ok(()));
        put(2, (0..len).map(|k| pattern(k, salt)));
        check(raw::close(2) == Ok(()));
        check(holds_file(&d, ["f0", "f1", "f2", "f3", "f4"][i], FileType::Seq, len, salt));
        check(open(3, 3, &[b'F', digit]) == Ok(()));
        check(get(3, salt, len + 5) == (len, true, 0x40));
        check(nothing(3));
        check(raw::close(3) == Ok(()));
    }
    // Without CHKIN in between: the status stays, CHRIN gives 13.
    check(open(3, 3, b"F0") == Ok(()));
    check(raw::chkin(3) == Ok(()));
    check(raw::chrin() == Ok(pattern(0, 0)) && raw::readst() == 0x40);
    check(raw::chrin() == Ok(13) && raw::readst() == 0x40);
    raw::clrchn();
    check(raw::close(3) == Ok(()));
    // An empty file.
    check(open(2, 2, b"EMPTY,S,W") == Ok(()));
    check(raw::close(2) == Ok(()));
    check(holds_file(&d, "empty", FileType::Seq, 0, 0));
    check(open(3, 3, b"EMPTY") == Ok(()));
    check(nothing(3));
    check(raw::close(3) == Ok(()));
}

/// `,A` writes on at the end; a file that is there isn't written over, `@0:` replaces it; a type that doesn't match, a
/// name that isn't there: nothing to read; SA 1 and 0 write and read a program, which LOAD then loads.
pub fn modes() {
    let d = installed();
    check(open(2, 2, b"LOG,S,W") == Ok(()));
    put(2, (0..100).map(|k| pattern(k, 7)));
    check(raw::close(2) == Ok(()));
    check(open(2, 2, b"LOG,A") == Ok(()));
    put(2, (100..150).map(|k| pattern(k, 7)));
    check(raw::close(2) == Ok(()));
    check(holds_file(&d, "log", FileType::Seq, 150, 7));
    check(open(2, 2, b"LOG,S,W") == Ok(()));
    put(2, (0..10).map(|k| pattern(k, 9)));
    check(raw::close(2) == Ok(()));
    check(holds_file(&d, "log", FileType::Seq, 150, 7));
    check(open(2, 2, b"@0:LOG,S,W") == Ok(()));
    put(2, (0..10).map(|k| pattern(k, 9)));
    check(raw::close(2) == Ok(()));
    check(holds_file(&d, "log", FileType::Seq, 10, 9));
    check(d.directory().count() == 1);
    check(open(3, 3, b"LOG,P,R") == Ok(()) && nothing(3) && raw::close(3) == Ok(()));
    check(open(3, 3, b"NOPE") == Ok(()) && nothing(3) && raw::close(3) == Ok(()));
    check(open(3, 3, b"L*") == Ok(()) && get(3, 9, 20) == (10, true, 0x40) && raw::close(3) == Ok(()));
    // A program through SA 1, loaded where its first two bytes say.
    let b = buffer();
    let at = b.as_ptr() as usize as u16;
    check(open(4, 1, b"PROG") == Ok(()));
    put(4, at.to_le_bytes().into_iter().chain((0..300).map(|k| pattern(k, 5))));
    check(raw::close(4) == Ok(()));
    check(d.directory().find(|e| e.name() == "prog").is_some_and(|e| e.file_type() == FileType::Prg && e.len() == 302));
    b.fill(0);
    check(load(b"PROG", 1, 0) == Ok(at + 300));
    check(holds(&b[..300], 5));
    check(open(4, 0, b"PROG") == Ok(()));
    check(raw::chkin(4) == Ok(()) && raw::chrin() == Ok(at as u8) && raw::chrin() == Ok((at >> 8) as u8));
    raw::clrchn();
    check(raw::close(4) == Ok(()));
}

/// Two files written at once; a file being written can't be read; a fifth file gets no channel; CLALL leaves the
/// drive's files open, and opening the same secondary address again finishes the one that was there.
pub fn channels() {
    let d = installed();
    check(open(2, 2, b"A,S,W") == Ok(()));
    check(open(3, 3, b"B,S,W") == Ok(()));
    for k in 0..300 {
        put(2, core::iter::once(pattern(k, 1)));
        put(3, core::iter::once(pattern(k, 2)));
    }
    check(open(4, 4, b"B") == Ok(()) && nothing(4) && raw::close(4) == Ok(()));
    check(raw::close(2) == Ok(()) && raw::close(3) == Ok(()));
    check(holds_file(&d, "a", FileType::Seq, 300, 1));
    check(holds_file(&d, "b", FileType::Seq, 300, 2));
    for (file, name) in [(2u8, b"C1,S,W"), (3, b"C2,S,W"), (4, b"C3,S,W"), (5, b"C4,S,W"), (6, b"C5,S,W")] {
        check(open(file, file, name) == Ok(()));
        put(file, (0..3).map(|k| pattern(k, file)));
    }
    for file in 2..=6 {
        check(raw::close(file) == Ok(()));
    }
    for (file, name) in [(2u8, "c1"), (3, "c2"), (4, "c3"), (5, "c4")] {
        check(holds_file(&d, name, FileType::Seq, 3, file));
    }
    check(d.open_file("c5").is_err());
    check(open(2, 2, b"KEEP,S,W") == Ok(()));
    put(2, (0..3).map(|k| pattern(k, 4)));
    raw::clall();
    check(d.directory().find(|e| e.name() == "keep").is_some_and(|e| !e.is_finished()));
    check(open(2, 2, b"OTHER,S,W") == Ok(()));
    check(raw::close(2) == Ok(()));
    check(holds_file(&d, "keep", FileType::Seq, 3, 4));
}

/// How long a byte takes through CHROUT and CHRIN, on average over 8,000 with one CHKOUT or CHKIN, logged in cycles:
/// the call from Rust and the drive's least (`call`: CHROUT to a file of ours without a channel), and all of it;
/// `write`, `read`: the most for a byte, all of it.
pub fn byte_speed(write: u32, read: u32) {
    let _d = installed();
    check(open(4, 4, b"") == Ok(()));
    check(raw::chkout(4) == Ok(()));
    let call = cycles(|| (0..8000u32).for_each(|k| raw::chrout(k as u8))) / 8000;
    raw::clrchn();
    check(raw::close(4) == Ok(()));
    check(open(2, 2, b"BYTES,S,W") == Ok(()));
    check(raw::chkout(2) == Ok(()));
    let w = cycles(|| (0..8000u32).for_each(|k| raw::chrout(pattern(k, 6)))) / 8000;
    raw::clrchn();
    check(raw::close(2) == Ok(()));
    check(open(3, 3, b"BYTES") == Ok(()));
    check(raw::chkin(3) == Ok(()));
    let mut same = true;
    let r = cycles(|| (0..8000u32).for_each(|k| same &= raw::chrin() == Ok(pattern(k, 6)))) / 8000;
    check(same && raw::readst() == 0x40);
    raw::clrchn();
    check(raw::close(3) == Ok(()));
    log!("a byte: the call ");
    Log::number(call as u16);
    log!(", CHROUT ");
    Log::number(w as u16);
    log!(", CHRIN ");
    Log::number(r as u16);
    log!("; ");
    if !c64_test::SMALL {
        check(w <= write && r <= read);
    }
}

/// File names in the swapped memory (BASIC keeps its strings at the top of its memory, which is there): in the work
/// area's common part (up to $9800, which the resident part swaps) and in the overlays' place after it (which the work
/// area swaps itself); LOAD and SAVE of memory across the border, their names inside it. Only the KERNAL checks what
/// came, so that the program stays small enough to leave $9700 on free.
pub fn names_in_work_area() {
    check(mem::program_end() <= 0x9700);
    let _d = installed();
    for (at, salt) in [(0x9780u16, 8u8), (0x9a80, 9)] {
        let name = memory(at, 11);
        name.copy_from_slice(b"WORKSEQ,S,W");
        name[3] = b'0' + salt;
        raw::setlfs(2, 12, 2);
        raw::setnam(name);
        check(raw::open() == Ok(()));
        put(2, (0..300).map(|k| pattern(k, salt)));
        check(raw::close(2) == Ok(()));
        check(open(3, 3, &name[..7]) == Ok(()) && get(3, salt, 400) == (300, true, 0x40) && raw::close(3) == Ok(()));
    }
    let w = memory(0x9700, 0x400);
    fill(w, 3);
    save(b"WDATA", 0x9700, 0x400);
    check(same(b"WDATA"));
    w.fill(0);
    check(load(b"WDATA", 1, 0) == Ok(0x9b00));
    check(holds(w, 3));
    // Its name inside the memory it is loaded into, in both parts.
    for at in [0x9790u16, 0x9a90] {
        w.fill(0);
        let name = memory(at, 5);
        name.copy_from_slice(b"WDATA");
        raw::setlfs(1, 12, 1);
        raw::setnam(name);
        // SAFETY: into this program's free memory.
        check(unsafe { raw::load(false, 0) } == Ok(0x9b00));
        check(holds(w, 3));
    }
}

// ---- the command channel and the directory (R2c) ------------------------------------------------------------------

/// Reads the command channel (file 15, open) as INPUT# does, up to its return: whether it says `text`. Another text
/// goes to the log.
fn status_is(text: &[u8]) -> bool {
    let mut got = [0u8; 48];
    let mut n = 0;
    check(raw::chkin(15).is_ok());
    loop {
        let b = raw::chrin().ok().unwrap_or(0);
        if b == 13 || n == got.len() {
            break;
        }
        got[n] = b;
        n += 1;
    }
    raw::clrchn();
    let same = got[..n] == *text;
    if !same {
        log!("status: ");
        got[..n].iter().for_each(|&b| Log::byte(b));
        log!("\n");
    }
    same
}

/// A command for the command channel (file 15, open), as `PRINT#15,"..."` sends it: with a return.
fn command(text: &[u8]) {
    put(15, text.iter().copied().chain([13]));
}

/// A sequential file of `pattern(k, salt)` for each `k` of `bytes`, through the KERNAL; `name` with its `,S,W`.
fn write_seq(name: &[u8], bytes: core::ops::Range<u32>, salt: u8) {
    check(open(2, 2, name) == Ok(()));
    put(2, bytes.map(|k| pattern(k, salt)));
    check(raw::close(2) == Ok(()));
}

/// The command channel as a 1541's: its message first (73), then 00, OK; the errors of LOAD and OPEN, each read once;
/// the commands S, R, C, N, I, V, U and their errors, sent with PRINT# and as OPEN's name.
pub fn command_channel() {
    let d = installed();
    let free = d.free_blocks();
    check(open(15, 15, b"") == Ok(()));
    check(status_is(b"73,C64-RS RAM DRIVE,00,00"));
    check(status_is(b"00, OK,00,00"));
    check(status_is(b"00, OK,00,00"));
    // What went wrong in the drive.
    check(load(b"MISSING", 1, 0) == Err(raw::Error(4)));
    check(status_is(b"62, FILE NOT FOUND,00,00"));
    check(status_is(b"00, OK,00,00"));
    write_seq(b"ONE,S,W", 0..300, 1);
    write_seq(b"TWO,S,W", 300..500, 1);
    write_seq(b"TEN,S,W", 0..10, 2);
    check(status_is(b"00, OK,00,00"));
    for (name, error) in [(&b"ONE,S,W"[..], &b"63, FILE EXISTS,00,00"[..]), (b"ONE,P", b"64, FILE TYPE MISMATCH,00,00"),
        (b"NOPE", b"62, FILE NOT FOUND,00,00"), (b"A*,S,W", b"33,SYNTAX ERROR,00,00"), (b"0:", b"34,SYNTAX ERROR,00,00")]
    {
        check(open(3, 3, name) == Ok(()) && raw::close(3) == Ok(()));
        check(status_is(error));
    }
    // C: one after the other, in a new file.
    command(b"C:BOTH=ONE,TWO");
    check(status_is(b"00, OK,00,00"));
    check(holds_file(&d, "both", FileType::Seq, 500, 1));
    command(b"C:BOTH=TEN");
    check(status_is(b"63, FILE EXISTS,00,00"));
    command(b"C0:NEW=ONE,NOPE");
    check(status_is(b"62, FILE NOT FOUND,00,00"));
    check(d.directory().count() == 4);
    // R: a new name.
    command(b"R0:UNO=ONE");
    check(status_is(b"00, OK,00,00"));
    check(holds_file(&d, "uno", FileType::Seq, 300, 1) && d.directory().count() == 4);
    command(b"R:UNO=TWO");
    check(status_is(b"63, FILE EXISTS,00,00"));
    command(b"R:X=NOPE");
    check(status_is(b"62, FILE NOT FOUND,00,00"));
    // S: as many as fit, their number in the message.
    command(b"S:T*");
    check(status_is(b"01, FILES SCRATCHED,02,00"));
    command(b"S0:NOPE");
    check(status_is(b"01, FILES SCRATCHED,00,00"));
    command(b"S:UNO,B?TH");
    check(status_is(b"01, FILES SCRATCHED,02,00"));
    check(d.directory().count() == 0 && d.free_blocks() == free);
    // Nothing to do, a 1541's reset, what isn't a command.
    for (c, answer) in [(&b"I"[..], &b"00, OK,00,00"[..]), (b"V0", b"00, OK,00,00"), (b"UI+", b"00, OK,00,00"),
        (b"UJ", b"73,C64-RS RAM DRIVE,00,00"), (b"X", b"31,SYNTAX ERROR,00,00"), (b"S", b"34,SYNTAX ERROR,00,00"),
        (b"R:A", b"34,SYNTAX ERROR,00,00")]
    {
        command(c);
        check(status_is(answer));
    }
    // Without a return; longer than a 1541's 40 bytes.
    write_seq(b"ONE,S,W", 0..1, 1);
    put(15, b"S:ONE".iter().copied());
    check(status_is(b"01, FILES SCRATCHED,01,00"));
    put(15, (0..300).map(|_| b'S'));
    check(status_is(b"32,SYNTAX ERROR,00,00"));
    check(status_is(b"00, OK,00,00"));
    // N: an empty disk, its name.
    write_seq(b"KEEP,S,W", 0..2000, 3);
    command(b"N:NEW DISK,01");
    check(status_is(b"00, OK,00,00"));
    check(d.directory().count() == 0 && d.free_blocks() == free);
    check(raw::close(15) == Ok(()));
    // A command as OPEN's name.
    write_seq(b"KEEP,S,W", 0..20, 3);
    check(open(15, 15, b"S:KEEP") == Ok(()));
    check(status_is(b"01, FILES SCRATCHED,01,00"));
    check(raw::close(15) == Ok(()));
}

/// Open files and the command channel: a scratched file's channel reads nothing more and writes nowhere, so does every
/// channel after N; CLOSE 15 closes all of the drive's files, which are finished then.
pub fn command_and_files() {
    let d = installed();
    check(open(15, 15, b"") == Ok(()));
    write_seq(b"OLD,S,W", 0..50, 3);
    check(open(2, 2, b"LOG,S,W") == Ok(()));
    put(2, (0..300).map(|k| pattern(k, 4)));
    check(open(3, 3, b"OLD") == Ok(()));
    check(open(4, 4, b"OLD") == Ok(()));
    check(raw::chkin(4) == Ok(()) && raw::chrin() == Ok(pattern(0, 3)));
    raw::clrchn();
    command(b"S:LOG,OLD");
    check(status_is(b"01, FILES SCRATCHED,02,00"));
    put(2, (300..600).map(|k| pattern(k, 4)));
    check(nothing(3) && nothing(4));
    for f in [2, 3, 4] {
        check(raw::close(f) == Ok(()));
    }
    check(d.directory().count() == 0);
    // N, with files open.
    write_seq(b"OLD,S,W", 0..50, 3);
    check(open(2, 2, b"LOG,S,W") == Ok(()));
    check(open(3, 3, b"OLD") == Ok(()));
    command(b"N:EMPTY");
    check(status_is(b"00, OK,00,00"));
    put(2, (0..10).map(|k| pattern(k, 4)));
    check(nothing(3));
    check(raw::close(2) == Ok(()) && raw::close(3) == Ok(()));
    check(d.directory().count() == 0);
    // CLOSE 15: the file being written is finished; closed again, nothing happens to it.
    check(open(2, 2, b"LAST,S,W") == Ok(()));
    put(2, (0..20).map(|k| pattern(k, 5)));
    check(raw::close(15) == Ok(()));
    check(holds_file(&d, "last", FileType::Seq, 20, 5));
    check(raw::close(2) == Ok(()));
    check(holds_file(&d, "last", FileType::Seq, 20, 5));
    // A new channel for it: the old ones are free again.
    for f in 2..6 {
        check(open(f, f, b"LAST") == Ok(()));
    }
    check(get(5, 5, 30) == (20, true, 0x40));
    for f in 2..6 {
        check(raw::close(f) == Ok(()));
    }
}

/// A line of the listing as a 1541 makes it (lstdir.s): the link $0101, the number, 27 characters of text, 0. The
/// type's last letter in column 24, one more to the left for each digit of the number after its first; the name in
/// quotes from 21 columns before it, `*` in front of the type if the file is unfinished.
fn dir_line(blocks: u16, name: &[u8], kind: &[u8; 3], finished: bool) -> [u8; 32] {
    let mut l = [b' '; 32];
    l[..2].copy_from_slice(&[1, 1]);
    l[2..4].copy_from_slice(&blocks.to_le_bytes());
    l[31] = 0;
    let x = 4 + 24 - [10, 100].iter().filter(|&&n| blocks >= n).count();
    l[x - 2..=x].copy_from_slice(kind);
    if !finished {
        l[x - 3] = b'*';
    }
    l[x - 21] = b'"';
    l[x - 20..x - 20 + name.len()].copy_from_slice(name);
    l[x - 20 + name.len()] = b'"';
    l
}

/// The disk's line: number 0, its name in reverse and quotes, its ID; and the last: the blocks free.
fn dir_head(name: &[u8]) -> [u8; 30] {
    let mut l = [b' '; 30];
    l[..4].copy_from_slice(&[1, 1, 0, 0]);
    l[4] = 0x12;
    l[5] = b'"';
    l[6..6 + name.len()].copy_from_slice(name);
    l[22..].copy_from_slice(b"\" RD 1A\0");
    l
}

fn dir_foot(free: u16) -> [u8; 32] {
    let mut l = [b' '; 32];
    l[..2].copy_from_slice(&[1, 1]);
    l[2..4].copy_from_slice(&free.to_le_bytes());
    l[4..16].copy_from_slice(b"BLOCKS FREE.");
    l[29..].copy_from_slice(&[0, 0, 0]);
    l
}

/// The listing in `buffer()` up to `end`, as LOAD with SA 0 leaves it there: the disk's line, `files`, the blocks free.
fn listed(end: u16, name: &[u8], files: &[[u8; 32]], free: u16) -> bool {
    let b = buffer();
    let len = (end - b.as_ptr() as usize as u16) as usize;
    let mut want = [0u8; 300];
    want[..30].copy_from_slice(&dir_head(name));
    let mut at = 30;
    for f in files {
        want[at..at + 32].copy_from_slice(f);
        at += 32;
    }
    want[at..at + 32].copy_from_slice(&dir_foot(free));
    at += 32;
    if len != at {
        log!("listing: ");
        Log::number(len as u16);
        log!(" bytes, not ");
        Log::number(at as u16);
        log!("\n");
    }
    let first = (0..len.min(at)).find(|&i| b[i] != want[i]);
    if let Some(i) = first {
        log!("listing differs at ");
        Log::number(i as u16);
        log!(": ");
        b[i..len.min(i + 32)].iter().for_each(|&x| Log::byte(if (32..127).contains(&x) { x } else { b'.' }));
        log!("\n");
    }
    len == at && first.is_none()
}

/// `LOAD"$",12` and `OPEN 2,12,0,"$"`: the 1541's listing, its columns for 0, 1, 2 and 3 digits, an unfinished file,
/// patterns; one listing open at a time.
pub fn listing() {
    let d = installed();
    let at = buffer().as_ptr() as usize as u16;
    check(open(15, 15, b"N:MY FILES") == Ok(()));
    check(status_is(b"00, OK,00,00"));
    write_seq(b"EMPTY,S,W", 0..0, 0);
    write_seq(b"SMALL,P,W", 0..600, 0);
    write_seq(b"MIDDLE,U,W", 0..2600, 0);
    write_seq(b"0123456789ABCDEF,S,W", 0..1, 0);
    let mut f = d.create("large").ok().expect("room");
    crate::common::write_pattern(&mut f, 0, 25_600, 0, 128);
    f.close();
    check(open(4, 4, b"OPEN,S,W") == Ok(()));
    put(4, (0..300).map(|k| pattern(k, 0)));
    let free = d.free_blocks();
    let files = [
        dir_line(0, b"EMPTY", b"SEQ", true),
        dir_line(3, b"SMALL", b"PRG", true),
        dir_line(11, b"MIDDLE", b"USR", true),
        dir_line(1, b"0123456789ABCDEF", b"SEQ", true),
        dir_line(100, b"LARGE", b"SEQ", true),
        // Unfinished: 0 blocks, as on a 1541, which writes them into the directory when it closes the file.
        dir_line(0, b"OPEN", b"SEQ", false),
    ];
    check(load(b"$", 0, at).is_ok_and(|end| listed(end, b"MY FILES        ", &files, free)));
    check(load(b"$0", 0, at).is_ok_and(|end| listed(end, b"MY FILES        ", &files, free)));
    check(load(b"$:M*", 0, at).is_ok_and(|end| listed(end, b"MY FILES        ", &files[2..3], free)));
    check(load(b"$0:?PEN", 0, at).is_ok_and(|end| listed(end, b"MY FILES        ", &files[5..], free)));
    check(load(b"$:NOPE", 0, at).is_ok_and(|end| listed(end, b"MY FILES        ", &[], free)));
    // With SA 1: at $0401 (on the screen here), where the address in front of it says.
    let b = buffer();
    let len = 30 + 7 * 32;
    check(load(b"$", 0, at).is_ok());
    check(load(b"$", 1, 0) == Ok(0x0401 + len as u16) && *memory(0x0401, len) == b[..len]);
    // OPEN: the same bytes, with the address; at most one at a time. (The drive knows its channels by their secondary
    // address: another listing on SA 0 would take the place of the first, as on a 1541.)
    check(open(2, 0, b"$") == Ok(()));
    check(open(3, 3, b"$") == Ok(()));
    check(status_is(b"70,NO CHANNEL,00,00"));
    check(nothing(3) && raw::close(3) == Ok(()));
    let mut same_bytes = true;
    check(raw::chkin(2) == Ok(()));
    for k in 0..len + 2 {
        let want = match k {
            0 => 0x01,
            1 => 0x04,
            _ => b[k - 2],
        };
        let got = raw::chrin().ok().unwrap_or(0);
        let status = raw::readst();
        if same_bytes && (got != want || status != if k == len + 1 { 0x40 } else { 0 }) {
            same_bytes = false;
            log!("OPEN \"$\": byte ");
            Log::number(k as u16);
            log!(" is ");
            Log::number(got as u16);
            log!(", status ");
            Log::number(status as u16);
            log!("\n");
        }
    }
    raw::clrchn();
    check(same_bytes && nothing(2));
    check(raw::close(2) == Ok(()));
    check(raw::close(4) == Ok(()) && raw::close(15) == Ok(()));
    // Closed: the next one may come.
    check(open(2, 0, b"$:L*") == Ok(()));
    check(get(2, 0, 1000).0 == 2 + 30 + 2 * 32);
    check(raw::close(2) == Ok(()));
}

// ---- the SDK's own file API on the drive, and the next program (R2e) ---------------------------------------------

/// c64-kernal's files and disk functions on device 12: `File` goes through the KERNAL's OPEN and CHRIN, which the drive
/// hooks; the drive's message and commands, which c64-kernal reads and sends over the serial bus for a real drive, go
/// through the KERNAL too, as nothing on the bus answers for 12. Nothing is left in the KERNAL's table of files.
pub fn kernal_api() {
    use c64::kernal::disk::{self, Error};
    use c64::kernal::file::{self, File};
    let _d = installed();
    disk::select(12);
    check(disk::is_there(12));
    let free = disk::free_blocks();
    let mut b = [0u8; 300];
    fill(&mut b, 1);
    check(file::save("data", &b) == Ok(()));
    check(file::save("data", &b) == Err(Error::FileExists));
    check(disk::free_blocks().is_ok_and(|n| Ok(n + 2) == free));
    b.fill(0);
    check(file::load("data", &mut b) == Ok(300) && holds(&b, 1));
    check(file::load("nope", &mut b) == Err(Error::NotFound));
    let mut f = File::create("log").ok().expect("the file");
    check(f.write(b"HELLO\r") == Ok(()) && f.close() == Ok(()));
    check(disk::rename("log", "text") == Ok(()));
    let mut f = File::open("text").ok().expect("the file");
    check(f.read(&mut b) == Ok(6) && b[..6] == *b"HELLO\r" && f.close() == Ok(()));
    check(disk::rename("data", "text") == Err(Error::FileExists));
    check(disk::delete("text") == Ok(()) && disk::delete("text") == Err(Error::NotFound));
    let mut m = [0u8; 40];
    check(disk::command("n:fresh") == Ok(()) && disk::message(&mut m) == Ok("00, OK,00,00"));
    check(disk::free_blocks() == free && file::load("data", &mut b) == Err(Error::NotFound));
    // SAFETY: reading the KERNAL's count of open files.
    check(unsafe { core::ptr::read_volatile(0x98 as *const u8) } == 0);
}

/// What the start of the next program does (`c64::main!`, `vectors::release`): the drive's vectors point into
/// `$CE00`–`$CFFF`, which a program whose stack begins at `$D000` overwrites; such a program puts the ROM's routines
/// back, and device 12 is gone. A program that keeps below `$CE00` leaves them.
pub fn vectors_released() {
    use c64::kernal::vectors::{self, Vector};
    let d = installed();
    save(b"KEPT", 0x0400, 40);
    let hooked = [Vector::Open, Vector::Close, Vector::Chkin, Vector::Chkout, Vector::Clrchn, Vector::Chrin, Vector::Chrout,
        Vector::Getin, Vector::Load, Vector::Save];
    check(hooked.iter().all(|&v| vectors::get(v) >= 0xCE00 && vectors::get(v) != vectors::rom(v)));
    // Commodore's KERNAL (901227-03): RESTOR's table at $FD30.
    check(vectors::rom(Vector::Irq) == 0xEA31 && vectors::rom(Vector::Open) == 0xF34A && vectors::rom(Vector::Save) == 0xF5ED);
    check(vectors::rom(Vector::Clall) == vectors::get(Vector::Clall));
    check(!vectors::release(0xCE00));
    // Not through RESTOR, which writes its table into the RAM under the KERNAL too ($FD30, where a program may keep
    // its bytes).
    c64::mem::ram_write(0xFD30, 0x5A);
    c64::mem::ram_write(0xFD4F, 0xA5);
    check(vectors::release(0xD000));
    check(c64::mem::ram_read(0xFD30) == 0x5A && c64::mem::ram_read(0xFD4F) == 0xA5);
    check(hooked.iter().all(|&v| vectors::get(v) == vectors::rom(v)));
    check(load(b"X", 1, 0) == Err(raw::Error(5)));
    check(!c64::kernal::disk::is_there(12));
    // Installed again: the RAM disk and its files are as they were.
    check(d.install_drive(&mut expansion::find().expect("an expansion"), 12).is_ok());
    check(same(b"KEPT"));
}
