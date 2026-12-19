//! c64-sys: the division in asm/div*.s and memcpy in asm/memcpy.s, which every program uses in place of
//! compiler_builtins' and llvm-mos's. Checked by multiplying back, so that a wrong
//! division can't confirm itself, and against known results.
#![no_std]
#![no_main]

use c64_sys::cia::{CIA2, ControlA, ControlB};
use c64_test::log;
use core::hint::black_box;

unsafe extern "C" {
    fn __udivmodqi4(n: u8, d: u8, rem: *mut u8) -> u8;
    fn __udivmodhi4(n: u16, d: u16, rem: *mut u16) -> u16;
    fn __udivmodsi4(n: u32, d: u32, rem: *mut u32) -> u32;
    fn __divmodqi4(n: i8, d: i8, rem: *mut i8) -> i8;
    fn __divmodhi4(n: i16, d: i16, rem: *mut i16) -> i16;
    fn __divmodsi4(n: i32, d: i32, rem: *mut i32) -> i32;
    fn __udivqi3(n: u8, d: u8) -> u8;
    fn __umodqi3(n: u8, d: u8) -> u8;
    fn __divqi3(n: i8, d: i8) -> i8;
    fn __modqi3(n: i8, d: i8) -> i8;
    fn __udivhi3(n: u16, d: u16) -> u16;
    fn __umodhi3(n: u16, d: u16) -> u16;
    fn __divhi3(n: i16, d: i16) -> i16;
    fn __modhi3(n: i16, d: i16) -> i16;
    fn __udivsi3(n: u32, d: u32) -> u32;
    fn __umodsi3(n: u32, d: u32) -> u32;
    fn __divsi3(n: i32, d: i32) -> i32;
    fn __modsi3(n: i32, d: i32) -> i32;
}

/// A check for one width: quotient and remainder from one call, from two, and from
/// what the compiler makes of `/` and `%`, and that they belong together:
/// n = q * d + r, r smaller than d and with n's sign.
/// For signed types, not MIN / -1 (Rust panics before dividing).
macro_rules! check {
    ($name:ident, $t:ty, $both:ident, $div:ident, $rem:ident, $size:expr) => {
        #[inline(never)]
        fn $name(n: $t, d: $t) {
            let mut r: $t = 0x55;
            // SAFETY: d isn't 0, r is valid.
            let q = unsafe { $both(n, d, &mut r) };
            let back = q.checked_mul(d).and_then(|p| p.checked_add(r)) == Some(n);
            #[allow(unused_comparisons)]
            let sign = r == 0 || (r < 0) == (n < 0);
            // SAFETY: d isn't 0.
            let (q1, r1) = unsafe { ($div(n, d), $rem(n, d)) };
            let same = q1 == q && r1 == r && n / d == q && n % d == r;
            let size: fn($t) -> _ = $size;
            if !(back && sign && same && size(r) < size(d)) {
                wrong(n as i32, d as i32, q as i32, r as i32);
            }
        }
    };
}
check!(u8_, u8, __udivmodqi4, __udivqi3, __umodqi3, |v| v);
check!(i8_, i8, __divmodqi4, __divqi3, __modqi3, i8::unsigned_abs);
check!(u16_, u16, __udivmodhi4, __udivhi3, __umodhi3, |v| v);
check!(i16_, i16, __divmodhi4, __divhi3, __modhi3, i16::unsigned_abs);
check!(u32_, u32, __udivmodsi4, __udivsi3, __umodsi3, |v| v);
check!(i32_, i32, __divmodsi4, __divsi3, __modsi3, i32::unsigned_abs);

#[inline(never)]
fn wrong(n: i32, d: i32, q: i32, r: i32) -> ! {
    panic!("{n:x} / {d:x} = {q:x} rest {r:x}");
}

fn known_results() {
    assert_eq!((black_box(1_234_567u32) / black_box(10), black_box(1_234_567u32) % black_box(10)), (123_456, 7));
    assert_eq!(black_box(4_000_000_000u32) / black_box(1_000_000), 4000);
    assert_eq!((black_box(-7i32) / black_box(2), black_box(-7i32) % black_box(2)), (-3, -1));
    assert_eq!(black_box(i32::MIN) / black_box(10), -214_748_364);
    assert_eq!((black_box(50_000u16) / black_box(321), black_box(50_000u16) % black_box(321)), (155, 245));
    assert_eq!((black_box(-7i16) / black_box(-2), black_box(-7i16) % black_box(-2)), (3, -1));
    assert_eq!((black_box(200u8) / black_box(7), black_box(200u8) % black_box(7)), (28, 4));
    assert_eq!((black_box(-128i8) / black_box(3), black_box(-128i8) % black_box(3)), (-42, -2));
}

/// The borders between bytes, the largest values, the extra bit when a divisor
/// has its top bit set.
fn edges_8() {
    let e = [1u8, 2, 3, 10, 0x7F, 0x80, 0x81, 0xFE, 0xFF];
    for n in e.into_iter().chain([0]) {
        for d in e {
            u8_(n, d);
            if (n, d) != (0x80, 0xFF) {
                i8_(n as i8, d as i8);
            }
        }
    }
}

fn edges_16() {
    let e = [1u16, 2, 10, 0x7F, 0x80, 0xFF, 0x100, 0x101, 0x7FFF, 0x8000, 0x8001, 0xFF00, 0xFFFE, 0xFFFF];
    for n in e.into_iter().chain([0]) {
        for d in e {
            u16_(n, d);
            if (n, d) != (0x8000, 0xFFFF) {
                i16_(n as i16, d as i16);
            }
        }
    }
}

fn edges_32() {
    let e = [1u32, 10, 0xFF, 0x100, 0xFFFF, 0x1_0000, 0x1_0001, 0xFF_FFFF, 0x100_0000, 0x7FFF_FFFF, 0x8000_0000, 0x8000_0001, 0xFFFF_FFFE, 0xFFFF_FFFF];
    for n in e.into_iter().chain([0]) {
        for d in e {
            u32_(n, d);
            if (n, d) != (0x8000_0000, 0xFFFF_FFFF) {
                i32_(n as i32, d as i32);
            }
        }
    }
}

fn many_values() {
    let mut x = 0x1234_5678u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    for i in 0..60u16 {
        let (n, d) = (next(), next());
        // Divisors of all sizes; they are never 0 or -1.
        let d = (d >> (i % 30)) | 2;
        u32_(n, d);
        i32_(n as i32, if d == u32::MAX { 2 } else { d as i32 });
        let (n, d) = (n as u16, ((d as u16) >> (i % 14)) | 2);
        u16_(n, d);
        i16_(n as i16, if d == u16::MAX { 2 } else { d as i16 });
        let (n, d) = (n as u8, ((d as u8) >> (i % 6)) | 2);
        u8_(n, d);
        i8_(n as i8, if d == u8::MAX { 2 } else { d as i8 });
    }
}

/// All lengths around a page, the bytes before and behind stay, dst comes back.
fn memcpy_lengths() {
    unsafe extern "C" {
        fn memcpy(dst: *mut core::ffi::c_void, src: *const core::ffi::c_void, len: usize) -> *mut core::ffi::c_void;
    }
    static mut SRC: [u8; 600] = [0; 600];
    static mut DST: [u8; 600] = [0; 600];
    // SAFETY: only this test uses them.
    let (src, dst) = unsafe { (&mut *core::ptr::addr_of_mut!(SRC), &mut *core::ptr::addr_of_mut!(DST)) };
    for (i, b) in src.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(7) ^ (i >> 8) as u8;
    }
    for len in [0usize, 1, 2, 255, 256, 257, 511, 512, 513, 590] {
        dst.fill(0xEE);
        let to = core::ptr::addr_of_mut!(dst[5]);
        // SAFETY: 5 + 590 < 600.
        let r = unsafe { memcpy(to.cast(), src.as_ptr().cast(), black_box(len)) };
        assert_eq!(r as u16, to as u16, "result, {} bytes", len);
        for (i, &b) in dst.iter().enumerate() {
            let want = if i >= 5 && i < 5 + len { src[i - 5] } else { 0xEE };
            assert!(b == want, "{} bytes: byte {}", len, i);
        }
    }
}

/// CPU cycles of f. Without a picture: the VIC would take 43 cycles in every eighth line.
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

/// The limits show that these versions are linked: llvm-mos's and Rust's take longer.
fn speed() {
    let mut most = [0u16; 2];
    for (n, d) in [(9u16, 10u16), (40_000, 10), (0xFFFF, 1), (0xFFFF, 300)] {
        let c = cycles(|| {
            black_box(black_box(n) / black_box(d));
        });
        log!("{} / {}: {} cycles\n", n, d, c);
        most[0] = most[0].max(c);
    }
    for (n, d) in [(9u32, 10u32), (40_000, 10), (4_000_000_000, 10), (0xFFFF_FFFF, 1)] {
        let c = cycles(|| {
            black_box(black_box(n) / black_box(d));
        });
        log!("{} / {}: {} cycles\n", n, d, c);
        most[1] = most[1].max(c);
    }
    // With `--small`, the code around the call is slower (`c64_test::SMALL`).
    assert!((most[0] < 800 && most[1] < 4500) || c64_test::SMALL, "too slow");
}

c64_test::tests!(known_results, edges_8, edges_16, edges_32, many_values, memcpy_lengths, speed);
