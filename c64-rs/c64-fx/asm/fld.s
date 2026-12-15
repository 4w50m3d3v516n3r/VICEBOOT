; c64-fx: FLD and line crunch, the VIC's rows of text moved down and up (docs/effects/fld.md,
; ADR 0065). Cycles as in c64-irq/asm/beam.s: cycle 0 is the first in which $d012 shows a line
; (Bauer's cycle 1); N = 63, 64 or 65 per line.
;
; The VIC begins a row of text in a line whose lowest three bits equal YSCROLL ($d011 bits 0-2), in
; lines 48 to 247: a bad line. It checks that in every cycle of the line (VICE: check_badline in
; viciisc/vicii-cycle.c). What follows from it:
;  - the condition in any cycle: display state (the VIC shows graphics, its counter VC counts);
;  - in cycle 11 (Bauer 12): it takes the bus from the processor, to read the row's 40 characters;
;  - in cycle 13 (Bauer 14): the row counter RC begins at 0.
;
; FLD: a YSCROLL that never fits the line, in every line of the gap: no row begins, the VIC stays
; idle. Line crunch: a YSCROLL that fits at the line's beginning and doesn't any more from cycle 6:
; display state without a new row, without RC = 0. RC stays 7, so the line is the last of a row,
; and at its end the VIC goes on 40 characters further: the row is gone, one line is left of it.
; Measured in VICE, on PAL and both NTSC machines: writes in cycles 0 to 11 crunch; in cycle -1 (the
; line before) the line becomes a gap, from cycle 12 on an ordinary row (the VIC has taken the bus).

        .zeropage c64_irq_cur

FLD_LEAD = 8                            ; the interrupt 8 lines before the gap (src/fld.rs)
CRUNCH_LEAD = 8                         ; and 8 before the first crunched line

        .section .bss.c64_fx_crunch,"aw",@nobits
        .globl  c64_fx_line_crunch_late
c64_fx_line_crunch_late: .zero 1        ; pictures in which the interrupt came too late

        .section .text.c64_fx_fld,"ax",@progbits
        .globl  c64_fx_fld
; A direct entry; its arguments at (c64_irq_cur) + 4: the lines of the gap (0: none). Its line: the
; first one of the gap, 16 to 247, line + lines up to 248.
;
; No exact cycle needed: the loop reads the line r and writes YSCROLL = (r + 3) & 7, which fits
; neither r, r + 1 nor r + 2. Its write comes at most 14 cycles after the read (with sprites, 19
; cycles more at most), and the next one 21 cycles after it: so the value never meets a line it fits.
; The last line of the gap gets (last + 1) & 7: the next line is a bad one, the rows go on from it.
c64_fx_fld:
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5  the lines
        beq     .Lnone                  ; 2
        ldy     #0                      ; 2
        clc                             ; 2
        adc     (c64_irq_cur),y         ; 5  compare line + lines = gap + lines - FLD_LEAD
        adc     #FLD_LEAD-1             ; 2  the gap's last line
        sta     .Llast+1                ; 4
        lda     $d011                   ; 4
        and     #$78                    ; 2  mode, screen on, rows
        ora     c64_irq_compare8        ; 4  bit 7 belongs to the next interrupt
        sta     .Lbase+1                ; 4
        sta     .Lend+1                 ; 4
        lda     .Llast+1                ; 4
        clc                             ; 2
        adc     #1                      ; 2
        and     #7                      ; 2
        ora     .Lend+1                 ; 4
        sta     .Lend+1                 ; 4
        lda     (c64_irq_cur),y         ; 5  the compare line
        adc     #FLD_LEAD-1             ; 2  carry clear: the line before the gap
        sta     .Lbefore+1              ; 4
.Lwait: lda     $d012                   ; 4
.Lbefore:
        cmp     #0                      ; 2
        bcc     .Lwait                  ; 3/2  sees it in its cycle 0 to 8
.Lloop: lda     $d012                   ; 4  read in its last cycle
.Llast: cmp     #0                      ; 2
        bcs     .Lend                   ; 2
        adc     #3                      ; 2  carry clear
        and     #7                      ; 2
.Lbase: ora     #0                      ; 2
        sta     $d011                   ; 4  writes 14 cycles after the read
        jmp     .Lloop                  ; 3  21 cycles
.Lend:  lda     #0                      ; 2  (last + 1) & 7: the rows go on
        sta     $d011                   ; 4  11 cycles after the read
.Lnone: jmp     c64_irq_next            ; 3

; The slide for one line of the crunch: entered n bytes before its end, it takes n + 1 cycles
; (cmp #$c9 ..., cmp $ea, nop). Within a page: only its low byte is computed.
        .section .text.c64_fx_line_crunch,"ax",@progbits
        .p2align 6
.Lslide:
        .fill   44, 1, 0xc9
        .byte   0xc5
        nop
.Lslide_end:
        jmp     .Lcrunch                ; 3

        .globl  c64_fx_line_crunch
; A direct entry; its arguments at (c64_irq_cur) + 4: the rows to crunch (1 or more). Its line:
; the first line of a row, 48 to 247; line + rows up to 248. Each crunched line shows black (ECM
; and bitmap at once: an invalid mode), and the row after the last one is an ordinary one.
c64_fx_line_crunch:
        lda     #CRUNCH_LEAD-2          ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5  the rows
        sec                             ; 2
        adc     c64_beam_line           ; 4  line - 2 + rows + 1
        adc     #2                      ; 2  carry clear: line + rows + 1, Y after the last write
        sta     .Lrows+1                ; 4
        sbc     #0                      ; 2  carry clear: line + rows, the row after the crunch
        and     #7                      ; 2
        sta     .Lback+1                ; 4
        lda     c64_beam_line           ; 4
        adc     #1                      ; 2  carry set: the line
        tay                             ; 2
        eor     $d011                   ; 4
        and     #7                      ; 2
        bne     .Lnot                   ; 2  no row begins there: nothing to do
        lda     $d011                   ; 4
        and     #$10                    ; 2
        beq     .Lnot                   ; 2  the screen is off: no rows at all
        lda     $d011                   ; 4
        and     #$78                    ; 2  mode, screen on, rows
        ora     c64_irq_compare8        ; 4  bit 7 belongs to the next interrupt
        ora     .Lback+1                ; 4
        sta     .Lback+1                ; 4  the old mode, and YSCROLL for the row after the crunch
        and     #$98                    ; 2  screen, rows, compare bit 8
        ora     #$60                    ; 2  ECM and bitmap at once: black
        sta     .Lblack+1               ; 4
        dey                             ; 2  line - 1: what the cmp after the wait expects
        sty     .Lexpect+1              ; 4
        iny                             ; 2
        iny                             ; 2  line + 1: what the first crunched line gets
        tya                             ; 2
        and     #7                      ; 2
        ora     .Lblack+1               ; 4
        sta     .Lfirst+1               ; 4
        lda     #mos16lo(.Lslide_end+23) ; 2  the slide: N - 23 cycles, from end - (N - 23) on
        sec                             ; 2
        sbc     c64_beam_cycles         ; 4
        sta     .Lj+1                   ; 4
        jsr     c64_beam_wait           ;    back in cycle N - 9 of the line before, or of a later one
        lda     $d012                   ; 4  read in N - 6
.Lexpect:
        cmp     #0                      ; 2
        bne     .Llate                  ; 2
.Lfirst:
        lda     #0                      ; 2  N - 1
        nop                             ; 2
.Lcrunch:
        sta     $d011                   ; 4  writes in cycle 6 of each crunched line (0 to 11 work)
        iny                             ; 2
        tya                             ; 2
        and     #7                      ; 2
.Lblack:
        ora     #0                      ; 2
.Lrows: cpy     #0                      ; 2
        beq     .Ldone                  ; 2
.Lj:    jmp     .Lslide                 ; 3  then N - 23 in the slide, 3 for its jmp: N
.Ldone:                                 ;    cycle 20 of the last crunched line
        ldx     #7                      ; 2
1:      dex                             ; 2
        bne     1b                      ; 3/2  34
.Lback: lda     #0                      ; 2
        sta     $d011                   ; 4  writes in cycle 61: the right border (X 380)
        jmp     c64_irq_next            ; 3
.Llate: inc     c64_fx_line_crunch_late ; 6
.Lnot:  jmp     c64_irq_next            ; 3
