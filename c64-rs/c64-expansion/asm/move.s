; c64-expansion: moving bytes between the C64 and an expansion (ADR 0081): the GeoRAM's window by the processor, the
; REU started by the processor and copying by itself.
;
; Every routine moves n bytes (1 to 256, 0 meaning 256) between two places given by pointers; the Rust side has
; selected the GeoRAM page, so one of the two places lies in the window at $DE00-$DEFF.
;
; The loops run Y from 256 - n up to 0, with both addresses moved down by as much: so a loop ends with `iny / bne`
; and needs no compare. The addresses are written into the instructions themselves (self-modifying code), which
; is why interrupts must not call these routines (the Rust side calls them with interrupts off, or from the main
; program only).
;
; "Under the chips": RAM at $D000-$DFFF can only be reached with $01 = %xxxxx100, and then the window is gone. The
; *_flip loops switch $01 for each byte: RAM value for the RAM side, the value from before for the window side.
;
; Cycle counts: 6502, `lda abs,y` 4 plus 1 where it crosses a page, `sta abs,y` always 5.

        .include "imag.inc"     ; __rc* are in the zero page

; Arguments of every routine but fill: src in __rc2/3, dst in __rc4/5, n in A, flip in X.
; prepare: Y0 = -n in __rc7, src - Y0 in __rc8/9, dst - Y0 in __rc10/11, the RAM value of $01 in __rc12, the value
; from before in __rc13. Leaves Y = Y0 and X = flip.
        .section .text.c64_xp_prepare,"ax",@progbits
c64_xp_prepare:
        stx     __rc6           ; 3  flip
        eor     #$ff            ; 2
        clc                     ; 2
        adc     #1              ; 2  -n (and 0 for 256)
        sta     __rc7           ; 3
        lda     __rc2           ; 3  src - Y0: Y0 is 0..255, so add (256 - Y0) and take one from the high byte
        sec                     ; 2
        sbc     __rc7           ; 3
        sta     __rc8           ; 3
        lda     __rc3           ; 3
        sbc     #0              ; 2
        sta     __rc9           ; 3
        lda     __rc4           ; 3
        sec                     ; 2
        sbc     __rc7           ; 3
        sta     __rc10          ; 3
        lda     __rc5           ; 3
        sbc     #0              ; 2
        sta     __rc11          ; 3
        lda     1               ; 3  $01 now
        sta     __rc13          ; 3
        and     #$f8            ; 2
        ora     #$04            ; 2  all RAM, nothing else changed
        sta     __rc12          ; 3
        ldy     __rc7           ; 3
        ldx     __rc6           ; 3
        rts                     ; 6

; void c64_xp_copy(const u8 *src, u8 *dst, u8 n, u8 flip)
; flip: 0 = both as the processor sees them, 1 = src is RAM under the chips, 2 = dst is.
        .section .text.c64_xp_copy,"ax",@progbits
        .globl  c64_xp_copy
c64_xp_copy:
        jsr     c64_xp_prepare  ; 6
        cpx     #1              ; 2
        beq     .Lread_flip     ; 2/3
        bcs     .Lwrite_flip    ; 2/3
        lda     __rc8           ; 3  patch the plain loop
        sta     .Lp_from+1      ; 4
        lda     __rc9           ; 3
        sta     .Lp_from+2      ; 4
        lda     __rc10          ; 3
        sta     .Lp_to+1        ; 4
        lda     __rc11          ; 3
        sta     .Lp_to+2        ; 4
        jmp     c64_xp_plain    ; 3

.Lread_flip:
        lda     __rc8           ; 3
        sta     .Lr_from+1      ; 4
        lda     __rc9           ; 3
        sta     .Lr_from+2      ; 4
        lda     __rc10          ; 3
        sta     .Lr_to+1        ; 4
        lda     __rc11          ; 3
        sta     .Lr_to+2        ; 4
        lda     __rc12          ; 3
        sta     .Lr_ram+1       ; 4
        lda     __rc13          ; 3
        sta     .Lr_back+1      ; 4
.Lr_ram:
        ldx     #$34            ; 2  patched: RAM under the chips
        stx     1               ; 3
.Lr_from:
        lda     $ffff,y         ; 4/5 patched
.Lr_back:
        ldx     #$35            ; 2  patched: as before, the window visible
        stx     1               ; 3
.Lr_to:
        sta     $ffff,y         ; 5  patched
        iny                     ; 2
        bne     .Lr_ram         ; 3 = 24 per byte
        rts                     ; 6

.Lwrite_flip:
        lda     __rc8           ; 3
        sta     .Lw_from+1      ; 4
        lda     __rc9           ; 3
        sta     .Lw_from+2      ; 4
        lda     __rc10          ; 3
        sta     .Lw_to+1        ; 4
        lda     __rc11          ; 3
        sta     .Lw_to+2        ; 4
        lda     __rc12          ; 3
        sta     .Lw_ram+1       ; 4
        lda     __rc13          ; 3
        sta     .Lw_back+1      ; 4
.Lw_from:
        lda     $ffff,y         ; 4/5 patched
.Lw_ram:
        ldx     #$34            ; 2  patched
        stx     1               ; 3
.Lw_to:
        sta     $ffff,y         ; 5  patched
.Lw_back:
        ldx     #$35            ; 2  patched
        stx     1               ; 3
        iny                     ; 2
        bne     .Lw_from        ; 3 = 24 per byte
        rts                     ; 6

; The loop that matters most (whole pages of a RAM disk, of the UI's screens), in a section of its own: aligned, so
; that its branch never crosses a page (docs/c64-notes.md, "6502 and timing").
        .section .text.c64_xp_plain,"ax",@progbits
        .p2align 4
c64_xp_plain:
.Lp_from:
        lda     $ffff,y         ; 4/5 patched
.Lp_to:
        sta     $ffff,y         ; 5  patched
        iny                     ; 2
        bne     .Lp_from        ; 3 = 14 per byte (15 where the source crosses a page)
        rts                     ; 6

; void c64_xp_swap(u8 *window, u8 *ram, u8 n, u8 flip)
; flip: 0 = plain, 2 = ram is RAM under the chips.
        .section .text.c64_xp_swap,"ax",@progbits
        .globl  c64_xp_swap
c64_xp_swap:
        jsr     c64_xp_prepare  ; 6
        lda     __rc8           ; 3
        sta     .Ls_win1+1      ; 4
        sta     .Ls_win2+1      ; 4
        sta     .Lt_win1+1      ; 4
        sta     .Lt_win2+1      ; 4
        lda     __rc9           ; 3
        sta     .Ls_win1+2      ; 4
        sta     .Ls_win2+2      ; 4
        sta     .Lt_win1+2      ; 4
        sta     .Lt_win2+2      ; 4
        lda     __rc10          ; 3
        sta     .Ls_ram1+1      ; 4
        sta     .Ls_ram2+1      ; 4
        sta     .Lt_ram1+1      ; 4
        sta     .Lt_ram2+1      ; 4
        lda     __rc11          ; 3
        sta     .Ls_ram1+2      ; 4
        sta     .Ls_ram2+2      ; 4
        sta     .Lt_ram1+2      ; 4
        sta     .Lt_ram2+2      ; 4
        cpx     #0              ; 2
        bne     .Lswap_flip     ; 2/3
.Ls_win1:
        lda     $ffff,y         ; 4/5 patched
        tax                     ; 2
.Ls_ram1:
        lda     $ffff,y         ; 4/5 patched
.Ls_win2:
        sta     $ffff,y         ; 5  patched
        txa                     ; 2
.Ls_ram2:
        sta     $ffff,y         ; 5  patched
        iny                     ; 2
        bne     .Ls_win1        ; 3 = 27 per byte
        rts                     ; 6

.Lswap_flip:
        lda     __rc12          ; 3
        sta     .Lt_ram+1       ; 4
        lda     __rc13          ; 3
        sta     .Lt_back+1      ; 4
.Lt_win1:
        lda     $ffff,y         ; 4/5 patched: the window's byte
        sta     __rc6           ; 3
.Lt_ram:
        lda     #$34            ; 2  patched
        sta     1               ; 3
.Lt_ram1:
        ldx     $ffff,y         ; 4/5 patched: the RAM's byte
        lda     __rc6           ; 3
.Lt_ram2:
        sta     $ffff,y         ; 5  patched
.Lt_back:
        lda     #$35            ; 2  patched
        sta     1               ; 3
        txa                     ; 2
.Lt_win2:
        sta     $ffff,y         ; 5  patched
        iny                     ; 2
        bne     .Lt_win1        ; 3 = 43 per byte
        rts                     ; 6

; u8 c64_xp_compare(const u8 *window, const u8 *ram, u8 n, u8 flip): 0 if the same, 1 if not.
; flip: 0 = plain, 2 = ram is RAM under the chips.
        .section .text.c64_xp_compare,"ax",@progbits
        .globl  c64_xp_compare
c64_xp_compare:
        jsr     c64_xp_prepare  ; 6
        lda     __rc8           ; 3
        sta     .Lc_win+1       ; 4
        sta     .Ld_win+1       ; 4
        lda     __rc9           ; 3
        sta     .Lc_win+2       ; 4
        sta     .Ld_win+2       ; 4
        lda     __rc10          ; 3
        sta     .Lc_ram+1       ; 4
        sta     .Ld_ram+1       ; 4
        lda     __rc11          ; 3
        sta     .Lc_ram+2       ; 4
        sta     .Ld_ram+2       ; 4
        cpx     #0              ; 2
        bne     .Lcompare_flip  ; 2/3
.Lc_win:
        lda     $ffff,y         ; 4/5 patched
.Lc_ram:
        cmp     $ffff,y         ; 4/5 patched
        bne     .Ldiffer        ; 2
        iny                     ; 2
        bne     .Lc_win         ; 3 = 15 per byte
        lda     #0              ; 2
        rts                     ; 6
.Ldiffer:
        lda     #1              ; 2
        rts                     ; 6

.Lcompare_flip:
        lda     __rc12          ; 3
        sta     .Ld_ram_value+1 ; 4
        lda     __rc13          ; 3
        sta     .Ld_back+1      ; 4
.Ld_win:
        lda     $ffff,y         ; 4/5 patched
        sta     __rc6           ; 3
.Ld_ram_value:
        lda     #$34            ; 2  patched
        sta     1               ; 3
.Ld_ram:
        lda     $ffff,y         ; 4/5 patched
.Ld_back:
        ldx     #$35            ; 2  patched (sets the flags, so the compare comes after it)
        stx     1               ; 3
        cmp     __rc6           ; 3
        bne     .Ldiffer        ; 2
        iny                     ; 2
        bne     .Ld_win         ; 3 = 31 per byte
        lda     #0              ; 2
        rts                     ; 6

; void c64_xp_fill(u8 *dst, u8 n, u8 value): dst in __rc2/3, n in A, value in X. Only the window is filled this way.
        .section .text.c64_xp_fill,"ax",@progbits
        .globl  c64_xp_fill
c64_xp_fill:
        eor     #$ff            ; 2
        clc                     ; 2
        adc     #1              ; 2  Y0 = -n
        sta     __rc7           ; 3
        lda     __rc2           ; 3
        sec                     ; 2
        sbc     __rc7           ; 3
        sta     .Lf_to+1        ; 4
        lda     __rc3           ; 3
        sbc     #0              ; 2
        sta     .Lf_to+2        ; 4
        txa                     ; 2
        ldy     __rc7           ; 3
.Lf_to:
        sta     $ffff,y         ; 5  patched
        iny                     ; 2
        bne     .Lf_to          ; 3 = 10 per byte
        rts                     ; 6

; The memory configuration for moving bytes, set once per transfer (mem::with costs more than 1,000 cycles, ADR 0081).
;
; u16 c64_xp_enter(u8 ram): interrupts off; with ram != 0 also $01 = %xxxxx101 (RAM at $A000 and $E000, the chips
; visible). Gives the status register from before in A and $01 from before in X, for c64_xp_leave. When this switches
; the KERNAL out, $FFFA and $FFFE in RAM point to c64-mem's stubs, as mem::with does: an NMI (RESTORE) meanwhile is
; acknowledged and comes back.
        .section .text.c64_xp_enter,"ax",@progbits
        .globl  c64_xp_enter
c64_xp_enter:
        tay                     ; 2  what is wanted
        php                     ; 3
        pla                     ; 4  P, with I as it was
        sei                     ; 2
        ldx     1               ; 3  $01 as it was
        cpy     #0              ; 2
        beq     .Le_done        ; 2/3
        pha                     ; 3
        jsr     c64_xp_vectors  ; 6
        txa                     ; 2
        and     #$f8            ; 2  the cassette's bits stay
        ora     #$05            ; 2
        sta     1               ; 3
        pla                     ; 4
.Le_done:
        rts                     ; 6

; void c64_xp_leave(u8 p, u8 before): A = P, X = $01, as c64_xp_enter gave them.
        .section .text.c64_xp_leave,"ax",@progbits
        .globl  c64_xp_leave
c64_xp_leave:
        stx     1               ; 3
        pha                     ; 3
        plp                     ; 4  I as before
        rts                     ; 6

; If X (a value of $01) shows the KERNAL, point the RAM vectors under it to c64-mem's stubs. Keeps X; changes A.
        .section .text.c64_xp_vectors,"ax",@progbits
c64_xp_vectors:
        txa                     ; 2
        and     #$02            ; 2  HIRAM: the KERNAL is visible in every configuration that has it set
        beq     .Lv_done        ; 2/3
        lda     #mos16lo(c64_mem_nmi_stub)      ; 2
        sta     $fffa           ; 4
        lda     #mos16hi(c64_mem_nmi_stub)      ; 2
        sta     $fffb           ; 4
        lda     #mos16lo(c64_mem_irq_stub)      ; 2
        sta     $fffe           ; 4
        lda     #mos16hi(c64_mem_irq_stub)      ; 2
        sta     $ffff           ; 4
.Lv_done:
        rts                     ; 6

; void c64_xp_reu_go(u8 command, u8 ram): starts an REU transfer whose addresses and length are set. A = the transfer
; type (bits 1-0). X = 0: as the processor sees the memory now, started at once. X != 0: the C64 side is RAM, also under
; the ROMs and the chips: the REU waits for a write to $FF00, which comes with all of the memory switched to RAM. The
; processor stops while the REU copies, so the copy is over at the next instruction.
        .section .text.c64_xp_reu_go,"ax",@progbits
        .globl  c64_xp_reu_go
c64_xp_reu_go:
        cpx     #0              ; 2
        bne     .Lg_ram         ; 2/3
        ora     #$90            ; 2  EXECUTE | NOW
        sta     $df01           ; 4  the copy runs here
        rts                     ; 6
.Lg_ram:
        ora     #$80            ; 2  EXECUTE, waiting for $FF00
        tay                     ; 2
        php                     ; 3
        sei                     ; 2
        ldx     1               ; 3
        jsr     c64_xp_vectors  ; 6
        sty     $df01           ; 4  armed, while the chips are still visible
        txa                     ; 2
        and     #$f8            ; 2
        ora     #$04            ; 2  all RAM
        sta     1               ; 3
        lda     $ff00           ; 4  the RAM's own byte ...
        sta     $ff00           ; 4  ... written back: the copy runs here
        stx     1               ; 3
        plp                     ; 4
        rts                     ; 6
