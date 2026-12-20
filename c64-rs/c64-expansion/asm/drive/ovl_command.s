; c64-expansion: the RAM disk's KERNAL drive, the overlay of its command channel (ADR 0083, addendum 2): secondary
; address 15, as on a 1541. Reading it gives the status, as "00, OK,00,00" and a return, with the 1541's numbers and words (erproc.s); a
; command written to it (PRINT#15, or the name of OPEN 15) runs when the KERNAL lets go of the drive (CLRCHN, as at a
; 1541's UNLISTEN): S scratch, R rename, C copy, N new (an empty RAM disk), I and V (nothing to do), UI and UJ (the
; drive's own message, 73). Closing it closes every file of the drive.
;
; It is the resident part's channel 4 for good (h_sa 15): its page in the expansion (PAGE_STATUS) holds the status
; text at its end, so that the resident part reads it like a file and comes round to 0 after its last byte (and here
; again, for the next one), or a command at its start that the resident part writes. Cycle counts: 6502, without page
; crossings.

        .include "drive.inc"

        .section .ovl.head,"ax",@progbits
        jmp     open15                  ; 0
        jmp     close15                 ; 1
        jmp     read15                  ; 2
        jmp     write15                 ; 3
        jmp     op_command              ; 4

        .section .ovl.text,"ax",@progbits

; open15: OPEN with secondary address 15: the status to be read anew, and the name, if any, as a command.
open15:
        jsr     status_reset            ; 6
        lda     d_flen                  ; 4
        beq     .Lo15_none              ; 2/3
        jmp     execute                 ; 3
.Lo15_none:
        rts                             ; 6

; close15: CLOSE of the command channel; the drive's files go with it, as on a 1541.
close15:
        jsr     status_reset            ; 6
        ldx     #3                      ; 2
.Lc15_chan:
        stx     d_kx                    ; 4
        lda     h_sa,x                  ; 4
        cmp     #$ff                    ; 2
        beq     .Lc15_next              ; 2/3
        txa                             ; 2
        jsr     close_hot               ; 6
.Lc15_next:
        ldx     d_kx                    ; 4
        dex                             ; 2
        bpl     .Lc15_chan              ; 3
        rts                             ; 6

; op_command: CLRCHN after CHKOUT to the command channel (the resident part's op 6): what was written runs.
op_command:
        lda     #$ff                    ; 2  CHKOUT is over
        sta     r_out                   ; 4
        bit     h_mode+4                ; 4  V: written to
        bvc     .Loc_done               ; 2/3
        jsr     run_command             ; 6
.Loc_done:
        clc                             ; 2
        rts                             ; 6

; read15: a byte of the command channel at its page's start (op_read1): a command that waits runs first; then the
; status text, its first byte in A.
read15:
        bit     h_mode+4                ; 4
        bvc     status_out              ; 2/3
        jsr     run_command             ; 6

; status_out: the status text into the page's end, the resident part's channel 4 on it; its first byte in A, C clear.
; The status is 0 again afterwards, as on a 1541 once its message is read.
status_out:
        ldx     #0                      ; 2
        lda     d_error                 ; 4
        jsr     two_digits              ; 6
        lda     #','                    ; 2
        jsr     put_b                   ; 6
        lda     d_error                 ; 4  30 to 39: all the 1541's SYNTAX ERROR
        cmp     #30                     ; 2
        bcc     .Lso_code               ; 2/3
        cmp     #40                     ; 2
        bcs     .Lso_code               ; 2/3
        lda     #30                     ; 2
.Lso_code:
        sta     d_t                     ; 4
        ldy     #0                      ; 2
.Lso_find:
        lda     t_msgs,y                ; 4
        cmp     #$ff                    ; 2
        beq     .Lso_tail               ; 2/3  an error the table hasn't: the numbers alone
        cmp     d_t                     ; 4
        beq     .Lso_text               ; 2/3
.Lso_skip:
        iny                             ; 2
        lda     t_msgs,y                ; 4
        bne     .Lso_skip               ; 3
        iny                             ; 2
        bne     .Lso_find               ; 3
.Lso_text:
        iny                             ; 2
        lda     t_msgs,y                ; 4
        beq     .Lso_tail               ; 2/3
        jsr     put_b                   ; 6
        jmp     .Lso_text               ; 3
.Lso_tail:
        lda     #','                    ; 2
        jsr     put_b                   ; 6
        lda     d_track                 ; 4
        jsr     two_digits              ; 6
        lda     #','                    ; 2
        jsr     put_b                   ; 6
        lda     #0                      ; 2
        jsr     two_digits              ; 6
        lda     #13                     ; 2
        jsr     put_b                   ; 6
        stx     x_len                   ; 4  X bytes, into the page's last X
        txa                             ; 2
        eor     #$ff                    ; 2
        clc                             ; 2
        adc     #1                      ; 2
        sta     x_off                   ; 4
        sta     d_kx                    ; 4
        lda     #PAGE_STATUS            ; 2
        jsr     x_page_at               ; 6
        jsr     bounce_in               ; 6
        ldy     #4                      ; 2
        jsr     set_hpage               ; 6
        ldx     d_kx                    ; 4  the resident part goes on after the first byte, up to the page's end
        inx                             ; 2
        stx     h_off+4                 ; 4
        lda     #0                      ; 2
        sta     h_lim+4                 ; 4
        sta     d_error                 ; 4
        sta     d_track                 ; 4
        lda     #$b0                    ; 2  reading, valid, the last block
        sta     h_mode+4                ; 4
        lda     bounce                  ; 4
        clc                             ; 2
        rts                             ; 6

; two_digits: A (0-99) as two digits into bounce at X. put_b: A into bounce at X.
two_digits:
        ldy     #'0'-1                  ; 2
        sec                             ; 2
.Ltd_ten:
        iny                             ; 2
        sbc     #10                     ; 2
        bcs     .Ltd_ten                ; 3
        adc     #'0'+10                 ; 2  C clear
        pha                             ; 3
        tya                             ; 2
        jsr     put_b                   ; 6
        pla                             ; 4
put_b:
        sta     bounce,x                ; 5
        inx                             ; 2
        rts                             ; 6

; bounce_in: x_len bytes of bounce into the expansion at x_page, x_off.
bounce_in:
        lda     #mos16lo(bounce)        ; 2
        sta     x_addr                  ; 4
        lda     #mos16hi(bounce)        ; 2
        sta     x_addr+1                ; 4
        lda     #0                      ; 2
        sta     x_op                    ; 4
        jmp     c64_rd_xfer             ; 3

; status_reset: the command channel reads its status anew from its next byte on.
status_reset:
        lda     #$80                    ; 2  reading, nothing in the page yet
        sta     h_mode+4                ; 4
        lda     #0                      ; 2
        sta     h_off+4                 ; 4
        sta     h_lim+4                 ; 4
        rts                             ; 6

; write15: a byte for the command channel at its page's start (op_write1), in d_byte: a command's first, at the page's
; start; the resident part writes the rest after it. 256 bytes and more: too long.
write15:
        bit     h_mode+4                ; 4
        bvs     .Lw15_long              ; 2/3  being written, and come round to 0
        lda     #PAGE_STATUS            ; 2
        jsr     x_page_at               ; 6
        lda     d_byte                  ; 4
        sta     bounce                  ; 4
        lda     #0                      ; 2
        sta     x_off                   ; 4
        sta     d_clong                 ; 4
        sta     h_lim+4                 ; 4
        lda     #1                      ; 2
        sta     x_len                   ; 4
        sta     h_off+4                 ; 4
        jsr     bounce_in               ; 6
        ldy     #4                      ; 2
        jsr     set_hpage               ; 6
        lda     #$60                    ; 2  writing, valid
        sta     h_mode+4                ; 4
        clc                             ; 2
        rts                             ; 6
.Lw15_long:
        sta     d_clong                 ; 4  (not 0)
        clc                             ; 2
        rts                             ; 6

; run_command: the command in the page (as long as the resident part's h_off says) into d_name, and run.
run_command:
        lda     h_off+4                 ; 4
        sta     d_flen                  ; 4
        jsr     status_reset            ; 6
        lda     d_clong                 ; 4
        bne     .Lrc_long               ; 2/3
        lda     d_flen                  ; 4
        cmp     #41                     ; 2  a 1541's buffer: 40 and a return
        bcs     .Lrc_long               ; 2/3
        sta     x_len                   ; 4
        lda     #PAGE_STATUS            ; 2
        jsr     x_page_at               ; 6
        lda     #0                      ; 2
        sta     x_off                   ; 4
        lda     #1                      ; 2  out of the expansion
        sta     x_op                    ; 4
        lda     #mos16lo(d_name)        ; 2
        sta     x_addr                  ; 4
        lda     #mos16hi(d_name)        ; 2
        sta     x_addr+1                ; 4
        jsr     c64_rd_xfer             ; 6
        jmp     execute                 ; 3
.Lrc_long:
        lda     #32                     ; 2  SYNTAX ERROR: too long
        sta     d_error                 ; 4
        rts                             ; 6

; execute: the command in d_name (d_flen bytes; returns at its end don't count). The status into d_error, d_track.
execute:
        lda     #0                      ; 2
        sta     d_error                 ; 4
        sta     d_track                 ; 4
.Lex_cr:
        ldy     d_flen                  ; 4
        beq     .Lex_none               ; 2/3
        dey                             ; 2
        lda     d_name,y                ; 4
        cmp     #13                     ; 2
        bne     .Lex_go                 ; 2/3
        sty     d_flen                  ; 4
        jmp     .Lex_cr                 ; 3
.Lex_none:
        rts                             ; 6
.Lex_go:
        jsr     use_drv                 ; 6
        lda     d_name                  ; 4
        ldx     #6                      ; 2
.Lex_find:
        cmp     t_cmds,x                ; 4
        beq     .Lex_found              ; 2/3
        dex                             ; 2
        bpl     .Lex_find               ; 3
        lda     #31                     ; 2  SYNTAX ERROR: no such command
        bne     error                   ; 3
.Lex_found:
        lda     t_cmd_lo,x              ; 4
        sta     d_cj                    ; 4
        lda     t_cmd_hi,x              ; 4
        sta     d_cj+1                  ; 4
        jmp     (d_cj)                  ; 5

; error: A into d_error. The commands' errors.
error_34:
        lda     #34                     ; 2  SYNTAX ERROR: no name
error:
        sta     d_error                 ; 4
cmd_ok:
        rts                             ; 6

; U: UI and UJ (U9 and U:) are a 1541's reset: its message 73; UI+ and UI- nothing (the VIC-20's speed).
cmd_user:
        lda     d_flen                  ; 4
        cmp     #2                      ; 2
        bcc     .Lu_bad                 ; 2/3
        lda     d_name+1                ; 4
        cmp     #'J'                    ; 2
        beq     .Lu_reset               ; 2/3
        cmp     #':'                    ; 2
        beq     .Lu_reset               ; 2/3
        cmp     #'I'                    ; 2
        beq     .Lu_i                   ; 2/3
        cmp     #'9'                    ; 2
        bne     .Lu_bad                 ; 2/3
.Lu_i:
        lda     d_flen                  ; 4
        cmp     #3                      ; 2
        bcc     .Lu_reset               ; 2/3
        lda     d_name+2                ; 4
        cmp     #'+'                    ; 2
        beq     cmd_ok                  ; 2/3
        cmp     #'-'                    ; 2
        beq     cmd_ok                  ; 2/3
.Lu_reset:
        lda     #73                     ; 2
        bne     error                   ; 3
.Lu_bad:
        lda     #31                     ; 2
        bne     error                   ; 3

; after_colon: Y after the `:` of the command, C clear; C set and error 34 if it has none.
after_colon:
        ldy     #0                      ; 2
.Lac_char:
        iny                             ; 2
        cpy     d_flen                  ; 4
        bcs     .Lac_none               ; 2/3
        lda     d_name,y                ; 4
        cmp     #':'                    ; 2
        bne     .Lac_char               ; 2/3
        iny                             ; 2
        clc                             ; 2
        rts                             ; 6
.Lac_none:
        jsr     error_34                ; 6
        sec                             ; 2
        rts                             ; 6

; S:name,name...: the files that fit each name (`*` and `?` as when reading) are gone; the status 01, FILES SCRATCHED,
; with their number. A file open in the drive is gone too: its channel reads nothing more and writes nowhere.
cmd_scratch:
        jsr     after_colon             ; 6
        bcs     .Ls_done                ; 2/3
        lda     #0                      ; 2
        sta     d_track                 ; 4
.Ls_name:
        jsr     name_at                 ; 6
        bcs     .Ls_next                ; 2/3  nothing between two commas
.Ls_find:
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        bne     .Ls_next                ; 2/3
        jsr     kill_open               ; 6
        jsr     c64_rd_delete           ; 6
        lda     d_track                 ; 4  counted up to 99
        cmp     #99                     ; 2
        bcs     .Ls_find                ; 2/3
        inc     d_track                 ; 6
        bne     .Ls_find                ; 3
.Ls_next:
        jsr     next_name               ; 6
        bcc     .Ls_name                ; 2/3
        lda     #1                      ; 2
        sta     d_error                 ; 4
.Ls_done:
        rts                             ; 6

; next_name: Y after the comma that follows the last name (d_rest), C clear; C set if none follows.
next_name:
        ldy     d_rest                  ; 4
        cpy     d_flen                  ; 4
        bcs     .Lnn_none               ; 2/3
        lda     d_name,y                ; 4
        cmp     #','                    ; 2
        bne     .Lnn_none               ; 2/3
        iny                             ; 2
        clc                             ; 2
        rts                             ; 6
.Lnn_none:
        sec                             ; 2
        rts                             ; 6

; new_name: the name of R and C before `=` (no `*`) into d_tname, and there must be no file of it; then Y after the
; `=`, C clear. C set if not (the error in d_error).
new_name:
        jsr     after_colon             ; 6
        bcs     .Lnw_done               ; 2/3
        jsr     name_at                 ; 6
        bcs     .Lnw_34                 ; 2/3
        ldy     d_rest                  ; 4
        cpy     d_flen                  ; 4
        bcs     .Lnw_34                 ; 2/3
        lda     d_name,y                ; 4
        cmp     #'='                    ; 2
        bne     .Lnw_34                 ; 2/3
        lda     rd_nlen                 ; 4
        bmi     .Lnw_33                 ; 2/3  a `*`
        jsr     save_name               ; 6
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        beq     .Lnw_63                 ; 2/3
        ldy     d_rest                  ; 4
        iny                             ; 2
        clc                             ; 2
        rts                             ; 6
.Lnw_63:
        lda     #63                     ; 2  FILE EXISTS
        bne     .Lnw_error              ; 3
.Lnw_33:
        lda     #33                     ; 2  SYNTAX ERROR: a pattern
        bne     .Lnw_error              ; 3
.Lnw_34:
        lda     #34                     ; 2
.Lnw_error:
        sta     d_error                 ; 4
        sec                             ; 2
.Lnw_done:
        rts                             ; 6

; R:new=old: the file gets the new name (62 if old isn't there, 63 if new is).
cmd_rename:
        jsr     new_name                ; 6
        bcs     .Lr_done                ; 2/3
        jsr     name_at                 ; 6
        bcs     .Lr_34                  ; 2/3
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        bne     .Lr_62                  ; 2/3
        jsr     load_name               ; 6
        jmp     c64_rd_name             ; 3
.Lr_62:
        lda     #62                     ; 2
        jmp     error                   ; 3
.Lr_34:
        jmp     error_34                ; 3
.Lr_done:
        rts                             ; 6

; N:name: an empty RAM disk of that name (an ID after a comma doesn't count); the drive's files are gone, their
; channels read nothing more and write nowhere.
cmd_new:
        jsr     after_colon             ; 6
        bcs     .Lr_done                ; 2/3
        jsr     name_at                 ; 6
        bcs     .Lr_34                  ; 2/3
        jsr     save_name               ; 6
        ldx     #3                      ; 2  every channel ends
        lda     #0                      ; 2
.Ln_chan:
        sta     h_mode,x                ; 5
        dex                             ; 2
        bpl     .Ln_chan                ; 3
        lda     #$ff                    ; 2
        sta     d_list                  ; 4
        jsr     c64_rd_format           ; 6
        lda     rd_base                 ; 4  the name into the header's bytes 16-31
        sta     x_page                  ; 4
        lda     rd_base+1               ; 4
        sta     x_page+1                ; 4
        lda     #16                     ; 2
        sta     x_off                   ; 4
        sta     x_len                   ; 4
        lda     #0                      ; 2
        sta     x_op                    ; 4
        lda     #mos16lo(d_tname)       ; 2
        sta     x_addr                  ; 4
        lda     #mos16hi(d_tname)       ; 2
        sta     x_addr+1                ; 4
        jmp     c64_rd_xfer             ; 3

; C:new=old,old...: a new file with the bytes of the others one after the other, of the first one's type (62 if one
; isn't there or unfinished, 63 if new is, 72 if the disk is full: then the new file is gone again).
cmd_copy:
        jsr     new_name                ; 6
        bcs     .Lr_done                ; 2/3
        lda     #$ff                    ; 2  not made yet
        sta     d_ctype                 ; 4
.Lcp_source:
        jsr     name_at                 ; 6
        bcs     .Lcp_34                 ; 2/3
        jsr     use_cchan               ; 6
        jsr     c64_rd_find             ; 6
        cmp     #0                      ; 2
        bne     .Lcp_62                 ; 2/3
        lda     d_cchan+C_KIND          ; 4
        bpl     .Lcp_62                 ; 2/3  unfinished
        bit     d_ctype                 ; 4
        bpl     .Lcp_chunk              ; 2/3  the new one is there
        and     #$7f                    ; 2
        sta     d_ctype                 ; 4
        sta     rd_type                 ; 4
        jsr     load_name               ; 6
        jsr     use_drv                 ; 6
        jsr     c64_rd_create           ; 6
        cmp     #0                      ; 2
        beq     .Lcp_chunk              ; 2/3
        lda     #72                     ; 2  no room in the directory: nothing made
        jmp     error                   ; 3
.Lcp_chunk:
        jsr     use_cchan               ; 6  32 bytes at a time through bounce
        jsr     bounce_32               ; 6
        jsr     c64_rd_read             ; 6
        lda     rd_count                ; 4
        beq     .Lcp_next               ; 2/3  this one is done
        jsr     use_drv                 ; 6
        jsr     bounce_32               ; 6
        sta     rd_count                ; 4
        jsr     c64_rd_write            ; 6
        cmp     #0                      ; 2
        beq     .Lcp_chunk              ; 2/3
        lda     #72                     ; 2  DISK FULL
        bne     .Lcp_undo               ; 3
.Lcp_next:
        jsr     next_name               ; 6
        bcc     .Lcp_source             ; 2/3
        jsr     use_drv                 ; 6
        jmp     c64_rd_close            ; 3
.Lcp_34:
        lda     #34                     ; 2
        bne     .Lcp_undo               ; 3
.Lcp_62:
        lda     #62                     ; 2
.Lcp_undo:
        sta     d_error                 ; 4
        bit     d_ctype                 ; 4
        bmi     .Lcp_done               ; 2/3  nothing made
        jsr     use_drv                 ; 6
        jsr     c64_rd_close            ; 6
        jmp     c64_rd_delete           ; 3
.Lcp_done:
        rts                             ; 6

; bounce_32: rd_addr = bounce, rd_count = 32; A = the count's low byte before (for the write: how many were read).
bounce_32:
        lda     #mos16lo(bounce)        ; 2
        sta     rd_addr                 ; 4
        lda     #mos16hi(bounce)        ; 2
        sta     rd_addr+1               ; 4
        lda     rd_count                ; 4
        ldx     #32                     ; 2
        stx     rd_count                ; 4
        ldx     #0                      ; 2
        stx     rd_count+1              ; 4
        rts                             ; 6

; use_drv, use_cchan: the core's channel for the command: drv_chan, d_cchan (C's source).
use_drv:
        lda     #mos16lo(drv_chan)      ; 2
        ldx     #mos16hi(drv_chan)      ; 2
        bne     .Luc_set                ; 3
use_cchan:
        lda     #mos16lo(d_cchan)       ; 2
        ldx     #mos16hi(d_cchan)       ; 2
.Luc_set:
        sta     rd_ch                   ; 4
        stx     rd_ch+1                 ; 4
        rts                             ; 6

; save_name, load_name: rd_name to d_tname, and back.
save_name:
        ldx     #15                     ; 2
.Lsn_char:
        lda     rd_name,x               ; 4
        sta     d_tname,x               ; 5
        dex                             ; 2
        bpl     .Lsn_char               ; 3
        rts                             ; 6
load_name:
        ldx     #15                     ; 2
.Lln_char:
        lda     d_tname,x               ; 4
        sta     rd_name,x               ; 5
        dex                             ; 2
        bpl     .Lln_char               ; 3
        rts                             ; 6

; kill_open: a file channel (not the listing) on the file the core's drv_chan has found ends: reads give nothing,
; writes go nowhere, closing it leaves the RAM disk alone.
kill_open:
        ldx     #3                      ; 2
.Lko_chan:
        stx     d_kx                    ; 4
        lda     h_mode,x                ; 4
        beq     .Lko_next               ; 2/3
        cpx     d_list                  ; 4
        beq     .Lko_next               ; 2/3
        txa                             ; 2  its 17 bytes: X * 17
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2
        asl     a                       ; 2
        adc     d_kx                    ; 4  C clear (X < 4)
        tay                             ; 2
        lda     d_chans,y               ; 4  the same entry: its block and place
        cmp     drv_chan                ; 4
        bne     .Lko_next               ; 2/3
        lda     d_chans+1,y             ; 4
        cmp     drv_chan+1              ; 4
        bne     .Lko_next               ; 2/3
        lda     d_chans+2,y             ; 4
        cmp     drv_chan+2              ; 4
        bne     .Lko_next               ; 2/3
        lda     #0                      ; 2
        sta     h_mode,x                ; 5
.Lko_next:
        ldx     d_kx                    ; 4
        dex                             ; 2
        bpl     .Lko_chan               ; 3
        rts                             ; 6

        .section .ovl.rodata,"a",@progbits
t_cmds:
        .ascii  "SRNCIVU"
t_cmd_lo:
        .byte   cmd_scratch@mos16lo, cmd_rename@mos16lo, cmd_new@mos16lo, cmd_copy@mos16lo
        .byte   cmd_ok@mos16lo, cmd_ok@mos16lo, cmd_user@mos16lo
t_cmd_hi:
        .byte   cmd_scratch@mos16hi, cmd_rename@mos16hi, cmd_new@mos16hi, cmd_copy@mos16hi
        .byte   cmd_ok@mos16hi, cmd_ok@mos16hi, cmd_user@mos16hi
; The status texts: the number, then the text (with the 1541's space in front or not), 0; $FF after the last.
t_msgs:
        .byte   0
        .ascii  " OK"
        .byte   0, 1
        .ascii  " FILES SCRATCHED"
        .byte   0, 30
        .ascii  "SYNTAX ERROR"
        .byte   0, 60
        .ascii  " WRITE FILE OPEN"
        .byte   0, 61
        .ascii  " FILE NOT OPEN"
        .byte   0, 62
        .ascii  " FILE NOT FOUND"
        .byte   0, 63
        .ascii  " FILE EXISTS"
        .byte   0, 64
        .ascii  " FILE TYPE MISMATCH"
        .byte   0, 70
        .ascii  "NO CHANNEL"
        .byte   0, 72
        .ascii  " DISK FULL"
        .byte   0, 73
        .ascii  "C64-RS RAM DRIVE"
        .byte   0, $ff

        .section .ovl.bss,"aw",@nobits
d_kx:
        .space  1
d_cj:
        .space  2
d_ctype:
        .space  1                       ; C: the new file's type, $FF before it is made
d_tname:
        .space  16                      ; R, C, N: the new name
d_cchan:
        .space  17                      ; C: the core's channel for the file read

        .include "names.inc"
