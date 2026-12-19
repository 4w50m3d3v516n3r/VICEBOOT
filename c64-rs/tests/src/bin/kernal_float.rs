//! c64-kernal: Float, BASIC's arithmetic. Results against known values, and what the
//! calculation must leave alone: the zero page, the memory configuration, interrupts.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::log;

/// Exactly this number?
#[track_caller]
#[inline(never)]
fn is(got: Float, want: Float) {
    assert!(got == want, "{got} instead of {want}");
}

/// Equal up to the last of 32 bits: BASIC rounds a little differently.
#[track_caller]
#[inline(never)]
fn near(got: Float, want: Float) {
    let d = (got - want).abs();
    assert!(d == Float::ZERO || d <= want.abs() * Float::new(1.0e-9), "{got} instead of {want}");
}

const C: fn(f64) -> Float = Float::new;

fn constants_are_right() {
    near(const { Float::new(3.141592653589793) }, Float::PI);
    assert!(const { Float::new(1.0) } == Float::ONE);
    assert!(const { Float::new(0.0) } == Float::ZERO && const { Float::new(1.0e-60) } == Float::ZERO);
    // Against the constants that Microsoft put into the ROM (here those in the KERNAL's part,
    // visible without BASIC): pi / 2, 2 pi, 0.25. To the last bit.
    let rom = |a: u16| unsafe { core::ptr::read_volatile(a as *const [u8; 5]) };
    let bytes = |x: Float| unsafe { core::mem::transmute::<Float, [u8; 5]>(x) };
    assert!(rom(0xE2E0) == bytes(const { Float::new(1.5707963267948966) }));
    assert!(rom(0xE2E5) == bytes(const { Float::new(6.283185307179586) }));
    let quarter = rom(0xE2EA);
    assert!(quarter == bytes(const { Float::new(0.25) }) && quarter == bytes(Float::ONE / 4));
}

fn whole_numbers() {
    for n in [0, 1, -1, 2, 255, 256, 1000, -32768, 65535, 1_000_000, 123_456_789, i32::MAX, i32::MIN + 1, i32::MIN] {
        let x = Float::from(n);
        assert!(x.to_i32() == n, "{n}: {x}");
        assert!(x.is_negative() == (n < 0));
    }
    assert!(Float::from(7u8) == Float::from(7) && Float::from(60_000u16) == Float::from(60_000) && Float::from(-5i16) == Float::from(-5));
    assert!(C(2.9).to_i32() == 2 && C(-2.9).to_i32() == -2 && C(0.9).to_i32() == 0);
}

fn to_and_from_f32() {
    for x in [0.0f32, 1.0, -1.0, 2.5, -0.1, 3.4028235e37, 1.0e-37, 16777215.0, 0.99999994] {
        let f = Float::from(x);
        assert!(f.to_f32() == x, "{f}");
    }
    is(Float::from(-2.5f32), const { Float::new(-2.5) });
    is(Float::from(0.1f32), const { Float::new(0.1f32 as f64) });
    // Rounded: 2^32 - 1 is 2^32 as f32.
    assert!(Float::from(u32::MAX).to_f32() == 4294967296.0);
    assert!(Float::PI.to_f32() == core::f32::consts::PI);
    // Smaller than any normal f32, in both directions.
    assert!(Float::from(f32::from_bits(1)) == Float::ZERO && const { Float::new(3.0e-39) }.to_f32() == 0.0);
    // The example in the documentation.
    let (mut height, mut speed) = (100.0f32, 0.0f32);
    for _ in 0..10 {
        speed += 0.2;
        height -= speed;
    }
    near((Float::from(height) * 10 + 0.5).floor(), Float::from(890));
}

fn the_four_operations() {
    let (a, b) = (Float::from(10), Float::from(4));
    is(a + b, const { Float::new(14.0) });
    is(a - b, const { Float::new(6.0) });
    is(a * b, const { Float::new(40.0) });
    is(a / b, const { Float::new(2.5) });
    is(b - a, const { Float::new(-6.0) });
    near(-a / 3, const { Float::new(-3.3333333333) });
    // With numbers on the right side, and changing a variable.
    let mut x = a * 2 + 0.5;
    is(x, const { Float::new(20.5) });
    x += 1;
    x -= 0.5;
    x *= 3;
    x /= 9;
    is(x, const { Float::new(7.0) });
    is(Float::ZERO + a, const { Float::new(10.0) });
    is(a * Float::ZERO, const { Float::new(0.0) });
    assert!(a - a == Float::ZERO && -Float::ZERO == Float::ZERO);
}

fn functions() {
    near(Float::from(2).sqrt(), const { Float::new(1.4142135623730951) });
    near(Float::ONE.exp(), const { Float::new(2.718281828459045) });
    near(Float::from(10).ln(), const { Float::new(2.302585092994046) });
    near(Float::ONE.sin(), const { Float::new(0.8414709848078965) });
    near(Float::ONE.cos(), const { Float::new(0.5403023058681398) });
    near(Float::ONE.tan(), const { Float::new(1.5574077246549023) });
    near(Float::ONE.atan(), const { Float::new(0.7853981633974483) });
    near(Float::from(-2).atan(), const { Float::new(-1.1071487177940904) });
    near(C(1.5).pow(3), const { Float::new(3.375) });
    near(Float::from(2).pow(0.5), const { Float::new(1.4142135623730951) });
    is(Float::from(-2).pow(3), const { Float::new(-8.0) });
    is(C(2.7).floor(), const { Float::new(2.0) });
    is(C(-2.1).floor(), const { Float::new(-3.0) });
    is(C(-2.1).abs(), const { Float::new(2.1) });
    assert!(Float::ZERO.sqrt() == Float::ZERO && Float::ZERO.sin() == Float::ZERO);
}

fn comparing() {
    let sorted = [C(-100.0), C(-1.5), C(-0.001), Float::ZERO, C(0.001), C(1.5), C(1.50001), C(100.0)];
    for (i, a) in sorted.iter().enumerate() {
        for (j, b) in sorted.iter().enumerate() {
            assert!(a.cmp(b) == i.cmp(&j), "{a} and {b}");
            assert!((a < b) == (i < j) && (a == b) == (i == j));
        }
    }
}

extern "C" fn tick(_: c64::cia::CiaInterrupts) {}

/// Every routine, and afterwards the zero page must be as before. $02-$15 and $92 up belong to
/// the compiler and the KERNAL.
fn the_zero_page_stays() {
    let x = C(0.7);
    let page = |a: u8| unsafe { core::ptr::read_volatile(a as *const u8) };
    let set = |a: u8, v: u8| unsafe { core::ptr::write_volatile(a as *mut u8, v) };
    // Our own variables are in here, too: only what is free gets a pattern.
    let keep: [u8; 0x6E] = core::array::from_fn(|i| page(0x22 + i as u8));
    for op in 0..13 {
        for i in 0..0x6Eu8 {
            set(0x22 + i, keep[i as usize] ^ i);
        }
        let r = match op {
            0 => x + 2,
            1 => x - 2,
            2 => x * 2,
            3 => x / 2,
            4 => x.sqrt(),
            5 => x.exp(),
            6 => x.ln(),
            7 => x.sin(),
            8 => x.cos(),
            9 => x.tan(),
            10 => x.atan(),
            11 => x.pow(2.5),
            _ => Float::parse("1.25E-3").unwrap(),
        };
        let mut bad = 0;
        for i in 0..0x6Eu8 {
            if page(0x22 + i) != keep[i as usize] ^ i {
                bad = 0x22 + i;
            }
            set(0x22 + i, keep[i as usize]);
        }
        assert!(bad == 0, "operation {op} changed ${bad:02X} (result {r})");
        assert!(mem::current() == mem::Config::IoKernal);
    }
    // The vector for BASIC's errors.
    assert!(unsafe { core::ptr::read_volatile(0x0300 as *const u16) } == 0xE38B);
}

/// The code in BASIC's input buffer is copied again when somebody has used the buffer.
fn the_buffer_may_be_used() {
    // Behind it, from $0250 on, is raw::ioinit's place: not touched.
    for i in 0..8 {
        // SAFETY: as below.
        unsafe { core::ptr::write_volatile((0x0250 + i) as *mut u8, 0xC0 + i as u8) };
    }
    for used in [0x50, 12, 1] {
        for i in 0..used {
            // SAFETY: free while BASIC doesn't run.
            unsafe { core::ptr::write_volatile((0x0200 + i) as *mut u8, 0) };
        }
        assert!(Float::from(6) * 7 == Float::from(42), "{used} bytes");
    }
    for i in 0..8 {
        // SAFETY: as above.
        assert!(unsafe { core::ptr::read_volatile((0x0250 + i) as *const u8) } == 0xC0 + i as u8, "asm/basic.s is too long");
    }
}

fn speed() {
    use c64::irq::Timer;
    irq::set_cia1_handler(Some(tick));
    let mut overhead = 0;
    for (name, f) in [
        ("nothing", (|x| x) as fn(Float) -> Float),
        ("add", |x| x + Float::PI),
        ("multiply", |x| x * Float::PI),
        ("divide", |x| x / Float::PI),
        ("sqrt", |x| x.sqrt()),
        ("sin", |x| x.sin()),
        ("tan", |x| x.tan()),
        ("from i32 and back", |x| Float::from(x.to_i32() + 12345)),
    ] {
        let c = c64::cia::CIA2;
        let x = core::hint::black_box(C(2.345));
        Timer::A2.stop();
        c.set_timer_a(0xFFFF);
        c.control_a().write(c64::cia::ControlA::LOAD | c64::cia::ControlA::START);
        core::hint::black_box(f(x));
        let n = 0xFFFF - c.timer_a();
        if name == "nothing" {
            overhead = n;
        }
        log!("{name} {} ... ", n - overhead);
        assert!(n < 60_000);
    }
    Timer::A2.stop();
    irq::uninstall();
}

c64_test::tests!(constants_are_right, whole_numbers, to_and_from_f32, the_four_operations, functions, comparing, the_zero_page_stays, the_buffer_may_be_used, speed);
