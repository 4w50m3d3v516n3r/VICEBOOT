; c64-expansion: the RAM disk's KERNAL drive, its work area from $8800 to drv_work_top (ADR 0083, addendum 2).
;
; The resident part (resident.s) swaps this in for each operation and calls $8800 with X = the operation and A its
; argument; the operation gives A, X, Y and C as the KERNAL's routine would. The RAM disk's core (ramdisk.s) is linked
; in here too; its control block, c64_rd, keeps the disk (filled in by the installer) from one call to the next, and
; so do the open files' channels: the work area goes back into the expansion with everything in it.
;
; The resident part keeps the hot part of each open file (h_*: where the next byte is, how many are left) and moves
; the bytes inside a block itself; a byte at a block's start comes here (op_read1, op_write1), where `sync` gives the
; core's channel what the resident part did, the core moves the byte (and finds or adds the next block), and `refresh`
; gives the resident part the new block.
;
; While this runs, the program's own bytes up to drv_work_top are in the expansion, in the work image's place: a LOAD
; into them, a SAVE of them, or a file name there goes there, through a buffer of 32 bytes. $CE00-$CFFF is the drive
; itself: a LOAD that would overwrite it stops with ?OUT OF MEMORY.
;
; Cycle counts: 6502, without page crossings.

        .include "imag.inc"

        .set    status, $90             ; the KERNAL's variables
        .set    verck, $93
        .set    msgflg, $9d
        .set    eal, $ae
        .set    eah, $af
        .set    ldtnd, $98
        .set    fnlen, $b7
        .set    la, $b8
        .set    sa, $b9
        .set    fa, $ba
        .set    fnadr, $bb
        .set    stal, $c1
        .set    stah, $c2
        .set    memuss, $c3
        .set    lat, $0259
        .set    fat, $0263
        .set    sat, $026d
        .set    chrout, $ffd2

        .set    rd_base,    c64_rd+0    ; the core's control block (ramdisk.s)
        .set    rd_kind,    c64_rd+6
        .set    rd_ch,      c64_rd+8
        .set    rd_addr,    c64_rd+10
        .set    rd_count,   c64_rd+12
        .set    rd_name,    c64_rd+14
        .set    rd_nlen,    c64_rd+30
        .set    rd_type,    c64_rd+31
        .set    x_page,     c64_rd+32
        .set    x_off,      c64_rd+34
        .set    x_len,      c64_rd+35
        .set    x_addr,     c64_rd+36
        .set    x_op,       c64_rd+38

        .set    C_KIND,     3           ; a channel's fields (ramdisk.s, c_*)
        .set    C_BLOCK,    6
        .set    C_INDEX,    8
        .set    C_LEN,      10
        .set    C_AT,       13
        .set    ch_kind,    drv_chan+C_KIND
        .set    ch_len,     drv_chan+C_LEN

        .set    E_NOT_FOUND, 4          ; the KERNAL's errors
        .set    E_NO_NAME, 8
        .set    E_MEMORY, 16            ; BASIC's ?OUT OF MEMORY

; ---- what the installer reads and fills in ------------------------------------------------------------------------

        .section .text.drive_head,"ax",@progbits
        .globl  drv_entry
drv_entry:
        jmp     dispatch                ; $8800
; The KERNAL's vectors $031A-$0333, one word each: the hook, or 0 where the KERNAL's own routine stays.
        .globl  drv_hooks
drv_hooks:
; The resident part keeps the old ones of those hooked, in this order (r_old in resident.s).
        .word   drv_open_hook, drv_close_hook, drv_chkin_hook, drv_ckout_hook, drv_clrchn_hook
        .word   drv_basin_hook, drv_bsout_hook, 0, drv_getin_hook, 0, 0
        .word   drv_load_hook, drv_save_hook
; The work image's first page in the expansion.
        .globl  drv_slot
drv_slot:
        .word   0

; ---- the operations -------------------------------------------------------------------------------------------------

        .section .text.drive,"ax",@progbits
dispatch:
        sta     d_arg                   ; 4
        stx     d_op                    ; 4
        lda     $fb                     ; 3  the core's pointer: the program's bytes there come back
        sta     d_zp                    ; 4
        lda     $fc                     ; 3
        sta     d_zp+1                  ; 4
        lda     #mos16lo(drv_chan)      ; 2  LOAD and SAVE work on a channel of their own
        sta     rd_ch                   ; 4
        lda     #mos16hi(drv_chan)      ; 2
        sta     rd_ch+1                 ; 4
        cpx     #3                      ; 2
        bcs     .Ldp_go                 ; 2/3
        jsr     copy_name               ; 6  LOAD, SAVE and OPEN read the name
.Ldp_go:
        ldx     d_op                    ; 4
        lda     ops_lo,x                ; 4
        sta     d_jump                  ; 4
        lda     ops_hi,x                ; 4
        sta     d_jump+1                ; 4
        lda     d_arg                   ; 4
        jsr     .Ldp_call               ; 6
        sta     d_arg                   ; 4  A, X and Y stay as the operation gave them
        stx     d_x                     ; 4
        php                             ; 3  its C goes into the flags that the resident part's `slow` pushed first,
        pla                             ; 4  which it gives the caller: above our return address
        and     #1                      ; 2
        sta     d_y                     ; 4
        tsx                             ; 2
        lda     $0103,x                 ; 4
        and     #$fe                    ; 2
        ora     d_y                     ; 4
        sta     $0103,x                 ; 5
        lda     d_zp                    ; 4
        sta     $fb                     ; 3
        lda     d_zp+1                  ; 4
        sta     $fc                     ; 3
        ldx     d_x                     ; 4
        lda     d_arg                   ; 4
        rts                             ; 6
.Ldp_call:
        jmp     (d_jump)                ; 5

; The operations, by the number in X: 0 LOAD, 1 SAVE, 2 OPEN, 3 CLOSE, 4 a byte for CHRIN, 5 a byte from CHROUT.
ops_lo:
        .byte   op_load@mos16lo, op_save@mos16lo, op_open@mos16lo, op_close@mos16lo
        .byte   op_read1@mos16lo, op_write1@mos16lo
ops_hi:
        .byte   op_load@mos16hi, op_save@mos16hi, op_open@mos16hi, op_close@mos16hi
        .byte   op_read1@mos16hi, op_write1@mos16hi

; Early ends of LOAD, near enough for its branches.
ld_missing:
        lda     #E_NOT_FOUND            ; 2
        sec                             ; 2
ld_early:
        rts                             ; 6

; LOAD: A = 0 load, 1 verify. The file's address unless SA = 0, then MEMUSS. Gives X/Y the address after the last
; byte, the status $40 (and $10 if a verify found a difference); C set and an error in A.
op_load:
        sta     verck                   ; 3
        sta     d_mode                  ; 4  0 load, 1 verify
        lda     #0                      ; 2
        sta     status                  ; 3
        jsr     get_name                ; 6
        bcs     ld_early                ; 2/3
        ldx     #t_searching-texts      ; 2
        jsr     print                   ; 6
        jsr     print_name              ; 6
        jsr     find_finished           ; 6
        bcs     ld_early                ; 2/3
        lda     #mos16lo(d_hdr)         ; 2  its address, 2 bytes
        sta     rd_addr                 ; 4
        lda     #mos16hi(d_hdr)         ; 2
        sta     rd_addr+1               ; 4
        lda     #2                      ; 2
        sta     rd_count                ; 4
        lda     #0                      ; 2
        sta     rd_count+1              ; 4
        jsr     c64_rd_read             ; 6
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

; ---- files: OPEN, CLOSE, and the bytes at a block's start -------------------------------------------------------

; OPEN: the KERNAL's checks and its table, as its own OPEN does them (C set and its error in A: 6 for file 0, 2 FILE
; OPEN, 1 TOO MANY FILES); then, with a secondary address and a name, a channel: SA 0 reads a program, SA 1 writes one,
; SA 2 to 14 read, write or append a file as the name says (`,S` `,P` `,U`; `,R` `,W` `,A` `,M`), as a 1541 does. What
; goes wrong in the drive goes to d_error for the error channel, and the KERNAL hears nothing of it: 62 FILE NOT FOUND,
; 60 WRITE FILE OPEN (unfinished; `,M` reads it anyway), 64 FILE TYPE MISMATCH, 63 FILE EXISTS (`@` in front replaces
; it: the old file goes first), 72 DISK FULL, 70 NO CHANNEL (more than 4 files), 33 for a `*` in a name to write, 34
; for no name.
op_open:
        ldx     la                      ; 3
        bne     .Lop_la                 ; 2/3
        lda     #6                      ; 2  NOT INPUT FILE: file 0 is the KERNAL's
        sec                             ; 2
        rts                             ; 6
.Lop_la:
        txa                             ; 2
        ldx     ldtnd                   ; 3
.Lop_look:
        dex                             ; 2
        bmi     .Lop_new                ; 2/3
        cmp     lat,x                   ; 4
        bne     .Lop_look               ; 2/3
        lda     #2                      ; 2  FILE OPEN
        sec                             ; 2
        rts                             ; 6
.Lop_new:
        ldx     ldtnd                   ; 3
        cpx     #10                     ; 2
        bcc     .Lop_room               ; 2/3
        lda     #1                      ; 2  TOO MANY FILES
        sec                             ; 2
        rts                             ; 6
.Lop_room:
        inc     ldtnd                   ; 5
        lda     la                      ; 3
        sta     lat,x                   ; 5
        lda     sa                      ; 3
        ora     #$60                    ; 2  as the KERNAL keeps it
        sta     sa                      ; 3
        sta     sat,x                   ; 5
        lda     fa                      ; 3
        sta     fat,x                   ; 5
        lda     sa                      ; 3  no secondary address or no name: nothing for the drive
        bmi     .Lop_done               ; 2/3
        lda     d_flen                  ; 4
        beq     .Lop_done               ; 2/3
        lda     sa                      ; 3
        and     #$0f                    ; 2
        sta     d_sa                    ; 4
        cmp     #15                     ; 2
        beq     .Lop_done               ; 2/3  the command channel: not yet (R2c)
        jsr     open_file               ; 6
        sta     d_error                 ; 4
.Lop_done:
        clc                             ; 2
        rts                             ; 6

; open_file: a channel for secondary address d_sa and the name. A = 0, or the error channel's number.
open_file:
        jsr     hot_by_sa               ; 6  a file open with this address is closed first
        bmi     .Lof_free               ; 2/3
        txa                             ; 2
        jsr     close_hot               ; 6
.Lof_free:
        lda     #$ff                    ; 2  a free channel
        jsr     hot_by_sa               ; 6
        bpl     .Lof_chan               ; 2/3
        lda     #70                     ; 2  NO CHANNEL
        rts                             ; 6
.Lof_chan:
        txa                             ; 2
        jsr     use_chan                ; 6
        jsr     get_name                ; 6
        bcc     .Lof_named              ; 2/3
        lda     #34                     ; 2  SYNTAX ERROR: no name
        rts                             ; 6
.Lof_named:
        jsr     mode_type               ; 6
        lda     d_omode                 ; 4
        cmp     #1                      ; 2
        bne     open_read               ; 2/3
        jmp     open_write              ; 3

; open_read: the file named, for reading (R, M) or for writing on at its end (A).
open_read:
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        beq     .Lor_found              ; 2/3
        lda     #62                     ; 2  FILE NOT FOUND
        rts                             ; 6
.Lor_found:
        ldx     d_cx                    ; 4
        lda     d_chans+C_KIND,x        ; 4
        and     #$7f                    ; 2
        ldy     d_otype                 ; 4
        bmi     .Lor_any                ; 2/3  no type asked for
        cmp     d_otype                 ; 4
        beq     .Lor_any                ; 2/3
        lda     #64                     ; 2  FILE TYPE MISMATCH
        rts                             ; 6
.Lor_any:
        lda     d_chans+C_KIND,x        ; 4
        bmi     .Lor_finished           ; 2/3
        lda     d_omode                 ; 4
        cmp     #3                      ; 2  `,M`: unfinished too
        beq     .Lor_finished           ; 2/3
        lda     #60                     ; 2  WRITE FILE OPEN
        rts                             ; 6
.Lor_finished:
        lda     d_omode                 ; 4
        cmp     #2                      ; 2  `,A`: writing on at its end
        bne     .Lor_read               ; 2/3
        lda     d_chans+C_LEN,x         ; 4
        sta     d_chans+C_AT,x          ; 5
        lda     d_chans+C_LEN+1,x       ; 4
        sta     d_chans+C_AT+1,x        ; 5
        lda     d_chans+C_LEN+2,x       ; 4
        sta     d_chans+C_AT+2,x        ; 5
        lda     #$40                    ; 2
        bne     set_hot                 ; 3
.Lor_read:
        lda     #$80                    ; 2
        bne     set_hot                 ; 3

; open_write: a new file of the name, of the type asked for (SEQ if none); `@` in front replaces one of that type.
open_write:
        lda     rd_nlen                 ; 4
        bpl     .Low_name               ; 2/3
        lda     #33                     ; 2  SYNTAX ERROR: a pattern
        rts                             ; 6
.Low_name:
        lda     d_otype                 ; 4
        bpl     .Low_typed              ; 2/3
        lda     #1                      ; 2  SEQ, unless the name says otherwise
.Low_typed:
        cmp     #1                      ; 2  SEQ, PRG, USR: the RAM disk has no others
        bcc     .Low_mismatch           ; 2/3
        cmp     #4                      ; 2
        bcs     .Low_mismatch           ; 2/3
        sta     rd_type                 ; 4
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        bne     .Low_create             ; 2/3
        lda     d_replace               ; 4
        bne     .Low_replace            ; 2/3
        lda     #63                     ; 2  FILE EXISTS
        rts                             ; 6
.Low_replace:
        ldx     d_cx                    ; 4
        lda     d_chans+C_KIND,x        ; 4
        and     #$7f                    ; 2
        cmp     rd_type                 ; 4
        bne     .Low_mismatch           ; 2/3
        jsr     c64_rd_delete           ; 6
.Low_create:
        jsr     c64_rd_create           ; 6
        cmp     #0                      ; 2
        beq     .Low_made               ; 2/3
        lda     #72                     ; 2  DISK FULL: the directory had no room
        rts                             ; 6
.Low_mismatch:
        lda     #64                     ; 2  FILE TYPE MISMATCH
        rts                             ; 6
.Low_made:
        lda     #$40                    ; 2

; set_hot: A = $80 reading or $40 writing: the resident part's channel d_h for the file; its first byte comes here.
; A = 0.
set_hot:
        ldx     d_h                     ; 4
        sta     h_mode,x                ; 5
        lda     d_sa                    ; 4
        sta     h_sa,x                  ; 5
        lda     #0                      ; 2
        sta     h_off,x                 ; 5
        rts                             ; 6

; mode_type: d_omode (0 R, 1 W, 2 A, 3 M) and d_otype (1 SEQ, 2 PRG, 3 USR, 0 and 4 the 1541's DEL and REL; $FF: none)
; from what follows commas in the name; SA 0 and 1 are reading and writing a program whatever it says.
mode_type:
        lda     #0                      ; 2
        sta     d_omode                 ; 4
        lda     #$ff                    ; 2
        sta     d_otype                 ; 4
        ldy     d_rest                  ; 4
.Lmt_char:
        cpy     d_flen                  ; 4
        bcs     .Lmt_sa                 ; 2/3
        lda     d_name,y                ; 4
        iny                             ; 2
        cmp     #','                    ; 2
        bne     .Lmt_char               ; 2/3
        cpy     d_flen                  ; 4
        bcs     .Lmt_sa                 ; 2/3
        lda     d_name,y                ; 4
        ldx     #3                      ; 2
.Lmt_mode:
        cmp     modes,x                 ; 4
        beq     .Lmt_is_mode            ; 2/3
        dex                             ; 2
        bpl     .Lmt_mode               ; 2/3
        ldx     #4                      ; 2
.Lmt_type:
        cmp     types,x                 ; 4
        beq     .Lmt_is_type            ; 2/3
        dex                             ; 2
        bpl     .Lmt_type               ; 2/3
        bmi     .Lmt_char               ; 3
.Lmt_is_mode:
        stx     d_omode                 ; 4
        jmp     .Lmt_char               ; 3
.Lmt_is_type:
        stx     d_otype                 ; 4
        jmp     .Lmt_char               ; 3
.Lmt_sa:
        lda     d_sa                    ; 4
        cmp     #2                      ; 2
        bcs     .Lmt_done               ; 2/3
        sta     d_omode                 ; 4
        lda     d_otype                 ; 4
        bpl     .Lmt_done               ; 2/3
        lda     #2                      ; 2  PRG
        sta     d_otype                 ; 4
.Lmt_done:
        rts                             ; 6

; CLOSE: A = a logical file of ours. Its channel is finished (a written file gets its length) and freed, and the
; KERNAL's table loses it, as the KERNAL's own CLOSE does.
op_close:
        ldx     ldtnd                   ; 3
.Lcl_look:
        dex                             ; 2
        bmi     .Lcl_done               ; 2/3
        cmp     lat,x                   ; 4
        bne     .Lcl_look               ; 2/3
        stx     d_t                     ; 4
        lda     sat,x                   ; 4
        bmi     .Lcl_table              ; 2/3  no secondary address
        and     #$0f                    ; 2
        jsr     hot_by_sa               ; 6
        bmi     .Lcl_table              ; 2/3
        txa                             ; 2
        jsr     close_hot               ; 6
.Lcl_table:
        ldx     d_t                     ; 4  the last entry into its place
        dec     ldtnd                   ; 5
        cpx     ldtnd                   ; 3
        beq     .Lcl_done               ; 2/3
        ldy     ldtnd                   ; 3
        lda     lat,y                   ; 4
        sta     lat,x                   ; 5
        lda     fat,y                   ; 4
        sta     fat,x                   ; 5
        lda     sat,y                   ; 4
        sta     sat,x                   ; 5
.Lcl_done:
        clc                             ; 2
        rts                             ; 6

; A byte for CHRIN at a block's start: the core reads it (and finds the block). The status as in the resident part.
op_read1:
        lda     r_in                    ; 4
        jsr     use_chan                ; 6
        jsr     sync                    ; 6
        jsr     one_byte                ; 6
        jsr     c64_rd_read             ; 6
        lda     rd_count                ; 4
        beq     .Lr1_end                ; 2/3
        jsr     refresh                 ; 6
        ldx     d_cx                    ; 4  at the end now?
        lda     d_chans+C_AT,x          ; 4
        cmp     d_chans+C_LEN,x         ; 4
        bne     .Lr1_byte               ; 2/3
        lda     d_chans+C_AT+1,x        ; 4
        cmp     d_chans+C_LEN+1,x       ; 4
        bne     .Lr1_byte               ; 2/3
        lda     d_chans+C_AT+2,x        ; 4
        cmp     d_chans+C_LEN+2,x       ; 4
        bne     .Lr1_byte               ; 2/3
        lda     #$40                    ; 2  the last one
        ora     status                  ; 3
        sta     status                  ; 3
.Lr1_byte:
        lda     d_byte                  ; 4
        clc                             ; 2
        rts                             ; 6
.Lr1_end:
        lda     #$42                    ; 2
        ora     status                  ; 3
        sta     status                  ; 3
        lda     #13                     ; 2
        clc                             ; 2
        rts                             ; 6

; A byte from CHROUT at a block's start: A = the byte; the core writes it (and adds a block). A full disk: 72.
op_write1:
        sta     d_byte                  ; 4
        lda     r_out                   ; 4
        jsr     use_chan                ; 6
        jsr     sync                    ; 6
        jsr     one_byte                ; 6
        jsr     c64_rd_write            ; 6
        cmp     #0                      ; 2
        bne     .Lw1_full               ; 2/3
        jsr     refresh                 ; 6
        clc                             ; 2
        rts                             ; 6
.Lw1_full:
        lda     #72                     ; 2  DISK FULL
        sta     d_error                 ; 4
        clc                             ; 2
        rts                             ; 6

one_byte:
        lda     #mos16lo(d_byte)        ; 2
        sta     rd_addr                 ; 4
        lda     #mos16hi(d_byte)        ; 2
        sta     rd_addr+1               ; 4
        lda     #1                      ; 2
        sta     rd_count                ; 4
        lda     #0                      ; 2
        sta     rd_count+1              ; 4
        rts                             ; 6

; ---- the channels: the resident part's hot state and the core's 17 bytes --------------------------------------------

; hot_by_sa: A = a secondary address ($FF: a free channel). X = its channel, N clear; X = $FF and N set if none.
hot_by_sa:
        ldx     #3                      ; 2
.Lhs:
        cmp     h_sa,x                  ; 4
        beq     .Lhs_done               ; 2/3
        dex                             ; 2
        bpl     .Lhs                    ; 2/3
.Lhs_done:
        rts                             ; 6

; use_chan: A = a channel. d_h it, d_cx and X its 17 bytes' place in d_chans, the core's rd_ch them.
use_chan:
        sta     d_h                     ; 4
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2
        clc                             ; 2
        adc     d_h                     ; 4  * 17
        sta     d_cx                    ; 4
        clc                             ; 2
        adc     #mos16lo(d_chans)       ; 2
        sta     rd_ch                   ; 4
        lda     #mos16hi(d_chans)       ; 2
        adc     #0                      ; 2
        sta     rd_ch+1                 ; 4
        ldx     d_cx                    ; 4
        rts                             ; 6

; close_hot: A = a channel. Finished as the core closes files, and free.
close_hot:
        jsr     use_chan                ; 6
        jsr     sync                    ; 6
        jsr     c64_rd_close            ; 6
        ldx     d_h                     ; 4
        lda     #0                      ; 2
        sta     h_mode,x                ; 5
        lda     #$ff                    ; 2
        sta     h_sa,x                  ; 5
        cpx     r_in                    ; 4
        bne     .Lch_out                ; 2/3
        sta     r_in                    ; 4
.Lch_out:
        cpx     r_out                   ; 4
        bne     .Lch_done               ; 2/3
        sta     r_out                   ; 4
.Lch_done:
        rts                             ; 6

; sync: what the resident part did with channel d_h, into its 17 bytes: if it has a block, the place is the block's
; start plus h_off, a whole block if h_off came round to 0; a written file's length grows with it.
sync:
        ldx     d_cx                    ; 4
        ldy     d_h                     ; 4
        lda     h_mode,y                ; 4
        and     #$20                    ; 2
        beq     .Lsy_done               ; 2/3  no block yet: nothing written here
        lda     h_off,y                 ; 4
        sta     d_chans+C_AT,x          ; 5
        lda     d_chans+C_INDEX,x       ; 4
        sta     d_chans+C_AT+1,x        ; 5
        lda     d_chans+C_INDEX+1,x     ; 4
        sta     d_chans+C_AT+2,x        ; 5
        lda     h_off,y                 ; 4
        bne     .Lsy_len                ; 2/3
        inc     d_chans+C_AT+1,x        ; 7  the block is full
        bne     .Lsy_len                ; 2/3
        inc     d_chans+C_AT+2,x        ; 7
.Lsy_len:                                ; a reading channel stops at the last block's h_lim: at <= len, nothing changes
        lda     d_chans+C_LEN,x         ; 4
        cmp     d_chans+C_AT,x          ; 4
        lda     d_chans+C_LEN+1,x       ; 4
        sbc     d_chans+C_AT+1,x        ; 4
        lda     d_chans+C_LEN+2,x       ; 4
        sbc     d_chans+C_AT+2,x        ; 4
        bcs     .Lsy_done               ; 2/3
        lda     d_chans+C_AT,x          ; 4
        sta     d_chans+C_LEN,x         ; 5
        lda     d_chans+C_AT+1,x        ; 4
        sta     d_chans+C_LEN+1,x       ; 5
        lda     d_chans+C_AT+2,x        ; 4
        sta     d_chans+C_LEN+2,x       ; 5
.Lsy_done:
        rts                             ; 6

; refresh: channel d_h's block and place, after the core moved a byte, for the resident part.
refresh:
        ldx     d_cx                    ; 4
        ldy     d_h                     ; 4
        lda     rd_base                 ; 4  the block's page in the expansion
        clc                             ; 2
        adc     d_chans+C_BLOCK,x       ; 4
        sta     d_pg                    ; 4
        lda     rd_base+1               ; 4
        adc     d_chans+C_BLOCK+1,x     ; 4
        sta     d_pg+1                  ; 4
        lda     rd_kind                 ; 4
        beq     .Lrf_reu                ; 2/3
        lda     d_pg+1                  ; 4  GeoRAM: $DFFE the page & 63, $DFFF the page >> 6
        sta     d_t                     ; 4
        lda     d_pg                    ; 4
        asl     a                       ; 2
        rol     d_t                     ; 6
        asl     a                       ; 2
        rol     d_t                     ; 6
        lda     d_pg                    ; 4
        and     #63                     ; 2
        sta     h_plo,y                 ; 5
        lda     d_t                     ; 4
        sta     h_phi,y                 ; 5
        jmp     .Lrf_off                ; 3
.Lrf_reu:
        lda     d_pg                    ; 4
        sta     h_plo,y                 ; 5
        lda     d_pg+1                  ; 4
        sta     h_phi,y                 ; 5
.Lrf_off:
        lda     d_chans+C_AT,x          ; 4
        sta     h_off,y                 ; 5
        lda     d_chans+C_LEN,x         ; 4  the file's blocks, (len + 255) >> 8 ...
        cmp     #1                      ; 2  C: a byte in a block of its own
        lda     d_chans+C_LEN+1,x       ; 4
        adc     #0                      ; 2
        sta     d_pg                    ; 4
        lda     d_chans+C_LEN+2,x       ; 4
        adc     #0                      ; 2
        sta     d_pg+1                  ; 4
        lda     d_chans+C_INDEX,x       ; 4  ... against this one's number + 1
        clc                             ; 2
        adc     #1                      ; 2
        sta     d_t                     ; 4
        lda     d_chans+C_INDEX+1,x     ; 4
        adc     #0                      ; 2
        cmp     d_pg+1                  ; 4
        bne     .Lrf_inner              ; 2/3
        lda     d_t                     ; 4
        cmp     d_pg                    ; 4
        bne     .Lrf_inner              ; 2/3
        lda     d_chans+C_LEN,x         ; 4  the last block: the file ends at len & 255 in it
        sta     h_lim,y                 ; 5
        lda     h_mode,y                ; 4
        ora     #$30                    ; 2  the block is valid, and the last
        sta     h_mode,y                ; 5
        rts                             ; 6
.Lrf_inner:
        lda     #0                      ; 2
        sta     h_lim,y                 ; 5
        lda     h_mode,y                ; 4
        and     #$ef                    ; 2
        ora     #$20                    ; 2  the block is valid
        sta     h_mode,y                ; 5
        rts                             ; 6

; ---- pieces of memory ------------------------------------------------------------------------------------------------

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

; read_bounce: d_n bytes of the file into bounce. read_n: into rd_addr.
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

; slot_go: d_n (at most 32) bytes between the buffer at X/Y and the work image's copy of d_at; A = 0 into the
; expansion, 1 out of it.
slot_go:
        sta     x_op                    ; 4
        stx     x_addr                  ; 4
        sty     x_addr+1                ; 4
        lda     d_at+1                  ; 4  its page: the work image's first + (d_at >> 8) - $88
        sec                             ; 2
        sbc     #$88                    ; 2
        clc                             ; 2
        adc     drv_slot                ; 4
        sta     x_page                  ; 4
        lda     drv_slot+1              ; 4
        adc     #0                      ; 2
        sta     x_page+1                ; 4
        lda     d_at                    ; 4
        sta     x_off                   ; 4
        lda     d_n                     ; 4
        sta     x_len                   ; 4
        jmp     c64_rd_xfer             ; 3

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

; ---- names and messages ----------------------------------------------------------------------------------------------

; copy_name: the name from SETNAM into d_name and d_flen (at most 40 bytes); where it is in the work area, from the
; program's bytes in the work image.
copy_name:
        lda     fnlen                   ; 3
        cmp     #41                     ; 2
        bcc     .Lcn_len                ; 2/3
        lda     #40                     ; 2
.Lcn_len:
        sta     d_flen                  ; 4
        ldy     #0                      ; 2
.Lcn_byte:
        cpy     d_flen                  ; 4
        beq     .Lcn_done               ; 2/3
        tya                             ; 2
        clc                             ; 2
        adc     fnadr                   ; 3
        sta     d_at                    ; 4
        lda     fnadr+1                 ; 3
        adc     #0                      ; 2
        sta     d_at+1                  ; 4
        cmp     #$88                    ; 2
        bcc     .Lcn_memory             ; 2/3
        cmp     #mos16hi(drv_work_top)  ; 2
        bcs     .Lcn_memory             ; 2/3
        sty     d_y                     ; 4
        lda     #1                      ; 2
        sta     d_n                     ; 4
        ldx     #mos16lo(bounce)        ; 2
        ldy     #mos16hi(bounce)        ; 2
        jsr     slot_go                 ; 6  A = 1: out of the expansion
        ldy     d_y                     ; 4
        lda     bounce                  ; 4
        jmp     .Lcn_store              ; 3
.Lcn_memory:
        lda     (fnadr),y               ; 5
.Lcn_store:
        sta     d_name,y                ; 5
        iny                             ; 2
        bne     .Lcn_byte               ; 3
.Lcn_done:
        rts                             ; 6

; get_name: the name from SETNAM into the core's rd_name and rd_nlen (a `*` ends it), as a 1541 reads it: `@` in front
; (d_replace), then `0:` or `:`, the name, then `,` and what a 1541 would take (the type, the mode; d_rest says where).
; C set and E_NO_NAME in A if there is no name.
get_name:
        lda     #0                      ; 2
        sta     d_replace               ; 4
        tay                             ; 2
        lda     d_flen                  ; 4
        beq     .Lgn_none               ; 2/3
        lda     d_name,y                ; 4
        cmp     #'@'                    ; 2
        bne     .Lgn_drive              ; 2/3
        sta     d_replace               ; 4
        iny                             ; 2
.Lgn_drive:
        iny                             ; 2  "0:" before the name?
        cpy     d_flen                  ; 4
        bcs     .Lgn_one                ; 2/3
        lda     d_name,y                ; 4
        cmp     #':'                    ; 2
        bne     .Lgn_one                ; 2/3
        iny                             ; 2  after the colon
        bne     .Lgn_copy               ; 3
.Lgn_one:
        dey                             ; 2  ":" alone?
        cpy     d_flen                  ; 4
        bcs     .Lgn_copy               ; 2/3
        lda     d_name,y                ; 4
        cmp     #':'                    ; 2
        bne     .Lgn_copy               ; 2/3
        iny                             ; 2
.Lgn_copy:
        ldx     #0                      ; 2
        lda     #16                     ; 2  the whole name, unless a `*` comes
        sta     rd_nlen                 ; 4
.Lgn_char:
        cpy     d_flen                  ; 4
        bcs     .Lgn_end                ; 2/3
        lda     d_name,y                ; 4
        cmp     #','                    ; 2
        beq     .Lgn_end                ; 2/3
        cpx     #16                     ; 2  a longer name is cut
        beq     .Lgn_skip               ; 2/3
        sta     rd_name,x               ; 5
        cmp     #'*'                    ; 2
        bne     .Lgn_next               ; 2/3
        txa                             ; 2
        ora     #$80                    ; 2
        sta     rd_nlen                 ; 4
.Lgn_next:
        inx                             ; 2
.Lgn_skip:
        iny                             ; 2
        bne     .Lgn_char               ; 3
.Lgn_end:
        sty     d_rest                  ; 4
        txa                             ; 2
        beq     .Lgn_none               ; 2/3  nothing before the comma
        lda     #$a0                    ; 2  the rest: shifted spaces, as the directory keeps names
.Lgn_pad:
        cpx     #16                     ; 2
        beq     .Lgn_done               ; 2/3
        sta     rd_name,x               ; 5
        inx                             ; 2
        bne     .Lgn_pad                ; 3
.Lgn_done:
        lda     rd_nlen                 ; 4  `*`: its place in rd_name gets the pad too (matches stops before it)
        clc                             ; 2
        rts                             ; 6
.Lgn_none:
        lda     #E_NO_NAME              ; 2
        sec                             ; 2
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

        .section .rodata.drive,"a",@progbits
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
modes:
        .ascii  "RWAM"                  ; a 1541's modes and types, in its order
types:
        .ascii  "DSPUL"

; ---- how the drive moves bytes (the core calls these) -------------------------------------------------------------

        .section .text.drive_movers,"ax",@progbits
; c64_rd_reu_go: A = 0 into the REU, 1 out of it; the registers are set. The C64 side as the processor sees it.
        .globl  c64_rd_reu_go
c64_rd_reu_go:
        ora     #$90                    ; 2  execute now, $FF00 not needed
        sta     $df01                   ; 4  the REU copies here, a byte a cycle
        rts                             ; 6

; c64_rd_geo: X_LEN bytes (0 = 256) between X_ADDR and the GeoRAM's page X_PAGE from X_OFF; X_OP 0 = into it, 1 = out.
        .globl  c64_rd_geo
c64_rd_geo:
        jsr     c64_rd_geo_select       ; 6
        lda     x_off                   ; 4
        sta     .Lgi_to+1               ; 4
        sta     .Lgo_from+1             ; 4
        lda     x_addr                  ; 4
        sta     .Lgi_from+1             ; 4
        sta     .Lgo_to+1               ; 4
        lda     x_addr+1                ; 4
        sta     .Lgi_from+2             ; 4
        sta     .Lgo_to+2               ; 4
        ldy     #0                      ; 2
        ldx     x_len                   ; 4  0 = 256
        lda     x_op                    ; 4
        bne     .Lgo_byte               ; 2/3
.Lgi_byte:
.Lgi_from:
        lda     $ffff,y                 ; 4  patched: the C64 side
.Lgi_to:
        sta     $de00,y                 ; 5  patched: the window from X_OFF (a transfer stays inside the page)
        iny                             ; 2
        dex                             ; 2
        bne     .Lgi_byte               ; 3 = 16 a byte
        rts                             ; 6
.Lgo_byte:
.Lgo_from:
        lda     $de00,y                 ; 4  patched
.Lgo_to:
        sta     $ffff,y                 ; 5  patched
        iny                             ; 2
        dex                             ; 2
        bne     .Lgo_byte               ; 3 = 16 a byte
        rts                             ; 6

; ---- the drive's variables (in the work area: they go into the expansion with it) ----------------------------------

        .section .bss.drive,"aw",@nobits
        .globl  drv_chan
drv_chan:
        .space  17                      ; the core's channel for LOAD and SAVE
d_arg:
        .space  1
d_jump:
        .space  2
d_mode:
        .space  1                       ; 0 load, 1 verify, 2 save
d_replace:
        .space  1
d_rest:
        .space  1
        .globl  d_error
d_error:
        .space  1                       ; the error channel's number, 0 if all went well
d_where:
        .space  1
d_hdr:
        .space  2
d_at:
        .space  2
d_left:
        .space  2
d_n:
        .space  2
bounce:
        .space  32
bounce2:
        .space  32
d_op:
        .space  1
d_x:
        .space  1
d_zp:
        .space  2                       ; the program's $FB/$FC
d_name:
        .space  40                      ; the name from SETNAM
d_flen:
        .space  1
d_y:
        .space  1
d_sa:
        .space  1                       ; OPEN: the secondary address, 0-15
d_omode:
        .space  1
d_otype:
        .space  1
d_h:
        .space  1                       ; the channel at work, 0-3
d_cx:
        .space  1                       ; its 17 bytes' place in d_chans
d_t:
        .space  1
d_pg:
        .space  2
d_byte:
        .space  1
d_chans:
        .space  68                      ; the core's channels for the files, 17 bytes each (resident.s: h_*)
