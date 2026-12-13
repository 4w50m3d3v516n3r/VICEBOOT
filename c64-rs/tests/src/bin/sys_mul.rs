//! c64-sys: multiplication (asm/mul.s), which every program uses in place of llvm-mos's. The PC's compiler has calculated the products.
#![no_std]
#![no_main]

use c64_sys::cia::{CIA2, ControlA, ControlB};
use c64_test::log;
use core::hint::black_box;

unsafe extern "C" {
    fn __mulqi3(a: u8, b: u8) -> u8;
    fn __mulhi3(a: u16, b: u16) -> u16;
    fn __mulsi3(a: u32, b: u32) -> u32;
}

/// All factors of one byte with every 15th of the other. The sums can't go wrong the same way.
fn bytes() {
    for a in 0..=255u8 {
        let (mut want, step) = (0u16, a as u16 * 16 - a as u16);
        for b in (0..=255u8).step_by(15) {
            // SAFETY: pure functions.
            let (wide, low) = unsafe { (__mulhi3(a as u16, b as u16), __mulqi3(a, b)) };
            assert!(wide == want, "{} * {}: {} instead of {}", a, b, wide, want);
            assert!(low == want as u8, "{} * {}: {}, only the low byte", a, b, low);
            want = want.wrapping_add(step);
        }
    }
}

type Case = (u32, u32, u32, u16);

/// Numbers with 0 to 4 bytes, the bytes also 0, 1, $80 and $FF, and their products.
const fn cases() -> [Case; 160] {
    let (mut c, mut i, mut seed) = ([(0, 0, 0, 0); 160], 0, 0x1234_5678u32);
    while i < c.len() {
        let (mut n, mut k) = ([0u32; 2], 0);
        while k < 8 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let r = (seed >> 24) as u8;
            let byte = match (seed >> 20) & 7 {
                0 | 1 => 0,
                2 => 1,
                3 => 0x80,
                4 => 0xFF,
                _ => r,
            };
            n[k / 4] = n[k / 4] << 8 | byte as u32;
            k += 1;
        }
        // Small ones, too.
        if i % 4 == 1 {
            n[0] &= 0xFFFF;
        }
        if i % 4 == 2 {
            n[0] &= 0xFFFF;
            n[1] &= 0xFFFF;
        }
        c[i] = (n[0], n[1], n[0].wrapping_mul(n[1]), (n[0] as u16).wrapping_mul(n[1] as u16));
        i += 1;
    }
    c
}

static CASES: [Case; 160] = cases();

fn words_and_longs() {
    let big = CASES.iter().filter(|c| c.0 > 0xFFFF && c.1 > 0xFFFF).count();
    assert!(big > 20, "only {} cases with two large numbers", big);
    for &(a, b, long, word) in black_box(&CASES) {
        // SAFETY: pure functions.
        let (l, w) = unsafe { (__mulsi3(a, b), __mulhi3(a as u16, b as u16)) };
        assert!(l == long, "{:#x} * {:#x} = {:#x} instead of {:#x}", a, b, l, long);
        assert!(w == word, "16 bits of {:#x} * {:#x} = {:#x} instead of {:#x}", a, b, w, word);
    }
    // What carries through all bytes.
    for (a, b) in [(0xFFFF_FFFFu32, 0xFFFF_FFFFu32), (0x0001_0001, 0xFFFF), (0xFFFF, 0xFFFF), (0xFF, 0x0101_0101)] {
        // SAFETY: as above.
        let l = unsafe { __mulsi3(black_box(a), b) };
        let want = match a {
            0xFFFF_FFFF => 1,
            0x0001_0001 => 0xFFFF_FFFF,
            0xFFFF => 0xFFFE_0001,
            _ => 0xFFFF_FFFF,
        };
        assert!(l == want, "{:#x} * {:#x} = {:#x}", a, b, l);
    }
}

fn overflow_is_noticed() {
    let (a, b, c) = (black_box(256u16), black_box(255u16), black_box(256u16));
    assert_eq!(a.checked_mul(b), Some(65_280));
    assert_eq!(a.checked_mul(c), None);
    assert_eq!(black_box(-300i16).checked_mul(black_box(100)), Some(-30_000));
    assert_eq!(black_box(-300i16).checked_mul(black_box(110)), None);
}

fn cycles(f: impl FnOnce()) -> u16 {
    c64_sys::vic::CONTROL1.write(c64_sys::vic::Control1::empty());
    c64_test::wait_frames(2);
    c64_mem::without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.control_b().write(ControlB::empty());
        CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
        f();
        CIA2.control_a().write(ControlA::empty());
    });
    0xFFFF - CIA2.timer_a()
}

/// The limits are below what llvm-mos's routines take: ours are linked.
fn speed() {
    let byte = cycles(|| {
        black_box(black_box(201u8) as u16 * black_box(203u8) as u16);
    });
    let word = cycles(|| {
        black_box(black_box(201u16) * black_box(203u16));
    });
    log!("u8 * u8: {} cycles, u16 * u16: {} ", byte, word);
    assert!(byte < 320 && word < 800);
}

c64_test::tests!(bytes, words_and_longs, overflow_is_noticed, speed);
