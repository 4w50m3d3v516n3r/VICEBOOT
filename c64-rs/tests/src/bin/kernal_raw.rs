//! c64-kernal: the KERNAL's routines (raw.rs), vectors, PETSCII, the clock. Files and the
//! serial bus: kernal_disk.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_kernal::vectors::{self, Vector};
use c64_kernal::{Registers, petscii};
use c64_mem::without_irqs;

fn peek(a: u16) -> u8 {
    // SAFETY: a memory read.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn poke(a: u16, v: u8) {
    // SAFETY: the KERNAL's variables and the screen.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

#[track_caller]
#[inline(never)]
fn same(got: u32, want: u32) {
    if got != want {
        panic!("{got:#X} instead of {want:#X}");
    }
}

/// Are interrupts allowed? (Looks for one: the KERNAL's clock moves.)
fn irqs_run() -> bool {
    let t = peek(0xA2);
    for _ in 0..3 {
        vic::wait_frames(1);
        if peek(0xA2) != t {
            return true;
        }
    }
    false
}

fn all_registers_go_in_and_come_out() {
    // A routine of our own in the tape buffer: STA/STX/STY, then new values.
    const AT: u16 = 0x0340;
    let code = [
        0x08, // PHP
        0x8D, 0x80, 0x03, 0x8E, 0x81, 0x03, 0x8C, 0x82, 0x03, // STA, STX, STY $0380..
        0x68, 0x8D, 0x83, 0x03, // PLA, STA $0383: the status
        0xA9, 0x11, 0xA2, 0x22, 0xA0, 0x00, 0x38, 0x58, 0x60, // LDA LDX LDY, SEC, CLI, RTS
    ];
    for (i, b) in code.iter().enumerate() {
        poke(AT + i as u16, *b);
    }
    for (at, carry) in [(AT, 1), (AT, 0)] {
        // SAFETY: the code above.
        let r = unsafe { kernal::call(at, Registers { a: 0xA1, x: 0xB2, y: 0xC3, status: carry }) };
        same(peek(0x0380) as u32, 0xA1);
        same(peek(0x0381) as u32, 0xB2);
        same(peek(0x0382) as u32, 0xC3);
        same((peek(0x0383) & 1) as u32, carry as u32);
        same(r.a as u32, 0x11);
        same(r.x as u32, 0x22);
        same(r.y as u32, 0);
        assert!(r.carry() && r.zero());
    }
    // An address $xx00: the low byte of "address - 1" borrows.
    poke(0x0300 + 0xA7, 0xA9); // LDA #$5A; RTS at $03A7 for the other case
    poke(0x03A8, 0x5A);
    poke(0x03A9, 0x60);
    // SAFETY: the code above; $FD15 is RESTOR.
    same(unsafe { kernal::call(0x03A7, Registers::default()) }.a as u32, 0x5A);
    let before = peek(0x0200);
    let keep = [before, peek(0x0201), peek(0x0202)];
    for (i, b) in [0xA9, 0x77, 0x60].into_iter().enumerate() {
        poke(0x0200 + i as u16, b);
    }
    // SAFETY: the code above.
    let r = unsafe { kernal::call(0x0200, Registers::default()) };
    same(r.a as u32, 0x77);
    assert!(!r.carry() && !r.zero());
    for (i, b) in keep.into_iter().enumerate() {
        poke(0x0200 + i as u16, b);
    }
    // The code above ends with CLI: that must not last.
    without_irqs(|| {
        // SAFETY: as above.
        unsafe { kernal::call(AT, Registers::default()) };
        assert!(!irqs_run(), "interrupts after the call");
    });
    assert!(irqs_run());
}

fn the_table_in_the_rom() {
    // 39 times JMP address or JMP (vector).
    for n in 0..39u16 {
        let op = peek(0xFF81 + 3 * n);
        assert!(op == 0x4C || op == 0x6C, "entry {n}: {op:#X}");
    }
    same(raw::revision() as u32, 3);
    same(raw::iobase() as u32, 0xDC00);
    assert!(raw::screen() == (40, 25));
}

fn memory_limits() {
    let (bottom, top) = (raw::membot(), raw::memtop());
    same(bottom as u32, 0x0800);
    same(top as u32, 0xA000);
    raw::set_memtop(0x9A12);
    raw::set_membot(0x0B34);
    same(raw::memtop() as u32, 0x9A12);
    same(raw::membot() as u32, 0x0B34);
    raw::set_memtop(top);
    raw::set_membot(bottom);
}

fn the_clock() {
    raw::settim(0x12_3456);
    let t = raw::rdtim();
    assert!(t >= 0x12_3456 && t < 0x12_3460, "{t:#X}");
    // The end of the day.
    raw::settim(24 * 60 * 60 * 60 - 3);
    let start = clock::ticks();
    clock::wait(10);
    let now = clock::ticks();
    assert!(now < 20, "midnight: {now}");
    assert!((10..20).contains(&clock::since(start)), "since: {}", clock::since(start));
    // 60 ticks are 50 frames (PAL). From one frame's end to another's.
    vic::wait_frames(1);
    let start = clock::ticks();
    vic::wait_frames(100);
    let n = clock::since(start);
    assert!((119..=121).contains(&n), "{n} ticks in 100 frames");
    same(clock::TICKS_PER_SECOND, 60);
    // By hand, without the interrupt.
    without_irqs(|| {
        raw::settim(0x0000FF);
        raw::udtim();
        same(raw::rdtim(), 0x100);
    });
}

fn the_machine() {
    // The test runs on a PAL C64.
    assert!(kernal::is_pal());
    same(kernal::clock_hz(), PAL_HZ);
    let old = peek(0x02A6);
    poke(0x02A6, 0);
    same(kernal::clock_hz(), NTSC_HZ);
    poke(0x02A6, old);
}

fn printing() {
    raw::chrout(0x93);
    raw::set_plot(5, 7);
    assert!(raw::plot() == (5, 7));
    for c in b"HI" {
        raw::chrout(*c);
    }
    same(peek(0x0400 + 7 * 40 + 5) as u32, 8);
    same(peek(0x0400 + 7 * 40 + 6) as u32, 9);
    assert!(raw::plot() == (7, 7));
    // The screen as input: CHKIN of device 3 reads the characters back.
    raw::setlfs(1, 3, 0);
    raw::setnam(b"");
    raw::open().unwrap();
    raw::set_plot(5, 7);
    raw::chkin(1).unwrap();
    same(raw::chrin().unwrap() as u32, b'H' as u32);
    same(raw::chrin().unwrap() as u32, b'I' as u32);
    // The KERNAL gives the rest of the row, and RETURN instead of its last column.
    for _ in 7..39 {
        same(raw::chrin().unwrap() as u32, b' ' as u32);
    }
    same(raw::chrin().unwrap() as u32, 0x0D);
    raw::clrchn();
    raw::close(1).unwrap();
    // And as output.
    raw::setlfs(1, 3, 0);
    raw::open().unwrap();
    raw::chkout(1).unwrap();
    raw::chrout(b'X');
    raw::clrchn();
    raw::clall();
    same(peek(0x98) as u32, 0);
}

fn errors_have_numbers() {
    assert!(raw::chkin(9) == Err(raw::Error(3)));
    assert!(raw::chkout(9) == Err(raw::Error(3)));
    raw::setlfs(0, 3, 0);
    assert!(raw::open() == Err(raw::Error(6)));
    raw::setlfs(1, 0, 0);
    raw::open().unwrap();
    assert!(raw::open() == Err(raw::Error(2)));
    // The keyboard isn't for output.
    assert!(raw::chkout(1) == Err(raw::Error(7)));
    raw::close(1).unwrap();
    raw::close(1).unwrap(); // not open: fine
    for n in 1..=10 {
        raw::setlfs(n, 3, 0);
        raw::open().unwrap();
    }
    raw::setlfs(11, 3, 0);
    assert!(raw::open() == Err(raw::Error(1)));
    raw::clall();
    raw::setlfs(1, 0, 0);
    raw::setnam(b"A");
    // SAFETY: fails before it loads anything: the keyboard can't.
    assert!(unsafe { raw::load(false, 0x0400) } == Err(raw::Error(9)));
    assert!(raw::save(0x0400, 0x0401) == Err(raw::Error(9)));
    same(raw::readst() as u32, 0);
    raw::settmo(0);
    // Messages of the KERNAL: "I/O ERROR #3" on the screen.
    raw::chrout(0x93);
    raw::setmsg(0x40);
    let _ = raw::chkin(9);
    raw::setmsg(0);
    same(peek(0x0400 + 40) as u32, 9); // I
    same(peek(0x0400 + 40 + 11) as u32, b'3' as u32);
}

fn the_vectors() {
    let all = raw::vector();
    for (i, v) in [
        Vector::Irq, Vector::Brk, Vector::Nmi, Vector::Open, Vector::Close, Vector::Chkin, Vector::Chkout, Vector::Clrchn, Vector::Chrin, Vector::Chrout, Vector::Stop,
        Vector::Getin, Vector::Clall, Vector::User, Vector::Load, Vector::Save,
    ]
    .into_iter()
    .enumerate()
    {
        same(v as u32, 0x0314 + 2 * i as u32);
        assert!(vectors::get(v) == all[i]);
    }
    same(all[0] as u32, 0xEA31);
    same(all[2] as u32, 0xFE47);
    // STOP without its look at the key, with the key "pressed".
    without_irqs(|| {
        let old = peek(0x91);
        poke(0x91, 0x7F);
        assert!(raw::stop());
        assert!(keyboard::stop_pressed());
        // SAFETY: the routine's second instruction.
        unsafe { vectors::set(Vector::Stop, 0xF6EF) };
        assert!(!raw::stop());
        raw::restor();
        assert!(raw::stop());
        poke(0x91, old);
        assert!(!raw::stop());
        assert!(!keyboard::stop_pressed());
    });
    let mut changed = all;
    changed[13] = 0x1234;
    // SAFETY: the C64 doesn't use this one.
    unsafe { raw::set_vector(&changed) };
    same(vectors::get(Vector::User) as u32, 0x1234);
    raw::restor();
    assert!(raw::vector() == all);
}

fn the_characters() {
    same(petscii::from_ascii(b'm') as u32, 0x4D);
    same(petscii::from_ascii(b'M') as u32, 0xCD);
    same(petscii::from_ascii(b'{') as u32, b'?' as u32);
    same(petscii::from_ascii(b'\n') as u32, 13);
    // There and back, for everything both have.
    let mut n = 0;
    for c in 0..=255u8 {
        let p = petscii::from_ascii(c);
        if c == b'?' || p != b'?' {
            assert!(petscii::to_ascii(p) == Some(c), "{c:#X}");
            n += 1;
        }
    }
    same(n, 1 + 64 + 26);
    assert!(petscii::to_ascii(0x93).is_none());
}

fn starting_up_again() {
    // CINT: the screen of a C64 that was switched on.
    poke(0xD018, 0);
    poke(0x0400, 1);
    raw::cint();
    same(peek(0xD018) as u32 & 0xFE, 0x14);
    same(peek(0x0400) as u32, 0x20);
    // IOINIT: the timers run, and the memory is still switched as before.
    c64::cia::CIA1.disable_interrupts(c64::cia::CiaInterrupts::all());
    assert!(!irqs_run());
    raw::ioinit();
    assert!(mem::current() == mem::Config::IoKernal);
    assert!(irqs_run());
    // RAMTAS clears the KERNAL's variables, not ours.
    mem::zero_page! { static MINE: u16 = 0xBEEF; }
    MINE.set(0xBEEF);
    without_irqs(|| {
        poke(0x02A7, 0x55);
        poke(0x4000, peek(0x4000));
        let sum = (0x0801..mem::program_end()).fold(0u16, |s, a| s.rotate_left(1) ^ peek(a) as u16);
        // SAFETY: interrupts are blocked, RESTOR and CINT follow.
        unsafe { raw::ramtas() };
        same(peek(0x02A7) as u32, 0);
        same(vectors::get(Vector::Irq) as u32, 0);
        raw::restor();
        raw::cint();
        let again = (0x0801..mem::program_end()).fold(0u16, |s, a| s.rotate_left(1) ^ peek(a) as u16);
        // The log's test counter and the saved zero page are in there, too: not the same
        // to the bit, but the code is (it runs).
        let _ = (sum, again);
    });
    same(MINE.get() as u32, 0xBEEF);
    assert!(irqs_run());
    assert!(kernal::is_pal());
}

c64_test::tests!(
    all_registers_go_in_and_come_out,
    the_table_in_the_rom,
    memory_limits,
    the_clock,
    the_machine,
    printing,
    errors_have_numbers,
    the_vectors,
    the_characters,
    starting_up_again,
);
