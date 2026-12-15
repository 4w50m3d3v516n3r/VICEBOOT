; c64-fx: AGSP, "any given screen position": the screen begins anywhere in its 1024 bytes
; (docs/effects/agsp.md, ADR 0066). Cycles as in c64-irq/asm/beam.s: cycle 0 is the first in which $d012
; shows a line (Bauer's cycle 1); N = 63, 64 or 65 per line.
;
; Three tricks one after the other, in a band of black lines (ECM and bitmap at once) from line 48 to the
; first row F = 75 + fine:
;  - a gap (asm/fld.s) from line 48 to G - 1 = F - 2 - rows: no row begins;
;  - lines G to F - 2: line crunch (asm/fld.s), the write in cycle 6: 40 characters further each;
;  - line F - 1: VSP (asm/vsp.s), the write in cycle 13 + v: 40 - v characters further (v 1 to 40).
;    With v = 40 the write fits no line: no VSP at all, and so no risk when start is a multiple of 40.
; So the screen begins at 40 rows + 40 - v, modulo 1024 (the VIC's counter has 10 bits).
;
; The VSP line must be the last: after it YSCROLL still fits the line in cycle 57, where the VIC counts
; its row counter (the processor waits for the bus to cycle 54, its store comes in 57 at the earliest).
; So RC goes from 7 to 0 and the VIC stays in display state: the next 7 lines are an ordinary row, and a
; crunch works only after them (measured with the VSP first: r crunched lines moved the screen by
; max(1, r - 7) rows). The row in line F begins anew (RC = 0 in cycle 13).
;
; THE RISK of VSP (asm/vsp.s, docs/effects/vsp.md) is the same here.

        .zeropage c64_irq_cur

LEAD = 14                               ; the interrupt 14 lines before line 48 (src/agsp.rs): measured, the
                                        ; entry runs from line 37, the gap from 41: 6 lines to spare
FIRST = 75                              ; the first row with fine 0

        .section .bss.c64_fx_agsp,"aw",@nobits
        .globl  c64_fx_agsp_late
c64_fx_agsp_late: .zero 1               ; pictures in which the interrupt came too late
black:  .zero 1                         ; ECM, bitmap, screen on, rows, compare bit 8
line:   .zero 1                         ; F - 1, the VSP line

        .section .text.c64_fx_agsp,"ax",@progbits
; The slides: entered n bytes before their end, they take n + 1 cycles. Each within a page.
        .p2align 7
.Lvslide:
        .fill   88, 1, 0xc9
        .byte   0xc5
        nop
.Lvslide_end:
        jmp     .Lvsp                   ; 3
        .p2align 6
.Lcslide:
        .fill   44, 1, 0xc9
        .byte   0xc5
        nop
.Lcslide_end:
        jmp     .Lcrunch                ; 3

        .globl  c64_fx_agsp
; A direct entry for line 48; its arguments at (c64_irq_cur) + 4: rows (0 to 25) | fine << 5, and v
; (1 to 40).
c64_fx_agsp:
        lda     #LEAD-2                 ; 2
        jsr     c64_beam_prepare        ; 48  c64_beam_line is set again below
        lda     $d011                   ; 4
        and     #$18                    ; 2  screen on, rows
        ora     c64_irq_compare8        ; 4  bit 7 belongs to the next interrupt
        ora     #$60                    ; 2  ECM and bitmap at once: black
        sta     black                   ; 4
        sta     .Lbase+1                ; 4
        sta     .Lblack+1               ; 4
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5  rows | fine << 5
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2  fine
        clc                             ; 2
        adc     #FIRST-1                ; 2  F - 1: the VSP line
        sta     line                    ; 4
        adc     #1                      ; 2  carry clear: F
        and     #7                      ; 2
        sta     .Lend+1                 ; 4
        lda     $d011                   ; 4
        and     #$78                    ; 2  mode, screen on, rows
        ora     c64_irq_compare8        ; 4
        ora     .Lend+1                 ; 4
        sta     .Lend+1                 ; 4  the old mode, YSCROLL = F & 7: the first row
        lda     (c64_irq_cur),y         ; 5
        and     #$1f                    ; 2  rows
        sta     .Lrows+1                ; 4  (for now)
        lda     line                    ; 4
        sec                             ; 2
        sbc     .Lrows+1                ; 4  G, the first crunched line (or the VSP line)
        tax                             ; 2
        sbc     #2                      ; 2  carry set: G - 2, for c64_beam_wait
        sta     .Lline+1                ; 4
        sbc     #1                      ; 2  G - 3: the gap's loop ends there
        sta     .Llast+1                ; 4
        adc     #1                      ; 2  carry set: G - 1
        sta     .Lexpect1+1             ; 4
        sta     .Lexpect2+1             ; 4
        iny                             ; 2  5: v
        lda     (c64_irq_cur),y         ; 5
        cmp     #40                     ; 2  carry set with v = 40: no VSP, not even one for no character
        lda     line                    ; 4  the VSP's value: YSCROLL fits the VSP line
        adc     #0                      ; 2  (or F, which fits none: the same as the write before)
        and     #7                      ; 2
        ora     black                   ; 4
        sta     .Lvsp_value+1           ; 4
        lda     .Lrows+1                ; 4
        beq     .Lnorows                ; 2/3
; With rows: the first crunched line G must begin as a bad line; the crunch writes (l + 1) & 7 in each
; line l, with Y = l + 1, and ends with Y = F. Then the VSP, n = N - 21 + v cycles in the slide.
        inx                             ; 2  G + 1
        stx     .Lfirst_y+1             ; 4
        txa                             ; 2
        and     #7                      ; 2
        ora     black                   ; 4
        sta     .Lfirst+1               ; 4
        lda     line                    ; 4
        clc                             ; 2
        adc     #1                      ; 2  F
        sta     .Lrows+1                ; 4
        lda     c64_beam_cycles         ; 4
        sec                             ; 2
        sbc     #21                     ; 2
        clc                             ; 2
        adc     (c64_irq_cur),y         ; 5  n = N - 21 + v
        eor     #$ff                    ; 2
        sec                             ; 2
        adc     #mos16lo(.Lvslide_end)  ; 2  end - n
        sta     .Lvj_crunch+1           ; 4
        lda     #mos16lo(.Lcslide_end+23) ; 2  the crunch's slide: n = N - 23
        sec                             ; 2
        sbc     c64_beam_cycles         ; 4
        sta     .Lcj+1                  ; 4
        dex                             ; 2  G: fits G, for the lines before it
        txa                             ; 2
        jmp     .Lcommon                ; 3
; Without rows: the VSP line G must begin idle; the VSP after n = v + 4 cycles in the slide.
.Lnorows:
        lda     (c64_irq_cur),y         ; 5  v
        clc                             ; 2
        adc     #4                      ; 2  n = v + 4
        eor     #$ff                    ; 2
        sec                             ; 2
        adc     #mos16lo(.Lvslide_end)  ; 2
        sta     .Lvj_vsp+1              ; 4
        inx                             ; 2
        txa                             ; 2  G + 1: fits neither G - 3 to G - 1 nor G
.Lcommon:
        and     #7                      ; 2
        ora     black                   ; 4
        tax                             ; 2  what the gap ends with, before c64_beam_wait
; The gap, as in asm/fld.s: YSCROLL = (r + 3) & 7 fits none of the lines r to r + 2.
.Lgap:  lda     $d012                   ; 4
.Llast: cmp     #0                      ; 2  G - 3
        bcs     .Lgap_end               ; 2
        adc     #3                      ; 2  carry clear
        and     #7                      ; 2
.Lbase: ora     #0                      ; 2
        sta     $d011                   ; 4
        jmp     .Lgap                   ; 3
.Lgap_end:
        stx     $d011                   ; 4  fits none of G - 3 to G - 1
.Lline: lda     #0                      ; 2  G - 2
        sta     c64_beam_line           ; 4
.Lvsp_value:
        ldx     #0                      ; 2  for the VSP
        lda     .Lrows+1                ; 4
        bne     .Lwith_rows             ; 2/3
        jsr     c64_beam_wait           ;    back in cycle N - 9 of line G - 1
        lda     $d012                   ; 4  read in N - 6
.Lexpect2:
        cmp     #0                      ; 2
        bne     .Llate                  ; 2
.Lvj_vsp:
        jmp     .Lvslide                ; 3  N - 1: then n + 1 = v + 5 in the slide, 3 for its jmp
.Lwith_rows:
        jsr     c64_beam_wait           ;    back in cycle N - 9 of line G - 1
        lda     $d012                   ; 4  read in N - 6
.Lexpect1:
        cmp     #0                      ; 2
        bne     .Llate                  ; 2
.Lfirst:
        lda     #0                      ; 2  N - 1
.Lfirst_y:
        ldy     #0                      ; 2  1
.Lcrunch:
        sta     $d011                   ; 4  writes in cycle 6 of each crunched line
        iny                             ; 2
        tya                             ; 2
        and     #7                      ; 2
.Lblack:
        ora     #0                      ; 2
.Lrows: cpy     #0                      ; 2
        beq     .Ldone                  ; 2
.Lcj:   jmp     .Lcslide                ; 3  then N - 23 in the slide, 3 for its jmp: N
.Ldone: sta     $d011                   ; 4  cycle 20 of line F - 2: F & 7, the VSP line begins idle
.Lvj_crunch:
        jmp     .Lvslide                ; 3  cycle 24: n + 1 = N - 20 + v in the slide, 3 for its jmp
.Lvsp:  stx     $d011                   ; 4  writes in cycle 13 + v of line F - 1: the VIC takes the bus
.Lend:  lda     #0                      ; 2  cycle 54
        sta     $d011                   ; 4  writes in 59: the old mode, the first row comes in line F
        jmp     c64_irq_next            ; 3
.Llate: lda     .Lend+1                 ; 4  this picture without: the mode as it was, rows from F & 7 on
        sta     $d011                   ; 4
        inc     c64_fx_agsp_late        ; 6
        jmp     c64_irq_next            ; 3
