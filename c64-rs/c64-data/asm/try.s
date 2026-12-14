; c64-data: out of any depth, back to where it began.
;
; If something goes wrong deep inside (a block can't be read), every function on the way back would
; have to ask "did that work?" after every call: 6 bytes each time, 1.5 KB in all. Instead, `throw`
; puts both stacks back to what they were in `try` and goes on there. BASIC's error messages do the
; same.
;
; What the functions in between have on the stack is simply forgotten. So none of them may have
; something to clean up: no open file, no blocked interrupts (see `pages::catch`).

        .include "imag.inc"
        .zeropage __rc0
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5
        .zeropage __rc6
        .zeropage __rc7
        .zeropage __rc20

        .section .bss.c64_data_frame,"aw",@nobits
c64_data_frame: .zero 1         ; the 6502's stack pointer in the innermost `try`

        .section .text.c64_data_try,"ax",@progbits
        .globl  c64_data_try
        .globl  c64_data_throw
; bool c64_data_try(void (*f)(void *) /* __rc2/3 */, void *p /* __rc4/5 */)
; Calls f(p). 1: it has returned, 0: it has thrown. 15 bytes on the 6502's stack. They can be
; nested. 418 cycles, without f.
c64_data_try:
        ldx     #11             ; 2  __rc20 to __rc31: the caller wants them back
1:      lda     __rc20,x        ; 4
        pha                     ; 3
        dex                     ; 2
        bpl     1b              ; 3
        lda     __rc0           ; 3  the compiler's own stack
        pha                     ; 3
        lda     __rc0+1         ; 3
        pha                     ; 3
        lda     c64_data_frame  ; 4  the `try` around this one
        pha                     ; 3
        tsx                     ; 2
        stx     c64_data_frame  ; 4
        lda     __rc2           ; 3
        sta     __rc6           ; 3
        lda     __rc3           ; 3
        sta     __rc7           ; 3
        lda     __rc4           ; 3
        sta     __rc2           ; 3
        lda     __rc5           ; 3
        sta     __rc3           ; 3
        jsr     3f              ; 6
        ldy     #1              ; 2
2:      pla                     ; 4
        sta     c64_data_frame  ; 4
        pla                     ; 4
        sta     __rc0+1         ; 3
        pla                     ; 4
        sta     __rc0           ; 3
        ldx     #0              ; 2
4:      pla                     ; 4
        sta     __rc20,x        ; 4
        inx                     ; 2
        cpx     #12             ; 2
        bne     4b              ; 3
        tya                     ; 2
        rts                     ; 6
3:      jmp     (__rc6)         ; 5

; void c64_data_throw(void), doesn't return.
c64_data_throw:
        ldx     c64_data_frame  ; 4
        txs                     ; 2
        ldy     #0              ; 2
        beq     2b              ; 3
