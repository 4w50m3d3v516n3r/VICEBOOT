; c64-fx: the sprite multiplexer (docs/effects/multiplexer.md, ADR 0063). Cycle counts: 6502, no page
; crossings (the tables are aligned).
;
; Up to 32 sprites ("virtual" ones) on the VIC's 8. Sorted from top to bottom, the 1st, 9th, 17th, ...
; are shown by sprite 0, the 2nd, 10th, ... by sprite 1, and so on. The VIC draws a sprite in the 21
; lines below its Y; from the line after them its hardware sprite is free for the next one, which
; must be written before the beam reaches that one's Y.
;
; c64_fx_mux_update (main program) sorts, leaves out what can't be written in time, and fills the
; buffer that isn't shown. c64_fx_mux_irq (a direct raster entry) takes it at the top of the next
; picture, writes the first 8 sprites, and is called again (c64_irq_again) where the others are due.

        .zeropage c64_irq_cur

MAX = 32                ; virtual sprites; Rust: MULTIPLEXED
HIDDEN = 255            ; a Y that means "not shown"
; The model of the interrupt's timing, in raster lines, for the worst case: 8 sprites on every line,
; which leaves the processor 44 of a line's 63 cycles, and a bad line 1 more (docs/effects/multiplexer.md).
TOP = 14                ; the first write of a picture begins (its interrupt: line 8)
FALL = 2                ; a write that begins on line L ends by line L + FALL (79 cycles), and the
                        ; next one begins there if its line has come when this one ends
SLOW = 3                ; otherwise the next one begins on its line, but not before L + SLOW (when
                        ; it waits: 107 cycles from write to write)
                        ; Both one line more with a bad line in the lines they span.
AHEAD = 2               ; a write that begins on line L is in time for a sprite with Y >= L + AHEAD:
                        ; Y is written 12 cycles into it, on line L + 1 at the latest
LEAD = 5                ; the interrupt for a write comes so many lines before it (then it waits):
                        ; the KERNAL's interrupt can hold it up 100 cycles, and its way in takes 70

        .section .bss.c64_fx_mux,"aw",@nobits
        .globl  c64_fx_mux_x, c64_fx_mux_xhi, c64_fx_mux_y, c64_fx_mux_ptr, c64_fx_mux_color
        .globl  c64_fx_mux_late
; Two buffers of MAX entries, at 0 and at MAX, for what to write.
        .p2align 6
sy:     .zero 2*MAX                     ; Y
sx:     .zero 2*MAX                     ; X, bits 0-7
sd010:  .zero 2*MAX                     ; $d010 after this sprite has been written
sptr:   .zero 2*MAX                     ; the shape's number
scol:   .zero 2*MAX                     ; the colour
sline:  .zero 2*MAX                     ; the line from which it can be written (0: at once)
; The virtual sprites, as the main program sets them.
c64_fx_mux_x:     .zero MAX             ; X, bits 0-7
c64_fx_mux_xhi:   .zero MAX             ; X, bit 8: 0, or $ff for 1
c64_fx_mux_y:     .zero MAX             ; Y; HIDDEN: not shown
c64_fx_mux_ptr:   .zero MAX
c64_fx_mux_color: .zero MAX
order:  .zero MAX                       ; the virtual sprites by Y, kept from picture to picture
ends:   .zero 2                         ; per buffer: where its sprites end (with the base)
enables: .zero 2                        ; per buffer: $d015
screens: .zero 2                        ; per buffer: the high byte of the sprite pointers' address
front:  .zero 1                         ; the buffer shown: 0 or MAX
ready:  .zero 1                         ; not 0: the other buffer is complete
started: .zero 1                        ; not 0: this picture's first 8 are written
next:   .zero 1                         ; the next sprite to write (with the base)
last:   .zero 1                         ; the end of the shown buffer
bottom: .zero 1                         ; no write from this line on
c64_fx_mux_late: .zero 1                ; writes that came too late (Y written at or after line Y)
; For c64_fx_mux_update.
base:   .zero 1
start:  .zero 1
from:   .zero 1
pstart: .zero 1                         ; the line the write before begins (by the model)
lb:     .zero 1                         ; the earliest line it can really begin
yv:     .zero 1
ix:     .zero 1
d010:   .zero 1
screen: .zero 1
ys:     .zero 1                         ; YSCROLL: bad lines are those with line & 7 = YSCROLL
badon:  .zero 1                         ; not 0: the screen is on, there are bad lines
vx:     .zero 1                         ; the virtual sprite
follow: .zero 1                         ; from this place in the buffer on: the 9th sprite and the rest
limit:  .zero 1                         ; the buffer's end
xbit:   .zero 1

        .section .rodata.c64_fx_mux,"a",@progbits
masks:  .byte   0, 1, 3, 7, 15, 31, 63, 127
bitof:                                  ; for each place in the buffers: its hardware sprite's bit
        .rept   2*MAX/8
        .byte   1, 2, 4, 8, 16, 32, 64, 128
        .endr
maskof:
        .rept   2*MAX/8
        .byte   $fe, $fd, $fb, $f7, $ef, $df, $bf, $7f
        .endr

; ------------------------------------------------------------------ main program

        .section .text.c64_fx_mux_init,"ax",@progbits
        .globl  c64_fx_mux_init
; All hidden, nothing to show; the sprite pointers at A * 256 + $F8. Call while the interrupt doesn't run.
c64_fx_mux_init:
        sta     screen
        sta     screens
        sta     screens+1
        ldx     #MAX-1
1:      txa
        sta     order,x
        lda     #HIDDEN
        sta     c64_fx_mux_y,x
        dex
        bpl     1b
        lda     #0
        sta     front
        sta     ready
        sta     started
        sta     ends
        sta     enables
        sta     enables+1
        sta     c64_fx_mux_late
        lda     #MAX
        sta     ends+1
        lda     #255
        sta     bottom
        rts

; Carry set if a bad line lies in lines pstart to pstart + k: the next line from pstart on with
; line & 7 = YSCROLL is pstart + ((YSCROLL - pstart) & 7); k < 8, so only that one can be in them,
; and it is a bad line if it is one of lines 48 to 247 and the screen is on. 26 cycles when there is one.
        .macro  BAD k
        lda     badon                   ; 4
        beq     1f                      ; 2
        lda     ys                      ; 4
        sec                             ; 2
        sbc     pstart                  ; 4
        and     #7                      ; 2  lines to the next line of its kind
        cmp     #\k+1                   ; 2
        bcs     1f                      ; 2  more than k
        adc     pstart                  ; 4  (carry clear) that line
        bcs     1f                      ; 2  past 255
        cmp     #48                     ; 2
        bcc     1f                      ; 2
        cmp     #248                    ; 2  carry clear: a bad line
        bcs     1f                      ; 2
        sec                             ; 2
        bcs     2f                      ; 3
1:      clc
2:
        .endm

        .section .text.c64_fx_mux_update,"ax",@progbits
        .globl  c64_fx_mux_update
; Sorts the virtual sprites and fills the buffer that isn't shown; the interrupt takes it at the top
; of the next picture. A: the high byte of the sprite pointers' address. Returns in A how many
; sprites it will show.
c64_fx_mux_update:
        sta     screen
        lda     #0
        sta     ready                   ; the interrupt keeps its buffer while this one is filled

; Insertion sort of order[] by Y. The order of the last picture is the start: when little has
; moved, each sprite is compared once (55 cycles), and HIDDEN ones gather at the end. (The 6502
; has no `sty abs,x`: the numbers go through A.)
        ldx     #1                      ; 2
.Louter:
        lda     order,x                 ; 4  the sprite to place
        sta     .Lv+1                   ; 4
        tay                             ; 2
        lda     c64_fx_mux_y,y          ; 4  its Y
        sta     .Lc+1                   ; 4
        stx     .Li+1                   ; 4
.Linner:
        lda     order-1,x               ; 4  the one before
        tay                             ; 2
        lda     c64_fx_mux_y,y          ; 4
.Lc:    cmp     #0                      ; 2  its Y - the placed one's
        beq     .Lplace                 ; 2  the same: stays before it
        bcc     .Lplace                 ; 3/2  above it: here
        tya                             ; 2
        sta     order,x                 ; 5  below: it moves down
        dex                             ; 2
        bne     .Linner                 ; 3
.Lplace:
.Lv:    lda     #0                      ; 2
        sta     order,x                 ; 5
.Li:    ldx     #0                      ; 2
        inx                             ; 2
        cpx     #MAX                    ; 2
        bne     .Louter                 ; 3

; The buffer: the sorted sprites that can be written in time, by the model above. About 260 cycles for
; each sprite (measured with 32: 9,600 cycles for all of c64_fx_mux_update, screen off; 10,300 on).
        lda     $d011                   ; where the bad lines are
        tax
        and     #7
        sta     ys                      ; YSCROLL
        txa
        and     #$10
        sta     badon                   ; the screen on
        lda     front
        eor     #MAX
        sta     base
        tay                             ; Y: where the next one goes
        clc
        adc     #8
        sta     follow                  ; from there on: followers of the first 8
        adc     #MAX-8
        sta     limit                   ; the buffer's end
        lda     #TOP-FALL               ; as if a write had begun there, and the first one falls through
        sta     pstart
        lda     #TOP-1
        sta     lb
        lda     #0
        sta     d010
        tax                             ; X: in order[]
.Lsprite:
        lda     order,x                 ; 4
        sta     vx                      ; 4  the virtual sprite
        stx     ix                      ; 4
        tax                             ; 2
        lda     c64_fx_mux_y,x          ; 4
        cmp     #HIDDEN                 ; 2
        bne     1f                      ; 3
        jmp     .Ldone                  ;    the rest are hidden too
1:      sta     yv                      ; 4
        cpy     follow                  ; 4
        bcs     .Lfollow                ; 3/2
        lda     #0                      ; 2  one of the first 8: its line has come
        beq     .Lfrom                  ; 3
.Lrej:  jmp     .Lreject
; The 9th on: its hardware sprite shows the one 8 before up to that one's Y + 21.
.Lfollow:
        lda     sy-8,y                  ; 4
        adc     #22-1                   ; 2  carry set: the line after it
        bcs     .Lrej                   ; 2  beyond line 255
.Lfrom: sta     from                    ; 4
; When does its write begin? The one before really begins on line lb or later: its block reads the
; beam's line more than 63 cycles in, on line lb + 1 or later. If this one's line has come by then, the
; block falls through into this one's, surely.
        lda     lb                      ; 4
        sec                             ; 2
        adc     #0                      ; 2  lb + 1
        bcs     .Lsure                  ; 2
        cmp     from                    ; 4
        bcc     .Lunsure                ; 2/3
.Lsure: BAD     FALL                    ; 26 carry: a bad line in the FALL lines from pstart on
        lda     pstart                  ; 4
        adc     #FALL                   ; 2  pstart + FALL (+ 1)
        bcs     .Lrej                   ; 2
        bcc     .Lbegin                 ; 3
.Lunsure:
        BAD     SLOW                    ; 26
        lda     pstart                  ; 4
        adc     #SLOW                   ; 2  pstart + SLOW (+ 1)
        bcs     .Lrej                   ; 2
        cmp     from                    ; 4
        bcs     .Lbegin                 ; 3/2
        lda     from                    ; 4  it waits for its line
.Lbegin:                                ;    A: the line its write begins
        cmp     bottom                  ; 4
        bcs     .Lrej2                  ; 2
        sta     start                   ; 4
        adc     #AHEAD-1                ; 2  (carry clear)
        bcs     .Lrej2                  ; 2
        cmp     yv                      ; 4
        bcc     .Ltake                  ; 3
.Lrej2: jmp     .Lreject                ;    too late for its Y
.Ltake:
        lda     start                   ; 4
        sta     pstart                  ; 4
        lda     lb                      ; 4
        sec                             ; 2
        adc     #0                      ; 2
        cmp     from                    ; 4
        bcs     2f                      ; 3/2
        lda     from                    ; 4
2:      sta     lb                      ; 4  max(from, lb + 1)
        lda     from                    ; 4
        sta     sline,y                 ; 5
        lda     yv                      ; 4
        sta     sy,y                    ; 5
        ldx     vx                      ; 4
        lda     c64_fx_mux_x,x          ; 4
        sta     sx,y                    ; 5
        lda     c64_fx_mux_ptr,x        ; 4
        sta     sptr,y                  ; 5
        lda     c64_fx_mux_color,x      ; 4
        sta     scol,y                  ; 5
        lda     c64_fx_mux_xhi,x        ; 4  0 or $ff
        and     bitof,y                 ; 4
        sta     xbit                    ; 4
        lda     d010                    ; 4
        and     maskof,y                ; 4
        ora     xbit                    ; 4
        sta     d010                    ; 4
        sta     sd010,y                 ; 5
        iny                             ; 2
        cpy     limit                   ; 4
        beq     .Ldone                  ; 2  the buffer is full
.Lreject:
        ldx     ix                      ; 4
        inx                             ; 2
        cpx     #MAX                    ; 2
        beq     .Ldone                  ; 2
        jmp     .Lsprite                ; 3
.Ldone:
        ldx     #0
        lda     base
        beq     4f
        inx                             ; buffer 1
4:      tya
        sta     ends,x
        sec
        sbc     base                    ; how many
        pha
        tay
        lda     #$ff
        cpy     #8
        bcs     5f
        lda     masks,y
5:      sta     enables,x
        lda     screen
        sta     screens,x
        lda     #1
        sta     ready
        pla
        rts

; ------------------------------------------------------------------ interrupt

        .section .text.c64_fx_mux_irq,"ax",@progbits
        .globl  c64_fx_mux_irq
; A direct entry (c64-irq/asm/entry.s): called at its line, and again where sprites are due. A, X and
; Y are free; it ends with `jmp c64_irq_finish`.
c64_fx_mux_irq:
        lda     started                 ; 4
        bne     .Lmore                  ; 2
; The first call of a picture: the new buffer, if there is one, and its first 8 sprites.
        inc     started                 ; 6
        ldy     #4                      ; 2
        lda     (c64_irq_cur),y         ; 5
        sta     bottom                  ; 4
        lda     ready                   ; 4
        beq     1f                      ; 2
        lda     #0                      ; 2
        sta     ready                   ; 4
        lda     front                   ; 4
        eor     #MAX                    ; 2
        sta     front                   ; 4
1:      ldx     #0                      ; 2
        lda     front                   ; 4
        beq     2f                      ; 2
        inx                             ; 2
2:      lda     enables,x               ; 4
        sta     $d015                   ; 4
        lda     ends,x                  ; 4
        sta     last                    ; 4
        lda     screens,x               ; 4
        .irp    n,0,1,2,3,4,5,6,7
        sta     .Lptr\n+2               ; 4 each
        .endr
        ldy     front                   ; 4
        cpy     last                    ; 4
        bcs     .Lend                   ; 2  nothing to show
        jmp     .Lspr0                  ; 3

; Called again (c64_irq_again): the next one is due in LEAD lines; .Lj leads to its block.
.Lmore:
        ldy     next                    ; 4
        lda     sline,y                 ; 4
.Lwait: bit     $d011                   ; 4  15 cycles per round
        bmi     .Lj                     ; 2  the beam is below line 255: due
        cmp     $d012                   ; 4
        beq     .Lj                     ; 2
        bcs     .Lwait                  ; 3
.Lj:    jmp     .Lspr0                  ; 3

.Lend:  lda     #0                      ; 2
        sta     started                 ; 4
        jmp     c64_irq_finish          ; 3

; One block for each hardware sprite. 12 cycles until Y is written, 79 to the next block when that one's
; line has come, 107 when it waits for it (its first look at the line ends 102 cycles in).
; Y first: the old sprite of this hardware sprite is over (its last line was above sline), so the new
; Y changes nothing until the VIC compares it in cycle 55 of a line; the pointer is fetched from
; cycle 58 of line Y on, X and colour count from line Y + 1. Written on line Y - 1, Y leaves enough time
; for the rest; later counts as late.
        .macro  BLOCK n, nn
.Lspr\n:
        ldx     $d012                   ; 4  the line, 9 cycles before Y is written
        lda     sy,y                    ; 4  Y first
        sta     $d001+2*\n              ; 4
        lda     sptr,y                  ; 4  the shape, before the VIC fetches it (cycle 58 on)
.Lptr\n:
        sta     $07f8+\n                ; 4  the high byte: from screens
        lda     sx,y                    ; 4  X and colour, before the first line is drawn
        sta     $d000+2*\n              ; 4
        lda     sd010,y                 ; 4
        sta     $d010                   ; 4
        lda     scol,y                  ; 4
        sta     $d027+\n                ; 4
        txa                             ; 2  late: on line Y or below (or line 256 on)
        cmp     sy,y                    ; 4
        bcs     3f                      ; 2
        bit     $d011                   ; 4
        bpl     4f                      ; 3
3:      inc     c64_fx_mux_late         ; 6
4:      iny                             ; 2  [61]
        cpy     last                    ; 4
        bcc     5f                      ; 3  [68]
        jmp     .Lend
5:      lda     sline,y                 ; 4
        cmp     $d012                   ; 4  [76]
        bcc     .Lnext\n                ; 3  its line has come: [79]
        beq     .Lnext\n                ; 2
        sbc     #LEAD                   ; 2  (carry set)
        bcc     6f                      ; 2  near the top
        cmp     $d012                   ; 4
        bcs     .Lfar\n                 ; 2  LEAD lines away or more
6:      lda     sline,y                 ; 4  [94]
8:      bit     $d011                   ; 4
        bmi     .Lnext\n                ; 2
        cmp     $d012                   ; 4  [102]
        beq     .Lnext\n                ; 3  [107]
        bcs     8b                      ; 3
        jmp     .Lnext\n
.Lfar\n:
        lda     sline,y
        cmp     bottom
        bcc     7f
        jmp     .Lend                   ; the rest waits for the next picture
7:      lda     #mos16lo(.Lspr\nn)
        sta     .Lj+1
        lda     #mos16hi(.Lspr\nn)
        sta     .Lj+2
        sty     next
        lda     sline,y                 ; an interrupt LEAD lines before, then .Lmore
        sec
        sbc     #LEAD
        ldx     #0
        jmp     c64_irq_again
.Lnext\n:
        .if \n == 7
        jmp     .Lspr0
        .endif
        .endm

        BLOCK   0, 1
        BLOCK   1, 2
        BLOCK   2, 3
        BLOCK   3, 4
        BLOCK   4, 5
        BLOCK   5, 6
        BLOCK   6, 7
        BLOCK   7, 0
