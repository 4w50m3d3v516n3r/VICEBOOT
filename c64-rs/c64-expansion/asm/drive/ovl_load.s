; c64-expansion: the RAM disk's KERNAL drive, the overlay for LOAD and SAVE (ADR 0083, addendum 2), with the
; directory's listing for LOAD"$" (listing.inc). The common part (drive.s) brings it in for each of them; it runs at
; drv_common_top, and the program's bytes there wait in the work image meanwhile, where slot_go finds them.
; Cycle counts: 6502, without page crossings.

        .include "drive.inc"

        .section .ovl.head,"ax",@progbits
        jmp     op_load                 ; 0
        jmp     op_save                 ; 1

        .section .ovl.text,"ax",@progbits
; Early ends of LOAD, near enough for its branches.
ld_missing:
        lda     #62                     ; 2  FILE NOT FOUND, for the error channel
        sta     d_error                 ; 4
        lda     #E_NOT_FOUND            ; 2
        sec                             ; 2
ld_early:
        rts                             ; 6

; LOAD: A = 0 load, 1 verify. The file's address unless SA = 0, then MEMUSS. Gives X/Y the address after the last
; byte, the status $40 (and $10 if a verify found a difference); C set and an error in A. `$` loads the directory
; (listing.s).
op_load:
        sta     verck                   ; 3
        sta     d_mode                  ; 4  0 load, 1 verify
        lda     #0                      ; 2
        sta     status                  ; 3
        sta     d_src                   ; 4
        jsr     get_name                ; 6
        bcs     ld_early                ; 2/3
        ldx     #t_searching-texts      ; 2
        jsr     print                   ; 6
        jsr     print_name              ; 6
        lda     d_name                  ; 4
        cmp     #'$'                    ; 2
        bne     .Lld_file               ; 2/3
        jsr     list_start              ; 6  the directory: its bytes from listing.s
        inc     d_src                   ; 6
        ldx     #2                      ; 2
.Lld_len:
        lda     d_total,x               ; 4
        sta     ch_len,x                ; 5
        dex                             ; 2
        bpl     .Lld_len                ; 3
        bmi     .Lld_found              ; 3
.Lld_file:
        jsr     find_finished           ; 6
        bcs     ld_missing              ; 2/3
.Lld_found:
        lda     #0                      ; 2
        sta     d_error                 ; 4
        lda     #mos16lo(d_hdr)         ; 2  its address, 2 bytes
        sta     rd_addr                 ; 4
        lda     #mos16hi(d_hdr)         ; 2
        sta     rd_addr+1               ; 4
        lda     #2                      ; 2
        sta     rd_count                ; 4
        lda     #0                      ; 2
        sta     rd_count+1              ; 4
        jsr     src_read                ; 6
        lda     rd_count                ; 4
        cmp     #2                      ; 2
        bne     ld_missing              ; 2/3
        lda     sa                      ; 3
        bne     .Lld_own                ; 2/3
        lda     memuss                  ; 3  SA 0: where the caller wants it
        sta     d_hdr                   ; 4
        lda     memuss+1                ; 3
        sta     d_hdr+1                 ; 4
.Lld_own:
        lda     d_hdr                   ; 4
        sta     d_at                    ; 4
        lda     d_hdr+1                 ; 4
        sta     d_at+1                  ; 4
        ldx     #t_loading-texts        ; 2
        lda     d_mode                  ; 4
        beq     .Lld_say                ; 2/3
        ldx     #t_verifying-texts      ; 2
.Lld_say:
        jsr     print                   ; 6
        lda     ch_len                  ; 4  the rest: the length - 2, at most up to $FFFF
        sec                             ; 2
        sbc     #2                      ; 2
        sta     d_left                  ; 4
        lda     ch_len+1                ; 4
        sbc     #0                      ; 2
        sta     d_left+1                ; 4
        lda     ch_len+2                ; 4
        sbc     #0                      ; 2
        bne     .Lld_memory             ; 2/3  64 KB or more
        lda     d_at                    ; 4  d_at + left past $10000?
        clc                             ; 2
        adc     d_left                  ; 4
        tax                             ; 2
        lda     d_at+1                  ; 4
        adc     d_left+1                ; 4
        bcc     .Lld_piece              ; 2/3
        bne     .Lld_memory             ; 2/3
        cpx     #0                      ; 2  exactly $10000 is fine
        bne     .Lld_memory             ; 2/3
.Lld_piece:
        lda     d_left                  ; 4
        ora     d_left+1                ; 4
        beq     .Lld_end                ; 2/3
        jsr     piece                   ; 6
        lda     d_where                 ; 4
        cmp     #2                      ; 2
        beq     .Lld_memory             ; 2/3  the drive's own page
        ldx     d_mode                  ; 4
        bne     .Lld_verify             ; 2/3
        cmp     #0                      ; 2
        bne     .Lld_slot               ; 2/3
        lda     d_at                    ; 4  plain memory: straight from the expansion
        sta     rd_addr                 ; 4
        lda     d_at+1                  ; 4
        sta     rd_addr+1               ; 4
        jsr     read_n                  ; 6
        jmp     .Lld_step               ; 3
.Lld_slot:
        jsr     read_bounce             ; 6  the work area: into the work image
        lda     #0                      ; 2
        ldx     #mos16lo(bounce)        ; 2
        ldy     #mos16hi(bounce)        ; 2
        jsr     slot_go                 ; 6
        jmp     .Lld_step               ; 3
.Lld_verify:
        jsr     read_bounce             ; 6
        jsr     compare                 ; 6
.Lld_step:
        jsr     step                    ; 6
        jmp     .Lld_piece              ; 3
.Lld_end:
        lda     status                  ; 3
        ora     #$40                    ; 2  the end, as from a drive
        sta     status                  ; 3
        ldx     d_at                    ; 4
        ldy     d_at+1                  ; 4
        stx     eal                     ; 3
        sty     eah                     ; 3
        clc                             ; 2
        rts                             ; 6
.Lld_memory:
        lda     #E_MEMORY               ; 2
        sec                             ; 2
        rts                             ; 6

sv_early:
        rts                             ; 6

; SAVE: from STAL/STAH up to EAL/EAH (not including it). As a 1541 does, a SAVE that goes wrong in the drive (the
; file exists, the disk is full) gives no error to the KERNAL: d_error has it for the error channel.
op_save:
        lda     #0                      ; 2
        sta     status                  ; 3
        sta     d_error                 ; 4
        lda     #2                      ; 2
        sta     d_mode                  ; 4
        jsr     get_name                ; 6
        bcs     sv_early                ; 2/3
        ldx     #t_saving-texts         ; 2
        jsr     print                   ; 6
        jsr     print_name              ; 6
        lda     d_replace               ; 4  `@`: the old file goes first
        beq     .Lsv_new                ; 2/3
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        bne     .Lsv_new                ; 2/3
        jsr     c64_rd_delete           ; 6
.Lsv_new:
        lda     #2                      ; 2  PRG
        sta     rd_type                 ; 4
        jsr     c64_rd_create           ; 6
        cmp     #0                      ; 2
        beq     .Lsv_made               ; 2/3
        jmp     .Lsv_failed             ; 3
.Lsv_made:
        lda     stal                    ; 3  the address first
        sta     d_hdr                   ; 4
        sta     d_at                    ; 4
        lda     stah                    ; 3
        sta     d_hdr+1                 ; 4
        sta     d_at+1                  ; 4
        lda     #mos16lo(d_hdr)         ; 2
        sta     rd_addr                 ; 4
        lda     #mos16hi(d_hdr)         ; 2
        sta     rd_addr+1               ; 4
        lda     #2                      ; 2
        sta     d_n                     ; 4
        lda     #0                      ; 2
        sta     d_n+1                   ; 4
        jsr     write_n                 ; 6
        bne     .Lsv_full               ; 2/3
        lda     eal                     ; 3  then EAL - STAL bytes (none if EAL isn't above STAL)
        sec                             ; 2
        sbc     stal                    ; 3
        sta     d_left                  ; 4
        lda     eah                     ; 3
        sbc     stah                    ; 3
        sta     d_left+1                ; 4
        bcs     .Lsv_piece              ; 2/3
        lda     #0                      ; 2
        sta     d_left                  ; 4
        sta     d_left+1                ; 4
.Lsv_piece:
        lda     d_left                  ; 4
        ora     d_left+1                ; 4
        beq     .Lsv_close              ; 2/3
        jsr     piece                   ; 6
        lda     d_where                 ; 4
        cmp     #1                      ; 2
        beq     .Lsv_slot               ; 2/3
        lda     d_at                    ; 4  plain memory (also the drive's own page: what is there)
        sta     rd_addr                 ; 4
        lda     d_at+1                  ; 4
        sta     rd_addr+1               ; 4
        jmp     .Lsv_write              ; 3
.Lsv_slot:
        lda     #1                      ; 2  the program's bytes are in the work image
        ldx     #mos16lo(bounce)        ; 2
        ldy     #mos16hi(bounce)        ; 2
        jsr     slot_go                 ; 6
        lda     #mos16lo(bounce)        ; 2
        sta     rd_addr                 ; 4
        lda     #mos16hi(bounce)        ; 2
        sta     rd_addr+1               ; 4
.Lsv_write:
        jsr     write_n                 ; 6
        bne     .Lsv_full               ; 2/3
        jsr     step                    ; 6
        jmp     .Lsv_piece              ; 3
.Lsv_close:
        jsr     c64_rd_close            ; 6
        clc                             ; 2
        rts                             ; 6
.Lsv_full:
        jsr     c64_rd_close            ; 6  nothing of it stays
        jsr     c64_rd_delete           ; 6
        lda     #3                      ; 2  ERR_FULL
.Lsv_failed:
        cmp     #2                      ; 2  ERR_EXISTS
        bne     .Lsv_72                 ; 2/3
        lda     #63                     ; 2  FILE EXISTS
        bne     .Lsv_error              ; 3
.Lsv_72:
        lda     #72                     ; 2  DISK FULL
.Lsv_error:
        sta     d_error                 ; 4
        clc                             ; 2
        rts                             ; 6

; piece: the next piece from d_at, at most d_left bytes, in d_n; d_where 0 plain memory, 1 the work area (in the work
; image), 2 the drive's resident part. Pieces in the work area, in the resident part, and all pieces of a verify are
; at most 32 bytes and inside a page (they go through a buffer); others reach up to $8800 or $CE00, or to the end.
piece:
        lda     d_at+1                  ; 4
        ldx     #$88                    ; 2
        cmp     #$88                    ; 2
        bcc     .Lpc_below              ; 2/3  up to $8800
        ldx     #1                      ; 2
        cmp     #mos16hi(drv_work_top)  ; 2
        bcc     .Lpc_where              ; 2/3  the work area
        ldx     #$ce                    ; 2
        cmp     #$ce                    ; 2
        bcc     .Lpc_below              ; 2/3  up to $CE00
        ldx     #2                      ; 2
        cmp     #$d0                    ; 2
        bcs     .Lpc_above              ; 2/3
.Lpc_where:
        stx     d_where                 ; 4
        jmp     .Lpc_small              ; 3
.Lpc_below:
        stx     d_n+1                   ; 4  the limit's page, for now
        ldx     #0                      ; 2
        stx     d_where                 ; 4
        ldx     d_mode                  ; 4
        cpx     #1                      ; 2
        beq     .Lpc_small              ; 2/3  a verify
        lda     #0                      ; 2  up to the limit
        sec                             ; 2
        sbc     d_at                    ; 4
        sta     d_n                     ; 4
        lda     d_n+1                   ; 4
        sbc     d_at+1                  ; 4
        sta     d_n+1                   ; 4
        lda     d_left                  ; 4  ... or less, if fewer are left
        cmp     d_n                     ; 4
        lda     d_left+1                ; 4
        sbc     d_n+1                   ; 4
        bcs     .Lpc_done               ; 2/3
.Lpc_left:
        lda     d_left                  ; 4
        sta     d_n                     ; 4
        lda     d_left+1                ; 4
        sta     d_n+1                   ; 4
.Lpc_done:
        rts                             ; 6
.Lpc_above:
        ldx     #0                      ; 2  $D000 on: all that is left (LOAD made sure it ends by $FFFF)
        stx     d_where                 ; 4
        ldx     d_mode                  ; 4
        cpx     #1                      ; 2
        bne     .Lpc_left               ; 2/3
.Lpc_small:
        lda     d_at                    ; 4  to the end of the page (0: 256) ...
        eor     #$ff                    ; 2
        clc                             ; 2
        adc     #1                      ; 2
        beq     .Lpc_32                 ; 2/3
        cmp     #32                     ; 2  ... at most 32 ...
        bcc     .Lpc_n                  ; 2/3
.Lpc_32:
        lda     #32                     ; 2
.Lpc_n:
        sta     d_n                     ; 4
        lda     #0                      ; 2
        sta     d_n+1                   ; 4
        lda     d_left+1                ; 4  ... and at most what is left
        bne     .Lpc_done               ; 2/3
        lda     d_left                  ; 4
        cmp     d_n                     ; 4
        bcs     .Lpc_done               ; 2/3
        sta     d_n                     ; 4
        rts                             ; 6

; step: d_at += d_n, d_left -= d_n.
step:
        lda     d_at                    ; 4
        clc                             ; 2
        adc     d_n                     ; 4
        sta     d_at                    ; 4
        lda     d_at+1                  ; 4
        adc     d_n+1                   ; 4
        sta     d_at+1                  ; 4
        lda     d_left                  ; 4
        sec                             ; 2
        sbc     d_n                     ; 4
        sta     d_left                  ; 4
        lda     d_left+1                ; 4
        sbc     d_n+1                   ; 4
        sta     d_left+1                ; 4
        rts                             ; 6

; read_bounce: d_n bytes of the file into bounce. read_n: into rd_addr. src_read: rd_count bytes into rd_addr, from
; the file, or from the directory's listing for LOAD"$" (listing.s).
read_bounce:
        lda     #mos16lo(bounce)        ; 2
        sta     rd_addr                 ; 4
        lda     #mos16hi(bounce)        ; 2
        sta     rd_addr+1               ; 4
read_n:
        lda     d_n                     ; 4
        sta     rd_count                ; 4
        lda     d_n+1                   ; 4
        sta     rd_count+1              ; 4
src_read:
        lda     d_src                   ; 4
        beq     .Lsr_file               ; 2/3
        jmp     dir_read                ; 3
.Lsr_file:
        jmp     c64_rd_read             ; 3

; write_n: d_n bytes from rd_addr into the file. A = 0 (and Z set) if all went in.
write_n:
        lda     d_n                     ; 4
        sta     rd_count                ; 4
        lda     d_n+1                   ; 4
        sta     rd_count+1              ; 4
        jsr     c64_rd_write            ; 6
        cmp     #0                      ; 2
        rts                             ; 6

; compare: the d_n bytes in bounce against the memory at d_at (for the work area: its copy in the work image).
; A difference sets $10 in the status, as the KERNAL's VERIFY does.
compare:
        lda     d_where                 ; 4
        beq     .Lcm_memory             ; 2/3
        lda     #1                      ; 2
        ldx     #mos16lo(bounce2)       ; 2
        ldy     #mos16hi(bounce2)       ; 2
        jsr     slot_go                 ; 6
        lda     #mos16lo(bounce2)       ; 2
        ldx     #mos16hi(bounce2)       ; 2
        bne     .Lcm_with               ; 3
.Lcm_memory:
        lda     d_at                    ; 4
        ldx     d_at+1                  ; 4
.Lcm_with:
        sta     .Lcm_other+1            ; 4
        stx     .Lcm_other+2            ; 4
        ldy     #0                      ; 2
.Lcm_byte:
        lda     bounce,y                ; 4
.Lcm_other:
        cmp     $ffff,y                 ; 4  patched
        bne     .Lcm_differs            ; 2/3
        iny                             ; 2
        cpy     d_n                     ; 4
        bne     .Lcm_byte               ; 3 = 19 a byte
        rts                             ; 6
.Lcm_differs:
        lda     status                  ; 3
        ora     #$10                    ; 2
        sta     status                  ; 3
        rts                             ; 6

; find_finished: the channel gets the file named rd_name. C set and E_NOT_FOUND if there is none, or it is unfinished.
find_finished:
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        bne     .Lff_not                ; 2/3
        lda     ch_kind                 ; 4
        bpl     .Lff_not                ; 2/3  bit 7 clear: unfinished
        clc                             ; 2
        rts                             ; 6
.Lff_not:
        lda     #E_NOT_FOUND            ; 2
        sec                             ; 2
        rts                             ; 6

; print: the text at texts + X, if the KERNAL prints messages (direct mode). print_name: the name from SETNAM.
print:
        bit     msgflg                  ; 3
        bpl     .Lpr_done               ; 2/3
.Lpr_char:
        lda     texts,x                 ; 4
        beq     .Lpr_done               ; 2/3
        jsr     chrout                  ; 6
        inx                             ; 2
        bne     .Lpr_char               ; 3
.Lpr_done:
        rts                             ; 6
print_name:
        bit     msgflg                  ; 3
        bpl     .Lpr_done               ; 2/3
        ldy     #0                      ; 2
.Lpn_char:
        cpy     d_flen                  ; 4
        beq     .Lpr_done               ; 2/3
        lda     d_name,y                ; 4
        jsr     chrout                  ; 6
        iny                             ; 2
        bne     .Lpn_char               ; 3
        rts                             ; 6

        .section .ovl.rodata,"a",@progbits
texts:
t_searching:
        .byte   13
        .ascii  "SEARCHING FOR "
        .byte   0
t_loading:
        .byte   13
        .ascii  "LOADING"
        .byte   0
t_verifying:
        .byte   13
        .ascii  "VERIFYING"
        .byte   0
t_saving:
        .byte   13
        .ascii  "SAVING "
        .byte   0

        .include "listing.inc"

        .section .ovl.bss,"aw",@nobits
d_mode:
        .space  1                       ; 0 load, 1 verify, 2 save
d_where:
        .space  1
d_src:
        .space  1                       ; LOAD: 0 from the file, 1 from the directory's listing
d_hdr:
        .space  2
d_left:
        .space  2
bounce2:
        .space  32

        .include "names.inc"
