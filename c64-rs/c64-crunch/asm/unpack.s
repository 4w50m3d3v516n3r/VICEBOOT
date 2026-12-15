; c64-crunch: unpacks data in the ZX0 format (version 2, forward), by Einar Saukas (https://github.com/einar-saukas/ZX0).
; Written for this SDK from the description of the format, not from another unpacker.
;
; The packed data is a row of blocks, and one bit says which kind comes next:
;   literals                   0  length            the bytes
;   copy from the last place   0  length                         (only after literals)
;   copy from a new place      1  high+1  low byte  length-1     (high = 256: the end)
; The first block is always literals, without its bit. Lengths are interlaced Elias gamma codes: begin with 1; while the
; next bit is 0, take one more bit into the number. For the place, these bits come inverted. The low byte of a new place
; holds 7 bits of it; its lowest bit is the first bit of the length. Bits come from bytes between the data, highest first.
;
; Calling convention of llvm-mos: pointers in __rc2/3 and __rc4/5; a function may change __rc2 to __rc19.
; Cycle counts: 6502, no page crossings.
;
; Speed, measured (crunch_unpack): see c64-notes.md, "Unpacking".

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

SRC = __rc2             ; the next packed byte
DST = __rc4             ; where the next unpacked byte goes
BITS = __rc6            ; bits still to read, highest first, and a 1 behind them
LOW = __rc7             ; the low byte of a new place, for a moment
LEN = __rc8             ; a length, or the high part of a place (2 bytes)
OFFSET = __rc10         ; how far back copies read (2 bytes)
FROM = __rc12           ; where a copy reads (2 bytes)

        .section .text.c64_crunch_unpack,"ax",@progbits
        .globl  c64_crunch_unpack
; void c64_crunch_unpack(const u8 *packed /* __rc2/3, behind the header */, u8 *to /* __rc4/5 */)
; The data must be checked before (`Packed::check` in Rust): here nothing is.
c64_crunch_unpack:
        lda     #$80            ; 2  no bits yet: only the 1 behind them
        sta     BITS            ; 3
        lda     #1              ; 2  the place before the first copy: 1 back
        sta     OFFSET          ; 3
        lda     #0              ; 2
        sta     OFFSET+1        ; 3
.Lliterals:
        jsr     .Lgamma         ; 6  LEN bytes as they are
        ldy     #0              ; 2
        lda     LEN+1           ; 3  256 or more: rare, through .Lcopy
        beq     1f              ; 3
        jmp     .Lmany          ;
1:      lda     (SRC),y         ; 5  19 cycles a byte
        sta     (DST),y         ; 6
        iny                     ; 2
        cpy     LEN             ; 3
        bne     1b              ; 3
        tya                     ; 2  both on by LEN
        clc                     ; 2
        adc     SRC             ; 3
        sta     SRC             ; 3
        bcc     2f              ; 3
        inc     SRC+1           ; 5
2:      tya                     ; 2
        clc                     ; 2
        adc     DST             ; 3
        sta     DST             ; 3
        bcc     .Lafter         ; 3
        inc     DST+1           ; 5
.Lafter:
        asl     BITS            ; 5  1: a new place
        bne     1f              ; 3
        jsr     .Lrefill        ;    (when the byte of bits is empty: 32 cycles)
1:      bcs     .Lnew           ; 3
        jsr     .Lgamma         ; 6  0: a copy from the last place
        jsr     .Lcopy_back     ; 6
        asl     BITS            ; 5  then 0: literals, 1: a new place
        bne     2f              ; 3
        jsr     .Lrefill        ;
2:      bcc     .Lliterals      ; 3
.Lnew:
        ; The high part of the place, 1 to 256, its bits inverted.
        lda     #1              ; 2
        sta     LEN             ; 3
        lda     #0              ; 2
        sta     LEN+1           ; 3
3:      asl     BITS            ; 5  1: no more bits
        bne     4f              ; 3
        jsr     .Lrefill        ;
4:      bcs     5f              ; 3
        asl     BITS            ; 5  the next bit, inverted
        bne     6f              ; 3
        jsr     .Lrefill        ;
6:      rol     LEN             ; 5
        rol     LEN+1           ; 5
        lda     LEN             ; 3
        eor     #1              ; 2
        sta     LEN             ; 3
        jmp     3b              ; 3
5:      lda     LEN+1           ; 3  256: the end
        bne     .Ldone          ; 2
        ; OFFSET = high * 128 - (low byte >> 1): high >> 1 is its high byte, the lowest bit of high goes to bit 7.
        lda     LEN             ; 3
        lsr     a               ; 2
        sta     OFFSET+1        ; 3
        lda     #0              ; 2
        ror     a               ; 2
        sta     OFFSET          ; 3
        ldy     #0              ; 2
        lda     (SRC),y         ; 5  the low byte
        sta     LOW             ; 3
        inc     SRC             ; 5
        bne     7f              ; 3
        inc     SRC+1           ; 5
7:      lsr     a               ; 2  without its lowest bit
        eor     #$FF            ; 2  OFFSET - A = OFFSET + (A xor $FF) + 1
        sec                     ; 2
        adc     OFFSET          ; 3
        sta     OFFSET          ; 3
        lda     OFFSET+1        ; 3
        adc     #$FF            ; 2
        sta     OFFSET+1        ; 3
        lsr     LOW             ; 5  its lowest bit: the first bit of the length
        jsr     .Lgamma_c       ; 6
        inc     LEN             ; 5  the length is one more
        bne     8f              ; 3
        inc     LEN+1           ; 5
8:      jsr     .Lcopy_back     ; 6
        asl     BITS            ; 5  then 0: literals, 1: a new place
        bne     9f              ; 3
        jsr     .Lrefill        ;
9:      bcs     .Lnew           ; 3
        jmp     .Lliterals      ; 3
.Ldone:
        rts                     ; 6

; 256 bytes as they are, or more: through .Lcopy, which reads from FROM.
.Lmany:
        lda     SRC             ; 3
        sta     FROM            ; 3
        lda     SRC+1           ; 3
        sta     FROM+1          ; 3
        jsr     .Lcopy          ; 6
        lda     FROM            ; 3  the packed data goes on behind them
        sta     SRC             ; 3
        lda     FROM+1          ; 3
        sta     SRC+1           ; 3
        jmp     .Lafter         ; 3

; LEN = a length: an interlaced Elias gamma code. `.Lgamma_c` takes its first bit from the carry.
.Lgamma:
        asl     BITS            ; 5
        bne     .Lgamma_c       ; 3
        jsr     .Lrefill        ;
.Lgamma_c:
        lda     #1              ; 2  (LDA and STA keep the carry)
        sta     LEN             ; 3
        lda     #0              ; 2
        sta     LEN+1           ; 3
        bcs     2f              ; 3  1: no more bits
1:      asl     BITS            ; 5  the next bit
        bne     3f              ; 3
        jsr     .Lrefill        ;
3:      rol     LEN             ; 5
        rol     LEN+1           ; 5
        asl     BITS            ; 5  more?
        bne     4f              ; 3
        jsr     .Lrefill        ;
4:      bcc     1b              ; 3
2:      rts                     ; 6

; The byte of bits was empty (only its 1 went out, into the carry): the next byte, its highest bit into the carry, a 1
; behind the others.
.Lrefill:
        ldy     #0              ; 2
        lda     (SRC),y         ; 5
        rol     a               ; 2
        sta     BITS            ; 3
        inc     SRC             ; 5  (INC keeps the carry)
        bne     1f              ; 3
        inc     SRC+1           ; 5
1:      rts                     ; 6

; Copies LEN bytes from OFFSET bytes back.
.Lcopy_back:
        lda     DST             ; 3
        sec                     ; 2
        sbc     OFFSET          ; 3
        sta     FROM            ; 3
        lda     DST+1           ; 3
        sbc     OFFSET+1        ; 3
        sta     FROM+1          ; 3
        ; and on into .Lcopy

; Copies LEN bytes (1 to 65,535) from FROM to DST, one after the other, and moves both on: a copy may read what it has
; just written (a place 1 back repeats one byte). First LEN's low byte many, then whole pages of 256.
.Lcopy:
        ldy     #0              ; 2
        ldx     LEN+1           ; 3  whole pages
        lda     LEN             ; 3
        beq     .Lpages         ; 2
1:      lda     (FROM),y        ; 5  19 cycles a byte
        sta     (DST),y         ; 6
        iny                     ; 2
        cpy     LEN             ; 3
        bne     1b              ; 3
        tya                     ; 2  both on by LEN's low byte
        clc                     ; 2
        adc     DST             ; 3
        sta     DST             ; 3
        bcc     2f              ; 3
        inc     DST+1           ; 5
2:      tya                     ; 2
        clc                     ; 2
        adc     FROM            ; 3
        sta     FROM            ; 3
        bcc     .Lpages         ; 3
        inc     FROM+1          ; 5
.Lpages:
        txa                     ; 2
        beq     4f              ; 2
        ldy     #0              ; 2
3:      lda     (FROM),y        ; 5  16 cycles a byte
        sta     (DST),y         ; 6
        iny                     ; 2
        bne     3b              ; 3
        inc     FROM+1          ; 5
        inc     DST+1           ; 5
        dex                     ; 2
        bne     3b              ; 3
4:      rts                     ; 6
        .size   c64_crunch_unpack, . - c64_crunch_unpack
