; c64-expansion: the RAM disk's KERNAL drive, the overlay for OPEN of a file (ADR 0083, addendum 2), and for the
; directory's listing (OPEN "$", listing.inc). The common part (drive.s) has done the KERNAL's part of OPEN.
; Cycle counts: 6502, without page crossings.

        .include "drive.inc"

        .section .ovl.head,"ax",@progbits
        jmp     open_file               ; 0
        jmp     read_list               ; 1

        .section .ovl.text,"ax",@progbits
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
        lda     d_name                  ; 4
        cmp     #'$'                    ; 2
        bne     .Lof_file               ; 2/3
        jmp     open_list               ; 3  the directory (listing.s)
.Lof_file:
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

        .section .ovl.rodata,"a",@progbits
modes:
        .ascii  "RWAM"                  ; a 1541's modes and types, in its order
types:
        .ascii  "DSPUL"

        .include "listing.inc"

        .section .ovl.bss,"aw",@nobits
d_omode:
        .space  1
d_otype:
        .space  1

        .include "names.inc"
