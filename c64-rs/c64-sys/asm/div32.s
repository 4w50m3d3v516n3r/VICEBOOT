; c64-sys: 32-bit division for the whole program, in place of the one in Rust's
; compiler_builtins: 2.9 KB, and every `{}` of a number needs it.
;
; All symbols are weak, as in compiler_builtins: the linker takes the first, and
; this library comes first. They can't be strong: llvm-mos's libcrt has strong ones for
; 8 to 64 bits in a single object. div8.s and div16.s are there so that no program
; needs that object, which would bring its slower 32-bit versions along.
;
; C calling convention: dividend in A, X, __rc2, __rc3 (low byte first), divisor
; in __rc4-__rc7, the pointer for the remainder in __rc8/__rc9.
; Result in A, X, __rc2, __rc3. Uses __rc10-__rc19, which belong to the callee.
; Rust checks for a divisor of 0 before it calls.
; Inside, only local labels are called: a weak symbol could be llvm-mos's.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_div32,"ax",@progbits

; u32 __udivsi3(u32 n, u32 d): the quotient
        .weak   __udivsi3
__udivsi3:
; Shift and subtract. The dividend moves left out of __rc10/11/2/3 into the
; remainder __rc12-__rc15, the quotient's bits come in on the right.
; Out: quotient as the C result and in __rc10/11/2/3.
.Ludiv32:
        sta     __rc10          ; 3
        stx     __rc11          ; 3
.Ludiv32_set:
        lda     #0              ; 2
        sta     __rc12          ; 3
        sta     __rc13          ; 3
        sta     __rc14          ; 3
        sta     __rc15          ; 3
; Dividend smaller than the divisor: nothing to do.
        lda     __rc3           ; 3
        cmp     __rc7           ; 3
        bne     .Lcompared      ; 2/3
        lda     __rc2           ; 3
        cmp     __rc6           ; 3
        bne     .Lcompared      ; 2/3
        lda     __rc11          ; 3
        cmp     __rc5           ; 3
        bne     .Lcompared      ; 2/3
        lda     __rc10          ; 3
        cmp     __rc4           ; 3
.Lcompared:
        bcc     .Lsmaller       ; 2/3
        ldx     #32             ; 2  bits to go
; A leading byte of 0 gives 8 quotient bits of 0: move 8 bits at once.
.Lbyte:
        lda     __rc3           ; 3
        bne     .Lbit           ; 2/3
        lda     __rc2           ; 3
        sta     __rc3           ; 3
        lda     __rc11          ; 3
        sta     __rc2           ; 3
        lda     __rc10          ; 3
        sta     __rc11          ; 3
        lda     #0              ; 2
        sta     __rc10          ; 3
        txa                     ; 2
        sec                     ; 2
        sbc     #8              ; 2
        tax                     ; 2
        bne     .Lbyte          ; 3 = 39 per byte
; (Never 0 here: a dividend of 0 is smaller than the divisor.)
; One bit: 84 cycles for a 0, 101 for a 1.
.Lbit:
        asl     __rc10          ; 5
        rol     __rc11          ; 5
        rol     __rc2           ; 5
        rol     __rc3           ; 5
        rol     __rc12          ; 5
        rol     __rc13          ; 5
        rol     __rc14          ; 5
        rol     __rc15          ; 5
        bcs     .Lbig           ; 2
        sec                     ; 2
        lda     __rc12          ; 3
        sbc     __rc4           ; 3
        tay                     ; 2
        lda     __rc13          ; 3
        sbc     __rc5           ; 3
        sta     __rc16          ; 3
        lda     __rc14          ; 3
        sbc     __rc6           ; 3
        sta     __rc17          ; 3
        lda     __rc15          ; 3
        sbc     __rc7           ; 3
        bcc     .Lnext          ; 2/3  remainder < divisor
        sta     __rc15          ; 3
        lda     __rc17          ; 3
        sta     __rc14          ; 3
        lda     __rc16          ; 3
        sta     __rc13          ; 3
        sty     __rc12          ; 3
        inc     __rc10          ; 5  a 1 for the quotient
.Lnext:
        dex                     ; 2
        bne     .Lbit           ; 3
.Ldone:
        ldx     __rc11          ; 3
        lda     __rc10          ; 3
        rts                     ; 6
; The shift gave a 33rd bit (only with a divisor above $80000000): the
; remainder is larger than any divisor, subtract without comparing.
.Lbig:
        sec                     ; 2
        lda     __rc12          ; 3
        sbc     __rc4           ; 3
        sta     __rc12          ; 3
        lda     __rc13          ; 3
        sbc     __rc5           ; 3
        sta     __rc13          ; 3
        lda     __rc14          ; 3
        sbc     __rc6           ; 3
        sta     __rc14          ; 3
        lda     __rc15          ; 3
        sbc     __rc7           ; 3
        sta     __rc15          ; 3
        inc     __rc10          ; 5
        bne     .Lnext          ; 3  always
.Lsmaller:
        lda     __rc10          ; 3
        sta     __rc12          ; 3
        lda     __rc11          ; 3
        sta     __rc13          ; 3
        lda     __rc2           ; 3
        sta     __rc14          ; 3
        lda     __rc3           ; 3
        sta     __rc15          ; 3
        lda     #0              ; 2
        sta     __rc10          ; 3
        sta     __rc11          ; 3
        sta     __rc2           ; 3
        sta     __rc3           ; 3
        tax                     ; 2
        rts                     ; 6

; u32 __umodsi3(u32 n, u32 d): the remainder
        .weak   __umodsi3
__umodsi3:
        jsr     .Ludiv32        ; 6
.Lremainder:
        lda     __rc14          ; 3
        sta     __rc2           ; 3
        lda     __rc15          ; 3
        sta     __rc3           ; 3
        ldx     __rc13          ; 3
        lda     __rc12          ; 3
        rts                     ; 6

; u32 __udivmodsi4(u32 n, u32 d, u32 *rem): both
        .weak   __udivmodsi4
__udivmodsi4:
        jsr     .Ludiv32        ; 6
.Lstore:
        ldy     #0              ; 2
        lda     __rc12          ; 3
        sta     (__rc8),y       ; 6
        iny                     ; 2
        lda     __rc13          ; 3
        sta     (__rc8),y       ; 6
        iny                     ; 2
        lda     __rc14          ; 3
        sta     (__rc8),y       ; 6
        iny                     ; 2
        lda     __rc15          ; 3
        sta     (__rc8),y       ; 6
        ldx     __rc11          ; 3
        lda     __rc10          ; 3
        rts                     ; 6

; i32 __modsi3(i32 n, i32 d): the remainder, with the dividend's sign
        .weak   __modsi3
__modsi3:
        jsr     .Lsdiv32        ; 6
        jmp     .Lremainder     ; 3

; i32 __divmodsi4(i32 n, i32 d, i32 *rem): both
        .weak   __divmodsi4
__divmodsi4:
        jsr     .Lsdiv32        ; 6
        jmp     .Lstore         ; 3

; i32 __divsi3(i32 n, i32 d): the quotient
        .weak   __divsi3
__divsi3:
; Divides without the signs and puts them back. Out: as .Ludiv32.
.Lsdiv32:
        sta     __rc10          ; 3
        stx     __rc11          ; 3
        lda     __rc3           ; 3
        sta     __rc19          ; 3  the remainder's sign
        eor     __rc7           ; 3
        sta     __rc18          ; 3  the quotient's sign
        lda     __rc3           ; 3
        bpl     .Lnpos          ; 2/3
        jsr     .Lnegate        ; 6 + 44
.Lnpos:
        lda     __rc7           ; 3
        bpl     .Ldpos          ; 2/3
        ldx     #0              ; 2
        ldy     #4              ; 2
        sec                     ; 2
.Ldbyte:
        lda     #0              ; 2
        sbc     __rc4,x         ; 4
        sta     __rc4,x         ; 4
        inx                     ; 2
        dey                     ; 2  leaves the carry alone
        bne     .Ldbyte         ; 3
.Ldpos:
        jsr     .Ludiv32_set    ; 6
        bit     __rc19          ; 3
        bpl     .Lrpos          ; 2/3
        ldx     #0              ; 2
        ldy     #4              ; 2
        sec                     ; 2
.Lrbyte:
        lda     #0              ; 2
        sbc     __rc12,x        ; 4
        sta     __rc12,x        ; 4
        inx                     ; 2
        dey                     ; 2
        bne     .Lrbyte         ; 3
.Lrpos:
        bit     __rc18          ; 3
        bpl     .Lqpos          ; 2/3
        jsr     .Lnegate        ; 6 + 44
.Lqpos:
        ldx     __rc11          ; 3
        lda     __rc10          ; 3
        rts                     ; 6

; Dividend or quotient, __rc10/11/2/3, with the other sign. 44 cycles.
.Lnegate:
        sec                     ; 2
        lda     #0              ; 2
        sbc     __rc10          ; 3
        sta     __rc10          ; 3
        lda     #0              ; 2
        sbc     __rc11          ; 3
        sta     __rc11          ; 3
        lda     #0              ; 2
        sbc     __rc2           ; 3
        sta     __rc2           ; 3
        lda     #0              ; 2
        sbc     __rc3           ; 3
        sta     __rc3           ; 3
        rts                     ; 6
