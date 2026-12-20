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
; byte, 54 if they do. `second` $0F: a command, to channel 15 of the drive on the bus if it
; answers (c64_kernal_ask), else to a drive in the KERNAL's routines, through c64_kernal_15
; (the bytes not under the KERNAL, at most 255).
c64_kernal_out:
        cpx     #$60            ; 2
        bcs     1f              ; 3
        jsr     c64_kernal_ask  ;    the device stays in A
        ldx     #$6f            ; 2  channel 15 on the bus
        bcs     1f              ; 2  it answers
        ldx     __rc4           ; 3  the command as the name, nothing to read
        ldy     #0              ; 2
        sty     __rc4           ; 3
        jmp     c64_kernal_15   ; 3
1:      stx     __rc6           ; 3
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
; `until` $81 (with `second` $6F): a message, as 1, from the drive on the bus if it answers
; (c64_kernal_ask), else from a drive in the KERNAL's routines, through c64_kernal_15.
c64_kernal_in:
        ldy     __rc5           ; 3
        bpl     6f              ; 3
        jsr     c64_kernal_ask  ;    the device stays in A
        ldx     #$6f            ; 2  channel 15
        bcs     7f              ; 2  it answers
        ldx     #0              ; 2  no name: the message alone
        jmp     c64_kernal_15   ; 3
7:      ldy     #1              ; 2  until a RETURN
        sty     __rc5           ; 3
6:      stx     __rc6           ; 3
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

        .section .text.c64_kernal_answers,"ax",@progbits
        .globl  c64_kernal_answers
; bool c64_kernal_answers(u8 device /* A */)
; Does this drive answer on the bus? 2.3 ms.
c64_kernal_answers:
        jsr     c64_kernal_ask  ; 6
        lda     #0              ; 2
        rol                     ; 2  the carry: 1, it answers
        rts                     ; 6
; c64_kernal_ask: A = device, which stays there; the carry set if it answers. The KERNAL itself
; can't tell when there is more than one drive: all of them acknowledge what it sends with the
; line ATN, also to others. Then TKSA waits forever for a drive to talk that isn't there. But
; after LISTEN and SECOND, with ATN released again, only the drive that was meant holds the DATA
; line low: it is ready for a byte. The others have let go of it after less than a millisecond.
c64_kernal_ask:
        pha                     ; 3  the device
        ldy     #0              ; 2
        sty     STATUS          ; 3
        jsr     $ffb1           ;    LISTEN
        lda     #$6f            ; 2
        jsr     $ff93           ;    SECOND
        ldx     #0              ; 2  256 times 9 cycles
1:      bit     $dd00           ; 4
        dex                     ; 2
        bne     1b              ; 3
        lda     STATUS          ; 3  bit 7: nobody at all
        ora     $dd00           ; 4  CIA 2, port A, bit 7: DATA in, 0 while held low
        pha                     ; 3
        jsr     $ffae           ;    UNLSN
        pla                     ; 4
        eor     #$80            ; 2
        asl                     ; 2  the carry: held low, by the drive that was meant
        pla                     ; 4  the device
        rts                     ; 6

        .section .text.c64_kernal_15,"ax",@progbits
; c64_kernal_15: A = device, X = name's length, __rc2/3 = buffer, __rc4 = most (for
; c64_kernal_out and c64_kernal_in, which come here for a drive in the KERNAL's routines).
; The command channel of a drive that lives in the KERNAL's routines (a RAM drive that hooked
; them), as BASIC reaches it: OPEN of logical file 127 (away from the small numbers programs
; use; if it is open, OPEN fails) with secondary address 15 and the first
; `name` bytes of `buffer` as its name (which the drive runs as a command); then, if `most` isn't
; 0, the drive's message read into `buffer` up to its RETURN (not stored), at most `most` bytes.
; The file leaves the KERNAL's table again, but without CLOSE: closing a command channel closes
; every file of its drive. OPEN put it at the table's end (the KERNAL's OPEN does, and a drive in
; its routines that adds the entry itself does the same), so one less in $98 takes it out.
; Only while OPEN's vector points below $E000, into RAM, where no KERNAL keeps its own routine:
; else there is no such drive. Gives the number of bytes (A) and 0 (X), or X = $80 if there is
; no such drive or OPEN failed (file 127 open, the table full), as the KERNAL's status for a
; drive that isn't there. 33 cycles per byte, without the KERNAL's part.
c64_kernal_15:
        ldy     $031b           ; 4  OPEN's high byte
        cpy     #$e0            ; 2
        bcs     9f              ; 2  in the ROM: nobody in the KERNAL's routines
        stx     __rc5           ; 3  the name's length
        tax                     ; 2  the device, for SETLFS
        lda     #127            ; 2  SETLFS: A file, X device, Y secondary address
        ldy     #15             ; 2
        jsr     $ffba           ;    SETLFS
        lda     __rc5           ; 3
        ldx     __rc2           ; 3
        ldy     __rc3           ; 3
        jsr     $ffbd           ;    SETNAM
        jsr     $ffc0           ;    OPEN
        bcc     1f              ; 3
9:      lda     #0              ; 2
        ldx     #$80            ; 2
        rts                     ; 6
1:      ldy     #0              ; 2
        sty     __rc6           ; 3  the number of bytes
        lda     __rc4           ; 3
        beq     4f              ; 2  nothing to read
        ldx     #127            ; 2
        jsr     $ffc6           ;    CHKIN
        bcs     3f              ; 2
2:      jsr     $ffcf           ;    CHRIN
        cmp     #$0d            ; 2  the message's end
        beq     3f              ; 2
        ldy     __rc6           ; 3
        sta     (__rc2),y       ; 6
        iny                     ; 2
        sty     __rc6           ; 3
        cpy     __rc4           ; 3
        beq     3f              ; 2  no more room
        lda     STATUS          ; 3
        beq     2b              ; 3
3:      jsr     $ffcc           ;    CLRCHN
4:      dec     $98             ; 5  the KERNAL's table without the file, the last entry
        lda     __rc6           ; 3
        ldx     #0              ; 2
        rts                     ; 6
