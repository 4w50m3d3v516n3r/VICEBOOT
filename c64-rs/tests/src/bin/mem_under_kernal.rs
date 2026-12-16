//! c64-mem: functions and tables under the KERNAL (`under_kernal!`): where they are, that they
//! arrive whole, and that everything which switches the memory still works from there.
#![no_std]
#![no_main]

use c64_mem::*;
use c64_test::log;

prepare!(Config::Io);

const fn pattern(i: usize) -> u8 {
    (i as u8).wrapping_mul(31) ^ (i >> 8) as u8
}

const fn table() -> [u8; 3001] {
    let mut t = [0; 3001];
    let mut i = 0;
    while i < t.len() {
        t[i] = pattern(i);
        i += 1;
    }
    t
}

#[repr(align(256))]
struct Page([u8; 4]);

under_kernal! {
    /// An odd length: the last page is copied in part.
    static TABLE: [u8; 3001] = table();
    static PAGE: Page = Page([1, 2, 3, 4]);

    fn rom_byte() -> u8 {
        // `with` hides this function until it is done.
        with(Config::IoKernal, || unsafe { core::ptr::read_volatile(0xE000 as *const u8) })
    }
}

// A second one, with a variable and other forms of functions.
under_kernal! {
    static COUNTER: ZeroPage<u8> = ZeroPage::new(7);
    #[allow(dead_code)]
    pub fn add(a: u16, b: u16) -> u16 { a.wrapping_add(b) }
    fn nothing() {}
}

/// Must be all 0 at the start: the copy from the file lies behind the variables.
static mut EMPTY: [u8; 2000] = [0; 2000];

fn high_end() -> u16 {
    // What the arena gives is what is left.
    (RAM_UNDER_KERNAL.end() - (free_ram(Config::Io) - free_ram(Config::IoKernal)) as u32) as u16
}

fn everything_is_there() {
    let in_high = |a: u16| (0xE000..high_end()).contains(&a);
    assert!(in_high(&raw const TABLE as u16) && in_high(&raw const PAGE as u16));
    assert!(in_high(rom_byte as *const () as usize as u16) && in_high(add as *const () as usize as u16) && in_high(nothing as *const () as usize as u16));
    assert_eq!(&raw const PAGE as u16 & 0xFF, 0);
    assert!(core::hint::black_box(&PAGE).0 == [1, 2, 3, 4]);
    let t = core::hint::black_box(&TABLE);
    for (i, b) in t.iter().enumerate() {
        assert!(*b == pattern(i), "byte {}: {} instead of {}", i, b, pattern(i));
    }
    assert!(program_end() < 0xD000 - 3001);
    log!("$E000-${:04X}, the program ends at ${:04X}\n", high_end() - 1, program_end());
}

fn variables_are_zero() {
    // SAFETY: single-threaded.
    let e = unsafe { &*core::hint::black_box(&raw const EMPTY) };
    assert!(e.iter().all(|b| *b == 0));
}

fn calls_and_switches() {
    assert_eq!(core::hint::black_box(add)(1000, 234), 1234);
    nothing();
    assert_eq!(rom_byte(), 0x85); // the KERNAL's first byte
    assert_eq!(current(), Config::Io);
    COUNTER.set(COUNTER.get() + 1);
    assert_eq!(COUNTER.get(), 8);
}

fn the_rest_can_be_claimed() {
    let end = high_end();
    assert!(end > 0xE000 + 3001 && end < 0xF200);
    let b = claim_under_kernal();
    assert_eq!((b.region().start, b.region().end()), (end, 0xFFFA));
    let all = b.into_slice(0xEE);
    assert_eq!(all.len(), (0xFFFA - end as u32) as usize);
    assert!(try_claim_under_kernal().is_none());
    // The table is still whole.
    assert!(TABLE.iter().enumerate().all(|(i, b)| *b == pattern(i)));
    report(current(), &mut c64_test::Log).unwrap();
}

c64_test::tests!(everything_is_there, variables_are_zero, calls_and_switches, the_rest_can_be_claimed);
