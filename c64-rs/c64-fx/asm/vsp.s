; c64-fx: VSP, the screen begun further on in its memory (docs/effects/vsp.md, ADR 0066). Cycles as
; in c64-irq/asm/beam.s: cycle 0 is the first in which $d012 shows a line (Bauer's cycle 1); N = 63,
; 64 or 65 per line.
;
; "DMA delay" (Bauer 3.14.6): in a line in which the VIC is idle, make YSCROLL fit the line in the
; middle of it. The VIC goes into display state and reads characters from then on, to cycle 53: fewer
; than 40, so its counter VC ends the line at less than 40. RC is 7 (no row began in cycle 13), so at
; the line's end the row is over and the next one begins at VCBASE = VC: the screen begins that many
; characters further on in its memory, with its colours. Not a byte is moved.
;
; The line: the one before the first row (47 + YSCROLL; YSCROLL 1 to 7), never a visible row. It is
; black (ECM and bitmap at once), the first row after it is an ordinary one.
;
; THE RISK: on some C64s the VIC's switch from idle to display in the middle of a line corrupts RAM:
; in each page the bytes at $xx07, $xx0F, ... $xxFF can take bits of each other (Linus Akesson,
; "Safe VSP", 2013; VICE emulates it with -VICIIvspbug). See docs/effects/vsp.md.

        .zeropage c64_irq_cur

LEAD = 8                                ; the interrupt 8 lines before line 48 (src/vsp.rs)

        .section .bss.c64_fx_vsp,"aw",@nobits
        .globl  c64_fx_vsp_late
c64_fx_vsp_late: .zero 1                ; pictures in which the interrupt came too late
yscroll: .zero 1

        .section .text.c64_fx_vsp,"ax",@progbits
; The slide: entered n bytes before its end, it takes n + 1 cycles. Within a page.
        .p2align 6
.Lslide:
        .fill   44, 1, 0xc9
        .byte   0xc5
        nop
.Lslide_end:
        jmp     .Lvsp                   ; 3

        .globl  c64_fx_vsp
; A direct entry for line 48; its arguments at (c64_irq_cur) + 4: n = 40 - the start (1 to 40; 0:
; nothing to do). The write lands in cycle 13 + n; measured on PAL and both NTSC machines: the screen
; begins at 40 - n (cycle 14: 39, cycle 52: 1, cycle 53: 0, cycle 54 and later: no effect).
c64_fx_vsp:
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5  n: the slide's cycles - 1
        beq     .Lnone                  ; 2
        eor     #$ff                    ; 2
        sec                             ; 2
        adc     #mos16lo(.Lslide_end)   ; 2  end - n
        sta     .Lj+1                   ; 4
        lda     $d011                   ; 4
        and     #7                      ; 2
        beq     .Lnone                  ; 2  YSCROLL 0: the first row at line 48, no line before it
        sta     yscroll                 ; 4
        clc                             ; 2
        adc     #LEAD-3                 ; 2  the line two before the VSP line (47 + y) - the compare line
        jsr     c64_beam_prepare        ; 48
        lda     c64_beam_line           ; 4  47 + y - 2
        clc                             ; 2
        adc     #1                      ; 2
        sta     .Lexpect+1              ; 4  the line before the VSP line
        sbc     #8                      ; 2  carry clear: 9 before
        sta     .Lpoll+1                ; 4
        lda     $d011                   ; 4
        and     #$7f                    ; 2
        ora     c64_irq_compare8        ; 4  bit 7 belongs to the next interrupt
        sta     .Lrestore+1             ; 4  as it was
        and     #$98                    ; 2  screen, rows, compare bit 8
        ora     #$60                    ; 2  ECM and bitmap at once: black
        ora     yscroll                 ; 4
        tax                             ; 2  black, YSCROLL y: fits no line before the first row
        tay                             ; 2
        dey                             ; 2  black, YSCROLL y - 1: fits the VSP line
.Lwait: lda     $d012                   ; 4  c64_beam_wait waits from 8 lines before its line
.Lpoll: cmp     #0                      ; 2
        bcc     .Lwait                  ; 3/2
        jsr     c64_beam_wait           ;    back in cycle N - 9 of the line before the VSP line
        lda     $d012                   ; 4  read in N - 6
.Lexpect:
        cmp     #0                      ; 2
        bne     .Llate                  ; 2
        stx     $d011                   ; 4  writes in cycle 2: the VSP line black
.Lj:    jmp     .Lslide                 ; 3  then n + 1 in the slide, 3 for its jmp
.Lvsp:  sty     $d011                   ; 4  writes in cycle 13 + n: the VIC takes the bus
.Lrestore:
        lda     #0                      ; 2  waits for the bus up to cycle 54
        sta     $d011                   ; 4  writes in cycle 59: the old mode, the first row comes
.Lnone: jmp     c64_irq_next            ; 3
.Llate: inc     c64_fx_vsp_late         ; 6
        jmp     c64_irq_next            ; 3
