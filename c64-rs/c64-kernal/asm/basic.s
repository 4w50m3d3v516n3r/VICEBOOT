; c64-kernal: the floating-point routines in BASIC's ROM. Cycle counts: 6502, no page
; crossings.
;
; Three things make them hard to call from a program:
; - They live at $A000-$BFFF, where the program itself can be, and some of them in the
;   KERNAL's ROM. So the code that switches BASIC in, and the numbers it works on, are
;   copied to BASIC's own input buffer ($0200), which nobody uses while BASIC isn't
;   running.
; - They use BASIC's zero page, where the compiler has put the program's variables: it is
;   saved before and restored afterwards. They need $12 (a caller-saved compiler register,
;   ours to change), $22-$2A and $4E-$72; reading a number from text also $73-$8A.
;   ($2A: the division writes one byte behind its result, RESLO + 1.)
; - In case of an error they don't come back, but jump through the vector at $0300.

        .include "imag.inc"
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5

LOW = $0200
MOVFM = $bba2                   ; number at A (low), Y (high) -> FAC
MOVMF = $bbd4                   ; FAC -> number at X (low), Y (high)
MOVAF = $bc0c                   ; FAC -> ARG
FIN = $bcf3                     ; text -> FAC; A and the flags from CHRGOT
CHRGET_ROM = $e3a2              ; its code, which BASIC copies to $73
CHRGET = $73
CHRGOT = $79
TXTPTR = $7a
TEXT = $0100                    ; where FOUT writes: the far end of the CPU's stack

        .section .bss.c64_basic,"aw",@nobits
zero_page1:     .zero 9
zero_page2:     .zero $8a-$4e+1
vector:         .zero 2
last:           .zero 1         ; how much of $4E-$8A is saved, minus 1

        .section .data.c64_basic,"aw",@progbits
; This runs at LOW: where a label is then, says at_<label> (below).
        .globl  c64_basic_low, c64_basic_low_end
c64_basic_low:
low:
low_fac:        .zero 5         ; LOW + 0: the first number, and the result
low_arg:        .zero 5         ; LOW + 5: the second one
low_enter:
        lda     $01             ; 3
        sta     at_port+1  ; 4
        ora     #$07            ; 2  BASIC, I/O and KERNAL
        sta     $01             ; 3
        lda     #<at_fac   ; 2
        ldy     #>at_fac   ; 2
        jsr     MOVFM           ; 6
        jsr     MOVAF           ; 6  the base of a power is expected in ARG
        lda     #<at_arg   ; 2
        ldy     #>at_arg   ; 2
low_jsr:
        jsr     $ffff           ; 6  the routine: set by c64_basic
        ldx     #<at_fac   ; 2
        ldy     #>at_fac   ; 2
        jsr     MOVMF           ; 6
        ldx     #0              ; 2  no error
low_port:
        lda     #0              ; 2  set above
        sta     $01             ; 3
        rts                     ; 6
low_error:
        txa                     ; 2  BASIC's error number
low_stack:
        ldx     #0              ; 2  set by c64_basic
        txs                     ; 2  forget the routines BASIC was in
        tax                     ; 2
        bne     low_port        ; 3  always: the numbers begin at 1
low_fin:
        jsr     CHRGOT          ; 6
        jmp     FIN             ; 3
c64_basic_low_end:
at_arg     = LOW + low_arg - low
at_enter   = LOW + low_enter - low
at_error   = LOW + low_error - low
at_fac     = LOW + low_fac - low
at_fin     = LOW + low_fin - low
at_jsr     = LOW + low_jsr - low
at_port    = LOW + low_port - low
at_stack   = LOW + low_stack - low
; It must end below $0250, which raw::ioinit uses (tests: kernal_float).

LEN = c64_basic_low_end - low

        .section .text.c64_basic,"ax",@progbits
        .globl  c64_basic
; u8 c64_basic(u16 routine /* A, X */, u8 *x /* __rc2/3 */, const u8 *mem /* __rc4/5 */):
; calls the routine with x in FAC and ARG, and `mem` in memory at A (low), Y (high). The
; result goes to *x. Returns 0, or BASIC's error number (*x is as before then). `routine`
; 0: read the text at $0100. IRQs must be blocked and the KERNAL in.
c64_basic:
        pha                     ; 3
        txa                     ; 2
        pha                     ; 3
; Our code at LOW may be gone: raw::ramtas clears it, BASIC's input overwrites it from the
; start. Looking at its first and last bytes is cheaper than copying it every time.
        lda     at_enter        ; 4
        cmp     low_enter       ; 4
        bne     .Lcopy          ; 2
        lda     at_enter+2      ; 4
        cmp     low_enter+2     ; 4
        bne     .Lcopy          ; 2
        lda     LOW+LEN-1       ; 4
        cmp     c64_basic_low_end-1 ; 4
        beq     .Lcopied        ; 3
.Lcopy:
        ldx     #LEN-1          ; 2
1:      lda     low,x           ; 4
        sta     LOW,x           ; 5
        dex                     ; 2
        bpl     1b              ; 3
.Lcopied:
        ldy     #4              ; 2  the two numbers: 5 * 25 cycles
1:      lda     (__rc2),y       ; 5
        sta     at_fac,y        ; 5
        lda     (__rc4),y       ; 5
        sta     at_arg,y        ; 5
        dey                     ; 2
        bpl     1b              ; 3
        ldx     #$72-$4e        ; 2  enough for all routines but FIN
        pla                     ; 4
        sta     at_jsr+2        ; 4
        pla                     ; 4
        sta     at_jsr+1        ; 4
        lda     at_jsr+2        ; 4
        bne     1f              ; 3
        ldx     #$8a-$4e        ; 2
1:      stx     last            ; 4
2:      lda     $4e,x           ; 4
        sta     zero_page2,x    ; 5
        dex                     ; 2
        bpl     2b              ; 3
        ldx     #8              ; 2
1:      lda     $22,x           ; 4
        sta     zero_page1,x    ; 5
        dex                     ; 2
        bpl     1b              ; 3
        lda     at_jsr+2        ; 4
        bne     4f              ; 3
        lda     #<at_fin        ; 2
        sta     at_jsr+1        ; 4
        lda     #>at_fin        ; 2
        sta     at_jsr+2        ; 4
        ldx     #23             ; 2
3:      lda     CHRGET_ROM,x    ; 4
        sta     CHRGET,x        ; 4
        dex                     ; 2
        bpl     3b              ; 3
        lda     #<TEXT          ; 2
        sta     TXTPTR          ; 3
        lda     #>TEXT          ; 2
        sta     TXTPTR+1        ; 3
4:      lda     $0300           ; 4
        sta     vector          ; 4
        lda     $0301           ; 4
        sta     vector+1        ; 4
        lda     #<at_error      ; 2
        sta     $0300           ; 4
        lda     #>at_error      ; 2
        sta     $0301           ; 4
        tsx                     ; 2
        dex                     ; 2  behind the JSR below
        dex                     ; 2
        stx     at_stack+1      ; 4
        lda     #0              ; 2
        sta     $70             ; 3  rounding byte
        sta     $68             ; 3  BASIC sets this to 0 when it starts
        jsr     at_enter        ; 6
        stx     __rc4           ; 3
        lda     vector          ; 4
        sta     $0300           ; 4
        lda     vector+1        ; 4
        sta     $0301           ; 4
        ldx     #8              ; 2
5:      lda     zero_page1,x    ; 4
        sta     $22,x           ; 4
        dex                     ; 2
        bpl     5b              ; 3
        ldx     last            ; 4
6:      lda     zero_page2,x    ; 4
        sta     $4e,x           ; 4
        dex                     ; 2
        bpl     6b              ; 3
        lda     __rc4           ; 3
        bne     8f              ; 2
        ldy     #4              ; 2
7:      lda     at_fac,y        ; 4
        sta     (__rc2),y       ; 6
        dey                     ; 2
        bpl     7b              ; 3
        lda     __rc4           ; 3
8:      rts                     ; 6
