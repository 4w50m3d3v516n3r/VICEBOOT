//! The tests of the RAM disk as a KERNAL drive (`RamDisk::install_drive`, ADR 0083 addendum 2), for every kind of
//! expansion: LOAD, VERIFY and SAVE through the KERNAL's own functions on device 12, checked against the RAM disk's
//! API. The programs that call them start their stack at $CE00, below the drive.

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
    // The KERNAL's own LOAD and SAVE (`nload`, `nsave`).
    let before = (peek16(0x0330), peek16(0x0332));
    check(before == (0xF4A5, 0xF5ED));
    installed();
    let d = installed();
    check(peek16(0x0330) >= 0xCE00 && peek16(0x0332) >= 0xCE00);
    save(b"TWICE", 0x0400, 40);
    check(d.open_file("twice").is_ok_and(|f| f.len() == 42));
    check(expansion::ramdisk::remove_drive());
    check((peek16(0x0330), peek16(0x0332)) == before);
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
