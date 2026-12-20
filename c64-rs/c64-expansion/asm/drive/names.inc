; c64-expansion: the RAM disk's KERNAL drive: names as a 1541 reads them (ADR 0083, addendum 2), in each overlay.

        .section .ovl.text,"ax",@progbits
; get_name: the name from SETNAM into the core's rd_name and rd_nlen (a `*` ends it), as a 1541 reads it: `@` in front
; (d_replace), then `0:` or `:`, the name, then `,` or `=` and what a 1541 would take (the type, the mode; d_rest says
; where). C set and E_NO_NAME in A if there is no name. name_at: the name from d_name + Y on (for commands).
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
        .globl  name_at
name_at:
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
        cmp     #'='                    ; 2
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


        .section .ovl.bss,"aw",@nobits
d_replace:
        .space  1
d_rest:
        .space  1
