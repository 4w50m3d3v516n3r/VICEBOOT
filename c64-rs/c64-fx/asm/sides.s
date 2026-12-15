; c64-fx: the side borders opened in a band of lines on the screen, and no row of text in it: sprites
; at any height over the whole width, DYSP (docs/effects/dysp.md, ADR 0068).
;
; Cycles as in c64-irq/asm/beam.s: cycle 0 is the first in which $d012 shows a line (cycle 1 in
; Christian Bauer's article on the VIC-II). N = 63, 64 or 65 cycles per line.
;
; Two tricks in every line of the band, and the time between them measured again in each line:
;  - FLD (asm/fld.s): a vertical scrolling that fits no line of the band, so no row of text begins and
;    the VIC has no bad line there. Line M gets (M + 3) & 7, which fits neither M, M + 1 nor M + 2.
;  - The side border (asm/borders.s): `dec $d016` / `inc $d016` with the write in cycle 55.
; The sprites take 0 to 19 cycles of each line, depending on which of them are drawn there: the timer
; is read again after them, in every line, and a slide waits the rest (no table of sprite cycles).
;
; One line, from the end of the last one's border write:
;   dex 2, bne 3 (block 3: 4, across a page; block 7: beq 2 and jmp 3), ldy # 2, sty $d011 4, lda # 2,
;   sbc $dd06 4 (reads in cycle c), sta 4, jmp 3, slide n + 1, dec $d016 from cycle 50 (writes in 54
;   and 55), inc $d016 6. So n = 41 - c.
; Measured in VICE (tracepoints on the sta, test picture fx_sides), c and n:
;                no sprites          all 8 sprites in the line
;   PAL          15, 26 (block 0: 24)   32, 9 (block 0: 7)
;   NTSC         13, 28                 31, 10 (block 0: 8)
;   old NTSC     14, 27                 32, 9 (block 0: 7)
;   the line before the band: c = 23, n = 18 on all three.
; The slide holds 36: 6 cycles to spare on the one side, 8 on the other.
;
; The loop is unrolled 8 times, one block for each line & 7: its value for $d011 is in the block. The
; blocks lie 64 bytes apart, block 0 at the beginning of a page: only the low byte of a slide's
; address is computed, and the blocks' constants differ by 64.

        .zeropage c64_irq_cur

LEAD = 12                               ; the interrupt 12 lines before the line before the band
SLIDE = 36

        .section .bss.c64_fx_open_sides_late,"aw",@nobits
        .globl  c64_fx_open_sides_late
c64_fx_open_sides_late: .zero 1         ; pictures in which the interrupt came too late

; A block for lines M with M & 7 = k: writes $d011, waits for cycle 50 with the timer, opens the
; side border. The timer read in cycle c shows t = N - 18 - c (asm/stable.s); the slide is entered
; n = 41 - c bytes before its end: at E - n = E - 59 + N - t, where E is the end's low byte. The
; carry stays set: K - t borrows nothing (K = E - 59 + N > N - 20 >= t), and the slide (lda #, bit
; zp, nop), the writes and the counting leave it as it is.
;
; Each block is 64 bytes, without a byte of alignment between them: the assembler fills a gap with
; nop, and the processor would run it (6 cycles in each line, measured before this layout).
        .macro  BLOCK k, next
.Lb\k:
.Lv\k:  ldy     #0                      ; 2  the mode | (k + 3) & 7
        sty     $d011                   ; 4
.Lk\k:  lda     #0                      ; 2  E - 59 + N
        sbc     $dd06                   ; 4  reads in its last cycle
        sta     .Lj\k+1                 ; 4
.Lj\k:  jmp     .Ls\k                   ; 3
.Ls\k:  .fill   SLIDE-2, 1, 0xa9        ;    lda #$a9 ...: entered n bytes before its end, n + 1 cycles
        .byte   0x24                    ;    bit $ea: 3 cycles
        nop
.Le\k:  dec     $d016                   ; 6  from cycle 50: writes in 54 (the old value) and 55
        inc     $d016                   ; 6  after the sprites of the next line, if there are some
        dex                             ; 2
        .if     \k < 7
        bne     \next                   ; 3
        jmp     .Lend                   ; 3
        .else
        beq     .Lend                   ; 2
        jmp     \next                   ; 3
        .endif
        .endm
        .section .text.c64_fx_open_sides,"ax",@progbits
        .globl  c64_fx_open_sides
; A direct entry for line F - 1, the line before the band; its arguments at (c64_irq_cur) + 4: the
; lines of the band (1 or more). F + lines at most 251 (src/sides.rs).
c64_fx_open_sides:
        lda     #LEAD-2                 ; 2
        jsr     c64_beam_prepare        ; 65  c64_beam_line = F - 3
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5  the lines
        sta     .Lcount+1               ; 4
        inc     .Lcount+1               ; 6  a border write in F - 1 and in each line of the band
; Line F - 1 must not be a bad line: the write of $d011 in its cycle 17 would crunch it.
        lda     c64_beam_line           ; 4
        clc                             ; 2
        adc     #2                      ; 2  F - 1
        tay                             ; 2
        cmp     #248                    ; 2
        bcs     1f                      ; 2  no rows there
        eor     $d011                   ; 4
        and     #7                      ; 2
        bne     1f                      ; 2
        lda     $d011                   ; 4
        and     #$10                    ; 2
        beq     1f                      ; 2  the screen is off: no rows at all
        jmp     c64_irq_next            ; 3  a row begins there: nothing
; The first block: (F - 1) & 7. Block j is at .Lb0 + 64 j.
1:      tya                             ; 2
        and     #7                      ; 2
        lsr     a                       ; 2
        ror     a                       ; 2
        ror     a                       ; 2  (j & 3) << 6; the carry: j & 4
        sta     .Lin+1                  ; 4
        lda     #mos16hi(.Lb0)          ; 2
        adc     #0                      ; 2
        sta     .Lin+2                  ; 4
        dey                             ; 2
        sty     .Lexpect+1              ; 4  F - 2: where c64_beam_wait comes back
; The values for $d011: the mode, the screen, the rows, bit 7 for the next interrupt.
        lda     $d011                   ; 4
        and     #$78                    ; 2
        ora     c64_irq_compare8        ; 4
        tax                             ; 2
        ora     #3                      ; 2
        sta     .Lv0+1                  ; 4
        txa                             ; 2
        ora     #4                      ; 2
        sta     .Lv1+1                  ; 4
        txa                             ; 2
        ora     #5                      ; 2
        sta     .Lv2+1                  ; 4
        txa                             ; 2
        ora     #6                      ; 2
        sta     .Lv3+1                  ; 4
        txa                             ; 2
        ora     #7                      ; 2
        sta     .Lv4+1                  ; 4
        stx     .Lv5+1                  ; 4  (5 + 3) & 7 = 0
        txa                             ; 2
        ora     #1                      ; 2
        sta     .Lv6+1                  ; 4
        txa                             ; 2
        ora     #2                      ; 2
        sta     .Lv7+1                  ; 4
; After the band: (F + lines + 1) & 7. Line F + lines shows the background, the rows go on from the
; line after it.
        stx     .Lendv+1                ; 4
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        clc                             ; 2
        adc     c64_beam_line           ; 4  + F - 3
        adc     #4                      ; 2  carry clear (F + lines <= 251)
        and     #7                      ; 2
        ora     .Lendv+1                ; 4
        sta     .Lendv+1                ; 4
; The constants of the slides: E - 59 + N; E of block k is E of block 0 + 64 k.
        lda     c64_beam_cycles         ; 4
        clc                             ; 2
        adc     #mos16lo(.Le0-59)       ; 2
        sta     .Lk0+1                  ; 4
        sta     .Lk4+1                  ; 4
        clc                             ; 2
        adc     #64                     ; 2
        sta     .Lk1+1                  ; 4
        sta     .Lk5+1                  ; 4
        clc                             ; 2
        adc     #64                     ; 2
        sta     .Lk2+1                  ; 4
        sta     .Lk6+1                  ; 4
        clc                             ; 2
        adc     #64                     ; 2
        sta     .Lk3+1                  ; 4
        sta     .Lk7+1                  ; 4
; $d016: 40 columns, no scrolling, so that dec / inc switch between 40 and 38 columns.
        lda     $d016                   ; 4
        sta     .Lold+1                 ; 4
        and     #$30                    ; 2  multicolor, and bit 5
        ora     #$08                    ; 2
        sta     .Lv16+1                 ; 4
        jsr     c64_beam_wait           ;    back in cycle N - 9 of line F - 2, or of a later one
        lda     $d012                   ; 4  reads in N - 6
.Lexpect:
        cmp     #0                      ; 2
        bne     .Llate                  ; 2
.Lv16:  lda     #0                      ; 2  N - 1
        sta     $d016                   ; 4  writes in cycle 4 of F - 1
.Lcount:
        ldx     #0                      ; 2
        sec                             ; 2
.Lin:   jmp     .Lb0                    ; 3  block (F - 1) & 7 from cycle 12: sty writes in 17, c = 23
.Llate: inc     c64_fx_open_sides_late  ; 6
        jmp     c64_irq_next            ; 3

        .p2align 8
        BLOCK   0, .Lb1
        BLOCK   1, .Lb2
        BLOCK   2, .Lb3
        BLOCK   3, .Lb4
        BLOCK   4, .Lb5
        BLOCK   5, .Lb6
        BLOCK   6, .Lb7
        BLOCK   7, .Lb0

; The line after the band, the write in cycle 12 to 29: its value fits neither this line nor the band's.
.Lend:
.Lendv: lda     #0                      ; 2
        sta     $d011                   ; 4
.Lold:  lda     #0                      ; 2
        sta     $d016                   ; 4
        jmp     c64_irq_next            ; 3
