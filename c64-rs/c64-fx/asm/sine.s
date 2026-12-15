; c64-fx: a sine scroller: every column of dots of a line of text at its own height
; (docs/effects/sine.md, ADR 0069). No exact cycle: it draws into a character set, the VIC shows it.
;
; The band is the one of the DYCP (dycp.s): `rows` rows of 40 columns, column c showing the
; characters c * rows to c * rows + rows - 1, so each column's dots are one strip of 8 * rows bytes.
; The DYCP puts a whole character at one height; here each of its 8 columns of dots has its own:
; dot column k of screen column c stands wave[phase + 8 * c + k] lines low.
;
; Each picture, for each column:
;   1. zeros to the bytes its dots covered in this set (outside them the strip is zero already);
;   2. if all 8 dot columns stand at one height, the character's 8 bytes copied from the font, as in
;      the DYCP (13 cycles a byte);
;   3. else the letter's own code, written by src/sine_scroll.rs for each letter of the text: for each
;      dot column with dots, `ldy wave+k,x`, then for each of its dots `lda (strip),y : ora #dot :
;      sta (strip),y` (13 cycles), with an `iny` from row to row. It touches only the dots there are:
;      about 420 cycles for a capital of the C64's font, whatever the wave.
;
; The work area (src/sine_scroll.rs lays it out, at a multiple of 256):
;   page 0 MIN: for each index i, the least of wave[i] to wave[i + 7]
;   page 1 MAX: the most of them
;   page 2 LO, page 3 HI: each screen code's letter code (HI 0: no letter, the column stays empty)
;   page 4 WAVE: the 256 heights and the first 8 once more (no index wraps), then the letters' code
;
; It writes addresses into its own code: not reentrant, not from an interrupt while the main program
; draws.

        .include "imag.inc"

; The state, as src/sine_scroll.rs lays it out (repr(C)):
STRIPS = 0      ; 2: the first column's strip, in the set to draw
STRIDE = 2      ; 1: 8 * rows
FONT = 3        ; 1: the font's page (it begins at a multiple of 256)
TEXT = 4        ; 2: 40 screen codes
SPANS = 6       ; 2: 80 bytes: each column's first byte of dots and the one after its last, in this set
PHASE = 8       ; 1: the wave's index for column 0's first dot column
AREA = 9        ; 1: the work area's page
COLUMNS = 40

        .section .rodata.c64_fx_sine_zp,"a",@progbits
        .globl  c64_fx_sine_zp
; The zero-page address of the strip pointer, for the letters' code.
c64_fx_sine_zp:
        .byte   __rc4

        .section .bss.c64_fx_sine,"aw",@nobits
xsave:  .zero   1               ; the wave's index for this column

        .section .text.c64_fx_sine_draw,"ax",@progbits
        .globl  c64_fx_sine_draw
; c64_fx_sine_draw(state: *mut State in __rc2/3). Changes A, X, Y, __rc2 to __rc17.
;   X the wave's index (phase + 8 * column); __rc4/5 the column's strip; __rc6/7 the character's
;   8 bytes minus its height (one index Y serves both); __rc8/9 the spans; __rc10/11 the text;
;   __rc12 the font's page; __rc13 the stride; __rc14 the column; __rc15 the screen code;
;   __rc16/17 scratch.
c64_fx_sine_draw:
        ldy     #STRIPS                 ; 2
        lda     (__rc2),y               ; 5
        sta     __rc4                   ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc5                   ; 3
        iny                             ; 2  STRIDE
        lda     (__rc2),y               ; 5
        sta     __rc13                  ; 3
        iny                             ; 2  FONT
        lda     (__rc2),y               ; 5
        sta     __rc12                  ; 3
        iny                             ; 2  TEXT
        lda     (__rc2),y               ; 5
        sta     __rc10                  ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc11                  ; 3
        iny                             ; 2  SPANS
        lda     (__rc2),y               ; 5
        sta     __rc8                   ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc9                   ; 3
        iny                             ; 2  PHASE
        lda     (__rc2),y               ; 5
        tax                             ; 2
        iny                             ; 2  AREA: its pages into the reads of the tables
        lda     (__rc2),y               ; 5
        sta     .Lmin+2                 ; 4
        sta     .Lmin2+2                ; 4
        sta     .Lheight+2              ; 4
        sta     .Lheight2+2             ; 4
        clc                             ; 2
        adc     #1                      ; 2
        sta     .Lmax+2                 ; 4
        sta     .Lmax2+2                ; 4
        adc     #1                      ; 2
        sta     .Llo+2                  ; 4
        adc     #1                      ; 2
        sta     .Lhi+2                  ; 4
        lda     #0                      ; 2
        sta     __rc14                  ; 3
.Lcolumn:
        stx     xsave                   ; 4
; 1. Zeros to the old place; the new one noted: MIN[x] to MAX[x] + 8.
        ldy     __rc14                  ; 3
        lda     (__rc8),y               ; 5  old first
        sta     __rc16                  ; 3
.Lmin:  lda     $ff00,x                 ; 4
        sta     (__rc8),y               ; 6  new first
        tya                             ; 2
        clc                             ; 2
        adc     #COLUMNS                ; 2
        tay                             ; 2
        lda     (__rc8),y               ; 5  old end
        sta     __rc17                  ; 3
.Lmax:  lda     $ff00,x                 ; 4
        clc                             ; 2
        adc     #8                      ; 2
        sta     (__rc8),y               ; 6  new end  (51 with the stx)
; Into the unrolled clearing, n = end - first stores (0 to 48) before its end: Y from end - 1 down.
        lda     __rc17                  ; 3
        sec                             ; 2
        sbc     __rc16                  ; 3  n
        sta     __rc16                  ; 3
        asl     a                       ; 2
        adc     __rc16                  ; 3  3n (carry clear: 2n < 256)
        sta     __rc16                  ; 3
        lda     #<.Lcleared             ; 2
        sec                             ; 2
        sbc     __rc16                  ; 3
        sta     .Lclear+1               ; 4
        lda     #>.Lcleared             ; 2
        sbc     #0                      ; 2
        sta     .Lclear+2               ; 4
        ldy     __rc17                  ; 3
        dey                             ; 2
        lda     #0                      ; 2
.Lclear:
        jmp     $ffff                   ; 3  (46)
        .rept   48
        sta     (__rc4),y               ; 6
        dey                             ; 2  8 per byte
        .endr
.Lcleared:
; 2./3. The letter: none (HI 0), one height for all 8 dot columns, or its code.
        ldy     __rc14                  ; 3
        lda     (__rc10),y              ; 5  the screen code
        tay                             ; 2
.Lhi:   lda     $ff00,y                 ; 4
        beq     .Lnext                  ; 2/3  no letter: the column stays empty
        sta     .Ljsr+2                 ; 4
.Llo:   lda     $ff00,y                 ; 4
        sta     .Ljsr+1                 ; 4
.Lmin2: lda     $ff00,x                 ; 4
.Lmax2: cmp     $ff00,x                 ; 4
        beq     .Lone                   ; 2/3
.Ljsr:  jsr     $ffff                   ; 6  (+ the letter's code and its rts, 6)
        jmp     .Lnext                  ; 3  (46 + the letter's code)
; One height for the whole character: font + 8 * code - height, its 8 bytes copied.
.Lone:  tya                             ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2  code / 32: the page in the font
        clc                             ; 2
        adc     __rc12                  ; 3
        sta     __rc7                   ; 3
        tya                             ; 2
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2  8 * code, low byte
        sec                             ; 2
.Lheight:
        sbc     $ff00,x                 ; 4  - the height
        sta     __rc6                   ; 3
        bcs     5f                      ; 2/3
        dec     __rc7                   ; 5  it borrowed
.Lheight2:
5:      ldy     $ff00,x                 ; 4  (46 to 50)
        .rept   7
        lda     (__rc6),y               ; 5
        sta     (__rc4),y               ; 6
        iny                             ; 2  13 per byte
        .endr
        lda     (__rc6),y               ; 5
        sta     (__rc4),y               ; 6  (+ 102)
; The next column: its strip and its place in the wave.
.Lnext: lda     __rc4                   ; 3
        clc                             ; 2
        adc     __rc13                  ; 3
        sta     __rc4                   ; 3
        bcc     3f                      ; 2/3
        inc     __rc5                   ; 5
3:      lda     xsave                   ; 4
        clc                             ; 2
        adc     #8                      ; 2
        tax                             ; 2
        inc     __rc14                  ; 5
        lda     __rc14                  ; 3
        cmp     #COLUMNS                ; 2
        beq     4f                      ; 2/3
        jmp     .Lcolumn                ; 3
4:      rts                             ; 6

        .section .text.c64_fx_sine_tables,"ax",@progbits
        .globl  c64_fx_sine_tables
; c64_fx_sine_tables(area: u8 in A, its page): MIN[i] and MAX[i], the least and the most of WAVE[i] to
; WAVE[i + 7], for i 0 to 255 (WAVE holds 264 heights). Changes A, X, __rc2, __rc3.
; 113 to 148 cycles an index (+1 for each read past a page), about 33,000 in all.
c64_fx_sine_tables:
        sta     .Ls0+2                  ; 4  MIN
        clc                             ; 2
        adc     #1                      ; 2
        sta     .Ls1+2                  ; 4  MAX
        adc     #3                      ; 2  WAVE
        .irp    k,0,1,2,3,4,5,6,7
        sta     .Lt\k+2                 ; 4
        .endr
        ldx     #0                      ; 2
.Lt0:   lda     0xff00,x                ; 4/5
        sta     __rc2                   ; 3  least
        sta     __rc3                   ; 3  most
        .irp    k,1,2,3,4,5,6,7
.Lt\k:  lda     0xff00+\k,x             ; 4/5
        cmp     __rc2                   ; 3
        bcs     1f                      ; 2/3
        sta     __rc2                   ; 3
1:      cmp     __rc3                   ; 3
        bcc     2f                      ; 2/3
        sta     __rc3                   ; 3  14 to 19
2:
        .endr
        lda     __rc2                   ; 3
.Ls0:   sta     0xff00,x                ; 5
        lda     __rc3                   ; 3
.Ls1:   sta     0xff00,x                ; 5
        inx                             ; 2
        bne     .Lt0                    ; 3/2
        rts                             ; 6

; The description of a letter, as src/sine_scroll.rs lays it out (repr(C)):
GLYPH = 0       ; 8: its bytes
AT = 8          ; 2: where its code goes; afterwards the address after it
WAVEK = 10      ; 2: the address of WAVE
ZPADDR = 12     ; 1: the zero-page address of the strip pointer
COUNT = 13      ; 1: bit 7 set: only count, write nothing

        .section .text.c64_fx_sine_letter,"ax",@progbits
        .globl  c64_fx_sine_letter
; c64_fx_sine_letter(letter: *mut Letter in __rc2/3): the letter's code (see the top), at AT; AT moves
; past it. Changes A, X, Y, __rc4 to __rc12. About 25 cycles a byte of code.
;   __rc4/5 where the next byte goes; __rc6/7 WAVE + k; __rc8 the zero-page address; __rc9 the mode;
;   __rc10 the dot (bit 7 - k); __rc11 the row Y stands at (8: no ldy yet); __rc12 the row r.
c64_fx_sine_letter:
        ldy     #AT                     ; 2
        lda     (__rc2),y               ; 5
        sta     __rc4                   ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc5                   ; 3
        iny                             ; 2  WAVEK
        lda     (__rc2),y               ; 5
        sta     __rc6                   ; 3
        iny                             ; 2
        lda     (__rc2),y               ; 5
        sta     __rc7                   ; 3
        iny                             ; 2  ZPADDR
        lda     (__rc2),y               ; 5
        sta     __rc8                   ; 3
        iny                             ; 2  COUNT
        lda     (__rc2),y               ; 5
        sta     __rc9                   ; 3
        lda     #0x80                   ; 2
        sta     __rc10                  ; 3  dot column 0
.Lk:    lda     #8                      ; 2
        sta     __rc11                  ; 3
        lda     #0                      ; 2
        sta     __rc12                  ; 3
.Lr:    ldy     __rc12                  ; 3
        lda     (__rc2),y               ; 5  GLYPH[r]
        and     __rc10                  ; 3
        beq     .Lnextr                 ; 2/3  no dot
        lda     __rc11                  ; 3
        cmp     #8                      ; 2
        bne     .Lrow                   ; 2/3
        lda     #0xbc                   ; 2  ldy wave+k,x
        jsr     .Lemit                  ; 6
        lda     __rc6                   ; 3
        jsr     .Lemit                  ; 6
        lda     __rc7                   ; 3
        jsr     .Lemit                  ; 6
        lda     #0                      ; 2
        sta     __rc11                  ; 3
.Lrow:  lda     __rc11                  ; 3  an iny to each row down to r
        cmp     __rc12                  ; 3
        bcs     .Ldot                   ; 2/3
        lda     #0xc8                   ; 2
        jsr     .Lemit                  ; 6
        inc     __rc11                  ; 5
        jmp     .Lrow                   ; 3
.Ldot:  lda     #0xb1                   ; 2  lda (strip),y
        jsr     .Lemit                  ; 6
        lda     __rc8                   ; 3
        jsr     .Lemit                  ; 6
        lda     #0x09                   ; 2  ora #dot
        jsr     .Lemit                  ; 6
        lda     __rc10                  ; 3
        jsr     .Lemit                  ; 6
        lda     #0x91                   ; 2  sta (strip),y
        jsr     .Lemit                  ; 6
        lda     __rc8                   ; 3
        jsr     .Lemit                  ; 6
.Lnextr:
        inc     __rc12                  ; 5
        lda     __rc12                  ; 3
        cmp     #8                      ; 2
        bne     .Lr                     ; 3/2
        inc     __rc6                   ; 5  WAVE + k + 1 (WAVE is $xx00: no carry)
        lsr     __rc10                  ; 5
        bcc     .Lk                     ; 3/2  until the dot has left bit 0
        lda     #0x60                   ; 2  rts
        jsr     .Lemit                  ; 6
        ldy     #AT                     ; 2
        lda     __rc4                   ; 3
        sta     (__rc2),y               ; 6
        iny                             ; 2
        lda     __rc5                   ; 3
        sta     (__rc2),y               ; 6
        rts                             ; 6
; A to (__rc4/5), unless only counting; the address on by one. Changes Y.
.Lemit: bit     __rc9                   ; 3
        bmi     1f                      ; 2/3
        ldy     #0                      ; 2
        sta     (__rc4),y               ; 6
1:      inc     __rc4                   ; 5
        bne     2f                      ; 3/2
        inc     __rc5                   ; 5
2:      rts                             ; 6
