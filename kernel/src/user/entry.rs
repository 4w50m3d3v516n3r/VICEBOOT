//! The ring-3 boundary (Phase 8, ADR 0017).
//!
//! - `enter`: saves the kernel's callee-saved registers and stack pointer,
//!   then `iretq`s into user mode at the program's entry point.
//! - `syscall_entry`: the `SYSCALL` target. Switches to the kernel stack
//!   (the TSS RSP0 stack of this CPU), saves the user registers the Linux ABI
//!   preserves, enables interrupts (timer, USB and network keep running during
//!   long calls) and calls `sys::dispatch`; `SYSRET` back.
//! - `leave(code)`: from anywhere in the kernel while a process runs (exit
//!   syscall, a fault in ring 3): back to `enter`'s caller with `code`.
//!
//! One process at a time, on the boot CPU: the saved stack pointers are plain
//! statics.

use core::arch::global_asm;

use x86_64::registers::model_specific::Msr;

use crate::gdt;

/// Kernel stack pointer at `enter` (restored by `leave`).
#[unsafe(no_mangle)]
static mut VB_KERNEL_RSP: u64 = 0;
/// Top of the kernel stack for system calls (= this CPU's TSS RSP0).
#[unsafe(no_mangle)]
static mut VB_SYSCALL_STACK: u64 = 0;
/// User stack pointer during a system call.
#[unsafe(no_mangle)]
static mut VB_USER_RSP: u64 = 0;

/// Registers of a system call, as saved by `syscall_entry` (lowest address first).
#[repr(C)]
pub struct SyscallFrame {
    pub nr: u64,
    pub a5: u64, // r9
    pub a4: u64, // r8
    pub a3: u64, // r10
    pub a2: u64, // rdx
    pub a1: u64, // rsi
    pub a0: u64, // rdi
    pub rflags: u64,
    pub rip: u64,
}

global_asm!(
    r#"
    .global vb_enter_user
    // rdi = entry point, rsi = user stack pointer, rdx = user CS, rcx = user SS
vb_enter_user:
    push rbx
    push rbp
    push r12
    push r13
    push r14
    push r15
    mov [rip + VB_KERNEL_RSP], rsp
    push rcx            // SS
    push rsi            // RSP
    push 0x202          // RFLAGS: IF
    push rdx            // CS
    push rdi            // RIP
    xor eax, eax
    xor ebx, ebx
    xor ecx, ecx
    xor edx, edx
    xor esi, esi
    xor edi, edi
    xor ebp, ebp
    xor r8d, r8d
    xor r9d, r9d
    xor r10d, r10d
    xor r11d, r11d
    xor r12d, r12d
    xor r13d, r13d
    xor r14d, r14d
    xor r15d, r15d
    iretq

    .global vb_leave_user
    // rdi = exit code; returns from vb_enter_user with it
vb_leave_user:
    mov rsp, [rip + VB_KERNEL_RSP]
    mov rax, rdi
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbp
    pop rbx
    ret

    .global vb_syscall_entry
vb_syscall_entry:
    mov [rip + VB_USER_RSP], rsp
    mov rsp, [rip + VB_SYSCALL_STACK]
    push rcx            // user RIP
    push r11            // user RFLAGS
    push rdi
    push rsi
    push rdx
    push r10
    push r8
    push r9
    push rax            // syscall number
    mov rdi, rsp
    sub rsp, 8          // 16-byte alignment for the call
    sti
    call vb_syscall_dispatch
    cli
    add rsp, 16         // alignment pad + number
    pop r9
    pop r8
    pop r10
    pop rdx
    pop rsi
    pop rdi
    pop r11
    pop rcx
    mov rsp, [rip + VB_USER_RSP]
    sysretq
"#
);

unsafe extern "C" {
    fn vb_enter_user(entry: u64, rsp: u64, cs: u64, ss: u64) -> i64;
    fn vb_leave_user(code: i64) -> !;
    fn vb_syscall_entry();
}

#[unsafe(no_mangle)]
extern "C" fn vb_syscall_dispatch(f: &mut SyscallFrame) -> u64 {
    super::sys::dispatch(f) as u64
}

const IA32_EFER: u32 = 0xC000_0080;
const IA32_STAR: u32 = 0xC000_0081;
const IA32_LSTAR: u32 = 0xC000_0082;
const IA32_FMASK: u32 = 0xC000_0084;
pub const IA32_FS_BASE: u32 = 0xC000_0100;

/// SYSCALL/SYSRET and SSE for user mode, on the current CPU.
pub fn init_cpu() {
    let sel = gdt::selectors();
    // SYSCALL: CS = kernel code, SS = +8. SYSRET (64-bit): CS = base + 16, SS = base + 8,
    // with base = kernel data, which puts user data before user code (gdt.rs layout).
    let star = (sel.kernel_code.0 as u64) << 32 | (sel.kernel_data.0 as u64) << 48;
    // SAFETY: architectural MSRs; the entry point is the assembly stub above.
    unsafe {
        let mut efer = Msr::new(IA32_EFER);
        efer.write(efer.read() | 1); // SCE
        Msr::new(IA32_STAR).write(star);
        Msr::new(IA32_LSTAR).write(vb_syscall_entry as *const () as usize as u64);
        // Clear IF, TF, DF, AC on entry.
        Msr::new(IA32_FMASK).write(0x200 | 0x100 | 0x400 | 0x40000);
    }
    // SSE for user code: CR0.EM off, MP on; CR4.OSFXSR + OSXMMEXCPT. Then a clean FPU.
    // SAFETY: standard control-register bits; the kernel itself uses no SSE (soft-float target).
    unsafe {
        let mut cr0: u64;
        core::arch::asm!("mov {}, cr0", out(reg) cr0);
        cr0 = (cr0 & !(1 << 2)) | (1 << 1);
        core::arch::asm!("mov cr0, {}", in(reg) cr0);
        let mut cr4: u64;
        core::arch::asm!("mov {}, cr4", out(reg) cr4);
        cr4 |= (1 << 9) | (1 << 10);
        core::arch::asm!("mov cr4, {}", in(reg) cr4);
        core::arch::asm!("fninit");
    }
}

/// Runs user code until it leaves through `leave`. Returns the exit code.
pub fn enter(entry: u64, rsp: u64) -> i64 {
    let sel = gdt::selectors();
    // SAFETY: single process on this CPU; the kernel stack is this CPU's RSP0 stack.
    unsafe {
        VB_SYSCALL_STACK = crate::percpu::current().tables.tss.privilege_stack_table[0].as_u64();
        vb_enter_user(entry, rsp, (sel.user_code.0 | 3) as u64, (sel.user_data.0 | 3) as u64)
    }
}

/// Back to `enter`'s caller with `code` (never returns).
pub fn leave(code: i64) -> ! {
    // SAFETY: only called while a process runs (`enter` saved the kernel state).
    unsafe { vb_leave_user(code) }
}

/// Where `fault` sends a CPU exception that happened in ring 3: `leave` with
/// the code stored in `FAULT_CODE`, on the kernel stack.
static mut FAULT_CODE: i64 = 0;

extern "C" fn fault_trampoline() -> ! {
    // SAFETY: written by `fault` just before the iretq that lands here.
    leave(unsafe { FAULT_CODE })
}

/// Called by exception handlers for faults from ring 3: the process ends
/// with `code` (128 + signal number, as a shell reports it); the interrupted
/// frame is redirected so the `iretq` lands in the kernel instead.
pub fn fault(frame: &mut x86_64::structures::idt::InterruptStackFrame, code: i64) {
    let sel = gdt::selectors();
    // SAFETY: FAULT_CODE is read by the trampoline right after; the frame is
    // the one the handler returns through; the kernel stack is the RSP0 stack,
    // whose top is aligned.
    unsafe {
        FAULT_CODE = code;
        let top = crate::percpu::current().tables.tss.privilege_stack_table[0].as_u64();
        frame.as_mut().update(|f| {
            f.instruction_pointer = x86_64::VirtAddr::new(fault_trampoline as *const () as usize as u64);
            f.code_segment = sel.kernel_code;
            f.stack_segment = sel.kernel_data;
            f.cpu_flags = x86_64::registers::rflags::RFlags::from_bits_retain(0x2);
            // Below the syscall area of the same stack, aligned as at a function entry.
            f.stack_pointer = x86_64::VirtAddr::new(((top - 4096) & !0xF) - 8);
        });
    }
}
