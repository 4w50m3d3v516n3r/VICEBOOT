; c64-data: numbers to text and back, for the fields of a record (whole numbers, `Fixed`, `Money`, `Date`).
;
; In Rust these two took 840 bytes: 32-bit arithmetic with checks for overflow, slices and `Option`s. Here the number lies in
; four bytes of the zero page, and dividing by 10 is the long division of school, one bit after the other.
;
; Calling convention of llvm-mos: pointers in __rc2/3 and __rc4/5, the first byte in A, the second in X; the result in A.
; A function may change __rc2 to __rc19. Cycle counts: 6502, no page crossings.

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
        .zeropage __rc18
        .zeropage __rc19

; The number, lowest byte first.
NUMBER = __rc8
; For `times_ten`: the number once more.
COPY = __rc16

        .section .text.c64_data_digits,"ax",@progbits
        .globl  c64_data_digits
; u8 c64_data_digits(u8 *to /* __rc2/3, 12 bytes */, u32 *number /* __rc4/5 */, u8 behind /* A */, u8 least /* X */)
; Writes the digits of the number into the end of `to`, with a point in front of the last `behind` ones (none if `behind` is
; 0), and at least `least` digits; gives where they begin, 1 to 12. The number may have up to 10 digits; with the point that
; is 11, and so is `least` with it. About 1,100 cycles for each digit.
c64_data_digits:
        sta     __rc6           ; 3  behind
        stx     __rc7           ; 3  least
        ldy     #3              ; 2
1:      lda     (__rc4),y       ; 5  the number into the zero page
        sta     NUMBER,y        ; 5
        dey                     ; 2
        bpl     1b              ; 3
        lda     #0              ; 2
        sta     __rc14          ; 3  digits so far
        ldy     #12             ; 2  Y: where the last character went
.Lnext:
        ; Another digit while there are fewer than `least`, or the number isn't 0 yet.
        lda     __rc14          ; 3
        cmp     __rc7           ; 3
        bcc     .Ldigit         ; 3
        lda     NUMBER          ; 3
        ora     NUMBER+1        ; 3
        ora     NUMBER+2        ; 3
        ora     NUMBER+3        ; 3
        bne     .Ldigit         ; 3
        tya                     ; 2  the first character
        rts                     ; 6
.Ldigit:
        lda     __rc14          ; 3  the point in front of the `behind`th digit (none for behind = 0)
        beq     2f              ; 3
        cmp     __rc6           ; 3
        bne     2f              ; 3
        dey                     ; 2
        lda     #'.'            ; 2
        sta     (__rc2),y       ; 6
        ; NUMBER /= 10, the rest into A: 32 steps, in each one bit of the number goes into A, and 10 out of it if it can.
        ; Then the bit of the quotient is 1: INC sets the lowest bit, which ASL has just made 0.
2:      lda     #0              ; 2
        ldx     #32             ; 2
3:      asl     NUMBER          ; 5
        rol     NUMBER+1        ; 5
        rol     NUMBER+2        ; 5
        rol     NUMBER+3        ; 5
        rol     a               ; 2  at most 19: fits
        cmp     #10             ; 2
        bcc     4f              ; 3
        sbc     #10             ; 2  (carry is set)
        inc     NUMBER          ; 5
4:      dex                     ; 2
        bne     3b              ; 3
        ora     #'0'            ; 2
        dey                     ; 2
        sta     (__rc2),y       ; 6
        inc     __rc14          ; 5
        bne     .Lnext          ; 3  (always: at most 11)

        .size   c64_data_digits, . - c64_data_digits

        .section .text.c64_data_parse,"ax",@progbits
        .globl  c64_data_parse
; u8 c64_data_parse(const u8 *text /* __rc2/3 */, u32 *out /* __rc4/5 */, u8 len /* A */, u8 behind /* X */)
; Reads a number with up to `behind` digits behind a point, as in "-12.5": a '-' at the beginning, digits, and if `behind` isn't 0
; one point. "12" means "12.00" for 2 digits behind the point; ".5" and "7." are numbers too. Writes its digits without the point
; (1250, 50, 700) into `out` and gives 1, or 2 if it is negative. 0: it isn't such a number, or it has more than 32 bits.
c64_data_parse:
        sta     __rc6           ; 3  len
        stx     __rc7           ; 3  how many digits may still come behind the point
        stx     __rc12          ; 3  behind: 0 = no point allowed
        lda     #0              ; 2
        sta     NUMBER          ; 3
        sta     NUMBER+1        ; 3
        sta     NUMBER+2        ; 3
        sta     NUMBER+3        ; 3
        sta     __rc13          ; 3  bit 7: behind the point, bit 6: a digit has come
        tay                     ; 2
        tax                     ; 2  X = 0: positive
        cpy     __rc6           ; 3
        beq     .Lwrong         ; 3  nothing
        lda     (__rc2),y       ; 5
        cmp     #'-'            ; 2
        bne     .Lread          ; 3
        inx                     ; 2  negative
        iny                     ; 2
.Lread:
        cpy     __rc6           ; 3
        beq     .Lend           ; 3
        lda     (__rc2),y       ; 5
        iny                     ; 2
        cmp     #'.'            ; 2
        bne     1f              ; 3
        lda     __rc12          ; 3  a point: allowed?
        beq     .Lwrong         ; 3
        bit     __rc13          ; 3  and the first one?
        bmi     .Lwrong         ; 3
        lda     #$80            ; 2
        ora     __rc13          ; 3
        sta     __rc13          ; 3
        bne     .Lread          ; 3  (always)
1:      sec                     ; 2
        sbc     #'0'            ; 2
        cmp     #10             ; 2
        bcs     .Lwrong         ; 3  not a digit
        sta     __rc14          ; 3
        bit     __rc13          ; 3
        bpl     2f              ; 3
        lda     __rc7           ; 3  behind the point: one more allowed?
        beq     .Lwrong         ; 3
        dec     __rc7           ; 5
2:      lda     #$40            ; 2
        ora     __rc13          ; 3
        sta     __rc13          ; 3
        jsr     .Ltimes_ten     ; 6
        bcs     .Lwrong         ; 3
        clc                     ; 2
        lda     NUMBER          ; 3
        adc     __rc14          ; 3
        sta     NUMBER          ; 3
        bcc     .Lread          ; 3
        inc     NUMBER+1        ; 5
        bne     .Lread          ; 3
        inc     NUMBER+2        ; 5
        bne     .Lread          ; 3
        inc     NUMBER+3        ; 5
        bne     .Lread          ; 3
.Lwrong:
        lda     #0              ; 2
        rts                     ; 6
.Lend:
        bit     __rc13          ; 3  without a digit it isn't a number
        bvc     .Lwrong         ; 3
3:      lda     __rc7           ; 3  "12" means "12.00"
        beq     4f              ; 3
        jsr     .Ltimes_ten     ; 6
        bcs     .Lwrong         ; 3
        dec     __rc7           ; 5
        bne     3b              ; 3  (always)
4:      ldy     #3              ; 2
5:      lda     NUMBER,y        ; 4
        sta     (__rc4),y       ; 6
        dey                     ; 2
        bpl     5b              ; 3
        inx                     ; 2  1 or 2
        txa                     ; 2
        rts                     ; 6

; NUMBER *= 10, as (NUMBER * 4 + NUMBER) * 2. Carry set: it doesn't fit into 32 bits. Changes A and COPY.
.Ltimes_ten:
        lda     NUMBER          ; 3
        sta     COPY            ; 3
        lda     NUMBER+1        ; 3
        sta     COPY+1          ; 3
        lda     NUMBER+2        ; 3
        sta     COPY+2          ; 3
        lda     NUMBER+3        ; 3
        sta     COPY+3          ; 3
        jsr     .Ltwice         ; 6
        bcs     1f              ; 3
        jsr     .Ltwice         ; 6
        bcs     1f              ; 3
        clc                     ; 2
        lda     NUMBER          ; 3
        adc     COPY            ; 3
        sta     NUMBER          ; 3
        lda     NUMBER+1        ; 3
        adc     COPY+1          ; 3
        sta     NUMBER+1        ; 3
        lda     NUMBER+2        ; 3
        adc     COPY+2          ; 3
        sta     NUMBER+2        ; 3
        lda     NUMBER+3        ; 3
        adc     COPY+3          ; 3
        sta     NUMBER+3        ; 3
        bcs     1f              ; 3
.Ltwice:
        asl     NUMBER          ; 5
        rol     NUMBER+1        ; 5
        rol     NUMBER+2        ; 5
        rol     NUMBER+3        ; 5
1:      rts                     ; 6
        .size   c64_data_parse, . - c64_data_parse
