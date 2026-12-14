; A tune for the tests of c64::sound::SidTune: no music, but what it does can be checked.
;   python3 tools/make_sid.py c64-rs/tests/tunes/test.s c64-rs/tests/tunes/test.sid --songs 4 --first 2 --timers 2
; Song 1: called once per frame. 2: sets timer A to 8193 cycles. 3: uses $20 in the zero page, as it must not.
; 4: takes 3000 cycles per call.
        .text
        jmp     init            ; $a000
        jmp     play            ; $a003
song:   .byte   $ff             ; $a006  what init got
count:  .byte   0, 0            ; $a007  calls
port:   .byte   0               ; $a009  $01 as play found it
table:  .byte   $8d, $00, $d5, $8d, $19, $d4, $ad, $00, $d4 ; $a00a  looks nearly like writing to the SID

init:   sta     song
        lda     #0
        sta     count
        sta     count+1
        lda     song
        cmp     #1
        bne     1f
        lda     #$00
        sta     $dc04
        lda     #$20
        sta     $dc05
1:      rts

play:   inc     count
        bne     1f
        inc     count+1
1:      lda     $01
        sta     port
        ldx     #14
2:      lda     count           ; each voice: its tone is the number of the call
        sta     $d400,x
        lda     #8
        sta     $d401,x
        lda     #$f0
        sta     $d406,x
        lda     #$11
        sta     $d404,x
        txa
        sec
        sbc     #7
        tax
        bcs     2b
        ldy     #$1c            ; low pass, volume 12
        sty     $d418
        ldx     #$05
        stx     $d416
        inc     $fb
        lda     song
        cmp     #2
        bne     3f
        inc     $20
3:      cmp     #3
        bne     5f
        ldx     #0
        ldy     #3
4:      dex
        bne     4b
        dey
        bne     4b
5:      rts
