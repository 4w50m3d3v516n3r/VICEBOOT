; c64-kernal: many bytes to or from a drive, on one of its channels. The KERNAL does the work for
; each byte; a drive needs about 1500 cycles for one, so these loops cost nothing in comparison.
; Cycle counts: 6502, no page crossings, without the KERNAL's part and the JSR to it.
;
; Both are called with the KERNAL in the memory (`with_kernal`). Its serial routines use only $90
; and above, so __rc2-__rc7 are safe. Which registers they change isn't relied on: other KERNALs
; (JiffyDOS) differ there.

        .include "imag.inc"
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5
        .zeropage __rc6
        .zeropage __rc7

STATUS = $90                    ; the KERNAL's, for READST

        .section .text.c64_kernal_out,"ax",@progbits
        .globl  c64_kernal_out
; void c64_kernal_out(u8 device /* A */, u8 second /* X */, const u8 *from /* __rc2/3 */,
;                     u8 count /* __rc4, 0: 256 */)
; `second`: $60 + channel. The bytes can also lie in the RAM under the KERNAL. 26 cycles per
; byte, 54 if they do.
c64_kernal_out:
        stx     __rc6           ; 3
        ldy     #0              ; 2
        sty     STATUS          ; 3
        jsr     $ffb1           ;    LISTEN
        lda     __rc6           ; 3
        jsr     $ff93           ;    SECOND
        ldy     #0              ; 2
1:      sty     __rc6           ; 3  the number of the byte
        lda     __rc3           ; 3
        cmp     #$e0            ; 2
        bcs     3f              ; 2
        lda     (__rc2),y       ; 5
2:      jsr     $ffa8           ;    CIOUT
        ldy     __rc6           ; 3
        iny                     ; 2
        cpy     __rc4           ; 3
        bne     1b              ; 3
        jmp     $ffae           ; 3  UNLSN
; The KERNAL goes out for a moment, the chips stay. Only a program that runs without the KERNAL
; has something there, so its NMI vector is valid.
3:      php                     ; 3
        sei                     ; 2
        ldx     $01             ; 3
        txa                     ; 2
        and     #$f8            ; 2
        ora     #$05            ; 2
        sta     $01             ; 3
        lda     (__rc2),y       ; 5
        stx     $01             ; 3
        plp                     ; 4
        jmp     2b              ; 3

        .section .text.c64_kernal_in,"ax",@progbits
        .globl  c64_kernal_in
; u16 c64_kernal_in(u8 device /* A */, u8 second /* X */, u8 *to /* __rc2/3 */,
;                   u8 most /* __rc4 */, u8 until /* __rc5 */)
; `until` 0: until `most` bytes are there (0: 256), or the drive marks its last one.
; 1: until a RETURN, which isn't stored, or the last one: a message.
; 2: until the last one. (1 and 2: `most` at least 1.)
; With 1 and 2, what has no room goes lost, so that the drive's next answer begins at its
; beginning.
; Gives the number of bytes (A; 256: 0) and the KERNAL's status (X). With bit 0, 1 or 7 of it
; something went wrong; $40 is the last byte. 35 cycles per byte, with 1 and 2: 39.
c64_kernal_in:
        stx     __rc6           ; 3
        ldy     #0              ; 2
        sty     STATUS          ; 3  the KERNAL only adds bits to it
        sty     __rc7           ; 3  the number of bytes
        jsr     $ffb4           ;    TALK
        lda     __rc6           ; 3
        jsr     $ff96           ;    TKSA
        lda     STATUS          ; 3  nobody there?
        bne     5f              ; 2
1:      jsr     $ffa5           ;    ACPTR
        ldy     __rc7           ; 3
        ldx     __rc5           ; 3
        beq     2f              ; 3
        cmp     #$0d            ; 2
        bne     4f              ; 3
        dex                     ;    (2 becomes 1, and stays "not 0")
        beq     5f
4:      cpy     __rc4           ; 3
        beq     3f              ; 2  no room
2:      sta     (__rc2),y       ; 6
        iny                     ; 2
        sty     __rc7           ; 3
3:      lda     STATUS          ; 3
        bne     5f              ; 2
        cpx     #0              ; 2
        bne     1b              ; 3  not only until it is full
        cpy     __rc4           ; 3
        bne     1b              ; 3
5:      ldx     STATUS          ; 3
        stx     __rc6           ; 3
        jsr     $ffab           ;    UNTLK
        ldx     __rc6           ; 3
        lda     __rc7           ; 3
        rts                     ; 6
