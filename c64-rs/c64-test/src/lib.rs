//! Tests that run on the C64.
//!
//! `cargo c64 test --new rules` makes the first one in your project, `tests/rules.rs`;
//! `cargo c64 test` runs them all. A test is a function that stops with a message when
//! something is wrong, as `assert!` and `assert_eq!` do:
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//!
//! fn adds() {
//!     assert_eq!(2 + 2, 4);
//! }
//!
//! fn looks_at_the_screen() {
//!     c64::screen::clear();
//!     c64_test::log!("the cursor is at {:?}\n", c64::screen::cursor());
//!     assert_eq!(c64::screen::cursor(), (0, 0));
//! }
//!
//! c64_test::tests!(adds, looks_at_the_screen);
//! ```
//!
//! Each file in `tests/` is a C64 program of its own, so it starts on a freshly switched on
//! machine. Inside of a file the tests run one after the other, and the first that fails ends
//! the program. [`log!`] writes into the output of `cargo c64 test`, not on the C64's screen.
//!
//! **Compare texts with `assert!(a == b)`**, not with `assert_eq!`: to show two texts in
//! quotation marks, Rust brings along tables for all the world's alphabets, about 20 KB. For
//! numbers `assert_eq!` is fine. If a test program gets too big all the same, make two files of it.
//!
//! What only the PC can see is checked there afterwards: [`expect_sid_writes`] (a program
//! can't read the SID's registers) and [`expect_file`] (is the file really on the disk?).
//!
//! Only for test programs: this crate has its own answer to errors, and so has
//! `c64::main!`. Both together don't work.
//!
//! # How the result gets to the PC
//!
//! Through two devices that VICE can plug into the C64:
//!
//! - the **debug cartridge** (`x64sc -debugcart`): a byte written to `$D7FF` ends VICE with
//!   that byte as its exit code. 0 = every test passed, `n` = test number `n` (counted from 1)
//!   failed, 255 = an error outside of a test;
//! - the **record of the SID** (`-sounddev dump -soundarg <file>`): VICE writes down every
//!   write into the sound chip. [`log!`] writes to `$D41F`, where the SID has no register: you
//!   hear nothing, but the byte is in the file.
//!
//! A test that fails also shows its message on the C64's screen. With
//! `cargo c64 test --target` the result comes from there, and from [`exit`], where the C64 is
//! stopped.

#![no_std]

use core::fmt::{self, Write};
use core::ptr::{read_volatile, write_volatile};

const DEBUGCART: *mut u8 = 0xD7FF as *mut u8;
/// The last of the three addresses after the SID's registers.
const NO_REGISTER: *mut u8 = 0xD41F as *mut u8;
const SCREEN: *mut u8 = 0x0400 as *mut u8;

/// One test: its name (for the log) and its function. A test fails by
/// panicking (`assert!`, `assert_eq!`, `panic!`).
///
/// ```ignore
/// use c64_test::Test;
/// fn adds() {
///     assert_eq!(2 + 2, 4);
/// }
/// // What tests!(adds) makes of it.
/// let test = Test { name: "adds", run: adds };
/// (test.run)();
/// c64_test::log!("{} is fine\n", test.name);
/// ```
pub struct Test {
    /// What the log calls it.
    pub name: &'static str,
    /// The test itself.
    pub run: fn(),
}

/// The running test: its number (from 1; 0 = none) and name.
static mut CURRENT: (u8, &str) = (0, "");

/// Ends the program: VICE exits with `code` (needs `-debugcart`).
///
/// ```ignore
/// // Leave out the other tests.
/// c64_test::log!("this is enough for today\n");
/// c64_test::exit(0);
/// ```
// `cargo c64 test --target` stops here and looks into A, where a single byte is handed over.
#[inline(never)]
pub fn exit(code: u8) -> ! {
    // SAFETY: $D7FF is the debug cartridge's register; writing it ends VICE.
    unsafe { write_volatile(DEBUGCART, code) };
    // Without the debug cartridge nothing happens: stop here.
    loop {}
}

/// The log: bytes for `$D41F`, which VICE writes into its record of the SID.
///
/// ```ignore
/// use core::fmt::Write;
/// // For functions that want to write somewhere: the memory's report goes to the log.
/// mem::report(mem::current(), &mut c64_test::Log).unwrap();
/// writeln!(c64_test::Log, "and one more line").unwrap();
/// ```
pub struct Log;

impl Log {
    /// Writes a single byte.
    ///
    /// ```ignore
    /// for b in b"fast, without format strings\n" {
    ///     c64_test::Log::byte(*b);
    /// }
    /// ```
    pub fn byte(b: u8) {
        // SAFETY: there is no register at this address of the SID.
        unsafe { write_volatile(NO_REGISTER, b) };
    }
}

impl Write for Log {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.bytes().for_each(Log::byte);
        Ok(())
    }
}

/// Writes into the output of `cargo c64 test`, like `print!`: end a line with `\n`.
///
/// ```ignore
/// let speed = 3;
/// c64_test::log!("the speed is {speed}\n");
/// ```
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        let _ = core::fmt::Write::write_fmt(&mut $crate::Log, format_args!($($arg)*));
    }};
}

/// Asks the runner to check, after the program ended, that the SID got
/// exactly these writes (register offset 0–$1E, value), in this order and
/// one right after the other. VICE records every SID write
/// (`-sounddev dump`); the SID's registers are write-only, so this is the
/// only way to see what reached them. Call it right before the writes.
/// It takes its time, about 9 ms per value: if something plays in the background, it goes on meanwhile.
///
/// ```ignore
/// fn sets_the_volume() {
///     // $D400 + $18 = $D418 is the volume.
///     c64_test::expect_sid_writes(&[(0x18, 15)]);
///     sid::set_volume(15);
/// }
/// ```
pub fn expect_sid_writes(writes: &[(u8, u8)]) {
    log!("expect-sid:");
    for (r, v) in writes {
        log!(" {}={}", r, v);
    }
    log!("\n");
}

/// Asks the runner to check, after the program ended, that this file is on the disk in
/// `drive` (8 in your projects; the SDK's own tests have more): name as it is on the disk (PETSCII),
/// type byte ($81 SEQ, $82 PRG), contents.
///
/// ```ignore
/// fn saves_the_score() {
///     let mut f = File::create("score").unwrap();
///     f.write(&[1, 2, 3]).unwrap();
///     f.close().unwrap();
///     // On the disk, small letters have the codes of our capitals. $81 is the type SEQ.
///     c64_test::expect_file(8, "SCORE", 0x81, [1, 2, 3].into_iter());
/// }
/// ```
pub fn expect_file(drive: u8, name: &str, kind: u8, data: impl Iterator<Item = u8>) {
    log!("\nexpect-file: {} ", drive);
    name.bytes().for_each(hex);
    log!(" ");
    hex(kind);
    log!(" ");
    data.for_each(hex);
    log!("\n");
}

/// The opposite: there must be no file with this name.
///
/// ```ignore
/// fn deletes_the_score() {
///     file::save("score", &[1, 2, 3]).unwrap();
///     disk::delete("score").unwrap();
///     c64_test::expect_no_file(8, "SCORE");
/// }
/// ```
pub fn expect_no_file(drive: u8, name: &str) {
    log!("\nexpect-no-file: {} ", drive);
    name.bytes().for_each(hex);
    log!("\n");
}

fn hex(b: u8) {
    for n in [b >> 4, b & 15] {
        Log::byte(if n < 10 { b'0' + n } else { b'A' - 10 + n });
    }
}

/// Busy-waits `n` PAL frames, measured by the raster line passing 0
/// (no dependency on interrupts or timers).
///
/// ```ignore
/// fn the_clock_runs() {
///     let before = clock::ticks();
///     c64_test::wait_frames(10);
///     assert!(clock::ticks() > before);
/// }
/// ```
pub fn wait_frames(n: u16) {
    for _ in 0..n {
        // Raster line, bit 8 in $D011 bit 7: wait for line >= 256 then < 256.
        // SAFETY: VIC registers.
        unsafe {
            while read_volatile(0xD011 as *const u8) & 0x80 == 0 {}
            while read_volatile(0xD011 as *const u8) & 0x80 != 0 {}
        }
    }
}

/// Text on the C64 screen (screen codes of the lower/upper-case character
/// set, which the llvm-mos start-up selects), from the top-left corner,
/// wrapping at 40 columns.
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
                b'A'..=b'Z' => c,
                b'a'..=b'z' => c - 0x60,
                b'@' | b'['..=b'_' => c - 0x40,
                0x20..=0x3F => c,
                b'`' => b'\'', // the C64 has no backquote
                _ => b'?',
            };
            // SAFETY: screen RAM at $0400 (the default), self.at < 1000.
            unsafe { write_volatile(SCREEN.add(self.at as usize), code) };
            self.at += 1;
        }
        Ok(())
    }
}

/// The least RAM a test program must leave for the soft stack: formatting a
/// failure needs several hundred bytes, and a stack that grows into the
/// program corrupts it silently.
const MIN_STACK: u16 = 2048;

unsafe extern "C" {
    /// End of the program (llvm-mos link script).
    static __heap_start: u8;
}

/// Runs `tests` in order and ends the program: exit code 0 if all pass.
/// `suite` names the program in the log.
///
/// ```ignore
/// use c64_test::Test;
/// fn adds() {
///     assert_eq!(2 + 2, 4);
/// }
/// // tests!(adds) writes this for you.
/// c64_test::run("calculating", &[Test { name: "adds", run: adds }]);
/// ```
pub fn run(suite: &str, tests: &[Test]) -> ! {
    log!("suite {}: {} tests\n", suite, tests.len());
    let room = 0xD000 - core::ptr::addr_of!(__heap_start) as u16;
    assert!(room >= MIN_STACK, "only {} bytes left for the stack. Use assert!(a == b) for texts, not assert_eq!, or make two test programs of this one", room);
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
///
/// ```ignore
/// #![no_std]
/// #![no_main]
///
/// fn adds() {
///     assert_eq!(2 + 2, 4);
/// }
///
/// fn wraps_around() {
///     assert_eq!(255u8.wrapping_add(1), 0);
/// }
///
/// c64_test::tests!(adds, wraps_around);
/// ```
#[macro_export]
macro_rules! tests {
    ($($t:ident),* $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn main() -> i16 {
            $crate::run(env!("CARGO_CRATE_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*])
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
    for i in 0..1000 {
        // SAFETY: screen RAM at $0400 (the default).
        unsafe { write_volatile(SCREEN.add(i), b' ') };
    }
    let _ = write!(Screen { at: 0 }, "FAILED: {}\n{}\nAT {}:{}", name, info.message(), file, line);
    exit(if n == 0 { 255 } else { n })
}
