//! Ending a run.
//!
//! The harness learns the result in two ways, because VirtualBox has no
//! `isa-debug-exit` device:
//! 1. A result line on serial: `VICEBOOT-RESULT: PASS` / `VICEBOOT-RESULT: FAIL <why>`.
//!    The QEMU and VirtualBox harnesses both parse it.
//! 2. QEMU's `isa-debug-exit` (iobase 0xF4): writing `v` makes QEMU exit with status
//!    `(v << 1) | 1`, so PASS = 0x10 → 33, FAIL = 0x11 → 35. On other machines port
//!    0xF4 is unused, so the write does nothing and the CPU halts.

use crate::kprintln;
use crate::port::outl;

const ISA_DEBUG_EXIT: u16 = 0xF4;

#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Outcome {
    Pass = 0x10,
    Fail = 0x11,
}

pub fn finish(outcome: Outcome, why: core::fmt::Arguments) -> ! {
    match outcome {
        Outcome::Pass => kprintln!("VICEBOOT-RESULT: PASS"),
        Outcome::Fail => kprintln!("VICEBOOT-RESULT: FAIL {}", why),
    }
    // SAFETY: port 0xF4 is QEMU's debug-exit device when configured, otherwise unused.
    unsafe { outl(ISA_DEBUG_EXIT, outcome as u32) };
    halt_forever()
}

pub fn halt_forever() -> ! {
    loop {
        // SAFETY: interrupts are off; hlt just parks the CPU.
        unsafe { core::arch::asm!("cli; hlt", options(nomem, nostack)) };
    }
}
