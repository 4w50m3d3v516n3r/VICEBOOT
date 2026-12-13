//! c64-mem: copy, fill, the two rotations and the unrolled versions.
#![no_std]
#![no_main]

use c64_mem::*;
use c64_sys::cia::{CIA2, ControlA, ControlB};
use c64_test::log;
use core::hint::black_box;

fn peek(a: u16) -> u8 {
    // SAFETY: plain reads.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

const _: () = assert!(kb(4) == 4096 && kb(0) == 0 && kb(63) == 64_512);

fn fixed_addresses() {
    let a = claim(kb(1)).into_slice(0xEE);
    let at = a.as_ptr() as u16;
    fill(at + 1, 1000, 0x5A);
    assert!(a[0] == 0xEE && a[1001] == 0xEE && a[1..1001].iter().all(|b| *b == 0x5A));
    for (i, b) in a.iter_mut().enumerate() {
        *b = i as u8 ^ (i >> 8) as u8;
    }
    // Overlapping, both ways: "copies 260 bytes" of c64lib's tests, and one byte further.
    copy(at, at + 1, 260);
    assert!((0..260).all(|i| a[i + 1] == i as u8 ^ (i >> 8) as u8));
    copy(at + 1, at, 260);
    assert!((0..260).all(|i| a[i] == i as u8 ^ (i >> 8) as u8));
    // c64lib's routine would copy 64 KB here.
    copy(at, at + 500, 0);
    fill(at, 0, 0);
    assert!(a[0] == 0 && a[1] == 1 && a[500] == 500u16 as u8 ^ 1);
    // Screen and colours; the colour RAM has 4 bits.
    fill(0x0400, 1000, b'*');
    fill(0xD800, 1000, 7);
    assert!(peek(0x0400) == b'*' && peek(0x07E7) == b'*' && peek(0xD800) & 15 == 7 && peek(0xDBE7) & 15 == 7);
    // To the last address. Without the KERNAL switched off, a write reaches the RAM there.
    copy(at, 0xFF00, 0x00FA);
    assert_eq!(ram_read(0xFF05), 5);
}

fn rotations() {
    // c64lib's test of rotateMemRight, with the byte behind it.
    let mut t = *b"foo bar!";
    rotate_right(&mut t[..7]);
    assert!(t == *b"rfoo ba!");
    rotate_left(&mut t[..7]);
    assert!(t == *b"foo bar!");
    let long = claim(600).into_slice(0);
    for len in [0usize, 1, 2, 255, 256, 257, 599] {
        for (i, b) in long.iter_mut().enumerate() {
            *b = i as u8 ^ (i >> 8) as u8;
        }
        let was = |i: usize| i as u8 ^ (i >> 8) as u8;
        rotate_left(&mut long[..len]);
        assert!((0..len).all(|i| long[i] == was((i + 1) % len)) && long[len] == was(len), "left, {} bytes", len);
        rotate_right(&mut long[..len]);
        assert!((0..600).all(|i| long[i] == was(i)), "right, {} bytes", len);
    }
}

static FROM: [u8; 40] = *b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ....";
static mut TO: [u8; 40] = [0; 40];

const fn counting() -> [u8; 256] {
    let (mut a, mut i) = ([0; 256], 0);
    while i < 256 {
        a[i] = i as u8;
        i += 1;
    }
    a
}

static ALL: [u8; 256] = counting();

fn unrolled() {
    // SAFETY: only this test uses it.
    let to = unsafe { &mut *(&raw mut TO) };
    let fast = cycles(|| copy_fast(&FROM, to));
    assert!(to == black_box(&FROM));
    let turn = cycles(|| rotate_left_fast(to));
    assert!(to[0] == b'1' && to[38] == b'.' && to[39] == b'0' && to[35] == b'.' && to[34] == b'Z');
    // The smallest and the largest.
    let (mut one, mut all) = ([7u8], [0u8; 256]);
    rotate_left_fast(&mut one);
    assert_eq!(one[0], 7);
    copy_fast(&ALL, &mut all);
    assert!(all.iter().enumerate().all(|(i, b)| *b == i as u8));
    copy_fast(&[], &mut []);
    let none = cycles(|| {});
    let long = claim(500).into_slice(1);
    let (ours, rusts) = (cycles(|| rotate_left(black_box(&mut *long))), cycles(|| black_box(&mut *long).rotate_left(1)));
    log!("copy_fast of 40 bytes: {} cycles, rotate_left_fast: {}, rotate_left of 500: {}, Rust's: {} ", fast - none, turn - none, ours - none, rusts - none);
    assert!(ours < rusts / 3);
    assert!(fast - none <= 8 * 40 + 8 && turn - none <= 8 * 40 + 8);
}

fn cycles(f: impl FnOnce()) -> u16 {
    c64_sys::vic::CONTROL1.write(c64_sys::vic::Control1::empty());
    c64_test::wait_frames(2);
    without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.control_b().write(ControlB::empty());
        CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
        f();
        CIA2.control_a().write(ControlA::empty());
    });
    0xFFFF - CIA2.timer_a()
}

c64_test::tests!(fixed_addresses, rotations, unrolled);
