; c64-expansion: the RAM disk's core in 6502 (ADR 0083, addenda 1 and 2). The format is described in ramdisk.rs:
; block 0 the header, the table of links from block 1 (2 bytes a block: 0 free, $FFFF the end of a chain), the
; directory a chain of blocks with 8 entries of 32 bytes (0 the type, 1-2 the first block, 3-5 the length, 16-31 the
; name in PETSCII with $A0 after it).
;
; Everything goes through the control block c64_rd (Rust's `Control` has its first 32 bytes): the disk (where its
; block 0 is, as a page of the expansion; its blocks; its directory's first block; REU or GeoRAM), the arguments, and a
; pointer to a channel: an open file's 17 bytes, which each routine copies in (ch_load) and back (ch_save). Each
; routine returns 0 or an error in A: 1 not found, 2 exists, 3 disk full, 4 damaged.
;
; The bytes move through two routines that the program provides: c64_rd_reu_go (A: 0 into the REU, 1 out of it, with
; its registers set) and c64_rd_geo (X_PAGE, X_OFF, X_LEN, X_ADDR, X_OP). The library's are at the end of this file
; and reach RAM under the ROMs and the chips (rd_ram); the KERNAL driver brings its own.
;
; A transfer never crosses a page of the expansion, so an REU's 19-bit counter never carries into another bank.
; Zero page: __rc14/__rc15 (the channel pointer), nothing else; the library's GeoRAM routine uses c64_xp_copy (__rc2 to
; __rc13). Cycle counts: 6502, without page crossings; `jsr` 6 and `rts` 6 counted where they are written.

        .include "imag.inc"

; The control block. The first 32 bytes are Rust's.
        .section .bss.c64_rd,"aw",@nobits
        .globl  c64_rd
c64_rd:
        .space  151

        .set    rd_base,    c64_rd+0    ; u16: block 0 as a page of the expansion
        .set    rd_blocks,  c64_rd+2    ; u16
        .set    rd_dir,     c64_rd+4    ; u16: the directory's first block
        .set    rd_kind,    c64_rd+6    ; 0 REU, 1 GeoRAM
        .set    rd_ram,     c64_rd+7    ; library: the C64 side is RAM, also under the ROMs and the chips
        .set    rd_ch,      c64_rd+8    ; u16: the channel
        .set    rd_addr,    c64_rd+10   ; u16: C64 address for read and write
        .set    rd_count,   c64_rd+12   ; u16: bytes wanted; afterwards, bytes moved
        .set    rd_name,    c64_rd+14   ; 16: a name, PETSCII, $A0 after it; or a pattern
        .set    rd_nlen,    c64_rd+30   ; the pattern's bytes before a `*`; bit 7: it ends with `*`
        .set    rd_type,    c64_rd+31   ; type of a new file ($01 SEQ, $02 PRG, $03 USR)
        .set    x_page,     c64_rd+32   ; u16: a transfer's page of the expansion
        .set    x_off,      c64_rd+34   ;      its first byte in the page
        .set    x_len,      c64_rd+35   ;      its length, 0 meaning 256
        .set    x_addr,     c64_rd+36   ; u16: its C64 address
        .set    x_op,       c64_rd+38   ;      0 into the expansion, 1 out of it
        .set    c_entry,    c64_rd+39   ; the channel's copy, 17 bytes: u16 its entry's directory block,
        .set    c_slot,     c64_rd+41   ;   the entry's place in the block (0, 32, ... 224),
        .set    c_kind,     c64_rd+42   ;   the type byte (bit 7: finished),
        .set    c_first,    c64_rd+43   ;   u16 the first block (0: none yet),
        .set    c_block,    c64_rd+45   ;   u16 the block where it is (0: none chosen yet),
        .set    c_index,    c64_rd+47   ;   u16 that block's number in the file,
        .set    c_len,      c64_rd+49   ;   3 bytes its length,
        .set    c_at,       c64_rd+52   ;   3 bytes the place of the next byte,
        .set    c_written,  c64_rd+55   ;   written to: the entry needs the length when it is closed
        .set    t_link,     c64_rd+56   ; u16: a link read or to be written
        .set    t_head,     c64_rd+58   ; 4: the header's free blocks (u16) and where to look for one (u16)
        .set    t_b,        c64_rd+62   ; u16
        .set    t_left,     c64_rd+64   ; u16
        .set    t_n,        c64_rd+66
        .set    t_freeblk,  c64_rd+67   ; u16: find: the first free entry's block (0: none)
        .set    t_freeslot, c64_rd+69
        .set    t_last,     c64_rd+70   ; u16: find: the directory's last block
        .set    t_fill,     c64_rd+72   ; the value of a fill
        .set    t_moved,    c64_rd+73   ; u16
        .set    t_low,      c64_rd+75   ; u16: free_chain: the lowest block freed
        .set    t_next,     c64_rd+77   ; u16
        .set    t_addr,     c64_rd+79   ; u16
        .set    t_op,       c64_rd+81
        .set    t_rest,     c64_rd+82   ; u16
        .set    t_g,        c64_rd+84
        .set    t_p,        c64_rd+85   ; library GeoRAM: P and $01 from c64_xp_enter
        .set    t_01,       c64_rd+86
        .set    buf,        c64_rd+87   ; 64 bytes: an entry, 32 links of the table, the header
        ; 87 + 64 = 151

        .set    ERR_NOT_FOUND, 1
        .set    ERR_EXISTS,    2
        .set    ERR_FULL,      3
        .set    ERR_DAMAGED,   4

        .section .text.c64_rd,"ax",@progbits

; ---- moving bytes ------------------------------------------------------------------------------------------------

; xfer: X_LEN bytes (0 = 256) between X_ADDR and the expansion's page X_PAGE from X_OFF; X_OP 0 = into it, 1 = out.
xfer:
        lda     rd_kind         ; 4
        bne     .Lx_geo         ; 2/3
        lda     x_addr          ; 4
        sta     $df02           ; 4  C64 address
        lda     x_addr+1        ; 4
        sta     $df03           ; 4
        lda     x_off           ; 4
        sta     $df04           ; 4  REU address: the byte in the page,
        lda     x_page          ; 4
        sta     $df05           ; 4  the page,
        lda     x_page+1        ; 4
        sta     $df06           ; 4  the bank
        ldx     #0              ; 2
        lda     x_len           ; 4
        sta     $df07           ; 4  length
        bne     .Lx_short       ; 2/3
        inx                     ; 2  0 is 256
.Lx_short:
        stx     $df08           ; 4
        lda     x_op            ; 4
        jmp     c64_rd_reu_go   ; 3  = 79 to the start
.Lx_geo:
        jmp     c64_rd_geo      ; 3

; go_fetch, go_stash: X_LEN = A, then xfer out of the expansion or into it. X_PAGE, X_OFF and X_ADDR are set.
go_fetch:
        sta     x_len           ; 4
        lda     #1              ; 2
        sta     x_op            ; 4
        jmp     xfer            ; 3
go_stash:
        sta     x_len           ; 4
        lda     #0              ; 2
        sta     x_op            ; 4
        jmp     xfer            ; 3

; to_buf: X_ADDR = buf. Keeps A, X, Y.
to_buf:
        pha                     ; 3
        lda     #mos16lo(buf)   ; 2
        sta     x_addr          ; 4
        lda     #mos16hi(buf)   ; 2
        sta     x_addr+1        ; 4
        pla                     ; 4
        rts                     ; 6

; at_block: X_PAGE = rd_base + block (A low, X high), X_OFF = 0.
at_block:
        clc                     ; 2
        adc     rd_base         ; 4
        sta     x_page          ; 4
        txa                     ; 2
        adc     rd_base+1       ; 4
        sta     x_page+1        ; 4
        lda     #0              ; 2
        sta     x_off           ; 4
        rts                     ; 6

; geo_select: the GeoRAM's window shows page X_PAGE: $DFFE = page & 63, $DFFF = page >> 6.
geo_select:
        lda     x_page          ; 4
        sta     t_g             ; 4
        lda     x_page+1        ; 4
        asl     t_g             ; 6
        rol     a               ; 2
        asl     t_g             ; 6
        rol     a               ; 2  (page << 2) >> 8 = page >> 6
        sta     $dfff           ; 4
        lda     x_page          ; 4
        and     #63             ; 2
        sta     $dffe           ; 4
        rts                     ; 6

; fill: X_LEN bytes (0 = 256) of page X_PAGE from X_OFF get the value in t_fill. An REU copies the one byte over and
; over (its C64 address held: $DF0A bit 7); a GeoRAM's window is written by the processor.
fill:
        lda     rd_kind         ; 4
        bne     .Lf_geo         ; 2/3
        lda     #mos16lo(t_fill) ; 2
        sta     x_addr          ; 4
        lda     #mos16hi(t_fill) ; 2
        sta     x_addr+1        ; 4
        lda     #$80            ; 2
        sta     $df0a           ; 4  the C64 address stays
        lda     x_len           ; 4
        jsr     go_stash        ; 6
        lda     #0              ; 2
        sta     $df0a           ; 4
        rts                     ; 6
.Lf_geo:
        jsr     geo_select      ; 6
        ldy     x_off           ; 4
        ldx     x_len           ; 4  bytes left, 0 = 256
        lda     t_fill          ; 4
.Lf_byte:
        sta     $de00,y         ; 5
        iny                     ; 2
        dex                     ; 2
        bne     .Lf_byte        ; 3 = 12 a byte
        rts                     ; 6

; ---- the header and the table ------------------------------------------------------------------------------------

; head_read, head_write: the header's free blocks and hint (its bytes 10-13) and t_head.
head_read:
        jsr     head_place      ; 6
        lda     #4              ; 2
        jmp     go_fetch        ; 3
head_write:
        jsr     head_place      ; 6
        lda     #4              ; 2
        jmp     go_stash        ; 3
head_place:
        lda     #0              ; 2
        tax                     ; 2
        jsr     at_block        ; 6
        lda     #10             ; 2
        sta     x_off           ; 4
        lda     #mos16lo(t_head) ; 2
        sta     x_addr          ; 4
        lda     #mos16hi(t_head) ; 2
        sta     x_addr+1        ; 4
        rts                     ; 6

; link_place: X_PAGE, X_OFF of the table's entry for block A (low), X (high): page 1 + block / 128, byte (block * 2)
; & 255. X_ADDR = t_link.
link_place:
        asl     a               ; 2  low * 2; C = its bit 7
        sta     x_off           ; 4
        txa                     ; 2
        rol     a               ; 2  block >> 7, low byte; C = bit 8
        tax                     ; 2
        lda     #0              ; 2
        rol     a               ; 2
        tay                     ; 2  bit 8
        txa                     ; 2
        sec                     ; 2  + 1: the table begins at block 1
        adc     rd_base         ; 4
        sta     x_page          ; 4
        tya                     ; 2
        adc     rd_base+1       ; 4
        sta     x_page+1        ; 4
        lda     #mos16lo(t_link) ; 2
        sta     x_addr          ; 4
        lda     #mos16hi(t_link) ; 2
        sta     x_addr+1        ; 4
        rts                     ; 6

; link_get: the link of block A/X, in A/X (and t_link).
link_get:
        jsr     link_place      ; 6
        lda     #2              ; 2
        jsr     go_fetch        ; 6
        lda     t_link          ; 4
        ldx     t_link+1        ; 4
        rts                     ; 6

; link_set: the link of block A/X becomes t_link.
link_set:
        jsr     link_place      ; 6
        lda     #2              ; 2
        jmp     go_stash        ; 3

; alloc: a free block, now the end of a chain: C clear and A/X; C set if the disk is full. The header's free blocks
; one less, its hint the block after it. The table is read 32 links at a time from the hint on, round to the start.
alloc:
        jsr     head_read       ; 6
        lda     t_head          ; 4
        ora     t_head+1        ; 4
        bne     .La_some        ; 2/3
        sec                     ; 2
        rts                     ; 6
.La_some:
        lda     t_head+2        ; 4  from the hint
        sta     t_b             ; 4
        lda     t_head+3        ; 4
        sta     t_b+1           ; 4
        lda     rd_blocks       ; 4  at most all blocks
        sta     t_left          ; 4
        lda     rd_blocks+1     ; 4
        sta     t_left+1        ; 4
.La_piece:
        lda     t_left          ; 4
        ora     t_left+1        ; 4
        bne     .La_more        ; 2/3
        jmp     .La_none        ; 3
.La_more:
        lda     t_b             ; 4  beyond the last block: round to 0
        cmp     rd_blocks       ; 4
        lda     t_b+1           ; 4
        sbc     rd_blocks+1     ; 4
        bcc     .La_in          ; 2/3
        lda     #0              ; 2
        sta     t_b             ; 4
        sta     t_b+1           ; 4
.La_in:
        lda     t_b             ; 4  n: up to the end of this page of the table (128 - (b & 127)),
        and     #127            ; 2
        eor     #127            ; 2
        clc                     ; 2
        adc     #1              ; 2
        cmp     #32             ; 2  at most 32,
        bcc     .La_n32         ; 2/3
        lda     #32             ; 2
.La_n32:
        sta     t_n             ; 4
        lda     rd_blocks       ; 4  at most the blocks after b,
        sec                     ; 2
        sbc     t_b             ; 4
        tax                     ; 2
        lda     rd_blocks+1     ; 4
        sbc     t_b+1           ; 4
        bne     .La_nb          ; 2/3  256 or more
        cpx     t_n             ; 4
        bcs     .La_nb          ; 2/3
        stx     t_n             ; 4
.La_nb:
        lda     t_left+1        ; 4  at most what is left to look at
        bne     .La_nl          ; 2/3
        lda     t_left          ; 4
        cmp     t_n             ; 4
        bcs     .La_nl          ; 2/3
        sta     t_n             ; 4
.La_nl:
        lda     t_b             ; 4
        ldx     t_b+1           ; 4
        jsr     link_place      ; 6
        jsr     to_buf          ; 6
        lda     t_n             ; 4
        asl     a               ; 2  2 bytes a link, at most 64
        jsr     go_fetch        ; 6
        ldy     #0              ; 2
.La_look:
        lda     buf,y           ; 4
        ora     buf+1,y         ; 4
        beq     .La_found       ; 2/3
        iny                     ; 2
        iny                     ; 2
        tya                     ; 2
        lsr     a               ; 2
        cmp     t_n             ; 4
        bcc     .La_look        ; 3 = 25 a link
        lda     t_b             ; 4  the next piece
        clc                     ; 2
        adc     t_n             ; 4
        sta     t_b             ; 4
        bcc     .La_b           ; 2/3
        inc     t_b+1           ; 6
.La_b:
        lda     t_left          ; 4
        sec                     ; 2
        sbc     t_n             ; 4
        sta     t_left          ; 4
        bcs     .La_again       ; 2/3
        dec     t_left+1        ; 6
.La_again:
        jmp     .La_piece       ; 3
.La_found:
        tya                     ; 2  the block: b + y / 2
        lsr     a               ; 2
        clc                     ; 2
        adc     t_b             ; 4
        sta     t_b             ; 4
        bcc     .La_end         ; 2/3
        inc     t_b+1           ; 6
.La_end:
        lda     #$ff            ; 2  the end of a chain
        sta     t_link          ; 4
        sta     t_link+1        ; 4
        lda     t_b             ; 4
        ldx     t_b+1           ; 4
        jsr     link_set        ; 6
        lda     t_head          ; 4  one free block less
        bne     .La_dec         ; 2/3
        dec     t_head+1        ; 6
.La_dec:
        dec     t_head          ; 6
        lda     t_b             ; 4  look after it next time
        clc                     ; 2
        adc     #1              ; 2
        sta     t_head+2        ; 4
        lda     t_b+1           ; 4
        adc     #0              ; 2
        sta     t_head+3        ; 4
        jsr     head_write      ; 6
        lda     t_b             ; 4
        ldx     t_b+1           ; 4
        clc                     ; 2
        rts                     ; 6
.La_none:
        lda     #0              ; 2  the count was wrong: nothing is free
        sta     t_head          ; 4
        sta     t_head+1        ; 4
        jsr     head_write      ; 6
        sec                     ; 2
        rts                     ; 6

; free_chain: frees the chain from block A/X (0: nothing), up to its end, a block 0 or one beyond the disk. The
; header's free blocks more, its hint the lowest block freed if that is lower.
free_chain:
        sta     t_b             ; 4
        stx     t_b+1           ; 4
        ora     t_b+1           ; 4
        bne     .Lfc_some       ; 2/3
        rts                     ; 6
.Lfc_some:
        jsr     head_read       ; 6
        lda     t_b             ; 4
        sta     t_low           ; 4
        lda     t_b+1           ; 4
        sta     t_low+1         ; 4
.Lfc_block:
        lda     t_b             ; 4  the end, $FFFF
        and     t_b+1           ; 4
        cmp     #$ff            ; 2
        beq     .Lfc_done       ; 2/3
        lda     t_b             ; 4  0
        ora     t_b+1           ; 4
        beq     .Lfc_done       ; 2/3
        lda     t_b             ; 4  beyond the disk
        cmp     rd_blocks       ; 4
        lda     t_b+1           ; 4
        sbc     rd_blocks+1     ; 4
        bcs     .Lfc_done       ; 2/3
        lda     t_b             ; 4
        ldx     t_b+1           ; 4
        jsr     link_get        ; 6  the place of its link stays set
        sta     t_next          ; 4
        stx     t_next+1        ; 4
        lda     #0              ; 2
        sta     t_link          ; 4
        sta     t_link+1        ; 4
        lda     #2              ; 2
        jsr     go_stash        ; 6  free
        inc     t_head          ; 6
        bne     .Lfc_count      ; 2/3
        inc     t_head+1        ; 6
.Lfc_count:
        lda     t_b             ; 4  the lowest
        cmp     t_low           ; 4
        lda     t_b+1           ; 4
        sbc     t_low+1         ; 4
        bcs     .Lfc_next       ; 2/3
        lda     t_b             ; 4
        sta     t_low           ; 4
        lda     t_b+1           ; 4
        sta     t_low+1         ; 4
.Lfc_next:
        lda     t_next          ; 4
        sta     t_b             ; 4
        lda     t_next+1        ; 4
        sta     t_b+1           ; 4
        jmp     .Lfc_block      ; 3
.Lfc_done:
        lda     t_low           ; 4  the hint: lower, if the lowest is
        cmp     t_head+2        ; 4
        lda     t_low+1         ; 4
        sbc     t_head+3        ; 4
        bcs     .Lfc_write      ; 2/3
        lda     t_low           ; 4
        sta     t_head+2        ; 4
        lda     t_low+1         ; 4
        sta     t_head+3        ; 4
.Lfc_write:
        jmp     head_write      ; 3

; ---- channels and the directory ----------------------------------------------------------------------------------

; ch_load, ch_save: the channel at rd_ch to c_entry ... c_written and back (17 bytes).
ch_load:
        jsr     ch_pointer      ; 6
.Lcl_byte:
        lda     (__rc14),y      ; 5
        sta     c_entry,y       ; 5
        dey                     ; 2
        bpl     .Lcl_byte       ; 3 = 15 a byte
        rts                     ; 6
ch_save:
        jsr     ch_pointer      ; 6
.Lcs_byte:
        lda     c_entry,y       ; 4
        sta     (__rc14),y      ; 6
        dey                     ; 2
        bpl     .Lcs_byte       ; 3 = 15 a byte
        rts                     ; 6
ch_pointer:
        lda     rd_ch           ; 4
        sta     __rc14          ; 3
        lda     rd_ch+1         ; 4
        sta     __rc15          ; 3
        ldy     #16             ; 2
        rts                     ; 6

; entry_place: X_PAGE, X_OFF of the channel's entry; X_ADDR = buf.
entry_place:
        lda     c_entry         ; 4
        ldx     c_entry+1       ; 4
        jsr     at_block        ; 6
        lda     c_slot          ; 4
        sta     x_off           ; 4
        jmp     to_buf          ; 3

; entry_read, entry_write: the channel's entry (32 bytes) and buf.
entry_read:
        jsr     entry_place     ; 6
        lda     #32             ; 2
        jmp     go_fetch        ; 3
entry_write:
        jsr     entry_place     ; 6
        lda     #32             ; 2
        jmp     go_stash        ; 3

; matches: C set if the name in buf + 16 fits rd_name, rd_nlen.
matches:
        lda     rd_nlen         ; 4
        and     #$7f            ; 2
        sta     t_n             ; 4
        ldx     #0              ; 2
.Lm_char:
        cpx     t_n             ; 4
        beq     .Lm_end         ; 2/3
        lda     buf+16,x        ; 4
        cmp     rd_name,x       ; 4
        bne     .Lm_no          ; 2/3
        inx                     ; 2
        bne     .Lm_char        ; 3 = 21 a character
.Lm_end:
        bit     rd_nlen         ; 4  a `*`: the rest doesn't matter
        bmi     .Lm_yes         ; 2/3
        cpx     #16             ; 2
        beq     .Lm_yes         ; 2/3
        lda     buf+16,x        ; 4  otherwise the name ends here
        cmp     #$a0            ; 2
        beq     .Lm_yes         ; 2/3
.Lm_no:
        clc                     ; 2
        rts                     ; 6
.Lm_yes:
        sec                     ; 2
        rts                     ; 6

; find: the first entry whose name fits rd_name: A = 0, the channel (c_*) the file's from its start; A = 1 if there is
; none. On the way: t_freeblk/t_freeslot, the first free entry (t_freeblk 0: none); t_last, the directory's last block.
find:
        lda     #0              ; 2
        sta     t_freeblk       ; 4
        sta     t_freeblk+1     ; 4
        lda     rd_dir          ; 4
        sta     c_entry         ; 4
        lda     rd_dir+1        ; 4
        sta     c_entry+1       ; 4
.Lfd_block:
        lda     #0              ; 2
        sta     c_slot          ; 4
.Lfd_slot:
        jsr     entry_read      ; 6
        lda     buf             ; 4
        bne     .Lfd_used       ; 2/3
        lda     t_freeblk       ; 4  free: the first one is kept
        ora     t_freeblk+1     ; 4
        bne     .Lfd_next       ; 2/3
        lda     c_entry         ; 4
        sta     t_freeblk       ; 4
        lda     c_entry+1       ; 4
        sta     t_freeblk+1     ; 4
        lda     c_slot          ; 4
        sta     t_freeslot      ; 4
        jmp     .Lfd_next       ; 3
.Lfd_used:
        jsr     matches         ; 6
        bcc     .Lfd_next       ; 2/3
        jsr     entry_fields    ; 6
        lda     #0              ; 2
        rts                     ; 6
.Lfd_next:
        lda     c_slot          ; 4
        clc                     ; 2
        adc     #32             ; 2
        sta     c_slot          ; 4
        bcc     .Lfd_slot       ; 2/3  8 entries: the 9th carries
        lda     c_entry         ; 4
        sta     t_last          ; 4
        ldx     c_entry+1       ; 4
        stx     t_last+1        ; 4
        jsr     link_get        ; 6
        sta     c_entry         ; 4
        stx     c_entry+1       ; 4
        cmp     #$ff            ; 2
        bne     .Lfd_block      ; 2/3
        cpx     #$ff            ; 2
        bne     .Lfd_block      ; 2/3
        lda     #ERR_NOT_FOUND  ; 2
        rts                     ; 6

; entry_fields: the channel takes type, first block and length from the entry in buf, and starts at 0.
entry_fields:
        lda     buf             ; 4
        sta     c_kind          ; 4
        lda     buf+1           ; 4
        sta     c_first         ; 4
        lda     buf+2           ; 4
        sta     c_first+1       ; 4
        ldx     #10             ; 2  c_block to c_written
        lda     #0              ; 2
.Lef_zero:
        sta     c_block,x       ; 5  (c_len too, set below)
        dex                     ; 2
        bpl     .Lef_zero       ; 3
        lda     buf+3           ; 4
        sta     c_len           ; 4
        lda     buf+4           ; 4
        sta     c_len+1         ; 4
        lda     buf+5           ; 4
        sta     c_len+2         ; 4
        rts                     ; 6

; ---- what Rust calls: u8 c64_rd_*(), with the control block filled ---------------------------------------------

; c64_rd_find: the channel gets the file whose name fits rd_name/rd_nlen. 0 or ERR_NOT_FOUND.
        .globl  c64_rd_find
c64_rd_find:
        jsr     find            ; 6
        pha                     ; 3
        jsr     ch_save         ; 6
        pla                     ; 4
        rts                     ; 6

; c64_rd_create: a new file called rd_name (no `*`) of type rd_type, unfinished; the channel writes it from its start.
; ERR_EXISTS, ERR_FULL (the directory needed a block).
        .globl  c64_rd_create
c64_rd_create:
        lda     #16             ; 2  the whole name
        sta     rd_nlen         ; 4
        jsr     find            ; 6
        cmp     #0              ; 2
        bne     .Lc_new         ; 2/3
        lda     #ERR_EXISTS     ; 2
        rts                     ; 6
.Lc_new:
        lda     t_freeblk       ; 4
        ora     t_freeblk+1     ; 4
        beq     .Lc_grow        ; 2/3
        lda     t_freeblk       ; 4
        sta     c_entry         ; 4
        lda     t_freeblk+1     ; 4
        sta     c_entry+1       ; 4
        lda     t_freeslot      ; 4
        sta     c_slot          ; 4
        jmp     .Lc_write       ; 3
.Lc_grow:
        jsr     alloc           ; 6  a new block for the directory
        bcc     .Lc_block       ; 2/3
        lda     #ERR_FULL       ; 2
        rts                     ; 6
.Lc_block:
        sta     c_entry         ; 4
        stx     c_entry+1       ; 4
        sta     t_link          ; 4  behind the last one
        stx     t_link+1        ; 4
        jsr     at_block        ; 6
        lda     #0              ; 2
        sta     c_slot          ; 4
        sta     t_fill          ; 4
        sta     x_len           ; 4  256
        jsr     fill            ; 6  empty
        lda     c_entry         ; 4
        sta     t_link          ; 4
        lda     c_entry+1       ; 4
        sta     t_link+1        ; 4
        lda     t_last          ; 4
        ldx     t_last+1        ; 4
        jsr     link_set        ; 6
.Lc_write:
        ldx     #31             ; 2  type, zeros, the name
        lda     #0              ; 2
.Lc_zero:
        sta     buf,x           ; 5
        dex                     ; 2
        bpl     .Lc_zero        ; 3
        ldx     #15             ; 2
.Lc_name:
        lda     rd_name,x       ; 4
        sta     buf+16,x        ; 5
        dex                     ; 2
        bpl     .Lc_name        ; 3
        lda     rd_type         ; 4
        sta     buf             ; 4
        jsr     entry_write     ; 6
        jsr     entry_fields    ; 6  an empty file from its start
        lda     #1              ; 2
        sta     c_written       ; 4
        jsr     ch_save         ; 6
        lda     #0              ; 2
        rts                     ; 6

; c64_rd_close: if the channel wrote, its entry gets the length and bit 7 of the type (finished). 0.
        .globl  c64_rd_close
c64_rd_close:
        jsr     ch_load         ; 6
        lda     c_written       ; 4
        beq     .Lcl_done       ; 2/3
        jsr     entry_place     ; 6
        lda     c_kind          ; 4
        ora     #$80            ; 2
        sta     c_kind          ; 4
        sta     buf             ; 4
        lda     c_first         ; 4
        sta     buf+1           ; 4
        lda     c_first+1       ; 4
        sta     buf+2           ; 4
        lda     c_len           ; 4
        sta     buf+3           ; 4
        lda     c_len+1         ; 4
        sta     buf+4           ; 4
        lda     c_len+2         ; 4
        sta     buf+5           ; 4
        lda     #6              ; 2
        jsr     go_stash        ; 6
        lda     #0              ; 2
        sta     c_written       ; 4
        jsr     ch_save         ; 6
.Lcl_done:
        lda     #0              ; 2
        rts                     ; 6

; c64_rd_delete: the channel's file (from c64_rd_find) is gone: its entry emptied, its blocks free. 0.
        .globl  c64_rd_delete
c64_rd_delete:
        jsr     ch_load         ; 6
        ldx     #31             ; 2
        lda     #0              ; 2
.Ld_zero:
        sta     buf,x           ; 5
        dex                     ; 2
        bpl     .Ld_zero        ; 3
        jsr     entry_write     ; 6
        lda     c_first         ; 4
        ldx     c_first+1       ; 4
        jsr     free_chain      ; 6
        lda     #0              ; 2
        rts                     ; 6

; c64_rd_name: the channel's file gets the name rd_name. 0.
        .globl  c64_rd_name
c64_rd_name:
        jsr     ch_load         ; 6
        jsr     entry_place     ; 6
        lda     x_off           ; 4
        clc                     ; 2
        adc     #16             ; 2
        sta     x_off           ; 4
        lda     #mos16lo(rd_name) ; 2
        sta     x_addr          ; 4
        lda     #mos16hi(rd_name) ; 2
        sta     x_addr+1        ; 4
        lda     #16             ; 2
        jsr     go_stash        ; 6
        lda     #0              ; 2
        rts                     ; 6

; c64_rd_next: the directory, one file after the other. The channel is the place: c_entry the block, c_slot the entry
; in it, to be looked at next (Rust starts with the directory's first block and 0). The next file's type, first block
; and length go into the channel, its name into rd_name: 0. ERR_NOT_FOUND after the last one.
        .globl  c64_rd_next
c64_rd_next:
        jsr     ch_load         ; 6
.Ln_entry:
        lda     c_entry         ; 4  the end of the chain
        and     c_entry+1       ; 4
        cmp     #$ff            ; 2
        beq     .Ln_end         ; 2/3
        jsr     entry_read      ; 6
        lda     c_slot          ; 4  on to the next entry, now
        clc                     ; 2
        adc     #32             ; 2
        sta     c_slot          ; 4
        bcc     .Ln_same        ; 2/3
        lda     c_entry         ; 4
        ldx     c_entry+1       ; 4
        jsr     link_get        ; 6
        sta     c_entry         ; 4
        stx     c_entry+1       ; 4
.Ln_same:
        lda     buf             ; 4
        beq     .Ln_entry       ; 2/3  free
        ldx     #15             ; 2
.Ln_name:
        lda     buf+16,x        ; 4
        sta     rd_name,x       ; 5
        dex                     ; 2
        bpl     .Ln_name        ; 3
        lda     buf             ; 4  type, first block, length; the place stays
        sta     c_kind          ; 4
        lda     buf+1           ; 4
        sta     c_first         ; 4
        lda     buf+2           ; 4
        sta     c_first+1       ; 4
        lda     buf+3           ; 4
        sta     c_len           ; 4
        lda     buf+4           ; 4
        sta     c_len+1         ; 4
        lda     buf+5           ; 4
        sta     c_len+2         ; 4
        jsr     ch_save         ; 6
        lda     #0              ; 2
        rts                     ; 6
.Ln_end:
        lda     #ERR_NOT_FOUND  ; 2
        rts                     ; 6

; c64_rd_read, c64_rd_write: rd_count bytes between the file (from c_at on) and rd_addr; afterwards rd_count says how
; many moved. Reading stops at the end of the file; writing goes on past it, and adds blocks. 0, ERR_FULL, ERR_DAMAGED.
        .globl  c64_rd_read
c64_rd_read:
        lda     #1              ; 2
        bne     rw              ; 3
        .globl  c64_rd_write
c64_rd_write:
        lda     #0              ; 2
rw:
        sta     t_op            ; 4
        jsr     ch_load         ; 6
        lda     #0              ; 2
        sta     t_moved         ; 4
        sta     t_moved+1       ; 4
        lda     rd_addr         ; 4
        sta     t_addr          ; 4
        lda     rd_addr+1       ; 4
        sta     t_addr+1        ; 4
        lda     t_op            ; 4
        beq     .Lrw_mark       ; 2/3
        lda     c_len           ; 4  reading: no more than is left
        sec                     ; 2
        sbc     c_at            ; 4
        sta     t_rest          ; 4
        lda     c_len+1         ; 4
        sbc     c_at+1          ; 4
        sta     t_rest+1        ; 4
        lda     c_len+2         ; 4
        sbc     c_at+2          ; 4
        bne     .Lrw_bytes      ; 2/3  64 KB or more
        lda     t_rest          ; 4
        cmp     rd_count        ; 4
        lda     t_rest+1        ; 4
        sbc     rd_count+1      ; 4
        bcs     .Lrw_bytes      ; 2/3
        lda     t_rest          ; 4
        sta     rd_count        ; 4
        lda     t_rest+1        ; 4
        sta     rd_count+1      ; 4
        jmp     .Lrw_bytes      ; 3
.Lrw_mark:
        lda     c_written       ; 4  writing: unfinished until it is closed
        bne     .Lrw_bytes      ; 2/3
        lda     rd_count        ; 4
        ora     rd_count+1      ; 4
        beq     .Lrw_bytes      ; 2/3
        jsr     entry_place     ; 6
        lda     c_kind          ; 4
        and     #$7f            ; 2
        sta     c_kind          ; 4
        sta     buf             ; 4
        lda     #1              ; 2
        jsr     go_stash        ; 6
        lda     #1              ; 2
        sta     c_written       ; 4
.Lrw_bytes:
        lda     rd_count        ; 4
        ora     rd_count+1      ; 4
        bne     .Lrw_go         ; 2/3
        jmp     .Lrw_ok         ; 3
.Lrw_go:
        jsr     seek_block      ; 6
        bcc     .Lrw_in         ; 2/3
        jmp     .Lrw_end        ; 3  an error in A
.Lrw_in:
        jsr     at_block        ; 6
        lda     c_at            ; 4
        sta     x_off           ; 4
        lda     #0              ; 2  n: the rest of the block (0: 256) ...
        sec                     ; 2
        sbc     c_at            ; 4
        sta     t_n             ; 4
        lda     rd_count+1      ; 4  ... or less, if fewer are wanted
        bne     .Lrw_n          ; 2/3
        lda     t_n             ; 4
        beq     .Lrw_count      ; 2/3
        lda     rd_count        ; 4
        cmp     t_n             ; 4
        bcs     .Lrw_n          ; 2/3
.Lrw_count:
        lda     rd_count        ; 4
        sta     t_n             ; 4
.Lrw_n:
        lda     t_n             ; 4
        sta     x_len           ; 4
        lda     t_addr          ; 4
        sta     x_addr          ; 4
        lda     t_addr+1        ; 4
        sta     x_addr+1        ; 4
        lda     t_op            ; 4
        sta     x_op            ; 4
        jsr     xfer            ; 6
        ldx     #0              ; 2  X: n's high byte
        lda     t_n             ; 4
        bne     .Lrw_add        ; 2/3
        inx                     ; 2
.Lrw_add:
        clc                     ; 2  at += n
        adc     c_at            ; 4
        sta     c_at            ; 4
        txa                     ; 2
        adc     c_at+1          ; 4
        sta     c_at+1          ; 4
        lda     c_at+2          ; 4
        adc     #0              ; 2
        sta     c_at+2          ; 4
        lda     t_addr          ; 4  addr += n
        clc                     ; 2
        adc     t_n             ; 4
        sta     t_addr          ; 4
        txa                     ; 2
        adc     t_addr+1        ; 4
        sta     t_addr+1        ; 4
        lda     t_moved         ; 4  moved += n
        clc                     ; 2
        adc     t_n             ; 4
        sta     t_moved         ; 4
        txa                     ; 2
        adc     t_moved+1       ; 4
        sta     t_moved+1       ; 4
        stx     t_g             ; 4  count -= n
        lda     rd_count        ; 4
        sec                     ; 2
        sbc     t_n             ; 4
        sta     rd_count        ; 4
        lda     rd_count+1      ; 4
        sbc     t_g             ; 4
        sta     rd_count+1      ; 4
        lda     t_op            ; 4  writing past the end: longer
        bne     .Lrw_next       ; 2/3
        lda     c_len           ; 4
        cmp     c_at            ; 4
        lda     c_len+1         ; 4
        sbc     c_at+1          ; 4
        lda     c_len+2         ; 4
        sbc     c_at+2          ; 4
        bcc     .Lrw_longer     ; 2/3
.Lrw_next:
        jmp     .Lrw_bytes      ; 3
.Lrw_longer:
        lda     c_at            ; 4
        sta     c_len           ; 4
        lda     c_at+1          ; 4
        sta     c_len+1         ; 4
        lda     c_at+2          ; 4
        sta     c_len+2         ; 4
        jmp     .Lrw_bytes      ; 3
.Lrw_ok:
        lda     #0              ; 2
.Lrw_end:
        pha                     ; 3
        lda     t_moved         ; 4
        sta     rd_count        ; 4
        lda     t_moved+1       ; 4
        sta     rd_count+1      ; 4
        jsr     ch_save         ; 6
        pla                     ; 4
        rts                     ; 6

; seek_block: the block with the file's bytes from (c_at >> 8) * 256, in A/X with C clear; a new one at the end when
; writing (a file without blocks gets its first). C set and an error in A: ERR_FULL, ERR_DAMAGED.
seek_block:
        lda     c_first         ; 4
        ora     c_first+1       ; 4
        bne     .Ls_have        ; 2/3
        jsr     alloc           ; 6  its first block (only writing gets here)
        bcc     .Ls_first       ; 2/3
        jmp     .Ls_full        ; 3
.Ls_first:
        sta     c_first         ; 4
        stx     c_first+1       ; 4
        jsr     entry_place     ; 6  into its entry
        inc     x_off           ; 6
        lda     #mos16lo(c_first) ; 2
        sta     x_addr          ; 4
        lda     #mos16hi(c_first) ; 2
        sta     x_addr+1        ; 4
        lda     #2              ; 2
        jsr     go_stash        ; 6
.Ls_have:
        lda     c_block         ; 4
        ora     c_block+1       ; 4
        beq     .Ls_start       ; 2/3
        lda     c_at+1          ; 4  further back than the block it has: from the start
        cmp     c_index         ; 4
        lda     c_at+2          ; 4
        sbc     c_index+1       ; 4
        bcs     .Ls_walk        ; 2/3
.Ls_start:
        lda     c_first         ; 4
        sta     c_block         ; 4
        lda     c_first+1       ; 4
        sta     c_block+1       ; 4
        lda     #0              ; 2
        sta     c_index         ; 4
        sta     c_index+1       ; 4
.Ls_walk:
        lda     c_index         ; 4
        cmp     c_at+1          ; 4
        bne     .Ls_step        ; 2/3
        lda     c_index+1       ; 4
        cmp     c_at+2          ; 4
        bne     .Ls_step        ; 2/3
        lda     c_block         ; 4
        ldx     c_block+1       ; 4
        clc                     ; 2
        rts                     ; 6
.Ls_step:
        ; The file's last block links to nothing: a finished file has the blocks its length needs, and only writing
        ; adds one. Its blocks: (len + 255) >> 8; this is the last if index + 1 is that many.
        lda     c_len           ; 4
        cmp     #1              ; 2  C: a byte in a block of its own
        lda     c_len+1         ; 4
        adc     #0              ; 2
        sta     t_rest          ; 4
        lda     c_len+2         ; 4
        adc     #0              ; 2
        sta     t_rest+1        ; 4
        lda     c_index         ; 4
        clc                     ; 2
        adc     #1              ; 2
        tax                     ; 2
        lda     c_index+1       ; 4
        adc     #0              ; 2
        cpx     t_rest          ; 4  index + 1 >= blocks: the last
        sbc     t_rest+1        ; 4
        bcs     .Ls_end         ; 2/3
        lda     c_block         ; 4
        ldx     c_block+1       ; 4
        jsr     link_get        ; 6
        cmp     #$ff            ; 2
        bne     .Ls_check       ; 2/3
        cpx     #$ff            ; 2
        beq     .Ls_end         ; 2/3
.Ls_check:
        sta     t_next          ; 4  0, or beyond the disk: damaged
        ora     t_link+1        ; 4
        beq     .Ls_damaged     ; 2/3
        lda     t_next          ; 4
        cmp     rd_blocks       ; 4
        txa                     ; 2
        sbc     rd_blocks+1     ; 4
        bcs     .Ls_damaged     ; 2/3
        lda     t_next          ; 4
        jmp     .Ls_next        ; 3
.Ls_end:
        jsr     alloc           ; 6  a new block behind it
        bcs     .Ls_full        ; 2/3
        sta     t_link          ; 4
        stx     t_link+1        ; 4
        lda     c_block         ; 4
        ldx     c_block+1       ; 4
        jsr     link_set        ; 6
        lda     t_link          ; 4
        ldx     t_link+1        ; 4
.Ls_next:
        sta     c_block         ; 4
        stx     c_block+1       ; 4
        inc     c_index         ; 6
        bne     .Ls_again       ; 2/3
        inc     c_index+1       ; 6
.Ls_again:
        jmp     .Ls_walk        ; 3
.Ls_full:
        lda     #ERR_FULL       ; 2
        sec                     ; 2
        rts                     ; 6
.Ls_damaged:
        lda     #ERR_DAMAGED    ; 2
        sec                     ; 2
        rts                     ; 6

; c64_rd_format: an empty disk: the header and the table's pages and the directory's first block zero; the links of
; blocks 0 to rd_dir $FFFF (in use, each the end of a chain of its own); the header: `C64RSRD`, version 1, blocks,
; free blocks, the hint, the directory's first block, the name `RAM DISK`. 0.
        .globl  c64_rd_format
c64_rd_format:
        lda     #0              ; 2
        sta     t_fill          ; 4
        sta     t_b             ; 4
        sta     t_b+1           ; 4
.Lfm_zero:
        lda     t_b             ; 4  pages 0 to rd_dir
        ldx     t_b+1           ; 4
        jsr     at_block        ; 6
        lda     #0              ; 2
        sta     x_len           ; 4
        jsr     fill            ; 6
        lda     t_b             ; 4
        cmp     rd_dir          ; 4
        bne     .Lfm_more       ; 2/3
        lda     t_b+1           ; 4
        cmp     rd_dir+1        ; 4
        beq     .Lfm_used       ; 2/3
.Lfm_more:
        inc     t_b             ; 6
        bne     .Lfm_zero       ; 2/3
        inc     t_b+1           ; 6
        jmp     .Lfm_zero       ; 3
.Lfm_used:
        lda     rd_dir          ; 4  (rd_dir + 1) * 2 bytes of $FF from the table's start
        clc                     ; 2
        adc     #1              ; 2
        sta     t_left          ; 4
        lda     rd_dir+1        ; 4
        adc     #0              ; 2
        asl     t_left          ; 6
        rol     a               ; 2
        sta     t_left+1        ; 4
        lda     #$ff            ; 2
        sta     t_fill          ; 4
        lda     #1              ; 2
        ldx     #0              ; 2
        jsr     at_block        ; 6
.Lfm_marks:
        lda     t_left+1        ; 4  a whole page, or the rest
        beq     .Lfm_last       ; 2/3
        lda     #0              ; 2
        sta     x_len           ; 4
        jsr     fill            ; 6
        dec     t_left+1        ; 6
        inc     x_page          ; 6
        bne     .Lfm_marks      ; 2/3
        inc     x_page+1        ; 6
        jmp     .Lfm_marks      ; 3
.Lfm_last:
        lda     t_left          ; 4
        beq     .Lfm_head       ; 2/3
        sta     x_len           ; 4
        jsr     fill            ; 6
.Lfm_head:
        ldx     #31             ; 2
.Lfm_copy:
        lda     .Lheader,x      ; 4
        sta     buf,x           ; 5
        dex                     ; 2
        bpl     .Lfm_copy       ; 3
        lda     rd_blocks       ; 4
        sta     buf+8           ; 4
        lda     rd_blocks+1     ; 4
        sta     buf+9           ; 4
        lda     rd_dir          ; 4  in use: blocks 0 to rd_dir
        clc                     ; 2
        adc     #1              ; 2
        sta     buf+12          ; 4  the hint
        tax                     ; 2
        lda     rd_dir+1        ; 4
        adc     #0              ; 2
        sta     buf+13          ; 4
        sta     t_g             ; 4
        txa                     ; 2  free = blocks - used
        eor     #$ff            ; 2
        sec                     ; 2
        adc     rd_blocks       ; 4
        sta     buf+10          ; 4
        lda     t_g             ; 4
        eor     #$ff            ; 2
        adc     rd_blocks+1     ; 4
        sta     buf+11          ; 4
        lda     rd_dir          ; 4
        sta     buf+14          ; 4
        lda     rd_dir+1        ; 4
        sta     buf+15          ; 4
        lda     #0              ; 2
        tax                     ; 2
        jsr     at_block        ; 6
        jsr     to_buf          ; 6
        lda     #32             ; 2
        jsr     go_stash        ; 6
        lda     #0              ; 2
        rts                     ; 6

        .section .rodata.c64_rd,"a",@progbits
.Lheader:
        .ascii  "C64RSRD"
        .byte   1
        .byte   0, 0, 0, 0, 0, 0, 0, 0  ; blocks, free, hint, directory: filled in
        .ascii  "RAM DISK"
        .byte   $a0, $a0, $a0, $a0, $a0, $a0, $a0, $a0

; ---- the library's way of moving bytes ---------------------------------------------------------------------------

; c64_rd_reu_go: A = 0 into the REU, 1 out of it; with rd_ram, the C64 side is RAM also under the ROMs and the chips.
        .section .text.c64_rd_reu_go,"ax",@progbits
        .globl  c64_rd_reu_go
c64_rd_reu_go:
        ldx     rd_ram          ; 4
        jmp     c64_xp_reu_go   ; 3

; c64_rd_geo: X_LEN bytes between X_ADDR and the GeoRAM's page X_PAGE from X_OFF, by c64_xp_copy. With rd_ram, the C64
; side is RAM: c64_xp_enter switches the ROMs out, and c64_xp_copy switches $01 for each byte where it is under the
; chips ($D000-$DFFF), as georam::transfer does.
        .section .text.c64_rd_geo,"ax",@progbits
        .globl  c64_rd_geo
c64_rd_geo:
        jsr     geo_select      ; 6
        lda     rd_ram          ; 4
        jsr     c64_xp_enter    ; 6  interrupts off; A = P, X = $01 from before
        sta     t_p             ; 4
        stx     t_01            ; 4
        ldx     #0              ; 2  flip: none, unless the C64 side lies under the chips
        lda     rd_ram          ; 4
        beq     .Lg_flip        ; 2/3
        lda     x_addr+1        ; 4  its first byte ...
        and     #$f0            ; 2
        cmp     #$d0            ; 2
        beq     .Lg_under       ; 2/3
        lda     x_len           ; 4  ... or its last one: addr + len - 1 (len 0 is 256: 255)
        sec                     ; 2
        sbc     #1              ; 2
        clc                     ; 2
        adc     x_addr          ; 4
        lda     x_addr+1        ; 4
        adc     #0              ; 2
        and     #$f0            ; 2
        cmp     #$d0            ; 2
        bne     .Lg_flip        ; 2/3
.Lg_under:
        ldx     #2              ; 2  the C64 side under the chips: 2 when it is the target ...
        lda     x_op            ; 4
        bne     .Lg_flip        ; 2/3
        dex                     ; 2  ... 1 when it is the source
.Lg_flip:
        lda     x_op            ; 4
        bne     .Lg_out         ; 2/3
        lda     x_addr          ; 4  into the GeoRAM: from X_ADDR to the window
        sta     __rc2           ; 3
        lda     x_addr+1        ; 4
        sta     __rc3           ; 3
        lda     x_off           ; 4
        sta     __rc4           ; 3
        lda     #$de            ; 2
        sta     __rc5           ; 3
        jmp     .Lg_copy        ; 3
.Lg_out:
        lda     x_off           ; 4  out of it: from the window to X_ADDR
        sta     __rc2           ; 3
        lda     #$de            ; 2
        sta     __rc3           ; 3
        lda     x_addr          ; 4
        sta     __rc4           ; 3
        lda     x_addr+1        ; 4
        sta     __rc5           ; 3
.Lg_copy:
        lda     x_len           ; 4
        jsr     c64_xp_copy     ; 6
        lda     t_p             ; 4
        ldx     t_01            ; 4
        jmp     c64_xp_leave    ; 3
