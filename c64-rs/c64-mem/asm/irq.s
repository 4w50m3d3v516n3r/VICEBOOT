; c64-mem: interrupt flag and the interrupt stubs used while the KERNAL is
; switched out. llvm-mos C calling convention: first 8-bit argument and
; 8-bit return value in A. Cycle counts: 6502, no page crossings.

        .section .text.c64_mem_irq_disable,"ax",@progbits
        .globl  c64_mem_irq_disable
; u8 c64_mem_irq_disable(void): returns the status register (I = bit 2)
; from before, then blocks IRQs.                                  15 cycles
c64_mem_irq_disable:
        php                     ; 3
        pla                     ; 4  A = P
        sei                     ; 2
        rts                     ; 6

        .section .text.c64_mem_irq_restore,"ax",@progbits
        .globl  c64_mem_irq_restore
; void c64_mem_irq_restore(u8 p): I flag as in p (from irq_disable).
c64_mem_irq_restore:
        and     #$04            ; 2
        bne     .Lkeep          ; 2/3
        cli                     ; 2
        rts                     ; 6
.Lkeep:
        sei                     ; 2
        rts                     ; 6

        .section .text.c64_mem_irq_stub,"ax",@progbits
        .globl  c64_mem_irq_stub
; IRQ handler while the KERNAL is out: acknowledge CIA 1 and the VIC,
; return. Touches only A (saved). 7 + 21 cycles with the CPU's entry.
c64_mem_irq_stub:
        pha                     ; 3
        lda     $dc0d           ; 4  reading the ICR acknowledges CIA 1
        lda     #$ff            ; 2
        sta     $d019           ; 4  acknowledge all VIC sources
        pla                     ; 4
        rti                     ; 6

        .section .text.c64_mem_nmi_stub,"ax",@progbits
        .globl  c64_mem_nmi_stub
; NMI handler while the KERNAL is out (RESTORE key, CIA 2): acknowledge
; CIA 2, return. Only reads, so it is harmless with I/O switched out too.
c64_mem_nmi_stub:
        pha                     ; 3
        lda     $dd0d           ; 4
        pla                     ; 4
        rti                     ; 6
