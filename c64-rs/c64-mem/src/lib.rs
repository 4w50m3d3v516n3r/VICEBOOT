//! C64 memory configurations: what the CPU sees at $A000, $D000 and $E000
//! (CPU port `$01`, bits 0–2), switched safely, and a preparation step that
//! sets a program's configuration before `main`.
//!
//! A c64-rs program starts in [`Config::IoKernal`]: the llvm-mos start-up
//! has already switched BASIC out, so $0801–$CFFF is RAM for the program
//! (about 50 KB). Switching the KERNAL out as well frees 8 KB more at
//! $E000; switching I/O out frees the 4 KB under it.
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//! // Before main: BASIC and KERNAL out, I/O in. RAM at $A000-$BFFF and $E000-$FFF9.
//! c64_mem::prepare!(c64_mem::Config::Io);
//! ```
//!
//! ```ignore
//! // For a moment: all RAM, e.g. to read the RAM under the I/O area.
//! let b = c64_mem::with(Config::AllRam, || unsafe { core::ptr::read_volatile(0xD000 as *const u8) });
//! ```
//!
//! Without the KERNAL there are no KERNAL calls, no keyboard scan and no
//! jiffy clock: the preparation step switches CIA 1's interrupts off and
//! points the CPU's IRQ and NMI vectors (RAM at $FFFA–$FFFF, reserved) at
//! small handlers that only acknowledge and return. Raster interrupts of your
//! own come with `c64-irq`.
//!
//! Using the memory (nothing is linked in unless the program uses it):
//! - [`Block`]: exclusive blocks of free RAM ([`claim`], [`claim_under_kernal`]);
//! - [`Arena`]: a bump allocator in a block, also for aligned screens,
//!   character sets and sprites; [`Heap`]: a small heap for the `alloc` crate;
//! - [`zero_page!`]: variables in the zero page, placed by the linker;
//! - [`VideoLayout`]: VIC bank, screen and character set from absolute
//!   addresses, checked at compile time.

#![no_std]

mod arena;
mod heap;
mod video;
mod zp;

pub use arena::{Arena, Block, STACK_RESERVE, claim, claim_under_kernal, free_low, paint_stack, stack_used};
pub use heap::Heap;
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

/// What the CPU sees in one of the switchable areas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    Ram,
    BasicRom,
    KernalRom,
    Io,
    CharRom,
}

/// A memory configuration: the value of `$01` bits 0–2 (LORAM, HIRAM,
/// CHAREN). Writes always go to RAM, except to I/O where I/O is visible.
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
    pub const ALL: [Config; 7] = [Config::BasicIoKernal, Config::IoKernal, Config::Io, Config::AllRam, Config::BasicCharKernal, Config::CharKernal, Config::Char];

    /// The configuration for `$01` bits 0–2 (higher bits ignored).
    ///
    /// ```ignore
    /// assert_eq!(Config::from_bits(0x35), Config::Io);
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
    /// assert_eq!(Config::Io.bits(), 5);
    /// ```
    pub const fn bits(self) -> u8 {
        self as u8
    }

    /// What the CPU sees at $A000–$BFFF.
    ///
    /// ```ignore
    /// assert_eq!(Config::IoKernal.a000(), Area::Ram);
    /// ```
    pub const fn a000(self) -> Area {
        if self as u8 & 3 == 3 { Area::BasicRom } else { Area::Ram }
    }

    /// What the CPU sees at $D000–$DFFF.
    ///
    /// ```ignore
    /// assert_eq!(Config::Io.d000(), Area::Io);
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
    /// assert_eq!(Config::Io.e000(), Area::Ram);
    /// ```
    pub const fn e000(self) -> Area {
        if self as u8 & 2 != 0 { Area::KernalRom } else { Area::Ram }
    }

    /// Bytes of RAM the CPU can read in $A000–$FFFF in this configuration
    /// (the start-up configuration: 8192, at $A000).
    ///
    /// ```ignore
    /// assert_eq!(Config::Io.high_ram(), 16384);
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

/// The current configuration.
///
/// ```ignore
/// assert_eq!(c64_mem::current(), Config::IoKernal); // at start-up
/// ```
#[inline]
pub fn current() -> Config {
    Config::from_bits(cpu::port().bits())
}

/// Switches to `c` (keeps the cassette bits of `$01`).
///
/// # Safety
/// The running code, its data and stacks, and every interrupt handler that
/// can run (and its vector) must stay visible. Prefer [`with`] or
/// [`prepare!`].
///
/// ```ignore
/// unsafe { c64_mem::switch(Config::Io) };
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
    let nmi = c64_mem_nmi_stub as usize as u16;
    let irq = c64_mem_irq_stub as usize as u16;
    // SAFETY: $FFFA-$FFFF of RAM, reserved for these vectors (see the crate docs).
    unsafe {
        let v = 0xFFFA as *mut u8;
        core::ptr::write_volatile(v, nmi as u8);
        core::ptr::write_volatile(v.add(1), (nmi >> 8) as u8);
        core::ptr::write_volatile(v.add(4), irq as u8);
        core::ptr::write_volatile(v.add(5), (irq >> 8) as u8);
    }
}

/// The first address after the program's code and data.
///
/// ```ignore
/// let end = c64_mem::program_end();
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
        assert!(end <= 0xA000, "{:?}: BASIC ROM would cover the program (it ends at ${:04x})", c, end);
    }
}

/// Runs `f` in configuration `c`, with IRQs blocked, and switches back.
/// NMIs can't be blocked: if this call switches the KERNAL out, they go to
/// a handler that acknowledges CIA 2 and returns. If the KERNAL was out
/// before, the vectors at $FFFA–$FFFF stay as they are (a handler of the
/// program's own must then cope with I/O switched out).
///
/// The program, its stacks and data stay visible in every configuration
/// (it lives in $0801–$CFFF) except those with BASIC ROM, which cover
/// $A000–$BFFF: for them `with` checks that the program ends below $A000
/// and panics otherwise. Inside `f`, only use what `c` shows: without I/O
/// the VIC, SID, CIAs and colour RAM are RAM (and the test log, which uses
/// CIA 2, is lost).
///
/// ```ignore
/// let first = c64_mem::with(Config::BasicIoKernal, || unsafe { core::ptr::read_volatile(0xA000 as *const u8) });
/// ```
pub fn with<R>(c: Config, f: impl FnOnce() -> R) -> R {
    check_basic(c);
    // SAFETY: assembly; returns the status register and sets I.
    let p = unsafe { c64_mem_irq_disable() };
    let before = current();
    if c.e000() == Area::Ram && before.e000() != Area::Ram {
        install_ram_vectors();
    }
    // SAFETY: see above; no IRQ can run, the NMI vector is valid.
    unsafe { switch(c) };
    let r = f();
    unsafe { switch(before) };
    // SAFETY: assembly; I as before.
    unsafe { c64_mem_irq_restore(p) };
    r
}

/// Runs `f` with IRQs blocked and restores the interrupt flag as it was, so
/// calls can be nested. NMIs still come.
///
/// Read and write what handlers share as volatile ([`ZeroPage`] does): the
/// compiler may move ordinary accesses to a `static` out of `f`
/// (rust-mos 1.87 can't compile a `compiler_fence`).
///
/// ```ignore
/// let t = c64_mem::without_irqs(|| SHARED.get());
/// ```
#[inline]
pub fn without_irqs<R>(f: impl FnOnce() -> R) -> R {
    // SAFETY: assembly; returns the status register and sets I.
    let p = unsafe { c64_mem_irq_disable() };
    let r = f();
    // SAFETY: assembly; I as before.
    unsafe { c64_mem_irq_restore(p) };
    r
}

/// The configuration the program had before [`prepare`] (0 = not prepared).
static mut BEFORE: u8 = 0;

/// The preparation step: switches to `c` for the rest of the program. Use
/// it through [`prepare!`], which runs it before `main` and [`finish`] after
/// it. Without the KERNAL (`c.e000()` is RAM): CIA 1's interrupts off, the
/// IRQ/NMI vectors at $FFFA–$FFFF point to acknowledge-and-return handlers.
/// Configurations with BASIC ROM panic if the program reaches $A000.
///
/// ```ignore
/// c64_mem::prepare(Config::Io); // at the start of main, if not using prepare!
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

/// Undoes [`prepare`]: back to the configuration before it, KERNAL
/// interrupt (CIA 1 timer A) on again, so returning to BASIC works.
/// [`prepare!`] runs it after `main` returns.
///
/// ```ignore
/// c64_mem::finish();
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

/// The preparation step: the program runs in configuration `$cfg` from
/// before `main` (llvm-mos `.init_array`) until after it (`.fini_array`,
/// back to the start-up configuration on return to BASIC).
///
/// ```ignore
/// c64_mem::prepare!(c64_mem::Config::Io);
/// ```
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

/// A block of RAM.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    pub start: u16,
    pub len: u16,
}

impl Region {
    /// The first address after the region.
    ///
    /// ```ignore
    /// assert_eq!(RAM_UNDER_BASIC.end(), 0xC000);
    /// ```
    pub const fn end(self) -> u32 {
        self.start as u32 + self.len as u32
    }
}

/// RAM under the BASIC ROM. In every configuration but those with BASIC it
/// is plain RAM (and the program may already use it).
pub const RAM_UNDER_BASIC: Region = Region { start: 0xA000, len: 0x2000 };
/// RAM under I/O and character ROM: reading and writing need [`Config::AllRam`]
/// (use [`ram_read`] / [`ram_write`] or [`with`]).
pub const RAM_UNDER_IO: Region = Region { start: 0xD000, len: 0x1000 };
/// RAM under the KERNAL, without the 6 vector bytes $FFFA–$FFFF. Plain RAM
/// in [`Config::Io`]; otherwise writable, readable with [`ram_read`].
pub const RAM_UNDER_KERNAL: Region = Region { start: 0xE000, len: 0x1FFA };

/// Reads the RAM byte at `addr`, whatever ROM or I/O covers it.
///
/// ```ignore
/// let b = c64_mem::ram_read(0xE000); // the RAM under the KERNAL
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

/// Writes the RAM byte at `addr`, also under I/O (writes under ROM reach the
/// RAM anyway).
///
/// ```ignore
/// c64_mem::ram_write(0xD000, 0x42); // RAM under the VIC, not the VIC
/// ```
pub fn ram_write(addr: u16, v: u8) {
    // SAFETY: plain memory write; the caller chose the address.
    let write = || unsafe { core::ptr::write_volatile(addr as *mut u8, v) };
    if (0xD000..=0xDFFF).contains(&addr) && current().d000() == Area::Io { with(Config::AllRam, write) } else { write() }
}

/// Copies RAM from `src` (under ROM or I/O or not) into `dst`, in one
/// switch to [`Config::AllRam`] with IRQs blocked. Assembly, 16
/// cycles per byte: 1 KB blocks IRQs for most of a PAL frame. Panics if it
/// would run past $FFFF.
///
/// ```ignore
/// let mut buf = [0u8; 256];
/// c64_mem::ram_copy_out(0xE000, &mut buf);
/// ```
pub fn ram_copy_out(src: u16, dst: &mut [u8]) {
    assert!(src as u32 + dst.len() as u32 <= 0x1_0000, "ram_copy_out past $FFFF");
    // SAFETY: reads RAM inside the 64 KB into the caller's slice.
    with(Config::AllRam, || unsafe { c64_mem_copy(dst.as_mut_ptr(), src as *const u8, dst.len() as u16) })
}

/// Copies `src` into RAM at `dst` (under ROM or I/O or not), in one switch
/// to [`Config::AllRam`] with IRQs blocked. Assembly, 16
/// cycles per byte: 1 KB blocks IRQs for most of a PAL frame. Panics if it
/// would run past $FFFF.
///
/// ```ignore
/// c64_mem::ram_copy_in(0xD000, &[1, 2, 3]);
/// ```
pub fn ram_copy_in(dst: u16, src: &[u8]) {
    assert!(dst as u32 + src.len() as u32 <= 0x1_0000, "ram_copy_in past $FFFF");
    // SAFETY: writes inside the 64 KB; the caller chose the address.
    with(Config::AllRam, || unsafe { c64_mem_copy(dst as *mut u8, src.as_ptr(), src.len() as u16) })
}

/// Free RAM in configuration `c`: from the program's end up to the soft
/// stack's top ($D000), and the RAM under the KERNAL if it is out.
/// (The soft stack and any heap share the first region.) With BASIC ROM,
/// $A000–$BFFF doesn't count; a program reaching into it doesn't fit there
/// at all ([`with`] refuses), and its free RAM is counted as without BASIC.
///
/// ```ignore
/// let free = c64_mem::free_ram(Config::Io);
/// ```
pub fn free_ram(c: Config) -> u16 {
    let end = program_end();
    let mut n = 0xD000 - end;
    if c.a000() == Area::BasicRom && end < 0xA000 {
        n -= 0x2000;
    }
    if c.e000() == Area::Ram {
        n += RAM_UNDER_KERNAL.len;
    }
    n
}

/// Writes the memory map of configuration `c` for this program: what lives
/// where and what is free.
///
/// ```ignore
/// c64_mem::report(Config::Io, &mut c64_test::Log);
/// ```
pub fn report(c: Config, w: &mut impl fmt::Write) -> fmt::Result {
    let end = program_end();
    writeln!(w, "memory: $01 bits {} ({:?}): $A000 {:?}, $D000 {:?}, $E000 {:?}", c.bits(), c, c.a000(), c.d000(), c.e000())?;
    writeln!(w, "  $0801-${:04X} program, {} bytes", end - 1, end - 0x0801)?;
    if c.a000() == Area::BasicRom {
        if end > 0xA000 {
            writeln!(w, "  the program reaches ${:04X}: BASIC ROM would cover it, this configuration doesn't fit", end - 1)?;
        } else {
            writeln!(w, "  ${:04X}-$9FFF free, {} bytes", end, 0xA000 - end)?;
        }
        writeln!(w, "  $A000-$BFFF BASIC ROM")?;
        writeln!(w, "  $C000-$CFFF free, 4096 bytes (soft stack from $CFFF down)")?;
    } else {
        writeln!(w, "  ${:04X}-$CFFF free, {} bytes (soft stack from $CFFF down)", end, 0xD000 - end)?;
    }
    writeln!(w, "  $D000-$DFFF {:?} (RAM below: 4096 bytes through ram_read/ram_write)", c.d000())?;
    match c.e000() {
        Area::Ram => writeln!(w, "  $E000-$FFF9 free, 8186 bytes; $FFFA-$FFFF IRQ/NMI vectors")?,
        a => writeln!(w, "  $E000-$FFFF {:?}", a)?,
    }
    writeln!(w, "  free in total: {} bytes", free_ram(c))
}
