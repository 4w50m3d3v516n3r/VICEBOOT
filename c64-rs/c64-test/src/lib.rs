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
//! | You want to | Use |
//! |---|---|
//! | name the tests of a file | [`tests!`], or [`tests_small!`] when memory is short |
//! | write into the output of `cargo c64 test` | [`log!`], [`Log`] |
//! | check what the program wrote into the SID | [`expect_sid_writes`] |
//! | check a file on the disk | [`expect_file`], [`expect_no_file`] |
//! | wait a few pictures, without interrupts | [`wait_frames`] |
//! | end the program early | [`exit`] |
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
/// panicking (`assert!`, `assert_eq!`, `panic!`), and passes by returning.
///
/// [`tests!`] and [`tests_small!`] make these for you, from the names of the functions. You need the type
/// only to call [`run`] yourself.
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

/// Ends the program: VICE exits with `code` (needs `-debugcart`). 0 means "all passed" to `cargo c64 test`, any
/// other number that something failed.
///
/// It writes `code` to `$D7FF`, the register of VICE's debug cartridge. On a C64 without that cartridge the write
/// changes nothing, and the program stays in an endless loop: with `cargo c64 test --target`, the runner stops the
/// C64 in this function and reads the code there. [`run`] calls it after the last test, and so does a test that
/// fails.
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
/// The SID's registers end at `$D41C`; at `$D41F` there is nothing, so a write there makes no sound and changes
/// nothing, but VICE's record (`-sounddev dump`) has it, and the runner of `cargo c64 test` reads the bytes back out
/// of it. [`log!`] writes here, too. `Log` is a [`core::fmt::Write`], for functions that want somewhere to write
/// text to.
///
/// ```ignore
/// use core::fmt::Write;
/// // For functions that want to write somewhere: the memory's report goes to the log.
/// mem::report(mem::current(), &mut c64_test::Log).unwrap();
/// writeln!(c64_test::Log, "and one more line").unwrap();
/// ```
pub struct Log;

impl Log {
    /// Writes a single byte: one write to `$D41F`. The runner shows the bytes as text, so write ASCII and end a line
    /// with `b'\n'`.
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

    /// Writes a number in decimal digits, without spaces or zeros in front: 0 to 65,535. `log!("{}", n)` does the same,
    /// but this one doesn't need Rust's formatting, which takes 9 KB: for [`tests_small!`].
    ///
    /// ```ignore
    /// c64_test::log!("bytes free: ");
    /// c64_test::Log::number(mem::free_low());
    /// c64_test::log!("\n");
    /// ```
    pub fn number(n: u16) {
        digits(n, &mut [0; 5]).bytes().for_each(Log::byte);
    }
}

/// The digits of a number. (`get`: no panic with numbers in its message, which would need the formatting after all.)
#[inline(never)]
fn digits(mut n: u16, to: &mut [u8; 5]) -> &str {
    let mut at = to.len();
    loop {
        at -= 1;
        if let Some(b) = to.get_mut(at) {
            *b = b'0' + (n % 10) as u8;
        }
        n /= 10;
        if n == 0 || at == 0 {
            break;
        }
    }
    // SAFETY: digits are ASCII.
    unsafe { core::str::from_utf8_unchecked(to.get(at..).unwrap_or(&[])) }
}

impl Write for Log {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.bytes().for_each(Log::byte);
        Ok(())
    }
}

/// Writes into the output of `cargo c64 test`, like `print!`: end a line with `\n`. Nothing appears on the C64's
/// screen; the bytes go to [`Log`].
///
/// Fixed text without `{}` is written as it is. With values, Rust's formatting does the work, which makes the program
/// about 9 KB bigger: in programs of [`tests_small!`], use fixed texts and [`Log::number`].
///
/// ```ignore
/// let speed = 3;
/// c64_test::log!("the speed is {speed}\n");
/// ```
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        $crate::log_args(format_args!($($arg)*))
    }};
}

/// For `log!`: fixed text without the formatting code.
#[doc(hidden)]
#[inline(always)]
pub fn log_args(a: fmt::Arguments) {
    match a.as_str() {
        Some(text) => text.bytes().for_each(Log::byte),
        None => log_formatted(a),
    }
}

/// Once, instead of at each `log!`: test programs with a database need the memory.
#[inline(never)]
fn log_formatted(a: fmt::Arguments) {
    let _ = Log.write_fmt(a);
}

/// Asks the runner to check, after the program ended, that the SID got
/// exactly these writes (register offset 0–$18, the registers one can write; value), in this order and
/// one right after the other. VICE records every SID write
/// (`-sounddev dump`); the SID's registers are write-only, so this is the
/// only way to see what reached them. Call it right before the writes.
/// It takes its time, about 9 ms per value: if something plays in the background, it goes on meanwhile.
///
/// It writes the expected list into the [`Log`] (a line `expect-sid: 24=15`); the runner then looks for these writes
/// in the record. If they aren't there, the test program fails, even though the C64 said that every test passed.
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
/// The runner reads the disk image on the PC, after the program has ended: what the C64 believes about its own files
/// doesn't count. The contents must be the same, byte for byte, and as long; a PRG file's contents begin with its two
/// bytes of address. A difference fails the test program, even though the C64 said that every test passed. The list goes
/// into the [`Log`] as hexadecimal digits: 2 bytes of log for each byte of contents. [`expect_no_file`] checks the
/// opposite.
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

/// The opposite of [`expect_file`]: after the program has ended, there must be no file with this name on the disk in
/// `drive`. The name as it is on the disk (PETSCII: small letters have the codes of capitals). Checked by the runner on
/// the PC, like `expect_file`.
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

/// `true` in the SDK's own run of all its programs built with `--small` (`cargo xtask test qemu --small`, ADR 0057,
/// addendum 1). That run shows that the shrinking keeps every result. Promises of speed are made for normal builds:
/// there, tests log what they measured and check only what still has to hold.
#[doc(hidden)]
pub const SMALL: bool = cfg!(c64_small);

/// Waits until the raster beam has begun a new picture `n` times: about `n` fiftieths of a second on PAL, sixtieths
/// on NTSC.
///
/// It reads the raster line's highest bit (bit 7 of `$D011`, set from line 256 on) again and again, and counts each
/// time the beam goes back from the bottom to line 0. So it needs no interrupts and no timers, and works where they
/// are switched off or are what the test is about. The first wait ends at the next line 0, which can be close: the
/// whole wait is between `n - 1` and `n` pictures. `wait_frames(0)` returns at once.
///
/// Use it in tests; in programs, `c64::vic::wait_frames` returns below the screen instead, where changes don't
/// flicker.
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
    /// The compiler's soft stack pointer, in the zero page.
    static __rc0: u16;
}

/// What the free memory is filled with, to see how far the stack has come.
const PAINT: u8 = 0xA5;

/// Runs `tests` in order and ends the program: exit code 0 if all pass.
/// `suite` names the program in the log.
///
/// [`tests!`] calls it for you, with the program's name as `suite`. It writes `test <name> ... ok` into the [`Log`]
/// for each test. The first test that panics ends the program: its message goes into the log and onto the screen,
/// and [`exit`] gets the test's number, counted from 1.
///
/// Panics before the first test if fewer than 2,048 bytes are left between the end of the program and the stack's
/// top: there wouldn't be room for the stack. The exit code is then 255, and the log says how many bytes there are.
/// [`tests_small!`] makes the program 9 KB smaller.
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
    // SAFETY: single-threaded; the panic handler only reads it.
    unsafe { FORMAT = Some(|both, info| write!(both, "{}", info.message())) };
    run_small(suite, tests)
}

/// How to write a message with numbers in it. Only [`run`] sets it: so a program without `run` doesn't need the code for it.
static mut FORMAT: Option<fn(&mut Both, &core::panic::PanicInfo) -> fmt::Result> = None;

/// [`run`] for [`tests_small!`]: the same, but a failing test's message is shown only if it has no numbers in it, so
/// that the program doesn't need Rust's formatting.
///
/// Panics before the first test if fewer than 2,048 bytes are left for the stack, as `run` does (exit code 255).
///
/// ```ignore
/// use c64_test::Test;
/// fn adds() {
///     assert!(2 + 2 == 4);
/// }
/// // tests_small!(adds) writes this for you.
/// c64_test::run_small("calculating", &[Test { name: "adds", run: adds }]);
/// ```
pub fn run_small(suite: &str, tests: &[Test]) -> ! {
    begin(suite, tests, MIN_STACK);
    end(suite, all(tests))
}

/// [`run_small`] for a program that says how much stack it needs: [`tests_small!`] with `stack = n;`. Fewer than the usual
/// 2,048 bytes are enough then, but the stack is measured: if it needed more, the program fails at its end.
///
/// Before the tests, it fills the free memory between the program's end and the stack with the byte `$A5`. After them
/// it looks for the lowest byte that isn't `$A5` any more, and writes `stack used: N bytes (up to 32 more)` into the
/// [`Log`]: the 32 bytes just below the stack's position at that moment are not filled, as this function itself
/// needs them, so the number can be up to 32 bytes more than the tests used. Memory that the tests write between
/// the program and the stack, such as what `c64::mem::claim` gave them, counts as stack too.
///
/// Panics (exit code 255) before the first test if fewer than `stack` bytes are left between the program's end and
/// the stack's top, and after the last one if the tests needed more than `stack` bytes.
///
/// ```ignore
/// use c64_test::Test;
/// fn adds() {
///     assert!(2 + 2 == 4);
/// }
/// // tests_small!(stack = 600; adds) writes this for you.
/// c64_test::run_with_stack("calculating", &[Test { name: "adds", run: adds }], 600);
/// ```
pub fn run_with_stack(suite: &str, tests: &[Test], stack: u16) -> ! {
    let end_of_program = begin(suite, tests, stack);
    // SAFETY: nothing uses the RAM between the program's end and the stack. 32 bytes of distance for this function's frame
    // and the calls it makes now.
    unsafe {
        let top = read_volatile(core::ptr::addr_of!(__rc0)).wrapping_sub(32);
        (end_of_program as *mut u8).write_bytes(PAINT, top.saturating_sub(end_of_program) as usize);
    }
    let number = all(tests);
    let mut at = end_of_program;
    let top = stack_top();
    // SAFETY: RAM below the stack's top.
    while at < top && unsafe { read_volatile(at as *const u8) } == PAINT {
        at = at.wrapping_add(1);
    }
    let used = top.wrapping_sub(at);
    log!("stack used: ");
    Log::number(used);
    log!(" bytes (up to 32 more)\n");
    if used > stack {
        panic!("the stack needed more than tests_small! says");
    }
    end(suite, number)
}

/// Writes the beginning into the log, and checks the room for the stack. Gives the end of the program.
#[inline(never)]
fn begin(suite: &str, tests: &[Test], stack: u16) -> u16 {
    log!("suite ");
    let _ = Log.write_str(suite);
    log!(": ");
    Log::number(tests.len() as u16);
    log!(" tests\n");
    let end = core::ptr::addr_of!(__heap_start) as u16;
    // 0 if the program reaches past the stack's top (with `stack_top = 0xCE00`, a program of 50 KB does).
    let room = stack_top().saturating_sub(end);
    if room < stack {
        log!("bytes left for the stack: ");
        Log::number(room);
        log!("\n");
        panic!("too few bytes left for the stack. Use assert!(a == b) for texts, not assert_eq!, or tests_small!, or make two test programs of this one");
    }
    end
}

/// Runs the tests. Gives their number.
#[inline(never)]
fn all(tests: &[Test]) -> u8 {
    let mut number = 0;
    for t in tests {
        number += 1;
        // SAFETY: single-threaded; the panic handler only reads it.
        unsafe { CURRENT = (number, t.name) };
        log!("test ");
        let _ = Log.write_str(t.name);
        log!(" ... ");
        (t.run)();
        log!("ok\n");
    }
    // SAFETY: as above.
    unsafe { CURRENT = (0, "") };
    number
}

fn end(suite: &str, number: u8) -> ! {
    log!("suite ");
    let _ = Log.write_str(suite);
    log!(": all ");
    Log::number(number as u16);
    log!(" passed\n");
    exit(0)
}

/// Defines the program's `main`: runs the listed test functions (`fn()`).
///
/// Each name becomes a [`Test`], and the program's name (the file's, for a file in `tests/`) the suite's; then
/// [`run`] runs them in order. The first that panics ends the program. Use it once per file, with every test of the
/// file in it.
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
///
/// Tests of FLI pictures need all of $C000 to $DFFF: with `stack_top = 0xC000;` the stack begins below,
/// as with `c64::main!(start, stack_top = 0xC000)` (the program needs the crate `c64`). The top must be $C000 to
/// $D000, at the start of a page of 256 bytes; any other number doesn't compile.
///
/// ```ignore
/// # #![no_std]
/// # #![no_main]
/// fn shows() {
///     assert!(c64::mem::stack_top() == 0xC000);
/// }
///
/// c64_test::tests!(stack_top = 0xC000; shows);
/// ```
#[macro_export]
macro_rules! tests {
    (stack_top = $top:expr; $($t:ident),* $(,)?) => {
        $crate::with_stack_top!($top, $crate::run(env!("CARGO_CRATE_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*]));
    };
    ($($t:ident),* $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn main() -> i16 {
            $crate::run(env!("CARGO_CRATE_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*])
        }
    };
}

/// [`tests!`] for programs that need nearly all of the memory, for example with a database: 9 KB smaller, because it doesn't
/// use Rust's formatting.
///
/// So don't use it either: `log!` with fixed texts and [`Log::number`], `assert!(a == b)` instead of `assert_eq!`, and
/// `.ok().expect("...")` instead of `unwrap()` on a `Result` (that would format the error). If a test fails, you
/// see where, and the message unless it has numbers in it.
///
/// ```ignore
/// #![no_std]
/// #![no_main]
///
/// fn adds() {
///     assert!(2 + 2 == 4, "this C64 can't add");
/// }
///
/// c64_test::tests_small!(adds);
/// ```
///
/// A program that needs even more of the memory says how much stack it needs: then fewer than the usual 2,048 bytes are
/// enough. The stack is measured, and the program fails at its end if it needed more. The log tells how much it was
/// ([`run_with_stack`] says how it is measured).
///
/// `tests_small!(stack_top = 0xC000; ...)` moves the stack's top, as with [`tests!`].
///
/// ```ignore
/// fn adds() {
///     assert!(2 + 2 == 4, "this C64 can't add");
/// }
///
/// c64_test::tests_small!(stack = 1200; adds);
/// ```
#[macro_export]
macro_rules! tests_small {
    (stack_top = $top:expr; $($t:ident),* $(,)?) => {
        $crate::with_stack_top!($top, $crate::run_small(env!("CARGO_CRATE_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*]));
    };
    (stack = $stack:expr; $($t:ident),* $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn main() -> i16 {
            $crate::run_with_stack(env!("CARGO_CRATE_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*], $stack)
        }
    };
    ($($t:ident),* $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn main() -> i16 {
            $crate::run_small(env!("CARGO_CRATE_NAME"), &[$($crate::Test { name: stringify!($t), run: $t }),*])
        }
    };
}

/// `main` with the stack from `$top` down, running `$run`: for `tests!(stack_top = ..; ..)`.
#[doc(hidden)]
#[macro_export]
macro_rules! with_stack_top {
    ($top:expr, $run:expr) => {
        const _: () = {
            const TOP: u16 = $top;
            const _: () = assert!(TOP >= 0xC000 && TOP <= 0xD000 && TOP % 0x100 == 0, "stack_top: $C000 to $D000, at the start of a page");
            // For cargo c64: where the stack begins.
            #[used]
            #[unsafe(export_name = "c64_stack_top")]
            static C64_STACK_TOP: u16 = TOP;
            extern "C" fn body() {
                $crate::set_stack_top(TOP);
                $run
            }
            #[unsafe(export_name = "main")]
            extern "C" fn main() -> i16 {
                // SAFETY: nothing is on the stack below the new top yet. Read from C64_STACK_TOP, so that the linker
                // keeps it.
                unsafe { ::c64::mem::run_on_stack(core::ptr::read_volatile(&raw const C64_STACK_TOP), body) };
                0
            }
        };
    };
}

/// Where the stack begins: $D000, or what `tests!(stack_top = ..; ..)` chose.
static mut STACK_TOP: u16 = 0xD000;

/// For [`tests!`] with `stack_top`.
#[doc(hidden)]
pub fn set_stack_top(top: u16) {
    // SAFETY: single-threaded, before the tests.
    unsafe { STACK_TOP = top };
}

fn stack_top() -> u16 {
    // SAFETY: single-threaded.
    unsafe { STACK_TOP }
}

/// The log and the screen.
struct Both(Screen);

impl Write for Both {
    #[inline(never)]
    fn write_str(&mut self, s: &str) -> fmt::Result {
        Log.write_str(s)?;
        self.0.write_str(s)
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    // SAFETY: single-threaded read of a value `run` wrote.
    let (n, name) = unsafe { CURRENT };
    for i in 0..1000 {
        // SAFETY: screen RAM at $0400 (the default).
        unsafe { write_volatile(SCREEN.add(i), b' ') };
    }
    let mut both = Both(Screen { at: 0 });
    let _ = tell(&mut both, name, info);
    exit(if n == 0 { 255 } else { n })
}

fn tell(both: &mut Both, name: &str, info: &core::panic::PanicInfo) -> fmt::Result {
    log!("FAILED\n  ");
    both.0.write_str("FAILED: ")?;
    both.0.write_str(name)?;
    both.0.write_str("\n")?;
    // SAFETY: single-threaded read of a value `run` wrote.
    match (info.message().as_str(), unsafe { FORMAT }) {
        (Some(text), _) => both.write_str(text)?,
        (_, Some(format)) => format(both, info)?,
        _ => both.write_str("(tests_small! doesn't show messages with numbers)")?,
    }
    both.0.write_str("\n")?;
    both.write_str(" at ")?;
    if let Some(l) = info.location() {
        both.write_str(l.file())?;
        both.write_str(":")?;
        both.write_str(digits(l.line() as u16, &mut [0; 5]))?;
    }
    log!("\n");
    Ok(())
}
