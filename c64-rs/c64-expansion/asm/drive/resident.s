; c64-expansion: the RAM disk's KERNAL drive, its resident part at $CE00-$CFFF (ADR 0083, addendum 2).
;
; Hooked into the KERNAL's vectors. A call for another device goes on to the routine that was there before; one for
; ours swaps the work area ($8800-$9FFF) in from the expansion, calls it, and swaps it out again: the program's bytes
; there are kept in the expansion meanwhile, and come back. Interrupts are off for that time, because the program's
; interrupt routine may be in the work area. The file name is copied here first: BASIC keeps its strings at the top
; of its memory, in the work area.
;
; The installer (drive.rs) fills in the device, the kind and where the work area is kept, and the old vectors. The
; signature tells it, and SDK programs, that the drive is here. Cycle counts: 6502, without page crossings.

        .set    fnlen, $b7              ; the KERNAL's variables
        .set    fa, $ba
        .set    fnadr, $bb
        .set    WORK, $8800
        .set    WORK_END, $a0           ; its last page + 1

        .section .data.resident,"aw",@progbits
        .globl  drv_resident
drv_resident:
        .ascii  "C64RSDRV"              ; $CE00
        .globl  r_device
r_device:
        .byte   12
        .globl  r_kind
r_kind:
        .byte   0                       ; 0 REU, 1 GeoRAM
; An REU's registers $DF02-$DF0A for the swap: C64 address $8800; the expansion's address (0, its page low, its page
; high: so r_swap+3 is also the GeoRAM's page of the work image); $1800 bytes; no interrupts; both addresses counting.
        .globl  r_swap
r_swap:
        .byte   $00, $88, 0, 0, 0, $00, $18, 0, 0
        .globl  r_old
r_old:
        .space  26                      ; the KERNAL's vectors $031A-$0333 as they were
r_zp:
        .space  2                       ; the program's $FB/$FC
r_a:
        .byte   0
r_x:
        .byte   0
r_y:
        .byte   0
r_c:
        .byte   0
r_page:
        .space  2
r_fnadr:
        .space  2                       ; the program's file name: where it was, its length
r_fnlen:
        .space  1
r_name:
        .space  32                      ; the copy of it

        .section .text.resident,"ax",@progbits

; ILOAD ($0330): A = 0 load, 1 verify; MEMUSS, FA, SA and the name are set.
        .globl  drv_load_hook
drv_load_hook:
        ldx     fa                      ; 3
        cpx     r_device                ; 4
        beq     .Lload                  ; 2/3
        jmp     (r_old+22)              ; 5  on to the KERNAL
.Lload:
        ldx     #0                      ; 2  the work area's LOAD
        beq     slow                    ; 3

; ISAVE ($0332): STAL/STAH the first address, EAL/EAH the one after the last; FA and the name are set.
        .globl  drv_save_hook
drv_save_hook:
        ldx     fa                      ; 3
        cpx     r_device                ; 4
        beq     .Lsave                  ; 2/3
        jmp     (r_old+24)              ; 5
.Lsave:
        ldx     #1                      ; 2

; slow: X = the work area's operation, A its argument. Gives A, X, Y and C as the operation left them; the I flag as
; before; the file name where it was. Two swaps of 6 KB: about 25,000 cycles with an REU, 330,000 with a GeoRAM.
slow:
        php                             ; 3
        sei                             ; 2
        pha                             ; 3
        stx     r_x                     ; 4
        lda     $fb                     ; 3
        sta     r_zp                    ; 4
        lda     $fc                     ; 3
        sta     r_zp+1                  ; 4
        lda     fnadr                   ; 3  the name into r_name (at most 32 bytes)
        sta     r_fnadr                 ; 4
        lda     fnadr+1                 ; 3
        sta     r_fnadr+1               ; 4
        ldy     fnlen                   ; 3
        sty     r_fnlen                 ; 4
        cpy     #33                     ; 2
        bcc     .Lname                  ; 2/3
        ldy     #32                     ; 2
        sty     fnlen                   ; 3
.Lname:
        dey                             ; 2
        bmi     .Lnamed                 ; 2/3
        lda     (fnadr),y               ; 5
        sta     r_name,y                ; 5
        jmp     .Lname                  ; 3 = 17 a byte
.Lnamed:
        lda     #mos16lo(r_name)        ; 2
        sta     fnadr                   ; 3
        lda     #mos16hi(r_name)        ; 2
        sta     fnadr+1                 ; 3
        jsr     swap                    ; 6
        pla                             ; 4
        ldx     r_x                     ; 4
        jsr     WORK                    ; 6  the work area's entry
        sta     r_a                     ; 4
        stx     r_x                     ; 4
        sty     r_y                     ; 4
        lda     #0                      ; 2
        rol     a                       ; 2  C
        sta     r_c                     ; 4
        jsr     swap                    ; 6
        lda     r_zp                    ; 4
        sta     $fb                     ; 3
        lda     r_zp+1                  ; 4
        sta     $fc                     ; 3
        lda     r_fnadr                 ; 4
        sta     fnadr                   ; 3
        lda     r_fnadr+1               ; 4
        sta     fnadr+1                 ; 3
        lda     r_fnlen                 ; 4
        sta     fnlen                   ; 3
        plp                             ; 4  I as before
        lda     r_c                     ; 4
        lsr     a                       ; 2  C as the operation gave it
        lda     r_a                     ; 4
        ldx     r_x                     ; 4
        ldy     r_y                     ; 4
        rts                             ; 6

; swap: exchanges $8800-$9FFF with the work image in the expansion. Changes A, X, Y.
swap:
        lda     r_kind                  ; 4
        bne     .Lgeo                   ; 2/3
        ldx     #8                      ; 2
.Lreg:
        lda     r_swap,x                ; 4
        sta     $df02,x                 ; 5
        dex                             ; 2
        bpl     .Lreg                   ; 3
        lda     #$92                    ; 2  execute now, swap
        sta     $df01                   ; 4  the REU swaps 6,144 bytes here, 2 cycles each
        rts                             ; 6
.Lgeo:
        lda     r_swap+3                ; 4  24 pages through the window, from the work image's first
        sta     r_page                  ; 4
        lda     r_swap+4                ; 4
        sta     r_page+1                ; 4
        lda     #mos16hi(WORK)          ; 2
        sta     .Lg_ram1+2              ; 4
        sta     .Lg_ram2+2              ; 4
.Lg_page:
        lda     r_page                  ; 4  $DFFE: the page in its block, $DFFF: the block (page >> 6)
        and     #63                     ; 2
        sta     $dffe                   ; 4
        lda     r_page+1                ; 4
        sta     r_a                     ; 4
        lda     r_page                  ; 4
        asl     a                       ; 2
        rol     r_a                     ; 6
        asl     a                       ; 2
        rol     r_a                     ; 6
        lda     r_a                     ; 4
        sta     $dfff                   ; 4
        ldy     #0                      ; 2
.Lg_byte:
        lda     $de00,y                 ; 4
        tax                             ; 2
.Lg_ram1:
        lda     $c000,y                 ; 4  patched: this page of the work area
        sta     $de00,y                 ; 5
        txa                             ; 2
.Lg_ram2:
        sta     $c000,y                 ; 5  patched
        iny                             ; 2
        bne     .Lg_byte                ; 3 = 27 a byte
        inc     r_page                  ; 6
        bne     .Lg_next                ; 2/3
        inc     r_page+1                ; 6
.Lg_next:
        inc     .Lg_ram1+2              ; 6
        inc     .Lg_ram2+2              ; 6
        lda     .Lg_ram1+2              ; 4
        cmp     #WORK_END               ; 2
        bne     .Lg_page                ; 2/3
        rts                             ; 6
