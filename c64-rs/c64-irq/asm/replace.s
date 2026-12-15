; c64-irq: replaces an entry of a raster table while it runs (irq::replace_entry, for
; Copper::set), in about 600 cycles; compiled Rust took about 900. Moving bars need it for each bar in every
; picture. An entry has 8 bytes: bits 0-7 of its interrupt's line; flags, with bit 8 of the line in
; bit 7; handler (2); arguments (3); span, the lines it needs.

        .include "imag.inc"
        .zeropage c64_irq_ptr

MIN_DISTANCE = 4

        .section .text.c64_irq_replace,"ax",@progbits
        .globl  c64_irq_replace
; u8 c64_irq_replace(u8 index, u8 last, Raster *at, const Raster *entry): `last` is the number of the
; table's last entry, `at` the place of the one with the number `index`. Returns
;   0: it doesn't fit there, nothing has changed;
;   1: done;
;   2: done, but the VIC waits for its old line, and the new one is over in this picture: the
;      table must be started again.
; __rc2/3 at, __rc4/5 entry, __rc6 index, __rc7 last; __rc8/9 and __rc10/11 the two entries to
; compare, U (upper) and L (lower); __rc12, __rc13 bit 8 of their lines.
c64_irq_replace:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
        ldx     __rc6           ; 3
        beq     .Lafter         ; 2/3
; U = the one before, L = the new one.
        lda     __rc2           ; 3
        sec                     ; 2
        sbc     #8              ; 2
        sta     __rc8           ; 3
        lda     __rc3           ; 3
        sbc     #0              ; 2
        sta     __rc9           ; 3
        jsr     .Lnew_is_l      ; 24
        jsr     .Lfits          ; about 120
        bcc     .Lno1           ; 2
.Lafter:
        lda     __rc6           ; 3
        cmp     __rc7           ; 3
        beq     .Lwrap          ; 2/3
; U = the new one, L = the one after it.
        lda     __rc2           ; 3
        clc                     ; 2
        adc     #8              ; 2
        sta     __rc10          ; 3
        lda     __rc3           ; 3
        adc     #0              ; 2
        sta     __rc11          ; 3
        jsr     .Lnew_is_u      ; 24
        jsr     .Lfits
        bcs     .Lwrap          ; 3/2
.Lno1:  lda     #0              ; 2
        rts                     ; 6

; The table's first one must fit below its last one of the picture before, if the new one is one of
; the two. The shortest picture has 262 lines (the oldest NTSC VIC).
.Lwrap:
        lda     __rc7           ; 3
        beq     .Lcopy          ; 2/3  it is the only one
        ldx     #0              ; 2  __rc10/11 = 8 * last
        stx     __rc11          ; 3
        asl     a               ; 2
        rol     __rc11          ; 5
        asl     a               ; 2
        rol     __rc11          ; 5
        asl     a               ; 2
        rol     __rc11          ; 5
        sta     __rc10          ; 3
        lda     __rc6           ; 3
        beq     .Lfirst         ; 2/3
        cmp     __rc7           ; 3
        bne     .Lcopy          ; 3/2
        lda     __rc2           ; 3  U = the first one, L = the new one
        sec                     ; 2
        sbc     __rc10          ; 3
        sta     __rc8           ; 3
        lda     __rc3           ; 3
        sbc     __rc11          ; 3
        sta     __rc9           ; 3
        jsr     .Lnew_is_l
        jmp     .Lperiod        ; 3
.Lfirst:
        clc                     ; 2  U = the new one, L = the last one
        lda     __rc2           ; 3
        adc     __rc10          ; 3
        sta     __rc10          ; 3
        lda     __rc3           ; 3
        adc     __rc11          ; 3
        sta     __rc11          ; 3
        jsr     .Lnew_is_u
.Lperiod:
        jsr     .Ldistance      ; 62
        sta     __rc12          ; 3
        ldy     #7              ; 2
        txa                     ; 2
        clc                     ; 2
        adc     (__rc10),y      ; 5  + the lines the last one needs
        tax                     ; 2
        lda     __rc12          ; 3
        adc     #0              ; 2
        beq     .Lcopy          ; 2/3
        cmp     #1              ; 2
        bne     .Lno            ; 2
        cpx     #262-256+1      ; 2  at most 262
        bcs     .Lno            ; 2

.Lcopy:
        php                     ; 3
        sei                     ; 2
        ldy     #7              ; 2
.Lc:    lda     (__rc4),y       ; 5  16 for a byte
        sta     (__rc2),y       ; 6
        dey                     ; 2
        bpl     .Lc             ; 3
        lda     c64_irq_raster  ; 4  $4C (jmp): a direct routine waits for its own line,
        cmp     #$4c            ; 2  and c64_irq_finish programs the next entry's line
        beq     .Ldone          ; 2  from the table, new or old
        lda     __rc2           ; 3  does the VIC wait for this one?
        cmp     c64_irq_ptr     ; 3
        bne     .Ldone          ; 3
        lda     __rc3           ; 3
        cmp     c64_irq_ptr+1   ; 3
        beq     .Lrearm         ; 2/3
.Ldone:
        plp                     ; 4
        lda     #1              ; 2
        rts                     ; 6
.Lno:
        lda     #0              ; 2
        rts                     ; 6

; The first one can wait for the next picture. If another one did that, the whole table would stand
; still for a picture.
.Lrearm:
        lda     __rc6           ; 3
        beq     .Lset           ; 2/3
.Lread: lda     $d011           ; 4  the beam's line
        ldx     $d012           ; 4
        cmp     $d011           ; 4
        bne     .Lread          ; 2  bit 8 has just changed (other bits can't: IRQs are blocked)
        stx     __rc13          ; 3
        asl     a               ; 2
        lda     #0              ; 2
        rol     a               ; 2
        sta     __rc12          ; 3
        ldy     #1              ; 2
        lda     (__rc4),y       ; 5
        asl     a               ; 2
        lda     #0              ; 2
        rol     a               ; 2
        tax                     ; 2
        dey                     ; 2
        lda     (__rc4),y       ; 5
        sec                     ; 2
        sbc     __rc13          ; 3
        sta     __rc13          ; 3  lines to go
        txa                     ; 2
        sbc     __rc12          ; 3
        bmi     .Lover          ; 2
        bne     .Lset           ; 2/3
        lda     __rc13          ; 3
        cmp     #MIN_DISTANCE   ; 2
        bcc     .Lover          ; 2
.Lset:  ldy     #0              ; 2
        lda     (__rc4),y       ; 5
        sta     $d012           ; 4
        iny                     ; 2
        lda     (__rc4),y       ; 5
        and     #$80            ; 2
        sta     c64_irq_compare8 ; 4
        lda     $d011           ; 4
        and     #$7f            ; 2
        ora     c64_irq_compare8 ; 4
        sta     $d011           ; 4
        lda     #1              ; 2  as in entry.s: in between it could match by accident
        sta     $d019           ; 4
        bne     .Ldone          ; 3
.Lover: plp                     ; 4
        lda     #2              ; 2
        rts                     ; 6

.Lnew_is_u:
        lda     __rc4           ; 3
        sta     __rc8           ; 3
        lda     __rc5           ; 3
        sta     __rc9           ; 3
        rts                     ; 6
.Lnew_is_l:
        lda     __rc4           ; 3
        sta     __rc10          ; 3
        lda     __rc5           ; 3
        sta     __rc11          ; 3
        rts                     ; 6

; X (low byte), A (high byte, with its flags): L's line - U's line.
.Ldistance:
        ldy     #1              ; 2
        lda     (__rc8),y       ; 5
        asl     a               ; 2
        lda     #0              ; 2
        rol     a               ; 2
        sta     __rc12          ; 3
        lda     (__rc10),y      ; 5
        asl     a               ; 2
        lda     #0              ; 2
        rol     a               ; 2
        sta     __rc13          ; 3
        dey                     ; 2
        lda     (__rc10),y      ; 5
        sec                     ; 2
        sbc     (__rc8),y       ; 5
        tax                     ; 2
        lda     __rc13          ; 3
        sbc     __rc12          ; 3
        rts                     ; 6

; Carry set: L is below everything that U needs. If both are direct entries, L can come 1 line
; earlier, or 2 if it is a patient one (Rust: Raster::fits).
.Lfits: jsr     .Ldistance      ; 62
        bmi     .Lup            ; 2
        bne     .Lfar           ; 2
        ldy     #1              ; 2
        lda     (__rc8),y       ; 5
        and     (__rc10),y      ; 5
        and     #2              ; 2
        beq     .Lspan          ; 2/3
        inx                     ; 2
        beq     .Lfar           ; 2
        lda     (__rc10),y      ; 5
        and     #4              ; 2
        beq     .Lspan          ; 2/3
        inx                     ; 2
        beq     .Lfar           ; 2
.Lspan: ldy     #7              ; 2
        txa                     ; 2
        cmp     (__rc8),y       ; 5
        rts                     ; 6
.Lup:   clc                     ; 2
        rts                     ; 6
.Lfar:  sec                     ; 2
        rts                     ; 6
