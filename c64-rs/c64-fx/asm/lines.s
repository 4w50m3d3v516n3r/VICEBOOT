; c64-fx: fast lines for vector graphics, in a canvas of characters (docs/effects/lines.md, ADR 0073).
;
; The canvas is `columns` x `rows` characters of a character set, codes 0 to columns * rows - 1 numbered
; down the columns: column c, row r is code c * rows + r. So each column of characters is one strip of
; 8 * rows bytes, and the byte with dot (x, y) is at  base[x >> 3] + y : Y walks the lines, and a step to
; the next column adds the stride, 8 * rows. Dot x & 7 is bit 7 - (x & 7).
;
; Bresenham, with the long side counted by the code itself:
;
; Flat lines (dx >= dy) always run to the right; Y steps down (iny) or up (dey), two copies. Each of the
; 8 dots of a byte has its own code (15 bytes), the error in X, the carry set on entry:
;       lda     (PTR),y         ; 5
;       ora     #dot            ; 2
;       sta     (PTR),y         ; 6
;       txa                     ; 2
;       sbc     DY              ; 3  error - dy
;       bcs     1f              ; 3/2  still >= 0: no step down
;       adc     DX              ; 3  (carry clear) + dx: carry set again
;       iny                     ; 2  (dey going up)
; 1:    tax                     ; 2  23 cycles a dot, 27 with a step
; After the 8th dot the next column: 27 cycles, 31 in a new page. The last column of the line has a copy of its own with
; one more byte after each dot: NOP, or the RTS that ends the line at its last dot (written in for each
; line): no counting for each dot.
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
;   __rc10 flat: columns to go before the last    __rc11, __rc12 x1, y1    __rc2, __rc3 x2, y2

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
; Flat, going down: the columns before the last ...
flat_down:
        FLAT    $80, 1, 0
        FLAT    $40, 1, 0
        FLAT    $20, 1, 0
        FLAT    $10, 1, 0
        FLAT    $08, 1, 0
        FLAT    $04, 1, 0
        FLAT    $02, 1, 0
        FLAT    $01, 1, 0
        NEXT
        dec     __rc10           ; 5
        beq     last_down       ; 2/3  the next code
        jmp     flat_down       ; 3
; ... and the last one.
last_down:
        FLAT    $80, 1, 1
        FLAT    $40, 1, 1
        FLAT    $20, 1, 1
        FLAT    $10, 1, 1
        FLAT    $08, 1, 1
        FLAT    $04, 1, 1
        FLAT    $02, 1, 1
        FLAT    $01, 1, 1
flat_up:
        FLAT    $80, 0, 0
        FLAT    $40, 0, 0
        FLAT    $20, 0, 0
        FLAT    $10, 0, 0
        FLAT    $08, 0, 0
        FLAT    $04, 0, 0
        FLAT    $02, 0, 0
        FLAT    $01, 0, 0
        NEXT
        dec     __rc10           ; 5
        beq     last_up         ; 2/3
        jmp     flat_up         ; 3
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
; Where each dot's code begins: flat down, flat up, last down, last up, steep right, steep left.
entry_lo:
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (flat_down + 15 * \k)@mos16lo
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (flat_up + 15 * \k)@mos16lo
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
        .byte   (flat_down + 15 * \k)@mos16hi
        .endr
        .irp    k, 0, 1, 2, 3, 4, 5, 6, 7
        .byte   (flat_up + 15 * \k)@mos16hi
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

; c64_fx_lines_line(x1: u8 in A, y1: u8 in X, x2: u8 in __rc2, y2: u8 in __rc3): the dots from (x1, y1)
; to (x2, y2), both included, ORed into the canvas chosen last (Rust has checked that they are on
; it). Changes A, X, Y, __rc2 to __rc12.
c64_fx_lines_line:
        sta     __rc11                  ; 3
        stx     __rc12                  ; 3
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
; c64_fx_lines_clear(): zeros the canvas's pages (the canvas and the rest of its last page). With 8
; pages 5.6 cycles a byte.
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
        rts                             ; 6
