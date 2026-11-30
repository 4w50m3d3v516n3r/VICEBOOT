//! IDT and CPU exception handlers.
//!
//! Every exception vector 0–31 that the CPU can raise has a handler. `#BP`
//! (int3) logs and returns; everything else is fatal and ends in the panic
//! screen (`panic_screen.rs`) with the exception name, error code, CR2 for page
//! faults and the interrupted register frame. Double fault, NMI and machine
//! check run on their own IST stacks, so they work even when the kernel stack is
//! broken.

use core::sync::atomic::{AtomicU64, Ordering};

use spin::Once;
use x86_64::registers::control::Cr2;
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};

use crate::gdt;

static IDT: Once<InterruptDescriptorTable> = Once::new();

/// Number of `#BP` exceptions handled (tests use it).
pub static BREAKPOINTS: AtomicU64 = AtomicU64::new(0);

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
}

fatal_handler!(divide_error, "DIVIDE ERROR");
fatal_handler!(debug, "DEBUG");
fatal_handler!(overflow, "OVERFLOW");
fatal_handler!(bound_range, "BOUND RANGE EXCEEDED");
fatal_handler!(invalid_opcode, "INVALID OPCODE");
fatal_handler!(device_not_available, "DEVICE NOT AVAILABLE");
fatal_handler!(invalid_tss, "INVALID TSS", error);
fatal_handler!(segment_not_present, "SEGMENT NOT PRESENT", error);
fatal_handler!(stack_segment_fault, "STACK SEGMENT FAULT", error);
fatal_handler!(general_protection, "GENERAL PROTECTION FAULT", error);
fatal_handler!(x87_floating_point, "X87 FLOATING POINT");
fatal_handler!(alignment_check, "ALIGNMENT CHECK", error);
fatal_handler!(simd_floating_point, "SIMD FLOATING POINT");
fatal_handler!(virtualization, "VIRTUALIZATION");
fatal_handler!(control_protection, "CONTROL PROTECTION", error);
fatal_handler!(hv_injection, "HYPERVISOR INJECTION");
fatal_handler!(vmm_communication, "VMM COMMUNICATION", error);
fatal_handler!(security, "SECURITY EXCEPTION", error);
fatal_handler!(nmi, "NON-MASKABLE INTERRUPT");

extern "x86-interrupt" fn breakpoint(frame: InterruptStackFrame) {
    BREAKPOINTS.fetch_add(1, Ordering::SeqCst);
    crate::kprintln!("#BP at {:#x}", frame.instruction_pointer.as_u64());
}

extern "x86-interrupt" fn page_fault(frame: InterruptStackFrame, error: PageFaultErrorCode) {
    let addr = Cr2::read_raw();
    panic!("CPU EXCEPTION: PAGE FAULT at {addr:#x} ({error:?})\n{}", Frame(&frame));
}

extern "x86-interrupt" fn double_fault(frame: InterruptStackFrame, error: u64) -> ! {
    fatal("DOUBLE FAULT", &frame, Some(error))
}

extern "x86-interrupt" fn machine_check(frame: InterruptStackFrame) -> ! {
    fatal("MACHINE CHECK", &frame, None)
}
