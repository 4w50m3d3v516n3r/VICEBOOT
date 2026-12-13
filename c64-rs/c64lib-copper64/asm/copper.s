; c64::copper: what the entries of a copper list do. Each routine is entered from c64-irq
; (asm/entry.s, "direct"), finds its arguments at (c64_irq_cur) + 4, and uses the exact
; waiting of asm/beam.s there. Cycles of a line as explained in that file; N = 63, 64 or 65.
; The numbers of lines (..._LEAD) are the same as in src/copper.rs.

ONE_LEAD = 8
VIDEO_LEAD = 9
LIST_LEAD = 11

        .zeropage c64_irq_cur

        .section .text.c64_copper_one,"ax",@progbits
        .globl  c64_copper_one
; A value for one register $d0xx: its low byte, the value.
c64_copper_one:
        lda     #ONE_LEAD-2             ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     .Lreg+1                 ; 4
        iny                             ; 2
        lda     (c64_irq_cur),y         ; 5
        tax                             ; 2
        jsr     c64_beam_wait
        nop                             ; 2  from cycle N - 9 on
        nop                             ; 2
        nop                             ; 2
        nop                             ; 2
.Lreg:  stx     $d000                   ; 4  writes in cycle 2
        jmp     c64_irq_next            ; 3

        .section .text.c64_copper_two,"ax",@progbits
        .globl  c64_copper_two
; Border and background.
c64_copper_two:
        lda     #ONE_LEAD-2             ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        tax                             ; 2
        iny                             ; 2
        lda     (c64_irq_cur),y         ; 5
        tay                             ; 2
        jsr     c64_beam_wait
        nop                             ; 2
        nop                             ; 2
        nop                             ; 2
        nop                             ; 2
        stx     $d020                   ; 4  writes in cycle 2
        sty     $d021                   ; 4
        jmp     c64_irq_next            ; 3

        .section .text.c64_copper_scroll_x,"ax",@progbits
        .globl  c64_copper_scroll_x
; The lowest three bits of $d016.
c64_copper_scroll_x:
        lda     #ONE_LEAD-2             ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     $d016                   ; 4
        and     #$f8                    ; 2
        ora     (c64_irq_cur),y         ; 5
        tax                             ; 2
        jsr     c64_beam_wait
        stx     $d016                   ; 4
        jmp     c64_irq_next            ; 3

        .section .text.c64_copper_scroll_y,"ax",@progbits
        .globl  c64_copper_scroll_y
; The lowest three bits of $d011.
c64_copper_scroll_y:
        lda     #ONE_LEAD-2             ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     $d011                   ; 4
        and     #$78                    ; 2
        ora     c64_irq_compare8        ; 4  bit 7 belongs to the next interrupt
        ora     (c64_irq_cur),y         ; 5
        tax                             ; 2
        jsr     c64_beam_wait
        stx     $d011                   ; 4
        jmp     c64_irq_next            ; 3

        .section .text.c64_copper_memory,"ax",@progbits
        .globl  c64_copper_memory
; Screen and characters: $d018; the bank (bits 0, 1), the vertical scrolling (2 to 4), or bit 7: leave
; that as it is.
c64_copper_memory:
        lda     #VIDEO_LEAD-2           ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     .Lmem2+1                ; 4
        iny                             ; 2
        lda     (c64_irq_cur),y         ; 5
        bmi     .Lkeep                  ; 2
        lsr     a                       ; 2
        lsr     a                       ; 2
        bpl     .Lscroll                ; 3
.Lkeep: lda     $d011                   ; 4
        and     #$07                    ; 2
.Lscroll:
        sta     .Lfine+1                ; 4
        lda     $d011                   ; 4
        and     #$78                    ; 2
        ora     c64_irq_compare8        ; 4
.Lfine: ora     #0                      ; 2
        tax                             ; 2
        lda     (c64_irq_cur),y         ; 5
        and     #$03                    ; 2
        sta     .Lbank+1                ; 4
        lda     $dd00                   ; 4
        and     #$fc                    ; 2  the other bits: the serial bus
.Lbank: ora     #0                      ; 2
        tay                             ; 2
        jsr     c64_beam_wait
.Lmem2: lda     #0                      ; 2
        sta     $d018                   ; 4  writes in cycle N - 4
        sty     $dd00                   ; 4  0
        stx     $d011                   ; 4  4
        jmp     c64_irq_next            ; 3

        .section .text.c64_copper_mode,"ax",@progbits
        .globl  c64_copper_mode
; Screen and characters, and the mode: $d018; the bank, and the bits of $d011 and $d016.
c64_copper_mode:
        lda     #VIDEO_LEAD-2           ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     .Lmem+1                 ; 4
        iny                             ; 2
        lda     (c64_irq_cur),y         ; 5
        and     #$03                    ; 2
        sta     .Lmix1+1                ; 4
        lda     $dd00                   ; 4
        and     #$fc                    ; 2
.Lmix1: ora     #0                      ; 2
        tax                             ; 2
        lda     (c64_irq_cur),y         ; 5
        and     #$60                    ; 2
        sta     .Lmix2+1                ; 4
        lda     $d011                   ; 4
        and     #$1f                    ; 2
        ora     c64_irq_compare8        ; 4
.Lmix2: ora     #0                      ; 2
        sta     .Lctrl1+1               ; 4
        lda     (c64_irq_cur),y         ; 5
        and     #$10                    ; 2
        sta     .Lmix3+1                ; 4
        lda     $d016                   ; 4
        and     #$ef                    ; 2
.Lmix3: ora     #0                      ; 2
        tay                             ; 2
        jsr     c64_beam_wait
.Lmem:  lda     #0                      ; 2
        sta     $d018                   ; 4  writes in cycle N - 4
        stx     $dd00                   ; 4  0
.Lctrl1: lda     #0                     ; 2
        sta     $d011                   ; 4  6
        sty     $d016                   ; 4  10, the last one before a bad line stops us
        jmp     c64_irq_next            ; 3

        .section .text.c64_copper_nothing,"ax",@progbits
        .globl  c64_copper_nothing
c64_copper_nothing:
        jmp     c64_irq_next            ; 3

; ------------------------------------------------------------------ lists, a value for each line

        .section .text.copper_bad_lines,"ax",@progbits
; For a list: puts the number of lines in c64_irq_cur, the lines to the first bad one in
; c64_irq_cur + 1 (0: the first line itself; only if the limit isn't 0), and gives the limit in A:
; from this line of the list on there are no bad lines.
copper_bad_lines:
        ldy     #1                      ; 2
        lda     (c64_irq_cur),y         ; 5
        asl     a                       ; 2  bit 8 of the interrupt's line
        dey                             ; 2
        lda     #LIST_LEAD              ; 2
        bcs     .Lnone                  ; 2
        adc     (c64_irq_cur),y         ; 5  the first line
        bcs     .Lnone                  ; 2
        cmp     #248                    ; 2
        bcs     .Lnone                  ; 2
        sta     .Lfrom+1                ; 4
        ldy     #6                      ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     c64_irq_cur             ; 3
        lda     $d011                   ; 4
        and     #$10                    ; 2
        beq     .Loff                   ; 2
        lda     $d011                   ; 4
        and     #$07                    ; 2
        ora     #48                     ; 2  the first line that can be a bad one
        sec                             ; 2
.Lfrom: sbc     #0                      ; 2
        bcs     .Labove                 ; 2  the list begins above it
        and     #$07                    ; 2
.Labove:
        sta     c64_irq_cur+1           ; 3
        lda     #248                    ; 2
        sec                             ; 2
        sbc     .Lfrom+1                ; 4
        rts                             ; 6
.Lnone:
        ldy     #6                      ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     c64_irq_cur             ; 3
.Loff:
        lda     #$ff                    ; 2
        sta     c64_irq_cur+1           ; 3
        lda     #0                      ; 2
        rts                             ; 6

; Waits until cycle N - 1 and goes on behind the slide. The timer shows t = N - 18 - cycle, normally
; less than 15; more if the line before was late (sprites), because then this one begins early.
; After cycle N - 18 it starts again at N - 1: too late to wait. Then the change comes a few cycles
; later, so that it isn't in the picture any more, but in the border.
        .macro  WAIT slide
        sec                             ; 2
        lda     #30                     ; 2
        sbc     $dd06                   ; 4
        cmp     #31                     ; 2
        bcs     \slide+26               ; 2
        adc     #mos16lo(\slide)        ; 2  a slide of 32 bytes never crosses a page
        sta     .Lj\@+1                 ; 4
.Lj\@:  jmp     \slide                  ; 3
        .endm

; A list: a value for each line, for the registers `first` and `second`, and then the old values. With
; `fine` the value is only the lowest three bits of the register.
        .macro  LIST name, first, second, fine
        .section .text.c64_copper_\name,"ax",@progbits
        .globl  c64_copper_\name
        .p2align 5
c64_copper_\name:
        lda     #LIST_LEAD-2            ; 2
        jsr     c64_beam_prepare_list   ; 65
        ldy     #4                      ; 2  the list
        lda     (c64_irq_cur),y         ; 5
        sta     .Lt0\name+1               ; 4
        sta     .Lt1\name+1               ; 4
        sta     .Lt2\name+1               ; 4
        sta     .Lt3\name+1               ; 4
        iny                             ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     .Lt0\name+2               ; 4
        sta     .Lt1\name+2               ; 4
        sta     .Lt2\name+2               ; 4
        sta     .Lt3\name+2               ; 4
        lda     \first                   ; 4
        sta     .Lo1\name+1             ; 4
        sta     .Lo3\name+1             ; 4
        lda     \second                   ; 4
        sta     .Lo2\name+1             ; 4
        sta     .Lo4\name+1             ; 4
        .if     \fine
        and     #$f8                    ; 2  everything but the scrolling
        sta     .Lb0\name+1             ; 4
        sta     .Lb1\name+1             ; 4
        sta     .Lb2\name+1             ; 4
        sta     .Lb3\name+1             ; 4
        .endif
        jsr     copper_bad_lines        ; about 70
        sta     .Ll\name+1                ; 4
        ldy     #0                      ; 2
.Lt0\name: lda     $ffff,y                ; 4
.Lb0\name: ora     #0                     ; 2
        tax                             ; 2
        lda     c64_irq_cur+1           ; 3
        beq     .Lfirstbad\name           ; 2
        jsr     c64_beam_wait
        nop                             ; 2
        bit     c64_irq_cur             ; 3
        jmp     .Lwrite\name              ; 3
.Lfirstbad\name:
        jsr     c64_beam_wait
        nop                             ; 2
        bit     c64_irq_cur             ; 3
        jmp     .Lbadwrite\name           ; 3

; A line like most: begins at cycle N - 1 of the line before. X: the value, Y: its number.
        .p2align 5
.Lslide1\name:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
.Lwrite\name:
        stx     \first                   ; 4  writes in cycle 2
        stx     \second                   ; 4
        iny                             ; 2
.Lt1\name: lda     $ffff,y                ; 4  or 5, if a new page begins: the timer makes up for it
.Lb1\name: ora     #0                     ; 2
        tax                             ; 2
        dec     c64_irq_cur             ; 5  lines left
        beq     .Lendjump\name            ; 2
.Ll\name: cpy     #0                      ; 2  no bad lines from here on
        bcs     .Lsync\name               ; 2
        dec     c64_irq_cur+1           ; 5  lines to the next bad one
        beq     .Lbad\name                ; 2
.Lsync\name:                           ; reads the timer in cycle 42 or 43; it is free of doubt up to 44
        WAIT    .Lslide1\name
.Lendjump\name:
        jmp     .Lend\name                ; 3

; The next line is a bad one: after its first 11 cycles the VIC takes the processor's time up to
; cycle 53. The line after it must get its value in the 20 cycles that are left, so there is no
; time to look at the timer.
.Lbad\name:
        WAIT    .Lslide2\name
        .p2align 5
.Lslide2\name:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
.Lbadwrite\name:
        stx     \first                   ; 4  writes in cycle 2
        stx     \second                   ; 4
        iny                             ; 2
        dec     c64_irq_cur             ; 5  from its third cycle on after the VIC's
        beq     .Lendbad\name             ; 2
.Lt2\name: lda     $ffff,y                ; 4
.Lb2\name: ora     #0                     ; 2
        sta     \first                   ; 4  writes in cycle 5 (PAL), 3 (NTSC)
        sta     \second                   ; 4
        iny                             ; 2
.Lt3\name: lda     $ffff,y                ; 4
.Lb3\name: ora     #0                     ; 2
        tax                             ; 2
        dec     c64_irq_cur             ; 5
        beq     .Lend\name                ; 2
        lda     #6                      ; 2
        sta     c64_irq_cur+1           ; 3
        jmp     .Lsync\name               ; 3

; The line after the last one: the old values.
.Lendbad\name:
.Lo1\name: lda     #0                     ; 2
        sta     \first                   ; 4
.Lo2\name: lda     #0                     ; 2
        sta     \second                   ; 4
        jmp     c64_irq_next            ; 3
.Lend\name:
.Lo3\name: ldx     #0                     ; 2
.Lo4\name: ldy     #0                     ; 2
        WAIT    .Lslide3\name
        .p2align 5
.Lslide3\name:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
.Lrestore\name:
        stx     \first                   ; 4
        sty     \second                   ; 4
        jmp     c64_irq_next            ; 3
        .endm

; Border and background, the same colour.
        LIST    bar, $d020, $d021, 0
; Only the background.
        LIST    background_bar, $d021, $d021, 0
; The fine scrolling to the side.
        LIST    wave, $d016, $d016, 1
