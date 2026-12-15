; c64-fx: DYCP, "different Y character position": each character of a line of text at its own height
; (docs/effects/dycp.md, ADR 0067). No exact cycle: it draws into a character set, the VIC shows it.
;
; The band: `rows` rows of 40 columns on the screen, column c showing the characters c * rows to
; c * rows + rows - 1, one below the other. So each column's dots are one strip of 8 * rows bytes in the
; character set, from top to bottom: a character drawn at byte y of its strip stands y lines lower.
;
; Each picture, for each column: zeros to the bytes of its last place that the new one doesn't cover,
; then the 8 bytes of its character (from a font in RAM, 8 bytes per screen code) to byte y of its strip.
; It writes the end of its clearing loop into its own code: not reentrant, not from an interrupt while
; the main program draws.

        .include "imag.inc"

; The state, as src/dycp.rs lays it out (repr(C)):
STRIPS = 0      ; 2: the first column's strip
STRIDE = 2      ; 1: 8 * rows, from one strip to the next
LIMIT = 3       ; 1: 8 * rows - 8, the lowest place
FONT = 4        ; 2: the font: 8 bytes per screen code
TEXT = 6        ; 2: 40 screen codes
HEIGHTS = 8     ; 2: 40 places, 0 to LIMIT (higher ones count as LIMIT)
OLD = 10        ; 40: where each column's character stands now
COLUMNS = 40

        .section .text.c64_fx_dycp_draw,"ax",@progbits
        .globl  c64_fx_dycp_draw
; c64_fx_dycp_draw(state: *mut State in __rc2/3). Changes A, X, Y, __rc2 to __rc18.
;   X the column; __rc4/5 its strip, __rc6/7 its character's 8 bytes minus its new place (so that one
;   index Y serves both), __rc12 the font's page (the font begins at a multiple of 256), __rc14 stride,
;   __rc15 limit, __rc16 a scratch byte, __rc17 the new place, __rc18 the screen code. The addresses of
;   the heights, the text and the places are written into the loop (absolute,X is a cycle cheaper than
;   (zero page),Y, and Y is free for the strip).
c64_fx_dycp_draw:
        ldy     #STRIPS                 ; 2
        lda     (__rc2),y               ; 5
        sta     __rc4                   ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc5                   ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc14                  ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc15                  ; 3
        iny                             ; 2  FONT: its low byte is 0
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc12                  ; 3
        iny                             ; 2  TEXT
        lda     (__rc2),y               ; 5
        sta     .Ltext+1                ; 4
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     .Ltext+2                ; 4
        iny                             ; 2  HEIGHTS
        lda     (__rc2),y               ; 5
        sta     .Lheight+1              ; 4
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     .Lheight+2              ; 4
        lda     __rc2                   ; 3  OLD: the state + 10
        clc                             ; 2
        adc     #OLD                    ; 2
        sta     .Lold+1                 ; 4
        sta     .Lold2+1                ; 4
        lda     __rc3                   ; 3
        adc     #0                      ; 2
        sta     .Lold+2                 ; 4
        sta     .Lold2+2                ; 4
        ldx     #0                      ; 2
.Lcolumn:
; The new place, at most the limit; the old one into Y, the new one noted.
.Lheight:
        lda     $ffff,x                 ; 4  (4 + 1 where the heights cross a page)
        cmp     __rc15                  ; 3
        bcc     2f                      ; 2/3
        lda     __rc15                  ; 3
2:      sta     __rc17                  ; 3  new
.Lold:  ldy     $ffff,x                 ; 4  old
.Lold2: sta     $ffff,x                 ; 5
.Ltext: lda     $ffff,x                 ; 4
        sta     __rc18                  ; 3  the screen code
        cpy     __rc17                  ; 3
        beq     .Lcopy                  ; 2/3  the same place: nothing to clear
        bcs     .Lup                    ; 2/3
; Down (old < new): old to min(old + 8, new) - 1; Y is old.
        tya                             ; 2
        clc                             ; 2
        adc     #8                      ; 2
        cmp     __rc17                  ; 3
        bcc     3f                      ; 2/3
        lda     __rc17                  ; 3
3:      sta     .Lend+1                 ; 4
        jmp     .Lclear                 ; 3
; Up (old > new): max(new + 8, old) to old + 7.
.Lup:   tya                             ; 2
        clc                             ; 2
        adc     #8                      ; 2
        sta     .Lend+1                 ; 4
        lda     __rc17                  ; 3
        adc     #8                      ; 2  carry clear: old + 8 is 48 at most
        sta     __rc16                  ; 3
        cpy     __rc16                  ; 3
        bcs     .Lclear                 ; 2/3  old >= new + 8: from old
        tay                             ; 2  from new + 8
.Lclear:
        lda     #0                      ; 2
5:      sta     (__rc4),y               ; 6
        iny                             ; 2
.Lend:  cpy     #0                      ; 2
        bne     5b                      ; 3/2  13 per byte
; __rc6/7 = font + 8 * code - new: the character's byte k is at (__rc6),y with Y = new + k.
.Lcopy:
        lda     __rc18                  ; 3
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2  code / 32: the page in the font
        clc                             ; 2
        adc     __rc12                  ; 3
        sta     __rc7                   ; 3
        lda     __rc18                  ; 3
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2  8 * code, low byte
        sec                             ; 2
        sbc     __rc17                  ; 3  - new
        sta     __rc6                   ; 3
        bcs     6f                      ; 2/3
        dec     __rc7                   ; 5  it borrowed
6:      ldy     __rc17                  ; 3
        .rept   7
        lda     (__rc6),y               ; 5
        sta     (__rc4),y               ; 6
        iny                             ; 2  13 per byte
        .endr
        lda     (__rc6),y               ; 5
        sta     (__rc4),y               ; 6
; The next column's strip.
        lda     __rc4                   ; 3
        clc                             ; 2
        adc     __rc14                  ; 3
        sta     __rc4                   ; 3
        bcc     7f                      ; 2/3
        inc     __rc5                   ; 5
7:      inx                             ; 2
        cpx     #COLUMNS                ; 2
        beq     8f                      ; 2/3
        jmp     .Lcolumn                ; 3
8:      rts                             ; 6

        .section .text.c64_fx_sample,"ax",@progbits
        .globl  c64_fx_sample
; c64_fx_sample(table: *const u8 in __rc2/3, out: *mut u8 in __rc4/5, len: u8 in A (1 to 255),
; angle: u8 in X, step: u8 in __rc6): out[k] = table[angle + k * step]. Changes A, X, Y.
; The table's address and the step are written into the loop: not reentrant.
c64_fx_sample:
        sta     .Llen+1                 ; 4
        lda     __rc2                   ; 3
        sta     .Ltable+1               ; 4
        lda     __rc3                   ; 3
        sta     .Ltable+2               ; 4
        lda     __rc6                   ; 3
        sta     .Lstep+1                ; 4
        ldy     #0                      ; 2
.Ltable:
        lda     $ffff,x                 ; 4/5  table[angle] (5 if it crosses a page)
        sta     (__rc4),y               ; 6
        txa                             ; 2
        clc                             ; 2
.Lstep: adc     #0                      ; 2
        tax                             ; 2  angle + step
        iny                             ; 2
.Llen:  cpy     #0                      ; 2
        bne     .Ltable                 ; 3/2  25 to 26 per value
        rts                             ; 6

        .section .text.c64_fx_sample_add,"ax",@progbits
        .globl  c64_fx_sample_add
; c64_fx_sample_add(table: *const u8 in __rc2/3, out: *mut u8 in __rc4/5, len: u8 in A (1 to 255),
; angle: u8 in X, step: u8 in __rc6): out[k] += table[angle + k * step] (wrapping at 256). Changes A,
; X, Y. The table's address and the step are written into the loop: not reentrant.
c64_fx_sample_add:
        sta     .Lalen+1                ; 4
        lda     __rc2                   ; 3
        sta     .Latable+1              ; 4
        lda     __rc3                   ; 3
        sta     .Latable+2              ; 4
        lda     __rc6                   ; 3
        sta     .Lastep+1               ; 4
        ldy     #0                      ; 2
.Latable:
        lda     $ffff,x                 ; 4/5  table[angle] (5 if it crosses a page)
        clc                             ; 2
        adc     (__rc4),y               ; 5/6
        sta     (__rc4),y               ; 6
        txa                             ; 2
        clc                             ; 2
.Lastep:
        adc     #0                      ; 2
        tax                             ; 2  angle + step
        iny                             ; 2
.Lalen: cpy     #0                      ; 2
        bne     .Latable                ; 3/2  32 to 34 per value
        rts                             ; 6
