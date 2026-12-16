//! c64-sys: memmove (asm/memcpy.s) and memset (asm/memset.s), which every program uses in place
//! of llvm-mos's and Rust's. memcpy is in `sys_div`.
#![no_std]
#![no_main]

use c64_sys::cia::{CIA2, ControlA, ControlB};
use c64_test::log;
use core::hint::black_box;

unsafe extern "C" {
    fn __memset(to: *mut u8, value: u8, len: usize);
    fn memmove(to: *mut core::ffi::c_void, from: *const core::ffi::c_void, len: usize) -> *mut core::ffi::c_void;
}

static mut A: [u8; 1100] = [0; 1100];

fn pattern(i: usize) -> u8 {
    i as u8 ^ (i >> 8) as u8
}

fn memset_lengths() {
    // SAFETY: one test at a time uses it.
    let a = unsafe { &mut *(&raw mut A) };
    for len in [0usize, 1, 2, 3, 255, 256, 257, 511, 512, 513, 1000] {
        for (i, b) in a.iter_mut().enumerate() {
            *b = pattern(i);
        }
        // SAFETY: 5 + 1000 < 1100.
        unsafe { __memset(a.as_mut_ptr().add(5), 0xEE, black_box(len)) };
        for (i, &b) in a.iter().enumerate() {
            let want = if i >= 5 && i < 5 + len { 0xEE } else { pattern(i) };
            assert!(b == want, "{} bytes: byte {}", len, i);
        }
    }
}

/// Both directions, all kinds of overlap, lengths around a page.
fn memmove_overlaps() {
    // SAFETY: as above.
    let a = unsafe { &mut *(&raw mut A) };
    for len in [0usize, 1, 2, 255, 256, 257, 600] {
        for (from, to) in [(10usize, 10usize), (10, 11), (11, 10), (10, 266), (266, 10), (300, 5), (0, 399)] {
            for (i, b) in a.iter_mut().enumerate() {
                *b = pattern(i);
            }
            let p = a.as_mut_ptr();
            // SAFETY: 399 + 600 < 1100.
            let r = unsafe { memmove(p.add(to).cast(), p.add(from).cast(), black_box(len)) };
            assert_eq!(r as u16, p as u16 + to as u16);
            for (i, &b) in a.iter().enumerate() {
                let want = if i >= to && i < to + len { pattern(i - to + from) } else { pattern(i) };
                assert!(b == want, "{} bytes from {} to {}: byte {}", len, from, to, i);
            }
        }
    }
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
    // SAFETY: as above.
    let a = unsafe { &mut *(&raw mut A) };
    let fill = cycles(|| black_box(&mut a[..1000]).fill(black_box(7)));
    let down = cycles(|| black_box(&mut *a).copy_within(40..1040, 0));
    let up = cycles(|| black_box(&mut *a).copy_within(0..1000, 40));
    log!("1000 bytes: fill {} cycles, move down {}, up {} ", fill, down, up);
    assert!(fill < 11_000 && down < 19_000 && up < 19_000);
}

c64_test::tests!(memset_lengths, memmove_overlaps, speed);
