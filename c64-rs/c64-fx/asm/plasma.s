; c64-fx: plasma: every cell of an area of the screen gets a value from two waves, 50 times a second
; (docs/effects/plasma.md, ADR 0071). No exact cycle: it writes into the screen or the colour RAM, and
; the VIC shows what is there.
;
; The value of the cell in row r, column c:
;   v = X[c + S[r]] + Y[r] + cycle   (mod 256), then P[v] if there is a palette.
; X: 256 values along a line (the user samples waves into it); S: each row's shift into X, which bends
; the plasma diagonally for free (an index register does it); Y: each row's value.
;
; The code is written by c64_fx_plasma_make, once, for the area's size and place: no loop, no
; counter, every address in the instructions themselves. Each row:
;       ldy     S+r             ; 4  the row's shift
;       lda     Y+r             ; 4
;       clc                     ; 2
;       adc     __rc5           ; 3  + cycle
;       sta     __rc4           ; 3
;       clc                     ; 2  18 cycles, 12 bytes
; and each cell:
;       lda     X+c,y           ; 4  X is at a multiple of 256: no page crossed while c + S[r] < 256
;       adc     __rc4           ; 3
;       tax                     ; 2  with a palette only
;       lda     P,x             ; 4  with a palette only (P at a multiple of 256)
;       sta     target+40r+c    ; 4  11 cycles and 8 bytes, 17 and 12 with a palette
; No CLC in a cell: where a cell's sum passes 255, the carry goes into the next cell of the row, one
; more. A plasma doesn't show it (and the test's model counts it); it saves 2 cycles of 11.
;
; The work area (src/plasma.rs lays it out, at a multiple of 256):
;   $000 X (256 bytes)   $100 P, the palette (256)   $200 Y (32)   $220 S (32)   $240 the code

        .include "imag.inc"

; The parameters, as src/plasma.rs lays them out (repr(C)):
TARGET = 0      ; 2: the address of the top left cell
AREA = 2        ; 1: the work area's page
COLUMNS = 3     ; 1: 1 to 40
ROWS = 4        ; 1: 1 to 25
PALETTE = 5     ; 1: 0 without, 1 with

CODE = $40      ; the code's address in the area's page 2

        .section .text.c64_fx_plasma_make,"ax",@progbits
        .globl  c64_fx_plasma_make
; c64_fx_plasma_make(make: *const Make in __rc2/3) -> u16 (A low, X high): writes the code, returns
; the address after it. Changes A, X, Y, __rc2 to __rc17.
;   __rc6/7 where the next instruction goes; __rc8/9 the row's first cell; __rc10 the row;
;   __rc11 the column; __rc12 X's page; __rc13 the page of Y and S; __rc14 columns; __rc15 rows;
;   __rc16 with a palette; __rc17 P's page.
; Once per area: no cycle counts, about 30 cycles per byte written.
c64_fx_plasma_make:
        ldy     #TARGET
        lda     (__rc2),y
        sta     __rc8
        iny
        lda     (__rc2),y
        sta     __rc9
        iny
        lda     (__rc2),y               ; AREA
        sta     __rc12
        clc
        adc     #1
        sta     __rc17
        adc     #1
        sta     __rc13
        sta     __rc7
        lda     #CODE
        sta     __rc6
        iny
        lda     (__rc2),y               ; COLUMNS
        sta     __rc14
        iny
        lda     (__rc2),y               ; ROWS
        sta     __rc15
        iny
        lda     (__rc2),y               ; PALETTE
        sta     __rc16
        lda     #0
        sta     __rc10
.Lrow:
        ldy     #0
        lda     #$ac                    ; ldy S+r
        sta     (__rc6),y
        iny
        lda     __rc10
        ora     #$20
        sta     (__rc6),y
        iny
        lda     __rc13
        sta     (__rc6),y
        iny
        lda     #$ad                    ; lda Y+r
        sta     (__rc6),y
        iny
        lda     __rc10
        sta     (__rc6),y
        iny
        lda     __rc13
        sta     (__rc6),y
        iny
        lda     #$18                    ; clc
        sta     (__rc6),y
        iny
        lda     #$65                    ; adc __rc5
        sta     (__rc6),y
        iny
        lda     #__rc5
        sta     (__rc6),y
        iny
        lda     #$85                    ; sta __rc4
        sta     (__rc6),y
        iny
        lda     #__rc4
        sta     (__rc6),y
        iny
        lda     #$18                    ; clc
        sta     (__rc6),y
        iny
        jsr     .Ladvance
        lda     #0
        sta     __rc11
.Lcell:
        ldy     #0
        lda     #$b9                    ; lda X+c,y
        sta     (__rc6),y
        iny
        lda     __rc11
        sta     (__rc6),y
        iny
        lda     __rc12
        sta     (__rc6),y
        iny
        lda     #$65                    ; adc __rc4
        sta     (__rc6),y
        iny
        lda     #__rc4
        sta     (__rc6),y
        iny
        lda     __rc16
        beq     1f
        lda     #$aa                    ; tax
        sta     (__rc6),y
        iny
        lda     #$bd                    ; lda P,x
        sta     (__rc6),y
        iny
        lda     #0
        sta     (__rc6),y
        iny
        lda     __rc17
        sta     (__rc6),y
        iny
1:      lda     #$8d                    ; sta target+40r+c
        sta     (__rc6),y
        iny
        lda     __rc11
        clc
        adc     __rc8
        sta     (__rc6),y
        iny
        lda     #0
        adc     __rc9
        sta     (__rc6),y
        iny
        jsr     .Ladvance
        inc     __rc11
        lda     __rc11
        cmp     __rc14
        bne     .Lcell
        lda     __rc8                   ; the next row: 40 cells further
        clc
        adc     #40
        sta     __rc8
        bcc     2f
        inc     __rc9
2:      inc     __rc10
        lda     __rc10
        cmp     __rc15
        beq     3f
        jmp     .Lrow
3:      ldy     #0
        lda     #$60                    ; rts
        sta     (__rc6),y
        iny
        jsr     .Ladvance
        lda     __rc6
        ldx     __rc7
        rts

; __rc6/7 += Y: past the instructions just written.
.Ladvance:
        tya
        clc
        adc     __rc6
        sta     __rc6
        bcc     1f
        inc     __rc7
1:      rts

        .section .text.c64_fx_plasma_draw,"ax",@progbits
        .globl  c64_fx_plasma_draw
; c64_fx_plasma_draw(cycle: u8 in A, area: u8 in X, the work area's page): runs the code. Changes A,
; X, Y, __rc4, __rc5. Writes its own jump: not reentrant.
c64_fx_plasma_draw:
        sta     __rc5                   ; 3
        inx                             ; 2
        inx                             ; 2
        stx     .Lcall+2                ; 4
.Lcall: jmp     $0240                   ; 3  the code's RTS returns to the caller: 14 cycles here
