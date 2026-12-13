; c64-gfx: do two sprites touch? (gfx::Actor::touches)

        .include "imag.inc"

        .section .text.c64_gfx_touch,"ax",@progbits
        .globl  c64_gfx_touch
; u8 c64_gfx_touch(const u8 *a, const u8 *b, u8 rows, u8 dx, u8 multicolor)
; a, b: the first row both have; b is dx dots (0 to 23) to the right of a. multicolor: bit 7 for a,
; bit 6 for b. Not 0 if a dot of one lies on a dot of the other.
;   __rc2/3 a    __rc4/5 b    __rc6 multicolor    __rc7 rows left    __rc8 dx / 8    __rc9 dx % 8
;   __rc10/11/12 a row of b, moved to the right
; About 110 cycles for a row, and 20 more for each place of dx % 8.
c64_gfx_touch:
        sta     __rc7           ; 3
        txa                     ; 2
        and     #7              ; 2
        sta     __rc9           ; 3
        txa                     ; 2
        lsr     a               ; 2
        lsr     a               ; 2
        lsr     a               ; 2
        sta     __rc8           ; 3
        ldy     #0              ; 2
.Lrow:
        lda     (__rc4),y       ; 5
        sta     __rc10          ; 3
        iny                     ; 2
        lda     (__rc4),y       ; 5
        sta     __rc11          ; 3
        iny                     ; 2
        lda     (__rc4),y       ; 5
        sta     __rc12          ; 3
        dey                     ; 2
        dey                     ; 2  back to the first byte, for a
        bit     __rc6           ; 3
        bvc     .Lbytes         ; 3/2
        lda     __rc10          ;    multicolor: both bits of each dot
        jsr     .Lwide
        sta     __rc10
        lda     __rc11
        jsr     .Lwide
        sta     __rc11
        lda     __rc12
        jsr     .Lwide
        sta     __rc12
.Lbytes:
        ldx     __rc8           ; 3
        beq     .Lbits          ; 3/2
.Lbyte: lda     __rc11          ; 3  a whole byte to the right
        sta     __rc12          ; 3
        lda     __rc10          ; 3
        sta     __rc11          ; 3
        lda     #0              ; 2
        sta     __rc10          ; 3
        dex                     ; 2
        bne     .Lbyte          ; 3
.Lbits: ldx     __rc9           ; 3
        beq     .Lcompare       ; 3/2
.Lbit:  lsr     __rc10          ; 5
        ror     __rc11          ; 5
        ror     __rc12          ; 5
        dex                     ; 2
        bne     .Lbit           ; 3 = 20
.Lcompare:
        bit     __rc6           ; 3
        bmi     .Lmulticolor    ; 2/3
        lda     (__rc2),y       ; 5
        iny                     ; 2
        and     __rc10          ; 3
        bne     .Lhit           ; 2
        lda     (__rc2),y       ; 5
        iny                     ; 2
        and     __rc11          ; 3
        bne     .Lhit           ; 2
        lda     (__rc2),y       ; 5
        iny                     ; 2
        and     __rc12          ; 3
        bne     .Lhit           ; 2
.Lnext: dec     __rc7           ; 5
        bne     .Lrow           ; 3
        lda     #0
.Lhit:  rts

.Lmulticolor:
        lda     (__rc2),y
        iny
        jsr     .Lwide
        and     __rc10
        bne     .Lhit
        lda     (__rc2),y
        iny
        jsr     .Lwide
        and     __rc11
        bne     .Lhit
        lda     (__rc2),y
        iny
        jsr     .Lwide
        and     __rc12
        bne     .Lhit
        beq     .Lnext

; Two bits are a dot: if one of them is set, then both.
.Lwide: sta     __rc13
        lsr     a
        and     #$55
        sta     __rc14
        lda     __rc13
        asl     a
        and     #$aa
        ora     __rc14
        ora     __rc13
        rts
