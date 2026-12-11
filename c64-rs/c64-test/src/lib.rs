//! Test harness for c64-rs programs (ADR 0036).
//!
//! A test program is a C64 `.prg` that runs a list of test functions and
//! reports to the host through two VICE devices:
//!
//! - the **debug cartridge** (`x64sc -debugcart`): a byte written to `$D7FF`
//!   ends VICE with that byte as its exit code. 0 = every test passed,
//!   `n` = test number `n` (counted from 1) failed, 255 = a panic outside a
//!   test;
//! - the **userport printer** (`-userportdevice 1 -pruserdrv raw
//!   -pruseroutput text -prusertxtdev 0 -prtxtdev1 <file>`): every byte put
//!   on CIA 2 port B and latched by a high-to-low edge on PA2 lands in the
//!   file. The harness logs each test's name and result there, and a
//!   failure's message and location.
//!
//! A failing test also prints its message on the C64 screen.
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//! fn adds() { assert_eq!(2u8 + 2, 4); }
//! fn logs() { c64_test::log!("value {}", 42u8); }
//! c64_test::tests!(adds, logs);
//! ```
//!
//! Only for test programs: it brings its own panic handler.

#![no_std]

use core::fmt::{self, Write};
use core::ptr::{read_volatile, write_volatile};

const DEBUGCART: *mut u8 = 0xD7FF as *mut u8;
const CIA2_PRA: *mut u8 = 0xDD00 as *mut u8;
const CIA2_PRB: *mut u8 = 0xDD01 as *mut u8;
const CIA2_DDRA: *mut u8 = 0xDD02 as *mut u8;
const CIA2_DDRB: *mut u8 = 0xDD03 as *mut u8;
const SCREEN: *mut u8 = 0x0400 as *mut u8;
const PA2: u8 = 0x04;

/// One test: its name (for the log) and its function. A test fails by
/// panicking (`assert!`, `assert_eq!`, `panic!`).
pub struct Test {
    pub name: &'static str,
    pub run: fn(),
}

/// The running test: its number (from 1; 0 = none) and name.
static mut CURRENT: (u8, &str) = (0, "");

/// Ends the program: VICE exits with `code` (needs `-debugcart`).
pub fn exit(code: u8) -> ! {
    // SAFETY: $D7FF is the debug cartridge's register; writing it ends VICE.
    unsafe { write_volatile(DEBUGCART, code) };
    // Without the debug cartridge nothing happens: stop here.
    loop {}
}

/// The userport printer as a log: bytes on CIA 2 port B, latched by PA2
/// going from high to low. VIC bank and serial lines on port A are kept.
pub struct Log;

impl Log {
    pub fn byte(b: u8) {
        // SAFETY: CIA 2 registers; port A is changed bit by bit (PA2 only).
        unsafe {
            write_volatile(CIA2_DDRB, 0xFF);
            write_volatile(CIA2_DDRA, read_volatile(CIA2_DDRA) | PA2);
            write_volatile(CIA2_PRB, b);
            let a = read_volatile(CIA2_PRA);
            write_volatile(CIA2_PRA, a | PA2);
            write_volatile(CIA2_PRA, a & !PA2);
            write_volatile(CIA2_PRA, a | PA2);
        }
    }
}

impl Write for Log {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.bytes().for_each(Log::byte);
        Ok(())
    }
}

/// Writes to the test log (the userport printer), like `print!`.
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        let _ = core::fmt::Write::write_fmt(&mut $crate::Log, format_args!($($arg)*));
    }};
}

/// Text on the C64 screen (screen codes of the upper-case character set),
/// from the top-left corner, wrapping at 40 columns.
struct Screen {
    at: u16,
}

impl Write for Screen {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.bytes() {
            if c == b'\n' {
                self.at = (self.at / 40 + 1) * 40;
                continue;
            }
            if self.at >= 1000 {
                break;
            }
            let code = match c {
                b'@'..=b'_' => c - 0x40,
                b'a'..=b'z' => c - 0x60,
                0x20..=0x3F => c,
                _ => b'?',
            };
            // SAFETY: screen RAM at $0400 (the default), self.at < 1000.
            unsafe { write_volatile(SCREEN.add(self.at as usize), code) };
            self.at += 1;
        }
        Ok(())
    }
}

/// Runs `tests` in order and ends the program: exit code 0 if all pass.
/// `suite` names the program in the log.
pub fn run(suite: &str, tests: &[Test]) -> ! {
    log!("suite {}: {} tests\n", suite, tests.len());
    for (i, t) in tests.iter().enumerate() {
        // SAFETY: single-threaded; the panic handler only reads it.
        unsafe { CURRENT = (i as u8 + 1, t.name) };
        log!("test {} ... ", t.name);
        (t.run)();
        log!("ok\n");
    }
    unsafe { CURRENT = (0, "") };
    log!("suite {}: all {} passed\n", suite, tests.len());
    exit(0)
}

/// Defines the program's `main`: runs the listed test functions (`fn()`).
#[macro_export]
macro_rules! tests {
    ($($t:ident),* $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn main() -> i16 {
            $crate::run(env!("CARGO_BIN_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*])
        }
    };
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    // SAFETY: single-threaded read of a value `run` wrote.
    let (n, name) = unsafe { CURRENT };
    let mut line = 0;
    let mut file = "";
    if let Some(l) = info.location() {
        line = l.line();
        file = l.file();
    }
    log!("FAILED\n  {} at {}:{}\n", info.message(), file, line);
    let _ = write!(Screen { at: 0 }, "FAILED: {}\n{}\nAT {}:{}", name, info.message(), file, line);
    exit(if n == 0 { 255 } else { n })
}
