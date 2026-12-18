; c64-fx: FLI and AFLI pictures (docs/effects/fli.md, ADR 0064). Cycles as in c64-irq/asm/beam.s:
; cycle 0 is the first in which $d012 shows a line (Bauer's cycle 1); N = 63, 64 or 65 per line. On a
; bad line the VIC takes the processor's cycles 11 to 53 (it reads its 40 colour bytes in 14 to 53).
;
; The picture lies in the VIC's bank 3: 8 screens at $C000, $C400, ... $DC00, the bitmap at $E000.
; Line 51 is an ordinary bad line: YSCROLL is 3, the VIC starts the first row there (row counter 0).
; For each of the lines 52 to 247 a block selects that line's screen ($d018, screen (line - 51) & 7)
; and writes YSCROLL = line & 7 into $d011 in cycle 13. Then the VIC has checked for a bad line (to
; reset its row counter) one cycle before, and finds one now: it reads the 40 colour bytes of this
; line from the new screen, and the row counter goes on counting. The first three of them come
; before the processor has let go of the bus: they read $ff (the "FLI bug", 24 dots at the left).
;
; The VIC times the loop itself: after each bad line the processor goes on in cycle 54, and a block
; needs N - 44 cycles up to its write: 19, 20 or 21. Two stores of each block are `sta abs` or
; `sta abs,x` (X = 0: one cycle more, the same 3 bytes), set for the machine by `setup`, once.
;
; Bit 7 of $d011 is bit 8 of the raster compare. The blocks write it as 0: the compare holds the
; next entry's line L (252 or more) meanwhile, so it reads L - 256 if L >= 256. Of those lines (0 to
; 55) the beam meets only 52 to 55 in the picture (L = 308 to 311, PAL): a false interrupt, which
; `.Lend` acknowledges after it has written bit 8 again. Bit 8 in the blocks would have to follow
; the table: every change between a table with L < 256 and one with L >= 256 would cost a setup
; (in the interrupt, half a picture: measured, see docs/effects/fli.md).
;
; Lines 248 to 250 can't be bad lines (only 48 to 247 can): they keep the colours of line 247.
; Each line can have its own background ($d021), as FLI Graph files have it.

        .zeropage c64_irq_cur

FIRST = 51                              ; the picture's first line, an ordinary bad line
BLOCKS = 196                            ; lines 52 to 247
SIZE = 18                               ; bytes of a block
LEAD = 8                                ; the interrupt comes 8 lines before line 51

        .section .zp.bss.c64_fx_fli,"aw",@nobits
ptr:    .zero 2

        .section .data.c64_fx_fli,"aw",@progbits
machine: .byte 63                       ; cycles per line the blocks are set for: as assembled, PAL

        .section .bss.c64_fx_fli,"aw",@nobits
        .globl  c64_fx_fli_late
c64_fx_fli_late: .zero 1                ; pictures in which the interrupt came too late

; One line: its background, its screen, then the bad line in cycle 13. 19 cycles up to the write
; (`sta abs`), 20 or 21 with `sta abs,x`.
        .macro  LINE l
        lda     #0                      ; 2  the background: c64_fx_fli_colors
        sta     $d021                   ; 4  in the right border of the line before
        lda     #(((\l - FIRST) & 7) << 4) | 8 ; 2  screen (l - 51) & 7, bitmap at $2000
        sta     $d018                   ; 4
        nop                             ; 2
        bit     $ea                     ; 3
        lda     #$38 | (\l & 7)         ; 2  bitmap, screen on, 25 rows, YSCROLL = l & 7, compare bit 8 0
        sta     $d011                   ; 4  writes in cycle 13
        .endm

        .section .text.c64_fx_fli,"ax",@progbits
        .globl  c64_fx_fli
; The blocks for this machine: this picture goes without FLI. Only on NTSC, once, in the program's
; first picture: 196 times 58 cycles (57 on the old NTSC), about 11,400, from line 45 to about 220.
.Lsetup:
        lda     c64_beam_cycles
        sta     machine
        lda     #mos16lo(.Lblocks)
        sta     ptr
        lda     #mos16hi(.Lblocks)
        sta     ptr+1
        ldx     #BLOCKS
1:      lda     machine                 ; 4
        cmp     #64                     ; 2
        lda     #$8d                    ; 2  sta abs
        bcc     2f                      ; 2/3  63: both
        lda     #$9d                    ; 2  sta abs,x
2:      ldy     #2                      ; 2
        sta     (ptr),y                 ; 6  the background's store
        lda     machine                 ; 4
        cmp     #65                     ; 2
        lda     #$8d                    ; 2
        bcc     3f                      ; 2/3  63, 64
        lda     #$9d                    ; 2
3:      ldy     #7                      ; 2
        sta     (ptr),y                 ; 6  the screen's store
        lda     ptr                     ; 3
        clc                             ; 2
        adc     #SIZE                   ; 2
        sta     ptr                     ; 3
        bcc     4f                      ; 3  (2 + 5 when the page changes)
        inc     ptr+1                   ; 5
4:      dex                             ; 2
        bne     1b                      ; 3  58 per block on NTSC, 57 on the old NTSC
        jmp     .Lend
.Llate: inc     c64_fx_fli_late         ;    late: this picture without FLI
        jmp     .Lend

; A direct entry for line 51 (c64-irq/asm/beam.s).
c64_fx_fli:
        lda     c64_beam_cycles         ; 4
        cmp     machine                 ; 4
        bne     .Lsetup                 ; 2
        lda     #LEAD-2                 ; 2
        jsr     c64_beam_prepare        ; 48
        ldx     #0                      ; 2  for `sta abs,x`
        jsr     c64_beam_wait           ;    back in cycle N - 9 of line 50
        lda     $d012                   ; 4  read in N - 6
        cmp     #FIRST-1                ; 2
        ; Not taken when on time: 2 cycles wherever the linker puts this. A taken `beq` here crossed a page in
        ; some programs (4 cycles instead of 3): line 52 then missed its FLI (docs/c64-notes.md).
        bne     .Llate                  ; 2  ends in cycle N - 2
; Line 51, an ordinary bad line: its background and screen 0 before the VIC reads the colours (14 on).
.Lfirst:
        lda     #0                      ; 2  c64_fx_fli_colors
        sta     $d021                   ; 4  cycle 4: still the left border
        lda     #$08                    ; 2  screen 0
        sta     $d018                   ; 4  cycle 10, before the VIC takes the bus (11); the next read waits for cycle 54
.Lblocks:
        .irp    l,52,53,54,55,56,57,58,59,60,61,62,63,64,65,66,67,68,69,70,71,72,73,74,75,76,77,78,79,80,81,82,83,84,85,86,87,88,89,90,91,92,93,94,95,96,97,98,99
        LINE    \l
        .endr
        .irp    l,100,101,102,103,104,105,106,107,108,109,110,111,112,113,114,115,116,117,118,119,120,121,122,123,124,125,126,127,128,129,130,131,132,133,134,135,136,137,138,139,140,141,142,143,144,145,146,147,148,149
        LINE    \l
        .endr
        .irp    l,150,151,152,153,154,155,156,157,158,159,160,161,162,163,164,165,166,167,168,169,170,171,172,173,174,175,176,177,178,179,180,181,182,183,184,185,186,187,188,189,190,191,192,193,194,195,196,197,198,199
        LINE    \l
        .endr
        .irp    l,200,201,202,203,204,205,206,207,208,209,210,211,212,213,214,215,216,217,218,219,220,221,222,223,224,225,226,227,228,229,230,231,232,233,234,235,236,237,238,239,240,241,242,243,244,245,246,247
        LINE    \l
        .endr
; From cycle 54 of line 247 on: no more bad lines. Lines 248 to 250 get their background.
.L248:  lda     #0                      ; 2  c64_fx_fli_colors
        sta     $d021                   ; 4  cycle 59 of line 247
        lda     #249                    ; 2
1:      cmp     $d012                   ; 4
        bne     1b                      ; 3/2  sees line 249 in cycle 0 to 6
.L249:  lda     #0                      ; 2
        sta     $d021                   ; 4  cycle 6 to 12, before the picture's dots (16)
        lda     #250                    ; 2
1:      cmp     $d012                   ; 4
        bne     1b                      ; 3/2
.L250:  lda     #0                      ; 2
        sta     $d021                   ; 4
.Lend:  lda     #$3b                    ; 2  YSCROLL 3 again: line 51 an ordinary bad line
        ora     c64_irq_compare8        ; 4  bit 8 of the next entry's line again
        sta     $d011                   ; 4
        lda     #1                      ; 2  no false interrupt from lines 52 to 55 (above)
        sta     $d019                   ; 4
        lda     #$08                    ; 2  screen 0 again, as VideoLayout::current() expects it
        sta     $d018                   ; 4
        jmp     c64_irq_next            ; 3

        .section .text.c64_fx_fli_colors,"ax",@progbits
        .globl  c64_fx_fli_colors
; The background of each of the 200 lines, from __rc2/__rc3. Call while the interrupt doesn't run.
c64_fx_fli_colors:
        ldy     #0
        lda     (__rc2),y
        sta     .Lfirst+1
        lda     #mos16lo(.Lblocks+1)
        sta     ptr
        lda     #mos16hi(.Lblocks+1)
        sta     ptr+1
        ldx     #BLOCKS
1:      iny                             ; lines 1 to 196
        lda     (__rc2),y
        sty     .Ly+1
        ldy     #0
        sta     (ptr),y
.Ly:    ldy     #0
        lda     ptr
        clc
        adc     #SIZE
        sta     ptr
        bcc     2f
        inc     ptr+1
2:      dex
        bne     1b
        ldy     #197
        lda     (__rc2),y
        sta     .L248+1
        iny
        lda     (__rc2),y
        sta     .L249+1
        iny
        lda     (__rc2),y
        sta     .L250+1
        rts
