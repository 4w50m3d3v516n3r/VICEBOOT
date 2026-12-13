; c64-sys: filling memory for the whole program (`fill`, `[0; 200]`, write_bytes), in place
; of llvm-mos's, which takes 30 cycles per byte. Weak, see div32.s.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_memset,"ax",@progbits

; void __memset(u8 *dst, u8 value, size_t len): what the compiler calls.
; C calling convention: dst in __rc2/__rc3, value in A, len in X (low) and __rc4 (high).
; Uses __rc5. 9 cycles per byte in whole pages (35 for 4), 11 per byte in the rest.
; `sta` leaves the flags alone, so `bne` looks at the last `dey`.
        .weak   __memset
__memset:
        stx     __rc5           ; 3  bytes in the last, partial page
        ldx     __rc4           ; 3  whole pages
        beq     .Lrest          ; 2/3
        ldy     #0              ; 2
.Lpage:
        dey                     ; 2
        sta     (__rc2),y       ; 6
        dey                     ; 2
        sta     (__rc2),y       ; 6
        dey                     ; 2
        sta     (__rc2),y       ; 6
        dey                     ; 2
        sta     (__rc2),y       ; 6
        bne     .Lpage          ; 3 = 35 for 4 bytes
        inc     __rc3           ; 5
        dex                     ; 2
        bne     .Lpage          ; 3
.Lrest:
        ldy     __rc5           ; 3
        beq     .Ldone          ; 2/3
.Lbyte:
        dey                     ; 2
        sta     (__rc2),y       ; 6
        bne     .Lbyte          ; 3 = 11 per byte
.Ldone:
        rts                     ; 6
