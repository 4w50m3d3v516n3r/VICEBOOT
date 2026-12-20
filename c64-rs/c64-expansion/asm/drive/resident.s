; c64-expansion: the RAM disk's KERNAL drive, its resident part at $CE00-$CFFF (ADR 0083, addendum 2): what both kinds
; of expansion share. kind_reu.s or kind_geo.s follows it (the byte path and the swap); build.rs links each, and the
; installer (drive.rs) copies the one for the expansion it has.
;
; Hooked into the KERNAL's vectors. A call for another device goes on to the routine that was there before. For ours:
; - CHRIN, GETIN and CHROUT move one byte between the expansion and the program right here, without swapping, as
;   long as it is inside the block where the channel is (`h_off` not 0); the file's end is where `h_lim` says in the
;   last block;
; - CHKIN, CHKOUT and CLRCHN only choose and let go of channels, also right here;
; - OPEN, CLOSE, LOAD, SAVE, a byte at the start of a block, a byte that doesn't fit the channel's mode, and CLRCHN
;   after bytes to the command channel (its command), swap the work area ($8800 to drv_work_top) in from the
;   expansion, call it, and swap it out again: the program's bytes there wait in the expansion meanwhile. Interrupts
;   are off for that time, because the program's interrupt routine may be in the work area.
; The command channel, secondary address 15, is channel 4 for good: its page holds the status text (at its end, so that
; the read after the last byte comes round to 0 and gets it again, as from a 1541) or the command being written.
; CLALL isn't hooked: as with a 1541, the drive's files stay open (a file being written stays unfinished) until the
; same secondary address is opened again.
;
; The installer fills in the device, the swap's places, and the old vectors. The signature tells it, and SDK programs,
; that the drive is here. Cycle counts: 6502, without page crossings.

        .set    status, $90             ; the KERNAL's variables
        .set    ldtnd, $98
        .set    dfltn, $99
        .set    dflto, $9a
        .set    fa, $ba
        .set    lat, $0259
        .set    fat, $0263
        .set    sat, $026d
        .set    WORK, $8800

        .section .data.resident,"aw",@progbits
        .globl  drv_resident
drv_resident:
        .ascii  "C64RSDRV"              ; $CE00
        .globl  r_device
r_device:
        .byte   12
; The swap's values are the kind's (r_swap_reu, r_swap_geo), at the resident part's end.
; The KERNAL's vectors as they were, of those hooked: OPEN, CLOSE, CHKIN, CKOUT, CLRCHN, BASIN, BSOUT, GETIN, LOAD,
; SAVE (the installer copies them in this order: drv_hooks in drive.s).
        .globl  r_old
r_old:
        .space  20
        .set    OLD_OPEN, r_old+0
        .set    OLD_CLOSE, r_old+2
        .set    OLD_CHKIN, r_old+4
        .set    OLD_CKOUT, r_old+6
        .set    OLD_CLRCHN, r_old+8
        .set    OLD_BASIN, r_old+10
        .set    OLD_BSOUT, r_old+12
        .set    OLD_GETIN, r_old+14
        .set    OLD_LOAD, r_old+16
        .set    OLD_SAVE, r_old+18
        .globl  r_byte
r_byte:
        .byte   0                       ; the byte that CHRIN or CHROUT moves
; The open channels, 4 for files and the fifth for the command channel; the work area keeps the rest of each (the
; core's 17 bytes) and fills these in.
        .globl  r_in, r_out, h_mode, h_sa, h_off, h_plo, h_phi, h_lim
r_in:
        .byte   $ff                     ; the channel of CHKIN, $FF: none
r_out:
        .byte   $ff                     ; of CHKOUT
h_mode:
        .byte   0, 0, 0, 0, 0           ; $80 reading, $40 writing; | $20 h_plo/h_phi are valid (for the work area),
                                        ; | $10 the file's last block (h_lim counts)
h_sa:
        .byte   $ff, $ff, $ff, $ff, 15  ; its secondary address 0-14, $FF when free; 15 for good
h_off:
        .byte   0, 0, 0, 0, 0           ; where the next byte is in the block; 0: at a block's start, the work area's job
h_plo:
        .byte   0, 0, 0, 0, 0           ; the block: REU its page's low byte, GeoRAM the value for $DFFE
h_phi:
        .byte   0, 0, 0, 0, 0           ;            REU its page's high byte, GeoRAM the value for $DFFF
h_lim:
        .byte   0, 0, 0, 0, 0           ; reading: where the file ends in its last block (0: at the block's end); 0 in
                                        ; the others

        .section .text.resident,"ax",@progbits

; IOPEN ($031A): LA, FA, SA and the name are set. ILOAD ($0330): A = 0 load, 1 verify; MEMUSS, FA, SA and the name.
; ISAVE ($0332): STAL/STAH the first address, EAL/EAH the one after the last; FA and the name. For ours, the work
; area's operation X (2, 0, 1); the KERNAL has kept X and Y where it needs them.
        .globl  drv_open_hook, drv_load_hook, drv_save_hook
drv_open_hook:
        ldx     #2                      ; 2
        .byte   $2c                     ; 4  bit abs: skips the next two bytes
drv_load_hook:
        ldx     #0                      ; 2
        .byte   $2c                     ; 4
drv_save_hook:
        ldx     #1                      ; 2
        ldy     fa                      ; 3
        cpy     r_device                ; 4
        beq     slow                    ; 2/3
        cpx     #1                      ; 2  not ours: on to the routine that was there
        beq     .Lold_save              ; 2/3
        bcs     .Lold_open              ; 2/3
        jmp     (OLD_LOAD)              ; 5
.Lold_save:
        jmp     (OLD_SAVE)              ; 5
.Lold_open:
        jmp     (OLD_OPEN)              ; 5

; slow: X = the work area's operation, A its argument. Gives A, X, Y as the operation left them, and the flags as they
; were with the operation's C: the work area puts it into the flags this pushes first (dispatch in drive.s). Two swaps:
; with an REU 2 cycles a byte, with a GeoRAM 30 (kind_*.s).
slow:
        php                             ; 3  the caller's flags: 3 above the stack pointer in the work area
        sei                             ; 2
        pha                             ; 3
        txa                             ; 2
        pha                             ; 3
        jsr     swap                    ; 6
        pla                             ; 4
        tax                             ; 2
        pla                             ; 4
        jsr     WORK                    ; 6  the work area's entry
        pha                             ; 3
        txa                             ; 2
        pha                             ; 3
        tya                             ; 2
        pha                             ; 3
        jsr     swap                    ; 6
        pla                             ; 4
        tay                             ; 2
        pla                             ; 4
        tax                             ; 2
        pla                             ; 4
        plp                             ; 4  I as before, C from the operation
        rts                             ; 6

; ICLOSE ($031C): A = the logical file.
        .globl  drv_close_hook
drv_close_hook:
        pha                             ; 3
        jsr     lookup                  ; 6
        beq     .Lclose                 ; 2/3
        pla                             ; 4
        jmp     (OLD_CLOSE)             ; 5
.Lclose:
        pla                             ; 4
        ldx     #3                      ; 2
        bne     slow                    ; 3

; lookup: A = a logical file. Z set if it is open on our device (X its place in the KERNAL's tables), clear if not.
lookup:
        ldx     ldtnd                   ; 3
.Llk:
        dex                             ; 2
        bmi     .Llk_no                 ; 2/3  Z clear
        cmp     lat,x                   ; 4
        bne     .Llk                    ; 2/3
        lda     fat,x                   ; 4
        cmp     r_device                ; 4
.Llk_no:
        rts                             ; 6

; ICHKIN ($031E), ICKOUT ($0320): X = the logical file. Ours: its channel (by the secondary address) for CHRIN or
; CHROUT, and the status 0, as the KERNAL's CHKIN does.
        .globl  drv_chkin_hook, drv_ckout_hook
drv_chkin_hook:
        ldy     #0                      ; 2  input
        .byte   $2c                     ; 4  bit abs: skips the next two bytes
drv_ckout_hook:
        ldy     #1                      ; 2  output
        txa                             ; 2
        pha                             ; 3
        jsr     lookup                  ; 6
        bne     .Lch_old                ; 2/3
        pla                             ; 4
        lda     sat,x                   ; 4
        and     #$0f                    ; 2
        ldx     #4                      ; 2
.Lch_find:
        cmp     h_sa,x                  ; 4
        beq     .Lch_found              ; 2/3
        dex                             ; 2
        bpl     .Lch_find               ; 2/3  X = $FF: no channel (reading gives the end at once)
.Lch_found:
        txa                             ; 2
        sta     r_in,y                  ; 5
        lda     r_device                ; 4
        sta     dfltn,y                 ; 5
        lda     #0                      ; 2
        sta     status                  ; 3
        clc                             ; 2
        rts                             ; 6
.Lch_old:
        pla                             ; 4
        tax                             ; 2
        tya                             ; 2
        bne     .Lch_out                ; 2/3
        jmp     (OLD_CHKIN)             ; 5
.Lch_out:
        jmp     (OLD_CKOUT)             ; 5

; ICLRCH ($0322): our device is let go here; the KERNAL's CLRCHN then needn't send it UNTALK or UNLISTEN.
        .globl  drv_clrchn_hook
drv_clrchn_hook:
        lda     r_out                   ; 4
        cmp     #4                      ; 2
        bne     .Lcc_out                ; 2/3
        ldx     #6                      ; 2  after CHKOUT to the command channel: its command, as a 1541 at UNLISTEN
        jsr     slow                    ; 6  (the work area lets go of r_out)
.Lcc_out:
        lda     r_device                ; 4
        cmp     dflto                   ; 3
        bne     .Lcc_in                 ; 2/3
        ldx     #3                      ; 2  the screen
        stx     dflto                   ; 3
.Lcc_in:
        cmp     dfltn                   ; 3
        bne     .Lcc_old                ; 2/3
        ldx     #0                      ; 2  the keyboard
        stx     dfltn                   ; 3
.Lcc_old:
        jmp     (OLD_CLRCHN)            ; 5

; IGETIN ($032A), IBASIN ($0324): from our device the same, one byte of the file. Gives the byte in A (with N and Z
; set by it), C clear; X and Y as they were. As the KERNAL's: 13 while the status isn't 0. The status gets $40 with
; the last byte; a read after it (once CHKIN has set the status to 0 again) gives 13 and $42.
        .globl  drv_getin_hook, drv_basin_hook
drv_getin_hook:
        lda     dfltn                   ; 3
        cmp     r_device                ; 4
        beq     read                    ; 2/3
        jmp     (OLD_GETIN)             ; 5
drv_basin_hook:
        lda     dfltn                   ; 3
        cmp     r_device                ; 4
        beq     read                    ; 2/3
        jmp     (OLD_BASIN)             ; 5
read:
        txa                             ; 2
        pha                             ; 3
        tya                             ; 2
        pha                             ; 3
        lda     #13                     ; 2
        sta     r_byte                  ; 4
        lda     status                  ; 3
        bne     done                    ; 2/3
        ldx     r_in                    ; 4
        bmi     .Lrd_end                ; 2/3
        lda     h_mode,x                ; 4
        bpl     .Lrd_slow               ; 2/3  not reading: the work area says what that means
        lda     h_off,x                 ; 4
        beq     .Lrd_slow               ; 2/3  a block's first byte
        cmp     h_lim,x                 ; 4
        beq     .Lrd_end                ; 2/3  past the last byte
        jsr     byte_read               ; 6
        sta     r_byte                  ; 4
        inc     h_off,x                 ; 7
        lda     h_off,x                 ; 4
        cmp     h_lim,x                 ; 4
        bne     done                    ; 2/3
        lda     h_mode,x                ; 4  at the limit of the last block: that was the last byte
        and     #$10                    ; 2
        beq     done                    ; 2/3
        lda     #$40                    ; 2
        bne     .Lrd_status             ; 3
.Lrd_end:
        lda     #$42                    ; 2  the end, and nothing came
.Lrd_status:
        ora     status                  ; 3
        sta     status                  ; 3
        bne     done                    ; 3
.Lrd_slow:
        ldx     #4                      ; 2
        jsr     slow                    ; 6
        sta     r_byte                  ; 4
done:
        pla                             ; 4
        tay                             ; 2
        pla                             ; 4
        tax                             ; 2
        lda     r_byte                  ; 4
        clc                             ; 2
        rts                             ; 6

; IBSOUT ($0326): A = a byte for our device's file; A, X and Y stay, C clear.
        .globl  drv_bsout_hook
drv_bsout_hook:
        pha                             ; 3
        lda     dflto                   ; 3
        cmp     r_device                ; 4
        beq     .Lwr                    ; 2/3
        pla                             ; 4
        jmp     (OLD_BSOUT)             ; 5
.Lwr:
        pla                             ; 4
        sta     r_byte                  ; 4
        txa                             ; 2
        pha                             ; 3
        tya                             ; 2
        pha                             ; 3
        ldx     r_out                   ; 4
        bmi     done                    ; 2/3
        lda     h_mode,x                ; 4
        asl     a                       ; 2  bit 6: writing
        bpl     .Lwr_slow               ; 2/3  not: the work area says what that means
        lda     h_off,x                 ; 4
        beq     .Lwr_slow               ; 2/3  a block's first byte
        jsr     byte_write              ; 6
        inc     h_off,x                 ; 7
        jmp     done                    ; 3
.Lwr_slow:
        lda     r_byte                  ; 4
        ldx     #5                      ; 2
        jsr     slow                    ; 6
        bcc     done                    ; 3  the work area's byte operations give C clear
