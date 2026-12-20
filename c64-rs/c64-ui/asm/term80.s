; c64-ui: the terminal's characters in 80 columns, in the bitmap under the KERNAL at $E000.
;
; A character is 4 dots wide: two of them share a cell of 8 x 8 dots, the left one in bits 4-7 of its 8 bytes, the
; right one in bits 0-3. The letters are unpacked at $0400 (`term/wide.rs`): line k of the screen code c at
; $0400 + k * 128 + c, its 4 dots twice, in both halves of the byte. So `and` with the half's mask gives the dots for
; either half, and a byte for a whole cell of two equal characters is the line itself.
;
; Everything here reads the bitmap: the caller switches the KERNAL out (`mem::with(Config::AllRam)`).
;
; Calling convention of llvm-mos: pointers in __rc2/3 and __rc4/5, then bytes in A, X, and the next __rc on.
; `to` is always the first byte of the cell (its top line) where the first character goes; bit 0 of `flags` says it
; goes into the right half, bit 7 that the characters are reversed.
; While drawing: __rc2/3 the cell, __rc9 $00 or $FF (reversed), __rc10 the mask of the half that comes next, $F0 or $0F.
; Cycle counts: 6502, no page crossings unless a comment says so.

        .include "imag.inc"

        .section .text.c64_t80,"ax",@progbits
        .globl  c64_t80_draw, c64_t80_args

; u8 c64_t80_draw(void)
; Does what `c64_t80_args` says, with all of the memory as RAM meanwhile, and gives how many characters it has drawn.
; `c64_t80_args` (`term/wide.rs` writes it): 0 what to do (0 text, 1 fill, 2 codes, 3 turn, 4 colours only), 1 the row,
; 2 the column, 3/4 the text or the codes, 5 the length of the text or the screen code to fill with, 6 how many
; characters at most (1 to 80), 7 the colour (bits 0-3) and reversed (bit 7), 8 the background (bits 0-3).
; All but turning give the cells of the characters drawn the colour on the background.
; The switching is done here, not with `mem::with`: the NMI vector at $FFFA in the RAM under the KERNAL is there since
; `Terminal::open_wide` (mem::with put it there; nothing else writes there). The routines below use __rc2 to __rc12.
; Interrupts wait while the KERNAL is switched out, but at most for a cell of two characters: after each one, `.Lpause`
; switches back for a moment and lets them in, unless the caller keeps them out (I set).
c64_t80_draw:
        php                     ; 3
        php                     ; 3
        pla                     ; 4  the caller's status register
        and     #$04            ; 2  I: interrupts are kept out
        sta     __rc16          ; 3
        sei                     ; 2
        lda     $01             ; 3
        pha                     ; 3
        sta     __rc15          ; 3  for `.Lpause`
        lda     #$34            ; 2  RAM everywhere: the dots under the KERNAL to read, the cells under the I/O to write
        sta     $01             ; 3
        ldx     c64_t80_args+1  ; 4  the row
        lda     .Ldots_lo,x     ; 4, 5 across a page
        sta     __rc2           ; 3
        lda     .Ldots_hi,x     ; 4, 5 across a page
        sta     __rc3           ; 3
        lda     c64_t80_args+2  ; 4  the column
        lsr                     ; 2  its cell
        sta     __rc13          ; 3
        asl                     ; 2
        asl                     ; 2
        asl                     ; 2  8 bytes for each cell (at most 39); C: 256 more
        bcc     .Lnear          ; 2/3
        inc     __rc3           ; 5
        clc                     ; 2
.Lnear:
        adc     __rc2           ; 3
        sta     __rc2           ; 3
        bcc     .Lsame_page     ; 2/3
        inc     __rc3           ; 5
.Lsame_page:
        lda     c64_t80_args+2  ; 4  flags: the right half first, reversed
        and     #1              ; 2
        sta     __rc14          ; 3
        lda     c64_t80_args+7  ; 4
        and     #$80            ; 2
        ora     __rc14          ; 3
        ldx     c64_t80_args    ; 4  what to do
        beq     .Ltext          ; 2/3
        dex                     ; 2
        beq     .Lfill          ; 2/3
        dex                     ; 2
        beq     .Lcodes         ; 2/3
        dex                     ; 2
        beq     .Lturning       ; 2/3
        lda     c64_t80_args+6  ; 4  only the colours
        bne     .Lpaint         ; 3  always: at least one
.Ltext:
        sta     __rc6           ; 3
        lda     c64_t80_args+3  ; 4
        sta     __rc4           ; 3
        lda     c64_t80_args+4  ; 4
        sta     __rc5           ; 3
        lda     c64_t80_args+5  ; 4
        ldx     c64_t80_args+6  ; 4
        jsr     c64_t80_put     ; 6
        jmp     .Lpaint         ; 3
.Lfill:
        sta     __rc4           ; 3
        lda     c64_t80_args+5  ; 4
        ldx     c64_t80_args+6  ; 4
        jsr     c64_t80_fill    ; 6
        jmp     .Lroom          ; 3
.Lcodes:
        tax                     ; 2
        lda     c64_t80_args+3  ; 4
        sta     __rc4           ; 3
        lda     c64_t80_args+4  ; 4
        sta     __rc5           ; 3
        lda     c64_t80_args+6  ; 4
        jsr     c64_t80_codes   ; 6
.Lroom:
        lda     c64_t80_args+6  ; 4  as many as there was room for
.Lpaint:
        ; A characters drawn: their cells get the colour, from the first one (__rc13) to that of the last character.
        sta     __rc14          ; 3
        beq     .Ldone          ; 2/3
        ldx     c64_t80_args+1  ; 4
        lda     .Lcells_lo,x    ; 4, 5 across a page
        clc                     ; 2
        adc     __rc13          ; 3
        sta     __rc2           ; 3
        lda     .Lcells_hi,x    ; 4, 5 across a page
        adc     #0              ; 2
        sta     __rc3           ; 3
        lda     c64_t80_args+2  ; 4  (column + n - 1) / 2 - first: the last cell, counted from the first one
        clc                     ; 2
        adc     __rc14          ; 3
        sbc     #0              ; 2  C is 0: one less
        lsr                     ; 2
        sec                     ; 2
        sbc     __rc13          ; 3
        tay                     ; 2
        lda     c64_t80_args+7  ; 4  the colour in bits 4-7, the background in 0-3
        asl                     ; 2
        asl                     ; 2
        asl                     ; 2
        asl                     ; 2
        ora     c64_t80_args+8  ; 4
.Lcell:
        sta     (__rc2),y       ; 6
        dey                     ; 2
        bpl     .Lcell          ; 3 = 11 for a cell
.Ldone:
        pla                     ; 4
        sta     $01             ; 3
        plp                     ; 4
        lda     __rc14          ; 3
        rts                     ; 6
.Lturning:
        tax                     ; 2
        lda     c64_t80_args+6  ; 4
        jsr     c64_t80_turn    ; 6
        lda     #0              ; 2  no colours
        beq     .Lpaint         ; 3  always


; u8 c64_t80_put(u8 *to, const u8 *text, u8 len, u8 room, u8 flags)
; Writes the UTF-8 text (its first `len` bytes), at most `room` characters, as `c64_term_put` does in 40 columns:
; ASCII through `c64_term_codes`, `£`, and a `?` for any other character. Gives how many characters it wrote.
c64_t80_put:
        stx     __rc7           ; 3  room
        sta     __rc8           ; 3  bytes left
        lda     __rc6           ; 3
        jsr     .Lsetup         ; 6+25
        lda     #0              ; 2
        sta     __rc11          ; 3  characters written
.Lpnext:
        lda     __rc11          ; 3
        cmp     __rc7           ; 3
        beq     .Lpdone         ; 2/3  the room is full
        lda     __rc8           ; 3
        beq     .Lpdone         ; 2/3  the text is done
        dec     __rc8           ; 5
        ldy     #0              ; 2
        lda     (__rc4),y       ; 5  the next byte of the text
        tax                     ; 2
        inc     __rc4           ; 5
        bne     .Lpread         ; 3/2
        inc     __rc5           ; 5
.Lpread:
        txa                     ; 2  its flags again
        bmi     .Lpwide         ; 2/3  not ASCII
        lda     c64_term_codes,x        ; 4/5
.Lpput:
        jsr     .Lglyph         ; 6+
        inc     __rc11          ; 5
        bne     .Lpnext         ; 3  always: at most 80 characters
        ; = 51 cycles for a character of ASCII, and those of .Lglyph
.Lpdone:
        lda     __rc11          ; 3
        rts                     ; 6
.Lpwide:
        ; As in `c64_term_put`: a byte from $80 to $BF continues a character and is left out; C2 A3 is `£`; any other
        ; byte from $C0 on begins a character that becomes `?`.
        cmp     #$c0            ; 2
        bcc     .Lpnext         ; 2/3
        cmp     #$c2            ; 2
        bne     .Lpquestion     ; 2/3
        lda     __rc8           ; 3
        beq     .Lpquestion     ; 2/3  nothing behind it
        ldy     #0              ; 2
        lda     (__rc4),y       ; 5
        cmp     #$a3            ; 2
        bne     .Lpquestion     ; 2/3
        dec     __rc8           ; 5  take the A3 too
        inc     __rc4           ; 5
        bne     .Lppound        ; 3/2
        inc     __rc5           ; 5
.Lppound:
        lda     #$1c            ; 2  the pound sign
        bne     .Lpput          ; 3  always
.Lpquestion:
        lda     #$3f            ; 2  `?`
        bne     .Lpput          ; 3  always

; void c64_t80_fill(u8 *to, u8 code, u8 n, u8 flags)
; The screen code `code` (0 to 127) `n` times. Whole cells are written without reading them: 8 bytes.
c64_t80_fill:
        and     #$7f            ; 2
        sta     __rc12          ; 3  the code
        stx     __rc7           ; 3  how many are left
        lda     __rc4           ; 3
        jsr     .Lsetup         ; 6+25
.Lfnext:
        lda     __rc7           ; 3
        beq     .Lfdone         ; 2/3
        cmp     #2              ; 2
        bcc     .Lfone          ; 2/3  only one is left
        bit     __rc10          ; 3  N: the left half comes next
        bpl     .Lfone          ; 2/3
        ldx     __rc12          ; 3
        ldy     #0              ; 2
        lda     $0400,x         ; 4  line 0
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0480,x         ; 4  line 1
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0500,x         ; 4  line 2
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0580,x         ; 4  line 3
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0600,x         ; 4  line 4
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0680,x         ; 4  line 5
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0700,x         ; 4  line 6
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0780,x         ; 4  line 7
        eor     __rc9           ; 3
        sta     (__rc2),y       ; 6
        lda     __rc2           ; 3  the next cell
        clc                     ; 2
        adc     #8              ; 2
        sta     __rc2           ; 3
        bcc     .Lfcell         ; 3/2
        inc     __rc3           ; 5
.Lfcell:
        jsr     .Lpause         ; 6+28
        dec     __rc7           ; 5
        dec     __rc7           ; 5
        jmp     .Lfnext         ; 3
        ; = 197 cycles for a cell of two characters (118 for its 8 bytes), 99 for each
.Lfone:
        lda     __rc12          ; 3
        jsr     .Lglyph         ; 6+
        dec     __rc7           ; 5
        jmp     .Lfnext         ; 3
.Lfdone:
        rts                     ; 6

; void c64_t80_codes(u8 *to, const u8 *codes, u8 n, u8 flags)
; `n` screen codes (bit 7 is left out) from `codes`.
c64_t80_codes:
        sta     __rc7           ; 3  how many
        txa                     ; 2
        jsr     .Lsetup         ; 6+25
        lda     #0              ; 2
        sta     __rc11          ; 3  the next one
.Lcnext:
        lda     __rc11          ; 3
        cmp     __rc7           ; 3
        beq     .Lcdone         ; 2/3
        tay                     ; 2
        lda     (__rc4),y       ; 5
        and     #$7f            ; 2
        jsr     .Lglyph         ; 6+
        inc     __rc11          ; 5
        bne     .Lcnext         ; 3  always: at most 80
.Lcdone:
        rts                     ; 6

; void c64_t80_turn(u8 *to, u8 n, u8 flags)
; Reverses `n` characters: all their dots, light on dark becomes dark on light, and back. Bit 7 of `flags` means
; nothing here.
c64_t80_turn:
        sta     __rc7           ; 3
        txa                     ; 2
        jsr     .Lsetup         ; 6+25
.Ltnext:
        lda     __rc7           ; 3
        beq     .Ltdone         ; 2/3
        dec     __rc7           ; 5
        ldy     #7              ; 2
.Lturn:
        lda     (__rc2),y       ; 5
        eor     __rc10          ; 3
        sta     (__rc2),y       ; 6
        dey                     ; 2
        bpl     .Lturn          ; 3 = 19 for a line
        jsr     .Lhalf          ; 6+
        jmp     .Ltnext         ; 3
.Ltdone:
        rts                     ; 6

; From `flags` in A: __rc10, the mask of the first half, and __rc9, $FF for reversed characters.
.Lsetup:
        ldx     #$f0            ; 2
        lsr                     ; 2  bit 0 into C, bit 7 into bit 6
        bcc     .Lsleft         ; 2/3
        ldx     #$0f            ; 2
.Lsleft:
        stx     __rc10          ; 3
        ldx     #0              ; 2
        and     #$40            ; 2
        beq     .Lsplain        ; 2/3
        dex                     ; 2
.Lsplain:
        stx     __rc9           ; 3
        rts                     ; 6 = 25 at most

; The screen code in A (0 to 127) into the half of __rc10, reversed with __rc9; then on to the next half.
; Each line keeps the other half: ((dots ^ old) & mask) ^ old.
.Lglyph:
        tax                     ; 2
        ldy     #0              ; 2
        lda     $0400,x         ; 4  line 0
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0480,x         ; 4  line 1
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0500,x         ; 4  line 2
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0580,x         ; 4  line 3
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0600,x         ; 4  line 4
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0680,x         ; 4  line 5
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0700,x         ; 4  line 6
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     $0780,x         ; 4  line 7
        eor     __rc9           ; 3
        eor     (__rc2),y       ; 5
        and     __rc10          ; 3
        eor     (__rc2),y       ; 5
        sta     (__rc2),y       ; 6
        ; = 226 cycles for the 8 lines (8 x 26 + 7 x 2 + 4)
.Lhalf:
        lda     __rc10          ; 3
        eor     #$ff            ; 2
        sta     __rc10          ; 3
        bpl     .Lsame          ; 2/3  now $0F: the right half of this cell is next
        lda     __rc2           ; 3  behind the right half, the next cell
        clc                     ; 2
        adc     #8              ; 2
        sta     __rc2           ; 3
        bcc     .Lpause         ; 3/2
        inc     __rc3           ; 5
        ; Into the next cell: a pause for interrupts, below.
.Lpause:
        lda     __rc15          ; 3  the memory as before, with the KERNAL and the I/O chips
        sta     $01             ; 3
        lda     __rc16          ; 3
        bne     .Lshut          ; 2/3  the caller keeps interrupts out
        cli                     ; 2
        nop                     ; 2  one that waits is taken after the instruction behind CLI
        sei                     ; 2
.Lshut:
        lda     #$34            ; 2
        sta     $01             ; 3
        rts                     ; 6 = 28 with the pause, 23 without; only after a cell
.Lsame:
        rts                     ; 6 = 17 into the right half; 23 + 28 = 51 into the next cell
        ; A character of `c64_t80_put`: 51 + 6 + 226 + 17 or 51 = 300 or 334 cycles

        .section .rodata.c64_t80_rows,"a",@progbits
; Where each row begins: its dots at $E000 + 320 r, its cells at $D000 + 40 r.
.Ldots_lo:
        .byte   $00, $40, $80, $c0, $00, $40, $80, $c0, $00, $40, $80, $c0, $00, $40, $80, $c0, $00, $40, $80, $c0, $00, $40, $80, $c0, $00
.Ldots_hi:
        .byte   $e0, $e1, $e2, $e3, $e5, $e6, $e7, $e8, $ea, $eb, $ec, $ed, $ef, $f0, $f1, $f2, $f4, $f5, $f6, $f7, $f9, $fa, $fb, $fc, $fe
.Lcells_lo:
        .byte   $00, $28, $50, $78, $a0, $c8, $f0, $18, $40, $68, $90, $b8, $e0, $08, $30, $58, $80, $a8, $d0, $f8, $20, $48, $70, $98, $c0
.Lcells_hi:
        .byte   $d0, $d0, $d0, $d0, $d0, $d0, $d0, $d1, $d1, $d1, $d1, $d1, $d1, $d2, $d2, $d2, $d2, $d2, $d2, $d2, $d3, $d3, $d3, $d3, $d3

        .section .bss.c64_t80_args,"aw",@nobits
c64_t80_args:
        .zero   9
