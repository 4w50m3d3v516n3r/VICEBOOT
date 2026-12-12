; c64-sys: 8-bit division. See div32.s for why, and for the weak symbols.
;
; C calling convention: dividend in A, divisor in X, the pointer for the
; remainder in __rc2/__rc3. Result in A. Uses __rc4-__rc7.
; Inside, only local labels are called: a weak symbol could be llvm-mos's.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_div8,"ax",@progbits

; u8 __umodqi3(u8 n, u8 d): the remainder
        .weak   __umodqi3
__umodqi3:
; In: A / X. Out: quotient in __rc4, remainder in A. 180 to 228 cycles.
.Ludiv8:
        sta     __rc4           ; 3
        stx     __rc5           ; 3
.Ludiv8_set:
        lda     #0              ; 2  the remainder
        ldx     #8              ; 2
.Lbit:
        asl     __rc4           ; 5  a bit out on the left, a 0 in on the right
        rol     a               ; 2
        bcs     .Lsub           ; 2/3  9 bits: larger than any divisor
        cmp     __rc5           ; 3
        bcc     .Lnext          ; 2/3
.Lsub:
        sbc     __rc5           ; 3  carry is set on both ways
        inc     __rc4           ; 5  a 1 for the quotient
.Lnext:
        dex                     ; 2
        bne     .Lbit           ; 3
        rts                     ; 6

; u8 __udivqi3(u8 n, u8 d): the quotient
        .weak   __udivqi3
__udivqi3:
        jsr     .Ludiv8         ; 6
        lda     __rc4           ; 3
        rts                     ; 6

; u8 __udivmodqi4(u8 n, u8 d, u8 *rem): both
        .weak   __udivmodqi4
__udivmodqi4:
        jsr     .Ludiv8         ; 6
.Lstore:
        ldy     #0              ; 2
        sta     (__rc2),y       ; 6
        lda     __rc4           ; 3
        rts                     ; 6

; i8 __divmodqi4(i8 n, i8 d, i8 *rem): both
        .weak   __divmodqi4
__divmodqi4:
        jsr     .Lsdiv8         ; 6
        jmp     .Lstore         ; 3

; i8 __divqi3(i8 n, i8 d): the quotient
        .weak   __divqi3
__divqi3:
        jsr     .Lsdiv8         ; 6
        lda     __rc4           ; 3
        rts                     ; 6

; i8 __modqi3(i8 n, i8 d): the remainder, with the dividend's sign
        .weak   __modqi3
__modqi3:
; Divides without the signs and puts them back. Out: as .Ludiv8.
.Lsdiv8:
        stx     __rc5           ; 3
        sta     __rc7           ; 3  the remainder's sign
        tay                     ; 2
        eor     __rc5           ; 3
        sta     __rc6           ; 3  the quotient's sign
        tya                     ; 2
        bpl     .Lnpos          ; 2/3
        eor     #$ff            ; 2
        clc                     ; 2
        adc     #1              ; 2
.Lnpos:
        sta     __rc4           ; 3
        txa                     ; 2
        bpl     .Ldpos          ; 2/3
        eor     #$ff            ; 2
        clc                     ; 2
        adc     #1              ; 2
        sta     __rc5           ; 3
.Ldpos:
        jsr     .Ludiv8_set     ; 6
        bit     __rc7           ; 3
        bpl     .Lrpos          ; 2/3
        eor     #$ff            ; 2
        clc                     ; 2
        adc     #1              ; 2
.Lrpos:
        bit     __rc6           ; 3
        bpl     .Lqpos          ; 2/3
        tay                     ; 2
        sec                     ; 2
        lda     #0              ; 2
        sbc     __rc4           ; 3
        sta     __rc4           ; 3
        tya                     ; 2
.Lqpos:
        rts                     ; 6
