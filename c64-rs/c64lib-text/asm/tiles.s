; c64lib-text: moves the characters and colours of a scrolling map.
; They write addresses into their own loops (absolute,Y is faster than (zero page),Y), so
; they must not run in an interrupt while the main program is in one of them.

        .include "imag.inc"     ; __rc* are in the zero page

; The address in `from` plus `by` into the operand of the instruction at `at`.
        .macro  place at, from, by
        lda     \from           ; 3
        clc                     ; 2
        adc     #\by            ; 2
        sta     \at+1           ; 4
        lda     \from+1         ; 3
        adc     #0              ; 2
        sta     \at+2           ; 4 = 20
        .endm

; The operand at `from` plus the quarter into the one at `at`.
        .macro  next at, from
        lda     \from+1         ; 4
        clc                     ; 2
        adc     __rc6           ; 3
        sta     \at+1           ; 4
        lda     \from+2         ; 4
        adc     #0              ; 2
        sta     \at+2           ; 4 = 23
        .endm

; The address in `from` minus 1.
        .macro  before at, from
        lda     \from           ; 3
        sec                     ; 2
        sbc     #1              ; 2
        sta     \at+1           ; 4
        lda     \from+1         ; 3
        sbc     #0              ; 2
        sta     \at+2           ; 4 = 20
        .endm

        .section .text.c64lib_tiles_copy,"ax",@progbits

; void c64lib_tiles_copy(u8 *to, const u8 *from, u8 quarter): copies 4 * quarter bytes
; (quarter 1 to 255). The two areas must not overlap.
; to in __rc2/__rc3, from in __rc4/__rc5, quarter in A. Uses __rc6, A, Y.
; 183 cycles before the loop, then 41 for 4 bytes, up to 4 more behind the end of a page;
; measured for 1000 bytes: 11,248.
        .globl  c64lib_tiles_copy
c64lib_tiles_copy:
        sta     __rc6           ; 3
        tay                     ; 2
        before  .Lf0, __rc4
        next    .Lf1, .Lf0
        next    .Lf2, .Lf1
        next    .Lf3, .Lf2
        before  .Lt0, __rc2
        next    .Lt1, .Lt0
        next    .Lt2, .Lt1
        next    .Lt3, .Lt2
.Lcopy:
.Lf0:   lda     $ffff,y         ; 4
.Lt0:   sta     $ffff,y         ; 5
.Lf1:   lda     $ffff,y         ; 4
.Lt1:   sta     $ffff,y         ; 5
.Lf2:   lda     $ffff,y         ; 4
.Lt2:   sta     $ffff,y         ; 5
.Lf3:   lda     $ffff,y         ; 4
.Lt3:   sta     $ffff,y         ; 5
        dey                     ; 2
        bne     .Lcopy          ; 3 = 41
        rts                     ; 6

        .section .text.c64lib_tiles_row,"ax",@progbits

; void c64lib_tiles_row(u8 *to, const u8 *from): 40 bytes, one row. No overlap.
; to in __rc2/__rc3, from in __rc4/__rc5. Uses A, Y.
; 80 + 2 + 20 * 23 - 1 + 6 = 547 cycles, and one for each read behind the end of a page.
        .globl  c64lib_tiles_row
c64lib_tiles_row:
        place   .Lrf0, __rc4, 0
        place   .Lrf1, __rc4, 20
        place   .Lrt0, __rc2, 0
        place   .Lrt1, __rc2, 20
        ldy     #19             ; 2
.Lrow:
.Lrf0:  lda     $ffff,y         ; 4
.Lrt0:  sta     $ffff,y         ; 5
.Lrf1:  lda     $ffff,y         ; 4
.Lrt1:  sta     $ffff,y         ; 5
        dey                     ; 2
        bpl     .Lrow           ; 3 = 23
        rts                     ; 6

        .section .text.c64lib_tiles_sides,"ax",@progbits

; void c64lib_tiles_sides(u8 *to, const u8 *from, u8 eights): every second byte of
; 8 * eights: 0, 2, 4, ... `from` is one before or behind `to`, so no byte is read that was
; written here.
; to in __rc2/__rc3, from in __rc4/__rc5, eights in A. Uses A, X, Y.
; 172 cycles, then 49 for 4 bytes, and 54 for each page; measured for a screen: 6,491.
        .globl  c64lib_tiles_sides
c64lib_tiles_sides:
        tax                     ; 2
        place   .Lsf0, __rc4, 0
        place   .Lsf1, __rc4, 2
        place   .Lsf2, __rc4, 4
        place   .Lsf3, __rc4, 6
        place   .Lst0, __rc2, 0
        place   .Lst1, __rc2, 2
        place   .Lst2, __rc2, 4
        place   .Lst3, __rc2, 6
        ldy     #0              ; 2
        clc                     ; 2
.Lsides:
.Lsf0:  lda     $ffff,y         ; 4
.Lst0:  sta     $ffff,y         ; 5
.Lsf1:  lda     $ffff,y         ; 4
.Lst1:  sta     $ffff,y         ; 5
.Lsf2:  lda     $ffff,y         ; 4
.Lst2:  sta     $ffff,y         ; 5
.Lsf3:  lda     $ffff,y         ; 4
.Lst3:  sta     $ffff,y         ; 5
        tya                     ; 2
        adc     #8              ; 2  the carry is clear
        tay                     ; 2
        bcs     .Lpage          ; 2
.Lsmore:
        dex                     ; 2
        bne     .Lsides         ; 3 = 49
        rts                     ; 6
.Lpage:
        inc     .Lsf0+2         ; 6
        inc     .Lst0+2         ; 6
        inc     .Lsf1+2         ; 6
        inc     .Lst1+2         ; 6
        inc     .Lsf2+2         ; 6
        inc     .Lst2+2         ; 6
        inc     .Lsf3+2         ; 6
        inc     .Lst3+2         ; 6
        clc                     ; 2
        bcc     .Lsmore         ; 3  always

        .section .text.c64lib_tiles_column,"ax",@progbits

; void c64lib_tiles_column(u8 *to, const u8 *from, u8 n): n bytes (1 to 25), each one a row
; of 40 below the last.
; to in __rc2/__rc3, from in __rc4/__rc5, n in A. Uses __rc6, A, X, Y. 38 cycles for each.
        .globl  c64lib_tiles_column
c64lib_tiles_column:
        sta     __rc6           ; 3
        ldx     #0              ; 2
.Lcolumn:
        txa                     ; 2
        tay                     ; 2
        lda     (__rc4),y       ; 5
        ldy     #0              ; 2
        sta     (__rc2),y       ; 6
        lda     __rc2           ; 3
        clc                     ; 2
        adc     #40             ; 2
        sta     __rc2           ; 3
        bcc     1f              ; 3
        inc     __rc3           ; 5
1:      inx                     ; 2
        cpx     __rc6           ; 3
        bne     .Lcolumn        ; 3 = 38
        rts                     ; 6

        .section .bss.c64lib_tiles,"aw",@nobits

; What `c64lib_tiles_line` has fetched from the map.
        .globl  c64lib_tiles_chars
c64lib_tiles_chars:
        .zero   80
        .globl  c64lib_tiles_hues
c64lib_tiles_hues:
        .zero   80

        .section .text.c64lib_tiles_line,"ax",@progbits

; void c64lib_tiles_line(u8 step, u8 tiles, const u8 *cells, const u8 *first, const u8 *second,
;                        const u8 *colors, u8 more, u8 at)
; Fetches a row or a column of the map: two characters and two colours for each tile, into
; the two buffers from place `at` on. `step`: how far it is to the next tile in the map; only
; `more` times, then the last tile is repeated.
; step in A, tiles in X, the pointers in __rc2 to __rc9, more in __rc10, at in __rc11.
; Uses __rc12, __rc13, A, X, Y. 80 cycles for each tile.
        .globl  c64lib_tiles_line
c64lib_tiles_line:
        sta     __rc12          ; 3
        stx     __rc13          ; 3
        ldx     __rc11          ; 3
.Ltile:
        ldy     #0              ; 2
        lda     (__rc2),y       ; 5
        tay                     ; 2  the tile's number
        lda     (__rc4),y       ; 5
        sta     c64lib_tiles_chars,x    ; 5
        lda     (__rc6),y       ; 5
        sta     c64lib_tiles_chars+1,x  ; 5
        lda     (__rc8),y       ; 5
        sta     c64lib_tiles_hues,x     ; 5
        sta     c64lib_tiles_hues+1,x   ; 5
        inx                     ; 2
        inx                     ; 2
        lda     __rc10          ; 3
        beq     .Lstay          ; 2
        dec     __rc10          ; 5
        lda     __rc2           ; 3
        clc                     ; 2
        adc     __rc12          ; 3
        sta     __rc2           ; 3
        bcc     .Lstay          ; 3
        inc     __rc3           ; 5
.Lstay:
        dec     __rc13          ; 5
        bne     .Ltile          ; 3 = 80
        rts                     ; 6

        .section .bss.c64lib_tiles_colors,"aw",@nobits
.Lminus:
        .zero   1               ; the high byte of dx

        .section .text.c64lib_tiles_colors,"ax",@progbits

; void c64lib_tiles_colors(u8 rows, u8 new_row, u16 offset, u8 full, u8 side, u8 dx, u8 edge,
;                          const u8 *row, const u8 *column)
; Moves the colours up or down by one row, and to the side by dx (0, 1 or 255). From the top
; to the bottom, to stay ahead of the raster beam. For each row one of these:
; - `new_row` comes from `row`.
; - Where two tiles meet, the whole row comes from the one `offset` bytes away: in every
;   second row, beginning with row 0 if `full` is 1, with row 1 if it is 0.
; - In the rows between, the colours stay (they are in the same tile as their neighbours), or
;   with dx move to the side: every second one, from place `side` on.
; With dx, place `edge` then gets its colour from `column`.
; rows in A, new_row in X, offset in __rc2/__rc3, full in __rc4, side in __rc5, dx in __rc6,
; edge in __rc7, row in __rc8/__rc9, column in __rc10/__rc11. Uses __rc12 to __rc19, A, X, Y.
; About 650 cycles for a whole row, 450 for a half one. Measured for 25 rows: 8,970 up or down,
; 13,704 diagonally.
        .globl  c64lib_tiles_colors
c64lib_tiles_colors:
        sta     __rc12          ; 3
        stx     __rc13          ; 3
        ldx     #0              ; 2
        stx     __rc14          ; 3  this row's number
        stx     __rc16          ; 3  this row: $D800
        lda     #$d8            ; 2
        sta     __rc17          ; 3
        lda     __rc6           ; 3
        bpl     1f              ; 2/3
        dex                     ; 2
1:      stx     .Lminus         ; 4
.Lnext_row:
        lda     __rc14          ; 3
        cmp     __rc13          ; 3
        beq     .Lnew           ; 2/3
        lda     __rc4           ; 3
        lsr     a               ; 2
        bcc     .Lhalf          ; 2/3
        lda     __rc16          ; 3
        clc                     ; 2
        adc     __rc2           ; 3
        sta     __rc18          ; 3
        lda     __rc17          ; 3
        adc     __rc3           ; 3
        sta     __rc19          ; 3
        jmp     .Lwhole         ; 3
.Lnew:
        lda     __rc8           ; 3
        sta     __rc18          ; 3
        lda     __rc9           ; 3
        sta     __rc19          ; 3
.Lwhole:
        place   .Lcf0, __rc18, 0
        place   .Lcf1, __rc18, 20
        place   .Lct0, __rc16, 0
        place   .Lct1, __rc16, 20
        ldy     #19             ; 2
.Lcrow:
.Lcf0:  lda     $ffff,y         ; 4
.Lct0:  sta     $ffff,y         ; 5
.Lcf1:  lda     $ffff,y         ; 4
.Lct1:  sta     $ffff,y         ; 5
        dey                     ; 2
        bpl     .Lcrow          ; 3 = 23
        jmp     .Ledge          ; 3

.Lhalf:
        lda     __rc6           ; 3
        beq     .Lrow_done      ; 2/3
        lda     __rc16          ; 3
        ora     __rc5           ; 3  a row begins at a multiple of 8, so this adds
        sta     __rc15          ; 3
        clc                     ; 2
        adc     __rc6           ; 3
        sta     __rc18          ; 3
        lda     __rc17          ; 3
        adc     .Lminus         ; 4
        sta     __rc19          ; 3
        place   .Lhf0, __rc18, 0
        place   .Lhf1, __rc18, 20
        lda     __rc15          ; 3
        sta     .Lht0+1         ; 4
        clc                     ; 2
        adc     #20             ; 2
        sta     .Lht1+1         ; 4
        lda     __rc17          ; 3
        sta     .Lht0+2         ; 4
        adc     #0              ; 2
        sta     .Lht1+2         ; 4
        ldy     #18             ; 2
.Lhrow:
.Lhf0:  lda     $ffff,y         ; 4
.Lht0:  sta     $ffff,y         ; 5
.Lhf1:  lda     $ffff,y         ; 4
.Lht1:  sta     $ffff,y         ; 5
        dey                     ; 2
        dey                     ; 2
        bpl     .Lhrow          ; 3 = 25

.Ledge:
        lda     __rc6           ; 3
        beq     .Lrow_done      ; 2/3
        ldy     __rc14          ; 3
        cpy     __rc13          ; 3
        beq     .Lrow_done      ; 2/3
        lda     (__rc10),y      ; 5
        ldy     __rc7           ; 3
        sta     (__rc16),y      ; 6
.Lrow_done:
        lda     __rc4           ; 3
        eor     #1              ; 2
        sta     __rc4           ; 3
        lda     __rc16          ; 3
        clc                     ; 2
        adc     #40             ; 2
        sta     __rc16          ; 3
        bcc     1f              ; 2/3
        inc     __rc17          ; 5
1:      inc     __rc14          ; 5
        lda     __rc14          ; 3
        cmp     __rc12          ; 3
        beq     .Lcolors_done   ; 2
        jmp     .Lnext_row      ; 3
.Lcolors_done:
        rts                     ; 6

        .section .text.c64lib_tiles_product,"ax",@progbits

; u16 c64lib_tiles_product(u8 a, u8 b): a * b. `u16 * u16` in Rust takes three times as long.
; a in A, b in X, the result in A (low) and X (high). Uses __rc2, __rc3. 135 to 199 cycles.
        .globl  c64lib_tiles_product
c64lib_tiles_product:
        stx     __rc2           ; 3
        lsr     a               ; 2  the bits of a come out on the right,
        sta     __rc3           ; 3
        lda     #0              ; 2
        ldx     #8              ; 2
.Lbit:  bcc     1f              ; 3/2
        clc                     ; 2
        adc     __rc2           ; 3
1:      ror     a               ; 2  and those of the result go in on the left
        ror     __rc3           ; 5
        dex                     ; 2
        bne     .Lbit           ; 3 = 15 or 19
        tax                     ; 2
        lda     __rc3           ; 3
        rts                     ; 6
