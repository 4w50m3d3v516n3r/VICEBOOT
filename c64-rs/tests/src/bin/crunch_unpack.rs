//! c64::crunch: unpacking data packed by `cargo c64 pack` (ZX0). The data is made in the same way as in cargo-c64's test
//! `test_files_for_the_c64`, which packs it and checks the files in tests/packed/.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::crunch::Packed;
use c64::prelude::*;
use c64_test::{Log, log};

const NOISE_FILE: &[u8] = include_bytes!("../../packed/noise.packed");
const RUNS_FILE: &[u8] = include_bytes!("../../packed/runs.packed");
const FAR_FILE: &[u8] = include_bytes!("../../packed/far.packed");
const TEXT_PACKED: &[u8] = include_bytes!("../../packed/text.packed");
static NOISE: Packed = Packed::new(NOISE_FILE);
static RUNS: Packed = Packed::new(RUNS_FILE);
static FAR: Packed = Packed::new(FAR_FILE);
static TEXT: Packed = Packed::new(TEXT_PACKED);
static TEXT_FILE: &[u8] = include_bytes!("../../packed/text.txt");

/// The random numbers of the test on the PC (xorshift).
struct Random(u32);

impl Random {
    fn next(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as u8
    }
}

fn noise() -> impl Iterator<Item = u8> {
    let mut r = Random(1);
    (0..1000).map(move |_| r.next())
}

fn runs() -> impl Iterator<Item = u8> {
    (0..3000).map(|_| 0).chain((0..700u16).map(|n| b'A' + (n % 26) as u8))
}

fn far() -> impl Iterator<Item = u8> {
    let mut first = Random(7);
    let mut again = Random(7);
    (0..600).map(move |_| first.next()).chain((0..4000u16).map(|n| (n / 7) as u8)).chain((0..600).map(move |_| again.next()))
}

/// Room for the largest: 5,200 bytes, and one more that must stay as it is.
static mut ROOM: [u8; 5201] = [0; 5201];

fn room() -> &'static mut [u8] {
    // SAFETY: only one test runs at a time, and each takes it only once.
    unsafe { &mut *core::ptr::addr_of_mut!(ROOM) }
}

/// Unpacks into ROOM, filled with $55 before, and compares with `data`; the byte behind must still be $55.
fn check(packed: &Packed, data: impl Iterator<Item = u8>) {
    let room = room();
    room.fill(0x55);
    let len = packed.unpacked_len();
    let out = packed.unpack(room);
    assert!(out.len() == len, "unpack gives another length");
    let mut n = 0;
    for (a, b) in out.iter().zip(data) {
        assert!(*a == b, "a wrong byte");
        n += 1;
    }
    assert!(n == len, "another length than the data");
    assert!(room[len] == 0x55, "written behind the end");
}

fn kinds_of_data() {
    check(&NOISE, noise());
    check(&RUNS, runs());
    check(&FAR, far());
    check(&TEXT, TEXT_FILE.iter().copied());
}

mem::zero_page! {
    static CALLS: u8 = 0;
}

extern "C" fn count() {
    CALLS.set(CALLS.get().wrapping_add(1));
}

static RASTERS: [Raster; 2] = [Raster::new(50, count), Raster::new(200, count)];

/// Unpacked to the screen, with interrupts all the time: they use the same zero page registers. The noise has exactly
/// the screen's 1,000 bytes. (The text has 1,521: it went on over the program's own code from $0800, unseen as long
/// as only code that never ran again lay there.)
fn to_an_address() {
    assert!(NOISE.unpacked_len() == 1000, "fits the screen");
    irq::set_rasters(&RASTERS);
    for _ in 0..10 {
        unsafe { NOISE.unpack_to(0x0400 as *mut u8) };
    }
    irq::uninstall();
    let screen = unsafe { core::slice::from_raw_parts(0x0400 as *const u8, 1000) };
    assert!(screen.iter().copied().eq(noise()), "the noise on the screen");
    assert!(CALLS.get() > 2, "the interrupts ran");
}

/// The beginning of the reason, or "" if the data passed.
fn why(r: Result<Packed, &'static str>) -> &'static [u8] {
    match r {
        Ok(_) => b"",
        Err(e) => e.as_bytes(),
    }
}

/// For changed copies of packed data (on the stack it would be too large: the stack has about 1 KB).
static mut FILE: [u8; 1200] = [0; 1200];

fn damaged() {
    // SAFETY: only this test uses it.
    let file = unsafe { &mut *core::ptr::addr_of_mut!(FILE) };
    let far = FAR_FILE;
    let len = far.len();
    file[..len].copy_from_slice(far);
    assert!(why(Packed::check(&file[..len])).is_empty(), "the file is right");
    // Too short, longer, another length.
    assert!(why(Packed::check(&file[..len - 1])).starts_with(b"Packed: the data ends too early"), "shorter");
    assert!(why(Packed::check(&file[..len + 1])).starts_with(b"Packed: there is more behind the end"), "longer");
    file[0] = file[0].wrapping_add(1);
    assert!(why(Packed::check(&file[..len])).starts_with(b"Packed: the data unpacks to another length"), "1 more");
    file[0] = file[0].wrapping_sub(2);
    assert!(why(Packed::check(&file[..len])).starts_with(b"Packed: the data unpacks to more than it says"), "1 less");
    // One byte, then a copy from 2 back.
    assert!(why(Packed::check(&[3, 0, 0xE0, 0x41, 0xFC])).starts_with(b"Packed: the data is damaged"), "2 back");
    assert!(why(Packed::check(&[0, 0, 0x80])).starts_with(b"Packed: this data unpacks to nothing"), "nothing");
    assert!(why(Packed::check(&[1, 0])).starts_with(b"Packed: the data ends too early"), "2 bytes");
    // Bytes changed in turn: never a crash, and what passes the check unpacks within its length. Every 13th byte, for the
    // time; every 130th also with the check in Rust, which must give the same answer.
    let text = TEXT_PACKED;
    let room = room();
    let mut passed = 0;
    for at in (2..text.len()).step_by(13) {
        file[..text.len()].copy_from_slice(text);
        file[at] ^= 0x24;
        let answer = why(Packed::check(&file[..text.len()]));
        if at % 130 == 2 {
            assert!(answer == why(Packed::check_in_rust(&file[..text.len()])), "the two checks give other answers");
        }
        if let Ok(p) = Packed::check(&file[..text.len()]) {
            room.fill(0x55);
            p.unpack(&mut room[..p.unpacked_len()]);
            assert!(room[p.unpacked_len()] == 0x55, "a changed file wrote behind the end");
            passed += 1;
        }
    }
    Log::number(passed);
    log!(" of ");
    Log::number((text.len() as u16 - 2).div_ceil(13));
    log!(" changed files passed the check ");
}

/// Cycles of `f`: CIA 2's timer B counts timer A's underflows.
fn cycles(f: impl FnOnce()) -> u32 {
    // Without the picture, the VIC takes no cycles from the processor.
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

fn speed() {
    for (name, packed, file) in [("noise", &NOISE, NOISE_FILE), ("runs", &RUNS, RUNS_FILE), ("far", &FAR, FAR_FILE), ("text", &TEXT, TEXT_PACKED)] {
        let room = room();
        let n = cycles(|| {
            packed.unpack(room);
        });
        let len = packed.unpacked_len() as u32;
        name.bytes().for_each(Log::byte);
        log!(": ");
        Log::number(len as u16);
        log!(" bytes, ");
        Log::number((n * 10 / len) as u16);
        log!(" tenths of a cycle each ");
        assert!(n < len * 120, "too slow");
        let n = cycles(|| {
            let _ = core::hint::black_box(Packed::check(core::hint::black_box(file)));
        });
        log!(", checked in ");
        Log::number((n * 10 / len) as u16);
        log!(" ");
    }
}

c64_test::tests_small!(kinds_of_data, to_an_address, damaged, speed);
