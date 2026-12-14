; "Aurora", a little tune for the example sid_player, written for this SDK (licence as the SDK's).
;   python3 tools/make_sid.py c64-rs/c64-sound/examples/aurora.s c64-rs/c64-sound/examples/aurora.sid \
;       --title Aurora --author "c64-rs" --released "2026 VICEBOOT"
; Eight bars, 50 calls per second, 6 calls per sixteenth. Voice 1: melody with vibrato. Voice 2: bass through the
; filter. Voice 3: chords as arpeggios (one note per call), with a moving pulse width; effects take this voice
; first, and the melody goes on. No zero page.
        .text
        jmp     init            ; start + 0: A = the song, there is only one
        jmp     play            ; start + 3: 50 times per second

frame:  .byte   0               ; calls until the next sixteenth
step:   .byte   0               ; sixteenth, 0 to 127
lead:   .byte   0               ; note of the melody
age:    .byte   0               ; calls since it began
arp:    .byte   0               ; 0 to 2: note of the chord
chord:  .byte   0               ; first of three in `chords`
width:  .byte   0, 4            ; pulse width of voice 3
down:   .byte   0               ; not 0: it gets smaller
cutoff: .byte   0               ; the filter's

init:   ldx     #24
        lda     #0
1:      sta     $d400,x
        dex
        bpl     1b
        sta     frame           ; the first call begins step 0
        sta     arp
        sta     width
        sta     down
        lda     #4
        sta     width+1
        lda     #127
        sta     step
        lda     #$08            ; the melody's pulse width: a square
        sta     $d403
        lda     #$a2            ; resonance 10, voice 2 through the filter
        sta     $d417
        lda     #$1f            ; low pass, volume 15
        sta     $d418
        rts

play:   dec     frame
        bpl     1f
        lda     #5
        sta     frame
        jsr     next_step
        jmp     sounds
1:      lda     frame
        cmp     #1
        bne     sounds
        jsr     rests

; What changes in every call.
sounds: inc     age             ; the melody trembles when a note is 16 calls old
        bne     1f
        dec     age
1:      ldx     lead
        ldy     #0
        lda     age
        cmp     #16
        bcc     2f
        and     #7
        tay
2:      lda     tone_lo,x
        clc
        adc     vibrato_lo,y
        sta     $d400
        lda     tone_hi,x
        adc     vibrato_hi,y
        sta     $d401

        lda     cutoff          ; the bass gets darker
        cmp     #14
        bcc     3f
        sbc     #3
        sta     cutoff
3:      sta     $d416

        ldx     arp             ; the chord's next note
        inx
        cpx     #3
        bcc     4f
        ldx     #0
4:      stx     arp
        txa
        clc
        adc     chord
        tax
        ldy     chords,x
        lda     tone_lo,y
        sta     $d40e
        lda     tone_hi,y
        sta     $d40f

        lda     down            ; its pulse width goes from $400 to $c00 and back
        bne     5f
        lda     width
        clc
        adc     #40
        sta     width
        lda     width+1
        adc     #0
        sta     width+1
        cmp     #12
        bcc     6f
        inc     down
        bne     6f
5:      lda     width
        sec
        sbc     #40
        sta     width
        lda     width+1
        sbc     #0
        sta     width+1
        cmp     #4
        bcs     6f
        dec     down
6:      lda     width
        sta     $d410
        lda     width+1
        sta     $d411
        rts

; The next sixteenth begins.
next_step:
        lda     step
        clc
        adc     #1
        and     #127
        sta     step
        and     #15
        bne     1f
        lda     step            ; a new bar: its chord is three bytes per bar
        lsr     a
        lsr     a
        lsr     a
        lsr     a
        tax
        lda     times_3,x
        sta     chord
1:      lda     step
        and     #3
        bne     2f
        lda     #$0a            ; the chord, on each beat
        sta     $d413
        lda     #$48
        sta     $d414
        lda     #$41
        sta     $d412
2:      lda     step
        lsr     a
        bcs     9f              ; melody and bass have eighths
        tax
        lda     melody,x
        beq     3f
        sta     lead
        lda     #0
        sta     age
        lda     #$19
        sta     $d405
        lda     #$89
        sta     $d406
        lda     #$41
        sta     $d404
3:      lda     step            ; the bass: the chord's root, and an octave above it in turn
        lsr     a
        lsr     a
        lsr     a
        lsr     a
        tax
        lda     roots,x
        tax
        lda     step
        and     #2
        beq     4f
        txa
        clc
        adc     #12
        tax
4:      lda     tone_lo,x
        sta     $d407
        lda     tone_hi,x
        sta     $d408
        lda     #$09
        sta     $d40c
        lda     #$57
        sta     $d40d
        lda     #$21
        sta     $d40b
        lda     #90
        sta     cutoff
9:      rts

; Two calls before a sixteenth: the voices that get a new note rest, so that their envelopes begin in time.
rests:  lda     step
        clc
        adc     #1
        and     #127
        tay
        and     #3
        bne     1f
        ldx     #$40
        stx     $d412
        sta     $d413
        sta     $d414
1:      tya
        lsr     a
        bcs     2f
        tax
        ldy     #$20
        sty     $d40b
        ldy     #0
        sty     $d40c
        sty     $d40d
        lda     melody,x
        beq     2f
        ldx     #$40
        stx     $d404
        sty     $d405
        sty     $d406
2:      rts

; Notes are numbers: 0 is C1, 12 is C2. In the melody 0 means: the note goes on.
melody: .byte   52, 0, 0, 50, 48, 0, 47, 0      ; E5 - - D5 C5 - B4 -
        .byte   48, 0, 45, 0, 0, 0, 45, 47      ; C5 - A4 - - - A4 B4
        .byte   48, 0, 0, 50, 52, 0, 55, 0      ; C5 - - D5 E5 - G5 -
        .byte   50, 0, 0, 0, 0, 0, 47, 50       ; D5 - - - - - B4 D5
        .byte   52, 0, 0, 50, 48, 0, 52, 0      ; E5 - - D5 C5 - E5 -
        .byte   57, 0, 0, 55, 53, 0, 52, 0      ; A5 - - G5 F5 - E5 -
        .byte   52, 0, 50, 0, 47, 0, 44, 0      ; E5 - D5 - B4 - G#4 -
        .byte   45, 0, 0, 0, 0, 0, 0, 0         ; A4
;               A minor     F           C           G           A minor     F           E           A minor
roots:  .byte   9,          5,          12,         7,          9,          5,          4,          9
chords: .byte   33, 36, 40, 29, 33, 36, 31, 36, 40, 31, 35, 38, 33, 36, 40, 29, 33, 36, 32, 35, 40, 33, 36, 40
times_3: .byte  0, 3, 6, 9, 12, 15, 18, 21
vibrato_lo: .byte 0, 24, 48, 24, 0, $e8, $d0, $e8
vibrato_hi: .byte 0, 0, 0, 0, 0, $ff, $ff, $ff
; What the SID needs for C1 to B5 on a PAL C64: Hz * 2^24 / 985248.
tone_lo:
        .byte   $2d, $4e, $71, $96, $be, $e7, $14, $42, $74, $a9, $e0, $1b
        .byte   $5a, $9c, $e2, $2d, $7b, $cf, $27, $85, $e8, $51, $c1, $37
        .byte   $b4, $38, $c4, $59, $f7, $9d, $4e, $0a, $d0, $a2, $81, $6d
        .byte   $67, $70, $89, $b2, $ed, $3b, $9c, $13, $a0, $45, $02, $da
        .byte   $ce, $e0, $11, $64, $da, $76, $39, $26, $40, $89, $04, $b4
tone_hi:
        .byte   $02, $02, $02, $02, $02, $02, $03, $03, $03, $03, $03, $04
        .byte   $04, $04, $04, $05, $05, $05, $06, $06, $06, $07, $07, $08
        .byte   $08, $09, $09, $0a, $0a, $0b, $0c, $0d, $0d, $0e, $0f, $10
        .byte   $11, $12, $13, $14, $15, $17, $18, $1a, $1b, $1d, $1f, $20
        .byte   $22, $24, $27, $29, $2b, $2e, $31, $34, $37, $3a, $3e, $41
