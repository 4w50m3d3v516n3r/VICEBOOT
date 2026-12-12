; c64-sys: 16-bit division. See div32.s for why, and for the weak symbols.
;
; C calling convention: dividend in A (low) and X (high), divisor in
; __rc2/__rc3, the pointer for the remainder in __rc4/__rc5. Result in A/X.
; Uses __rc6-__rc11.
; Inside, only local labels are called: a weak symbol could be llvm-mos's.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_div16,"ax",@progbits

; u16 __udivhi3(u16 n, u16 d): the quotient
        .weak   __udivhi3
__udivhi3:
; In: A/X divided by __rc2/3. Out: quotient in __rc6/7 and A/X, remainder in
; __rc8/9.
.Ludiv16:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
.Ludiv16_set:
; Dividend smaller than the divisor: nothing to do.
        lda     __rc7           ; 3
        cmp     __rc3           ; 3
        bcc     .Lsmaller       ; 2/3
        bne     .Lstart         ; 2/3
        lda     __rc6           ; 3
        cmp     __rc2           ; 3
        bcc     .Lsmaller       ; 2/3
.Lstart:
        lda     __rc3           ; 3
        bne     .Llong          ; 2/3

; The divisor has 8 bits, so the remainder has, too: it stays in A.
        ldx     #16             ; 2  bits to go
        lda     __rc7           ; 3
        bne     .Lwide          ; 2/3
        lda     __rc6           ; 3  the dividend is below 256: 8 bits will do
        sta     __rc7           ; 3
        lda     #0              ; 2
        sta     __rc6           ; 3
        ldx     #8              ; 2
.Lwide:
        lda     #0              ; 2  the remainder
; 25 cycles for a 0, 32 for a 1.
.Lbit:
        asl     __rc6           ; 5  quotient bits come in on the right
        rol     __rc7           ; 5
        rol     a               ; 2
        bcs     .Lsub           ; 2/3  9 bits: larger than the divisor
        cmp     __rc2           ; 3
        bcc     .Lnext          ; 2/3
.Lsub:
        sbc     __rc2           ; 3  carry is set on both ways
        inc     __rc6           ; 5  a 1 for the quotient
.Lnext:
        dex                     ; 2
        bne     .Lbit           ; 3
        sta     __rc8           ; 3
        stx     __rc9           ; 3  0
        ldx     __rc7           ; 3
        lda     __rc6           ; 3
        rts                     ; 6

.Lsmaller:
        lda     __rc6           ; 3
        sta     __rc8           ; 3
        lda     __rc7           ; 3
        sta     __rc9           ; 3
        lda     #0              ; 2
        sta     __rc6           ; 3
        sta     __rc7           ; 3
        tax                     ; 2
        rts                     ; 6

; The divisor is 256 or more, so the quotient has 8 bits: start with the
; dividend's high byte as the remainder.
.Llong:
        lda     __rc7           ; 3
        sta     __rc8           ; 3
        lda     #0              ; 2
        sta     __rc9           ; 3
        sta     __rc7           ; 3
        ldx     #8              ; 2
; 42 cycles for a 0, 52 for a 1.
.Llbit:
        asl     __rc6           ; 5
        rol     __rc8           ; 5
        rol     __rc9           ; 5
        bcs     .Llbig          ; 2/3  17 bits: larger than any divisor
        lda     __rc8           ; 3
        sec                     ; 2
        sbc     __rc2           ; 3
        tay                     ; 2
        lda     __rc9           ; 3
        sbc     __rc3           ; 3
        bcc     .Llnext         ; 2/3
.Lltake:
        sta     __rc9           ; 3
        sty     __rc8           ; 3
        inc     __rc6           ; 5
.Llnext:
        dex                     ; 2
        bne     .Llbit          ; 3
        ldx     __rc7           ; 3  0
        lda     __rc6           ; 3
        rts                     ; 6
.Llbig:
        lda     __rc8           ; 3  carry is set
        sbc     __rc2           ; 3
        tay                     ; 2
        lda     __rc9           ; 3
        sbc     __rc3           ; 3
        jmp     .Lltake         ; 3

; u16 __umodhi3(u16 n, u16 d): the remainder
        .weak   __umodhi3
__umodhi3:
        jsr     .Ludiv16        ; 6
.Lremainder:
        ldx     __rc9           ; 3
        lda     __rc8           ; 3
        rts                     ; 6

; u16 __udivmodhi4(u16 n, u16 d, u16 *rem): both
        .weak   __udivmodhi4
__udivmodhi4:
        jsr     .Ludiv16        ; 6
.Lstore:
        ldy     #0              ; 2
        lda     __rc8           ; 3
        sta     (__rc4),y       ; 6
        iny                     ; 2
        lda     __rc9           ; 3
        sta     (__rc4),y       ; 6
        ldx     __rc7           ; 3
        lda     __rc6           ; 3
        rts                     ; 6

; i16 __modhi3(i16 n, i16 d): the remainder, with the dividend's sign
        .weak   __modhi3
__modhi3:
        jsr     .Lsdiv16        ; 6
        jmp     .Lremainder     ; 3

; i16 __divmodhi4(i16 n, i16 d, i16 *rem): both
        .weak   __divmodhi4
__divmodhi4:
        jsr     .Lsdiv16        ; 6
        jmp     .Lstore         ; 3

; i16 __divhi3(i16 n, i16 d): the quotient
        .weak   __divhi3
__divhi3:
; Divides without the signs and puts them back. Out: as .Ludiv16.
.Lsdiv16:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
        stx     __rc11          ; 3  the remainder's sign
        txa                     ; 2
        eor     __rc3           ; 3
        sta     __rc10          ; 3  the quotient's sign
        txa                     ; 2
        bpl     .Lnpos          ; 2/3
        sec                     ; 2
        lda     #0              ; 2
        sbc     __rc6           ; 3
        sta     __rc6           ; 3
        lda     #0              ; 2
        sbc     __rc7           ; 3
        sta     __rc7           ; 3
.Lnpos:
        lda     __rc3           ; 3
        bpl     .Ldpos          ; 2/3
        sec                     ; 2
        lda     #0              ; 2
        sbc     __rc2           ; 3
        sta     __rc2           ; 3
        lda     #0              ; 2
        sbc     __rc3           ; 3
        sta     __rc3           ; 3
.Ldpos:
        jsr     .Ludiv16_set    ; 6
        bit     __rc11          ; 3
        bpl     .Lrpos          ; 2/3
        sec                     ; 2
        lda     #0              ; 2
        sbc     __rc8           ; 3
        sta     __rc8           ; 3
        lda     #0              ; 2
        sbc     __rc9           ; 3
        sta     __rc9           ; 3
.Lrpos:
        bit     __rc10          ; 3
        bpl     .Lqpos          ; 2/3
        sec                     ; 2
        lda     #0              ; 2
        sbc     __rc6           ; 3
        sta     __rc6           ; 3
        lda     #0              ; 2
        sbc     __rc7           ; 3
        sta     __rc7           ; 3
.Lqpos:
        ldx     __rc7           ; 3
        lda     __rc6           ; 3
        rts                     ; 6
