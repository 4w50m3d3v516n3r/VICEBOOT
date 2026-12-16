//! c64-irq without the KERNAL: IRQs and NMIs at all possible moments, in a
//! main program, IRQ handler and NMI handler that call the same functions.
//! Every wrong register, stack or local variable shows up as a wrong result.
#![no_std]
#![no_main]

use c64_irq::*;
use c64_mem::{Config, prepare, zero_page};
use c64_sys::cia::{CIA2, CiaInterrupts};
use c64_sys::vic;
use c64_test::{log, wait_frames};

prepare!(Config::Io);

zero_page! {
    static IRQS: u16 = 0;
    static NMIS: u16 = 0;
    static BAD: u8 = 0;
    static RASTERS: u16 = 0;
    static SLOW: u8 = 0;
    static FLAGS: u8 = 0;
}

fn word(a: u16) -> u16 {
    let p = a as *const u8;
    // SAFETY: plain reads.
    unsafe { p.read_volatile() as u16 | (p.add(1).read_volatile() as u16) << 8 }
}

/// The frame counter, read in one piece: it has two bytes, and the raster
/// interrupt can come between them.
fn rasters() -> u16 {
    critical(|| RASTERS.get())
}

/// Uses a local array (soft stack), many registers and recursion: the result
/// depends on all of them.
#[inline(never)]
fn mix(seed: u8, n: u8) -> u16 {
    let mut a = [0u8; 6];
    for (i, x) in a.iter_mut().enumerate() {
        *x = seed.wrapping_add(i as u8 * 7);
    }
    core::hint::black_box(&mut a);
    let mut s = 0u16;
    for x in a {
        s = (s << 5).wrapping_sub(s).wrapping_add(x as u16);
    }
    if n > 0 { s ^ mix(seed.wrapping_add(s as u8), n - 1) } else { s }
}

/// Like `mix`, but not recursive: the compiler never gives recursive
/// functions static frames.
#[inline(never)]
fn flat(seed: u8) -> u8 {
    let mut a = [0u8; 10];
    for (i, x) in a.iter_mut().enumerate() {
        *x = seed ^ i as u8;
    }
    core::hint::black_box(&mut a);
    a.iter().fold(0u8, |s, x| s.rotate_left(1) ^ x)
}

unsafe extern "C" {
    fn memcpy(dst: *mut core::ffi::c_void, src: *const core::ffi::c_void, n: usize) -> *mut core::ffi::c_void;
}

/// A copy with `memcpy`, which the compiler also calls on its own. It is one
/// of the functions that get a static stack frame if those are allowed: for
/// the pointer it returns. Returns the number of wrong bytes, 100 for a
/// wrong pointer.
#[inline(never)]
fn copies(fill: u8, n: usize) -> u8 {
    let (a, mut b) = ([fill; 14], [0u8; 14]);
    // Through a pointer the compiler can't see through: it knows what memcpy
    // returns and would drop the comparison.
    let f: unsafe extern "C" fn(*mut core::ffi::c_void, *const core::ffi::c_void, usize) -> *mut core::ffi::c_void = core::hint::black_box(memcpy);
    // SAFETY: n is at most 14, both arrays are that long.
    let p = unsafe { f(b.as_mut_ptr().cast(), a.as_ptr().cast(), core::hint::black_box(n)) };
    if p.cast() != b.as_mut_ptr() {
        return 100;
    }
    b.iter().enumerate().filter(|&(i, &x)| x != if i < n { fill } else { 0 }).count() as u8
}

/// Moves the soft stack pointer down by more than 20 bytes and up again.
#[inline(never)]
fn cross() {
    let mut a = [const { core::mem::MaybeUninit::<u8>::uninit() }; 24];
    core::hint::black_box(&mut a);
}

/// Goes down the soft stack until the pointer is just above the start of a
/// page, calls `cross` there for 150 frames, and returns how many bytes of
/// the frames on the way have changed.
#[inline(never)]
fn at_page_edge(until: u16) -> u16 {
    let mut a = [0xC6u8; 9];
    core::hint::black_box(&mut a);
    // The stack pointer's low byte, $02.
    let deeper = if word(2) as u8 >= 20 {
        at_page_edge(until)
    } else {
        while rasters() < until {
            for _ in 0..20 {
                cross();
            }
        }
        0
    };
    core::hint::black_box(&mut a);
    deeper + a.iter().filter(|&&b| b != 0xC6).count() as u16
}

/// The same, computed with interrupts off before the test.
static WANT: c64_mem::ZeroPage<[u16; 3]> = c64_mem::ZeroPage::new([0; 3]);

/// flat(0x33), what the IRQ handler computes.
static FLAT: c64_mem::ZeroPage<u8> = c64_mem::ZeroPage::new(0);

fn check(i: usize, seed: u8, n: u8) {
    if mix(seed, n) != WANT.get()[i] {
        BAD.set(BAD.get() | 1 << i);
    }
}

/// What the timer's handler does: the special tests need a short one.
#[derive(Clone, Copy)]
enum Work {
    All,
    Stack,
    Copy,
}
static WORK: c64_mem::ZeroPage<Work> = c64_mem::ZeroPage::new(Work::All);

extern "C" fn on_irq(which: CiaInterrupts) {
    if which.contains(CiaInterrupts::TIMER_A) {
        IRQS.set(IRQS.get() + 1);
        let ok = match WORK.get() {
            Work::All => {
                check(1, 99, 1);
                flat(0x33) == FLAT.get()
            }
            Work::Stack => flat(0x33) == FLAT.get(),
            Work::Copy => copies(0x99, 13) == 0,
        };
        if !ok {
            BAD.set(BAD.get() | 8);
        }
    }
}

extern "C" fn on_nmi(which: CiaInterrupts) {
    FLAGS.set(which.bits());
    NMIS.set(NMIS.get() + 1);
    check(2, 200, 0);
    // For missed_nmis: longer than the timer's period.
    for i in 0..SLOW.get() {
        core::hint::black_box(i);
    }
}

extern "C" fn on_line() {
    RASTERS.set(RASTERS.get() + 1);
}

static TABLE: [Raster; 1] = [Raster::new(100, on_line)];

fn vectors() {
    let (irq, nmi) = (word(0xFFFE), word(0xFFFA));
    install();
    set_nmi_handler(Some(on_nmi));
    assert!(word(0xFFFE) != irq && word(0xFFFA) != nmi);
    uninstall();
    assert_eq!((word(0xFFFE), word(0xFFFA)), (irq, nmi));
}

fn nothing_is_corrupted() {
    let want = [mix(5, 3), mix(99, 1), mix(200, 0)];
    WANT.set(want);
    let want_flat = flat(0xC5);
    FLAT.set(flat(0x33));
    install();
    set_rasters(&TABLE);
    set_cia1_handler(Some(on_irq));
    set_nmi_handler(Some(on_nmi));
    // Periods without a common factor, so the interrupts hit every point of
    // the code (and each other) sooner or later.
    Timer::A1.start(19949, true);
    Timer::A2.start(15013, true);
    wait_frames(1);
    RASTERS.set(0);
    let mut wrong = 0;
    let mut rounds = 0u16;
    while rasters() < 250 {
        if mix(5, 3) != want[0] || flat(0xC5) != want_flat {
            wrong += 1;
        }
        rounds += 1;
    }
    Timer::A1.stop();
    Timer::A2.stop();
    let (i, n) = (IRQS.get(), NMIS.get());
    log!("{} rounds, {} IRQs, {} NMIs ({} missed), irq stack {} bytes\n", rounds, i, n, nmi_missed(), irq_stack_used());
    assert_eq!(wrong, 0, "the main program's values were changed");
    assert_eq!(BAD.get(), 0, "a handler's values were changed");
    // 250 frames of 19656 cycles.
    assert!((240..252).contains(&i), "IRQs lost");
    assert!((320..334).contains(&n), "NMIs lost");
    assert_eq!(nmi_missed(), 0);
    assert!(irq_stack_used() > 0 && irq_stack_used() < 200);
    assert_eq!(FLAGS.get() & 0x81, 0x81);
}

fn stack_pointer_between_its_two_bytes() {
    // The compiler moves the soft stack pointer one byte at a time. Crossing
    // a page, it is 256 too high in between: a handler working there would
    // write into the frames of the callers, here into `guard`.
    let mut guard = [0xC6u8; 300];
    core::hint::black_box(&mut guard);
    let n = IRQS.get();
    WORK.set(Work::Stack);
    Timer::A1.start(6007, true);
    let frames = at_page_edge(rasters() + 150);
    Timer::A1.stop();
    core::hint::black_box(&mut guard);
    let hit = guard.iter().filter(|&&b| b != 0xC6).count();
    log!("{} IRQs, {} bytes overwritten\n", IRQS.get() - n, hit + frames as usize);
    assert!(IRQS.get() - n > 400);
    assert_eq!((hit, frames, BAD.get()), (0, 0, 0));
}

fn copies_in_both() {
    let n = IRQS.get();
    WORK.set(Work::Copy);
    let until = rasters() + 100;
    Timer::A1.start(6007, true);
    let mut wrong = 0u16;
    while rasters() < until {
        wrong += copies(0x66, 9) as u16;
    }
    Timer::A1.stop();
    log!("{} IRQs, {} wrong bytes\n", IRQS.get() - n, wrong);
    assert!(IRQS.get() - n > 250);
    assert_eq!((wrong, BAD.get()), (0, 0));
}

fn missed_nmis_are_counted() {
    // A handler slower than the timer: the others are counted, not nested.
    // Time is counted in raster interrupts: the main program gets too little
    // of it to see every frame.
    let before = NMIS.get();
    SLOW.set(50);
    let at = rasters();
    while rasters() == at {}
    Timer::A2.start(1500, true);
    while rasters() < at + 11 {}
    Timer::A2.stop();
    SLOW.set(0);
    let (n, missed) = (NMIS.get() - before, nmi_missed());
    log!("{} handled, {} missed\n", n, missed);
    assert!(n > 1 && missed > 1);
    // 10 frames / 1500 cycles = 131, and up to a few more until we notice.
    assert!((129..=140).contains(&(n + missed as u16)), "NMIs not counted");
    assert_eq!(BAD.get(), 0);
}

fn critical_blocks_irqs() {
    vic::wait_line(50);
    let n = critical(|| {
        let a = rasters();
        // Nested: still blocked after the inner one.
        critical(|| ());
        wait_frames(1);
        rasters() - a
    });
    assert_eq!(n, 0);
    let a = rasters();
    wait_frames(1);
    assert!(rasters() != a);
    uninstall();
    let _ = CIA2.interrupts();
}

c64_test::tests!(vectors, nothing_is_corrupted, stack_pointer_between_its_two_bytes, copies_in_both, missed_nmis_are_counted, critical_blocks_irqs);
