//! COM1 (16550 UART at I/O port 0x3F8): kernel log and test channel.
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

fn write_byte(b: u8) {
    // SAFETY: only reached when init() found a UART at COM1.
    unsafe {
        // Bounded wait: a wedged UART must not hang the kernel.
        for _ in 0..100_000 {
            if inb(LSR) & LSR_THR_EMPTY != 0 {
                break;
            }
            core::hint::spin_loop();
        }
        outb(DATA, b);
    }
}

pub struct Serial;

impl fmt::Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if !PRESENT.load(Ordering::Relaxed) {
            return Ok(());
        }
        for b in s.bytes() {
            if b == b'\n' {
                write_byte(b'\r');
            }
            write_byte(b);
        }
        Ok(())
    }
}

/// Serialises log output across CPUs (a whole `kprint!` call is atomic).
static LOCK: spin::Mutex<()> = spin::Mutex::new(());

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    use fmt::Write;
    crate::memory::critical(|| {
        let _g = LOCK.lock();
        let _ = Serial.write_fmt(args);
        // Debug mode on real hardware: mirror to the screen (no-op unless enabled).
        crate::console::write_fmt(args);
    })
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
