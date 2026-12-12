; c64-sys: memcpy for the whole program, in place of the generic one in Rust's
; compiler_builtins (526 bytes). The compiler calls it for larger values. Weak, see
; div32.s.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_memcpy,"ax",@progbits

; void *memcpy(void *dst, const void *src, size_t len)
; C calling convention: dst in __rc2/__rc3 (also the result), src in
; __rc4/__rc5, len in A (low) and X (high). Uses __rc6, __rc7.
; 16 cycles per byte in whole pages, 19 per byte in the rest.
        .weak   memcpy
memcpy:
        sta     __rc6           ; 3  bytes in the last, partial page
        lda     __rc3           ; 3
        sta     __rc7           ; 3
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
        lda     __rc7           ; 3  the result: dst as it was
        sta     __rc3           ; 3
        rts                     ; 6
