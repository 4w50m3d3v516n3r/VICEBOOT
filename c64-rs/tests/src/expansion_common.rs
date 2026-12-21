//! The tests of `c64::expansion`, for every kind and size: each `expansion_*` program calls them with what x64sc got
//! (`c64rs::expansion_args` gives it by the program's name).

use c64::cia::{CIA2, ControlA, ControlB};
use c64::expansion::{self, Banks, Error, Kind, Records, Region};
use c64::prelude::*;
use c64_test::{Log, log};

#[track_caller]
#[inline(never)]
pub fn check(ok: bool) {
    if !ok {
        panic!("wrong");
    }
}

pub fn found(kind: Kind, size: u32) {
    let e = expansion::find().expect("an expansion");
    check(e.kind() == kind);
    log!("found ");
    Log::number((e.size() / 1024).min(65535) as u16);
    log!(" KB ");
    check(e.size() == size);
    // Asking again gives the same.
    check(expansion::find() == Some(e));
}

/// The whole free part of the expansion, as one claim.
fn everything() -> Region {
    let mut e = expansion::find().expect("an expansion");
    e.release("all");
    let free = e.free();
    check(free == e.size() - 256 - claimed_bytes(&e));
    e.claim("all", free).ok().expect("all that is free")
}

fn claimed_bytes(e: &expansion::Expansion) -> u32 {
    (0..15).filter_map(|n| e.claim_number(n)).map(|(_, r)| r.len()).sum()
}

/// Looking again leaves what is in the expansion as it was, also at the places the size test writes.
pub fn contents_kept() {
    let all = everything();
    // The first bytes of each 16 KB, where both kinds look, and the catalogue at 0.
    let mut at = 0x4000 - 256;
    let mut n = 0u8;
    while at + 2 <= all.len() {
        all.write(at, &[n, !n]);
        at += 0x4000;
        n = n.wrapping_add(1);
    }
    expansion::forget();
    let e = expansion::find().expect("still there");
    check(e.claimed("all") == Some(all));
    let (mut at, mut n) = (0x4000 - 256, 0u8);
    while at + 2 <= all.len() {
        let mut b = [0u8; 2];
        all.read(at, &mut b);
        check(b == [n, !n]);
        at += 0x4000;
        n = n.wrapping_add(1);
    }
}

pub fn claims() {
    let mut e = expansion::find().expect("an expansion");
    for n in 0..15 {
        if let Some((name, _)) = e.claim_number(n) {
            let len = name.iter().position(|&c| c == 0).unwrap_or(8);
            e.release(core::str::from_utf8(&name[..len]).unwrap_or(""));
        }
    }
    check(e.free() == e.size() - 256);
    let a = e.claim("a", 1000).ok().expect("a");
    check(a.len() == 1024 && a.start() == 256);
    let b = e.claim("b", 256).ok().expect("b");
    check(b.start() == 256 + 1024);
    // The same again, also after looking again.
    check(e.claim("a", 1000).ok() == Some(a));
    expansion::forget();
    let mut e = expansion::find().expect("an expansion");
    check(e.claimed("a") == Some(a) && e.claimed("c").is_none());
    check(e.claim("a", 2000) == Err(Error::OtherLength { len: 1024 }));
    check(e.claim("", 1) == Err(Error::Name));
    check(e.claim("ninechars", 1) == Err(Error::Name));
    check(e.claim("a b", 1) == Err(Error::Name));
    check(e.claim("huge", e.size()) == Err(Error::Full));
    // A gap is used again.
    check(e.release("a") && !e.release("a"));
    let c = e.claim("c", 512).ok().expect("c");
    check(c.start() == 256);
    // c at pages 1-2, a gap of 2 pages, b at page 5: the rest from page 6 on is the largest.
    check(e.free() == e.size() - 6 * 256);
    // 15 at most.
    let names = ["n3", "n4", "n5", "n6", "n7", "n8", "n9", "n10", "n11", "n12", "n13", "n14", "n15"];
    for name in names {
        e.claim(name, 1).ok().expect("one page");
    }
    check(e.claim("n16", 1) == Err(Error::TooMany));
    check(e.claim_number(14).is_some() && e.claim_number(15).is_none());
    for name in names {
        e.release(name);
    }
    e.release("b");
    e.release("c");
}

fn pattern(n: u16, salt: u8) -> u8 {
    (n as u8).wrapping_mul(7) ^ (n >> 8) as u8 ^ salt
}

/// Bytes moved between the expansion and every kind of C64 memory.
pub fn moves() {
    let all = everything();
    // Rust data.
    let mut data = [0u8; 300];
    for (i, b) in data.iter_mut().enumerate() {
        *b = pattern(i as u16, 1);
    }
    all.write(1000, &data);
    let mut back = [0u8; 300];
    all.read(1000, &mut back);
    check(back == data);
    // The screen into the expansion, then out again into RAM under the KERNAL, under the chips, and back.
    for i in 0..1000u16 {
        unsafe { core::ptr::write_volatile((0x0400 + i) as *mut u8, pattern(i, 2)) };
    }
    all.stash(4096, 0x0400, 1000);
    check(all.verify(4096, 0x0400, 1000));
    for place in [0xE000u16, 0xD000, 0xDF00] {
        all.fetch(4096, place, 1000);
        for i in [0u16, 1, 255, 256, 999] {
            check(mem::ram_read(place + i) == pattern(i, 2));
        }
    }
    // And from RAM under the chips into the expansion again.
    all.fill(4096, 1000, 0);
    all.stash(4096, 0xD000, 1000);
    check(all.verify(4096, 0x0400, 1000));
    check(all.verify(4096, 0xD000, 1000));
    mem::ram_write(0xD000 + 500, 0);
    check(!all.verify(4096, 0xD000, 1000));
    // Swap: the screen gets the expansion's bytes, the expansion the screen's.
    all.fill(8192, 1000, 0x20);
    all.swap(8192, 0x0400, 1000);
    check(mem::ram_read(0x0400) == 0x20 && mem::ram_read(0x07E7) == 0x20);
    let mut b = [0u8; 2];
    all.read(8192 + 998, &mut b);
    check(b == [pattern(998, 2), pattern(999, 2)]);
    // Swap with RAM under the chips, which has the pattern.
    all.fill(8192, 1000, 0x33);
    all.swap(8192, 0xD000, 1000);
    all.read(8192, &mut b);
    check(b == [pattern(0, 2), pattern(1, 2)] && mem::ram_read(0xD000) == 0x33 && mem::ram_read(0xD3E7) == 0x33);
    // The colour RAM: only through the chips.
    color_ram::fill(Color::Yellow);
    all.stash_io(12288, color_ram::BASE, 1000);
    color_ram::fill(Color::Black);
    all.fetch_io(12288, color_ram::BASE, 1000);
    check(color_ram::read(0) == Color::Yellow && color_ram::read(999) == Color::Yellow);
    // Fill, and the edges of the region.
    all.fill(0, 1000, 0xA5);
    let mut edge = [0u8; 3];
    all.read(998, &mut edge);
    check(edge == [0xA5, 0xA5, pattern(0, 1)]);
    let last = all.len() - 2;
    all.write(last, &[1, 2]);
    all.read(last, &mut b);
    check(b == [1, 2]);
}

/// Across the borders of banks, blocks and the REU's 512 KB counter.
pub fn borders() {
    let all = everything();
    // The region starts at page 1: its place p is p + 256 in the expansion.
    let mut buf = [0u8; 600];
    let mut back = [0u8; 600];
    let mut border = 0x4000u32;
    while border <= 0x80_0000 && border - 256 + 300 <= all.len() {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = pattern(i as u16, border as u8 ^ (border >> 16) as u8);
        }
        let at = border - 256 - 300;
        all.write(at, &buf);
        all.read(at, &mut back);
        check(back == buf);
        // Through the C64's memory under the chips too.
        all.fetch(at, 0xD000, 600);
        check(all.verify(at, 0xD000, 600));
        border *= 2;
    }
    log!("borders up to ");
    Log::number((border / 2 / 1024).min(65535) as u16);
    log!(" KB ");
}

pub fn parts_and_window(kind: Kind) {
    let mut e = expansion::find().expect("an expansion");
    e.release("all");
    e.release("w");
    let mut w = e.claim("w", 4096).ok().expect("w");
    let p = w.part(300, 300);
    check(p.start() == w.start() + 256 && p.len() == 512 && !p.is_empty());
    p.write(0, b"part");
    let mut b = [0u8; 4];
    w.read(256, &mut b);
    check(&b == b"part");
    match kind {
        Kind::Reu => check(w.window(0).is_none()),
        Kind::GeoRam => {
            let page = w.window(1).expect("a window");
            check(&page[..4] == b"part");
            page[4] = b'!';
            let mut five = [0u8; 5];
            w.read(256, &mut five);
            check(&five == b"part!");
        }
    }
    e.release("w");
}

/// A value of 5 bytes, as a program's records are: plain data.
#[derive(Clone, Copy, PartialEq)]
struct Pair {
    small: u8,
    big: u32,
}

/// `Records`: filled to the last place, read, changed, emptied.
pub fn records() {
    let mut e = expansion::find().expect("an expansion");
    e.release("all");
    e.release("records");
    let region = e.claim("records", 1024).ok().expect("records");
    let mut r: Records<Pair> = Records::new(region);
    // 1024 / 5.
    check(r.is_empty() && r.len() == 0 && r.room() == 204);
    for n in 0..204u32 {
        check(r.push(&Pair { small: n as u8, big: n * 100_000 }) == Some(n));
    }
    check(r.push(&Pair { small: 0, big: 0 }).is_none() && r.len() == 204);
    check(r.get(0) == Some(Pair { small: 0, big: 0 }) && r.get(203) == Some(Pair { small: 203, big: 20_300_000 }));
    check(r.get(204).is_none());
    check(r.set(7, &Pair { small: 64, big: 1541 }) && r.get(7) == Some(Pair { small: 64, big: 1541 }));
    // Its neighbours stay.
    check(r.get(6) == Some(Pair { small: 6, big: 600_000 }) && r.get(8) == Some(Pair { small: 8, big: 800_000 }));
    check(!r.set(204, &Pair { small: 0, big: 0 }));
    r.clear();
    check(r.is_empty() && r.get(0).is_none());
    e.release("records");
}

pub fn banks() {
    let mut e = expansion::find().expect("an expansion");
    e.release("all");
    e.release("banks");
    let region = e.claim("banks", 4 * 1024).ok().expect("banks");
    let mut banks = Banks::new(region, 0xE000, 1024);
    check(banks.count() == 4 && banks.shown().is_none());
    for n in 0..4u16 {
        banks.switch(n);
        for i in [0u16, 1023] {
            mem::ram_write(0xE000 + i, n as u8 * 10 + (i > 0) as u8);
        }
        banks.changed();
    }
    banks.switch(1);
    check(banks.shown() == Some(1) && mem::ram_read(0xE000) == 10 && mem::ram_read(0xE3FF) == 11);
    // Not marked: not kept.
    mem::ram_write(0xE000, 99);
    banks.switch(2);
    banks.switch(1);
    check(mem::ram_read(0xE000) == 10);
    mem::ram_write(0xE000, 77);
    banks.changed();
    banks.keep();
    let mut b = [0u8; 1];
    region.read(1024, &mut b);
    check(b[0] == 77);
    e.release("banks");
}

/// Cycles of `f`: CIA 2's timer B counts timer A's underflows. The picture is off, so the VIC takes no cycles.
fn cycles(f: impl FnOnce()) -> u32 {
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    let mut n = 0;
    mem::without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.set_timer_b(0xFFFF);
        CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
        CIA2.control_a().write(ControlA::LOAD | ControlA::START);
        f();
        CIA2.control_a().write(ControlA::empty());
        CIA2.control_b().write(ControlB::empty());
        n = (0xFFFF - CIA2.timer_b() as u32) << 16 | (0xFFFF - CIA2.timer_a() as u32);
    });
    vic::CONTROL1.write(picture);
    n
}

/// What moving costs, logged: one byte (the setup), and per byte for 1,000 and 4,096 bytes, in tenths of a cycle.
/// `setup`: cycles for one byte at most; `plain`, `under`: tenths of a cycle per byte at most, for ordinary RAM and for
/// RAM under the chips.
pub fn speed(setup: u32, plain: u32, under: u32) {
    let all = everything();
    let one = cycles(|| all.stash(0, 0x0400, 1));
    log!("one byte: ");
    Log::number(one as u16);
    log!(" cycles; tenths of a cycle per byte: ");
    // Promises of speed only for normal builds (`c64_test::SMALL`, ADR 0057): with `--small` only logged.
    check(one <= setup || c64_test::SMALL);
    for (len, place, most, name) in [(1000u16, 0x0400u16, plain, "screen"), (4096, 0xE000, plain, "4 KB"), (4096, 0xD000, under, "4 KB under the chips")] {
        let s = cycles(|| all.stash(0, place, len)) * 10 / len as u32;
        let f = cycles(|| all.fetch(0, place, len)) * 10 / len as u32;
        name.bytes().for_each(Log::byte);
        log!(" stash ");
        Log::number(s as u16);
        log!(", fetch ");
        Log::number(f as u16);
        log!("; ");
        check((s <= most && f <= most) || c64_test::SMALL);
    }
    // The others, logged only.
    let swap = cycles(|| all.swap(0, 0xE000, 4096)) * 10 / 4096;
    all.stash(0, 0xE000, 4096);
    let verify = cycles(|| {
        check(core::hint::black_box(all.verify(0, 0xE000, 4096)));
    }) * 10 / 4096;
    let fill = cycles(|| all.fill(0, 4096, 0)) * 10 / 4096;
    log!("4 KB swap ");
    Log::number(swap as u16);
    log!(", verify ");
    Log::number(verify as u16);
    log!(", fill ");
    Log::number(fill as u16);
    log!(" ");
}

/// The REU's registers by hand: 40 bytes from the screen into the REU and back, and a VERIFY that finds a difference.
pub fn reu_registers() {
    use c64::expansion::reu;
    let go = |c64: u16, at: u16, len: u8, command: u8| {
        reu::C64_LOW.write(c64 as u8);
        reu::C64_HIGH.write((c64 >> 8) as u8);
        reu::REU_LOW.write(at as u8);
        reu::REU_HIGH.write((at >> 8) as u8);
        reu::BANK.write(1);
        reu::LENGTH_LOW.write(len);
        reu::LENGTH_HIGH.write(0);
        reu::INTERRUPTS.write(0);
        reu::ADDRESS_CONTROL.write(0);
        let _ = reu::STATUS.read();
        reu::COMMAND.write(reu::EXECUTE | reu::NOW | command);
        reu::STATUS.read()
    };
    for i in 0..40u16 {
        unsafe { core::ptr::write_volatile((0x0400 + i) as *mut u8, i as u8 + 1) };
    }
    check(go(0x0400, 0x1000, 40, reu::TO_REU) & reu::DONE != 0);
    for i in 0..40u16 {
        unsafe { core::ptr::write_volatile((0x0428 + i) as *mut u8, 0) };
    }
    go(0x0428, 0x1000, 40, reu::FROM_REU);
    check(mem::ram_read(0x0428) == 1 && mem::ram_read(0x044F) == 40);
    check(go(0x0400, 0x1000, 40, reu::VERIFY) & reu::FAULT == 0);
    mem::ram_write(0x0410, 0);
    check(go(0x0400, 0x1000, 40, reu::VERIFY) & reu::FAULT != 0);
    go(0x0400, 0x1000, 40, reu::SWAP);
    check(mem::ram_read(0x0410) == 17);
}

/// The GeoRAM's registers by hand: a byte in two pages, through the window.
pub fn georam_registers() {
    use c64::expansion::georam;
    let window = georam::WINDOW as *mut u8;
    georam::BLOCK.write(3);
    georam::PAGE.write(7);
    unsafe { core::ptr::write_volatile(window, 0x37) };
    georam::PAGE.write(8);
    unsafe { core::ptr::write_volatile(window, 0x38) };
    georam::PAGE.write(7);
    check(unsafe { core::ptr::read_volatile(window) } == 0x37);
    // The same byte through a region: block 3 page 7 is the expansion's byte 3 * 16384 + 7 * 256.
    let mut e = expansion::find().expect("a GeoRAM");
    e.release("all");
    let all = e.claim("all", e.free()).ok().expect("all");
    let mut b = [0u8; 1];
    all.read(3 * 16384 + 8 * 256 - all.start(), &mut b);
    check(b[0] == 0x38);
}
