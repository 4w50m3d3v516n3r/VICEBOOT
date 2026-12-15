; c64-crunch: checks packed data (ZX0, see unpack.s) before it is unpacked, without writing anything: that it doesn't end
; too early, that every copy reads only bytes already unpacked, and that it unpacks to its length exactly. For data that
; a program gets while it runs; data in the program is checked by the compiler (`Packed::new`, a `const fn`).
;
; Everything that is added is compared with what is left before, so nothing can wrap around. An error deep in the
; subroutines leaves through the stack pointer of the beginning.
;
; Calling convention of llvm-mos: pointers in __rc2/3 and __rc4/5, the first byte in A, the second in X; the result in A.
; Cycle counts: 6502, no page crossings.

        .include "imag.inc"
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5
        .zeropage __rc6
        .zeropage __rc7
        .zeropage __rc8
        .zeropage __rc9
        .zeropage __rc10
        .zeropage __rc11
        .zeropage __rc12
        .zeropage __rc13
        .zeropage __rc14
        .zeropage __rc15
        .zeropage __rc16
        .zeropage __rc17

SRC = __rc2             ; the next packed byte
END = __rc4             ; behind the last packed byte
BITS = __rc6            ; bits still to read, highest first, and a 1 behind them
LOW = __rc7             ; the low byte of a new place
LEN = __rc8             ; a length, or the high part of a place (2 bytes)
OFFSET = __rc10         ; how far back copies read (2 bytes)
OUT = __rc12            ; how many bytes would be unpacked so far (2 bytes)
SIZE = __rc14           ; how many it must be (2 bytes)
STACK = __rc16          ; the stack pointer of the beginning
INVERT = __rc17         ; 1: the bits of a gamma code come inverted (the high part of a place)

; The answers.
OK = 0
SHORT = 1               ; the data ends too early
DAMAGED = 2             ; a copy from before the beginning, or a number that is too large
MORE = 3                ; it unpacks to more than SIZE
OTHER = 4               ; it ends before SIZE
BEHIND = 5              ; there is more behind its end

        .section .text.c64_crunch_check,"ax",@progbits
        .globl  c64_crunch_check
; u8 c64_crunch_check(const u8 *packed /* __rc2/3, behind the header */, const u8 *end /* __rc4/5 */, u8 size_low /* A */,
;                     u8 size_high /* X */)
c64_crunch_check:
        sta     SIZE            ; 3
        stx     SIZE+1          ; 3
        tsx                     ; 2
        stx     STACK           ; 3
        lda     #$80            ; 2  no bits yet
        sta     BITS            ; 3
        lda     #1              ; 2  the place before the first copy: 1 back
        sta     OFFSET          ; 3
        lda     #0              ; 2
        sta     OFFSET+1        ; 3
        sta     OUT             ; 3
        sta     OUT+1           ; 3
        sta     INVERT          ; 3
.Lliterals:
        jsr     .Lgamma         ; 6  LEN bytes as they are: are they there?
        sec                     ; 2  END - SRC: what is left
        lda     END             ; 3
        sbc     SRC             ; 3
        tax                     ; 2
        lda     END+1           ; 3
        sbc     SRC+1           ; 3
        cmp     LEN+1           ; 3
        bcc     3f              ; 2
        bne     1f              ; 2
        cpx     LEN             ; 2
        bcs     1f              ; 2
3:      jmp     .Lshort         ; 3
1:      clc                     ; 2  SRC += LEN
        lda     SRC             ; 3
        adc     LEN             ; 3
        sta     SRC             ; 3
        lda     SRC+1           ; 3
        adc     LEN+1           ; 3
        sta     SRC+1           ; 3
        jsr     .Lroom          ; 6
        jsr     .Lbit           ; 6  1: a new place
        bcs     .Lnew           ; 2
        jsr     .Lgamma         ; 6  0: a copy from the last place
        jsr     .Lback          ; 6
        jsr     .Lroom          ; 6
        jsr     .Lbit           ; 6  0: literals, 1: a new place
        bcc     .Lliterals      ; 2
.Lnew:
        inc     INVERT          ; 5  the high part of the place, 1 to 256
        jsr     .Lgamma         ; 6
        dec     INVERT          ; 5
        lda     LEN+1           ; 3
        beq     .Lplace         ; 2
        cmp     #1              ; 2  256: the end; more: damaged
        bne     .Ldamaged       ; 2
        lda     LEN             ; 3
        bne     .Ldamaged       ; 2
        lda     OUT             ; 3  all of it, and nothing behind?
        cmp     SIZE            ; 3
        bne     .Lother         ; 2
        lda     OUT+1           ; 3
        cmp     SIZE+1          ; 3
        bne     .Lother         ; 2
        lda     SRC             ; 3
        cmp     END             ; 3
        bne     .Lbehind        ; 2
        lda     SRC+1           ; 3
        cmp     END+1           ; 3
        bne     .Lbehind        ; 2
        lda     #OK             ; 2
        rts                     ; 6
.Lplace:
        lda     LEN             ; 3  OFFSET = high * 128 - (low byte >> 1)
        lsr     a               ; 2
        sta     OFFSET+1        ; 3
        lda     #0              ; 2
        ror     a               ; 2
        sta     OFFSET          ; 3
        jsr     .Lbyte          ; 6  the low byte
        sta     LOW             ; 3
        lsr     a               ; 2
        eor     #$FF            ; 2
        sec                     ; 2
        adc     OFFSET          ; 3
        sta     OFFSET          ; 3
        lda     OFFSET+1        ; 3
        adc     #$FF            ; 2
        sta     OFFSET+1        ; 3
        jsr     .Lback          ; 6
        lsr     LOW             ; 5  the first bit of the length
        jsr     .Lgamma_c       ; 6
        inc     LEN             ; 5  the length is one more
        bne     2f              ; 2
        inc     LEN+1           ; 5
        beq     .Lmore          ; 2  65,536
2:      jsr     .Lroom          ; 6
        jsr     .Lbit           ; 6  0: literals, 1: a new place
        bcs     .Lnew           ; 2
        jmp     .Lliterals      ; 3

.Lshort:
        lda     #SHORT          ; 2
        .byte   $2C             ; 4  BIT abs: jumps over the next LDA
.Ldamaged:
        lda     #DAMAGED        ; 2
        .byte   $2C             ; 4
.Lmore:
        lda     #MORE           ; 2
        .byte   $2C             ; 4
.Lother:
        lda     #OTHER          ; 2
        .byte   $2C             ; 4
.Lbehind:
        lda     #BEHIND         ; 2
        ldx     STACK           ; 3  back out of all subroutines
        txs                     ; 2
        rts                     ; 6

; A copy from OFFSET back: only if OUT bytes are that many.
.Lback:
        lda     OUT+1           ; 3
        cmp     OFFSET+1        ; 3
        bcc     .Ldamaged       ; 2
        bne     1f              ; 2
        lda     OUT             ; 3
        cmp     OFFSET          ; 3
        bcc     .Ldamaged       ; 2
1:      rts                     ; 6

; OUT += LEN, if SIZE - OUT is that much.
.Lroom:
        sec                     ; 2
        lda     SIZE            ; 3
        sbc     OUT             ; 3
        tax                     ; 2
        lda     SIZE+1          ; 3
        sbc     OUT+1           ; 3
        cmp     LEN+1           ; 3
        bcc     .Lmore          ; 2
        bne     1f              ; 2
        cpx     LEN             ; 2
        bcc     .Lmore          ; 2
1:      clc                     ; 2
        lda     OUT             ; 3
        adc     LEN             ; 3
        sta     OUT             ; 3
        lda     OUT+1           ; 3
        adc     LEN+1           ; 3
        sta     OUT+1           ; 3
        rts                     ; 6

; LEN = an interlaced Elias gamma code, at most 16 bits; inverted if INVERT is 1. `.Lgamma_c` takes the first bit from the
; carry.
.Lgamma:
        jsr     .Lbit           ; 6
.Lgamma_c:
        lda     #1              ; 2  (LDA and STA keep the carry)
        sta     LEN             ; 3
        lda     #0              ; 2
        sta     LEN+1           ; 3
        bcs     2f              ; 2  1: no more bits
1:      lda     LEN+1           ; 3  one more bit would be lost
        bmi     .Ldamaged       ; 2
        jsr     .Lbit           ; 6
        rol     LEN             ; 5
        rol     LEN+1           ; 5
        lda     LEN             ; 3
        eor     INVERT          ; 3
        sta     LEN             ; 3
        jsr     .Lbit           ; 6  more?
        bcc     1b              ; 2
2:      rts                     ; 6

; The next bit, into the carry.
.Lbit:
        asl     BITS            ; 5
        bne     1f              ; 2
        jsr     .Lbyte          ; 6  the byte of bits is empty (its 1 went into the carry)
        sec                     ; 2  the 1 behind the bits
        rol     a               ; 2
        sta     BITS            ; 3
1:      rts                     ; 6

; The next packed byte, into A, if there is one.
.Lbyte:
        lda     SRC             ; 3
        cmp     END             ; 3
        bne     1f              ; 2
        lda     SRC+1           ; 3
        cmp     END+1           ; 3
        bne     1f              ; 2
        jmp     .Lshort         ; 3
1:      ldy     #0              ; 2
        lda     (SRC),y         ; 5
        inc     SRC             ; 5
        bne     2f              ; 2
        inc     SRC+1           ; 5
2:      rts                     ; 6
        .size   c64_crunch_check, . - c64_crunch_check
