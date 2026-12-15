; c64-mem: the soft stack's top. llvm-mos starts it at $D000 (its link script, without PROVIDE: a program
; can't change it there). c64::main!(start, stack_top = TOP) runs the program with another top: for FLI
; pictures, which need all of $C000-$DFFF (ADR 0064).

        .include "imag.inc"     ; __rc* are in the zero page

        .section .data.c64_mem_stack_top,"aw",@progbits
        .globl  c64_mem_stack_top
c64_mem_stack_top:
        .short  0xD000                  ; the top the program runs with

        .section .text.c64_mem_on_stack,"ax",@progbits
        .globl  c64_mem_on_stack
; A/X: the new top; __rc2/__rc3: an `extern "C" fn()`. Runs it with the soft stack from the new top down;
; afterwards the old stack and top again. What is on the old stack stays where it is.
; 101 cycles besides the program, 51 bytes.
c64_mem_on_stack:
        tay
        lda     c64_mem_stack_top+1
        pha
        lda     c64_mem_stack_top
        pha
        lda     __rc1
        pha
        lda     __rc0
        pha
        sty     c64_mem_stack_top
        stx     c64_mem_stack_top+1
        sty     __rc0
        stx     __rc1
        lda     __rc2
        sta     __rc18
        lda     __rc3
        sta     __rc19
        jsr     __call_indir            ; as the compiler calls through a pointer: cargo c64 follows it
        pla
        sta     __rc0
        pla
        sta     __rc1
        pla
        sta     c64_mem_stack_top
        pla
        sta     c64_mem_stack_top+1
        rts
