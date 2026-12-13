; c64-gfx: drawing on a bitmap, hires or multicolor, with any pen (gfx::Canvas).
;
; A dot is always   byte = (byte | or[p]) ^ xor[p]   with p, its place in the byte from the left: 0 to 7,
; or 0 to 3 in multicolor. canvas.rs fills the tables: draw (mask, 0), erase (mask, mask), invert
; (0, mask), a colour (mask, the bits of the mask that the colour doesn't have).
;
; The bitmap may be under the KERNAL. Writing reaches the RAM there, but reading shows the ROM, so the KERNAL
; is switched out for that one byte, with IRQs blocked for less than 40 cycles.
; An NMI in between goes to c64-mem's handler in the RAM ($fffa), which acknowledges it.
;
; Rust has checked that everything is on the screen. Not for interrupt handlers while the main program
; draws: the routines change themselves.

        .include "imag.inc"

PTR    = __rc2                  ; the byte's field: the address of its first line
BITS   = __rc9

        .section .bss.c64_gfx,"aw",@nobits
        .globl  c64_gfx_or, c64_gfx_xor, c64_gfx_dots, c64_gfx_base, c64_gfx_left, c64_gfx_test
c64_gfx_or:     .zero 9         ; [8]: for a whole byte
c64_gfx_xor:    .zero 9
c64_gfx_dots:   .zero 1         ; dots in a byte: 8 or 4
c64_gfx_base:   .zero 1         ; high byte of the bitmap's address
c64_gfx_left:   .zero 9         ; [p]: the mask for the dots from p to the end; [dots] = 0
c64_gfx_test:   .zero 1         ; 2 if the KERNAL can cover it ($01 bit 1), else 0

; Sets the dot: X its place, Y its line in the field.
        .macro  DOT banked
        .if     \banked
        php                     ; 3
        sei                     ; 2
        lda     __rc16          ; 3
        sta     $01             ; 3
        .endif
        lda     (PTR),y         ; 5
        ora     c64_gfx_or,x    ; 4
        eor     c64_gfx_xor,x   ; 4
        sta     (PTR),y         ; 6  19
        .if     \banked
        lda     __rc17          ; 3
        sta     $01             ; 3
        plp                     ; 4  40
        .endif
        .endm

; One field to the right.
        .macro  RIGHT
        ldx     #0              ; 2
        lda     PTR             ; 3
        clc                     ; 2
        adc     #8              ; 2
        sta     PTR             ; 3
        bcc     .Lr\@           ; 3/2
        inc     PTR+1           ; 5
.Lr\@:
        .endm

        .section .text.c64_gfx_at,"ax",@progbits
; A, X: x, low and high byte; __rc2: y. Gives PTR, X the dot's place in its byte, Y the line in the
; field, and the values for $01 in __rc16 (RAM) and __rc17 (as it is). Zero flag clear: the KERNAL covers
; the bitmap. Changes __rc4.
;       320 * row = 256 * (row + row / 4) + 64 * (row % 4)
c64_gfx_at:
        sta     __rc4           ; 3
        ldy     c64_gfx_dots    ; 4
        cpy     #8              ; 2
        beq     .Lhires         ; 3/2
        asl     a               ; 2  multicolor: 4 dots are 8 bytes
        bcc     .Lhires         ; 3/2
        inx                     ; 2
.Lhires:
        and     #$f8            ; 2
        sta     __rc5           ; 3
        stx     __rc6           ; 3
        lda     __rc2           ; 3
        and     #7              ; 2
        tay                     ; 2
        lda     __rc2           ; 3
        lsr     a               ; 2
        lsr     a               ; 2
        lsr     a               ; 2
        sta     __rc3           ; 3  row
        lsr     a               ; 2
        ror     __rc2           ; 5
        lsr     a               ; 2
        ror     __rc2           ; 5  bits 7, 6: row % 4
        clc                     ; 2
        adc     __rc3           ; 3
        adc     __rc6           ; 3
        adc     c64_gfx_base    ; 4
        sta     __rc3           ; 3
        lda     __rc2           ; 3
        and     #$c0            ; 2
        clc                     ; 2
        adc     __rc5           ; 3
        sta     __rc2           ; 3
        bcc     .L1             ; 3/2
        inc     __rc3           ; 5
.L1:    ldx     c64_gfx_dots    ; 4
        dex                     ; 2
        txa                     ; 2
        and     __rc4           ; 3
        tax                     ; 2
        lda     $01             ; 3
        sta     __rc17          ; 3
        and     #$f8            ; 2
        ora     #$05            ; 2  RAM, chips, RAM
        sta     __rc16          ; 3
        lda     $01             ; 3
        and     c64_gfx_test    ; 4
        rts                     ; 6

        .section .text.c64_gfx_dot,"ax",@progbits
        .globl  c64_gfx_dot
; void c64_gfx_dot(u16 x, u8 y)
c64_gfx_dot:
        jsr     c64_gfx_at
        bne     .Lbanked
        DOT     0
        rts
.Lbanked:
        DOT     1
        rts

        .section .text.c64_gfx_get,"ax",@progbits
        .globl  c64_gfx_get
; u8 c64_gfx_get(u16 x, u8 y): 0 or 1, in multicolor 0 to 3
c64_gfx_get:
        jsr     c64_gfx_at
        php
        sei
        lda     __rc16
        sta     $01
        lda     (PTR),y
        sta     BITS
        lda     __rc17
        sta     $01
        plp
        lda     c64_gfx_dots
        cmp     #8
        beq     .Lone
        txa                     ; two bits for a dot
        asl     a
        tax
        inx
.Lone:  lda     BITS            ; the dot's last bit goes to bit 0: 7 - X places to the right
.Lshift:
        cpx     #7
        beq     .Lthere
        lsr     a
        inx
        bne     .Lshift
.Lthere:
        ldx     c64_gfx_dots
        cpx     #8
        beq     .Lbit
        and     #3
        rts
.Lbit:  and     #1
        rts

        .section .rodata.c64_gfx_wide,"a",@progbits
; Four dots of a letter, as four multicolor dots of two bits.
c64_gfx_wide:
        .byte   $00, $03, $0c, $0f, $30, $33, $3c, $3f, $c0, $c3, $cc, $cf, $f0, $f3, $fc, $ff

        .section .text.c64_gfx_letter,"ax",@progbits
        .globl  c64_gfx_letter
; void c64_gfx_letter(u16 x, u8 y, const u8 *shape): 8 x 8 dots, drawn where a bit is 1. The shape lies
; in memory that is always visible.
;   __rc18/19 shape    __rc10 its row    __rc12 the line in the field    __rc8 places to shift
;   BITS, __rc11, __rc7: the row in up to three bytes
c64_gfx_letter:
        ldy     __rc4
        sty     __rc18
        ldy     __rc5
        sty     __rc19
        jsr     c64_gfx_at
        sty     __rc12
        lda     c64_gfx_dots
        cmp     #8
        beq     .Lplaces
        txa
        asl     a
        tax
.Lplaces:
        stx     __rc8
        lda     #0
        sta     __rc10
.Lrow_of_letter:
        ldy     __rc10          ; 3
        lda     (__rc18),y      ; 5
        beq     .Lrow_done      ; 2
        ldy     c64_gfx_dots    ; 4
        cpy     #8              ; 2
        beq     .Lnarrow        ; 3
        pha
        lsr     a
        lsr     a
        lsr     a
        lsr     a
        tay
        lda     c64_gfx_wide,y
        sta     BITS
        pla
        and     #15
        tay
        lda     c64_gfx_wide,y
        jmp     .Lsecond
.Lnarrow:
        sta     BITS            ; 3
        lda     #0              ; 2
.Lsecond:
        sta     __rc11          ; 3
        lda     #0              ; 2
        sta     __rc7           ; 3
        ldx     __rc8           ; 3
        beq     .Lshifted       ; 3/2
.Lmove: lsr     BITS            ; 5
        ror     __rc11          ; 5
        ror     __rc7           ; 5
        dex                     ; 2
        bne     .Lmove          ; 3 = 20 for a place
.Lshifted:
        ldy     __rc12          ; 3
        lda     BITS            ; 3
        beq     .Lbyte2         ; 2
        jsr     c64_gfx_masked  ; 65
.Lbyte2:
        lda     __rc11          ; 3
        beq     .Lbyte3         ; 3/2
        lda     __rc12
        ora     #8
        tay
        lda     __rc11
        jsr     c64_gfx_masked
.Lbyte3:
        lda     __rc7           ; 3
        beq     .Lrow_done      ; 3/2
        lda     __rc12
        ora     #16
        tay
        lda     __rc7
        jsr     c64_gfx_masked
.Lrow_done:
        inc     __rc12          ; 5
        lda     __rc12          ; 3
        cmp     #8              ; 2
        bne     .Lsame_field    ; 3
        lda     PTR             ; the field below: 320 bytes further
        clc
        adc     #64
        sta     PTR
        lda     PTR+1
        adc     #1
        sta     PTR+1
        lda     #0
        sta     __rc12
.Lsame_field:
        inc     __rc10          ; 5
        lda     __rc10          ; 3
        cmp     #8              ; 2
        beq     .Lletter_done   ; 2
        jmp     .Lrow_of_letter ; 3
.Lletter_done:
        rts

        .section .text.c64_gfx_line,"ax",@progbits
        .globl  c64_gfx_line_flat, c64_gfx_line_steep
; void c64_gfx_line_flat(u16 x, u8 y, u16 dx, u8 dy, u8 up, u16 e, u16 n): a line with dx >= dy, n dots of
; it, from x, y to the right. up: not 0 if it goes up.
; void c64_gfx_line_steep(...): the same for dy > dx; e and n below 256.
;
; Bresenham: `e` begins with half of the long side (or, for a line that comes in from outside of the
; picture, with what is left of it there); each dot takes the short side away, and below 0 it is
; time for a step to the side, and the long side comes back.
;   __rc7/8 e    __rc9/10 dots left    __rc11 dy    __rc12/13 dx    __rc18, __rc19: see below
c64_gfx_setup:
        pha
        lda     __rc3
        sta     __rc12
        lda     __rc4
        sta     __rc13
        lda     __rc5
        sta     __rc11
        lda     __rc9           ; so that dec and bne count both bytes
        beq     .Lcount
        inc     __rc10
.Lcount:
        lda     __rc6
        bne     .Lup
        lda     #$c8            ; iny
        ldy     #8              ; the line that isn't there any more
        sty     __rc18
        ldy     #0              ; the first line of the next field
        jmp     .Ldir
.Lup:   lda     #$88            ; dey
        ldy     #$ff
        sty     __rc18
        ldy     #7
.Ldir:  sty     __rc19
        sta     .Lsteps_f0
        sta     .Lsteps_f1
        sta     .Lsteps_s0
        sta     .Lsteps_s1
        pla
        jmp     c64_gfx_at

; The next field below or above: Y and PTR.
c64_gfx_field:
        ldy     __rc19          ; 3
        bne     .Labove         ; 2/3
        lda     PTR             ; 3
        clc                     ; 2
        adc     #64             ; 2
        sta     PTR             ; 3
        lda     PTR+1           ; 3
        adc     #1              ; 2
        sta     PTR+1           ; 3
        rts                     ; 6
.Labove:
        lda     PTR             ; 3
        sec                     ; 2
        sbc     #64             ; 2
        sta     PTR             ; 3
        lda     PTR+1           ; 3
        sbc     #1              ; 2
        sta     PTR+1           ; 3
        rts                     ; 6

c64_gfx_line_flat:
        jsr     c64_gfx_setup
        bne     .Lflat1
        .macro  FLAT banked
.Lflat\banked:
        DOT     \banked         ; 19 or 40
        dec     __rc9          ; 5
        beq     .Lf_count\banked ; 2
.Lf_go\banked:
        inx                     ; 2
        cpx     c64_gfx_dots    ; 4
        beq     .Lf_right\banked ; 2
.Lf_e\banked:
        lda     __rc7          ; 3
        sec                     ; 2
        sbc     __rc11          ; 3
        sta     __rc7          ; 3
        bcs     .Lflat\banked   ; 3  = 48 or 69 for a dot
        lda     __rc8          ; 3
        beq     .Lf_side\banked ; 3/2
        dec     __rc8          ; 5
        jmp     .Lflat\banked   ; 3
.Lf_side\banked:
        lda     __rc7          ; 3
        clc                     ; 2
        adc     __rc12           ; 3
        sta     __rc7          ; 3
        lda     __rc13          ; 3
        adc     #$ff            ; 2  the borrow
        sta     __rc8          ; 3
.Lsteps_f\banked:
        iny                     ; 2  or dey
        cpy     __rc18          ; 3
        bne     .Lflat\banked   ; 3
        jsr     c64_gfx_field
        jmp     .Lflat\banked
.Lf_count\banked:
        dec     __rc10
        bne     .Lf_go\banked
        rts
.Lf_right\banked:
        RIGHT
        jmp     .Lf_e\banked
        .endm
        FLAT    0
        FLAT    1

c64_gfx_line_steep:
        jsr     c64_gfx_setup
        bne     .Lsteep1
        .macro  STEEP banked
.Lsteep\banked:
        DOT     \banked         ; 19 or 40
        dec     __rc9          ; 5
        beq     .Ls_end\banked  ; 2
.Lsteps_s\banked:
        iny                     ; 2  or dey
        cpy     __rc18          ; 3
        beq     .Ls_field\banked ; 2
.Ls_e\banked:
        lda     __rc7          ; 3
        sec                     ; 2
        sbc     __rc12           ; 3
        sta     __rc7          ; 3
        bcs     .Lsteep\banked  ; 3  = 47 or 68 for a dot
        adc     __rc11          ; 3
        sta     __rc7          ; 3
        inx                     ; 2
        cpx     c64_gfx_dots    ; 4
        bne     .Lsteep\banked  ; 3
        RIGHT
        jmp     .Lsteep\banked
.Ls_field\banked:
        jsr     c64_gfx_field
        jmp     .Ls_e\banked
.Ls_end\banked:
        rts
        .endm
        STEEP   0
        STEEP   1

        .section .text.c64_gfx_row,"ax",@progbits
        .globl  c64_gfx_row
; void c64_gfx_row(u16 x, u8 y, u16 n): n dots in a row, at least 1. Whole bytes take 25 cycles.
;   __rc9/10 dots left, counted from the beginning of the byte    __rc12 their low byte
c64_gfx_row:
        ldy     __rc3
        sty     __rc9
        ldy     __rc4
        sty     __rc10
        jsr     c64_gfx_at
        stx     __rc11
        txa
        clc
        adc     __rc9
        sta     __rc9
        bcc     .Lrow
        inc     __rc10
.Lrow:  cpx     #0
        beq     .Lwhole
        lda     __rc10
        bne     .Lopen
        lda     __rc9
        cmp     c64_gfx_dots
        bcs     .Lopen
        tax                     ; begins and ends in the same byte
        lda     c64_gfx_left,x
        eor     #$ff
        ldx     __rc11
        and     c64_gfx_left,x
        jmp     c64_gfx_masked
.Lopen: lda     c64_gfx_left,x  ; the first byte, up to its end
        jsr     c64_gfx_masked
        jsr     c64_gfx_next
        lda     __rc9
        sec
        sbc     c64_gfx_dots
        sta     __rc9
        bcs     .Lwhole
        dec     __rc10
.Lwhole:
        lda     __rc9
        sta     __rc12
        lsr     __rc10
        ror     __rc9
        lsr     __rc10
        ror     __rc9           ; divided by 4
        lda     c64_gfx_dots
        cmp     #8
        bne     .Lfour
        lsr     __rc9           ; by 8
.Lfour: ldx     __rc9
        beq     .Lrest
        lda     c64_gfx_or+8
        beq     .Linvert
        eor     c64_gfx_xor+8
        sta     __rc11
.Lstore:
        lda     __rc11          ; 3  writing goes to the RAM, also under the KERNAL
        sta     (PTR),y         ; 6
        tya                     ; 2
        clc                     ; 2
        adc     #8              ; 2
        tay                     ; 2
        bcc     .Lsame          ; 3
        inc     PTR+1
.Lsame: dex                     ; 2
        bne     .Lstore         ; 3  = 25
        beq     .Lrest
.Linvert:
        lda     #$ff
        jsr     c64_gfx_masked
        jsr     c64_gfx_next
        dex
        bne     .Linvert
.Lrest: ldx     c64_gfx_dots
        dex
        txa
        and     __rc12
        beq     .Lnone
        tax
        lda     c64_gfx_left,x
        eor     #$ff
        jmp     c64_gfx_masked
.Lnone: rts

c64_gfx_next:
        tya                     ; 2
        clc                     ; 2
        adc     #8              ; 2
        tay                     ; 2
        bcc     .Lsame2         ; 3
        inc     PTR+1
.Lsame2:
        rts                     ; 6

; A: the dots of the byte at (PTR),y that the pen touches. Keeps X and Y.
c64_gfx_masked:
        sta     __rc13          ; 3
        and     c64_gfx_or+8    ; 4
        sta     __rc14          ; 3
        lda     __rc13          ; 3
        and     c64_gfx_xor+8   ; 4
        sta     __rc13          ; 3
        php                     ; 3
        sei                     ; 2
        lda     __rc16          ; 3
        sta     $01             ; 3
        lda     (PTR),y         ; 5
        ora     __rc14          ; 3
        eor     __rc13          ; 3
        sta     (PTR),y         ; 6
        lda     __rc17          ; 3
        sta     $01             ; 3
        plp                     ; 4
        rts                     ; 6

        .section .text.c64_gfx_clear,"ax",@progbits
        .globl  c64_gfx_clear
; void c64_gfx_clear(u8 page, u8 value): 8000 bytes from 256 * page on. 5 cycles for a byte, 41,000 in
; all, two pictures; memset takes 9. Writes the addresses into its own code first.
c64_gfx_clear:
        ldy     #2              ; the high byte of the first address
        clc
.Laddress:  sta     .Lstores,y      ; 5
        adc     #1              ; 2  never carries: the last page is $ff
        iny                     ; 2
        iny                     ; 2
        iny                     ; 2
        cpy     #31*3+2         ; 2
        bcc     .Laddress           ; 3
        sta     .Ltail+2
        txa
        ldx     #0
.Lstores:
        .rept   31
        sta     $ff00,x         ; 5
        .endr
        inx                     ; 2
        bne     .Lstores        ; 3  160 for 31 bytes
        ldx     #63
.Ltail: sta     $ff00,x         ; 5
        dex                     ; 2
        bpl     .Ltail          ; 3
        rts
