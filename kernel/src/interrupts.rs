//! IDT and CPU exception handlers.
//!
//! Every exception vector 0–31 that the CPU can raise has a handler. `#BP`
//! (int3) logs and returns; everything else is fatal and ends in the panic
//! screen (`panic_screen.rs`) with the exception name, error code, CR2 for page
//! faults and the interrupted register frame. Double fault, NMI and machine
//! check run on their own IST stacks, so they work even when the kernel stack is
//! broken.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use spin::Once;
use x86_64::registers::control::Cr2;
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};

use crate::gdt;

static IDT: Once<InterruptDescriptorTable> = Once::new();

/// Interrupt vector map.
pub mod vectors {
    /// 0x20-0x2F: the masked 8259 PICs (only spurious IRQ7/IRQ15 can arrive here).
    pub const PIC_BASE: u8 = 0x20;
    /// First vector for device interrupts (I/O APIC routes).
    pub const DEVICE_BASE: u8 = 0x30;
    /// PS/2 keyboard (ISA IRQ 1) and mouse (ISA IRQ 12).
    pub const PS2_KBD: u8 = 0x31;
    pub const PS2_AUX: u8 = 0x32;
    /// Wakes an idle CPU to check its mailbox (smp::run_on).
    pub const SMP_WAKE: u8 = 0xED;
    /// Reserved for tests (self-IPI).
    pub const TEST: u8 = 0xEE;
    pub const APIC_TIMER: u8 = 0xEF;
    pub const APIC_ERROR: u8 = 0xFE;
    pub const SPURIOUS: u8 = 0xFF;
}

/// Handler for a device/APIC vector; gets the vector number. Runs with interrupts off.
pub type IrqHandler = fn(u8);

static HANDLERS: [AtomicUsize; 256] = [const { AtomicUsize::new(0) }; 256];
/// Interrupts on vectors without a registered handler.
pub static UNHANDLED: AtomicU64 = AtomicU64::new(0);
/// Spurious interrupts (APIC spurious vector + masked-PIC IRQ7/15).
pub static SPURIOUS_COUNT: AtomicU64 = AtomicU64::new(0);

/// Install `h` for `vector` (32..=254). Replaces any previous handler.
pub fn register(vector: u8, h: IrqHandler) {
    assert!(vector >= 32 && vector != vectors::SPURIOUS, "vector {vector:#x} is not a device vector");
    HANDLERS[vector as usize].store(h as usize, Ordering::SeqCst);
}

pub fn unregister(vector: u8) {
    HANDLERS[vector as usize].store(0, Ordering::SeqCst);
}

/// Every vector 32-255 lands here.
fn general_handler(_frame: InterruptStackFrame, vector: u8, _error: Option<u64>) {
    if vector == vectors::SPURIOUS || (vectors::PIC_BASE..vectors::PIC_BASE + 16).contains(&vector) {
        // No EOI for spurious interrupts (APIC spec; masked PIC never latched them).
        SPURIOUS_COUNT.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let h = HANDLERS[vector as usize].load(Ordering::SeqCst);
    if h == 0 {
        UNHANDLED.fetch_add(1, Ordering::Relaxed);
    } else {
        // SAFETY: only `register` stores into HANDLERS, always a valid IrqHandler.
        let f: IrqHandler = unsafe { core::mem::transmute::<usize, IrqHandler>(h) };
        f(vector);
    }
    crate::apic::eoi();
}

/// Number of `#BP` exceptions handled (tests use it).
pub static BREAKPOINTS: AtomicU64 = AtomicU64::new(0);

/// Load the (shared) IDT on the current CPU. `init` must have run.
pub fn load() {
    IDT.get().expect("interrupts::init not called").load();
}

pub fn init() {
    let idt = IDT.call_once(|| {
        let mut idt = InterruptDescriptorTable::new();
        idt.divide_error.set_handler_fn(divide_error);
        idt.debug.set_handler_fn(debug);
        idt.breakpoint.set_handler_fn(breakpoint);
        idt.overflow.set_handler_fn(overflow);
        idt.bound_range_exceeded.set_handler_fn(bound_range);
        idt.invalid_opcode.set_handler_fn(invalid_opcode);
        idt.device_not_available.set_handler_fn(device_not_available);
        idt.invalid_tss.set_handler_fn(invalid_tss);
        idt.segment_not_present.set_handler_fn(segment_not_present);
        idt.stack_segment_fault.set_handler_fn(stack_segment_fault);
        idt.general_protection_fault.set_handler_fn(general_protection);
        idt.page_fault.set_handler_fn(page_fault);
        idt.x87_floating_point.set_handler_fn(x87_floating_point);
        idt.alignment_check.set_handler_fn(alignment_check);
        idt.simd_floating_point.set_handler_fn(simd_floating_point);
        idt.virtualization.set_handler_fn(virtualization);
        idt.cp_protection_exception.set_handler_fn(control_protection);
        idt.hv_injection_exception.set_handler_fn(hv_injection);
        idt.vmm_communication_exception.set_handler_fn(vmm_communication);
        idt.security_exception.set_handler_fn(security);
        x86_64::set_general_handler!(&mut idt, general_handler, 32..=255);
        // SAFETY: the IST indices refer to stacks set up in gdt::init.
        unsafe {
            idt.double_fault.set_handler_fn(double_fault).set_stack_index(gdt::IST_DOUBLE_FAULT);
            idt.non_maskable_interrupt.set_handler_fn(nmi).set_stack_index(gdt::IST_NMI);
            idt.machine_check.set_handler_fn(machine_check).set_stack_index(gdt::IST_MACHINE_CHECK);
        }
        idt
    });
    idt.load();
}

/// Compact register summary of the interrupted context (fits on the panic screen).
pub struct Frame<'a>(pub &'a InterruptStackFrame);

impl core::fmt::Display for Frame<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let fr = self.0;
        write!(
            f,
            "RIP={:#018x} CS={:#06x} RFLAGS={:#010x}\nRSP={:#018x} SS={:#06x}",
            fr.instruction_pointer.as_u64(),
            fr.code_segment.0,
            fr.cpu_flags.bits(),
            fr.stack_pointer.as_u64(),
            fr.stack_segment.0
        )
    }
}

fn fatal(name: &str, frame: &InterruptStackFrame, error: Option<u64>) -> ! {
    match error {
        Some(e) => panic!("CPU EXCEPTION: {name} (error code {e:#x})\n{}", Frame(frame)),
        None => panic!("CPU EXCEPTION: {name}\n{}", Frame(frame)),
    }
}

/// A fault in ring 3 ends the user process (Phase 8) instead of the kernel.
fn from_user(frame: &InterruptStackFrame) -> bool {
    frame.code_segment.0 & 3 == 3
}

macro_rules! fatal_handler {
    ($fn:ident, $name:literal) => {
        extern "x86-interrupt" fn $fn(frame: InterruptStackFrame) {
            fatal($name, &frame, None)
        }
    };
    ($fn:ident, $name:literal, error) => {
        extern "x86-interrupt" fn $fn(frame: InterruptStackFrame, error: u64) {
            fatal($name, &frame, Some(error))
        }
    };
    // Faults a user program can cause: end it with 128 + `$signal`.
    ($fn:ident, $name:literal, user $signal:literal) => {
        extern "x86-interrupt" fn $fn(mut frame: InterruptStackFrame) {
            if from_user(&frame) {
                return crate::user::kill_on_fault(&mut frame, $name, $signal);
            }
            fatal($name, &frame, None)
        }
    };
    ($fn:ident, $name:literal, error user $signal:literal) => {
        extern "x86-interrupt" fn $fn(mut frame: InterruptStackFrame, error: u64) {
            if from_user(&frame) {
                return crate::user::kill_on_fault(&mut frame, $name, $signal);
            }
            fatal($name, &frame, Some(error))
        }
    };
}

// Signal numbers (Linux): SIGILL 4, SIGTRAP 5, SIGBUS 7, SIGFPE 8, SIGSEGV 11.
fatal_handler!(divide_error, "DIVIDE ERROR", user 8);
fatal_handler!(debug, "DEBUG");
fatal_handler!(overflow, "OVERFLOW", user 11);
fatal_handler!(bound_range, "BOUND RANGE EXCEEDED", user 11);
fatal_handler!(invalid_opcode, "INVALID OPCODE", user 4);
fatal_handler!(device_not_available, "DEVICE NOT AVAILABLE", user 8);
fatal_handler!(invalid_tss, "INVALID TSS", error);
fatal_handler!(segment_not_present, "SEGMENT NOT PRESENT", error user 11);
fatal_handler!(stack_segment_fault, "STACK SEGMENT FAULT", error user 11);
fatal_handler!(general_protection, "GENERAL PROTECTION FAULT", error user 11);
fatal_handler!(x87_floating_point, "X87 FLOATING POINT", user 8);
fatal_handler!(alignment_check, "ALIGNMENT CHECK", error user 7);
fatal_handler!(simd_floating_point, "SIMD FLOATING POINT", user 8);
fatal_handler!(virtualization, "VIRTUALIZATION");
fatal_handler!(control_protection, "CONTROL PROTECTION", error);
fatal_handler!(hv_injection, "HYPERVISOR INJECTION");
fatal_handler!(vmm_communication, "VMM COMMUNICATION", error);
fatal_handler!(security, "SECURITY EXCEPTION", error);
extern "x86-interrupt" fn nmi(frame: InterruptStackFrame) {
    // Another CPU panicked and stops the rest of the system (smp::halt_others).
    if crate::panicking() {
        crate::exit::halt_forever();
    }
    fatal("NON-MASKABLE INTERRUPT", &frame, None)
}

extern "x86-interrupt" fn breakpoint(frame: InterruptStackFrame) {
    BREAKPOINTS.fetch_add(1, Ordering::SeqCst);
    crate::kprintln!("#BP at {:#x}", frame.instruction_pointer.as_u64());
}

extern "x86-interrupt" fn page_fault(mut frame: InterruptStackFrame, error: PageFaultErrorCode) {
    let addr = Cr2::read_raw();
    if from_user(&frame) {
        crate::kprintln!("user: page fault at {addr:#x} ({error:?})");
        return crate::user::kill_on_fault(&mut frame, "PAGE FAULT", 11);
    }
    panic!("CPU EXCEPTION: PAGE FAULT at {addr:#x} ({error:?})\n{}", Frame(&frame));
}

extern "x86-interrupt" fn double_fault(frame: InterruptStackFrame, error: u64) -> ! {
    fatal("DOUBLE FAULT", &frame, Some(error))
}

extern "x86-interrupt" fn machine_check(frame: InterruptStackFrame) -> ! {
    fatal("MACHINE CHECK", &frame, None)
}
