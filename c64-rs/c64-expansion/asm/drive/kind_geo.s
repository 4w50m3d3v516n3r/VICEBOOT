; c64-expansion: the RAM disk's KERNAL drive, the resident part's code for a GeoRAM (after resident.s, ADR 0083
; addendum 2). Its window, $DE00-$DEFF, shows the page that $DFFE (the page in a block of 16 KB) and $DFFF (the block)
; choose; both are write-only, so a program's own choice there is lost.

        .section .text.resident_kind,"ax",@progbits

; byte_read: X = a channel; A = the byte at its block and offset (the window shows its page, Y = the offset).
; byte_write: r_byte to there, through byte_read (which chooses the page; its read costs 4 cycles and saves 4 bytes of
; the 512). X stays; Y changes.
        .globl  byte_read, byte_write
byte_write:
        jsr     byte_read               ; 6
        lda     r_byte                  ; 4
        sta     $de00,y                 ; 5
        rts                             ; 6
byte_read:
        lda     h_plo,x                 ; 4
        sta     $dffe                   ; 4
        lda     h_phi,x                 ; 4
        sta     $dfff                   ; 4
        ldy     h_off,x                 ; 4
        lda     $de00,y                 ; 4
        rts                             ; 6

; swap: exchanges the work area with the work image, page by page through the window, 30 cycles a byte (X counts the
; page in its block of 16 KB, the byte waits on the stack). Changes A, X and Y.
        .globl  swap
swap:
        ldx     r_swap_geo+1            ; 4  $DFFE and $DFFF of the work image's first page (the installer)
        lda     r_swap_geo+2            ; 4
        sta     r_swap_geo              ; 4
        lda     #$88                    ; 2  the work area's first page
        sta     .Lg_ram1+2              ; 4
        sta     .Lg_ram2+2              ; 4
.Lg_page:
        stx     $dffe                   ; 4
        lda     r_swap_geo              ; 4
        sta     $dfff                   ; 4
        ldy     #0                      ; 2
.Lg_byte:
        lda     $de00,y                 ; 4
        pha                             ; 3
.Lg_ram1:
        lda     $8800,y                 ; 4  patched: this page of the work area
        sta     $de00,y                 ; 5
        pla                             ; 4
.Lg_ram2:
        sta     $8800,y                 ; 5  patched
        iny                             ; 2
        bne     .Lg_byte                ; 3 = 30 a byte
        inx                             ; 2
        cpx     #64                     ; 2
        bne     .Lg_next                ; 2/3
        ldx     #0                      ; 2  the next block of 16 KB
        inc     r_swap_geo              ; 6
.Lg_next:
        inc     .Lg_ram1+2              ; 6
        inc     .Lg_ram2+2              ; 6
        lda     .Lg_ram2+2              ; 4
        cmp     r_swap_geo+3            ; 4  the page after the work area (the installer)
        bne     .Lg_page                ; 2/3
        rts                             ; 6

; The swap's values: +0 the block ($DFFF) as it counts; +1 and +2 $DFFE and $DFFF of the work image's first page, +3
; the page after the work area (the installer fills in all three).
        .section .data.resident_kind,"aw",@progbits
        .globl  r_swap_geo
r_swap_geo:
        .byte   0, 0, 0, 0
