; c64-sys: multiplication for the whole program, in place of llvm-mos's. The 6502 has no
; instruction for it. Weak, see div32.s; only local labels are called.
;
; `u16 * u16` with the check for too large results (the normal `*`) is a 32-bit
; multiplication for the compiler, so that one matters most. Factors are often small:
; bytes of 0 cost next to nothing.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_mul8,"ax",@progbits

; 8 * 8 = 16 bits, shift and add. In: A, and the other factor MINUS 1 in __rc12 (it must not
; be 0). Out: low byte in __rc13, high byte in A. X and Y stay. 99 to 115 cycles with jsr.
; The bits of A come out of __rc13 on the right, the result's come in on the left. The
; addition happens only with the carry set, and that is the 1 that __rc12 lacks: no clc.
.Lumul8:
        lsr     a               ; 2
        sta     __rc13          ; 3
        lda     #0              ; 2
        .rept   8
        bcc     1f              ; 2/3
        adc     __rc12          ; 3
1:      ror     a               ; 2
        ror     __rc13          ; 5 = 10 or 12 per bit
        .endr
        rts                     ; 6

; u8 __mulqi3(u8 a, u8 b): A * X, the low byte
        .weak   __mulqi3
__mulqi3:
        cpx     #0              ; 2
        beq     .Lzero8         ; 2/3
        dex                     ; 2
        stx     __rc12          ; 3
        jsr     .Lumul8         ; 99 to 115
        lda     __rc13          ; 3
        rts                     ; 6
.Lzero8:
        txa                     ; 2
        rts                     ; 6

        .section .text.c64_mul16,"ax",@progbits

; u16 __mulhi3(u16 a, u16 b): a in A (low), X (high), b in __rc2/__rc3. Result in A, X.
; Uses __rc6-__rc9, __rc12, __rc13. Two factors below 256: about 160 cycles.
        .weak   __mulhi3
__mulhi3:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
        ldy     __rc2           ; 3
        beq     .Lno_low        ; 2/3
        dey                     ; 2
        sty     __rc12          ; 3
        jsr     .Lumul8         ; a low * b low
        sta     __rc9           ; 3  the result's high byte
        lda     __rc13          ; 3
        sta     __rc8           ; 3  and its low byte
        lda     __rc7           ; 3
        beq     .Lhigh          ; 2/3
        jsr     .Lumul8         ; a high * b low: only its low byte counts
        lda     __rc13          ; 3
        clc                     ; 2
        adc     __rc9           ; 3
        sta     __rc9           ; 3
.Lhigh:
        ldy     __rc3           ; 3
        beq     .Ldone16        ; 2/3
        dey                     ; 2
        sty     __rc12          ; 3
        lda     __rc6           ; 3
        jsr     .Lumul8         ; a low * b high
        lda     __rc13          ; 3
        clc                     ; 2
        adc     __rc9           ; 3
        sta     __rc9           ; 3
.Ldone16:
        lda     __rc8           ; 3
        ldx     __rc9           ; 3
        rts                     ; 6
.Lno_low:
        sty     __rc8           ; 3
        sty     __rc9           ; 3
        beq     .Lhigh          ; 3  always

        .section .text.c64_mul32,"ax",@progbits

; u32 __mulsi3(u32 a, u32 b): a in A, X, __rc2, __rc3 (low byte first), b in __rc4-__rc7.
; Result in A, X, __rc2, __rc3. Uses __rc8-__rc18.
; Byte by byte, as on paper: a at __rc8-__rc11, the sum at __rc14-__rc17; __rc18 takes what
; is above 32 bits. X is the place in the sum, Y the byte of a, __rc3 the byte of b.
        .weak   __mulsi3
__mulsi3:
        sta     __rc8           ; 3
        stx     __rc9           ; 3
        lda     __rc2           ; 3
        sta     __rc10          ; 3
        lda     __rc3           ; 3
        sta     __rc11          ; 3
        lda     #0              ; 2
        sta     __rc14          ; 3
        sta     __rc15          ; 3
        sta     __rc16          ; 3
        sta     __rc17          ; 3
        tay                     ; 2
.Lb:
        sty     __rc3           ; 3
        ldx     __rc4,y         ; 4
        beq     .Lnext_b        ; 2/3
        dex                     ; 2
        stx     __rc12          ; 3
        tya                     ; 2
        tax                     ; 2
        ldy     #0              ; 2
.La:
        lda     __rc8,y         ; 4
        beq     .Lnext_a        ; 2/3
        jsr     .Lumul8         ; 99 to 115
        sta     __rc2           ; 3
        lda     __rc13          ; 3
        clc                     ; 2
        adc     __rc14,x        ; 4
        sta     __rc14,x        ; 4
        lda     __rc2           ; 3
        adc     __rc15,x        ; 4
        sta     __rc15,x        ; 4
        bcc     .Lnext_a        ; 2/3
; A carry goes to place X + 2. At X = 0 there is none: one row of the sum always fits. From
; X = 2 on it is above 32 bits. That leaves the top byte, at X = 1.
        cpx     #1              ; 2
        bne     .Lnext_a        ; 2/3
        inc     __rc17          ; 5
.Lnext_a:
        iny                     ; 2
        inx                     ; 2
        cpx     #4              ; 2
        bcc     .La             ; 2/3
.Lnext_b:
        ldy     __rc3           ; 3
        iny                     ; 2
        cpy     #4              ; 2
        bcc     .Lb             ; 2/3
        lda     __rc16          ; 3
        sta     __rc2           ; 3
        lda     __rc17          ; 3
        sta     __rc3           ; 3
        lda     __rc14          ; 3
        ldx     __rc15          ; 3
        rts                     ; 6
