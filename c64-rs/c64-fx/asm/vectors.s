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

; c64_fx_project(job: *const Job in __rc2/3): see vectors.rs. As Codebase64's base:3d_rotation does it:
; each coordinate of a turned point is a sum of 3 products of an entry m of the turn and a coordinate c,
; m * c / 127 = g(c + m) - g(c - m) with g(x) = round(x * x / 508) (the table g2, within 1). The turn's
; entries are written into the operands of the lookups once per call, so each product is two lookups,
; the coordinate (with 128 added: eor #$80) as the index:
;       lda     g2+127+m,x      ; 4/5  g(c + m)
;       sec                     ; 2
;       sbc     g2+127-m,x      ; 4/5  - g(c - m)
; x in X and y in Y for the two products of a row; the z products first, into the rows' last ADC.
; Then the perspective: q * f / 64 with f = near[q.z] (0 to 127, the Projection's table), squares again:
; (q + f)^2 / 256 - (q - f)^2 / 256 (the tables p1 and p2, within 1), with f written into the operands.
; 277 to 300 cycles a point (measured 281); the first version, with exact 16-bit products and their signs, took 764.

        .section .rodata.c64_fx_persp,"a",@progbits
        .p2align 8
; p1[i] = (i - 128)^2 / 256 and p2[i] = (i - 255)^2 / 256, rounded; indexes up to 382 are used.
p1:
        .set    i, 0
        .rept   512
        .byte   (((i - 128) * (i - 128) + 128) / 256) & 255
        .set    i, i + 1
        .endr
p2:
        .set    i, 0
        .rept   512
        .byte   (((i - 255) * (i - 255) + 128) / 256) & 255
        .set    i, i + 1
        .endr

; A z product, Y = z + 128: m_k z / 127 + 128 into row \r's last ADC.
.macro ZT k, r
.Lgp_\k: lda    g2,y                    ; 4/5  g(z + m)
        sec                             ; 2
.Lgm_\k: sbc    g2,y                    ; 4/5  - g(z - m)
        eor     #$80                    ; 2  + 128: the row comes out as an index
        sta     .Lz_\r+1                ; 4  16 to 18
.endm

; A row: m_a x + m_b y (X = x + 128, Y = y + 128) + the z product: q + 128 in A.
.macro ROW a, b, r
.Lgp_\a: lda    g2,x                    ; 4/5
        sec                             ; 2
.Lgm_\a: sbc    g2,x                    ; 4/5  m_a x / 127
        clc                             ; 2
.Lgp_\b: adc    g2,y                    ; 4/5
        sec                             ; 2
.Lgm_\b: sbc    g2,y                    ; 4/5  + m_b y / 127
        clc                             ; 2
.Lz_\r: adc     #0                      ; 2  + m z / 127 + 128: 26 to 30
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
        iny                             ; entry k: the low bytes 127 + m and 127 - m
        lda     (__rc2),y
        clc
        adc     #127
        sta     .Lgp_\k+1
        eor     #$ff                    ; 128 - m
        sec
        sbc     #1
        sta     .Lgm_\k+1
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
        ldy     #2                      ; 2
        lda     (__rc4),y               ; 5  z
        eor     #$80                    ; 2
        tay                             ; 2
        ZT      2, 0
        ZT      5, 1
        ZT      8, 2                    ;    48 to 54
        ldy     #0                      ; 2
        lda     (__rc4),y               ; 5  x
        eor     #$80                    ; 2
        tax                             ; 2
        iny                             ; 2
        lda     (__rc4),y               ; 5  y
        eor     #$80                    ; 2
        tay                             ; 2  22
        ROW     0, 1, 0
        sta     __rc8                   ; 3  q.x + 128
        ROW     3, 4, 1
        sta     __rc9                   ; 3  q.y + 128
        ROW     6, 7, 2
        tax                             ; 2  q.z + 128
.Lnear: lda     $ffff,x                 ; 4/5  f = near[q.z], the table written in above
        sta     .Lp1x+1                 ; 4
        sta     .Lp1y+1                 ; 4
        eor     #$7f                    ; 2  127 - f
        sta     .Lp2x+1                 ; 4
        sta     .Lp2y+1                 ; 4  24 to 25
        ldx     __rc8                   ; 3
.Lp1x:  lda     p1,x                    ; 4/5  (q + f)^2 / 256
        sec                             ; 2
.Lp2x:  sbc     p2,x                    ; 4/5  - (q - f)^2 / 256: q f / 64
        clc                             ; 2
        adc     __rc16                  ; 3  + the middle
        ldy     #0                      ; 2
        sta     (__rc6),y               ; 6  26 to 28
        ldx     __rc9                   ; 3
.Lp1y:  lda     p1,x                    ; 4/5
        sec                             ; 2
.Lp2y:  sbc     p2,x                    ; 4/5
        clc                             ; 2
        adc     __rc17                  ; 3
        iny                             ; 2
        sta     (__rc6),y               ; 6  26 to 28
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
        jmp     .Lpoint                 ; 3  277 a point, one more for each of 23 table reads in the next page
5:      rts

; A signed product of two bytes in zero page (as c64_fx_mul): the low byte into \lo, the high byte in A.
.macro SMUL a, b, lo
        lda     \a                      ; 3
        sta     .Ls1\@+1                ; 4
        sta     .Ls3\@+1                ; 4
        eor     #$ff                    ; 2
        sta     .Ls2\@+1                ; 4
        sta     .Ls4\@+1                ; 4
        ldx     \b                      ; 3
        sec                             ; 2
.Ls1\@: lda     sq1_lo,x                ; 4/5
.Ls2\@: sbc     sq2_lo,x                ; 4/5
        sta     \lo                     ; 3
.Ls3\@: lda     sq1_hi,x                ; 4/5
.Ls4\@: sbc     sq2_hi,x                ; 4/5
        bit     \a                      ; 3  a < 0: - b
        bpl     1f                      ; 3/2
        sec                             ; 2
        sbc     \b                      ; 3
1:      bit     \b                      ; 3  b < 0: - a
        bpl     2f                      ; 3/2
        sec                             ; 2
        sbc     \a                      ; 3  about 60
2:
.endm

; A difference of a coordinate, Y its place: (__rc2),y - \a into \d; to .Lbig if it doesn't fit a byte.
.macro DIFF a, d
        lda     (__rc2),y               ; 5
        sec                             ; 2
        sbc     \a                      ; 3
        bcc     1f                      ; 2/3  below 0
        bmi     .Lbig                   ; 2  128 or more
        bpl     2f                      ; 3
1:      bpl     .Lbig                   ; 2  below -128
2:      sta     \d                      ; 3  about 18
.endm

; The same, halved: the 9 bits of the difference (the carry is its sign, inverted) one place down.
.macro HALF a, d
        lda     (__rc2),y               ; 5
        sec                             ; 2
        sbc     \a                      ; 3
        ror                             ; 2
        eor     #$80                    ; 2
        sta     \d                      ; 3
.endm

        .section .text.c64_fx_facing,"ax",@progbits
        .globl  c64_fx_facing
; c64_fx_facing(points: *const [u8; 2] in __rc2/3, faces: *const [u8; 3] in __rc4/5, count: u8 in A, 1
; to 15, points: u8 in X) -> u16: bit i set when face i's corners a, b, c turn clockwise on the canvas (y
; down), (b - a) x (c - a) > 0, as Codebase64's base:backface_culling. Exact while the differences fit a
; byte, else all four halved. Bit 15: a face names a point that isn't there. The faces from the last, the
; bits shifted in.
;   __rc6 faces, __rc7 points, __rc8/9 the bits, __rc15 the face's first byte, __rc12-14 its corners * 2,
;   __rc16/17 a's x and y, __rc18/19 b - a, __rc10/11 c - a, then the products.
c64_fx_facing:
        sta     __rc6
        stx     __rc7
        asl                             ; 3 count - 3: the last face
        adc     __rc6
        sec
        sbc     #3
        sta     __rc15
        lda     #0
        sta     __rc8
        sta     __rc9
        beq     .Lface                  ; always (A = 0)
.Lbad:  lda     #0                      ; in reach of the checks below
        ldx     #$80
        rts
.Lface:
        ldy     __rc15                  ; 3
        lda     (__rc4),y               ; 5  a
        cmp     __rc7                   ; 3
        bcs     .Lbad                   ; 2
        asl                             ; 2
        sta     __rc12                  ; 3
        iny                             ; 2
        lda     (__rc4),y               ; 5  b
        cmp     __rc7                   ; 3
        bcs     .Lbad                   ; 2
        asl                             ; 2
        sta     __rc13                  ; 3
        iny                             ; 2
        lda     (__rc4),y               ; 5  c
        cmp     __rc7                   ; 3
        bcs     .Lbad                   ; 2
        asl                             ; 2
        sta     __rc14                  ; 3  50
        ldy     __rc12                  ; 3
        lda     (__rc2),y               ; 5
        sta     __rc16                  ; 3  a's x
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc17                  ; 3  a's y
        ldy     __rc13                  ; 3
        DIFF    __rc16, __rc18          ;    b - a
        iny                             ; 2
        DIFF    __rc17, __rc19
        ldy     __rc14                  ; 3
        DIFF    __rc16, __rc10          ;    c - a
        iny                             ; 2
        DIFF    __rc17, __rc11
        jmp     .Lsized                 ; 3
.Lbig:                                  ; too far apart for bytes: all four halved
        ldy     __rc13
        HALF    __rc16, __rc18
        iny
        HALF    __rc17, __rc19
        ldy     __rc14
        HALF    __rc16, __rc10
        iny
        HALF    __rc17, __rc11
.Lsized:
        SMUL    __rc18, __rc11, __rc16  ;    (b - a).x (c - a).y
        sta     __rc17                  ; 3
        SMUL    __rc19, __rc10, __rc12  ;    (b - a).y (c - a).x
        sta     __rc13                  ; 3
        lda     __rc16                  ; 3  the first - the second: > 0 is clockwise
        sec                             ; 2
        sbc     __rc12                  ; 3
        sta     __rc12                  ; 3
        lda     __rc17                  ; 3
        sbc     __rc13                  ; 3
        bmi     .Lback                  ; 2/3
        bne     .Lfront                 ; 2/3
        lda     __rc12                  ; 3
        beq     .Lback                  ; 2/3  0: edge on
.Lfront:
        sec                             ; 2
        bcs     .Lbit                   ; 3
.Lback: clc                             ; 2
.Lbit:  rol     __rc8                   ; 5
        rol     __rc9                   ; 5
        lda     __rc15                  ; 3  the face before
        sec                             ; 2
        sbc     #3                      ; 2
        sta     __rc15                  ; 3
        bcc     1f                      ; 2/3
        jmp     .Lface                  ; 3  about 340 a face (measured 343)
1:      lda     __rc8
        ldx     __rc9
        rts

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
