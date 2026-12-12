; c64-irq: the stable raster. CIA 2 timer B runs with the period of one
; raster line, so its value is the beam's position in the line. The entry code
; reads it and waits the rest of the line, cycle by cycle (ADR 0041).
; llvm-mos C calling convention: 8-bit argument and result in A, second
; argument in X, 16-bit result in A (low) and X (high).

        .section .bss.c64_stable,"aw",@nobits
cnt:    .zero 1
best:   .zero 1

        .section .text.c64_stable_measure,"ax",@progbits
        .globl  c64_stable_measure
; u16 c64_stable_measure(void): CPU cycles of 128 raster lines, up to 50 too
; many or too few. Uses CIA 2 timer B and leaves it stopped.
c64_stable_measure:
        lda     #$ff
        sta     $dd06
        sta     $dd07
        lda     $d012
.La:    cmp     $d012           ; until the next line begins
        beq     .La
        lda     #$19            ; load, one-shot, start
        sta     $dd0f
        ldx     #128
.Ll:    lda     $d012
.Lb:    cmp     $d012
        beq     .Lb
        dex
        bne     .Ll
        lda     #0              ; stop
        sta     $dd0f
        lda     #$ff
        sec
        sbc     $dd06
        pha
        lda     #$ff
        sbc     $dd07
        tax
        pla
        rts

        .section .text.c64_stable_sample,"ax",@progbits
        .globl  c64_stable_sample
; u8 c64_stable_sample(u8 n): the timer's value right after a line begins, the
; highest of n samples (2 lines each).
;
; The poll loop takes 7 cycles, so it sees a new line d = 0 to 6 cycles late.
; From one sample's reading of $d012 to the next one's first it is always
; 2+4+4+9+2+59+6+3+4+4 = 97 cycles, two lines are 126, 130 or 128: the next d
; is d + 97 - 126 (130, 128) modulo 7, a step of 6 (2, 4). 7 is a prime, so 7
; samples in a row have every d once, also d = 0: the highest timer value.
        .p2align 7              ; all branches inside one page
c64_stable_sample:
        sta     cnt
        lda     #0
        sta     best
.Ls:    ldx     $d012           ; 4
.Lw:    cpx     $d012           ; 4  reads in its last cycle
        beq     .Lw             ; 3, 2 at the end
        lda     $dd06           ; 4  reads 6 cycles after cpx did
        cmp     best            ; 4
        bcc     .Llow           ; 2    / 3    9 cycles either way
        sta     best            ; 4
        jmp     .Ln             ; 3
.Llow:  nop                     ;        2
        nop                     ;        2
        nop                     ;        2
.Ln:    ldx     #12             ; 2
.Ld:    dex                     ; 2
        bne     .Ld             ; 3 = 59
        dec     cnt             ; 6
        bne     .Ls             ; 3
        lda     best
        rts

        .section .text.c64_stable_shift,"ax",@progbits
        .globl  c64_stable_shift
; void c64_stable_shift(u8 once, u8 latch): makes one period once + 1 cycles
; long, the following ones latch + 1. IRQs blocked.
c64_stable_shift:
        tay                     ; 2
.Lt:    lda     $dd06           ; 4  wait for the middle of a period
        cmp     #30             ; 2
        bcc     .Lt             ; 2
        cmp     #50             ; 2
        bcs     .Lt             ; 2
        sty     $dd06           ; 4  at least 18 cycles before the reload
        ldy     #12             ; 2
.Lv:    dey                     ; 2
        bne     .Lv             ; 3 = 59: the reload is over, the next one
        stx     $dd06           ; 4  comes 63 cycles and more after it
        rts

        .section .text.c64_stable_wait,"ax",@progbits
        .globl  c64_stable_wait, c64_stable_line
; Called by the raster entry with the line to wait for in c64_stable_line;
; jumps to the handler (jmp (c64_irq_vec)) at a fixed cycle of the next line.
; The handler's rts goes back to the entry code.
;
; Cycles from the first one of that line, for the earliest case:
;   0  lda $d012 reads the new line (the poll is up to 14 later)
;  14  lda $dd06 reads t = M - 8; M = cycles per line - 24 (Rust: phase)
;  15  sec to adc 12, sta 4, jmp 3, the slide (t - 12) + 2, jmp 5
; = 29 + t = 21 + M = cycles per line - 3 for the handler's first
; instruction: the same in every case, because a later poll reads a lower t.
;
; Too late (another handler, an NMI while polling): it starts on the same
; cycle of a later line.
; - It waits only while the line is 1 to 8 lines ahead. A plain "less than"
;   would wait most of a frame once $d012 has restarted at 0 (after line 255
;   and at the end of the frame).
; - t can be anything then. Only 12 to 59 is used, else the timer is read
;   again: a CIA timer never shows 0, it shows its start value (62 to 64) for
;   two cycles instead, so that one is ambiguous.
        .p2align 7              ; the slide must not cross a page
c64_stable_wait:
.Lp:    lda     $d012           ; 4
        sec                     ; 2
        sbc     c64_stable_line ; 4
        cmp     #$f8            ; 2
        bcs     .Lp             ; 3, 2 at the end
.Lt2:   lda     $dd06           ; 4
        sec                     ; 2
        sbc     #12             ; 2
        cmp     #48             ; 2
        bcs     .Lt2            ; 2
        eor     #$ff            ; 2
        adc     #mos16lo(.Lend) ; 2  carry is clear: .Lend - 1 - (t - 12)
        sta     .Lj + 1         ; 4
.Lj:    jmp     .Lslide         ; 3  low byte changed
.Lslide:
; Entered n bytes before the end it takes n + 1 cycles: cmp #$c9 (2 cycles,
; 2 bytes) over and over, at the end cmp $ea (3) or cmp #$c5, nop (2 + 2).
        .fill   48, 1, 0xc9
        .byte   0xc5
        nop
.Lend:
        jmp     (c64_irq_vec)   ; 5

        .section .bss.c64_stable_line,"aw",@nobits
c64_stable_line: .zero 1
