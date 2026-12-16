; c64-fx: a rotozoomer in characters: a texture of 16 x 16 texels, turned and scaled, a texel per cell
; (docs/effects/rotozoomer.md, ADR 0072). No exact cycle: it writes into a screen (or the colour RAM),
; best into the one the VIC doesn't show.
;
; Texture positions are bytes in 4.4 fixed point: the high 4 bits the texel (0 to 15), the low 4 bits
; sixteenths of one. A byte wraps at 256, the texture at 16 texels: the same thing. The cell in column c
; of row r reads
;   u = XU[c] + U(r),  v = XV[c] + V(r),  texel TEX[(v & $F0) | (u >> 4)]
; XU and XV: the columns' steps (c times the step along a row), U(r) and V(r) the row's start, both
; filled each picture by c64_fx_roto_draw from the sine and cosine of the angle and the scale.
;
; The code is written by c64_fx_roto_make, once: one routine for the cells of a row, per 6 rows, and
; a driver. A cell:
;       lda     XU+c            ; 4
;       adc     __rc4           ; 3  U(r): the row's start, high byte
;       tax                     ; 2
;       lda     XV+c            ; 4
;       adc     __rc5           ; 3
;       and     #$f0            ; 2
;       ora     NIB,x           ; 4  x >> 4 (NIB at a multiple of 256)
;       tax                     ; 2
;       lda     TEX,x           ; 4  (TEX at a multiple of 256)
;       sta     base+c,y        ; 5  33 cycles, 23 bytes
; Y is 40 times the row's place in its group of 6 (0 to 200): one routine writes 6 rows, base being
; the group's first. No CLC between the sums: a carry adds 1/16 of a texel to the next one (the test's
; model counts it). The driver, for each row:
;       ldy     #40 * (r % 6)   ; 2
;       jsr     row(r / 6)      ; 6 + the row + 6 (RTS)
;       clc                     ; 2  then U += RU, V += RV in 16 bits: 46 cycles with the CLCs
;
; The work area (src/roto.rs lays it out, at a multiple of 256):
;   $000 TEX (256)   $100 NIB (256)   $200 XU (40)   $228 XV (40)
;   $250 ULO  $251 VLO  $252 RULO  $253 RUHI  $254 RVLO  $255 RVHI  $256 DRV (2: the driver's address)
;   $260 the code

        .include "imag.inc"

; c64_fx_roto_make's parameters (repr(C)):
M_TARGET = 0    ; 2: the top left cell
M_AREA = 2      ; 1: the work area's page
M_COLUMNS = 3   ; 1: 1 to 40
M_ROWS = 4      ; 1: 1 to 25

; c64_fx_roto_draw's parameters (repr(C)):
D_SIN = 0       ; 1: sine of the angle, -127 to 127 (a byte, two's complement)
D_COS = 1       ; 1: its cosine
D_STEP = 2      ; 1: sixteenths of a texel a cell, 1 to 127
D_U = 3         ; 1: the middle cell's place in the texture, 4.4
D_V = 4         ; 1
D_HC = 5        ; 1: the middle cell's column
D_HR = 6        ; 1: and row
D_AREA = 7      ; 1
D_COLUMNS = 8   ; 1
D_FILL = 9      ; 1: entries of XU and XV to fill: the columns, and hr + 1 at least

XU = $00        ; in the area's page 2
XV = $28
ULO = $50
VLO = $51
RULO = $52
RUHI = $53
RVLO = $54
RVHI = $55
DRV = $56
CODE = $60

; Writes A at (__rc6),y and moves on.
.macro EMIT
        sta     (__rc6),y
        iny
.endm

        .section .bss.c64_fx_roto,"aw",@nobits
; The address of each routine for 6 rows: 5 at most.
rows:   .zero   10

        .section .text.c64_fx_roto_make,"ax",@progbits
        .globl  c64_fx_roto_make
; c64_fx_roto_make(make: *const Make in __rc2/3) -> u16 (A low, X high): writes NIB and the code,
; returns the address after the code. Changes A, X, Y, __rc2 to __rc19.
;   __rc6/7 where the next byte goes; __rc8/9 the base of the group of rows; __rc10 the area's page;
;   __rc11 columns; __rc12 rows; __rc13 the group (times 2); __rc14 the column, then Y of the driver's
;   row; __rc15 the area's page 2; __rc16 page 1; __rc17 rows left; __rc18 the row.
; Once per area: no cycle counts.
c64_fx_roto_make:
        ldy     #M_TARGET
        lda     (__rc2),y
        sta     __rc8
        iny
        lda     (__rc2),y
        sta     __rc9
        iny
        lda     (__rc2),y               ; M_AREA
        sta     __rc10
        clc
        adc     #1
        sta     __rc16
        sta     __rc7
        adc     #1
        sta     __rc15
        iny
        lda     (__rc2),y               ; M_COLUMNS
        sta     __rc11
        iny
        lda     (__rc2),y               ; M_ROWS
        sta     __rc12
        sta     __rc17
; NIB: x >> 4.
        lda     #0
        sta     __rc6
        tay
1:      tya
        lsr
        lsr
        lsr
        lsr
        sta     (__rc6),y
        iny
        bne     1b
; The routines for the rows, one per 6.
        lda     __rc15
        sta     __rc7
        lda     #CODE
        sta     __rc6
        lda     #0
        sta     __rc13
.Lgroup:
        ldx     __rc13
        lda     __rc6
        sta     rows,x
        lda     __rc7
        sta     rows+1,x
        lda     #0
        sta     __rc14
.Lcell:
        ldy     #0
        lda     #$ad                    ; lda XU+c
        EMIT
        lda     __rc14
        EMIT
        lda     __rc15
        EMIT
        lda     #$65                    ; adc __rc4
        EMIT
        lda     #__rc4
        EMIT
        lda     #$aa                    ; tax
        EMIT
        lda     #$ad                    ; lda XV+c
        EMIT
        lda     __rc14
        clc
        adc     #XV
        EMIT
        lda     __rc15
        EMIT
        lda     #$65                    ; adc __rc5
        EMIT
        lda     #__rc5
        EMIT
        lda     #$29                    ; and #$f0
        EMIT
        lda     #$f0
        EMIT
        lda     #$1d                    ; ora NIB,x
        EMIT
        lda     #0
        EMIT
        lda     __rc16
        EMIT
        lda     #$aa                    ; tax
        EMIT
        lda     #$bd                    ; lda TEX,x
        EMIT
        lda     #0
        EMIT
        lda     __rc10
        EMIT
        lda     #$99                    ; sta base+c,y
        EMIT
        lda     __rc14
        clc
        adc     __rc8
        EMIT
        lda     #0
        adc     __rc9
        EMIT
        jsr     advance
        inc     __rc14
        lda     __rc14
        cmp     __rc11
        beq     2f
        jmp     .Lcell
2:      ldy     #0
        lda     #$60                    ; rts
        EMIT
        jsr     advance
        lda     __rc8                   ; the next group: 240 cells further
        clc
        adc     #240
        sta     __rc8
        bcc     3f
        inc     __rc9
3:      inc     __rc13
        inc     __rc13
        lda     __rc17
        sec
        sbc     #6
        sta     __rc17
        beq     .Ldriver
        bcc     .Ldriver
        jmp     .Lgroup
; The driver: its address into DRV.
.Ldriver:
        lda     #0
        sta     __rc8
        lda     __rc15
        sta     __rc9
        ldy     #DRV
        lda     __rc6
        sta     (__rc8),y
        iny
        lda     __rc7
        sta     (__rc8),y
        lda     #0
        sta     __rc13                  ; the group, times 2
        sta     __rc14                  ; Y: 40 times the row's place in the group
        sta     __rc18                  ; the row
.Lrow:
        ldy     #0
        lda     #$a0                    ; ldy #40 * (r % 6)
        EMIT
        lda     __rc14
        EMIT
        lda     #$20                    ; jsr row(r / 6)
        EMIT
        ldx     __rc13
        lda     rows,x
        EMIT
        lda     rows+1,x
        EMIT
; Then U += RU, V += RV from the template, page 2 of the area where it says $ff.
        ldx     #0
4:      lda     advance_rows,x
        cmp     #$ff
        bne     5f
        lda     __rc15
5:      EMIT
        inx
        cpx     #ADVANCE_LEN
        bne     4b
        jsr     advance
        lda     __rc14
        clc
        adc     #40
        cmp     #240
        bne     6f
        inc     __rc13
        inc     __rc13
        lda     #0
6:      sta     __rc14
        inc     __rc18
        lda     __rc18
        cmp     __rc12
        beq     7f
        jmp     .Lrow
7:      ldy     #0
        lda     #$60                    ; rts
        EMIT
        jsr     advance
        lda     __rc6
        ldx     __rc7
        rts

; __rc6/7 += Y: past the bytes just written.
advance:
        tya
        clc
        adc     __rc6
        sta     __rc6
        bcc     1f
        inc     __rc7
1:      rts

        .section .rodata.c64_fx_roto,"a",@progbits
; After each row, in the driver ($ff: the area's page 2):
;       clc / lda ULO / adc RULO / sta ULO / lda __rc4 / adc RUHI / sta __rc4
;       clc / lda VLO / adc RVLO / sta VLO / lda __rc5 / adc RVHI / sta __rc5 / clc
; 2+4+4+4+3+4+3 + 2+4+4+4+3+4+3 + 2 = 46 cycles.
advance_rows:
        .byte   $18, $ad, ULO, $ff, $6d, RULO, $ff, $8d, ULO, $ff, $a5, __rc4, $6d, RUHI, $ff, $85, __rc4
        .byte   $18, $ad, VLO, $ff, $6d, RVLO, $ff, $8d, VLO, $ff, $a5, __rc5, $6d, RVHI, $ff, $85, __rc5
        .byte   $18
ADVANCE_LEN = . - advance_rows

        .section .bss.c64_fx_roto_draw,"aw",@nobits
; In 1/4096 of a texel (the high byte 4.4): the step along a row.
du:     .zero   2
dv:     .zero   2

        .section .text.c64_fx_roto_draw,"ax",@progbits
        .globl  c64_fx_roto_draw
; c64_fx_roto_draw(draw: *const Draw in __rc2/3): works out the steps, fills XU and XV, from them the
; top left cell's place, sets the step from row to row (RU = -DV, RV = DU: square cells, turned by
; 90 degrees), runs the driver. Changes A, X, Y, __rc2 to __rc15. Writes into its own code: not
; reentrant.
;   __rc8/9 the area's page 2; __rc10 to __rc14 sums and products; __rc15 the step.
c64_fx_roto_draw:
        ldy     #D_STEP                 ; 2
        lda     (__rc2),y               ; 5
        sta     __rc15                  ; 3
        ldy     #D_COS                  ; 2
        lda     (__rc2),y               ; 5
        jsr     scaled                  ; 6
        sta     du+1                    ; 4
        lda     __rc12                  ; 3
        sta     du                      ; 4
        ldy     #D_SIN                  ; 2
        lda     (__rc2),y               ; 5
        jsr     scaled                  ; 6
        sta     dv+1                    ; 4
        lda     __rc12                  ; 3
        sta     dv                      ; 4
; The area, the entries to fill, the steps into the loop and the area.
        ldy     #D_AREA                 ; 2
        lda     (__rc2),y               ; 5
        clc                             ; 2
        adc     #2                      ; 2
        sta     __rc9                   ; 3
        sta     .Lxu+2                  ; 4
        sta     .Lxv+2                  ; 4
        sta     .Ljmp+2                 ; 4
        lda     #0                      ; 2
        sta     __rc8                   ; 3
        ldy     #D_FILL                 ; 2
        lda     (__rc2),y               ; 5
        sta     .Lcols+1                ; 4
        lda     du                      ; 4
        sta     .Ldulo+1                ; 4
        ldy     #RVLO                   ; 2
        sta     (__rc8),y               ; 6  RV = DU
        lda     du+1                    ; 4
        sta     .Lduhi+1                ; 4
        ldy     #RVHI                   ; 2
        sta     (__rc8),y               ; 6
        lda     dv                      ; 4
        sta     .Ldvlo+1                ; 4
        lda     dv+1                    ; 4
        sta     .Ldvhi+1                ; 4
        sec                             ; 2  RU = -DV
        lda     #0                      ; 2
        sbc     dv                      ; 4
        ldy     #RULO                   ; 2
        sta     (__rc8),y               ; 6
        lda     #0                      ; 2
        sbc     dv+1                    ; 4
        ldy     #RUHI                   ; 2
        sta     (__rc8),y               ; 6
; XU[c], XV[c]: the high bytes of c * DU and c * DV.
        lda     #0                      ; 2
        sta     __rc10                  ; 3
        sta     __rc11                  ; 3
        sta     __rc12                  ; 3
        sta     __rc13                  ; 3
        tay                             ; 2
.Lfill:
        lda     __rc11                  ; 3
.Lxu:   sta     $0200+XU,y              ; 5
        lda     __rc13                  ; 3
.Lxv:   sta     $0200+XV,y              ; 5
        lda     __rc10                  ; 3
        clc                             ; 2
.Ldulo: adc     #0                      ; 2
        sta     __rc10                  ; 3
        lda     __rc11                  ; 3
.Lduhi: adc     #0                      ; 2
        sta     __rc11                  ; 3
        lda     __rc12                  ; 3
        clc                             ; 2
.Ldvlo: adc     #0                      ; 2
        sta     __rc12                  ; 3
        lda     __rc13                  ; 3
.Ldvhi: adc     #0                      ; 2
        sta     __rc13                  ; 3
        iny                             ; 2
.Lcols: cpy     #0                      ; 2
        bne     .Lfill                  ; 3/2  59 cycles a column
; The top left cell, from the middle one at (u, v): back hc cells along the row, hr rows up (a row
; further is (-dv, du)). The products are XU and XV at hc and hr, high bytes only: the place is off
; by 2/16 of a texel at most, and nothing is multiplied.
;   high bytes: u0 = u - XU[hc] + XV[hr], v0 = v - XV[hc] - XU[hr]; low bytes 0.
        ldy     #D_HC                   ; 2
        lda     (__rc2),y               ; 5
        sta     __rc10                  ; 3  hc
        ldy     #D_HR                   ; 2
        lda     (__rc2),y               ; 5
        sta     __rc11                  ; 3  hr
        ldy     #D_V                    ; 2
        lda     (__rc2),y               ; 5
        sta     __rc13                  ; 3  v
        ldy     #D_U                    ; 2
        lda     (__rc2),y               ; 5
        ldy     __rc10                  ; 3
        sec                             ; 2
        sbc     (__rc8),y               ; 5  - XU[hc]
        sta     __rc12                  ; 3
        lda     __rc11                  ; 3
        clc                             ; 2
        adc     #XV                     ; 2
        tay                             ; 2
        lda     __rc12                  ; 3
        clc                             ; 2
        adc     (__rc8),y               ; 5  + XV[hr]
        sta     __rc4                   ; 3  the first row's U, high byte
        lda     __rc10                  ; 3
        clc                             ; 2
        adc     #XV                     ; 2
        tay                             ; 2
        lda     __rc13                  ; 3
        sec                             ; 2
        sbc     (__rc8),y               ; 5  - XV[hc]
        ldy     __rc11                  ; 3
        sec                             ; 2
        sbc     (__rc8),y               ; 5  - XU[hr]
        sta     __rc5                   ; 3  V, high byte
        lda     #0                      ; 2
        ldy     #ULO                    ; 2
        sta     (__rc8),y               ; 6
        ldy     #VLO                    ; 2
        sta     (__rc8),y               ; 6
        clc                             ; 2  for the first row's first cell
.Ljmp:  jmp     ($0200+DRV)             ; 5  the driver's RTS returns to the caller

; A, __rc12 = A (a signed byte, -127 to 127) * __rc15 * 2 (high, low): a step in 1/4096 of a texel.
; 8 x 8 bits by shifting and adding: about 170 cycles (counted).
scaled:
        sta     __rc11                  ; 3  the sign (N still from the load before the call)
        bpl     1f                      ; 2/3
        eor     #$ff                    ; 2
        clc                             ; 2
        adc     #1                      ; 2
1:      sta     __rc10                  ; 3  |A|, the multiplicand
        lda     __rc15                  ; 3
        sta     __rc12                  ; 3  the multiplier; the low byte comes in from the top
        lda     #0                      ; 2
        ldx     #8                      ; 2
        lsr     __rc12                  ; 5
2:      bcc     3f                      ; 2/3
        clc                             ; 2
        adc     __rc10                  ; 3
3:      ror                             ; 2
        ror     __rc12                  ; 5
        dex                             ; 2
        bne     2b                      ; 3/2  17 to 19 a bit
        asl     __rc12                  ; 5  times 2
        rol                             ; 2
        bit     __rc11                  ; 3
        bpl     4f                      ; 2/3
        tax                             ; 2  negative: A, __rc12 = -(A, __rc12)
        sec                             ; 2
        lda     #0                      ; 2
        sbc     __rc12                  ; 3
        sta     __rc12                  ; 3
        txa                             ; 2
        eor     #$ff                    ; 2
        adc     #0                      ; 2  carry from the low byte
4:      rts                             ; 6
