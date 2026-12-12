; c64-mem: block copy. llvm-mos C calling convention: pointer arguments in
; __rc2/__rc3 and __rc4/__rc5, the 16-bit length in A (low) and X (high).
; Cycle counts: 6502, no page crossings.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_mem_copy,"ax",@progbits
        .globl  c64_mem_copy
; void c64_mem_copy(u8 *dst, const u8 *src, u16 len)
; Ascending addresses. 16 cycles per byte in whole pages, 19 per byte in
; the rest.
c64_mem_copy:
        sta     __rc6           ; 3  bytes in the last, partial page
        ldy     #0              ; 2
        cpx     #0              ; 2
        beq     .Lrest          ; 2/3
.Lpage:
        lda     (__rc4),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        bne     .Lpage          ; 3 = 16 per byte
        inc     __rc5           ; 5
        inc     __rc3           ; 5
        dex                     ; 2
        bne     .Lpage          ; 3
.Lrest:
        cpy     __rc6           ; 3  Y is 0 here
        beq     .Ldone          ; 2/3
.Lbyte:
        lda     (__rc4),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        cpy     __rc6           ; 3
        bne     .Lbyte          ; 3 = 19 per byte
.Ldone:
        rts                     ; 6
