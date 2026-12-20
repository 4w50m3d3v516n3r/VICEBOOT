; c64-expansion: the RAM disk's KERNAL drive, the resident part's code for an REU (after resident.s, ADR 0083 addendum 2).

        .section .text.resident_kind,"ax",@progbits

; byte_read: X = a channel; A = the byte at its block and offset. byte_write: r_byte to there. X stays; Y changes.
; One REU transfer of one byte: 46 cycles with the call.
        .globl  byte_read, byte_write
byte_read:
        ldy     #$91                    ; 2  execute now, from the REU
        bne     reu_byte                ; 3
byte_write:
        ldy     #$90                    ; 2  execute now, into the REU
reu_byte:
        lda     #mos16lo(r_byte)        ; 2
        sta     $df02                   ; 4
        lda     #mos16hi(r_byte)        ; 2
        sta     $df03                   ; 4
        lda     h_off,x                 ; 4
        sta     $df04                   ; 4
        lda     h_plo,x                 ; 4
        sta     $df05                   ; 4
        lda     h_phi,x                 ; 4
        sta     $df06                   ; 4
        lda     #1                      ; 2
        sta     $df07                   ; 4
        lda     #0                      ; 2
        sta     $df08                   ; 4
        sta     $df0a                   ; 4  both addresses counting
        sty     $df01                   ; 4  one cycle for the byte
        lda     r_byte                  ; 4
        rts                             ; 6

; swap: exchanges the work area with the work image in the expansion, 2 cycles a byte. Changes A and X.
        .globl  swap
swap:
        ldx     #8                      ; 2
.Lreg:
        lda     r_swap_reu,x            ; 4
        sta     $df02,x                 ; 5
        dex                             ; 2
        bpl     .Lreg                   ; 3
        lda     #$92                    ; 2  execute now, swap
        sta     $df01                   ; 4
        rts                             ; 6

; The REU's registers $DF02-$DF0A for the swap: C64 address $8800; the expansion's address (0, the work image's first
; page low, high: the installer); the length (drv_work_top - $8800: the installer); no interrupts; both counting.
        .section .data.resident_kind,"aw",@progbits
        .globl  r_swap_reu
r_swap_reu:
        .byte   $00, $88, 0, 0, 0, $00, $18, 0, 0
