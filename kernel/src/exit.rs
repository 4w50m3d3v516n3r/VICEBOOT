//! Ending a run.
//!
//! The harness learns the result in two ways, because VirtualBox has no
//! `isa-debug-exit` device:
//! 1. A result line on serial: `VICEBOOT-RESULT: PASS` / `VICEBOOT-RESULT: FAIL <why>`.
//!    The QEMU and VirtualBox harnesses both parse it.
//! 2. QEMU's `isa-debug-exit` (iobase 0xF4): writing `v` makes QEMU exit with status
//!    `(v << 1) | 1`, so PASS = 0x10 → 33, FAIL = 0x11 → 35. On other machines port
//!    0xF4 is unused, so the write does nothing.
//!
//! A normal boot that passes *holds* (the picture stays up, the harness takes a
//! screenshot and then stops the VM). Test binaries and failures exit right away.

use crate::kprintln;
use crate::port::outl;

const ISA_DEBUG_EXIT: u16 = 0xF4;
const QEMU_PASS: u32 = 0x10;
const QEMU_FAIL: u32 = 0x11;

fn qemu_exit(code: u32) {
    // Everything printed must be on the wire before QEMU goes away.
    crate::serial::flush();
    // SAFETY: port 0xF4 is QEMU's debug-exit device when configured, otherwise unused.
    unsafe { outl(ISA_DEBUG_EXIT, code) };
}

/// Report PASS and keep the machine (and the screen) as it is.
pub fn pass_and_hold() -> ! {
    announce_pass_hold();
    halt_forever()
}

/// Print the PASS + HOLD lines but keep running (debug mode: input echo).
pub fn announce_pass_hold() {
    kprintln!("VICEBOOT-RESULT: PASS");
    // Tells the harness the picture is final and the VM stays up for a screenshot.
    kprintln!("VICEBOOT-HOLD");
}

/// Report PASS and leave QEMU (test binaries).
#[allow(dead_code)] // only used by test binaries
pub fn pass_and_exit() -> ! {
    kprintln!("VICEBOOT-RESULT: PASS");
    qemu_exit(QEMU_PASS);
    halt_forever()
}

pub fn fail(why: core::fmt::Arguments) -> ! {
    kprintln!("VICEBOOT-RESULT: FAIL {}", why);
    qemu_exit(QEMU_FAIL);
    halt_forever()
}

pub fn halt_forever() -> ! {
    // No more timer ticks to feed the UART after this.
    crate::serial::flush();
    loop {
        // SAFETY: interrupts are off; hlt just parks the CPU.
        unsafe { core::arch::asm!("cli; hlt", options(nomem, nostack)) };
    }
}
