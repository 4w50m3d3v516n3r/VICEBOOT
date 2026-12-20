; c64-expansion: the RAM disk's KERNAL drive, its directory (ADR 0083, addendum 2), in the overlays ovl_load.s and
; ovl_open.s: `LOAD"$",12` and OPEN "$", as a
; 1541 gives them. A BASIC program: its address ($0401), then a line for the disk (number 0, its name in reverse),
; one for each file (its blocks as the number, its name in quotes, `*` if it is unfinished, its type), and one with
; the blocks free; each line is 32 bytes, the 1541's 27 characters of text in the same columns (lstdir.s, trnsfr.s).
; `$:pattern` (or `$0:pattern`) lists only the files that fit, with `*` and `?` as in other names.
;
; The lines are made one at a time from the directory (dir_line); dir_byte hands them out byte by byte. A LOAD reads
; them through src_read (drive.s); OPEN "$" gets them a page at a time into the drive's page for it (read_list), from
; where the resident part reads them like a file. Cycle counts: 6502, without page crossings.

        .section .ovl.text,"ax",@progbits

; list_start: the listing that d_name asks for (`$`, `$0`, `$:pattern`): its pattern into d_pat and d_plen, its length
; into d_total, and from its start.
list_start:
        lda     #$80                    ; 2  no pattern: a `*` at the start, all files
        sta     d_plen                  ; 4
        ldy     #0                      ; 2
.Lls_colon:
        iny                             ; 2  after the `$`: a `:`?
        cpy     d_flen                  ; 4
        bcs     .Lls_count              ; 2/3
        lda     d_name,y                ; 4
        cmp     #':'                    ; 2
        bne     .Lls_colon              ; 2/3
        iny                             ; 2
        jsr     name_at                 ; 6  what follows it, as a name into rd_name and rd_nlen
        bcs     .Lls_count              ; 2/3  nothing: all files
        lda     rd_nlen                 ; 4
        sta     d_plen                  ; 4
        ldx     #15                     ; 2
.Lls_pat:
        lda     rd_name,x               ; 4
        sta     d_pat,x                 ; 5
        dex                             ; 2
        bpl     .Lls_pat                ; 3
.Lls_count:
        jsr     list_reset              ; 6  once through, counting
        lda     #0                      ; 2
        sta     d_total                 ; 4
        sta     d_total+1               ; 4
        sta     d_total+2               ; 4
.Lls_line:
        jsr     dir_line                ; 6
        lda     d_llen                  ; 4
        beq     list_reset              ; 2/3  the end: again from the start
        clc                             ; 2
        adc     d_total                 ; 4
        sta     d_total                 ; 4
        bcc     .Lls_line               ; 2/3
        inc     d_total+1               ; 6
        bne     .Lls_line               ; 2/3
        inc     d_total+2               ; 6
        jmp     .Lls_line               ; 3

; list_reset: from the listing's start.
list_reset:
        lda     #0                      ; 2
        sta     d_phase                 ; 4
        sta     d_llen                  ; 4
        sta     d_lpos                  ; 4
        rts                             ; 6

; dir_byte: the listing's next byte in A, C clear; C set after its end. Changes X and Y.
dir_byte:
        ldx     d_lpos                  ; 4
        cpx     d_llen                  ; 4
        bcc     .Ldb_have               ; 2/3
        jsr     dir_line                ; 6  the next line
        ldx     #0                      ; 2
        cpx     d_llen                  ; 4  none (0): C set, the end
        bcs     .Ldb_end                ; 2/3
.Ldb_have:
        lda     d_line,x                ; 4
        inx                             ; 2
        stx     d_lpos                  ; 4
        clc                             ; 2
.Ldb_end:
        rts                             ; 6

; dir_line: the next line into d_line, its length into d_llen (0 after the last).
dir_line:
        lda     d_phase                 ; 4
        beq     .Ldl_head               ; 2/3
        cmp     #2                      ; 2
        bcs     .Ldl_late               ; 2/3
        jmp     .Ldl_file               ; 3
.Ldl_late:
        beq     .Ldl_foot               ; 2/3
        lda     #0                      ; 2  done
        sta     d_llen                  ; 4
        rts                             ; 6
.Ldl_head:
        inc     d_phase                 ; 6
        lda     rd_dir                  ; 4  the files from the directory's first block, its first entry
        sta     d_dchan                 ; 4
        lda     rd_dir+1                ; 4
        sta     d_dchan+1               ; 4
        lda     #0                      ; 2
        sta     d_dchan+2               ; 4
        ldx     #0                      ; 2
        lda     #1                      ; 2  the program's address, $0401
        jsr     put                     ; 6
        lda     #4                      ; 2
        jsr     put                     ; 6
        jsr     link                    ; 6
        lda     #0                      ; 2  line 0
        jsr     put                     ; 6
        jsr     put                     ; 6
        lda     #$12                    ; 2  reverse on
        jsr     put                     ; 6
        lda     #'"'                    ; 2
        jsr     put                     ; 6
        lda     #mos16lo(d_line+8)      ; 2  the disk's name, the header's bytes 16-31
        sta     x_addr                  ; 4
        lda     #mos16hi(d_line+8)      ; 2
        sta     x_addr+1                ; 4
        lda     #16                     ; 2
        tax                             ; 2
        jsr     head_get                ; 6
        ldx     #8                      ; 2
.Ldl_name:
        lda     d_line,x                ; 4  its shifted spaces as spaces
        cmp     #$a0                    ; 2
        bne     .Ldl_char               ; 2/3
        lda     #' '                    ; 2
        sta     d_line,x                ; 5
.Ldl_char:
        inx                             ; 2
        cpx     #24                     ; 2
        bne     .Ldl_name               ; 3
        ldy     #0                      ; 2
.Ldl_tail:
        lda     t_head,y                ; 4
        jsr     put                     ; 6
        iny                             ; 2
        cpy     #8                      ; 2
        bne     .Ldl_tail               ; 3
        stx     d_llen                  ; 4  32: the address and a line of 30
        rts                             ; 6
.Ldl_foot:
        inc     d_phase                 ; 6
        lda     #mos16lo(d_blk)         ; 2  the blocks free, the header's bytes 10-11
        sta     x_addr                  ; 4
        lda     #mos16hi(d_blk)         ; 2
        sta     x_addr+1                ; 4
        lda     #10                     ; 2
        ldx     #2                      ; 2
        jsr     head_get                ; 6
        ldx     #0                      ; 2
        jsr     number                  ; 6
        ldy     #0                      ; 2
.Ldl_free:
        lda     t_free,y                ; 4  its text, the line's end and the program's
        jsr     put                     ; 6
        iny                             ; 2
        cpy     #28                     ; 2
        bne     .Ldl_free               ; 3
        stx     d_llen                  ; 4  32
        rts                             ; 6
.Ldl_file:
        lda     #mos16lo(d_dchan)       ; 2  the next file
        sta     rd_ch                   ; 4
        lda     #mos16hi(d_dchan)       ; 2
        sta     rd_ch+1                 ; 4
        jsr     c64_rd_next             ; 6
        cmp     #0                      ; 2
        beq     .Ldl_got                ; 2/3
        inc     d_phase                 ; 6  no more: the blocks free
        bne     .Ldl_foot               ; 3
.Ldl_got:
        jsr     match                   ; 6
        bcc     .Ldl_file               ; 2/3  not one the pattern asks for
        lda     d_dchan+C_LEN           ; 4  its blocks, (len + 255) >> 8
        cmp     #1                      ; 2  C: a byte in a block of its own
        lda     d_dchan+C_LEN+1         ; 4
        adc     #0                      ; 2
        sta     d_blk                   ; 4
        lda     d_dchan+C_LEN+2         ; 4
        adc     #0                      ; 2
        sta     d_blk+1                 ; 4
        ldx     #0                      ; 2
        jsr     number                  ; 6
        lda     #' '                    ; 2  27 spaces and the line's end
.Ldl_space:
        jsr     put                     ; 6
        cpx     #31                     ; 2
        bne     .Ldl_space              ; 3
        lda     #0                      ; 2
        jsr     put                     ; 6
        stx     d_llen                  ; 4  32
        ldy     #28                     ; 2  the type's last letter: the text's column 24 (+ 4 before the text),
        lda     d_blk+1                 ; 4  less one for each digit after the first (as a 1541: lstdir.s, getnam)
        bne     .Ldl_far                ; 2/3
        lda     d_blk                   ; 4
        cmp     #10                     ; 2
        bcc     .Ldl_type               ; 2/3
        dey                             ; 2
        cmp     #100                    ; 2
        bcc     .Ldl_type               ; 2/3
.Ldl_far:
        ldy     #26                     ; 2
.Ldl_type:
        sty     d_t                     ; 4
        lda     d_dchan+C_KIND          ; 4  0 DEL, 1 SEQ, 2 PRG, 3 USR, 4 REL: three letters each
        and     #7                      ; 2
        sta     d_y                     ; 4
        asl     a                       ; 2
        adc     d_y                     ; 4
        tax                             ; 2
        lda     t_types+2,x             ; 4
        sta     d_line,y                ; 5
        lda     t_types+1,x             ; 4
        sta     d_line-1,y              ; 5
        lda     t_types,x               ; 4
        sta     d_line-2,y              ; 5
        lda     d_dchan+C_KIND          ; 4
        bmi     .Ldl_quote              ; 2/3
        lda     #'*'                    ; 2  unfinished
        sta     d_line-3,y              ; 5
.Ldl_quote:
        tya                             ; 2  the name in quotes, from 21 columns before
        sec                             ; 2
        sbc     #21                     ; 2
        tay                             ; 2
        lda     #'"'                    ; 2
        sta     d_line,y                ; 5
        ldx     #0                      ; 2
.Ldl_letter:
        lda     rd_name,x               ; 4
        cmp     #$a0                    ; 2
        beq     .Ldl_close              ; 2/3
        iny                             ; 2
        sta     d_line,y                ; 5
        inx                             ; 2
        cpx     #16                     ; 2
        bne     .Ldl_letter             ; 3
.Ldl_close:
        iny                             ; 2
        lda     #'"'                    ; 2
        sta     d_line,y                ; 5
        rts                             ; 6

; number: a line's link ($0101, as from a 1541: BASIC links the lines anew) and number (d_blk) at d_line + X.
number:
        lda     #1                      ; 2
        jsr     put                     ; 6
        jsr     put                     ; 6
        lda     d_blk                   ; 4
        jsr     put                     ; 6
        lda     d_blk+1                 ; 4
put:
        sta     d_line,x                ; 5
        inx                             ; 2
        rts                             ; 6
; link: the link alone, at the head's line.
link:
        lda     #1                      ; 2
        jsr     put                     ; 6
        jmp     put                     ; 3

; head_get: X bytes of the disk's header (block 0) from its byte A into x_addr.
head_get:
        sta     x_off                   ; 4
        stx     x_len                   ; 4
        lda     rd_base                 ; 4
        sta     x_page                  ; 4
        lda     rd_base+1               ; 4
        sta     x_page+1                ; 4
        lda     #1                      ; 2  out of the expansion
        sta     x_op                    ; 4
        jmp     c64_rd_xfer             ; 3

; match: C set if the name in rd_name fits d_pat, d_plen, as the core's `matches` decides for rd_name (ramdisk.s).
match:
        lda     d_plen                  ; 4
        and     #$7f                    ; 2
        sta     d_t                     ; 4
        ldx     #0                      ; 2
.Lm_char:
        cpx     d_t                     ; 4
        beq     .Lm_end                 ; 2/3
        lda     rd_name,x               ; 4
        cmp     d_pat,x                 ; 4
        bne     .Lm_any                 ; 2/3
.Lm_same:
        inx                             ; 2
        bne     .Lm_char                ; 3
.Lm_any:
        cmp     #$a0                    ; 2  the name ends here: no character for a `?`
        beq     .Lm_no                  ; 2/3
        lda     d_pat,x                 ; 4
        cmp     #'?'                    ; 2
        beq     .Lm_same                ; 2/3
        bne     .Lm_no                  ; 3
.Lm_end:
        bit     d_plen                  ; 4  a `*`: the rest doesn't matter
        bmi     .Lm_yes                 ; 2/3
        cpx     #16                     ; 2
        beq     .Lm_yes                 ; 2/3
        lda     rd_name,x               ; 4
        cmp     #$a0                    ; 2
        beq     .Lm_yes                 ; 2/3
.Lm_no:
        clc                             ; 2
        rts                             ; 6
.Lm_yes:
        sec                             ; 2
        rts                             ; 6

; dir_read: rd_count bytes of the listing into rd_addr, for LOAD (src_read in drive.s); rd_count: how many came. A = 0.
dir_read:
        lda     rd_addr                 ; 4
        sta     .Ldr_to+1               ; 4
        lda     rd_addr+1               ; 4
        sta     .Ldr_to+2               ; 4
        lda     #0                      ; 2
        sta     d_k                     ; 4
        sta     d_k+1                   ; 4
.Ldr_byte:
        lda     d_k                     ; 4
        cmp     rd_count                ; 4
        bne     .Ldr_go                 ; 2/3
        lda     d_k+1                   ; 4
        cmp     rd_count+1              ; 4
        beq     .Ldr_done               ; 2/3
.Ldr_go:
        jsr     dir_byte                ; 6
        bcs     .Ldr_done               ; 2/3
.Ldr_to:
        sta     $ffff                   ; 4  patched: where it goes
        inc     .Ldr_to+1               ; 6
        bne     .Ldr_count              ; 2/3
        inc     .Ldr_to+2               ; 6
.Ldr_count:
        inc     d_k                     ; 6
        bne     .Ldr_byte               ; 2/3
        inc     d_k+1                   ; 6
        jmp     .Ldr_byte               ; 3
.Ldr_done:
        lda     d_k                     ; 4
        sta     rd_count                ; 4
        lda     d_k+1                   ; 4
        sta     rd_count+1              ; 4
        lda     #0                      ; 2
        rts                             ; 6

; open_list: OPEN "$" on the channel d_h (its 17 bytes unused): one listing at a time. A = 0, or 70 NO CHANNEL.
open_list:
        lda     d_list                  ; 4
        bmi     .Lol_free               ; 2/3
        lda     #70                     ; 2
        rts                             ; 6
.Lol_free:
        jsr     list_start              ; 6
        lda     d_total                 ; 4  the bytes still to come
        sta     d_dleft                 ; 4
        lda     d_total+1               ; 4
        sta     d_dleft+1               ; 4
        lda     d_total+2               ; 4
        sta     d_dleft+2               ; 4
        ldx     d_h                     ; 4
        stx     d_list                  ; 4
        lda     #$80                    ; 2  reading; its first byte comes to read_list
        sta     h_mode,x                ; 5
        lda     d_sa                    ; 4
        sta     h_sa,x                  ; 5
        lda     #0                      ; 2
        sta     h_off,x                 ; 5
        rts                             ; 6

; read_list: a byte for CHRIN at a page's start of the listing (op_read1): the next page of it (at most 256 bytes, 32
; at a time through bounce) into the drive's page for it, where the resident part reads the rest. The status $40 with
; the last byte, $42 and 13 after it, as from a file.
read_list:
        lda     d_dleft                 ; 4
        ora     d_dleft+1               ; 4
        ora     d_dleft+2               ; 4
        bne     .Lrl_more               ; 2/3
        lda     #$42                    ; 2
        ora     status                  ; 3
        sta     status                  ; 3
        lda     #13                     ; 2
        clc                             ; 2
        rts                             ; 6
.Lrl_more:
        lda     #0                      ; 2
        sta     d_poff                  ; 4
        jsr     dir_byte                ; 6  the first byte: the caller's
        sta     d_byte                  ; 4
        ldx     #0                      ; 2
.Lrl_byte:
        sta     bounce,x                ; 5
        inx                             ; 2
        lda     d_dleft                 ; 4  one less to come
        bne     .Lrl_lo                 ; 2/3
        lda     d_dleft+1               ; 4
        bne     .Lrl_mid                ; 2/3
        dec     d_dleft+2               ; 6
.Lrl_mid:
        dec     d_dleft+1               ; 6
.Lrl_lo:
        dec     d_dleft                 ; 6
        lda     d_dleft                 ; 4
        ora     d_dleft+1               ; 4
        ora     d_dleft+2               ; 4
        beq     .Lrl_last               ; 2/3
        cpx     #32                     ; 2
        bne     .Lrl_next               ; 2/3
        jsr     send                    ; 6  32 more into the page
        ldx     #0                      ; 2
        lda     d_poff                  ; 4
        beq     .Lrl_full               ; 2/3  a whole page, and more to come
.Lrl_next:
        stx     d_k                     ; 4
        jsr     dir_byte                ; 6
        ldx     d_k                     ; 4
        jmp     .Lrl_byte               ; 3
.Lrl_full:
        lda     #$a0                    ; 2  reading, valid; h_lim 0: the page's end
        bne     .Lrl_hot                ; 3
.Lrl_last:
        jsr     send                    ; 6
        ldx     d_poff                  ; 4  the listing ends here in the page (0: at its end)
        lda     #$b0                    ; 2  reading, valid, the last page
.Lrl_hot:
        ldy     d_h                     ; 4
        sta     h_mode,y                ; 5
        txa                             ; 2
        sta     h_lim,y                 ; 5
        lda     #1                      ; 2  the resident part goes on after the first byte
        sta     h_off,y                 ; 5
        jsr     set_hpage               ; 6  the page for it
        lda     h_mode,y                ; 4  the first byte the last?
        and     #$10                    ; 2
        beq     .Lrl_byte1              ; 2/3
        lda     h_lim,y                 ; 4
        cmp     #1                      ; 2
        bne     .Lrl_byte1              ; 2/3
        lda     #$40                    ; 2
        ora     status                  ; 3
        sta     status                  ; 3
.Lrl_byte1:
        lda     d_byte                  ; 4
        clc                             ; 2
        rts                             ; 6

; send: X bytes of bounce into the listing's page at d_poff; d_poff after them. The page each time (and in d_pg for
; set_hpage): dir_byte reads the disk's header and directory through x_page.
send:
        stx     x_len                   ; 4
        lda     #PAGE_LIST              ; 2
        jsr     x_page_at               ; 6
        lda     d_poff                  ; 4
        sta     x_off                   ; 4
        txa                             ; 2
        clc                             ; 2
        adc     d_poff                  ; 4
        sta     d_poff                  ; 4
        lda     #mos16lo(bounce)        ; 2
        sta     x_addr                  ; 4
        lda     #mos16hi(bounce)        ; 2
        sta     x_addr+1                ; 4
        lda     #0                      ; 2  into the expansion
        sta     x_op                    ; 4
        jmp     c64_rd_xfer             ; 3

        .section .ovl.rodata,"a",@progbits
t_head:
        .byte   '"', ' ', 'R', 'D', ' ', '1', 'A', 0
t_free:
        .ascii  "BLOCKS FREE.             "
        .byte   0, 0, 0
t_types:
        .ascii  "DELSEQPRGUSRREL"

        .section .ovl.bss,"aw",@nobits
        .globl  d_total
d_total:
        .space  3                       ; the listing's length
d_blk:
        .space  2
d_k:
        .space  2
d_poff:
        .space  1
