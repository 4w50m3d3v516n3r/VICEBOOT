//! COM1 (16550 UART at I/O port 0x3F8): kernel log and test channel.
//!
//! Output goes into a 64 KiB ring first and the UART is fed from it whenever
//! its FIFO is empty (on every print and on every timer tick), so printing
//! doesn't stall the caller for the line's transmit time (VICE's log at
//! 115200 baud cost it a second of emulation, Phase 9). Only a full ring
//! waits. Before QEMU exits and on the panic path the ring is flushed.
//!
//! Real PCs often have no UART at all. Then the scratch register reads back
//! as 0xFF instead of what we wrote, `init` sees that, and every write becomes a
//! no-op, so there is no busy-wait on a port that never becomes ready.

use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::port::{inb, outb};

const COM1: u16 = 0x3F8;
const DATA: u16 = COM1;
const IER: u16 = COM1 + 1;
const FCR: u16 = COM1 + 2;
const LCR: u16 = COM1 + 3;
const MCR: u16 = COM1 + 4;
const LSR: u16 = COM1 + 5;
const SCRATCH: u16 = COM1 + 7;

const LSR_THR_EMPTY: u8 = 1 << 5;

static PRESENT: AtomicBool = AtomicBool::new(false);

/// Program 115200 baud, 8N1, FIFOs on. Returns whether a UART answered.
pub fn init() -> bool {
    // SAFETY: COM1 ports are standard PC I/O ports; writing them has no
    // effect beyond the UART (or nothing, if none is present).
    unsafe {
        outb(SCRATCH, 0xA5);
        if inb(SCRATCH) != 0xA5 {
            return false;
        }
        outb(IER, 0x00); // no interrupts (polling)
        outb(LCR, 0x80); // DLAB on
        outb(DATA, 0x01); // divisor low: 115200 / 1
        outb(IER, 0x00); // divisor high
        outb(LCR, 0x03); // 8N1, DLAB off
        outb(FCR, 0xC7); // FIFO on, clear, 14-byte threshold
        outb(MCR, 0x03); // DTR + RTS
    }
    PRESENT.store(true, Ordering::Relaxed);
    true
}

/// The UART's transmit FIFO depth (16550A).
const FIFO: usize = 16;
const RING: usize = 64 * 1024;
/// Bound for waiting on the UART: a wedged UART must not hang the kernel.
const MAX_SPINS: u32 = 10_000_000;

struct Ring {
    buf: [u8; RING],
    /// Next byte to send / next free slot (head == tail: empty).
    head: usize,
    tail: usize,
    /// The kernel log text, kept with or without a UART, for the settings
    /// UI's system info and log viewer (ADR 0019): the first `BOOT` bytes
    /// (the boot report, which system info reads) for good, then the newest
    /// `HIST` bytes.
    boot: [u8; BOOT],
    boot_len: usize,
    hist: [u8; HIST],
    hist_pos: usize,
    hist_full: bool,
}

/// Size of the kernel log history: the kept start, the ring of newest text.
const BOOT: usize = 32 * 1024;
const HIST: usize = 64 * 1024;
/// Between the kept start and the ring once text was dropped.
const DROPPED: &[u8] = b"
[... older kernel log lines dropped ...]
";
/// The most `history()` returns.
pub const HISTORY_MAX: usize = BOOT + DROPPED.len() + HIST;

struct History<'a>(&'a mut Ring);

impl fmt::Write for History<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let r = &mut *self.0;
        for b in s.bytes() {
            if r.boot_len < BOOT {
                r.boot[r.boot_len] = b;
                r.boot_len += 1;
                continue;
            }
            r.hist[r.hist_pos] = b;
            r.hist_pos += 1;
            if r.hist_pos == HIST {
                r.hist_pos = 0;
                r.hist_full = true;
            }
        }
        Ok(())
    }
}

/// The kernel log so far: its first 32 KiB (the boot report) and the newest
/// 64 KiB, with a marker between them where text was dropped.
pub fn history() -> alloc::vec::Vec<u8> {
    crate::memory::critical(|| {
        let r = LOCK.lock();
        let start = &r.boot[..r.boot_len];
        if r.hist_full {
            [start, DROPPED, &r.hist[r.hist_pos..], &r.hist[..r.hist_pos]].concat()
        } else {
            [start, &r.hist[..r.hist_pos]].concat()
        }
    })
}

impl Ring {
    fn len(&self) -> usize {
        (self.tail + RING - self.head) % RING
    }

    /// Hands the UART as much as its empty FIFO takes; doesn't wait.
    ///
    /// One `rep outsb` per contiguous piece: a hypervisor can handle string
    /// I/O to a port with one exit for the block instead of one per byte.
    /// (What made serial output cost ~230 µs per byte in the QEMU tests was the
    /// host writing every byte to a file on /mnt/f; xtask now logs to the Linux
    /// filesystem: 7 µs per byte, Phase 9.)
    fn pump(&mut self) {
        // SAFETY: only reached when init() found a UART at COM1.
        unsafe {
            if self.head == self.tail || inb(LSR) & LSR_THR_EMPTY == 0 {
                return;
            }
        }
        let mut room = FIFO;
        while room > 0 && self.head != self.tail {
            let end = if self.tail > self.head { self.tail } else { RING };
            let n = (end - self.head).min(room);
            // SAFETY: `n` bytes from `head` are inside `buf`; the THR was empty, so
            // the 16-byte FIFO takes `room` >= `n` bytes.
            unsafe {
                core::arch::asm!(
                    "rep outsb",
                    in("dx") DATA,
                    inout("rsi") self.buf.as_ptr().add(self.head) => _,
                    inout("rcx") n => _,
                    options(nostack, preserves_flags, readonly)
                );
            }
            self.head = (self.head + n) % RING;
            room -= n;
        }
    }

    /// Sends until at most `keep` bytes are queued, waiting for the UART.
    fn drain_to(&mut self, keep: usize) {
        let mut spins = 0u32;
        while self.len() > keep && spins < MAX_SPINS {
            let before = self.head;
            self.pump();
            if self.head == before {
                spins += 1;
                core::hint::spin_loop();
            } else {
                spins = 0;
            }
        }
        if self.len() > keep {
            // The UART stopped taking bytes: drop what it won't send.
            self.head = (self.tail + RING - keep) % RING;
        }
    }

    fn push(&mut self, b: u8) {
        if self.len() == RING - 1 {
            self.drain_to(RING - 1 - FIFO);
        }
        self.buf[self.tail] = b;
        self.tail = (self.tail + 1) % RING;
    }
}

struct Serial<'a>(&'a mut Ring);

impl fmt::Write for Serial<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                self.0.push(b'\r');
            }
            self.0.push(b);
        }
        Ok(())
    }
}

/// Serialises log output across CPUs (a whole `kprint!` call is atomic) and
/// guards the transmit ring.
static LOCK: spin::mutex::SpinMutex<Ring> = spin::mutex::SpinMutex::new(Ring { buf: [0; RING], head: 0, tail: 0, boot: [0; BOOT], boot_len: 0, hist: [0; HIST], hist_pos: 0, hist_full: false });
/// Set on the panic path: every print is on the wire before it returns.
static SYNC: AtomicBool = AtomicBool::new(false);

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    use fmt::Write;
    crate::memory::critical(|| {
        let mut ring = LOCK.lock();
        let _ = History(&mut ring).write_fmt(args);
        if PRESENT.load(Ordering::Relaxed) {
            let _ = Serial(&mut ring).write_fmt(args);
            if SYNC.load(Ordering::Relaxed) {
                ring.drain_to(0);
            } else {
                ring.pump();
            }
        }
        // Debug mode on real hardware: mirror to the screen (no-op unless enabled).
        crate::console::write_fmt(args);
    })
}

/// Timer tick: keep the UART busy. Skips if another CPU is printing.
pub fn pump() {
    if !PRESENT.load(Ordering::Relaxed) {
        return;
    }
    if let Some(mut ring) = LOCK.try_lock() {
        ring.pump();
    }
}

/// Sends everything queued, waiting for the UART (before QEMU exits, before halting).
pub fn flush() {
    if !PRESENT.load(Ordering::Relaxed) {
        return;
    }
    crate::memory::critical(|| LOCK.lock().drain_to(0));
}


/// Boot watchdog: takes the log lock if it comes free within `wait_ms`;
/// otherwise its holder is taken to be hung and `None` is returned.
fn lock_or_give_up(wait_ms: u64) -> Option<spin::mutex::SpinMutexGuard<'static, Ring>> {
    let end = crate::time::rdtsc() + crate::time::tsc_hz() / 1000 * wait_ms;
    loop {
        if let Some(g) = LOCK.try_lock() {
            return Some(g);
        }
        if crate::time::rdtsc() > end {
            return None;
        }
        core::hint::spin_loop();
    }
}

/// Boot watchdog: print and send at once, without waiting more than
/// `wait_ms` for the log lock (its holder may be hung). Returns whether it
/// printed.
pub fn try_print(args: fmt::Arguments, wait_ms: u64) -> bool {
    use fmt::Write;
    crate::memory::critical(|| {
        let Some(mut ring) = lock_or_give_up(wait_ms) else { return false };
        let _ = History(&mut ring).write_fmt(args);
        if PRESENT.load(Ordering::Relaxed) {
            let _ = Serial(&mut ring).write_fmt(args);
            ring.drain_to(0);
        }
        true
    })
}

/// Boot watchdog: the log history as its parts (boot text, then the ring in
/// order), without allocating. If the lock stays taken for `wait_ms`, the
/// history is read without it: display only, a hung holder changes nothing.
pub fn with_history_nonblocking<R>(wait_ms: u64, f: impl FnOnce(&[&[u8]; 3]) -> R) -> R {
    match lock_or_give_up(wait_ms) {
        Some(g) => f(&g.parts()),
        None => {
            // SAFETY: read-only, for display; the lock holder is hung.
            let r = unsafe { &*LOCK.as_mut_ptr() };
            f(&r.parts())
        }
    }
}

impl Ring {
    fn parts(&self) -> [&[u8]; 3] {
        if self.hist_full {
            [&self.boot[..self.boot_len], &self.hist[self.hist_pos..], &self.hist[..self.hist_pos]]
        } else {
            [&self.boot[..self.boot_len], &self.hist[..self.hist_pos], &[]]
        }
    }
}
/// Panic path only: the other CPUs have been stopped, one of them may have died
/// holding the log lock.
///
/// # Safety
/// No other CPU may be printing.
pub unsafe fn force_unlock() {
    if LOCK.is_locked() {
        // SAFETY: caller guarantees nobody else uses the lock any more.
        unsafe { LOCK.force_unlock() };
    }
    // From now on every print reaches the wire before it returns.
    SYNC.store(true, Ordering::Relaxed);
    flush();
}

/// Print to the kernel log (serial, plus the screen in debug mode).
#[macro_export]
macro_rules! kprint {
    ($($arg:tt)*) => { $crate::serial::_print(format_args!($($arg)*)) };
}

#[macro_export]
macro_rules! kprintln {
    () => { $crate::kprint!("\n") };
    ($($arg:tt)*) => { $crate::kprint!("{}\n", format_args!($($arg)*)) };
}
