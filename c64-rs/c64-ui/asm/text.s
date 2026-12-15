; c64-ui: text with the proportional font. How wide a text is, where to cut it into lines, and its letters into the strip.
;
; A text is UTF-8, as Rust has it: a pointer and a length. Each character of ASCII is one letter of the font, `£` (two bytes,
; $C2 $A3) is letter 95, and every other character is a `?`. The font: `c64_ui_widths` (dots of each letter, without the empty
; one behind it) and `c64_ui_shapes` (9 bytes for each letter, from the top), made by build.rs from font/desk.txt.
;
; Calling convention of llvm-mos: a pointer in __rc2/3, a 16-bit number in A (low) and X (high); a 16-bit result in A and X.
; The rest goes through c64_ui_x and c64_ui_end. Cycle counts: 6502, no page crossings.

        .include "imag.inc"

        .section .bss.c64_ui_x,"aw",@nobits
        .globl  c64_ui_x, c64_ui_end
; Where the next letter goes, in dots from the strip's left (0 to 319); for `cut`, where the rest begins.
c64_ui_x:       .zero 2
; No dot of a letter may reach this (up to 320); for `cut` and `last_part`, how many dots there are.
c64_ui_end:     .zero 2

        .section .text.c64_ui_text_setup,"ax",@progbits
; __rc10/11: the text's first byte, __rc12/13: the byte behind its end. From __rc2/3 and A/X.
text_setup:
        ldy     __rc2           ; 3
        sty     __rc10          ; 3
        ldy     __rc3           ; 3
        sty     __rc11          ; 3
        clc                     ; 2
        adc     __rc2           ; 3
        sta     __rc12          ; 3
        txa                     ; 2
        adc     __rc3           ; 3
        sta     __rc13          ; 3
        rts                     ; 6

; The next letter: from __rc10/11 on, up to __rc12/13. Carry set: the text is at its end. Otherwise A is the letter, 0 to 95,
; or $FF for a byte inside of a character. Changes A and Y.
next_letter:
        lda     __rc10          ; 3
        cmp     __rc12          ; 3
        lda     __rc11          ; 3
        sbc     __rc13          ; 3
        bcs     .Lend           ; 2/3  at the end
        ldy     #0              ; 2
        lda     (__rc10),y      ; 5
        inc     __rc10          ; 5
        bne     .Lsame_page     ; 3/2
        inc     __rc11          ; 5
.Lsame_page:
        cmp     #$20            ; 2
        bcc     .Lother         ; 2/3  a control character
        cmp     #$7f            ; 2
        bcs     .Lhigh          ; 2/3
        sbc     #$1f            ; 2  the carry is clear: - $20
        clc                     ; 2
        rts                     ; 6  = 59 for a letter of ASCII
.Lhigh: cmp     #$80            ; 2
        bcc     .Lother         ; 2/3  DEL
        cmp     #$c0            ; 2
        bcc     .Linside        ; 2/3  $80 to $BF: inside of a character
        cmp     #$c2            ; 2
        bne     .Lother         ; 2/3
        lda     __rc10          ; 3  $C2: and is the next byte $A3?
        cmp     __rc12          ; 3
        lda     __rc11          ; 3
        sbc     __rc13          ; 3
        bcs     .Lother         ; 2/3  there is none
        lda     (__rc10),y      ; 5
        cmp     #$a3            ; 2
        bne     .Lother         ; 2/3
        lda     #95             ; 2  £. Its second byte comes next, inside of the character.
        clc                     ; 2
        rts                     ; 6
.Lother:
        lda     #$1f                   ; 2
        clc                     ; 2
        rts                     ; 6
.Linside:
        lda     #$ff            ; 2
        clc                     ; 2
.Lend:  rts                     ; 6

        .section .text.c64_ui_width,"ax",@progbits
        .globl  c64_ui_width
; u16 c64_ui_width(const u8 *text, u16 len): how many dots wide the text is, with the empty dot behind each letter.
c64_ui_width:
        jsr     text_setup      ; 41
        lda     #0              ; 2
        sta     __rc14          ; 3  the sum
        sta     __rc15          ; 3
.Lwidth_next:
        jsr     next_letter     ; 6 + 59
        bcs     .Lwidth_done    ; 2/3
        tay                     ; 2
        bmi     .Lwidth_next    ; 2/3  inside of a character
        lda     c64_ui_widths,y ; 4
        sec                     ; 2  and the empty dot
        adc     __rc14          ; 3
        sta     __rc14          ; 3
        bcc     .Lwidth_next    ; 3/2 = 89 for a letter of ASCII
        inc     __rc15          ; 5
        bcs     .Lwidth_next    ; 3  always
.Lwidth_done:
        lda     __rc14          ; 3
        ldx     __rc15          ; 3
        rts                     ; 6

        .section .text.c64_ui_text,"ax",@progbits
        .globl  c64_ui_text
; void c64_ui_text(const u8 *text, u16 len): puts the letters into the strip, from c64_ui_x on. A letter that would reach
; c64_ui_end (320 at most) is left out, with all behind it. Afterwards c64_ui_x is behind the last letter and its empty dot.
c64_ui_text:
        jsr     text_setup      ; 41
.Ltext_next:
        jsr     next_letter     ; 6 + 59
        bcs     .Ltext_done     ; 2/3
        tay                     ; 2
        bmi     .Ltext_next     ; 2/3
        sta     __rc14          ; 3  the letter
        lda     c64_ui_widths,y ; 4  where it ends
        clc                     ; 2
        adc     c64_ui_x        ; 4
        sta     __rc16          ; 3
        lda     #0              ; 2
        adc     c64_ui_x+1      ; 4
        sta     __rc17          ; 3
        lda     c64_ui_end      ; 4  does it fit?
        cmp     __rc16          ; 3
        lda     c64_ui_end+1    ; 4
        sbc     __rc17          ; 3
        bcc     .Ltext_done     ; 2/3  no: end < its end
        lda     #0              ; 2  its shape: 9 bytes for each letter
        sta     __rc3           ; 3
        lda     __rc14          ; 3
        asl     a               ; 2
        rol     __rc3           ; 5
        asl     a               ; 2
        rol     __rc3           ; 5
        asl     a               ; 2
        rol     __rc3           ; 5
        adc     __rc14          ; 3  the carry is clear: 95 * 8 has 10 bits
        bcc     .Lnine          ; 3/2
        inc     __rc3           ; 5
        clc                     ; 2
.Lnine: adc     #mos16lo(c64_ui_shapes) ; 2
        sta     __rc2           ; 3
        lda     __rc3           ; 3
        adc     #mos16hi(c64_ui_shapes) ; 2
        sta     __rc3           ; 3
        lda     c64_ui_x+1      ; 4  the byte of the strip: x / 8, with x below 320
        lsr     a               ; 2
        lda     c64_ui_x        ; 4
        ror     a               ; 2
        lsr     a               ; 2
        lsr     a               ; 2
        clc                     ; 2
        adc     #mos16lo(c64_ui_strip) ; 2
        sta     __rc4           ; 3
        lda     #mos16hi(c64_ui_strip) ; 2
        adc     #0              ; 2
        sta     __rc5           ; 3
        lda     c64_ui_x        ; 4  and the dots to the right of it
        and     #7              ; 2
        jsr     c64_ui_letter   ; changes __rc2 to __rc9 only
        lda     __rc16          ; 3  behind it the empty dot
        clc                     ; 2
        adc     #1              ; 2
        sta     c64_ui_x        ; 4
        lda     __rc17          ; 3
        adc     #0              ; 2
        sta     c64_ui_x+1      ; 4
        jmp     .Ltext_next     ; 3
.Ltext_done:
        rts                     ; 6

        .section .text.c64_ui_cut,"ax",@progbits
        .globl  c64_ui_cut
; u16 c64_ui_cut(const u8 *text, u16 len): cuts the text for a line of c64_ui_end dots. Gives how many bytes are in the line,
; and c64_ui_x is where the rest begins. Cut at the last space in front of the first letter that doesn't fit (the space
; disappears); if there is none, in front of that letter, but behind the first byte at least. The empty dot behind the last
; letter may be outside, and so may a space.
;   __rc2/3 the text, __rc4/5 where the letter begins, __rc14/15 dots so far, __rc16/17 c64_ui_end + 1, __rc18/19 the last space
c64_ui_cut:
        jsr     text_setup      ; 41
        lda     c64_ui_end      ; 4
        clc                     ; 2
        adc     #1              ; 2
        sta     __rc16          ; 3
        lda     c64_ui_end+1    ; 4
        adc     #0              ; 2
        sta     __rc17          ; 3
        lda     #0              ; 2
        sta     __rc14          ; 3
        sta     __rc15          ; 3
        lda     __rc2           ; 3  none: one at the very beginning counts as none, too
        sta     __rc18          ; 3
        lda     __rc3           ; 3
        sta     __rc19          ; 3
.Lcut_next:
        lda     __rc10          ; 3
        sta     __rc4           ; 3
        lda     __rc11          ; 3
        sta     __rc5           ; 3
        jsr     next_letter     ; 6 + 59
        bcs     .Lcut_all       ; 2/3
        tay                     ; 2
        bmi     .Lcut_next      ; 2/3
        bne     .Lcut_letter    ; 3/2  letter 0 is the space
        lda     __rc4           ; 3
        sta     __rc18          ; 3
        lda     __rc5           ; 3
        sta     __rc19          ; 3
.Lcut_letter:
        lda     c64_ui_widths,y ; 4
        sec                     ; 2
        adc     __rc14          ; 3
        sta     __rc14          ; 3
        bcc     .Lcut_sum       ; 3/2
        inc     __rc15          ; 5
.Lcut_sum:
        cpy     #0              ; 2  a space may be outside
        beq     .Lcut_next      ; 2/3
        lda     __rc16          ; 3
        cmp     __rc14          ; 3
        lda     __rc17          ; 3
        sbc     __rc15          ; 3
        bcs     .Lcut_next      ; 3/2 = 128 for a letter of ASCII that fits
        lda     __rc18          ; 3  too wide. Was there a space?
        cmp     __rc2           ; 3
        bne     .Lcut_space     ; 2/3
        lda     __rc19          ; 3
        cmp     __rc3           ; 3
        bne     .Lcut_space     ; 2/3
        lda     __rc4           ; 3  no: in front of this letter, unless it is the first
        cmp     __rc2           ; 3
        bne     .Lcut_here      ; 2/3
        lda     __rc5           ; 3
        cmp     __rc3           ; 3
        bne     .Lcut_here      ; 2/3
        inc     __rc4           ; 5  behind the first byte
        bne     .Lcut_here      ; 3/2
        inc     __rc5           ; 5
.Lcut_here:
        lda     __rc4           ; 3  the rest begins there, too
        sta     __rc6           ; 3
        lda     __rc5           ; 3
        sta     __rc7           ; 3
        jmp     .Lcut_out       ; 3
.Lcut_space:
        lda     __rc18          ; 3  in front of the space, and the rest behind it
        sta     __rc4           ; 3
        clc                     ; 2
        adc     #1              ; 2
        sta     __rc6           ; 3
        lda     __rc19          ; 3
        sta     __rc5           ; 3
        adc     #0              ; 2
        sta     __rc7           ; 3
        jmp     .Lcut_out       ; 3
.Lcut_all:
        lda     __rc12          ; 3  all of it fits
        sta     __rc4           ; 3
        sta     __rc6           ; 3
        lda     __rc13          ; 3
        sta     __rc5           ; 3
        sta     __rc7           ; 3
.Lcut_out:
        sec                     ; 2  from places to numbers
        lda     __rc6           ; 3
        sbc     __rc2           ; 3
        sta     c64_ui_x        ; 4
        lda     __rc7           ; 3
        sbc     __rc3           ; 3
        sta     c64_ui_x+1      ; 4
        sec                     ; 2
        lda     __rc4           ; 3
        sbc     __rc2           ; 3
        tay                     ; 2
        lda     __rc5           ; 3
        sbc     __rc3           ; 3
        tax                     ; 2
        tya                     ; 2
        rts                     ; 6

        .section .text.c64_ui_last_part,"ax",@progbits
        .globl  c64_ui_last_part
; u16 c64_ui_last_part(const u8 *text, u16 len): where the text must begin, so that its end fits into c64_ui_end dots.
; Only for ASCII: each byte is a letter, and what isn't one of ASCII a `?`.
c64_ui_last_part:
        jsr     text_setup      ; 41  __rc12/13: the place behind the end, from there back to __rc2/3
        lda     #0              ; 2
        sta     __rc14          ; 3  dots so far
        sta     __rc15          ; 3
.Llast_next:
        lda     __rc12          ; 3
        cmp     __rc2           ; 3
        bne     .Llast_back     ; 2/3
        lda     __rc13          ; 3
        cmp     __rc3           ; 3
        beq     .Llast_done     ; 2/3  all of it fits
.Llast_back:
        lda     __rc12          ; 3  one byte back
        bne     .Llast_page     ; 3/2
        dec     __rc13          ; 5
.Llast_page:
        dec     __rc12          ; 5
        ldy     #0              ; 2
        lda     (__rc12),y      ; 5
        sec                     ; 2
        sbc     #$20            ; 2
        cmp     #$5f            ; 2  $20 to $7E
        bcc     .Llast_letter   ; 3/2
        lda     #$1f                   ; 2
.Llast_letter:
        tay                     ; 2
        lda     c64_ui_widths,y ; 4
        sec                     ; 2
        adc     __rc14          ; 3
        sta     __rc14          ; 3
        bcc     .Llast_sum      ; 3/2
        inc     __rc15          ; 5
.Llast_sum:
        lda     c64_ui_end      ; 4  still inside?
        cmp     __rc14          ; 3
        lda     c64_ui_end+1    ; 4
        sbc     __rc15          ; 3
        bcs     .Llast_next     ; 3/2 = 77 for a byte
        inc     __rc12          ; 5  no: without this one
        bne     .Llast_done     ; 3/2
        inc     __rc13          ; 5
.Llast_done:
        sec                     ; 2
        lda     __rc12          ; 3
        sbc     __rc2           ; 3
        tay                     ; 2
        lda     __rc13          ; 3
        sbc     __rc3           ; 3
        tax                     ; 2
        tya                     ; 2
        rts                     ; 6
