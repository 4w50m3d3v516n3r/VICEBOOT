; c64-ui: letters into the strip, and the strip into the picture.
;
; The strip is one row of text: 9 lines of 40 bytes, one after the other. The picture is a bitmap under the
; KERNAL: everything here only writes to it, and writing reaches the RAM there without any switching.
; In the bitmap, the byte to the right is 8 addresses further on.
;
; Calling convention of llvm-mos: pointers in __rc2/3 and __rc4/5, bytes in A, then X.
; Cycle counts: 6502, no page crossings.

        .include "imag.inc"

        .section .bss.c64_ui_strip,"aw",@nobits
        .globl  c64_ui_strip
c64_ui_strip:   .zero 360

        .section .text.c64_ui_clear,"ax",@progbits
        .globl  c64_ui_clear
; void c64_ui_clear(void)
; Empties the strip.
c64_ui_clear:
        lda     #0              ; 2
        ldx     #180            ; 2
.Ltwo:  sta     c64_ui_strip-1,x        ; 5
        sta     c64_ui_strip+179,x      ; 5
        dex                     ; 2
        bne     .Ltwo           ; 3 = 15 for two bytes, 2,700 in all
        rts                     ; 6

        .section .text.c64_ui_letter,"ax",@progbits
        .globl  c64_ui_letter
; void c64_ui_letter(u8 shift, const u8 *shape, u8 *to)
; Puts a letter into the strip, `shift` (0 to 7) dots to the right of where the byte `to` begins. What is there stays.
; For 5 to 7 dots it comes from the other side: 3 to 1 dots to the left, out of the next byte.
c64_ui_letter:
        ldx     #0              ; 2
        cmp     #5              ; 2
        bcc     .Lright         ; 3/2
        eor     #$ff            ; 2  8 - A, as the carry is 1
        adc     #8              ; 2
        dex                     ; 2
.Lright:
        sta     __rc6           ; 3  how many dots
        stx     __rc9           ; 3  and $ff for the left
        ldy     #0              ; 2
.Lline:
        sty     __rc7           ; 3
        lda     (__rc2),y       ; 5
        beq     .Lempty         ; 2/3
        ldy     #0              ; 2
        sty     __rc8           ; 3  what belongs into the next byte
        ldx     __rc6           ; 3
        beq     .Lthere         ; 2/3
        bit     __rc9           ; 3
        bmi     .Lleft          ; 2/3
.Lmove: lsr     a               ; 2
        ror     __rc8           ; 5
        dex                     ; 2
        bne     .Lmove          ; 3 = 12 for a dot
.Lthere:
        ora     (__rc4),y       ; 5
        sta     (__rc4),y       ; 6
        lda     __rc8           ; 3
        beq     .Lempty         ; 3/2
        iny                     ; 2
        ora     (__rc4),y       ; 5
        sta     (__rc4),y       ; 6
.Lempty:
        lda     __rc4           ; 3
        clc                     ; 2
        adc     #40             ; 2
        sta     __rc4           ; 3
        bcc     .Lsame          ; 3/2
        inc     __rc5           ; 5
.Lsame: ldy     __rc7           ; 3
        iny                     ; 2
        cpy     #9              ; 2
        bne     .Lline          ; 3
        rts                     ; 6
.Lleft: sta     __rc8           ; 3
        tya                     ; 2  0
.Lback: asl     __rc8           ; 5
        rol     a               ; 2
        dex                     ; 2
        bne     .Lback          ; 3 = 12 for a dot
        beq     .Lthere         ; 3

        .section .text.c64_ui_out,"ax",@progbits
        .globl  c64_ui_out
; void c64_ui_out(const u8 *from, u8 *to, u8 n, u8 turn)
; n bytes (1 to 40) of a line into the picture; the dots that are 1 in `turn` are turned around.
c64_ui_out:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
        ldx     __rc6           ; 3
        ldy     #0              ; 2
.Lbyte: lda     (__rc2),y       ; 5
        eor     __rc7           ; 3
        sta     (__rc4),y       ; 6
        iny                     ; 2
        lda     __rc4           ; 3  Y went on by 1, so 7 more
        clc                     ; 2
        adc     #7              ; 2
        sta     __rc4           ; 3
        bcc     .Lpage          ; 3/2
        inc     __rc5           ; 5
.Lpage: dex                     ; 2
        bne     .Lbyte          ; 3 = 34 for a byte
        rts                     ; 6

        .section .text.c64_ui_fill,"ax",@progbits
        .globl  c64_ui_fill
; void c64_ui_fill(u8 *to, u8 value, u8 n)
; The same byte n times (1 to 40) into a line of the picture.
c64_ui_fill:
        sta     __rc4           ; 3
        ldy     #0              ; 2
.Lsame_byte:
        lda     __rc4           ; 3
        sta     (__rc2),y       ; 6
        tya                     ; 2
        clc                     ; 2
        adc     #8              ; 2
        tay                     ; 2
        bcc     .Lthis_page     ; 3/2
        inc     __rc3           ; 5
.Lthis_page:
        dex                     ; 2
        bne     .Lsame_byte     ; 3 = 25 for a byte
        rts                     ; 6

        .section .text.c64_ui_cells,"ax",@progbits
        .globl  c64_ui_cells
; void c64_ui_cells(u8 *to, u8 even, u8 odd, u8 n)
; n fields (1 to 40) of 8 lines next to each other: `even` into their lines 0, 2, 4, 6 and `odd` into the others.
c64_ui_cells:
        sta     __rc5           ; 3
        stx     __rc6           ; 3
        ldx     __rc4           ; 3  n
        ldy     #0              ; 2
.Lcell: .rept   4
        lda     __rc5           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     __rc6           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2 = 22 for two lines
        .endr
        bne     .Lcell_page     ; 3/2
        inc     __rc3           ; 5
.Lcell_page:
        dex                     ; 2
        bne     .Lcell          ; 3 = 96 for a field, 12 for a byte
        rts                     ; 6

        .section .text.c64_ui_darken,"ax",@progbits
        .globl  c64_ui_darken
; void c64_ui_darken(u8 *to, u8 dots, u8 n)
; In n lines, one below the other, the dots that are 1 in `dots` become dark. It has to read the picture under the KERNAL:
; for that, interrupts wait for 27 cycles in each line.
c64_ui_darken:
        sta     __rc4           ; 3
        ldy     #0              ; 2
.Ldown: php                     ; 3
        sei                     ; 2
        lda     $01             ; 3
        sta     __rc5           ; 3
        and     #$fd            ; 2  the KERNAL out (and the chips, if BASIC was out)
        sta     $01             ; 3
        lda     (__rc2),y       ; 5
        ora     __rc4           ; 3
        sta     (__rc2),y       ; 6
        lda     __rc5           ; 3
        sta     $01             ; 3
        plp                     ; 4
        inc     __rc2           ; 5
        bne     .Lhigh          ; 3/2
        inc     __rc3           ; 5
.Lhigh: lda     __rc2           ; 3
        and     #7              ; 2
        bne     .Lnext          ; 3/2
        lda     __rc2           ; 3  the next row of fields: 320 - 8 further on
        clc                     ; 2
        adc     #<312           ; 2
        sta     __rc2           ; 3
        lda     __rc3           ; 3
        adc     #>312           ; 2
        sta     __rc3           ; 3
.Lnext: dex                     ; 2
        bne     .Ldown          ; 3 = 64 for a line
        rts                     ; 6

        .section .text.c64_ui_in,"ax",@progbits
        .globl  c64_ui_in
; void c64_ui_in(const u8 *from, u8 *to, u8 n)
; n bytes (1 to 40) of a line of the picture to a place where they lie one after the other. The caller has switched all
; memory to RAM. The way back is c64_ui_out.
c64_ui_in:
        tax                     ; 2
        ldy     #0              ; 2
.Lread: lda     (__rc2),y       ; 5
        sta     (__rc4),y       ; 6
        iny                     ; 2
        lda     __rc2           ; 3  Y went on by 1, so 7 more
        clc                     ; 2
        adc     #7              ; 2
        sta     __rc2           ; 3
        bcc     .Lread_page     ; 3/2
        inc     __rc3           ; 5
.Lread_page:
        dex                     ; 2
        bne     .Lread          ; 3 = 31 for a byte
        rts                     ; 6
