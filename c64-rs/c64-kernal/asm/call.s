; c64-kernal: calling a ROM routine with all registers, and interrupts for programs that
; run without the KERNAL, while a KERNAL routine runs. Cycle counts: 6502, no page
; crossings.

        .include "imag.inc"
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5
        .zeropage __rc6
        .zeropage __rc7

        .section .text.c64_kernal_call,"ax",@progbits
        .globl  c64_kernal_call
; u32 c64_kernal_call(u16 address /* A, X */, u8 a /* __rc2 */, u8 x /* __rc3 */,
;                     u8 y /* __rc4 */, u8 status /* __rc5 */)
; Calls `address` with A, X, Y and the carry (bit 0 of status). Returns A, X, Y and the
; status behind the call, from the lowest byte up: in A, X, __rc2, __rc3, where the
; compiler expects them. The I flag is afterwards what it was before: many KERNAL routines
; end with CLI. The routine may use $02-$15 (__rc0 and __rc1, the compiler's stack
; pointer, excepted). 65 cycles plus the routine.
c64_kernal_call:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
        php                     ; 3  for the I flag
        lda     __rc5           ; 3
        lsr     a               ; 2  carry; nothing below changes it
        lda     __rc2           ; 3
        ldx     __rc3           ; 3
        ldy     __rc4           ; 3
        jsr     .Lgo            ; 6
        php                     ; 3
        cld                     ; 2
        sty     __rc2           ; 3
        sta     __rc4           ; 3
        pla                     ; 4
        sta     __rc3           ; 3  the status
        lda     __rc4           ; 3
        plp                     ; 4
        rts                     ; 6
.Lgo:
        jmp     (__rc6)         ; 5  the routine's RTS leads back

; While a program that runs without the KERNAL calls it (with_kernal), interrupts arrive
; through the KERNAL. These two pass them on to the program's own handlers at $FFFE and
; $FFFA in the RAM under the KERNAL, with the memory configuration the program chose: to
; the handler it looks as if the CPU had called it directly.

        .section .bss.c64_kernal_config,"aw",@nobits
        .globl  c64_kernal_config
c64_kernal_config: .zero 1      ; the program's $01 bits 0-2

        .section .text.c64_kernal_irq,"ax",@progbits
        .globl  c64_kernal_irq
; At $0314: the KERNAL has pushed A, X, Y. 35 cycles on the way in (and 29 in the KERNAL
; before: measured 64 more than without), 29 on the way out.
c64_kernal_irq:
        lda     $01             ; 3
        pha                     ; 3
        and     #$f8            ; 2
        ora     c64_kernal_config ; 4
        sta     $01             ; 3
        lda     #mos16hi(.Lirq_back) ; 2  what the CPU pushes for an interrupt:
        pha                     ; 3  where to return to,
        lda     #mos16lo(.Lirq_back) ; 2
        pha                     ; 3
        lda     #$24            ; 2  and the status: interrupts off, no BRK
        pha                     ; 3
        jmp     ($fffe)         ; 5
.Lirq_back:
        pla                     ; 4
        sta     $01             ; 3
        pla                     ; 4
        tay                     ; 2
        pla                     ; 4
        tax                     ; 2
        pla                     ; 4
        rti                     ; 6

        .section .text.c64_kernal_nmi,"ax",@progbits
        .globl  c64_kernal_nmi
; At $0318: the KERNAL has pushed nothing. The same with the NMI. 38 cycles in (the
; KERNAL: 7, the CPU: 7), 17 out.
c64_kernal_nmi:
        pha                     ; 3
        lda     $01             ; 3
        pha                     ; 3
        and     #$f8            ; 2
        ora     c64_kernal_config ; 4
        sta     $01             ; 3
        lda     #mos16hi(.Lnmi_back) ; 2
        pha                     ; 3
        lda     #mos16lo(.Lnmi_back) ; 2
        pha                     ; 3
        lda     #$24            ; 2
        pha                     ; 3
        jmp     ($fffa)         ; 5
.Lnmi_back:
        pla                     ; 4
        sta     $01             ; 3
        pla                     ; 4
        rti                     ; 6

; RAMTAS clears $0002-$0101 and $0200-$03FF. $02-$8F belongs to the program (compiler
; registers, zero_page! variables): kept here.
        .section .bss.c64_kernal_ramtas,"aw",@nobits
.Lzero_page:    .zero $8e

        .section .text.c64_kernal_ramtas,"ax",@progbits
        .globl  c64_kernal_ramtas
; void c64_kernal_ramtas(void), with IRQs blocked. About 2.5 million cycles: it writes
; and reads every byte of memory twice.
c64_kernal_ramtas:
        ldx     #$8d            ; 2
1:      lda     $02,x           ; 4
        sta     .Lzero_page,x   ; 5
        dex                     ; 2
        cpx     #$ff            ; 2
        bne     1b              ; 3
        jsr     $ff87           ; 6
        ldx     #$8d            ; 2
2:      lda     .Lzero_page,x   ; 4
        sta     $02,x           ; 4
        dex                     ; 2
        cpx     #$ff            ; 2
        bne     2b              ; 3
        rts                     ; 6
