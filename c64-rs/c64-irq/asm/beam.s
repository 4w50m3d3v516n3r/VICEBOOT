; c64-irq: the exact place for a change between two lines, for direct entries (`Raster::direct`,
; used by c64::copper; ADR 0048). Needs the timer of c64_stable_measure and c64_stable_shift.
;
; Cycles are counted from the first one in which $d012 shows a line: cycle 0. The VIC takes the
; processor's cycles 11 to 53 of a bad line. N = cycles per line: 63, 64 or 65.
;
; What a routine does:
;       lda     #LEAD - 2       ; LEAD: as many lines before its line comes the interrupt
;       jsr     c64_beam_prepare
;       ...                     ; everything that can be done before, then the values in X and Y
;       jsr     c64_beam_wait   ; changes only A
;       ...                     ; begins at cycle N - 9 of the line before the entry's
;       jmp     c64_irq_next
;
; The right border ends at about cycle 59, the left one begins at about 11, so a colour must change
; in between. Memory and modes can change from cycle 55 on.

        .zeropage c64_irq_cur

        .section .bss.c64_beam,"aw",@nobits
        .globl  c64_beam_line, c64_beam_good, c64_beam_bad, c64_beam_cycles
c64_beam_line:  .zero 1         ; two lines before the entry's, bits 0-7
; Cycles per line, 63, 64 or 65 (written by irq::start_stable_timer): for routines that need a cycle
; counted from the beginning of a line, as the timer counts to its end.
c64_beam_cycles: .zero 1
; Where .Lfull jumps into its slide, if the line before the entry's is an ordinary or a bad one.
; Written by irq::start_stable_timer.
c64_beam_good:  .zero 1
c64_beam_bad:   .zero 1

        .section .text.c64_beam_prepare,"ax",@progbits
        .globl  c64_beam_prepare
; A = LEAD - 2. Changes A and Y. The entry's last argument is what $d011 shows if the line before the
; entry's is a bad one: screen on, bit 8 of the beam's line 0, and the vertical scrolling that
; fits. $ff if that line can't be a bad one.
c64_beam_prepare:
        ldy     #0              ; 2
        clc                     ; 2
        adc     (c64_irq_cur),y ; 5
        sta     c64_beam_line   ; 4
        ldy     #6              ; 2
        lda     $d011           ; 4
        and     #$97            ; 2
        cmp     (c64_irq_cur),y ; 5
        beq     .Lbad           ; 2/3
.Lgood: lda     c64_beam_good   ; 4
        sta     c64_beam_jump+1 ; 4
        rts                     ; 6  48 with the jsr
.Lbad:  lda     c64_beam_bad    ; 4
        sta     c64_beam_jump+1 ; 4
        rts                     ; 6

        .section .text.c64_beam_prepare_list,"ax",@progbits
        .globl  c64_beam_prepare_list
; The same for entries whose last argument is a length.
c64_beam_prepare_list:
        ldy     #0              ; 2
        clc                     ; 2
        adc     (c64_irq_cur),y ; 5
        sta     c64_beam_line   ; 4
        tay                     ; 2
        iny                     ; 2
        tya                     ; 2  the line before the entry's
        sec                     ; 2
        sbc     #48             ; 2
        cmp     #200            ; 2
        bcs     .Lgood2         ; 2
        eor     $d011           ; 4  bad lines: the lowest 3 bits are the vertical scrolling
        and     #7              ; 2
        bne     .Lgood2         ; 2
        lda     $d011           ; 4
        and     #$90            ; 2  the screen is on, and the beam above line 256
        cmp     #$10            ; 2
        bne     .Lgood2         ; 2
        lda     c64_beam_bad    ; 4
        sta     c64_beam_jump+1 ; 4
        rts                     ; 6  65 with the jsr
.Lgood2:
        lda     c64_beam_good   ; 4
        sta     c64_beam_jump+1 ; 4
        rts                     ; 6

        .section .text.c64_beam_wait,"ax",@progbits
        .globl  c64_beam_wait
        .p2align 7              ; the slide must not cross a page
; Waits for the end of the line before the entry's. If the entry is late, it returns at the same
; cycle of a later line.
;
; First exactly to a cycle of the line two before, with the timer: this must not be the line
; just before, because that one can be a bad line, with its first 11 cycles too short for it. (If
; the line two before is a bad one, the timer brings us into the next line, and there is no other
; line to wait.)
c64_beam_wait:
        lda     $d012           ; 4
        sec                     ; 2
        sbc     c64_beam_line   ; 4
        cmp     #$f8            ; 2  1 to 8 lines before it?
        bcc     .Lsync          ; 2
        lda     c64_beam_line   ; 4
.Lw:    cmp     $d012           ; 4
        bne     .Lw             ; 3
        nop                     ; 2  if this is a bad line, the timer must be read after it, and not in
                                ;    cycle 10, just before the VIC takes the processor
.Lsync: sec                     ; 2
        lda     #BASE           ; 2
        sbc     $dd06           ; 4  reads t = N - 18 - cycle (asm/stable.s)
        cmp     #50             ; 2
        bcs     .Lsync          ; 2  not in this part of the line
        adc     #mos16lo(.Lslide) ; 2
        sta     .Lj+1           ; 4
.Lj:    jmp     .Lslide         ; 3
.Lslide:                        ; n bytes before its end: n + 1 cycles
        .fill   48, 1, 0xc9
        .byte   0xc5
        nop
        lda     $d012           ; 4
        cmp     c64_beam_line   ; 4
        beq     .Lfull          ; 2/3
        rts                     ; 6
.Lfull: jmp     c64_beam_jump   ; 3
; The line's first cycle seen at d (0 to 6), the timer read at d + 12, the slide begins at d + 26
; and takes N - 51 - d: it ends at N - 25, and the routine goes on at N - 9.
BASE = 72

        .section .text.c64_beam_jump,"ax",@progbits
        .globl  c64_beam_jump, c64_beam_slide
        .p2align 7
; One line more: N cycles, or N - 43 if the VIC takes 43 of them.
c64_beam_jump:
        jmp     c64_beam_slide  ; 3
c64_beam_slide:
        .fill   58, 1, 0xc9
        .byte   0xc5
        nop
        rts                     ; 6
