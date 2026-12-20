; c64-ui: the terminal's characters on the text screen at $0400, and their colours in the colour RAM at $D800.
;
; The screen and the colour RAM are always there: nothing is switched. A character's colour lies $D400 bytes
; behind it.
;
; Calling convention of llvm-mos: pointers in __rc2/3 and __rc4/5, then bytes in A, X, and __rc6 on.
; Cycle counts: 6502, no page crossings unless a comment says so. Checked against the disassembly of `terminal.elf`.

        .include "imag.inc"

        .section .text.c64_term_put,"ax",@progbits
        .globl  c64_term_put
; u8 c64_term_put(u8 *to, const u8 *text, u8 len, u8 room, u8 color)
; Writes the UTF-8 text (its first `len` bytes) to the screen at `to`, at most `room` characters, as screen codes of
; the C64's lower-case font. Each one gets `color` (bits 0-3) in the colour RAM, and is reversed if bit 7 of `color`
; is 1. Gives how many characters it wrote.
; ASCII becomes its screen code (`c64_term_codes`), `£` (C2 A3) the pound sign, any other character a `?`.
c64_term_put:
        stx     __rc7           ; 3  room
        sta     __rc8           ; 3  bytes left
        lda     __rc6           ; 3
        and     #$80            ; 2
        sta     __rc9           ; 3  reversed?
        lda     __rc2           ; 3  where the colours go: to + $D400
        sta     __rc10          ; 3
        lda     __rc3           ; 3
        clc                     ; 2
        adc     #$d4            ; 2
        sta     __rc11          ; 3
        ldy     #0              ; 2  characters written
.Lnext:
        cpy     __rc7           ; 3
        beq     .Ldone          ; 2/3  the room is full
        lda     __rc8           ; 3
        beq     .Ldone          ; 2/3  the text is done
        dec     __rc8           ; 5
        ldx     #0              ; 2
        lda     (__rc4,x)       ; 6  the next byte of the text
        tax                     ; 2
        inc     __rc4           ; 5
        bne     .Lread          ; 3/2
        inc     __rc5           ; 5
.Lread:
        txa                     ; 2  its flags again: `inc` has changed them
        bmi     .Lwide          ; 2/3  not ASCII
        lda     c64_term_codes,x        ; 4/5
.Lput:
        ora     __rc9           ; 3
        sta     (__rc2),y       ; 6
        lda     __rc6           ; 3
        sta     (__rc10),y      ; 6  the colour RAM keeps bits 0-3
        iny                     ; 2
        bne     .Lnext          ; 3  always: at most 40 characters
        ; = 64 cycles for a character of ASCII; 65 when its entry of `c64_term_codes` lies in the next page (the linker
        ; places the table: not aligned, which would cost up to 127 bytes for 1 cycle), 68 when the text crosses a page
.Ldone:
        tya                     ; 2
        rts                     ; 6
.Lwide:
        ; A byte of $80 or more. One from $80 to $BF continues a character: left out. One from $C0 on begins one: a `?`,
        ; or `£` for C2 A3.
        cmp     #$c0            ; 2
        bcc     .Lnext          ; 2/3
        cmp     #$c2            ; 2
        bne     .Lquestion      ; 2/3
        lda     __rc8           ; 3
        beq     .Lquestion      ; 2/3  nothing behind it
        ldx     #0              ; 2
        lda     (__rc4,x)       ; 6
        cmp     #$a3            ; 2
        bne     .Lquestion      ; 2/3
        dec     __rc8           ; 5  take the A3 too
        inc     __rc4           ; 5
        bne     .Lpound         ; 3/2
        inc     __rc5           ; 5
.Lpound:
        lda     #$1c            ; 2  the pound sign
        bne     .Lput           ; 3  always
.Lquestion:
        lda     #$3f            ; 2  `?`
        bne     .Lput           ; 3  always

        .section .text.c64_term_fill,"ax",@progbits
        .globl  c64_term_fill
; void c64_term_fill(u8 *to, u8 code, u8 n, u8 color)
; Writes the screen code `code` `n` times (1 to 128) from `to`, each in `color`.
c64_term_fill:
        sta     __rc5           ; 3  __rc4 is the colour
        lda     __rc2           ; 3
        sta     __rc6           ; 3
        lda     __rc3           ; 3
        clc                     ; 2
        adc     #$d4            ; 2
        sta     __rc7           ; 3
        txa                     ; 2
        tay                     ; 2
        dey                     ; 2
        bmi     .Lempty         ; 2/3  n = 0
.Lfill:
        lda     __rc5           ; 3
        sta     (__rc2),y       ; 6
        lda     __rc4           ; 3
        sta     (__rc6),y       ; 6
        dey                     ; 2
        bpl     .Lfill          ; 3 = 23 for a character
.Lempty:
        rts                     ; 6

        .section .text.c64_term_turn,"ax",@progbits
        .globl  c64_term_turn
; void c64_term_turn(u8 *to, u8 n)
; Reverses `n` characters (1 to 128) from `to`: light on dark becomes dark on light, and back.
c64_term_turn:
        tay                     ; 2
        dey                     ; 2
        bmi     .Lnone          ; 2/3
.Lturn:
        lda     (__rc2),y       ; 5
        eor     #$80            ; 2
        sta     (__rc2),y       ; 6
        dey                     ; 2
        bpl     .Lturn          ; 3 = 18 for a character
.Lnone:
        rts                     ; 6

        .section .rodata.c64_term_codes,"a",@progbits
        .globl  c64_term_codes
; The screen code of each ASCII character in the lower-case font. What the font lacks: control characters become a
; space, `\`, `{`, `}`, `~` and DEL a `?`; `^` is the arrow up, `_` the line at the bottom of its field (100), `` ` ``
; an apostrophe, `|` the line from top to bottom (93).
c64_term_codes:
        .byte   $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20
        .byte   $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20, $20
        .byte   $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $2a, $2b, $2c, $2d, $2e, $2f
        .byte   $30, $31, $32, $33, $34, $35, $36, $37, $38, $39, $3a, $3b, $3c, $3d, $3e, $3f
        .byte   $00, $41, $42, $43, $44, $45, $46, $47, $48, $49, $4a, $4b, $4c, $4d, $4e, $4f
        .byte   $50, $51, $52, $53, $54, $55, $56, $57, $58, $59, $5a, $1b, $3f, $1d, $1e, $64
        .byte   $27, $01, $02, $03, $04, $05, $06, $07, $08, $09, $0a, $0b, $0c, $0d, $0e, $0f
        .byte   $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $1a, $3f, $5d, $3f, $3f, $3f

        .section .text.c64_term_copy,"ax",@progbits
        .globl  c64_term_copy
; void c64_term_copy(const u8 *from, u8 *to, u16 n, u8 read, u8 write)
; Copies `n` bytes, reading them with `read` in $01 and writing them with `write`; 0 means the value $01 has now, with
; the I/O chips. For what menus and boxes cover, kept in the RAM under the I/O chips, and for the rows of the 80
; columns, under the KERNAL. Interrupts wait meanwhile.
; The NMI vector at $FFFA in the RAM under the KERNAL must be there: the terminal puts it there when it opens.
c64_term_copy:
        sta     __rc8           ; 3  n
        stx     __rc9           ; 3
        php                     ; 3
        sei                     ; 2
        lda     $01             ; 3
        pha                     ; 3
        ldx     __rc6           ; 3  0: as now
        bne     .Lcopy_read     ; 2/3
        sta     __rc6           ; 3
.Lcopy_read:
        ldx     __rc7           ; 3
        bne     .Lcopy_write    ; 2/3
        sta     __rc7           ; 3
.Lcopy_write:
        ldy     #0              ; 2
        lda     __rc6           ; 3
        cmp     __rc7           ; 3
        bne     .Lcopy_slow     ; 2/3
        sta     $01             ; 3  the same for both: switched once
        ldx     __rc9           ; 3  whole pages first
        beq     .Lcopy_rest     ; 2/3
.Lcopy_page:
        lda     (__rc2),y       ; 5, 6 across a page
        sta     (__rc4),y       ; 6
        iny                     ; 2
        bne     .Lcopy_page     ; 3 = 16 for a byte (17 when the reads cross a page)
        inc     __rc3           ; 5
        inc     __rc5           ; 5
        dex                     ; 2
        bne     .Lcopy_page     ; 3
.Lcopy_rest:
        cpy     __rc8           ; 3
        beq     .Lcopy_done     ; 2/3
        lda     (__rc2),y       ; 5, 6 across a page
        sta     (__rc4),y       ; 6
        iny                     ; 2
        bne     .Lcopy_rest     ; 3 = 19 for a byte; always: Y stops at n, below 256
.Lcopy_slow:
        ; Switched for each byte: the colour RAM and the RAM under it. At most 40 bytes (a row of colours).
        cpy     __rc8           ; 3
        beq     .Lcopy_done     ; 2/3
        lda     __rc6           ; 3
        sta     $01             ; 3
        lda     (__rc2),y       ; 5, 6 across a page
        ldx     __rc7           ; 3
        stx     $01             ; 3
        sta     (__rc4),y       ; 6
        iny                     ; 2
        bne     .Lcopy_slow     ; 3 = 33 for a byte; always: below 256
.Lcopy_done:
        pla                     ; 4
        sta     $01             ; 3
        plp                     ; 4
        rts                     ; 6
