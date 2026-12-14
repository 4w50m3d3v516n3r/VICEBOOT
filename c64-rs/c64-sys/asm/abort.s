; c64-sys: the error screen of programs built with `cargo c64 build --small`.
;
; Such programs have no texts of error messages: where others show what is wrong, the
; compiler writes JSR abort. llvm-mos's own abort is an endless loop, without a word. This
; one says where it happened.
;
; Nothing of the program is used any more, only the KERNAL: what was wrong may have damaged
; the rest. The address on the stack is that of the last byte of the JSR.
;
; This code can lie from $A000 on, where BASIC's ROM is. So $01 gets $36, and IOINIT ($FF84),
; which would switch BASIC on, isn't called.

        .section .text.abort,"ax",@progbits

        .globl  abort
        .type   abort,@function
abort:
        sei
        cld
        lda     #$2f            ; the processor's port: as after switching on
        sta     $00
        lda     #$36            ; KERNAL and I/O, RAM instead of BASIC
        sta     $01
        pla                     ; low byte
        sec
        sbc     #2              ; from its last byte to the JSR itself
        tax
        pla
        sbc     #0
        pha                     ; kept there for later
        txa
        pha

        lda     #$7f            ; no interrupts from the CIAs, also no NMI
        sta     $dc0d
        sta     $dd0d
        lda     #$3f            ; the VIC sees $0000 to $3FFF
        sta     $dd02
        lda     $dd00
        ora     #$03
        sta     $dd00
        lda     #0              ; silence
        ldx     #24
1:      sta     $d400,x
        dex
        bpl     1b

        jsr     $ff8a           ; RESTOR: the KERNAL's own vectors
        jsr     $ff81           ; CINT: the VIC and the screen
        lda     #3              ; output goes to the screen
        sta     $9a
        lda     #2              ; red
        sta     $d020
        lda     #0
        sta     $d021

        ldx     #0
2:      lda     .Ltext,x
        beq     3f
        jsr     $ffd2           ; CHROUT keeps X and Y
        inx
        bne     2b
3:      pla                     ; the address, in hexadecimal digits
        tay
        pla
        jsr     .Lbyte
        tya
        jsr     .Lbyte
        ldx     #0
4:      lda     .Lmore,x
5:      beq     5b              ; here it stays
        jsr     $ffd2
        inx
        bne     4b

.Lbyte: pha                     ; A as two digits
        lsr
        lsr
        lsr
        lsr
        jsr     .Ldigit
        pla
        and     #$0f
.Ldigit:
        cmp     #10             ; 0 to 9: + $30; A to F: + $37, 1 of it from the carry
        bcc     6f
        adc     #6
6:      adc     #$30
        jmp     $ffd2
        .size   abort, .-abort

        .section .rodata.abort,"a",@progbits
.Ltext: .byte   5               ; white
        .ascii  "THE PROGRAM STOPPED AT $"
        .byte   0
.Lmore: .byte   13,13
        .ascii  "IT WAS BUILT WITH --SMALL."
        .byte   13
        .ascii  "BUILT WITHOUT IT, IT SAYS WHAT IS WRONG."
        .byte   0
