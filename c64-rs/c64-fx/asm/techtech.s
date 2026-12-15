; c64-fx: tech-tech, a logo whose lines each stand at their own place to the side
; (docs/effects/techtech.md, ADR 0070). A direct entry (asm/beam.s rules).
;
; In each line of the band two writes: $D016 (the fine scrolling, 0 to 7 dots) and $D018 (one of up
; to 8 character sets, each holding the logo moved on by one more character: 8 dots more). The
; character codes of a row come only on its bad line, but the dots come from the character set in
; every line: so a new set in each line moves that line by 8 dots.
;
; The loop waits as copper64's LIST (c64lib-copper64/asm/copper.s) does: before each line it reads the
; timer and slides to cycle N - 1, so that sprites or a late line cost nothing after the line they
; happen in. X holds the line's $D016 value and is written in cycle 2; $D018's value is read just then
; and written in cycle 10, before the VIC fetches the line's first dots (cycle 15) and, in a bad line,
; before it takes the processor (cycle 11; a write still goes through there).
;
; It counts nothing: bits 6 and 7 of $D016 mean nothing to the VIC, so the table says what comes. Bit 6
; marks a bad line, bit 7 the line after the band. A line then costs 22 cycles and the wait, LIST's 36: what
; is left, sprites may take. The routine puts the old values of the registers behind the band, with bit 7
; (twice: see the bad line). The bad lines depend on where the band is and on the vertical scrolling: the
; routine says where they are in c64_fx_techtech_first and _limit, in every picture, and src/techtech.rs
; marks them in the buffer it fills next, with the two values as a tag at [127]. A buffer whose tag doesn't
; fit (the first picture, or the scrolling has changed) the routine leaves alone: that picture has no band.
;
; The tables: two buffers (A and B), each 128 values for $D016 and 128 for $D018, in one block of 512
; bytes at a multiple of 512, so that no read crosses a page and costs a cycle more. src/techtech.rs
; fills the buffer the routine doesn't read, with bits 6 and 7 clear, then sets c64_fx_techtech_sel;
; the routine reads it once, when its interrupt comes, and shows what it took in c64_fx_techtech_shown.

        .zeropage c64_irq_cur

LEAD = 13       ; the interrupt 13 lines before the band: LIST's 11 were too few on PAL for this setup

        .section .bss.c64_fx_techtech_tables,"aw",@nobits
        .p2align 9
        .globl  c64_fx_techtech_tables
; A: $D016 at +0, $D018 at +128; B: $D016 at +256, $D018 at +384.
c64_fx_techtech_tables:
        .zero   512

        .section .bss.c64_fx_techtech,"aw",@nobits
        .globl  c64_fx_techtech_sel, c64_fx_techtech_shown, c64_fx_techtech_late
        .globl  c64_fx_techtech_first, c64_fx_techtech_limit
c64_fx_techtech_sel:            ; the buffer to show from the next picture on: 0 A, 1 B
        .zero   1
c64_fx_techtech_shown:          ; the buffer the routine took last
        .zero   1
c64_fx_techtech_late:           ; pictures whose band began late or lost lines (counts on from 255 to 0)
        .zero   1
c64_fx_techtech_first:          ; the first bad line's number in the band, $ff: none (0 and 0: not yet known)
        .zero   1
c64_fx_techtech_limit:          ; from this number on no bad lines (line 248)
        .zero   1

; Waits until cycle N - 1 and goes on behind the slide (copper.s, WAIT). The timer shows
; t = N - 18 - cycle and must be read from cycle N - 48 on; after cycle N - 18 it is too late to wait:
; then the writes come a few cycles later, in the border.
        .macro  WAIT slide
        sec                             ; 2
        lda     #30                     ; 2
        sbc     $dd06                   ; 4  reads in its fourth cycle
        cmp     #31                     ; 2
        bcs     \slide+26               ; 2
        adc     #mos16lo(\slide)        ; 2  a slide of 32 bytes never crosses a page
        sta     .Lj\@+1                 ; 4
.Lj\@:  jmp     \slide                  ; 3
        .endm

        .section .text.c64_fx_techtech,"ax",@progbits
        .globl  c64_fx_techtech
        .p2align 5
; The entry's bytes: 4 the number of lines (1 to 120), 6 asm/beam.s's sign of a bad line before it.
c64_fx_techtech:
        lda     #LEAD-2                 ; 2
        jsr     c64_beam_prepare        ; 48
; The buffer: the high byte of the table reads and writes.
        lda     c64_fx_techtech_sel     ; 4
        sta     c64_fx_techtech_shown   ; 4
        clc                             ; 2
        adc     #mos16hi(c64_fx_techtech_tables) ; 2
        sta     .Lt16f+2                ; 4
        sta     .Lt16a+2                ; 4
        sta     .Lt18a+2                ; 4
        sta     .Lt18b+2                ; 4
        sta     .Lt16b+2                ; 4
        sta     .Lt18c+2                ; 4
        sta     .Lt16c+2                ; 4
        sta     .Lt16d+2                ; 4
        sta     .Lt18d+2                ; 4
        sta     .Lr16+2                 ; 4
        sta     .Lr16b+2                ; 4
        sta     .Lr18+2                 ; 4
        sta     .Lr18b+2                ; 4
        sta     .Ltag16+2               ; 4
        sta     .Ltag18+2               ; 4
; Where the bad lines are, for this picture and for src/techtech.rs; the buffer must have been marked
; for them.
        jsr     .Lbad_lines             ; about 60: Y the first, A the limit
        sty     c64_fx_techtech_first   ; 4
        sta     c64_fx_techtech_limit   ; 4
.Ltag18:
        cmp     c64_fx_techtech_tables+255 ; 4
        bne     .Lskipjump              ; 2
        tya                             ; 2
.Ltag16:
        cmp     c64_fx_techtech_tables+127 ; 4
        beq     .Ltagged                ; 3
.Lskipjump:
        jmp     .Lskip
.Ltagged:
; The old values behind the band, at [lines] and [lines + 1], with bit 7, and bit 6 if [lines] is a
; bad line: (lines - first) & 7 == 0 and lines < limit.
        ldx     #$80                    ; 2
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        tay                             ; 2
        cpy     c64_fx_techtech_limit   ; 4  (0 if there are none)
        bcs     1f                      ; 2/3
        sec                             ; 2
        sbc     c64_fx_techtech_first   ; 4
        and     #7                      ; 2
        bne     1f                      ; 2/3
        ldx     #$c0                    ; 2
1:      stx     .Lflags+1               ; 4
        lda     $d016                   ; 4
        and     #$3f                    ; 2
.Lflags:
        ora     #0                      ; 2
.Lr16:  sta     c64_fx_techtech_tables,y   ; 5
        and     #$bf                    ; 2  [lines + 1] is no bad line
.Lr16b: sta     c64_fx_techtech_tables+1,y ; 5
        lda     $d018                   ; 4
.Lr18:  sta     c64_fx_techtech_tables+128,y ; 5
.Lr18b: sta     c64_fx_techtech_tables+129,y ; 5
; The line in which the routine ends: the one after the band, c64_beam_line + 2 + lines.
        tya                             ; 2
        clc                             ; 2
        adc     c64_beam_line           ; 4
        clc                             ; 2
        adc     #2                      ; 2
        sta     .Lexp+1                 ; 4
; Late, if the line two before the band has begun: c64_beam_wait must start before it (1 to 8 lines).
        lda     $d012                   ; 4
        sec                             ; 2
        sbc     c64_beam_line           ; 4
        cmp     #$f8                    ; 2
        lda     #$ee                    ; 2  inc abs: the end counts
        bcs     1f                      ; 2/3
        inc     c64_fx_techtech_late    ; 6
        lda     #$2c                    ; 2  bit abs: counted already
1:      sta     .Lcount                 ; 4
        ldy     #0                      ; 2
.Lt16f: ldx     c64_fx_techtech_tables,y ; 4  the first line's $D016
        cpx     #$40                    ; 2
        bcs     .Lfirstbad              ; 2/3
        jsr     c64_beam_wait           ; ends at cycle N - 9 of the line before
        nop                             ; 2
        bit     c64_irq_cur             ; 3
        jmp     .Lwrite                 ; 3  (stx begins at N - 1)
.Lfirstbad:
        jsr     c64_beam_wait
        nop                             ; 2
        bit     c64_irq_cur             ; 3
        jmp     .Lbadwrite              ; 3

; A line like most: begins at cycle N - 1 of the line before. X: its $D016, Y: its number.
        .p2align 5
.Lslide1:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
.Lwrite:
        stx     $d016                   ; 4  writes in cycle 2
.Lt18a: lda     c64_fx_techtech_tables+128,y ; 4
        sta     $d018                   ; 4  writes in cycle 10
        iny                             ; 2
.Lt16a: ldx     c64_fx_techtech_tables,y ; 4  the next line's $D016
        cpx     #$40                    ; 2
        bcs     .Lnext                  ; 2  a bad line, or the one after the band
.Lsync:                                 ; reads the timer in cycle 28 (N - 48 is 15 to 17)
        WAIT    .Lslide1

; The next line is a bad one (bit 6), the one after the band (bit 7), or both.
.Lnext:
        cpx     #$80                    ; 2
        bcc     .Lbad                   ; 2/3
        cpx     #$c0                    ; 2
        bcs     .Lbad                   ; 2/3
        WAIT    .Lslide3
; The line after the band, not a bad one: the old values, then done.
        .p2align 5
.Lslide3:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
        stx     $d016                   ; 4  writes in cycle 2
.Lt18d: lda     c64_fx_techtech_tables+128,y ; 4
        sta     $d018                   ; 4  writes in cycle 10
        jmp     .Ldone                  ; 3

; A bad line: from its cycle 11 to 53 the VIC has the processor. The line after it gets its values
; right after that, without the timer, and without asking whether it is still in the band: the old
; values stand twice behind the band.
.Lbad:
        WAIT    .Lslide2
        .p2align 5
.Lslide2:
        .fill   30, 1, 0xc9
        .byte   0xc5
        nop
.Lbadwrite:
        stx     $d016                   ; 4  writes in cycle 2
.Lt18b: lda     c64_fx_techtech_tables+128,y ; 4
        sta     $d018                   ; 4  writes in cycle 10; the VIC stops the next read
.Lt16b: ldx     c64_fx_techtech_tables+1,y ; 4  until cycle 54
.Lt18c: lda     c64_fx_techtech_tables+129,y ; 4
        stx     $d016                   ; 4  writes in cycle 2 (PAL), 1 (old NTSC), 0 (NTSC) of the next line
        sta     $d018                   ; 4  writes in cycle 6, 5, 4
        cpx     #$80                    ; 2
        bcs     .Lbaddone               ; 2  that was the line after the band
        iny                             ; 2
        iny                             ; 2
.Lt16c: ldx     c64_fx_techtech_tables,y ; 4  the line after that one
        cpx     #$40                    ; 2  (not a bad one: they are 8 apart)
        bcc     1f                      ; 2/3
        jmp     .Lnext                  ; 3
1:      jmp     .Lsync                  ; 3  reads the timer in cycle 34, 32, 33

; Done in the line after the band; if the bad line was that one, in the line after it.
.Lbaddone:
.Lt16d: lda     c64_fx_techtech_tables,y ; 4  the bad line's own value
        bpl     .Ldone                  ; 2/3
        lda     $d012                   ; 4
        sec                             ; 2
        sbc     #1                      ; 2
        jmp     .Lexp                   ; 3
.Ldone:
        lda     $d012                   ; 4
.Lexp:  cmp     #0                      ; 2
        beq     1f                      ; 2/3
.Lcount:
        inc     c64_fx_techtech_late    ; 6  or bit, if the start has counted
1:      jmp     c64_irq_next            ; 3

; The buffer was marked for other bad lines: no band in this picture.
.Lskip: jmp     c64_irq_next            ; 3

; Where the bad lines are: Y the first one's number in the band, A the number from which on there are
; none (line 248); $ff and 0 if there are none at all (screen off, or the band below line 247). As
; copper.s's copper_bad_lines.
.Lbad_lines:
        ldy     #1                      ; 2
        lda     (c64_irq_cur),y         ; 5
        asl     a                       ; 2  bit 8 of the interrupt's line
        dey                             ; 2
        lda     #LEAD                   ; 2
        bcs     .Lnone                  ; 2
        adc     (c64_irq_cur),y         ; 5  the first line
        bcs     .Lnone                  ; 2
        cmp     #248                    ; 2
        bcs     .Lnone                  ; 2
        sta     .Lfrom+1                ; 4
        lda     $d011                   ; 4
        and     #$10                    ; 2
        beq     .Lnone                  ; 2
        lda     $d011                   ; 4
        and     #$07                    ; 2
        ora     #48                     ; 2  the first line that can be a bad one
        sec                             ; 2
.Lfrom: sbc     #0                      ; 2
        bcs     .Labove                 ; 2  the band begins above it
        and     #$07                    ; 2
.Labove:
        tay                             ; 2
        lda     #248                    ; 2
        sec                             ; 2
        sbc     .Lfrom+1                ; 4
        rts                             ; 6
.Lnone:
        ldy     #$ff                    ; 2
        lda     #0                      ; 2
        rts                             ; 6

        .section .bss.c64_fx_techtech_look,"aw",@nobits
        .p2align 7
        .globl  c64_fx_techtech_look
; For each place 0 to 63: its $D016 value, then (at +64) its $D018 value. Written by TechTech::show.
c64_fx_techtech_look:
        .zero   128

        .section .text.c64_fx_techtech_fill,"ax",@progbits
        .globl  c64_fx_techtech_fill
; c64_fx_techtech_fill(places: *const u8 in __rc2/3, count: u8 in A (1 to 120), reach: u8 in X): the
; $D016 and $D018 values of `count` places into the buffer that c64_fx_techtech_sel doesn't name.
; Returns 0 in A, or 1 if a place is `reach` or more (then the buffer is filled up to it). 33 cycles a
; line (a page crossed in `places`: 34). Writes into its own code: not from an interrupt.
c64_fx_techtech_fill:
        sta     .Lfn+1                  ; 4
        stx     .Lfr+1                  ; 4
        lda     __rc2                   ; 3
        sta     .Lfp+1                  ; 4
        lda     __rc3                   ; 3
        sta     .Lfp+2                  ; 4
        lda     c64_fx_techtech_sel     ; 4
        eor     #1                      ; 2
        clc                             ; 2
        adc     #mos16hi(c64_fx_techtech_tables) ; 2
        sta     .Lf16+2                 ; 4
        sta     .Lf18+2                 ; 4
        ldy     #0                      ; 2
.Lfloop:
.Lfp:   ldx     $ffff,y                 ; 4/5  the place
.Lfr:   cpx     #0                      ; 2
        bcs     .Lffar                  ; 2
        lda     c64_fx_techtech_look,x  ; 4  (the table doesn't cross a page)
.Lf16:  sta     c64_fx_techtech_tables,y ; 5
        lda     c64_fx_techtech_look+64,x ; 4
.Lf18:  sta     c64_fx_techtech_tables+128,y ; 5
        iny                             ; 2
.Lfn:   cpy     #0                      ; 2
        bne     .Lfloop                 ; 3
        lda     #0                      ; 2
        rts                             ; 6
.Lffar: lda     #1                      ; 2
        rts                             ; 6
