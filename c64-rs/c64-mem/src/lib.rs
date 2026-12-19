//! Memory on the C64: how much there is, how to get more, and where the picture's
//! data goes.
//!
//! The guide's page "Memory" tells the whole story; this page is the reference.
//!
//! # How much memory do I have?
//!
//! Your program, its variables and its stack share 50 KB, `$0801` to `$CFFF`. For a
//! first program that is plenty, and you need nothing from this crate. Ask with
//! [`free_low`], or print the whole map with [`report`]:
//!
//! ```ignore
//! println!("{} bytes free", mem::free_low());
//! mem::report(mem::current(), &mut screen::Screen).unwrap();
//! ```
//!
//! # Big tables and buffers
//!
//! Local variables live on the **stack**, where space is short: an array of more
//! than a few hundred bytes doesn't belong there. [`claim`] gives you a piece of
//! the free memory instead:
//!
//! ```ignore
//! let level: &mut [u8] = mem::claim(2000).into_slice(0); // 2000 bytes, all 0
//! level[0] = 1;
//! ```
//!
//! - [`Arena`]: many small things that are all thrown away together, for example
//!   everything that belongs to one level of a game;
//! - [`Heap`]: if you want Rust's `Vec`, `Box` and `String`;
//! - [`zero_page!`]: a few variables in the fastest memory the C64 has.
//!
//! # Moving memory
//!
//! - [`copy`] and [`fill`] work with addresses: the screen, the colours, a bitmap;
//! - [`rotate_left`] and [`rotate_right`] turn a row of bytes in a circle;
//! - [`copy_fast`] and [`rotate_left_fast`] are for the moments when every clock cycle counts;
//! - [`ram_copy_in`] and [`ram_copy_out`] also reach the memory under the chips and the
//!   KERNAL.
//!
//! For your own arrays use what Rust has: `copy_from_slice`, `copy_within` and `fill` are as
//! fast.
//!
//! # Pictures, characters, sprites
//!
//! The VIC, the chip that draws the picture, sees only 16 KB at a time and wants
//! everything at "round" addresses. [`VideoLayout`] knows the rules: a wrong address
//! is an error when you build the program, not a mess on the screen. The example
//! `own_characters` is a complete program:
//!
//! ```ignore
#![doc = include_str!("../examples/own_characters.rs")]
//! ```
//!
//! # 8 KB more: without the KERNAL
//!
//! The **KERNAL** is the C64's built-in operating system, 8 KB of ROM at `$E000`. It
//! reads the keyboard and talks to the disk drive. Under it is RAM. A game that
//! reads the joystick itself can do without the KERNAL:
//!
//! ```ignore
//! mem::prepare!(mem::Config::Io); // outside of any function
//! ```
//!
//! From then on `$E000`–`$FFF9` is yours ([`claim_under_kernal`]). What you give up:
//! keyboard, disk and the KERNAL's clock. When your program ends, everything is as
//! before. (With the crate `c64-kernal` you can have both: it brings the KERNAL back for as
//! long as a call takes.)
//!
//! If your program itself gets too big, put some of it there. [`under_kernal!`] does it, for
//! functions and tables. The example `title_under_kernal` is a complete program:
//!
//! ```ignore
#![doc = include_str!("../examples/title_under_kernal.rs")]
//! ```
//!
//! # For experts
//!
//! The processor sees either RAM, ROM or the chips at `$A000`, `$D000` and `$E000`;
//! bits 0–2 of address `$01` decide ([`Config`] has all seven combinations).
//!
//! - [`with`] switches for the length of one function call, with IRQs blocked:
//!
//! ```ignore
//! // The RAM under the chips, 4 KB more:
//! let b = mem::with(mem::Config::AllRam, || unsafe { core::ptr::read_volatile(0xD000 as *const u8) });
//! ```
//!
//! - [`prepare!`](macro@prepare) switches for the whole program, before `main`.
//!   Without the KERNAL it turns CIA 1's interrupts off and points the processor's
//!   IRQ and NMI vectors (RAM at $FFFA–$FFFF, reserved) at small handlers that
//!   acknowledge and return. Interrupts of your own come with `c64-irq`.
//! - A program made with this SDK starts in [`Config::IoKernal`]: BASIC is out
//!   already.
//! - What a program doesn't use isn't linked into it.

#![no_std]
#![warn(missing_docs)]

mod arena;
mod copy;
mod heap;
mod high;
mod video;
mod zp;

/// Where the soft stack begins, the compiler's room for local variables: it grows down from here, towards
/// the program. Usually $D000; a program started with `c64::main!(start, stack_top = 0xC000)` keeps
/// $C000–$CFFF for itself (for an FLI picture, which needs all of $C000–$DFFF).
///
/// (The processor's own stack, $0100–$01FF, has 256 bytes for return addresses and saved registers;
/// compiled Rust keeps its local variables on this second, "soft" stack.) The first byte used is the one below
/// this address. [`free_low`], [`free_ram`] and [`report`] count up to here; [`stack_reserve`] bytes
/// below it stay free for the stack.
///
/// ```ignore
/// println!("the stack from ${:04X} down", mem::stack_top());
/// ```
#[inline(never)]
pub fn stack_top() -> u16 {
    unsafe extern "C" {
        static c64_mem_stack_top: u16;
    }
    // SAFETY: two bytes, written only by c64_mem_on_stack, before and after the program.
    unsafe { core::ptr::read_volatile(&raw const c64_mem_stack_top) }
}

/// Runs `f` with the soft stack from `top` down: for `c64::main!(start, stack_top = ...)`. Afterwards the old
/// stack again.
///
/// # Safety
/// Nothing may be on the stack at `top` and below, and the memory from `top` up to the old stack must stay
/// as it is (the old stack's frames are there).
#[doc(hidden)]
pub unsafe fn run_on_stack(top: u16, f: extern "C" fn()) {
    unsafe extern "C" {
        fn c64_mem_on_stack(top: u16, f: extern "C" fn());
    }
    // SAFETY: the caller's.
    unsafe { c64_mem_on_stack(top, f) }
}

pub use arena::{Arena, Block, STACK_RESERVE, claim, claim_under_kernal, free_low, paint_stack, set_stack_reserve, stack_reserve, stack_used, try_claim, try_claim_under_kernal};
pub use copy::{copy, copy_fast, fill, kb, rotate_left, rotate_left_fast, rotate_right};
pub use heap::Heap;
#[doc(hidden)]
pub use {arena::is_claimed, arena::is_kernal_ram_claimed, arena::is_kept, arena::keep, arena::set_pictures, high::check_under_kernal};
pub use video::{CharSet, VideoLayout, copy_char_rom, vic_sees};
pub use zp::ZeroPage;

use core::fmt;

use c64_sys::cia::{CIA1, CiaInterrupts};
use c64_sys::cpu::{self, CpuPort};
use c64_sys::vic::{self, Interrupts};

unsafe extern "C" {
    fn c64_mem_irq_disable() -> u8;
    fn c64_mem_irq_restore(p: u8);
    fn c64_mem_irq_stub();
    fn c64_mem_nmi_stub();
    fn c64_mem_copy(dst: *mut u8, src: *const u8, len: u16);
    /// End of the program's code and data (llvm-mos link script).
    static __heap_start: u8;
}

/// What the processor sees in one of the areas that can be switched: `$A000`–`$BFFF`,
/// `$D000`–`$DFFF` and `$E000`–`$FFFF`. Under every ROM and under the chips there is RAM as
/// well; which of the two the processor reads depends on the [`Config`]. The answer of
/// [`Config::a000`], [`Config::d000`] and [`Config::e000`].
///
/// ```ignore
/// use c64::mem::Area;
/// fn name(area: Area) -> &'static str {
///     match area {
///         Area::Ram => "memory",
///         Area::BasicRom => "BASIC",
///         Area::KernalRom => "the KERNAL",
///         Area::Io => "the chips",
///         Area::CharRom => "the characters",
///     }
/// }
/// let now = mem::current();
/// println!("$A000: {}", name(now.a000()));
/// println!("$D000: {}", name(now.d000()));
/// println!("$E000: {}", name(now.e000()));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    /// Memory: RAM that the program can read and write.
    Ram,
    /// The BASIC interpreter, 8 KB of ROM at `$A000`.
    BasicRom,
    /// The KERNAL, the C64's built-in operating system, 8 KB of ROM at `$E000`.
    KernalRom,
    /// The chips' registers at `$D000`–`$DFFF`: VIC, SID, the two CIAs, and the colour RAM.
    Io,
    /// The shapes of the built-in characters, 4 KB of ROM at `$D000`.
    CharRom,
}

/// What the processor sees at `$A000`, `$D000` and `$E000`.
///
/// Two of them matter to most programs: [`IoKernal`](Config::IoKernal), with which
/// every program starts, and [`Io`](Config::Io), without the KERNAL and with 8 KB
/// more memory.
///
/// Writing always reaches the RAM, also under a ROM; only the chips catch writes
/// where they are visible. (The values are bits 0–2 of address `$01`: LORAM, HIRAM,
/// CHAREN.)
///
/// Ask with [`current`]; switch for one function call with [`with`], for the whole
/// program with [`prepare!`](macro@prepare).
///
/// ```ignore
/// use c64::mem::Config;
/// let what_for = match mem::current() {
///     Config::IoKernal => "a program of this SDK: keyboard, disk and the chips",
///     Config::Io => "games and demos: more memory, no KERNAL",
///     Config::BasicIoKernal => "BASIC programs",
///     Config::AllRam => "reaching the memory under the chips",
///     Config::Char => "looking at the shapes of the characters",
///     Config::CharKernal | Config::BasicCharKernal => "nothing: take Char",
/// };
/// println!("{what_for}");
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Config {
    /// $37, the C64's power-on state: BASIC ROM, I/O, KERNAL ROM.
    BasicIoKernal = 7,
    /// $36, the c64-rs start-up state: RAM at $A000–$BFFF, I/O, KERNAL.
    IoKernal = 6,
    /// $35: RAM at $A000–$BFFF and $E000–$FFFF, I/O. The usual choice for
    /// games and demos: 8 KB more than at start-up, no KERNAL.
    Io = 5,
    /// $34: RAM everywhere, no I/O (no VIC, SID, CIA, colour RAM access).
    AllRam = 4,
    /// $33: BASIC ROM, character ROM at $D000, KERNAL ROM.
    BasicCharKernal = 3,
    /// $32: RAM at $A000, character ROM at $D000, KERNAL ROM. An NMI here
    /// runs the KERNAL's handler, which can't acknowledge CIA 2 without I/O:
    /// prefer [`Config::Char`] to read the character ROM.
    CharKernal = 2,
    /// $31: RAM at $A000 and $E000, character ROM at $D000.
    Char = 1,
}

impl Config {
    /// All seven configurations ($30 behaves like $34 and reads as AllRam).
    ///
    /// ```ignore
    /// for c in mem::Config::ALL {
    ///     println!("{}: {} bytes free", c.bits(), mem::free_ram(c));
    /// }
    /// ```
    pub const ALL: [Config; 7] = [Config::BasicIoKernal, Config::IoKernal, Config::Io, Config::AllRam, Config::BasicCharKernal, Config::CharKernal, Config::Char];

    /// The configuration for `$01` bits 0–2 (higher bits ignored).
    ///
    /// ```ignore
    /// assert_eq!(mem::Config::from_bits(0x35), mem::Config::Io);
    /// ```
    pub const fn from_bits(b: u8) -> Config {
        match b & 7 {
            7 => Config::BasicIoKernal,
            6 => Config::IoKernal,
            5 => Config::Io,
            3 => Config::BasicCharKernal,
            2 => Config::CharKernal,
            1 => Config::Char,
            _ => Config::AllRam,
        }
    }

    /// `$01` bits 0–2 for this configuration.
    ///
    /// ```ignore
    /// assert_eq!(mem::Config::Io.bits(), 5);
    /// ```
    pub const fn bits(self) -> u8 {
        self as u8
    }

    /// What the CPU sees at $A000–$BFFF.
    ///
    /// ```ignore
    /// assert_eq!(mem::Config::IoKernal.a000(), mem::Area::Ram);
    /// ```
    pub const fn a000(self) -> Area {
        if self as u8 & 3 == 3 { Area::BasicRom } else { Area::Ram }
    }

    /// What the CPU sees at $D000–$DFFF.
    ///
    /// ```ignore
    /// assert_eq!(mem::Config::Io.d000(), mem::Area::Io);
    /// ```
    pub const fn d000(self) -> Area {
        let b = self as u8;
        if b & 3 == 0 {
            Area::Ram
        } else if b & 4 != 0 {
            Area::Io
        } else {
            Area::CharRom
        }
    }

    /// What the CPU sees at $E000–$FFFF.
    ///
    /// ```ignore
    /// assert_eq!(mem::Config::Io.e000(), mem::Area::Ram);
    /// ```
    pub const fn e000(self) -> Area {
        if self as u8 & 2 != 0 { Area::KernalRom } else { Area::Ram }
    }

    /// Bytes of RAM the CPU can read in $A000–$FFFF in this configuration
    /// (the start-up configuration: 8192, at $A000).
    ///
    /// ```ignore
    /// assert_eq!(mem::Config::Io.high_ram(), 16384);
    /// ```
    pub const fn high_ram(self) -> u16 {
        let mut n = 0;
        if matches!(self.a000(), Area::Ram) {
            n += 8192;
        }
        if matches!(self.d000(), Area::Ram) {
            n += 4096;
        }
        if matches!(self.e000(), Area::Ram) {
            n += 8192;
        }
        n
    }
}

/// What the processor sees now: bits 0–2 of the processor's port at `$01`, as a
/// [`Config`].
///
/// ```ignore
/// assert_eq!(mem::current(), mem::Config::IoKernal); // when a program starts
/// ```
#[inline]
pub fn current() -> Config {
    Config::from_bits(cpu::port().bits())
}

/// Switches to `c`, without any precautions (keeps the cassette bits of `$01`).
/// [`with`] and [`prepare!`](macro@prepare) do the same safely: use those.
///
/// # Safety
/// The running code, its data and stacks, and every interrupt handler that
/// can run (and its vector) must stay visible.
///
/// ```ignore
/// mem::without_irqs(|| unsafe {
///     mem::switch(mem::Config::AllRam);
///     // ... the RAM under the chips ...
///     mem::switch(mem::Config::IoKernal);
/// });
/// ```
#[inline]
pub unsafe fn switch(c: Config) {
    let p = cpu::port().bits();
    // SAFETY: the caller's promise.
    unsafe { cpu::set_port(CpuPort::from_bits_retain((p & !7) | c.bits())) }
}

/// Points the CPU's NMI and IRQ vectors in the RAM under the KERNAL
/// ($FFFA/$FFFE) at the acknowledge-and-return handlers. Writes reach that
/// RAM in every configuration.
fn install_ram_vectors() {
    let nmi = c64_mem_nmi_stub as *const () as usize as u16;
    let irq = c64_mem_irq_stub as *const () as usize as u16;
    // SAFETY: $FFFA-$FFFF of RAM, reserved for these vectors (see the crate docs).
    unsafe {
        let v = 0xFFFA as *mut u8;
        core::ptr::write_volatile(v, nmi as u8);
        core::ptr::write_volatile(v.add(1), (nmi >> 8) as u8);
        core::ptr::write_volatile(v.add(4), irq as u8);
        core::ptr::write_volatile(v.add(5), (irq >> 8) as u8);
    }
}

/// The first address after your program and its `static` variables. From here to
/// the stack, memory is free: [`claim`] gives it out from here upwards, [`free_low`] tells
/// how much is left.
///
/// The linker knows it when it builds the program (llvm-mos calls it `__heap_start`); no
/// counting happens while the program runs.
///
/// ```ignore
/// println!("The program ends at ${:04X}", mem::program_end());
/// ```
#[inline]
pub fn program_end() -> u16 {
    // Only the symbol's address is used.
    core::ptr::addr_of!(__heap_start) as u16
}

/// Configurations with BASIC ROM hide $A000–$BFFF: the program must end below.
fn check_basic(c: Config) {
    if c.a000() == Area::BasicRom {
        let end = program_end();
        assert!(end <= 0xA000, "c64_mem: the program is too big to switch BASIC in: BASIC's ROM would cover it from $A000 on");
    }
}

/// Runs `f` while the processor sees configuration `c`, then switches back. For
/// reading something that is usually hidden, such as the RAM under the chips.
///
/// Inside `f`, use only what `c` shows: without [`Area::Io`], writing to the VIC or
/// the colour RAM writes into ordinary memory, and nothing appears on the screen.
/// Keep `f` short: interrupts wait until it is done.
///
/// Panics if `c` shows BASIC and the program is so big that it reaches into
/// BASIC's area (from `$A000` on).
///
/// ```ignore
/// // The first byte of the RAM under the chips.
/// let first = mem::with(mem::Config::AllRam, || unsafe { core::ptr::read_volatile(0xD000 as *const u8) });
/// ```
///
/// For experts: IRQs are blocked, NMIs can't be. If this call switches the KERNAL
/// out, they go to a handler that acknowledges CIA 2 and returns. If the KERNAL was
/// out before, the vectors at $FFFA–$FFFF stay as they are (a handler of the
/// program's own must then cope with I/O switched out).
///
/// See also [`ram_read`], [`ram_write`], [`ram_copy_in`] and [`ram_copy_out`], which use
/// it for you.
// Not inlined: in a function of `under_kernal!` this would hide itself. The work before and after `f` is in two
// functions of its own, not in each copy of this one (one per `f`): 104 bytes less in the acceptance shop (Rust 1.100).
#[inline(never)]
pub fn with<R>(c: Config, f: impl FnOnce() -> R) -> R {
    let (p, before) = enter(c);
    let r = f();
    leave(p, before);
    r
}

/// The beginning of [`with`]: gives the status register and the configuration before.
#[inline(never)]
fn enter(c: Config) -> (u8, Config) {
    check_basic(c);
    // SAFETY: assembly; returns the status register and sets I.
    let p = unsafe { c64_mem_irq_disable() };
    let before = current();
    if c.e000() == Area::Ram && before.e000() != Area::Ram {
        install_ram_vectors();
    }
    // SAFETY: see above; no IRQ can run, the NMI vector is valid.
    unsafe { switch(c) };
    (p, before)
}

/// The end of [`with`].
#[inline(never)]
fn leave(p: u8, before: Config) {
    // SAFETY: as in `enter`: the configuration of before, with I still set.
    unsafe { switch(before) };
    // SAFETY: assembly; I as before.
    unsafe { c64_mem_irq_restore(p) };
}

/// Runs `f` without being interrupted.
///
/// Needed when the main program and an interrupt handler share a value of more
/// than one byte: the processor reads it in two steps, and the handler could change
/// it in between. Put the value into a [`zero_page!`] variable.
///
/// Interrupts that come meanwhile wait and aren't lost; keep `f` short. The crate
/// `c64-irq` has the same function as `irq::critical`.
///
/// ```ignore
/// zero_page! {
///     static SCORE: u16 = 0; // also changed by an interrupt handler
/// }
/// let score = mem::without_irqs(|| SCORE.get());
/// ```
///
/// For experts: blocks IRQs and restores the flag as it was, so calls can be nested.
/// NMIs still come. Ordinary accesses to a `static` may be moved out of `f` by the
/// compiler (rust-mos can't compile a `compiler_fence`, still not 1.100.1-mos.5); those of [`ZeroPage`]
/// are volatile and stay.
#[inline]
pub fn without_irqs<R>(f: impl FnOnce() -> R) -> R {
    // SAFETY: assembly; returns the status register and sets I.
    let p = unsafe { c64_mem_irq_disable() };
    let r = f();
    // SAFETY: assembly; I as before.
    unsafe { c64_mem_irq_restore(p) };
    r
}

/// The configuration the program had before [`prepare()`] (0 = not prepared).
static mut BEFORE: u8 = 0;

/// Switches to `c` for the rest of the program: what [`prepare!`](macro@prepare)
/// does before your program starts. Use the macro; this is for programs that decide
/// while they run.
///
/// Without the KERNAL, CIA 1's interrupts are switched off and the IRQ and NMI
/// vectors at $FFFA–$FFFF point to handlers that acknowledge and return. Panics if
/// `c` shows BASIC and the program reaches into its area.
///
/// ```ignore
/// mem::prepare(mem::Config::Io);
/// ```
pub fn prepare(c: Config) {
    check_basic(c);
    // SAFETY: single-threaded; only prepare/finish use it.
    unsafe { BEFORE = 0x80 | current().bits() };
    let p = unsafe { c64_mem_irq_disable() };
    if c.e000() == Area::Ram {
        install_ram_vectors();
        CIA1.disable_interrupts(CiaInterrupts::all());
        let _ = CIA1.interrupts();
        vic::acknowledge(Interrupts::all());
    }
    // SAFETY: the program is visible (check_basic), the IRQ/NMI vectors are
    // valid in the new configuration, IRQs are blocked while switching.
    unsafe { switch(c) };
    unsafe { c64_mem_irq_restore(p) };
}

/// Undoes [`prepare()`]: switches back to the configuration from before it, and if that
/// one has the KERNAL, switches the KERNAL's 60 Hz interrupt (CIA 1's timer A) on again.
/// After [`prepare!`](macro@prepare) this happens by itself when the program ends.
/// Without a [`prepare()`] before, it does nothing.
///
/// ```ignore
/// mem::finish();
/// ```
pub fn finish() {
    // SAFETY: single-threaded.
    let b = unsafe { BEFORE };
    if b == 0 {
        return;
    }
    let before = Config::from_bits(b);
    let p = unsafe { c64_mem_irq_disable() };
    let kernal_was_out = current().e000() == Area::Ram;
    // SAFETY: back to the configuration the program started in.
    unsafe { switch(before) };
    if kernal_was_out && before.e000() == Area::KernalRom {
        let _ = CIA1.interrupts();
        CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    }
    unsafe { BEFORE = 0 };
    unsafe { c64_mem_irq_restore(p) };
}

/// Chooses the memory configuration for the whole program. Write it once, outside
/// of any function.
///
/// ```ignore
/// #![no_std]
/// #![no_main]
/// use c64::prelude::*;
///
/// mem::prepare!(mem::Config::Io); // no KERNAL: 8 KB more memory at $E000
/// c64::main!(start);
///
/// fn start() {
///     let more = mem::claim_under_kernal().into_slice(0);
///     println!("{} bytes more", more.len());
/// }
/// ```
///
/// When the program ends, the KERNAL comes back by itself. Without this line a
/// program runs in [`Config::IoKernal`]. [`Config::Io`] is the usual choice: what you give
/// up and what you get is on the crate's page, "8 KB more: without the KERNAL".
///
/// With a configuration that shows BASIC, a program that reaches `$A000` panics before
/// `start` begins: BASIC's ROM would cover it ([`prepare()`]).
///
/// For experts: it runs [`prepare()`] before `main` (llvm-mos `.init_array`) and
/// [`finish`] after it (`.fini_array`).
#[macro_export]
macro_rules! prepare {
    ($cfg:expr) => {
        const _: () = {
            unsafe extern "C" {
                fn __do_init_array();
                fn __do_fini_array();
            }
            extern "C" fn c64_mem_prepare() {
                $crate::prepare($cfg)
            }
            extern "C" fn c64_mem_finish() {
                $crate::finish()
            }
            #[used]
            #[unsafe(link_section = ".init_array.100")]
            static PREPARE: extern "C" fn() = c64_mem_prepare;
            #[used]
            #[unsafe(link_section = ".fini_array.100")]
            static FINISH: extern "C" fn() = c64_mem_finish;
            // Link the C runtime's callers of the two arrays.
            #[used]
            static CALLERS: [unsafe extern "C" fn(); 2] = [__do_init_array, __do_fini_array];
        };
    };
}

/// A part of the memory: where it starts and how long it is. [`Block::region`] tells
/// where a claimed block is; [`RAM_UNDER_BASIC`], [`RAM_UNDER_IO`] and
/// [`RAM_UNDER_KERNAL`] are regions, too.
///
/// ```ignore
/// let mine = mem::claim(256).region();
/// println!("{} bytes from ${:04X} on", mine.len, mine.start);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    /// The first address.
    pub start: u16,
    /// How many bytes.
    pub len: u16,
}

/// Called when the program ends, before BASIC comes back.
static EXIT_HOOK: ZeroPage<Option<fn()>> = ZeroPage::new(None);

/// For `c64-irq`: what to do when a program with `c64::main!` ends.
#[doc(hidden)]
pub fn set_exit_hook(f: fn()) {
    EXIT_HOOK.set(Some(f));
}

/// For `c64::main!`.
#[doc(hidden)]
pub fn run_exit_hook() {
    if let Some(f) = EXIT_HOOK.get() {
        f();
    }
}

/// Catches the mistake of writing over the program, its stack or the variables
/// of compiler and processor.
#[doc(hidden)]
pub fn check_target(start: u16, len: u16) {
    let last = start.saturating_add(len.max(1) - 1);
    let hits_program = last >= 0x0801 && start < program_end();
    let hits_stack = last >= arena::stack_pointer() && start < stack_top();
    let high_end = high::rest().start;
    let hits_high = high_end > 0xE000 && last >= 0xE000 && start < high_end;
    assert!(
        start >= 0x0200 && !hits_program && !hits_stack && !hits_high,
        "c64_mem: writing there would destroy the program itself. Free memory begins at mem::program_end(); mem::claim() gives you some"
    );
}

impl Region {
    /// The first address after the region, as a `u32`: a region that ends with the last
    /// address, $FFFF, gives $10000, which a `u16` can't hold.
    ///
    /// ```ignore
    /// assert_eq!(mem::RAM_UNDER_BASIC.end(), 0xC000);
    /// ```
    pub const fn end(self) -> u32 {
        self.start as u32 + self.len as u32
    }
}

/// RAM under the BASIC ROM. In every configuration but those with BASIC it
/// is plain RAM (and the program may already use it).
///
/// ```ignore
/// let r = mem::RAM_UNDER_BASIC;
/// println!("${:04X}: {} bytes", r.start, r.len); // $A000: 8192 bytes
/// ```
pub const RAM_UNDER_BASIC: Region = Region { start: 0xA000, len: 0x2000 };
/// RAM under I/O and character ROM: reading and writing need [`Config::AllRam`]
/// (use [`ram_read`] / [`ram_write`] or [`with`]).
///
/// ```ignore
/// // 4 KB that few programs use: a good place for a level you need later.
/// static LEVEL: [u8; 100] = [1; 100];
/// mem::ram_copy_in(mem::RAM_UNDER_IO.start, &LEVEL);
///
/// let mut level = [0; 100];
/// mem::ram_copy_out(mem::RAM_UNDER_IO.start, &mut level);
/// ```
pub const RAM_UNDER_IO: Region = Region { start: 0xD000, len: 0x1000 };
/// RAM under the KERNAL, without the 6 vector bytes $FFFA–$FFFF. Plain RAM
/// in [`Config::Io`]; otherwise writable, readable with [`ram_read`]. It begins with what
/// you put into [`under_kernal!`].
///
/// ```ignore
/// let r = mem::RAM_UNDER_KERNAL;
/// mem::ram_write(r.start, 7);
/// assert_eq!(mem::ram_read(r.start), 7);
/// ```
pub const RAM_UNDER_KERNAL: Region = Region { start: 0xE000, len: 0x1FFA };

/// Reads one byte of memory, also where a ROM or the chips hide it.
///
/// Where the processor sees RAM at `addr` anyway, it is an ordinary read. Where a ROM or
/// the chips are in the way, it switches to [`Config::AllRam`] for that one read
/// ([`with`]: interrupts wait for that moment). For many bytes take [`ram_copy_out`].
///
/// ```ignore
/// let b = mem::ram_read(0xE000); // the RAM under the KERNAL, not the KERNAL
/// ```
pub fn ram_read(addr: u16) -> u8 {
    // SAFETY: plain memory read.
    let read = || unsafe { core::ptr::read_volatile(addr as *const u8) };
    let c = current();
    let covered = match addr {
        0xA000..=0xBFFF => c.a000() != Area::Ram,
        0xD000..=0xDFFF => c.d000() != Area::Ram,
        0xE000..=0xFFFF => c.e000() != Area::Ram,
        _ => false,
    };
    if covered { with(Config::AllRam, read) } else { read() }
}

/// Writes one byte of memory, also under a ROM or the chips.
///
/// A write under a ROM reaches the RAM anyway. Only at `$D000`–`$DFFF` with the chips
/// visible does it switch to [`Config::AllRam`] for that one write ([`with`]), so the byte
/// goes into the RAM, not into a register. For many bytes take [`ram_copy_in`].
///
/// Panics if the address belongs to the program itself (also what
/// [`under_kernal!`](macro@crate::under_kernal) put there), its stack, or the first 512
/// bytes of memory (the processor's and the compiler's own).
///
/// ```ignore
/// mem::ram_write(0xD000, 0x42); // the RAM under the VIC, not the VIC
/// ```
pub fn ram_write(addr: u16, v: u8) {
    check_target(addr, 1);
    // SAFETY: plain memory write; the caller chose the address.
    let write = || unsafe { core::ptr::write_volatile(addr as *mut u8, v) };
    if (0xD000..=0xDFFF).contains(&addr) && current().d000() == Area::Io { with(Config::AllRam, write) } else { write() }
}

/// Copies memory from address `src` into `dst`, also from under a ROM or the
/// chips.
///
/// It switches to [`Config::AllRam`] while it copies ([`with`]): what it reads is always
/// the RAM, also at `$A000`, `$D000` and `$E000`. Fast (assembly, 16 cycles per byte, 19
/// in a last part of less than 256 bytes), but interrupts wait meanwhile: 1 KB takes
/// most of a picture. Panics if it would run past the last address, $FFFF.
///
/// ```ignore
/// let mut buf = [0u8; 100];
/// mem::ram_copy_out(0xE000, &mut buf);
/// ```
pub fn ram_copy_out(src: u16, dst: &mut [u8]) {
    assert!(src as u32 + dst.len() as u32 <= 0x1_0000, "mem::ram_copy_out: that runs past the last address, $FFFF");
    // SAFETY: reads RAM inside the 64 KB into the caller's slice.
    with(Config::AllRam, || unsafe { c64_mem_copy(dst.as_mut_ptr(), src as *const u8, dst.len() as u16) })
}

/// Copies `src` into memory at address `dst`, also under a ROM or the chips: for a
/// picture or a character set that has to be at a certain address.
///
/// It switches to [`Config::AllRam`] while it copies ([`with`]): what it writes always
/// goes into the RAM, also at `$D000`–`$DFFF`, where it doesn't reach the chips. Fast
/// (assembly, 16 cycles per byte, 19 in a last part of less than 256 bytes), but
/// interrupts wait meanwhile: 1 KB takes most of a picture.
///
/// Panics if it would run past the last address, $FFFF, or write over the program
/// itself, its stack or the first 512 bytes of memory.
///
/// ```ignore
/// static TABLE: [u8; 4] = [1, 2, 3, 4];
/// mem::ram_copy_in(0xD000, &TABLE);
/// ```
pub fn ram_copy_in(dst: u16, src: &[u8]) {
    assert!(dst as u32 + src.len() as u32 <= 0x1_0000, "mem::ram_copy_in: that runs past the last address, $FFFF");
    if src.is_empty() {
        return;
    }
    check_target(dst, src.len() as u16);
    // SAFETY: writes inside the 64 KB; the caller chose the address.
    with(Config::AllRam, || unsafe { c64_mem_copy(dst as *mut u8, src.as_ptr(), src.len() as u16) })
}

/// Copies `len` bytes from `src` down to `dst`, with the memory as it is now. For the
/// `c64` crate's scrolling: 16 to 19 cycles per byte.
///
/// # Safety
/// `dst` is below `src` or the ranges don't overlap; `dst` is the caller's.
#[doc(hidden)]
pub unsafe fn copy_down(dst: u16, src: u16, len: u16) {
    // SAFETY: the caller's promise; the copy goes upwards.
    unsafe { c64_mem_copy(dst as *mut u8, src as *const u8, len) }
}

/// How much memory is free for this program in configuration `c`, with the part the
/// stack needs, and without looking at what was claimed. [`free_low`] tells how much
/// you can still claim now.
///
/// (From the program's end to the stack's top ([`stack_top`], usually $D000), and the RAM under the KERNAL if it is out. With
/// BASIC in, $A000–$BFFF doesn't count; a program that reaches into it doesn't fit
/// there at all, and its free memory is counted as without BASIC.)
///
/// ```ignore
/// println!("{} bytes without the KERNAL", mem::free_ram(mem::Config::Io));
/// ```
pub fn free_ram(c: Config) -> u16 {
    let end = program_end();
    let mut n = stack_top() - end;
    if c.a000() == Area::BasicRom && end < 0xA000 {
        n -= 0x2000;
    }
    if c.e000() == Area::Ram {
        n += high::rest().len;
    }
    n
}

/// Prints the memory map of this program in configuration `c`: what is where, and
/// what is free. `w` is where to print, usually `screen::Screen` of the crate `c64`.
/// An error comes only from `w`.
///
/// A line for each part: the program, the free memory up to the stack, what the chips
/// or a ROM cover, the RAM under the KERNAL (and what [`under_kernal!`] put there), and
/// the total of [`free_ram`]. It doesn't show what [`claim`] has given out: ask
/// [`free_low`] for that.
///
/// ```ignore
/// mem::report(mem::current(), &mut screen::Screen).unwrap();
/// ```
pub fn report(c: Config, w: &mut impl fmt::Write) -> fmt::Result {
    let (end, top) = (program_end(), stack_top());
    writeln!(w, "memory: $01 bits {} ({:?}): $A000 {:?}, $D000 {:?}, $E000 {:?}", c.bits(), c, c.a000(), c.d000(), c.e000())?;
    writeln!(w, "  $0801-${:04X} program, {} bytes", end - 1, end - 0x0801)?;
    if c.a000() == Area::BasicRom {
        if end > 0xA000 {
            writeln!(w, "  the program reaches ${:04X}: BASIC ROM would cover it, this configuration doesn't fit", end - 1)?;
        } else {
            writeln!(w, "  ${:04X}-$9FFF free, {} bytes", end, 0xA000 - end)?;
        }
        writeln!(w, "  $A000-$BFFF BASIC ROM")?;
        if top > 0xC000 {
            writeln!(w, "  $C000-${:04X} free (soft stack from its end down)", top - 1)?;
        }
    } else {
        writeln!(w, "  ${:04X}-${:04X} free, {} bytes (soft stack from its end down)", end, top - 1, top - end)?;
    }
    if top < 0xD000 {
        writeln!(w, "  ${top:04X}-$CFFF kept free: c64::main!(.., stack_top)")?;
    }
    writeln!(w, "  $D000-$DFFF {:?} (RAM below: 4096 bytes through ram_read/ram_write)", c.d000())?;
    match c.e000() {
        Area::Ram => {
            let rest = high::rest();
            if rest.start > 0xE000 {
                writeln!(w, "  $E000-${:04X} program (under_kernal!), {} bytes", rest.start - 1, rest.start - 0xE000)?;
            }
            writeln!(w, "  ${:04X}-$FFF9 free, {} bytes; $FFFA-$FFFF IRQ/NMI vectors", rest.start, rest.len)?
        }
        a => writeln!(w, "  $E000-$FFFF {:?}", a)?,
    }
    writeln!(w, "  free in total: {} bytes", free_ram(c))
}
