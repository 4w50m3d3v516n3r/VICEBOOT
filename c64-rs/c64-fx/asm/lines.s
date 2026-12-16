; c64-fx: fast lines for vector graphics, in a canvas of characters (docs/effects/lines.md, ADR 0073).
;
; The canvas is `columns` x `rows` characters of a character set, codes 0 to columns * rows - 1 numbered
; down the columns: column c, row r is code c * rows + r. So each column of characters is one strip of
; 8 * rows bytes, and the byte with dot (x, y) is at  base[x >> 3] + y : Y walks the lines, and a step to
; the next column adds the stride, 8 * rows. Dot x & 7 is bit 7 - (x & 7).
;
; Bresenham, with the long side counted by the code itself:
;
; Flat lines (dx >= dy) always run to the right; Y steps down (iny) or up (dey), two copies. In the line's
; last column each of the 8 dots of a byte has its own code (15 bytes), the error in X, the carry set on entry:
;       lda     (PTR),y         ; 5
;       ora     #dot            ; 2
;       sta     (PTR),y         ; 6
;       txa                     ; 2
;       sbc     DY              ; 3  error - dy
;       bcs     1f              ; 3/2  still >= 0: no step down
;       adc     DX              ; 3  (carry clear) + dx: carry set again
;       iny                     ; 2  (dey going up)
; 1:    tax                     ; 2  23 cycles a dot, 27 with a step
; with one more byte after each dot: NOP, or the RTS that ends the line at its last dot (written in for each
; line): no counting for each dot. The columns before collect their dots: see FLATS below.
;
; Steep lines (dy > dx) always run down; the dot moves right or left, two copies. Y runs up to 0: the
; pointer is set that much lower, so the end costs a BEQ and no compare. The carry is set on entry, as
; for flat lines:
;       lda     (PTR),y         ; 5
;       ora     #dot            ; 2
;       sta     (PTR),y         ; 6
;       iny                     ; 2
;       beq     done            ; 2
;       txa                     ; 2
;       sbc     DX              ; 3  error - dx
;       tax                     ; 2
;       bcs     this dot        ; 3  27 cycles a dot
;       adc     DY              ; 3  (carry clear) + dy: carry set again
;       tax                     ; 2  on to the next dot: 31 cycles
; (one more where the byte is in the next page). A vertical line (dx = 0) has a loop of its own: 18 cycles
; a dot. A first version ended steep lines with CPY: 30 and 23 cycles (fx_lines).
;
; Not reentrant (written into for each line), not from an interrupt while the main program draws.

        .include "imag.inc"

; The registers, written directly: an alias (DX = __rc6) makes the assembler use absolute addressing.
;   __rc4/5 the byte's column, at line 0    __rc6 dx    __rc7 dy
;   __rc8 flat: dx - dy    __rc10 flat: columns to go before the last
;   __rc11, __rc12 x1, y1    __rc2, __rc3 x2, y2

        .section .bss.c64_fx_lines,"aw",@nobits
        .globl  c64_fx_lines_page
c64_fx_lines_page:
        .zero   1               ; the canvas's page (its set's address / 256), 0: none chosen yet
stride: .zero   1               ; 8 * rows
base_lo:
        .zero   32              ; each column's first byte
base_hi:
        .zero   32
slot:   .zero   1               ; 16 * the dot whose RTS is in the last copies
boxi:   .zero   1               ; 4 * the canvas's set (its page / 8): its box in boxes
boxes:  .zero   128             ; for each set: the box round what was drawn since its last clear: the
                                ; smallest x, the largest, the smallest y, the largest (255, 0, 255, 0: none)

; Flat lines: one dot of a byte. \mask the dot, \down iny or dey, \slot one more byte for the RTS.
.macro FLAT mask, down, slot
        lda     (__rc4),y         ; 5
        ora     #\mask          ; 2
        sta     (__rc4),y         ; 6
        txa                     ; 2
        sbc     __rc7              ; 3
        bcs     .Lf\@           ; 3/2
        adc     __rc6              ; 3
        .if     \down
        iny                     ; 2
        .else
        dey                     ; 2
        .endif
.Lf\@:  tax                     ; 2
        .if     \slot
        nop                     ; 2  or RTS: the line's last dot
        .endif
.endm

; The flat lines' columns before the last, Bitbreaker's way (Codebase64, base:lines): the dots of a byte
; are collected, and the byte written once, when the line steps up or down or leaves the byte. The error
; in A, the carry set. Each dot is a test, and chain s holds the tests of a byte whose dots began at s:
;       sbc     __rc7           ; 3  error - dy
;       bcc     S(s, k)         ; 2/3  below 0: a step after dot k
; 5 cycles a dot without a step. A step writes the dots s to k (the mask is known to the code):
; S(s, k): tax : lda #mask : jmp W(k), and W(k) writes, steps and already tests the next dot, with the
; error's two changes in one (+ dx - dy, the carry clear after the BCC):
;       ora     (__rc4),y       ; 5
;       sta     (__rc4),y       ; 6
;       iny                     ; 2  (dey going up)
;       txa                     ; 2
;       adc     __rc8           ; 3  + dx - dy
;       bcs     C(k)            ; 2/3  no step after dot k + 1: on in chain k + 1 (JMP)
;       tax                     ; 2
;       lda     #dot k + 1      ; 2  a step after it too: on into W(k + 1), 24 cycles a dot
; A step from a test costs 34 cycles, the next dot's test included. A byte without a step to its end:
; tax : lda #mask : jmp F, and F writes and takes the next column: 44 cycles. A flat line costs
; (8 * 5 + 44) / 8 = 10.5 cycles a dot (measured: 84 a column), 27.4 at 45 degrees (a step after every
; dot, 219 a column). A first version wrote each dot: 23 cycles, 27 with a step, 30.4 at 45 degrees.

; The step of Y: \up 0 iny, 1 dey.
.macro STEPY up
        .if     \up
        dey                             ; 2
        .else
        iny                             ; 2
        .endif
.endm

; The tests of a byte whose dots began at \s, and their steps.
.macro CHAIN up, s
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .if     \k >= \s
.Lt\up\()_\s\()_\k:
        sbc     __rc7                   ; 3  error - dy
        bcc     .Ls\up\()_\s\()_\k      ; 2/3  below 0: a step after dot k
        .endif
        .endr
        tax                             ; 2  no step to the byte's end: dots s to 7
        lda     #(255 >> \s)            ; 2
        jmp     .Lf\up                  ; 3
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .if     \k >= \s
.Ls\up\()_\s\()_\k:
        tax                             ; 2
        lda     #((255 >> \s) & (255 << (7 - \k)) & 255) ; 2  dots s to k
        jmp     .Lw\up\()_\k            ; 3
        .endif
        .endr
.endm

; After C(k): no step after dot k + 1, the next test is dot k + 2's in chain k + 1.
.macro CONT up, k, s, n
.Lc\up\()_\k:
        jmp     .Lt\up\()_\s\()_\n      ; 3
.endm

; All of a direction: \up 0 down, 1 up; \last its last column's code.
.macro FLATS up, last
; A step after dot k: write, step, test the next dot.
        .irp    k, 0, 1, 2, 3, 4, 5, 6
.Lw\up\()_\k:
        ora     (__rc4),y               ; 5/6
        sta     (__rc4),y               ; 6
        STEPY   \up                     ; 2
        txa                             ; 2
        adc     __rc8                   ; 3  + dx - dy: the next dot's error
        bcs     .Lc\up\()_\k            ; 2/3  no step after it
        tax                             ; 2
        lda     #(128 >> (\k + 1))      ; 2  a step after it too: on into the next W, 24 cycles a dot
        .endr
.Lw\up\()_7:                            ; a step after the byte's last dot: the next column
        ora     (__rc4),y               ; 5/6
        sta     (__rc4),y               ; 6
        STEPY   \up                     ; 2
        lda     __rc4                   ; 3
        clc                             ; 2
        adc     stride                  ; 4
        sta     __rc4                   ; 3
        bcc     1f                      ; 3/2
        inc     __rc5                   ; 5
1:      dec     __rc10                  ; 5
        beq     2f                      ; 2/3
        txa                             ; 2
        clc                             ; 2
        adc     __rc8                   ; 3  + dx - dy: dot 0's error
        bcs     .Lc\up\()_7            ; 2/3  no step after it
        tax                             ; 2
        lda     #$80                    ; 2
        jmp     .Lw\up\()_0            ; 3  51 with the step after dot 7
2:      txa                             ; 2  the last column: its code wants the error in X
        clc                             ; 2
        adc     __rc6                   ; 3  + dx: the carry set again
        tax                             ; 2
        jmp     \last                   ; 3
.Lc\up\()_7:
        jmp     .Lt\up\()_0_1          ; 3
        CONT    \up, 0, 1, 2
        CONT    \up, 1, 2, 3
        CONT    \up, 2, 3, 4
        CONT    \up, 3, 4, 5
        CONT    \up, 4, 5, 6
        CONT    \up, 5, 6, 7
.Lc\up\()_6:                            ; no step after dot 7: it alone
        tax                             ; 2
        lda     #$01                    ; 2
        jmp     .Lf\up                  ; 3
        CHAIN   \up, 7
        CHAIN   \up, 6
        CHAIN   \up, 5
        CHAIN   \up, 4
        CHAIN   \up, 3
        CHAIN   \up, 2
        CHAIN   \up, 1
.Lfl\up:
        sec                             ; 2
        jmp     \last                   ; 3
; The byte's end without a step: write the dots (mask in A, error in X), the next column.
.Lf\up:
        ora     (__rc4),y               ; 5/6
        sta     (__rc4),y               ; 6
        lda     __rc4                   ; 3
        clc                             ; 2
        adc     stride                  ; 4
        sta     __rc4                   ; 3
        bcc     3f                      ; 3/2
        inc     __rc5                   ; 5
3:      dec     __rc10                  ; 5
        beq     .Lfl\up                 ; 2/3
        txa                             ; 2
        sec                             ; 2  37, and on into chain 0
        CHAIN   \up, 0
.endm

; Steep lines: one dot of a byte; \done the RTS in reach.
.macro STEEP mask, done
.Ls\@:  lda     (__rc4),y       ; 5
        ora     #\mask          ; 2
        sta     (__rc4),y       ; 6
        iny                     ; 2
        beq     \done           ; 2
        txa                     ; 2
        sbc     __rc6           ; 3
        tax                     ; 2
        bcs     .Ls\@           ; 3/2
        adc     __rc7           ; 3
        tax                     ; 2
.endm

; The next column: PTR += stride; the carry set again.
.macro NEXT
        lda     __rc4             ; 3
        clc                     ; 2
        adc     stride          ; 4
        sta     __rc4             ; 3
        bcc     .Ln\@           ; 3/2
        inc     __rc5           ; 5
.Ln\@:  sec                     ; 2
.endm

        .section .text.c64_fx_lines_draw,"ax",@progbits
; Flat: the columns before the last, going down and going up.
        FLATS   0, last_down
        FLATS   1, last_up
; The last column, going down ...
last_down:
        FLAT    $80, 1, 1
        FLAT    $40, 1, 1
        FLAT    $20, 1, 1
        FLAT    $10, 1, 1
        FLAT    $08, 1, 1
        FLAT    $04, 1, 1
        FLAT    $02, 1, 1
        FLAT    $01, 1, 1
; ... and up.
last_up:
        FLAT    $80, 0, 1
        FLAT    $40, 0, 1
        FLAT    $20, 0, 1
        FLAT    $10, 0, 1
        FLAT    $08, 0, 1
        FLAT    $04, 0, 1
        FLAT    $02, 0, 1
        FLAT    $01, 0, 1

; Steep, the dot moving right.
done_r1:
        rts
steep_right:
        STEEP   $80, done_r1
        STEEP   $40, done_r1
        STEEP   $20, done_r1
        STEEP   $10, done_r1
        STEEP   $08, done_r2
        STEEP   $04, done_r2
        STEEP   $02, done_r2
        STEEP   $01, done_r2
        NEXT
        jmp     steep_right     ; 3
done_r2:
        rts
; Steep, the dot moving left: dots 7 to 0.
done_l1:
        rts
steep_left:
        STEEP   $01, done_l1
        STEEP   $02, done_l1
        STEEP   $04, done_l1
        STEEP   $08, done_l1
        STEEP   $10, done_l2
        STEEP   $20, done_l2
        STEEP   $40, done_l2
        STEEP   $80, done_l2
        lda     __rc4             ; 3  the column before: __rc4 -= stride
        sec                     ; 2
        sbc     stride          ; 4
        sta     __rc4             ; 3
        bcs     1f              ; 3/2
        dec     __rc5           ; 5
1:      sec                     ; 2
        jmp     steep_left      ; 3
done_l2:
        rts

        .section .rodata.c64_fx_lines,"a",@progbits
; Where each dot's code begins: flat down, flat up (each a chain's first test), last down, last up, steep
; right, steep left.
entry_lo:
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (.Lt0_\k\()_\k)@mos16lo
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (.Lt1_\k\()_\k)@mos16lo
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (last_down + 16 * \k)@mos16lo
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (last_up + 16 * \k)@mos16lo
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (steep_right + 18 * \k)@mos16lo
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (steep_left + 18 * (7 - \k))@mos16lo
        .endr
entry_hi:
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (.Lt0_\k\()_\k)@mos16hi
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (.Lt1_\k\()_\k)@mos16hi
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (last_down + 16 * \k)@mos16hi
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (last_up + 16 * \k)@mos16hi
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (steep_right + 18 * \k)@mos16hi
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (steep_left + 18 * (7 - \k))@mos16hi
        .endr
dots:   .byte   $80, $40, $20, $10, $08, $04, $02, $01

        .section .bss.c64_fx_lines_vector,"aw",@nobits
        .p2align 1               ; an even address: jmp ($xxFF) would take the high byte from $xx00
vector: .zero   2

        .section .text.c64_fx_lines_line,"ax",@progbits
        .globl  c64_fx_lines_line, c64_fx_lines_edges
; c64_fx_lines_edges(points: *const [u8; 2] in __rc2/3, edges: *const [u8; 2] in __rc4/5, count: u8 in A,
; at least 1): a line for each edge, between the two points it names (Rust has checked the points and
; the names: below 128). 90 cycles an edge and its line.
c64_fx_lines_edges:
        sta     __rc18
        lda     __rc2
        sta     __rc14
        lda     __rc3
        sta     __rc15
        lda     __rc4
        sta     __rc16
        lda     __rc5
        sta     __rc17
        ldy     #0
.Ledge:
        lda     (__rc16),y              ; 5  the first point's place: 2 a
        asl                             ; 2
        tax                             ; 2
        iny                             ; 2
        lda     (__rc16),y              ; 5  the second's
        iny                             ; 2
        sty     __rc19                  ; 3
        asl                             ; 2
        tay                             ; 2
        lda     (__rc14),y              ; 5
        sta     __rc2                   ; 3
        iny                             ; 2
        lda     (__rc14),y              ; 5
        sta     __rc3                   ; 3
        txa                             ; 2
        tay                             ; 2
        lda     (__rc14),y              ; 5
        sta     __rc11                  ; 3
        iny                             ; 2
        lda     (__rc14),y              ; 5
        sta     __rc12                  ; 3
        jsr     .Lline                  ; 6 (+ 6, rts)
        ldy     __rc19                  ; 3
        dec     __rc18                  ; 5
        bne     .Ledge                  ; 3  90
        rts

        .globl  c64_fx_lines_max
; c64_fx_lines_max(pairs: *const [u8; 2] in __rc2/3, count: u8 in A, 1 to 128) -> u16: the largest first
; byte in A, the largest second in X. For Rust's checks of points and edges: 31 cycles a pair.
c64_fx_lines_max:
        asl                             ; 2  2 * count; 128 pairs: 0, which is 256 for DEY
        tay                             ; 2
        lda     #0                      ; 2
        sta     __rc4                   ; 3
        sta     __rc5                   ; 3
.Lmax:  dey                             ; 2
        lda     (__rc2),y               ; 5  the second byte
        cmp     __rc5                   ; 3
        bcc     1f                      ; 3/2
        sta     __rc5                   ; 3
1:      dey                             ; 2
        lda     (__rc2),y               ; 5  the first
        cmp     __rc4                   ; 3
        bcc     2f                      ; 3/2
        sta     __rc4                   ; 3
2:      cpy     #0                      ; 2
        bne     .Lmax                   ; 3  31 a pair, 2 more for each new largest
        lda     __rc4                   ; 3
        ldx     __rc5                   ; 3
        rts                             ; 6

; The box of the canvas chosen last (boxes + boxi): its smallest \k = 0 x, 2 y widened to take in the
; zero-page values \a and \b, its largest (\k + 1) too.
.macro WIDEN k, a, b
        lda     boxes+\k,x              ; 4  the smallest
        cmp     \a                      ; 3
        bcc     1f                      ; 3/2
        lda     \a                      ; 3
1:      cmp     \b                      ; 3
        bcc     2f                      ; 3/2
        lda     \b                      ; 3
2:      sta     boxes+\k,x              ; 5
        lda     boxes+\k+1,x            ; 4  the largest
        cmp     \a                      ; 3
        bcs     3f                      ; 3/2
        lda     \a                      ; 3
3:      cmp     \b                      ; 3
        bcs     4f                      ; 3/2
        lda     \b                      ; 3
4:      sta     boxes+\k+1,x            ; 5  about 50
.endm

; c64_fx_lines_line(x1: u8 in A, y1: u8 in X, x2: u8 in __rc2, y2: u8 in __rc3): the dots from (x1, y1)
; to (x2, y2), both included, ORed into the canvas chosen last (Rust has checked that they are on it),
; and the canvas's box widened to take in both ends. Changes A, X, Y, __rc2 to __rc12.
c64_fx_lines_line:
        sta     __rc11                  ; 3
        stx     __rc12                  ; 3
        ldx     boxi                    ; 4
        WIDEN   0, __rc11, __rc2
        WIDEN   2, __rc12, __rc3        ;    about 110
.Lline:
        lda     __rc2                   ; 3  dx = |x2 - x1|
        sec                             ; 2
        sbc     __rc11                      ; 3
        bcs     1f                      ; 2/3
        eor     #$ff                    ; 2
        adc     #1                      ; 2
1:      sta     __rc6                      ; 3
        lda     __rc3                      ; 3  dy = |y2 - y1|
        sec                             ; 2
        sbc     __rc12                      ; 3
        bcs     2f                      ; 2/3
        eor     #$ff                    ; 2
        adc     #1                      ; 2
2:      sta     __rc7                      ; 3
        cmp     __rc6                      ; 3
        beq     .Lflat                  ; 2/3  dy = dx: flat
        bcc     .Lflat                  ; 2/3
        jmp     .Lsteep                 ; 3

; Flat: from left to right.
.Lflat:
        lda     __rc2                      ; 3
        cmp     __rc11                      ; 3
        bcs     3f                      ; 2/3
        jsr     swap                    ; 6
3:      ldx     slot                    ; 4  the last line's RTS back to NOP
        lda     #$ea                    ; 2
        sta     last_down+15,x          ; 5
        sta     last_up+15,x            ; 5
        lda     __rc2                      ; 3  and this line's: after dot x2 & 7
        and     #7                      ; 2
        asl                             ; 2
        asl                             ; 2
        asl                             ; 2
        asl                             ; 2
        tax                             ; 2
        stx     slot                    ; 4
        lda     #$60                    ; 2
        sta     last_down+15,x          ; 5
        sta     last_up+15,x            ; 5
        lda     __rc2                      ; 3  columns before the last: (x2 >> 3) - (x1 >> 3)
        lsr                             ; 2
        lsr                             ; 2
        lsr                             ; 2
        sta     __rc10                   ; 3
        lda     __rc11                      ; 3
        lsr                             ; 2
        lsr                             ; 2
        lsr                             ; 2
        tax                             ; 2  x1's column
        eor     #$ff                    ; 2
        sec                             ; 2
        adc     __rc10                   ; 3
        sta     __rc10                   ; 3
        lda     base_lo,x               ; 4
        sta     __rc4                     ; 3
        lda     base_hi,x               ; 4
        sta     __rc5                   ; 3
        lda     __rc6                   ; 3  dx - dy, for the columns before the last
        sec                             ; 2
        sbc     __rc7                   ; 3
        sta     __rc8                   ; 3
; Which code: down or up (+8), the last column (+16), the dot x1 & 7.
        lda     __rc11                      ; 3
        and     #7                      ; 2
        ldx     __rc10                   ; 3
        bne     4f                      ; 2/3
        ora     #16                     ; 2
4:      ldx     __rc3                      ; 3
        cpx     __rc12                      ; 3
        bcs     5f                      ; 2/3  y2 >= y1: down
        ora     #8                      ; 2
5:      tax                             ; 2
        lda     entry_lo,x              ; 4
        sta     vector                  ; 4
        lda     entry_hi,x              ; 4
        sta     vector+1                ; 4
        lda     __rc6                      ; 3  the error: dx / 2
        lsr                             ; 2
        tax                             ; 2
        ldy     __rc12                      ; 3
        sec                             ; 2
        jmp     (vector)                ; 5  the code's RTS returns to the caller

; Steep: from top to bottom.
.Lsteep:
        lda     __rc3                      ; 3
        cmp     __rc12                      ; 3
        bcs     6f                      ; 2/3
        jsr     swap                    ; 6
6:      lda     __rc11                  ; 3
        lsr                             ; 2
        lsr                             ; 2
        lsr                             ; 2
        tax                             ; 2
        sec                             ; 2  the pointer: the column + y2 + 1 - 256
        lda     base_lo,x               ; 4
        adc     __rc3                   ; 3
        sta     __rc4                   ; 3
        lda     base_hi,x               ; 4
        adc     #$ff                    ; 2
        sta     __rc5                   ; 3
        lda     __rc3                   ; 3  and Y = y1 - y2 - 1: 0 after the last dot
        eor     #$ff                    ; 2
        clc                             ; 2
        adc     __rc12                  ; 3
        tay                             ; 2
        lda     __rc6                   ; 3
        bne     7f                      ; 3/2
        jmp     vertical                ; 3
7:
        lda     __rc11                      ; 3  which code: right or left (+8), the dot x1 & 7
        and     #7                      ; 2
        ora     #32                     ; 2
        ldx     __rc2                      ; 3
        cpx     __rc11                      ; 3
        bcs     8f                      ; 2/3
        ora     #8                      ; 2
8:      tax                             ; 2
        lda     entry_lo,x              ; 4
        sta     vector                  ; 4
        lda     entry_hi,x              ; 4
        sta     vector+1                ; 4
        lda     __rc7                   ; 3  the error: dy / 2
        lsr                             ; 2
        tax                             ; 2
        sec                             ; 2
        jmp     (vector)                ; 5

; (X1, Y1) <-> (X2, Y2)
swap:
        lda     __rc11                      ; 3
        ldx     __rc2                      ; 3
        sta     __rc2                      ; 3
        stx     __rc11                      ; 3
        lda     __rc12                      ; 3
        ldx     __rc3                      ; 3
        sta     __rc3                      ; 3
        stx     __rc12                      ; 3
        rts                             ; 6

; Straight down, in a section of its own: the loop must not cross a page (a branch to another page costs
; a cycle more: 2,755 instead of 2,636 cycles for 120 dots, measured).
        .section .text.c64_fx_lines_vertical,"ax",@progbits
        .p2align 5
vertical:
        lda     __rc11                      ; 3
        and     #7                      ; 2
        tax                             ; 2
        lda     dots,x                  ; 4
        sta     .Lvdot+1                ; 4
.Lv:    lda     (__rc4),y               ; 5
.Lvdot: ora     #0                      ; 2
        sta     (__rc4),y               ; 6
        iny                             ; 2
        bne     .Lv                     ; 3  18 cycles a dot
        rts                             ; 6

        .section .text.c64_fx_lines_select,"ax",@progbits
        .globl  c64_fx_lines_select
; c64_fx_lines_select(page: u8 in A, rows: u8 in X, columns: u8 in __rc2): the canvas to draw on:
; each column's first byte, the stride, the pages to clear.
c64_fx_lines_select:
        sta     c64_fx_lines_page
        sta     __rc5
        lsr                             ; its box: 4 * page / 8
        sta     boxi
        txa
        asl
        asl
        asl
        sta     stride
        lda     #0
        sta     __rc4
        tax
1:      lda     __rc4
        sta     base_lo,x
        lda     __rc5
        sta     base_hi,x
        lda     __rc4
        clc
        adc     stride
        sta     __rc4
        bcc     2f
        inc     __rc5
2:      inx
        cpx     __rc2
        bne     1b
; The wipe's stores: each column's first byte.
        ldx     #0
        ldy     #0
4:      lda     base_lo,x
        sta     wstores+1,y
        lda     base_hi,x
        sta     wstores+2,y
        iny
        iny
        iny
        inx
        cpx     __rc2
        bne     4b
; The pages to clear: __rc4/5 is now the canvas's end. Store i of the clearing writes page + 7 - i;
; the loop begins at store 8 - pages.
        lda     __rc4
        cmp     #1                      ; a partial page counts: carry if __rc4 > 0
        lda     __rc5
        adc     #0
        sec
        sbc     c64_fx_lines_page       ; pages
        sta     __rc6
        lda     #8
        sec
        sbc     __rc6
        sta     __rc6                   ; 8 - pages
        asl                             ; 3 bytes a store
        adc     __rc6
        sta     __rc7                   ; 3 (8 - pages)
        sec                             ; the loop's branch: back to that store, from bne + 2 = store 9
        sbc     #27
        sta     .Lcbne+1
        lda     __rc7
        clc
        adc     #mos16lo(clear_stores)
        sta     .Lcentry+1
        lda     #mos16hi(clear_stores)
        adc     #0
        sta     .Lcentry+2
        ldx     #0
        lda     c64_fx_lines_page
        clc
        adc     #7
3:      sta     clear_stores+2,x
        sec
        sbc     #1
        inx
        inx
        inx
        cpx     #24
        bne     3b
        rts

        .section .text.c64_fx_lines_clear,"ax",@progbits
        .p2align 6               ; the loop in one page: a branch to another page costs 1 cycle more,
                                ; 256 a clear (measured: 11,833 instead of 11,578 cycles)
        .globl  c64_fx_lines_clear
; c64_fx_lines_clear(): zeros the canvas's pages (the canvas and the rest of its last page) and empties
; its box. With 8 pages 5.6 cycles a byte.
c64_fx_lines_clear:
        lda     #0                      ; 2
        tay                             ; 2
.Lcentry:
        jmp     clear_stores            ; 3
clear_stores:
        .rept   8
        sta     $ff00,y                 ; 5  (the pages written in by select)
        .endr
        iny                             ; 2
.Lcbne: bne     clear_stores            ; 3  to the first store, patched by select: 5 * pages + 5
        ldx     boxi                    ; the box empty: 255, 0, 255, 0
        lda     #255
        sta     boxes,x
        sta     boxes+2,x
        lda     #0
        sta     boxes+1,x
        sta     boxes+3,x
        rts

        .section .text.c64_fx_lines_wipe,"ax",@progbits
        .globl  c64_fx_lines_wipe
; c64_fx_lines_wipe(): zeros the box round what was drawn into the canvas chosen last since its last
; clear (nothing if nothing was), and empties the box again. The box: the bytes y0 to y1 of the columns
; c0 to c1. Row by row, from y1 up: a store for each column (its address written in by select), entered
; at c0's; after c1's a JMP to the row's end, written in for this call. 5 cycles a byte and 12 a row.
c64_fx_lines_wipe:
        ldx     boxi                    ; 4
        lda     boxes+1,x               ; 4  the largest x
        cmp     boxes,x                 ; 4  and the smallest
        bcs     1f                      ; 3/2
        rts                             ;    below it: nothing drawn
1:      lsr                             ; 2
        lsr                             ; 2
        lsr                             ; 2
        sta     __rc6                   ; 3  c1
        lda     boxes,x                 ; 4
        lsr                             ; 2
        lsr                             ; 2
        lsr                             ; 2
        sta     __rc4                   ; 3  c0
        lda     boxes+2,x               ; 4
        sta     __rc8                   ; 3  y0
        lda     boxes+3,x               ; 4
        sta     __rc9                   ; 3  y1
        lda     #255                    ; 2  the box empty again: 255, 0, 255, 0
        sta     boxes,x                 ; 5
        sta     boxes+2,x               ; 5
        lda     #0                      ; 2
        sta     boxes+1,x               ; 5
        sta     boxes+3,x               ; 5
        ldx     __rc6                   ; 3
        lda     __rc4                   ; 3
        asl                             ; 2  3 c0 (c0 < 32: the carry clear)
        adc     __rc4                   ; 3
        adc     #mos16lo(wstores)       ; 2
        sta     .Lwj+1                  ; 4
        lda     #mos16hi(wstores)       ; 2
        adc     #0                      ; 2
        sta     .Lwj+2                  ; 4
        inx                             ; 2  the slot after c1's store
        stx     __rc5                   ; 3
        txa                             ; 2
        asl                             ; 2  3 (c1 + 1) <= 96
        adc     __rc5                   ; 3
        tax                             ; 2
        lda     #$4c                    ; 2  JMP .Lwrow
        sta     wstores,x               ; 5
        lda     #mos16lo(.Lwrow)        ; 2
        sta     wstores+1,x             ; 5
        lda     #mos16hi(.Lwrow)        ; 2
        sta     wstores+2,x             ; 5
        ldy     __rc8                   ; 3  the loop ends at y0 - 1
        dey                             ; 2
        sty     .Lwcmp+1                ; 4
        ldy     __rc9                   ; 3
        lda     #0                      ; 2
        jmp     .Lwj                    ; 3
wstores:
        .rept   32
        sta     $ffff,y                 ; 5  a column's byte y
        .endr
        jmp     .Lwrow                  ; 3  after column 31 always
.Lwrow: dey                             ; 2
.Lwcmp: cpy     #0                      ; 2  y0 - 1
        beq     .Lwdone                 ; 2/3
.Lwj:   jmp     wstores                 ; 3  c0's store
.Lwdone:
        ldy     __rc5                   ; 3  the slot after c1 a store again: sta base(c1 + 1),y
        cpy     #32                     ; 2
        beq     1f                      ; 2/3
        lda     #$99                    ; 2
        sta     wstores,x               ; 5
        lda     base_lo,y               ; 4
        sta     wstores+1,x             ; 5
        lda     base_hi,y               ; 4
        sta     wstores+2,x             ; 5
1:      rts                             ; 6

        .section .text.c64_fx_lines_bounds,"ax",@progbits
        .globl  c64_fx_lines_bounds
; c64_fx_lines_bounds(pairs: *const [u8; 2] in __rc2/3, count: u8 in A, 1 to 128) -> u16: widens the box
; of the canvas chosen last to take in the pairs [x, y]; its largest x in A, its largest y in X, for
; Rust's check that all are on the canvas. 43 cycles a pair.
c64_fx_lines_bounds:
        asl                             ; 2  2 count; 128 pairs: 0, which is 256 for DEY
        tay                             ; 2
        ldx     boxi
        lda     boxes,x
        sta     __rc8
        lda     boxes+1,x
        sta     __rc9
        lda     boxes+2,x
        sta     __rc10
        lda     boxes+3,x
        sta     __rc11
.Lb:    dey                             ; 2
        lda     (__rc2),y               ; 5  y
        cmp     __rc10                  ; 3
        bcs     1f                      ; 3/2
        sta     __rc10                  ; 3
1:      cmp     __rc11                  ; 3
        bcc     2f                      ; 3/2
        sta     __rc11                  ; 3
2:      dey                             ; 2
        lda     (__rc2),y               ; 5  x
        cmp     __rc8                   ; 3
        bcs     3f                      ; 3/2
        sta     __rc8                   ; 3
3:      cmp     __rc9                   ; 3
        bcc     4f                      ; 3/2
        sta     __rc9                   ; 3
4:      cpy     #0                      ; 2
        bne     .Lb                     ; 3  43 a pair, 3 more for each new bound
        lda     __rc8
        sta     boxes,x
        lda     __rc10
        sta     boxes+2,x
        lda     __rc11
        sta     boxes+3,x
        lda     __rc9
        sta     boxes+1,x
        ldx     __rc11
        rts
