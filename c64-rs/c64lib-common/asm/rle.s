; c64lib-common: unpacking run-length packed data. C calling convention: pointers in
; __rc2/__rc3 and __rc4/__rc5, a 16-bit number in A (low) and X (high). Cycle counts: 6502,
; no page crossings.
;
; The data (as c64lib's compressRLE writes it): pairs of a count, 1 to 255, and a value; a
; count of 0 ends it.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_rle_len,"ax",@progbits
        .globl  c64_rle_len
; u16 c64_rle_len(const u8 *packed, u16 limit): how many bytes come out, or $FFFF if there is
; no end mark before `limit` or it is more than a u16. `limit` must be even: the counts lie at
; even places, so the comparison can't miss it. 30 cycles per pair, 31 when the read crosses a page.
c64_rle_len:
        sta     __rc4           ; 3
        stx     __rc5           ; 3  pages up to the limit
        ldy     #0              ; 2
        sty     __rc6           ; 3  the sum
        sty     __rc7           ; 3
.Lpair:
        cpy     __rc4           ; 3
        beq     .Llimit         ; 2/3
.Linside:
        lda     (__rc2),y       ; 5/6 (6 across a page)
        beq     .Lsum           ; 2/3
        clc                     ; 2
        adc     __rc6           ; 3
        sta     __rc6           ; 3
        bcc     .Lnext          ; 2/3
        inc     __rc7           ; 5
        beq     .Lbad           ; 2/3
.Lnext:
        iny                     ; 2
        iny                     ; 2
        bne     .Lpair          ; 3 = 30, 31 when the lda crosses a page
        inc     __rc3           ; 5
        dec     __rc5           ; 5
        jmp     .Lpair          ; 3
.Llimit:
        lda     __rc5           ; 3
        bne     .Linside        ; 3  the limit is in a later page
.Lbad:
        lda     #$ff            ; 2
        tax                     ; 2
        rts                     ; 6
.Lsum:
        lda     __rc6           ; 3
        ldx     __rc7           ; 3
        rts                     ; 6

        .section .text.c64_rle_unpack,"ax",@progbits
        .globl  c64_rle_unpack
; void c64_rle_unpack(u8 *to, const u8 *packed). Believes the data: call c64_rle_len first.
; 50 cycles per pair and 11 per byte.
c64_rle_unpack:
        ldy     #0              ; 2
        lda     (__rc4),y       ; 5
        beq     .Ldone          ; 2
        tax                     ; 2  the count
        iny                     ; 2
        lda     (__rc4),y       ; 5  the value
        stx     __rc6           ; 3
        ldy     __rc6           ; 3
.Lbyte:
        dey                     ; 2
        sta     (__rc2),y       ; 6
        bne     .Lbyte          ; 3 = 11 per byte; sta leaves the flags of dey alone
        txa                     ; 2
        clc                     ; 2
        adc     __rc2           ; 3
        sta     __rc2           ; 3
        bcc     .Lsource        ; 3
        inc     __rc3           ; 5
.Lsource:
        lda     __rc4           ; 3
        clc                     ; 2
        adc     #2              ; 2
        sta     __rc4           ; 3
        bcc     c64_rle_unpack  ; 3
        inc     __rc5           ; 5
        bne     c64_rle_unpack  ; 3  always
.Ldone:
        rts                     ; 6
