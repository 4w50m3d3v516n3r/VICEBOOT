//! c64-mem: free RAM, the memory map report, and the stack's high-water mark.
#![no_std]
#![no_main]

use c64_mem::*;
use c64_test::log;

/// A fixed-size text buffer for the report.
struct Buf {
    b: [u8; 600],
    n: usize,
}

impl core::fmt::Write for Buf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.bytes() {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        Ok(())
    }
}

impl Buf {
    fn has(&self, s: &str) -> bool {
        self.b[..self.n].windows(s.len()).any(|w| w == s.as_bytes())
    }
}

fn free_ram_and_report() {
    let end = program_end();
    assert!(end > 0x0801 && end < 0xD000);
    assert_eq!(free_ram(Config::IoKernal), 0xD000 - end);
    assert_eq!(free_ram(Config::Io), 0xD000 - end + 8186);
    let mut b = Buf { b: [0; 600], n: 0 };
    report(Config::Io, &mut b).unwrap();
    assert!(b.has("$E000-$FFF9 free, 8186 bytes"));
    assert!(b.has("$D000-$DFFF Io"));
    log!("{}", core::str::from_utf8(&b.b[..b.n]).unwrap());
    // With BASIC ROM the report says whether the program fits below $A000.
    b.n = 0;
    report(Config::BasicIoKernal, &mut b).unwrap();
    let fits = end <= 0xA000;
    assert_eq!(b.has("BASIC ROM would cover it"), !fits);
    assert_eq!(b.has("-$9FFF free"), fits);
    assert!(b.has("$A000-$BFFF BASIC ROM"));
    assert!(b.has("$E000-$FFFF KernalRom"));
}

/// Uses about `n` bytes of soft stack, in frames of 100 bytes.
#[inline(never)]
fn deep(n: u16) -> u8 {
    let mut a = [n as u8; 100];
    core::hint::black_box(&mut a);
    if n > 100 { a[5].wrapping_add(deep(n - 100)) } else { a[7] }
}

fn stack_high_water() {
    paint_stack();
    let idle = stack_used();
    core::hint::black_box(deep(1000));
    let used = stack_used();
    log!("stack: {} bytes in this test, {} with 1000 more\n", idle, used);
    // 10 frames of at least 100 bytes; `idle` can be up to 64 too high.
    assert!((1000 - 64..1200).contains(&(used - idle)), "{} -> {}", idle, used);
    // It stays at the mark until painted again.
    assert_eq!(stack_used(), used);
    paint_stack();
    assert!(stack_used() < used);
    // What formatting needs: the log line with the most arguments.
    paint_stack();
    report(Config::Io, &mut c64_test::Log).unwrap();
    let fmt = stack_used();
    log!("stack: {} bytes with report()\n", fmt);
    assert!(fmt < STACK_RESERVE, "STACK_RESERVE is too small: {}", fmt);
}

c64_test::tests!(free_ram_and_report, stack_high_water);
