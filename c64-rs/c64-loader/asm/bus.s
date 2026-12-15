; c64-loader: the C64's side of the bus (ADR 0061; the protocol is described in drive.s).
;
; The lines are switched through CIA 2's direction register $DD02, with the latch bits 3 to 5 of $DD00 at 0: an output
; 0 releases its line, an input reads as 1 and the 7406 pulls the line. So an interrupt may switch the VIC bank in
; $DD00 meanwhile (vic::set_bank keeps those bits 0).
;   $3F  all released (the KERNAL's value)    $2F  CLK pulled    $1F  DATA pulled
; $DD00 bit 7 DATA in, bit 6 CLK in: 1 when the line is high (released).
;
; Every wait here is a minimum: an interrupt, a bad line or sprites make it longer, never shorter. That is why the
; loader works with any interrupts. The drive answers an edge within 13 µs; we read 20 cycles after it (19.6 µs on the
; fastest machine, NTSC).
;
; Calling convention of llvm-mos: pointers in __rc2/3, bytes in A, then X; a 16-bit result in A (low) and X. (A u16
; argument would come in A and X too, not in __rc4/5: so `room` is two bytes.)
; A function may change __rc2 to __rc19. Cycle counts: 6502, no page crossings (a crossing only makes a wait longer).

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

        .set PRA, 0xDD00
        .set DDRA, 0xDD02
        .set RELEASED, 0x3F
        .set CLK, 0x2F
        .set DATA, 0x1F

        .set TO, __rc2          ; c64_loader_block
        .set ROOM, __rc4
        .set VALUE, __rc6       ; the byte being received or sent
        .set STORE, __rc7       ; bytes to keep of a packet
        .set HEADER, __rc8
        .set LAST, __rc9        ; index of the last byte to keep
        .set CODE, __rc10

; c64_loader_hello() -> A: 0 the drive's program runs and waits; 1 no answer in about 2 seconds.
        .section .text.c64_loader_hello,"ax",@progbits
        .globl c64_loader_hello
c64_loader_hello:
        lda #RELEASED
        sta DDRA
        lda PRA
        and #$07                ; the latch bits of ATN, CLK and DATA: 0
        sta PRA
        lda #3
        sta VALUE
        ldx #0
        ldy #0
1:      bit PRA                 ; until the drive pulls CLK (V: CLK in)
        bvc 2f
        dex
        bne 1b                  ; 256 * 11 cycles
        dey
        bne 1b                  ; * 256: 0.7 s
        dec VALUE
        bne 1b
        lda #1
        rts
2:      lda #DATA               ; seen: pull DATA
        sta DDRA
3:      bit PRA                 ; until the drive releases CLK
        bvc 3b
        lda #RELEASED
        sta DDRA
        lda #0
        rts

; c64_loader_send(A): sends a byte to the drive: 8 edges of CLK, each with a bit on DATA (pulled = 1), every one 40
; cycles long; the drive sees an edge within 11 µs and reads DATA 6 µs later, and looks for the next 11 µs after that. Afterwards both lines are released; the
; drive is busy (pulls DATA) at most 60 µs after the last edge: so after the last byte of a command, wait (`wait100`)
; before you look at DATA.
        .section .text.c64_loader_send,"ax",@progbits
        .globl c64_loader_send
c64_loader_send:
        sta VALUE
        ldy #8
        ldx #RELEASED
1:      txa                     ; 2
        eor #$10                ; 2   CLK: pulled, released, ...
        tax                     ; 2
        asl VALUE               ; 5
        bcc 2f                  ; 3 / 2
        and #$DF                ; 2   a 1: DATA pulled
2:      sta DDRA                ; 4   the edge
        jsr wait28              ; 28
        dey                     ; 2
        bne 1b                  ; 3   40 from edge to edge, or more
        jsr wait28
        lda #RELEASED           ; DATA released (CLK is, after 8 edges)
        sta DDRA
        rts

; c64_loader_wait_dos() -> A: 0 when the drive releases DATA, 1 after about 3 seconds without. After the command that
; resets the drive (and c64_loader_wait100): the DOS releases DATA when it is ready for ATN again.
        .section .text.c64_loader_wait_dos,"ax",@progbits
        .globl c64_loader_wait_dos
c64_loader_wait_dos:
        lda #4
        sta VALUE
        ldx #0
        ldy #0
1:      bit PRA                 ; 4   N: DATA in
        bmi 2f                  ; 2
        dex                     ; 2
        bne 1b                  ; 3   256 * 11 cycles
        dey
        bne 1b                  ; * 256: 0.7 s
        dec VALUE
        bne 1b
        lda #1
        rts
2:      lda #0
        rts

; 100 cycles or more.
        .section .text.c64_loader_wait100,"ax",@progbits
        .globl c64_loader_wait100
c64_loader_wait100:
        jsr wait28              ; 6 + 28 + ...
        jsr wait28
        jsr wait28
        rts

; jsr wait28 takes 28 cycles: jsr 6, 8 nop 16, rts 6. wait16: 16 (jsr 6, 2 nop, rts 6).
wait28:
        nop
        nop
        nop
        nop
        nop
        nop
wait16:
        nop
        nop
        rts

; Receives a byte into A, the slower way (headers, error numbers, bytes that don't fit): from each edge 20 cycles to
; the read, 41 from edge to edge. Changes X, Y, VALUE.
receive:
        ldy #8
        ldx #RELEASED
1:      txa                     ; 2
        eor #$10                ; 2
        tax                     ; 2
        sta DDRA                ; 4   the edge
        jsr wait16              ; 16
        lda PRA                 ; 4   read: 20 after the edge
        asl                     ; 2   C: DATA
        rol VALUE               ; 5
        dey                     ; 2
        bne 1b                  ; 3
        lda VALUE
        rts

; c64_loader_block(to: *mut u8 (__rc2/3), room_low A, room_high X) -> A: header, X: the error number if A is 255.
; Waits until the drive has a packet; keeps min(header, room) of its bytes at `to`, receives the rest without keeping
; it; then the ack.
        .section .text.c64_loader_block,"ax",@progbits
        .globl c64_loader_block
c64_loader_block:
        sta ROOM
        stx ROOM+1
1:      bit PRA                 ; until the drive releases DATA: ready
        bpl 1b
        jsr receive
        sta HEADER
        bne 7f
        jmp ack                 ; 0: the end of the file
7:      cmp #255
        bne 2f
        jsr receive             ; 255: an error, its number
        sta CODE
        jmp ack
2:      ldx ROOM+1              ; STORE = min(header, room)
        bne 3f
        cmp ROOM
        bcc 3f
        lda ROOM
3:      sta STORE
        tax
        bne 4f
        jmp rest                ; no room at all
4:      dex
        stx LAST
        ldy #0
; The fast part: 8 bits a byte, unrolled. The bit of an edge is shifted in after the next edge, in the time we wait
; anyway; the byte is stored after the first edge of the next one. From an edge to its read 20 cycles (22 for the
; first bit of a byte); the drive needs 10 more between bytes, and gets them: from the last edge of a byte to the first
; of the next 34 (20 + cpy 3 + beq 2 + jmp 3 + ldx 2 + stx 4). (The 8 bits are too long for a branch back.)
        ldx #CLK                ; 2   the first byte: nothing to store before it
        stx DDRA                ; 4   edge 1
        jsr wait16              ; 16
        lda PRA                 ; 4   read: 20
        jmp bit2
byte:
        ldx #CLK                ; 2
        stx DDRA                ; 4   edge 1
        asl                     ; 2   the last bit of the byte before
        rol VALUE               ; 5
        lda VALUE               ; 3
        sta (TO),y              ; 6
        iny                     ; 2
        lda PRA                 ; 4   read: 22
bit2:
        .irp edge, RELEASED, CLK, RELEASED, CLK, RELEASED, CLK, RELEASED
        ldx #\edge              ; 2
        stx DDRA                ; 4   the edge
        asl                     ; 2   the bit before
        rol VALUE               ; 5
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        bit VALUE               ; 3   (only time)
        lda PRA                 ; 4   read: 20
        .endr
        cpy LAST                ; 3
        beq 6f                  ; 2
        jmp byte                ; 3
6:      asl                     ; the last byte
        rol VALUE
        lda VALUE
        sta (TO),y
; The bytes that don't fit: received, not kept.
rest:
        lda HEADER
        sec
        sbc STORE
        beq ack
        sta STORE
5:      jsr receive
        dec STORE
        bne 5b
; The ack: CLK pulled for 40 cycles or more; the drive pulls DATA (busy) within 17 µs of seeing it.
ack:
        lda #CLK
        sta DDRA
        jsr wait28
        jsr wait16
        lda #RELEASED
        sta DDRA
        lda HEADER
        ldx CODE
        rts
