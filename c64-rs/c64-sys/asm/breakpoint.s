; c64-sys: the place where `cargo c64 debug` stops the program: c64::breakpoint().
;
; In assembly, because the compiler can't look inside: it must not leave the call out, and
; has to write all statics into the memory before it.

        .section .text.c64_breakpoint,"ax",@progbits

        .globl  c64_breakpoint
        .type   c64_breakpoint,@function
c64_breakpoint:
        rts                     ; 6, and 6 for the JSR
        .size   c64_breakpoint, .-c64_breakpoint
