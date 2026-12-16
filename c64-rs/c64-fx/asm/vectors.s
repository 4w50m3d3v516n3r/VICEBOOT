; c64-fx: 3D for vector graphics: fast multiplication, turning and projecting points (fx::mul, fx::Matrix,
; fx::Projection; docs/effects/lines.md, ADR 0073).
;
; Multiplication with squares: a * b = f(a + b) - f(a - b), with f(x) = x * x / 4. Both squares have the
; same parity, so the remainders cancel and the result is exact. f is a table: four lookups instead of
; eight shifts and adds. sq1 holds f(i) for i = 0 to 510, sq2 f(i - 255): with the operands' low bytes
; set to a (sq1) and 255 - a (sq2), index b reads f(a + b) and f(b - a).
;       lda     sq1_lo+a,x      ; 4/5
;       sbc     sq2_lo+255-a,x  ; 4/5
;       lda     sq1_hi+a,x      ; 4/5
;       sbc     sq2_hi+255-a,x  ; 4/5
; That multiplies the bytes as unsigned numbers. For signed ones the high byte loses b if a < 0 and a
; if b < 0 (two's complement: a byte below 0 stands for itself + 256).

        .include "imag.inc"

        .section .rodata.c64_fx_squares,"a",@progbits
        .p2align 8
sq1_lo:
        .set    i, 0
        .rept   512
        .byte   (i * i / 4) & 255
        .set    i, i + 1
        .endr
sq1_hi:
        .set    i, 0
        .rept   512
        .byte   (i * i / 4) >> 8
        .set    i, i + 1
        .endr
sq2_lo:
        .set    i, 0
        .rept   512
        .byte   ((i - 255) * (i - 255) / 4) & 255
        .set    i, i + 1
        .endr
sq2_hi:
        .set    i, 0
        .rept   512
        .byte   ((i - 255) * (i - 255) / 4) >> 8
        .set    i, i + 1
        .endr

        .section .text.c64_fx_mul,"ax",@progbits
        .globl  c64_fx_mul
; c64_fx_mul(a: i8 in A, b: i8 in X) -> i16 in A (low), X (high). 61 to 69 cycles with JSR and RTS.
c64_fx_mul:
        sta     .Lm1+1                  ; 4
        sta     .Lm3+1                  ; 4
        sta     __rc2                   ; 3
        stx     __rc3                   ; 3
        eor     #$ff                    ; 2
        sta     .Lm2+1                  ; 4
        sta     .Lm4+1                  ; 4
        sec                             ; 2
.Lm1:   lda     sq1_lo,x                ; 4/5
.Lm2:   sbc     sq2_lo,x                ; 4/5
        sta     __rc4                   ; 3
.Lm3:   lda     sq1_hi,x                ; 4/5
.Lm4:   sbc     sq2_hi,x                ; 4/5
        bit     __rc2                   ; 3  a < 0: - b
        bpl     1f                      ; 3/2
        sec                             ; 2
        sbc     __rc3                   ; 3
1:      bit     __rc3                   ; 3  b < 0: - a
        bpl     2f                      ; 3/2
        sec                             ; 2
        sbc     __rc2                   ; 3
2:      tax                             ; 2
        lda     __rc4                   ; 3
        rts                             ; 6

; c64_fx_project(job: *const Project in __rc2/3): see vectors.rs. For each point p (x, y, z, -128 to 127)
; the turned point q = M p / 128, then on the canvas: middle + q.x * near[q.z] / 128, the same for y.
;
; Each of the 9 products m * c of the turn is a TERM with m written into its operands once for all
; points (`SET`): per point only the coordinate's lookup, 57 cycles, 37 for the first of a row (one more if
; c < 0, four more if m < 0).
; The point: __rc8, __rc9, __rc10 its x, y, z (written directly: an alias would be assembled as an
; absolute address, a byte and a cycle more each time).
; __rc11/12: the row's sum; __rc13: a product's low byte; __rc14: its high byte; __rc4/5 the next point,
; __rc6/7 where its place goes; __rc15 points left; __rc16/17 the middle.

; One product of the turn, added to (\first: stored in) the row's sum __rc11/12. \k its entry, \c the
; coordinate's register.
.macro TERM k, c, first
        ldx     \c                      ; 3
        sec                             ; 2
.Lt1_\k: lda    sq1_lo,x                ; 4/5  low byte: m
.Lt2_\k: sbc    sq2_lo,x                ; 4/5  255 - m
        .if     \first
        sta     __rc11                  ; 3
        .else
        sta     __rc13                  ; 3
        .endif
.Lt3_\k: lda    sq1_hi,x                ; 4/5
.Lt4_\k: sbc    sq2_hi,x                ; 4/5
        cpx     #$80                    ; 2  c < 0: - m (the carry is set for SBC)
        bcc     1f                      ; 3/2
.Lt5_\k: sbc    #0                      ; 2  m
1:
.Lt6_\k: ldy    #0                      ; 2  m < 0: - c
        bpl     2f                      ; 3/2
        sec                             ; 2
        sbc     \c                      ; 3
2:
        .if     \first
        sta     __rc12                  ; 3  37
        .else
        sta     __rc14                  ; 3
        clc                             ; 2
        lda     __rc13                  ; 3
        adc     __rc11                  ; 3
        sta     __rc11                  ; 3
        lda     __rc14                  ; 3
        adc     __rc12                  ; 3
        sta     __rc12                  ; 3  57
        .endif
.endm

; The row's sum / 128 into A: its high byte, one bit up, with the top bit of the low one.
.macro ROW
        asl     __rc11                  ; 5
        lda     __rc12                  ; 3
        rol                             ; 2  10
.endm

; Writes entry \k (in A) into its TERM.
.macro SET k
        sta     .Lt1_\k+1
        sta     .Lt3_\k+1
        sta     .Lt5_\k+1
        sta     .Lt6_\k+1
        eor     #$ff
        sta     .Lt2_\k+1
        sta     .Lt4_\k+1
.endm

; One coordinate on the canvas: (A, signed) * f / 128 + \middle into (__rc6),y. f is in the operands of
; this copy, patched for each point.
.macro PLACE k, middle
        tax                             ; 2
        sec                             ; 2
.Lp1_\k: lda    sq1_lo,x                ; 4/5
.Lp2_\k: sbc    sq2_lo,x                ; 4/5
        sta     __rc13                  ; 3
.Lp3_\k: lda    sq1_hi,x                ; 4/5
.Lp4_\k: sbc    sq2_hi,x                ; 4/5
        cpx     #$80                    ; 2  the coordinate < 0: - f
        bcc     1f                      ; 3/2
.Lp5_\k: sbc    #0                      ; 2  f
1:      asl     __rc13                  ; 5  / 128
        rol                             ; 2
        clc                             ; 2
        adc     \middle                 ; 3
        sta     (__rc6),y               ; 6  48 to 52
.endm

        .section .text.c64_fx_project,"ax",@progbits
        .globl  c64_fx_project
c64_fx_project:
        ldy     #0                      ; points
        lda     (__rc2),y
        sta     __rc4
        iny
        lda     (__rc2),y
        sta     __rc5
        iny                             ; out
        lda     (__rc2),y
        sta     __rc6
        iny
        lda     (__rc2),y
        sta     __rc7
        iny                             ; near: the operand of the lookup
        lda     (__rc2),y
        sta     .Lnear+1
        iny
        lda     (__rc2),y
        sta     .Lnear+2
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7, 8
        iny
        lda     (__rc2),y
        SET     \k
        .endr
        iny                             ; 15: count
        lda     (__rc2),y
        sta     __rc15
        iny
        lda     (__rc2),y
        sta     __rc16
        iny
        lda     (__rc2),y
        sta     __rc17
.Lpoint:
        ldy     #0                      ; 2
        lda     (__rc4),y               ; 5
        sta     __rc8                      ; 3
        iny                             ; 2
        lda     (__rc4),y               ; 5
        sta     __rc9                      ; 3
        iny                             ; 2
        lda     (__rc4),y               ; 5
        sta     __rc10                      ; 3  30
; z first: it gives the factor f for x and y.
        TERM    6, __rc8, 1
        TERM    7, __rc9, 0
        TERM    8, __rc10, 0
        ROW
        tax                             ; 2
.Lnear: lda     $ffff,x                 ; 4/5  near[z], the table patched in above
        sta     .Lp1_0+1                ; 4
        sta     .Lp3_0+1                ; 4
        sta     .Lp5_0+1                ; 4
        sta     .Lp1_1+1                ; 4
        sta     .Lp3_1+1                ; 4
        sta     .Lp5_1+1                ; 4
        eor     #$ff                    ; 2
        sta     .Lp2_0+1                ; 4
        sta     .Lp4_0+1                ; 4
        sta     .Lp2_1+1                ; 4
        sta     .Lp4_1+1                ; 4  52
        TERM    0, __rc8, 1
        TERM    1, __rc9, 0
        TERM    2, __rc10, 0
        ROW
        ldy     #0                      ; 2
        PLACE   0, __rc16
        TERM    3, __rc8, 1
        TERM    4, __rc9, 0
        TERM    5, __rc10, 0
        ROW
        ldy     #1                      ; 2
        PLACE   1, __rc17
        lda     __rc4                   ; 3  the next point: 3 bytes on
        clc                             ; 2
        adc     #3                      ; 2
        sta     __rc4                   ; 3
        bcc     3f                      ; 3/2
        inc     __rc5                   ; 5
3:      lda     __rc6                   ; 3  and its place: 2
        clc                             ; 2
        adc     #2                      ; 2
        sta     __rc6                   ; 3
        bcc     4f                      ; 3/2
        inc     __rc7                   ; 5
4:      dec     __rc15                  ; 5
        beq     5f                      ; 2/3
        jmp     .Lpoint                 ; 3
5:      rts

; Turns: a product of two values of a turn (127 = 1) is a * b / 127. With g(x) = round(x * x / 508):
; a * b / 127 = g(a + b) - g(a - b), within 1. Two lookups in tables of 512 bytes, the bytes offset by
; 128 so that the operands' low bytes work as for sq1 and sq2 above: g1[i] = g(i - 256), g2[i] = g(i - 255).
        .section .rodata.c64_fx_g,"a",@progbits
        .p2align 8
g1:
        .set    i, 0
        .rept   512
        .byte   ((i - 256) * (i - 256) + 254) / 508
        .set    i, i + 1
        .endr
g2:
        .set    i, 0
        .rept   512
        .byte   ((i - 255) * (i - 255) + 254) / 508
        .set    i, i + 1
        .endr

; A = \a * \b / 127 (zero-page values of a turn, -127 to 127).
.macro PT a, b
        lda     \a                      ; 3
        eor     #$80                    ; 2
        sta     .Lg1\@+1                ; 4
        eor     #$ff                    ; 2
        sta     .Lg2\@+1                ; 4
        lda     \b                      ; 3
        eor     #$80                    ; 2
        tax                             ; 2
.Lg1\@: lda     g1,x                    ; 4/5
        sec                             ; 2
.Lg2\@: sbc     g2,x                    ; 4/5  32 to 34
.endm

; The sum or difference in A (after ADC or SBC) kept to -127..127, into (__rc2),y; on to the next entry.
.macro KEEP
        bvc     1f                      ; 3/2  no overflow
        bmi     2f                      ; the sign turned: it was positive
        lda     #$81                    ; -127
        bne     3f
2:      lda     #$7f                    ; 127
        bne     3f
1:      cmp     #$80                    ; 2  -128 too
        bne     3f                      ; 3
        lda     #$81
3:      sta     (__rc2),y               ; 6
        iny                             ; 2
.endm

; __rc7/8 sine and cosine of x, __rc9/10 of y, __rc11/12 of z, __rc13 sx sy, __rc14 cx sy, __rc15 a product.

; Sine and cosine of the angle in Y, from the table at (__rc4): -127 to 127.
.macro SINCOS s, c
        lda     (__rc4),y               ; 5
        eor     #$80                    ; 2
        sta     \s                      ; 3
        tya                             ; 2
        clc                             ; 2
        adc     #64                     ; 2
        tay                             ; 2
        lda     (__rc4),y               ; 5
        eor     #$80                    ; 2
        sta     \c                      ; 3  28
.endm

        .section .text.c64_fx_turn,"ax",@progbits
        .globl  c64_fx_turn
; c64_fx_turn(out: *mut [i8; 9] in __rc2/3, sine: *const [u8; 256] in __rc4/5 (fx::sine(128, 127)),
; x: u8 in A, y: u8 in X, z: u8 in __rc6): Rz Ry Rx, 9 entries; 14 products.
c64_fx_turn:
        tay
        SINCOS  __rc7, __rc8
        txa
        tay
        SINCOS  __rc9, __rc10
        ldy     __rc6
        SINCOS  __rc11, __rc12
        PT      __rc7, __rc9
        sta     __rc13
        PT      __rc8, __rc9
        sta     __rc14
        ldy     #0
        PT      __rc10, __rc12                  ; r00 = cy cz
        sta     (__rc2),y
        iny
        PT      __rc8, __rc11                  ; r01 = sx sy cz - cx sz
        sta     __rc15
        PT      __rc13, __rc12
        sec
        sbc     __rc15
        KEEP
        PT      __rc7, __rc11                  ; r02 = cx sy cz + sx sz
        sta     __rc15
        PT      __rc14, __rc12
        clc
        adc     __rc15
        KEEP
        PT      __rc10, __rc11                  ; r10 = cy sz
        sta     (__rc2),y
        iny
        PT      __rc8, __rc12                  ; r11 = sx sy sz + cx cz
        sta     __rc15
        PT      __rc13, __rc11
        clc
        adc     __rc15
        KEEP
        PT      __rc7, __rc12                  ; r12 = cx sy sz - sx cz
        sta     __rc15
        PT      __rc14, __rc11
        sec
        sbc     __rc15
        KEEP
        lda     #0                      ; r20 = -sy
        sec
        sbc     __rc9
        sta     (__rc2),y
        iny
        PT      __rc7, __rc10                  ; r21 = sx cy
        sta     (__rc2),y
        iny
        PT      __rc8, __rc10                  ; r22 = cx cy
        sta     (__rc2),y
        rts
