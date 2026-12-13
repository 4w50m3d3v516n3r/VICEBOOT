; c64-sys: memcpy and memmove for the whole program, in place of the generic ones in Rust's
; compiler_builtins and llvm-mos. The compiler calls it for larger values. Weak, see
; div32.s.

        .include "imag.inc"     ; __rc* are in the zero page

        .section .text.c64_memcpy,"ax",@progbits

; void *memcpy(void *dst, const void *src, size_t len)
; C calling convention: dst in __rc2/__rc3 (also the result), src in
; __rc4/__rc5, len in A (low) and X (high). Uses __rc6, __rc7.
; 16 cycles per byte in whole pages, 19 per byte in the rest.
        .weak   memcpy
memcpy:
.Lcopy:
        sta     __rc6           ; 3  bytes in the last, partial page
        lda     __rc3           ; 3
        sta     __rc7           ; 3
        ldy     #0              ; 2
        cpx     #0              ; 2
        beq     .Lrest          ; 2/3
.Lpage:
        lda     (__rc4),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        bne     .Lpage          ; 3 = 16 per byte
        inc     __rc5           ; 5
        inc     __rc3           ; 5
        dex                     ; 2
        bne     .Lpage          ; 3
.Lrest:
        cpy     __rc6           ; 3  Y is 0 here
        beq     .Ldone          ; 2/3
.Lbyte:
        lda     (__rc4),y       ; 5
        sta     (__rc2),y       ; 6
        iny                     ; 2
        cpy     __rc6           ; 3
        bne     .Lbyte          ; 3 = 19 per byte
.Ldone:
        lda     __rc7           ; 3  the result: dst as it was
        sta     __rc3           ; 3
        rts                     ; 6

        .section .text.c64_memmove,"ax",@progbits

; void *memmove(void *dst, const void *src, size_t len): as memcpy, but the two areas may
; overlap (`copy_within`). Uses __rc6-__rc8. 16 cycles per byte, either way.
; Upwards is right unless dst lies inside of src's area: dst - src < len, where a dst below
; src gives a huge number.
        .weak   memmove
memmove:
        sta     __rc6           ; 3
        stx     __rc7           ; 3
        lda     __rc2           ; 3
        sec                     ; 2
        sbc     __rc4           ; 3
        tay                     ; 2
        lda     __rc3           ; 3
        sbc     __rc5           ; 3
        cmp     __rc7           ; 3
        bne     .Lcompared      ; 2/3
        cpy     __rc6           ; 3
.Lcompared:
        bcc     .Ldown          ; 2/3
        lda     __rc6           ; 3
        jmp     .Lcopy          ; 3  X is still the high byte

; From the end down: first the partial page at the top, then whole ones.
.Ldown:
        lda     __rc3           ; 3
        sta     __rc8           ; 3  for the result
        clc                     ; 2
        adc     __rc7           ; 3
        sta     __rc3           ; 3
        lda     __rc5           ; 3
        clc                     ; 2
        adc     __rc7           ; 3
        sta     __rc5           ; 3
        inx                     ; 2  pages, and the partial one
        ldy     __rc6           ; 3
        beq     .Lnext          ; 2/3
        dey                     ; 2
        beq     .Llast          ; 2/3
.Lback:
        lda     (__rc4),y       ; 5
        sta     (__rc2),y       ; 6
        dey                     ; 2
        bne     .Lback          ; 3 = 16 per byte
.Llast:
        lda     (__rc4),y       ; 5  Y is 0: the loop ends before this byte
        sta     (__rc2),y       ; 6
.Lnext:
        dex                     ; 2
        beq     .Lmoved         ; 2/3
        dec     __rc5           ; 5
        dec     __rc3           ; 5
        ldy     #255            ; 2
        bne     .Lback          ; 3  always
.Lmoved:
        lda     __rc8           ; 3
        sta     __rc3           ; 3
        rts                     ; 6
