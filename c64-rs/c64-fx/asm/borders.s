; c64-fx: the borders opened (docs/effects/borders.md, ADR 0062).
;
; Cycles as in c64-irq/asm/beam.s: cycle 0 is the first in which $d012 shows a line (cycle 1 in
; Christian Bauer's article on the VIC-II). N = 63, 64 or 65 cycles per line.
;
; Upper and lower border: the VIC sets its vertical border flip-flop when the beam reaches line 251
; (RSEL = 1, 25 rows) or 247 (RSEL = 0, 24 rows), in the line's last cycle and again at the left
; border. With RSEL = 0 from the end of line 248 to the end of line 251 neither comes; RSEL = 1 from
; line 252 on, for the next picture. Nothing closes the border then until line 51.
;
; Side borders: the main flip-flop is set at X 344 (CSEL = 1, 40 columns) or at X 335 (CSEL = 0).
; Switched to 38 columns in cycle 55, between the two, the border doesn't come in this line. A
; `dec $d016` writes twice, the old value in cycle 54 and the new one in 55; writes go on for three
; cycles after the VIC has asked for the bus for sprite 0 (BA, from cycle 54), and the reads of the
; instruction are over by then. So $d016 is %00x01000 (40 columns, no scrolling): dec makes it
; %00x00111, inc gives it back. The timer is read again in every line, after the sprites' cycles:
; sprites change nothing.

        .zeropage c64_irq_cur

LEAD = 8                                ; the interrupt comes 8 lines before line 249

; Waits with the timer until cycle 50 (as WAIT in c64lib-copper64/asm/copper.s). Read in cycle c,
; the timer shows t = N - 18 - c. The slide ends at c + 47 - k + t = N + 29 - k: with k = N - 21
; (written by the routine) in cycle 50. It can wait for reads in cycle 3 to 33.
        .macro  SYNC k, slide
\k:     lda     #0                      ; 2  N - 21
        sec                             ; 2
        sbc     $dd06                   ; 4  read in its last cycle
        cmp     #31                     ; 2
        bcs     \slide+30               ; 2  too late: the shortest way
        adc     #mos16lo(\slide)        ; 2
        sta     .Lj\@+1                 ; 4
.Lj\@:  jmp     \slide                  ; 3
        .endm

; The slide: entered n bytes before its end, it takes n + 1 cycles. SYNC ends with a jmp, so the
; bytes of the alignment are never run.
        .macro  SLIDE slide
        .p2align 5                      ; within a page
\slide:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
        .endm

; One line with the side borders opened: from cycle 50 on.
        .macro  OPEN
        dec     $d016                   ; 6  writes in cycle 54 (the old value) and 55
        inc     $d016                   ; 6  if sprites are drawn, after them: cycle 10 to 15
        .endm

        .section .text.c64_fx_open_borders,"ax",@progbits
        .globl  c64_fx_open_borders
; Its arguments at (c64_irq_cur) + 4: the number of lines with open side borders from line 251 on
; (0: none, else 2 or more).
c64_fx_open_borders:
        lda     #LEAD-2                 ; 2
        jsr     c64_beam_prepare        ; 48
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        ldx     c64_beam_cycles         ; 4
        cpx     #63                     ; 2
        beq     .Lpal                   ; 3/2
        cmp     #60                     ; 2  NTSC: up to the next picture's line 47
        bcc     .Lpal                   ; 2
        lda     #59                     ; 2
.Lpal:  sta     .Lcount+1               ; 4
        txa                             ; 2
        sec                             ; 2
        sbc     #21                     ; 2
        sta     .Lk1+1                  ; 4
        sta     .Lk2+1                  ; 4
        sta     .Lk3+1                  ; 4
        lda     $d016                   ; 4
        sta     .Lold+1                 ; 4
        and     #$30                    ; 2  multicolor, and bit 5
        ora     #$08                    ; 2  40 columns, no scrolling
        sta     .Lv+1                   ; 4
        lda     $d011                   ; 4
        and     #$77                    ; 2  24 rows
        ora     c64_irq_compare8        ; 4  bit 7 belongs to the next interrupt
        tax                             ; 2
        ora     #$08                    ; 2  25 rows
        tay                             ; 2
        jsr     c64_beam_wait           ;    back in cycle N - 9 of line 248, or of a later line
        lda     $d012                   ; 4  read in N - 6
        cmp     #248                    ; 2
        beq     2f                      ; 3  (4 across a page: the write below then comes in cycle 1, still early in line 249)
        jmp     c64_irq_next            ;    late: this picture keeps its border
2:      stx     $d011                   ; 4  writes in cycle 0 of line 249
.Lcount:
        ldx     #0                      ; 2
        bne     3f                      ; 3/2
        jmp     .Lonly                  ; 3
3:
.Lv:    lda     #0                      ; 2
        sta     $d016                   ; 4  in line 249
        lda     #251                    ; 2
1:      cmp     $d012                   ; 4
        bne     1b                      ; 3/2  sees line 251 in cycle 0 to 6; with sprites 3 to 7, 10 to 16
        SYNC    .Lk1, .Lslide1          ;    reads in cycle 10 to 26
        SLIDE   .Lslide1
        OPEN                            ;    line 251
        dex                             ; 2
        SYNC    .Lk2, .Lslide2          ;    reads in cycle 7, with 8 sprites 25 (inc waits to cycle 10)
        SLIDE   .Lslide2
        OPEN                            ;    line 252
        sty     $d011                   ; 4  25 rows again
        dex                             ; 2
        beq     .Lend                   ; 2
.Lline: SYNC    .Lk3, .Lslide3          ;    reads in cycle 10 to 28; after line 252 14 to 31
        SLIDE   .Lslide3
        OPEN
        dex                             ; 2
        bne     .Lline                  ; 3/2
.Lend:
.Lold:  lda     #0                      ; 2
        sta     $d016                   ; 4
        jmp     c64_irq_next            ; 3

; Only the upper and lower border.
.Lonly: lda     #252                    ; 2
1:      cmp     $d012                   ; 4
        bne     1b                      ; 3/2
        sty     $d011                   ; 4  25 rows again
        jmp     c64_irq_next            ; 3
