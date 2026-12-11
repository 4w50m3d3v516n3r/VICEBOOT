//! The harness itself: tests pass, the log reaches the host, wide
//! integers and formatting work on the 6502.
#![no_std]
#![no_main]

fn arithmetic() {
    let mut sum: u16 = 0;
    for i in 1..=10u16 {
        sum += i * i;
    }
    assert_eq!(sum, 385);
    assert_eq!(u32::MAX / 3, 0x5555_5555);
    assert_eq!((-1234i32).rem_euclid(1000), 766);
}

fn logs_to_the_host() {
    // The runner checks for this line in the log.
    c64_test::log!("log check: {} {:04x} {}\n", 42u8, 0xC0DEu16, "text");
}

fn memory_is_writable() {
    // The cassette buffer ($033C-$03FB); $C000-$CFFF holds the llvm-mos
    // soft stack (it grows down from $D000).
    let p = 0x033C as *mut u8;
    for v in [0x00u8, 0x55, 0xAA, 0xFF] {
        // SAFETY: the cassette buffer, free while no tape is used.
        unsafe {
            core::ptr::write_volatile(p, v);
            assert_eq!(core::ptr::read_volatile(p), v);
        }
    }
}

c64_test::tests!(arithmetic, logs_to_the_host, memory_is_writable);
