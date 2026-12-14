; c64-mem: programs start with small letters and capitals, as VideoLayout::START says.
;
; After clearing the variables (.init.200) and before mem::prepare (.init.300), which may
; switch the KERNAL off. The link script (under-kernal.ld) asks for it, so
; it is in every program. Before, it only came along with the abort of llvm-mos's C library.

        .section .init.250,"ax",@progbits

        .globl  c64_small_letters
c64_small_letters:
        lda     #14             ; CHR$(14): small letters and capitals
        jsr     $ffd2           ; CHROUT
