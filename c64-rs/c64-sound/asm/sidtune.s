; c64-sound: how a tune from a music program begins (sidtune.rs). Cycle counts: 6502, no page crossings.

        .include "imag.inc"
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5

; The program's zero page: the compiler's registers and variables.
ZP      = $02
ZP_SIZE = $90-ZP

        .section .bss.c64_sound_first,"aw",@nobits
        .globl  c64_sound_init
        .p2align 1              ; an even address for jmp (c64_sound_init): see player.s
c64_sound_init: .zero 2         ; the routine that starts a song
saved:  .zero   ZP_SIZE

; --- u8 c64_sound_first(u8 song): starts the song (from 0) and plays its first moment. Returns the first
; address that the music has changed in the program's zero page, or 0. The program's values are back in any
; case. Call it with IRQs blocked.
        .section .text.c64_sound_first,"ax",@progbits
        .globl  c64_sound_first
c64_sound_first:
        pha                     ; 3
        ldx     #ZP_SIZE-1      ; 2
.Ls:    lda     ZP,x            ; 4
        sta     saved,x         ; 5
        dex                     ; 2
        cpx     #$ff            ; 2
        bne     .Ls             ; 3
        pla                     ; 4
        tay                     ; 2
        lda     $01             ; 3
        pha                     ; 3
        and     #7              ; 2
        cmp     #7              ; 2
        bne     .Lb             ; 3
        dec     $01             ; 5  BASIC's ROM off
.Lb:    tya                     ; 2
        ldx     #0              ; 2
        ldy     #0              ; 2
        jsr     .Linit          ; 6
        pla                     ; 4
        sta     $01             ; 3
        jsr     c64_sound_moment ; 6
        sei                     ; 2  some tunes allow interrupts
        cld                     ; 2
        ldy     #0              ; 2
        ldx     #ZP_SIZE-1      ; 2
.Lc:    lda     saved,x         ; 4
        cmp     ZP,x            ; 4
        beq     .Lsame          ; 3
        sta     ZP,x            ; 4
        txa                     ; 2
        clc                     ; 2
        adc     #ZP             ; 2
        tay                     ; 2
.Lsame: dex                     ; 2
        cpx     #$ff            ; 2
        bne     .Lc             ; 3
        tya                     ; 2
        rts                     ; 6
.Linit: jmp     (c64_sound_init) ; 5

; --- u8 c64_sound_redirect(u8 *from, u8 *to): in the machine code there, `sta`, `stx` and `sty` to the SID's
; registers $D400 to $D418 (also with ,x and ,y) write to c64_sound_ghost from now on. Returns how many it
; has found, 255 at most. About 30 cycles per byte.
        .section .text.c64_sound_redirect,"ax",@progbits
        .globl  c64_sound_redirect
c64_sound_redirect:
        ldx     #0              ; 2  how many
.Lr:    ldy     #2              ; 2
        lda     (__rc2),y       ; 5
        cmp     #$d4            ; 2
        beq     .Lmaybe         ; 2
.Lnext: inc     __rc2           ; 5
        bne     .Ln             ; 3
        inc     __rc3           ; 5
.Ln:    lda     __rc2           ; 3
        cmp     __rc4           ; 3
        bne     .Lr             ; 3
        lda     __rc3           ; 3
        cmp     __rc5           ; 3
        bne     .Lr             ; 3
        txa                     ; 2
        rts                     ; 6
.Lmaybe:
        dey                     ; 2
        lda     (__rc2),y       ; 5
        cmp     #$19            ; 2
        bcs     .Lnext          ; 3
        dey                     ; 2
        lda     (__rc2),y       ; 5
        cmp     #$8d            ; 2  sta $d4nn
        beq     .Lyes           ; 3
        cmp     #$9d            ; 2  sta $d4nn,x
        beq     .Lyes           ; 3
        cmp     #$99            ; 2  sta $d4nn,y
        beq     .Lyes           ; 3
        cmp     #$8e            ; 2  stx $d4nn
        beq     .Lyes           ; 3
        cmp     #$8c            ; 2  sty $d4nn
        bne     .Lnext          ; 3
.Lyes:  iny                     ; 2
        lda     (__rc2),y       ; 5
        clc                     ; 2
        adc     #mos16lo(c64_sound_ghost) ; 2
        sta     (__rc2),y       ; 6
        iny                     ; 2
        lda     #mos16hi(c64_sound_ghost) ; 2
        adc     #0              ; 2
        sta     (__rc2),y       ; 6
        inx                     ; 2
        bne     .Lnext          ; 3
        dex                     ; 2
        bne     .Lnext          ; 3
