; c64-mem: moves what is in mem::under_kernal! to its place. Only linked into programs
; that use the macro (it refers to c64_mem_high_up).

        .include "imag.inc"     ; __rc* are in the zero page

; After the stack pointer is set (.init.100) and before the C runtime clears the
; variables (.init.200) and calls mem::prepare (.init.300). Nothing lies on the stack yet,
; so what is loaded may reach up to $CFFF. Writes reach the RAM under the KERNAL while its
; ROM is still there, and the KERNAL's interrupt goes on.
        .section .init.150,"ax",@progbits
        .globl  c64_mem_high_up
c64_mem_high_up:                ; 30 cycles, and c64_mem_copy: 16 per byte
        lda     #<__c64_high_start      ; 2
        sta     __rc2                   ; 3
        lda     #>__c64_high_start      ; 2
        sta     __rc3                   ; 3
        lda     #<__c64_high_load       ; 2
        sta     __rc4                   ; 3
        lda     #>__c64_high_load       ; 2
        sta     __rc5                   ; 3
        lda     #<__c64_high_size       ; 2
        ldx     #>__c64_high_size       ; 2
        jsr     c64_mem_copy            ; 6 = 30
