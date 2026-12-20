; c64-expansion: how the RAM disk's core (ramdisk.s) moves bytes in a program: c64_rd_reu_go and c64_rd_geo, through
; move.s. The KERNAL drive brings its own (drive/). Cycle counts: 6502, without page crossings.

        .include "imag.inc"

        .set    rd_ram,     c64_rd+7
        .set    x_page,     c64_rd+32
        .set    x_off,      c64_rd+34
        .set    x_len,      c64_rd+35
        .set    x_addr,     c64_rd+36
        .set    x_op,       c64_rd+38
        .set    t_g,        c64_rd+84
        .set    t_p,        c64_rd+85
        .set    t_01,       c64_rd+86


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
        jsr     c64_rd_geo_select ; 6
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
