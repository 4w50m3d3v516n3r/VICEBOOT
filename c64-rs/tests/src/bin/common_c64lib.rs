//! What c64lib's `common` has macros for and Rust has built in: calculating and comparing with
//! 16 bits, parameters, jumps over any distance. With the cases of c64lib's own tests
//! (<https://github.com/c64lib/common>, MIT), and those where c64lib 0.5.0 goes wrong.
#![no_std]
#![no_main]

use c64_mem::{ZeroPage, copy_fast};
use c64_sys::map;
use core::hint::black_box;

/// add16, addMem16, sub16, subMem16: `assert_c_set` is the second value of `overflowing_add`.
fn add_and_subtract() {
    for (a, b, sum, carry) in [
        (0u16, 0u16, 0u16, false),
        (1, 0, 1, false),
        (255, 1, 256, false),
        (1, 255, 256, false),
        (256, 0, 256, false),
        (0, 256, 256, false),
        (65_535, 0, 65_535, false),
        (0, 65_535, 65_535, false),
        (1, 65_535, 0, true),
        (65_535, 1, 0, true),
    ] {
        let mut result = black_box(b);
        result = result.wrapping_add(black_box(a));
        assert_eq!(result, sum);
        assert_eq!(black_box(a).overflowing_add(b), (sum, carry));
        assert_eq!(black_box(sum).wrapping_sub(a), b);
        assert_eq!(black_box(b).overflowing_sub(sum), (0u16.wrapping_sub(a), a > 0 && !carry));
    }
}

/// inc16, dec16.
fn count() {
    for (n, less) in [(0u16, 65_535u16), (5, 4), (256, 255)] {
        assert_eq!(black_box(n).wrapping_sub(1), less);
        assert_eq!(black_box(less).wrapping_add(1), n);
    }
    let mut n = black_box(255u16);
    n += 1;
    assert_eq!(n, 256);
    n -= 1;
    assert_eq!(n, 255);
}

/// asl16: c64lib 0.5.0 leaves the high byte alone if bit 7 of the low one is 0: $0180 here.
fn shift() {
    assert_eq!(black_box(0x0140u16) << 1, 0x0280);
    assert_eq!(black_box(0x01C0u16) << 1, 0x0380);
    assert_eq!(black_box(0x8001u16) << 1, 2);
    assert_eq!(black_box(0x8001u16).overflowing_add(0x8001), (2, true)); // with the carry
}

/// mulAndAdd.
fn multiply_and_add() {
    let mut target = black_box(1000u16);
    target += black_box(40u8) as u16 * black_box(24u8) as u16;
    assert_eq!(target, 1960);
}

/// cmp16, with c64lib's cases; neg.
fn compare() {
    assert!(black_box(256u16) == 256 && black_box(0u16) != 256 && black_box(7u16) == 7 && black_box(0u16) == 0);
    assert!(!black_box(0u8) == 0xFF && !black_box(0xFFu8) == 0 && !black_box(0b1010_1010u8) == 0b0101_0101);
}

static WORD: ZeroPage<u16> = ZeroPage::new(0);

/// set8, set16, copy8, copy16, copyWordIndirect, incArgument: the compiler finds the low and
/// the high byte by itself.
fn assign() {
    let (mut byte, mut word) = (0u8, 0u16);
    *black_box(&mut byte) = 0x12;
    *black_box(&mut word) = 0x3412;
    assert_eq!(black_box(&word).to_le_bytes(), [0x12, 0x34]);
    let other = *black_box(&word);
    assert!(other == 0x3412 && byte == 0x12);
    WORD.set(other);
    let pointer: &mut u16 = black_box(&mut word);
    *pointer = WORD.get() + 1;
    assert_eq!(word, 0x3413);
}

/// invokeStackBegin, pushParam*, pullParam*: parameters. Called again from inside, which
/// c64lib's way can't do: it keeps the return address in one fixed place.
#[inline(never)]
fn sum_of(a: u8, b: u16, c: &u8, d: &u16, depth: u8) -> u16 {
    let s = black_box(a) as u16 + b + *c as u16 + *d;
    if depth == 0 { s } else { s + sum_of(a, b, c, d, depth - 1) }
}

fn parameters() {
    assert_eq!(sum_of(1, 0x100, &2, &0x200, 3), 4 * 0x303);
}

static SHAPE: [u8; 60] = [9; 60];

/// fbne, fbmi: a jump over more than 127 bytes, in both directions. `copy_fast` takes 6 bytes of
/// program for each of its 60.
fn far_jumps() {
    let (mut to, mut rounds) = ([0u8; 60], 0u8);
    let mut n = black_box(3i8);
    while n >= 0 {
        if black_box(n) != 2 {
            copy_fast(&SHAPE, &mut to);
            rounds += 1;
        }
        n -= 1;
    }
    assert!(rounds == 3 && *black_box(&to) == SHAPE);
}

/// NMI_LO to IRQ_HI. In the ROM: $FE43, $FCE2, $FF48.
fn vectors() {
    let word = |a: u16| unsafe { core::ptr::read_volatile(a as *const u16) };
    assert_eq!([word(map::NMI_VECTOR), word(map::RESET_VECTOR), word(map::IRQ_VECTOR)], [0xFE43, 0xFCE2, 0xFF48]);
}

c64_test::tests!(add_and_subtract, count, shift, multiply_and_add, compare, assign, parameters, far_jumps, vectors);
