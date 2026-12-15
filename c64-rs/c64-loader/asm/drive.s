; c64-loader: the program for the drive (1541, 1570, 1571; ADR 0061). The C64 writes it into the drive's memory at
; $0500 with M-W and starts it with M-E. It runs until the C64 sends a name of length 0 or pulls ATN, and then resets
; the drive, so that the DOS forgets the buffers we used (the BAM may have been in one of them). The reset pulls DATA
; at once (1541-rom-src vector.s, patch5) and releases it in the idle loop, after the DOS has turned on its ATN
; interrupt: until then the C64 must not pull ATN, or the DOS never sees it and the bus hangs. The C64 waits for DATA.
;
; It lies in the C64 program as data. Absolute addresses inside it are written `label - drive + D`: the difference of
; two labels in one section is a number, so the assembler can do it. Branches are relative and need nothing.
;
; Cycle counts: the drive's 6502 at 1 MHz, so cycles are microseconds. No page crossings in the timed loops (they
; would make the drive slower by one cycle per crossing: fine for the waits, counted for the sending).
;
; The bus, from the drive: VIA 1 port B ($1800). Bit 0 DATA in, 1 DATA out, 2 CLK in, 3 CLK out, 4 ATNA, 7 ATN in.
; An input reads 1 when its line is low; an output 1 pulls its line low. ATNA stays 0: with ATN released, the drive's
; hardware then leaves DATA alone.
;
; The protocol (the C64's side is bus.s):
;   start      the drive pulls CLK; the C64 pulls DATA; the drive releases CLK; the C64 releases DATA.
;   C64→drive  a byte is 8 edges of CLK made by the C64 (pull, release, ...), each with a bit on DATA (pulled = 1),
;              highest bit first. The drive reads DATA 6 µs after it saw the edge. Command: the length of a name
;              (1 to 16) and its bytes; length 0 = back to the DOS.
;   busy       the drive pulls DATA while it reads the disk; it releases DATA when a packet is ready.
;   drive→C64  a byte is 8 edges of CLK made by the C64; for each the drive puts the next bit on DATA (released = 1)
;              at most 13 µs after the edge, and keeps it until the next edge.
;   packet     a header: 1 to 254 data bytes follow; 0 the file is complete; 255 an error, its number follows.
;   ack        after a packet the C64 pulls CLK (a 9th edge); the drive pulls DATA (busy) and waits until the C64
;              releases CLK.

        .section .rodata.c64_loader_drive,"a",@progbits
        .globl c64_loader_drive
        .globl c64_loader_drive_end

        .set D, 0x0500          ; where it runs
        .set PB, 0x1800
        .set JOB, 0x00          ; job code for buffer 0: $80 read; afterwards 1 OK, 2 to 11 errors (DOS: +18), 15 no disk
        .set TRACK, 0x06        ; track and sector of job 0
        .set SECTOR, 0x07
        .set BUF, 0x0300        ; buffer 0
        .set NAME, 0x0400       ; the name the C64 sent (buffer 1: the DOS doesn't use it while we run)
        ; Zero page: r0 to result of the DOS ($86-$8E). The disk controller, which goes on running in the drive's
        ; interrupt, never uses them (1541-rom-src, lcc.*.s); the DOS main loop, which does, doesn't run.
        .set BYTE, 0x86         ; the byte being received or sent
        .set LENGTH, 0x87       ; length of the name
        .set ENTRY, 0x88        ; directory entry being compared
        .set END, 0x89          ; behind the last byte of the block to send (0: 256)
        .set SKIP, 0x8A         ; bytes still to leave out at the start of the file: its address
        .set CODE, 0x8B         ; error number for the C64
        .set COUNT, 0x8C        ; packet header
        .set STACK, 0x8D        ; stack pointer at the start, for errors
        .set FIRST, 0x8E        ; the first byte of the block to send

c64_loader_drive:
        sei                     ; interrupts only while a job runs (`read`)
        tsx
        stx STACK
        lda #$08                ; pull CLK: the program runs
        sta PB
1:      lda PB                  ; until the C64 pulls DATA
        lsr
        bcc 1b
        lda #0                  ; release CLK
        sta PB
2:      lda PB                  ; until the C64 releases DATA
        lsr
        bcs 2b

; Waits for a command: the length of a name, then its bytes.
command:
        ldx STACK               ; after an error, from deep inside
        txs
        lda #0                  ; release DATA (busy since the last ack): the C64 sends on it
        sta PB
        jsr receive - c64_loader_drive + D
        beq quit                ; length 0
        sta LENGTH
        ldx #0
1:      jsr receive - c64_loader_drive + D
        sta NAME,x
        inx
        cpx LENGTH
        bne 1b
        lda #$02                ; pull DATA: busy
        sta PB
        jsr find - c64_loader_drive + D
        lda #2                  ; the file's first two bytes are its address: left out, as file::load does
        sta SKIP

; Sends the block TRACK/SECTOR and those after it.
block:
        jsr read - c64_loader_drive + D
        lda #0                  ; a full block: bytes 2 to 255, END = 256
        ldx BUF                 ; next track; 0: the last block, and BUF+1 is the position of its last byte
        bne 1f
        ldx BUF+1
        inx
        txa
1:      sta END
        lda #2                  ; the first byte to send
        clc
        adc SKIP                ; 2 or 4
        tax
        ldy #0
        sty SKIP
        ; header = END - first, 1 to 254. Nothing to send if END <= first: a file of less than 2 bytes.
        lda END
        beq 1f                  ; 256
        cpx END
        bcs 2f
1:      stx FIRST
        sec
        sbc FIRST               ; END 0: 256 - first, 254 or 252 in 8 bits
        jsr packet - c64_loader_drive + D
2:      lda BUF                 ; the next block
        beq 3f
        sta TRACK
        lda BUF+1
        sta SECTOR
        jmp block - c64_loader_drive + D
3:      lda #0                  ; the end
        jsr packet - c64_loader_drive + D
        jmp command - c64_loader_drive + D

quit:
        jmp ($FFFC)             ; the drive's reset: the DOS starts again (about a second) and forgets our buffers

; Error number in A: as a packet 255, then back to waiting for a command.
error:
        sta CODE
        lda #255
        jsr packet - c64_loader_drive + D
        jmp command - c64_loader_drive + D

; Reads block TRACK/SECTOR into BUF. Errors don't come back.
read:
        lda #$80                ; read
        sta JOB
        cli                     ; the disk controller works in the drive's timer interrupt
1:      lda JOB
        bmi 1b
        sei
        cmp #1
        bne 2f
        rts
2:      cmp #15                 ; no disk: 74
        bne 3f
        lda #74-18
3:      clc
        adc #18                 ; 2 to 11: 20 to 29, as the DOS says them
        jmp error - c64_loader_drive + D

; Finds the file NAME in the directory: track and sector of its first block. Only PRG files that are complete;
; `*` at the end of the name matches the rest.
find:
        lda #18
        sta TRACK
        lda #1
        sta SECTOR
find_block:
        jsr read - c64_loader_drive + D
        ldx #0
2:      stx ENTRY
        lda BUF+2,x             ; type: $82 PRG, complete; bit 6 (locked) doesn't matter
        and #$BF
        cmp #$82
        bne 5f
        ldy #0
3:      cpy LENGTH
        beq 4f                  ; all of the name matches
        lda NAME,y
        cmp #$2A                ; '*'
        beq 6f
        cmp BUF+5,x
        bne 5f
        inx
        iny
        bne 3b
4:      cpy #16                 ; and the name on the disk ends there too
        beq 6f
        lda BUF+5,x
        cmp #$A0
        beq 6f
5:      lda ENTRY               ; the next of the 8 entries
        clc
        adc #32
        tax
        bcc 2b
        lda BUF                 ; the next block of the directory
        beq 7f
        sta TRACK
        lda BUF+1
        sta SECTOR
        jmp find_block - c64_loader_drive + D
6:      ldx ENTRY
        lda BUF+3,x
        sta TRACK
        lda BUF+4,x
        sta SECTOR
        rts
7:      lda #62                 ; file not found
        jmp error - c64_loader_drive + D

; Receives a byte from the C64 into A (and BYTE); Z set if it is 0. ATN: the KERNAL wants the bus, which it must not
; while we run. We set ATNA, so that our hardware doesn't pull DATA: the KERNAL then finds no drive here and lets ATN go;
; then we reset. The C64 keeps each bit 40 cycles: we see its edge within 11 µs and read DATA 6 µs after that.
atn:    lda #$10                ; ATNA: as ATN, so DATA stays released
        sta PB
1:      lda PB                  ; until ATN is released
        bmi 1b
        jmp ($FFFC)
receive:
        ldy #4
1:      lda PB                  ; until CLK is pulled
        bmi atn
        and #$04
        beq 1b
        lda PB                  ; DATA, settled
        lsr
        rol BYTE
2:      lda PB                  ; until CLK is released
        bmi atn
        and #$04
        bne 2b
        lda PB
        lsr
        rol BYTE
        dey
        bne 1b
        lda BYTE
        rts

; Sends a packet: header A; for 1 to 254 the bytes BUF+FIRST to BUF+END-1; for 255 the byte CODE. Then the ack.
packet:
        sta COUNT
        ldy #0                  ; release DATA: ready
        sty PB
        jsr send - c64_loader_drive + D
        lda COUNT
        beq 1f                  ; 0: nothing follows
        cmp #255
        bne 2f
        lda CODE
        jsr send - c64_loader_drive + D
1:      jmp ack - c64_loader_drive + D
2:      ldx FIRST

; The bytes of a block: the fast part. X runs through the buffer, Y is what goes to the port, A holds the mask of CLK
; in. Each bit: compute Y (12 or 13 cycles), wait for the edge (a loop of 7: bit 4, beq 3), write Y (4). An edge is
; answered within 13 µs: 7 for the loop to see it, 2 for the branch, 4 for the write. Between bytes 10 more (inx, cpx,
; beq, jmp: the 8 bits are too long for a branch back); the C64 gives that time (bus.s). `asl BUF,x` uses the block
; up: it isn't needed afterwards, and its first two bytes, the link, are never sent.
data:
        lda #$04
data_byte:
        .irp edge, pull, release, pull, release, pull, release, pull, release
        ldy #$02                ; 2   a 0: pull DATA
        asl BUF,x               ; 7
        bcc 2f                  ; 3 / 2
        ldy #$00                ; 2   a 1: release
2:      bit PB                  ; 4   Z: CLK in is 0, released
        .ifc \edge, pull
        beq 2b                  ; 3 / 2  until it is pulled
        .else
        bne 2b                  ; 3 / 2  until it is released
        .endif
        sty PB                  ; 4
        .endr
        inx                     ; 2
        cpx END                 ; 3
        beq ack                 ; 2
        jmp data_byte - c64_loader_drive + D ; 3
; The C64 pulls CLK when it has everything; busy until it releases CLK.
ack:
1:      lda PB
        and #$04
        beq 1b
        lda #$02                ; pull DATA: busy
        sta PB
2:      lda PB
        and #$04
        bne 2b
        rts

; Sends A, the slower way (headers, error numbers): the C64 receives these with its slower loop.
send:
        sta BYTE
        ldx #4
1:      ldy #$02
        asl BYTE
        bcc 2f
        ldy #$00
2:      lda PB                  ; until CLK is pulled
        and #$04
        beq 2b
        sty PB
        ldy #$02
        asl BYTE
        bcc 3f
        ldy #$00
3:      lda PB                  ; until CLK is released
        and #$04
        bne 3b
        sty PB
        dex
        bne 1b
        rts

c64_loader_drive_end:
