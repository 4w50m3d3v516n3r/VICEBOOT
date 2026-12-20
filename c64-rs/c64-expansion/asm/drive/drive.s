; c64-expansion: the RAM disk's KERNAL drive, its work area from $8800 to drv_work_top (ADR 0083, addendum 2): the
; common part, up to drv_common_top, and above it the place for an overlay.
;
; The resident part (resident.s) swaps the common part in for each operation and calls $8800 with X = the operation
; and A its argument; the operation gives A, X, Y and C as the KERNAL's routine would. The RAM disk's core (ramdisk.s)
; is linked in here too; its control block, c64_rd, keeps the disk (filled in by the installer) from one call to the
; next, and so do the open files' channels and everything else that must last: the common part goes back into the
; expansion with it.
;
; What only some operations need is in overlays, each linked for drv_common_top on its own: LOAD and SAVE
; (ovl_load.s), OPEN of a file (ovl_open.s), the command channel (ovl_command.s), the directory in the first two
; (listing.inc). ovl_run brings one in from its copy in the expansion, and the program's bytes there into the work
; image's tail, where slot_go finds them as it finds those of the common part; afterwards they come back. So a byte at
; a block's start, the most frequent call, swaps only the common part.
;
; The resident part keeps the hot part of each open file (h_*: where the next byte is, how many are left) and moves
; the bytes inside a block itself; a byte at a block's start comes here (op_read1, op_write1), where `sync` gives the
; core's channel what the resident part did, the core moves the byte (and finds or adds the next block), and `refresh`
; gives the resident part the new block.
;
; While an overlay runs, the program's own bytes up to drv_work_top are in the expansion, in the work image's place
; (otherwise those up to drv_common_top): a LOAD
; into them, a SAVE of them, or a file name there goes there, through a buffer of 32 bytes. $CE00-$CFFF is the drive
; itself: a LOAD that would overwrite it stops with ?OUT OF MEMORY.
;
; Cycle counts: 6502, without page crossings.

        .include "imag.inc"

        .include "drive.inc"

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

; The operations, by the number in X: 0 LOAD, 1 SAVE, 2 OPEN, 3 CLOSE, 4 a byte for CHRIN, 5 a byte from CHROUT, 6
; CLRCHN after CHKOUT to the command channel.
ops_lo:
        .byte   go_load@mos16lo, go_save@mos16lo, op_open@mos16lo, op_close@mos16lo
        .byte   op_read1@mos16lo, op_write1@mos16lo, go_command@mos16lo
ops_hi:
        .byte   go_load@mos16hi, go_save@mos16hi, op_open@mos16hi, op_close@mos16hi
        .byte   op_read1@mos16hi, op_write1@mos16hi, go_command@mos16hi

go_load:
        ldx     #OVL_LOAD               ; 2
        ldy     #0                      ; 2  op_load
        beq     ovl_run                 ; 3
go_save:
        ldx     #OVL_LOAD               ; 2
        ldy     #1                      ; 2  op_save
        bne     ovl_run                 ; 3
go_command:
        ldx     #OVL_COMMAND            ; 2
        ldy     #4                      ; 2  op_command
        bne     ovl_run                 ; 3

; ovl_run: X = an overlay (OVL_*), Y = its entry (the jump table at its start), A for it. The program's bytes at
; drv_common_top go into the work image's tail, the overlay comes from its copy in the expansion, the entry runs, and
; the program's bytes come back; A, X, Y and C as the entry gave them. With an REU about 3 * 2,048 cycles, with a
; GeoRAM 16 cycles a byte (c64_rd_geo), 98,000.
ovl_run:
        sta     d_oa                    ; 4
        sty     d_oe                    ; 4
        txa                             ; 2  its copy: PAGE_OVL + overlay * OVL_PAGES
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2
        adc     #PAGE_OVL               ; 2  C clear
        pha                             ; 3
        lda     #0                      ; 2  the program's bytes into the expansion
        ldx     #mos16hi(drv_common_top-$8800) ; 2
        jsr     ovl_pages               ; 6
        pla                             ; 4
        tax                             ; 2
        lda     #1                      ; 2  the overlay out of it
        jsr     ovl_pages               ; 6
        lda     d_oe                    ; 4  its entry: drv_common_top + 3 * entry
        asl     a                       ; 2
        adc     d_oe                    ; 4  C clear
        adc     #mos16lo(drv_common_top) ; 2
        sta     .Lor_call+1             ; 4
        lda     #mos16hi(drv_common_top) ; 2
        adc     #0                      ; 2
        sta     .Lor_call+2             ; 4
        lda     d_oa                    ; 4
.Lor_call:
        jsr     $ffff                   ; 6  patched
        sta     d_oa                    ; 4
        stx     d_ox                    ; 4
        sty     d_oy                    ; 4
        php                             ; 3
        pla                             ; 4
        sta     d_op_p                  ; 4
        lda     #1                      ; 2  the program's bytes back
        ldx     #mos16hi(drv_common_top-$8800) ; 2
        jsr     ovl_pages               ; 6
        lda     d_op_p                  ; 4
        pha                             ; 3
        lda     d_oa                    ; 4
        ldx     d_ox                    ; 4
        ldy     d_oy                    ; 4
        plp                             ; 4
        rts                             ; 6

; ovl_pages: OVL_PAGES pages between drv_common_top and the drive's pages from X on (after the work image's first),
; A = 0 into the expansion, 1 out of it.
ovl_pages:
        sta     x_op                    ; 4
        stx     d_ovq                   ; 4
        lda     #mos16hi(drv_common_top) ; 2
        sta     x_addr+1                ; 4
        lda     #0                      ; 2
        sta     x_addr                  ; 4
        ldy     #OVL_PAGES              ; 2
.Lopg_page:
        sty     d_ovn                   ; 4
        lda     #0                      ; 2  a whole page
        sta     x_off                   ; 4
        sta     x_len                   ; 4
        lda     d_ovq                   ; 4
        jsr     x_page_at               ; 6
        jsr     c64_rd_xfer             ; 6
        inc     d_ovq                   ; 6
        inc     x_addr+1                ; 6
        ldy     d_ovn                   ; 4
        dey                             ; 2
        bne     .Lopg_page              ; 3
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
        lda     sa                      ; 3  no secondary address: nothing for the drive
        bmi     .Lop_done               ; 2/3
        and     #$0f                    ; 2
        sta     d_sa                    ; 4
        cmp     #15                     ; 2
        bne     .Lop_file               ; 2/3
        ldx     #OVL_COMMAND            ; 2  the command channel: open15
        ldy     #0                      ; 2
        jsr     ovl_run                 ; 6
        clc                             ; 2
        rts                             ; 6
.Lop_file:
        lda     d_flen                  ; 4  no name: nothing either
        beq     .Lop_done               ; 2/3
        ldx     #OVL_OPEN               ; 2  open_file
        ldy     #0                      ; 2
        jsr     ovl_run                 ; 6
        sta     d_error                 ; 4
.Lop_done:
        clc                             ; 2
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
        cmp     #15                     ; 2
        bne     .Lcl_file               ; 2/3
        ldx     #OVL_COMMAND            ; 2  close15: the command channel, and with it all files
        ldy     #1                      ; 2
        jsr     ovl_run                 ; 6
        jmp     .Lcl_table              ; 3
.Lcl_file:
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
; Also for a channel that doesn't read: the command channel (read15) and others (nothing); and the directory
; (read_list).
op_read1:
        lda     r_in                    ; 4
        sta     d_h                     ; 4
        cmp     #4                      ; 2
        bne     .Lr1_file               ; 2/3
        ldx     #OVL_COMMAND            ; 2  read15
        ldy     #2                      ; 2
        jmp     ovl_run                 ; 3
.Lr1_file:
        cmp     d_list                  ; 4
        bne     .Lr1_core               ; 2/3
        ldx     #OVL_OPEN               ; 2  read_list
        ldy     #1                      ; 2
        jmp     ovl_run                 ; 3
.Lr1_core:
        tax                             ; 2
        lda     h_mode,x                ; 4
        bpl     .Lr1_end                ; 2/3  not reading: nothing
        txa                             ; 2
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

; A byte from CHROUT at a block's start: A = the byte; the core writes it (and adds a block). A full disk: 72. Also
; for a channel that doesn't write: the command channel (write15), and others (the byte goes nowhere).
op_write1:
        sta     d_byte                  ; 4
        lda     r_out                   ; 4
        sta     d_h                     ; 4
        cmp     #4                      ; 2
        bne     .Lw1_file               ; 2/3
        ldx     #OVL_COMMAND            ; 2  write15
        ldy     #3                      ; 2
        jmp     ovl_run                 ; 3
.Lw1_file:
        tax                             ; 2
        lda     h_mode,x                ; 4
        and     #$40                    ; 2
        beq     .Lw1_done               ; 2/3
        txa                             ; 2
        jsr     use_chan                ; 6
        jsr     sync                    ; 6
        jsr     one_byte                ; 6
        jsr     c64_rd_write            ; 6
        cmp     #0                      ; 2
        bne     .Lw1_full               ; 2/3
        jsr     refresh                 ; 6
.Lw1_done:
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
        .globl  use_chan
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

; close_hot: A = a channel. Finished as the core closes files, and free. The directory's and one that ended
; (kill_open in command.s) leave the RAM disk alone.
        .globl  close_hot
close_hot:
        sta     d_h                     ; 4
        cmp     d_list                  ; 4
        bne     .Lch_core               ; 2/3
        lda     #$ff                    ; 2  the directory's
        sta     d_list                  ; 4
        bne     .Lch_free               ; 3
.Lch_core:
        tax                             ; 2
        lda     h_mode,x                ; 4
        beq     .Lch_free               ; 2/3  ended
        txa                             ; 2
        jsr     use_chan                ; 6
        jsr     sync                    ; 6
        jsr     c64_rd_close            ; 6
.Lch_free:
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

; x_page_at: A = one of the drive's pages (PAGE_STATUS, PAGE_LIST): its page in the expansion into x_page and d_pg.
        .globl  x_page_at
x_page_at:
        clc                             ; 2
        adc     drv_slot                ; 4
        sta     x_page                  ; 4
        sta     d_pg                    ; 4
        lda     drv_slot+1              ; 4
        adc     #0                      ; 2
        sta     x_page+1                ; 4
        sta     d_pg+1                  ; 4
        rts                             ; 6

; set_hpage: the page d_pg for the resident part's channel Y (h_plo, h_phi). Y stays.
        .globl  set_hpage
set_hpage:
        lda     rd_kind                 ; 4
        beq     .Lsp_reu                ; 2/3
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
        rts                             ; 6
.Lsp_reu:
        lda     d_pg                    ; 4
        sta     h_plo,y                 ; 5
        lda     d_pg+1                  ; 4
        sta     h_phi,y                 ; 5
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
        jsr     set_hpage               ; 6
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

; ---- names and messages ----------------------------------------------------------------------------------------------

; copy_name: the name from SETNAM into d_name and d_flen (at most 40 bytes); where it is in the common part, from the
; program's bytes in the work image (no overlay is in yet).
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
        cmp     #mos16hi(drv_common_top) ; 2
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

        .section .data.drive,"aw",@progbits
        .globl  d_error, d_track, d_list
d_error:
        .byte   73                      ; the error channel's number: 73, the drive's message, until it is first read
d_track:
        .byte   0                       ; its third part (the files scratched)
d_list:
        .byte   $ff                     ; the channel with the directory's listing (OPEN "$"), $FF: none

        .section .bss.drive,"aw",@nobits
        .globl  d_clong, d_pat, d_plen, d_dleft, d_line, d_llen, d_lpos, d_phase, d_dchan
d_clong:
        .space  1                       ; not 0: the command written to channel 15 was too long
d_pat:
        .space  16                      ; the listing's pattern, and its length as rd_nlen has it
d_plen:
        .space  1
d_dleft:
        .space  3                       ; what is still to come of the listing (OPEN "$")
d_line:
        .space  34                      ; a line of it (the first with the program's address)
d_llen:
        .space  1
d_lpos:
        .space  1
d_phase:
        .space  1                       ; 0 the disk's line, 1 the files, 2 the blocks free, 3 the end
d_dchan:
        .space  17                      ; the core's channel for c64_rd_next: the place in the directory
d_oa:
        .space  1                       ; ovl_run: the registers
d_ox:
        .space  1
d_oy:
        .space  1
d_op_p:
        .space  1
d_oe:
        .space  1
d_ovq:
        .space  1
d_ovn:
        .space  1
        .globl  drv_chan
drv_chan:
        .space  17                      ; the core's channel for LOAD and SAVE
d_arg:
        .space  1
d_jump:
        .space  2
d_at:
        .space  2
d_n:
        .space  2
        .globl  bounce
bounce:
        .space  32
d_op:
        .space  1
d_x:
        .space  1
d_zp:
        .space  2                       ; the program's $FB/$FC
        .globl  d_name, d_flen, d_y, d_sa, d_h, d_cx, d_t, d_pg, d_byte, d_chans, d_at, d_n
        .globl  slot_go, hot_by_sa, sync, refresh
d_name:
        .space  40                      ; the name from SETNAM (or a command)
d_flen:
        .space  1
d_y:
        .space  1
d_sa:
        .space  1                       ; OPEN: the secondary address, 0-15
d_h:
        .space  1                       ; the channel at work, 0-4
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
