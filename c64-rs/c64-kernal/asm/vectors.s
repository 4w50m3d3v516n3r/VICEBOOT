; c64-kernal: the KERNAL's vectors given back to the ROM when one of them points into a program's
; memory (`vectors::release`). Cycle counts: 6502, no page crossings.

        .include "imag.inc"
        .zeropage __rc2

        .section .text.c64_kernal_release,"ax",@progbits
        .globl  c64_kernal_release
; u8 c64_kernal_release(u8 top /* A */)
; If one of the 16 vectors at $0314-$0333 points into $0800 to (top * 256) - 1, all of them get
; the ROM's routines back, from the table at $FD30 that RESTOR copies: in every KERNAL that keeps
; Commodore's RESTOR at $FD15, `LDX #$30`, `LDY #$FD` (a KERNAL that doesn't keeps its vectors).
; Not RESTOR itself: it also writes the table into the RAM under the KERNAL, where a program may
; keep its own bytes. The KERNAL ROM is switched in for it (HIRAM, bit 1 of $01), with
; interrupts waiting (an interrupt between the IRQ vector's two bytes would jump to half an
; address); $01 is as before afterwards. Gives 1 then, else 0. 287 cycles if no vector points
; there, 510 to 780 if one does.
c64_kernal_release:
        sta     __rc2           ; 3  the end's page
        ldy     #31             ; 2  the last vector's high byte
1:      lda     $0314,y         ; 4
        cmp     #$08            ; 2
        bcc     2f              ; 2
        cmp     __rc2           ; 3
        bcc     3f              ; 2  into the program
2:      dey                     ; 2
        dey                     ; 2
        bpl     1b              ; 3
        lda     #0              ; 2
        rts                     ; 6
3:      php                     ; 3
        sei                     ; 2
        lda     $01             ; 3
        tax                     ; 2
        ora     #$02            ; 2  the KERNAL ROM at $E000
        sta     $01             ; 3
        lda     $fd16           ; 4  RESTOR's LDX #
        cmp     #$30            ; 2
        bne     6f              ; 2
        lda     $fd18           ; 4  and LDY #
        cmp     #$fd            ; 2
        bne     6f              ; 2
        ldy     #31             ; 2
4:      lda     $fd30,y         ; 4
        sta     $0314,y         ; 5
        dey                     ; 2
        bpl     4b              ; 3  32 times 14 cycles
        lda     #1              ; 2
        .byte   $2c             ; 4  BIT abs: the LDA #0 skipped
6:      lda     #0              ; 2  another KERNAL: nothing done
        stx     $01             ; 3
        plp                     ; 4
        rts                     ; 6
