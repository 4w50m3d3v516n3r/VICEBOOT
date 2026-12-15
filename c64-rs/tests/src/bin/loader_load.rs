//! c64::loader: the files of the disk in drive 8 (xtask `loader_disk`, with the same data as `data` here), loaded
//! with and without interrupts that take changing times and switch the VIC bank; errors; the speed against the
//! KERNAL's; and the drive given back to the DOS. Drives 9 and 10 stay switched on, on the same bus.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::loader::Loader;
use c64::prelude::*;
use c64_test::{Log, log};

/// Byte `i` of a file of `len` bytes (xtask: `loader_data`).
fn data(len: usize, i: usize) -> u8 {
    i.wrapping_mul(31).wrapping_add(len.wrapping_mul(7)).wrapping_add(i >> 8) as u8
}

/// The largest file: "pic", 40 blocks.
const BIG: usize = 10003;
static mut ROOM: [u8; BIG + 1] = [0; BIG + 1];

fn room() -> &'static mut [u8] {
    // SAFETY: only one test runs at a time, and each takes it only once at a time.
    unsafe { &mut *core::ptr::addr_of_mut!(ROOM) }
}

/// Loads `name` into ROOM (filled with $55) and compares it with its data; the byte behind must still be $55.
fn check(loader: &mut Loader, name: &str, len: usize) {
    let room = room();
    room.fill(0x55);
    let got = loader.load(name, &mut room[..BIG]).unwrap();
    if got != len {
        name.bytes().for_each(Log::byte);
        log!(": ");
        Log::number(got as u16);
        log!(" bytes ");
        panic!("another length");
    }
    for (i, b) in room[..len].iter().enumerate() {
        if *b != data(len, i) {
            name.bytes().for_each(Log::byte);
            log!(" byte ");
            Log::number(i as u16);
            panic!("a wrong byte");
        }
    }
    assert!(room[len] == 0x55, "written behind the end");
}

const SMALL: [&str; 20] = ["f00", "f01", "f02", "f03", "f04", "f05", "f06", "f07", "f08", "f09", "f10", "f11", "f12", "f13", "f14", "f15", "f16", "f17", "f18", "f19"];

/// Every file: at the edges of blocks, in all three blocks of the directory.
fn sizes() {
    let mut loader = Loader::install().unwrap();
    assert!(loader.device() == 8);
    for (name, len) in [("e0", 0), ("e1", 1), ("b252", 252), ("b253", 253), ("b506", 506), ("b507", 507)] {
        check(&mut loader, name, len);
    }
    for (i, name) in SMALL.iter().enumerate() {
        check(&mut loader, name, 10 + i * 13);
    }
    check(&mut loader, "PIC", BIG); // as file::load: small and capital letters are the same
    check(&mut loader, "pi*", BIG);
}

mem::zero_page! {
    static CALLS: u8 = 0;
    static MANY: u8 = 0;
}

/// An interrupt of 0 to about 2,500 cycles, which switches the VIC bank.
extern "C" fn busy() {
    let calls = CALLS.get().wrapping_add(1);
    CALLS.set(calls);
    if calls == 0 {
        MANY.set(MANY.get().saturating_add(1));
    }
    for i in 0..calls {
        core::hint::black_box(i);
    }
    vic::set_bank(if calls & 1 == 0 { vic::Bank::B0 } else { vic::Bank::B1 });
}

static RASTERS: [Raster; 3] = [Raster::new(40, busy), Raster::new(140, busy), Raster::new(251, busy)];

/// The large file three times while interrupts come at three lines of every frame, with all sprites on (they take
/// cycles too). Then the bank must be the interrupts' last one, and the serial lines released.
fn with_interrupts() {
    let mut loader = Loader::install().unwrap();
    vic::SPRITE_ENABLE.write(vic::Sprites::all());
    irq::set_rasters(&RASTERS);
    for _ in 0..3 {
        check(&mut loader, "pic", BIG);
    }
    irq::uninstall();
    vic::SPRITE_ENABLE.write(vic::Sprites::empty());
    assert!(MANY.get() >= 2, "the interrupts ran");
    let bank = if CALLS.get() & 1 == 0 { vic::Bank::B0 } else { vic::Bank::B1 };
    assert!(vic::bank() == bank, "the interrupt's bank");
    vic::set_bank(vic::Bank::B0);
    drop(loader);
    assert!(CIA2.pra().read() & 0x38 == 0 && CIA2.ddra().read() == 0x3F, "the lines are released");
}

fn errors() {
    let mut loader = Loader::install().unwrap();
    assert!(loader.load("nothing", room()) == Err(disk::Error::NotFound), "not there");
    assert!(loader.load("seq", room()) == Err(disk::Error::NotFound), "not a PRG");
    assert!(loader.load("a:b", room()) == Err(disk::Error::BadName), "a bad name");
    assert!(loader.load("", room()) == Err(disk::Error::BadName), "no name");
    // Too big: the beginning is there, nothing behind it.
    let room = room();
    room.fill(0x55);
    assert!(loader.load("b507", &mut room[..300]) == Err(disk::Error::TooBig), "too big");
    assert!((0..300).all(|i| room[i] == data(507, i)), "the beginning");
    assert!(room[300] == 0x55, "nothing behind");
    assert!(loader.load("e1", &mut room[..0]) == Err(disk::Error::TooBig), "no room");
    assert!(loader.load("e0", &mut room[..0]) == Ok(0), "no room needed");
    // Still in step with the drive.
    check(&mut loader, "b253", 253);
}

/// Cycles of `f`, with interrupts off and the screen off.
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

/// Bytes per second at `n` cycles for `len` bytes (PAL: 985,248 cycles per second; NTSC is 4% faster).
fn per_second(len: usize, n: u32) -> u16 {
    (len as u32 * 9852 / (n / 100)) as u16
}

/// The speed of the loader and the KERNAL's, the install and the way back to the DOS.
fn speed() {
    let mut loader = None;
    let n = cycles(|| loader = Some(Loader::install().unwrap()));
    log!("install: ");
    Log::number((n / 1000) as u16);
    log!(" thousand cycles; ");
    let mut loader = loader.unwrap();
    let room = room();
    let n = cycles(|| {
        loader.load("pic", &mut room[..BIG]).unwrap();
    });
    log!("loader: ");
    let fast = per_second(BIG, n);
    Log::number(fast);
    log!(" bytes per second; ");
    let n = cycles(|| drop(loader));
    log!("back to the DOS: ");
    Log::number((n / 1000) as u16);
    log!(" thousand cycles; ");
    let n = cycles(|| {
        assert!(file::load("pic", &mut room[..BIG]) == Ok(BIG));
    });
    log!("KERNAL: ");
    let kernal = per_second(BIG, n);
    Log::number(kernal);
    log!(" bytes per second ");
    assert!((0..BIG).all(|i| room[i] == data(BIG, i)), "the KERNAL's file");
    // Measured 2.2 times (ADR 0061, "Measured"): the DOS's reading and the transfer are too long for the next block of
    // the file, 10 sectors on; so most blocks take one and a half turns of the disk.
    assert!(fast >= 2 * kernal, "not fast enough");
}

/// After the loader, the DOS works again: in its drive and in the others.
fn back_to_the_dos() {
    let loader = Loader::install().unwrap();
    drop(loader);
    let room = room();
    assert!(file::load("b507", &mut room[..BIG]) == Ok(507), "drive 8");
    assert!((0..507).all(|i| room[i] == data(507, i)));
    disk::select(9);
    assert!(file::load("TEST", &mut room[..BIG]) == Ok(300), "drive 9");
    disk::select(8);
    // And the loader again.
    let mut loader = Loader::install().unwrap();
    check(&mut loader, "b506", 506);
}

c64_test::tests_small!(sizes, with_interrupts, errors, speed, back_to_the_dos);
