; c64-sound: the player. c64-irq calls c64_sound_tick 60 times per second, with IRQs allowed; only the
; tick writes to the voices. Cycle counts: 6502, no page crossings.
;
; The 6502 has no good way to reach "field n of structure m", but `lda table,x` is fast. So each
; property of a voice has a table of three bytes, and X is the voice (0 to 2) everywhere here. Y is its
; offset in the SID (0, 7, 14) where it is needed.

        .include "imag.inc"
        .zeropage __rc2
        .zeropage __rc3
        .zeropage __rc4
        .zeropage __rc5

SID     = $d400

; What a voice does. From WAITING on it is in use.
READY    = 0                    ; silent, the envelope waits at zero: a note can begin at once
FADING   = 1                    ; the note is over and fades for `timer` ticks
RESTING  = 2                    ; READY in `timer` ticks
WAITING  = 3                    ; as RESTING, and then its sound begins
SOUNDING = 4                    ; for `timer` more ticks; the tune's notes: until the tune ends them
HELD     = 5                    ; until the program ends it

; How long a voice rests with its envelope at zero before a note. The envelope counter compares for
; "equal": set to a shorter time than it has already counted, it goes once around, up to 33 ms, before
; anything is heard.
RESTART = 2
; The clock of a tune: its speed is added in each tick, and at 3600 a twelfth of a beat is over.
UNIT    = 3600
REST_NOTE = $ff

; Wishes of the program (Rust: player.rs). 16 bytes each.
SLOTS   = 8
PLAY    = 1                     ; 0: the slot is empty
START   = 2
END     = 3
TUNE    = 4
SILENCE = 5

        .section .bss.c64_sound,"aw",@nobits
        .globl  c64_sound_slots, c64_sound_done, c64_sound_over
first_byte:
; Wish: kind (written last), voice or the tune's number, then an Effect (11 bytes) or a tune's address.
c64_sound_slots: .zero 16 * SLOTS
c64_sound_done: .zero 1         ; counts the wishes we are done with
c64_sound_over: .zero 1         ; the number of the last tune that is over

state:          .zero 3
timer:          .zero 3
of_tune:        .zero 3         ; not 0: it works for the tune, effects may take it
tone_lo:        .zero 3
tone_hi:        .zero 3
; The voice's sound, in the order of Rust's `Effect`.
s_control:      .zero 3         ; waveform, without GATE
s_ad:           .zero 3
s_sr:           .zero 3
s_width_lo:     .zero 3
s_width_hi:     .zero 3
s_note:         .zero 3
s_ticks:        .zero 3         ; 0: until END
s_then_note:    .zero 3
s_then_ticks:   .zero 3
s_slide_lo:     .zero 3
s_slide_hi:     .zero 3

; The tune. `parts` 0: there is none.
parts:          .zero 1
number:         .zero 1
speed:          .zero 2
limit:          .zero 2         ; UNIT - RESTART * speed: from this clock on, the next unit is near
length:         .zero 2         ; twelfths of a beat
once:           .zero 1
wait:           .zero 1         ; ticks until it begins
clock:          .zero 2
to_go:          .zero 2         ; twelfths of a beat until its end, without the one that is running
; Its parts, in the order of Rust's `Part`.
p_control:      .zero 3
p_ad:           .zero 3
p_sr:           .zero 3
p_width_lo:     .zero 3
p_width_hi:     .zero 3
p_begin_lo:     .zero 3         ; the first step: note, length
p_begin_hi:     .zero 3
p_end_lo:       .zero 3         ; behind the last one
p_end_hi:       .zero 3
p_now_lo:       .zero 3         ; the next step
p_now_hi:       .zero 3
p_next:         .zero 3         ; its note
p_first:        .zero 3         ; the note of the first step
p_left:         .zero 3         ; twelfths of a beat of the current step, with the one that is running

ntsc:           .zero 1
tmp:            .zero 1
best_rank:      .zero 1
best_time:      .zero 1
best:           .zero 1
last_byte:

        .section .rodata.c64_sound,"a",@progbits
offset: .byte   0, 7, 14
; Ticks of a release, by its number; cut off at 255.
fade_ticks: .byte 1, 2, 3, 5, 7, 11, 13, 15, 19, 46, 91, 145, 181, 255, 255, 255

; --- void c64_sound_reset(u8 ntsc): everything to zero. The player must not run.
        .section .text.c64_sound_reset,"ax",@progbits
        .globl  c64_sound_reset
c64_sound_reset:
        tay                     ; 2
        ldx     #0              ; 2
        txa                     ; 2
.Lz:    sta     first_byte,x    ; 5
        inx                     ; 2
        cpx     #last_byte-first_byte ; 2
        bne     .Lz             ; 3
        sty     ntsc            ; 4
        rts                     ; 6

; --- A tune from a music program (sidtune.rs). It isn't in the block above: c64_sound_reset has no room.
        .section .bss.c64_sound_music,"aw",@nobits
        .globl  c64_sound_music, c64_sound_play, c64_sound_count, c64_sound_every, c64_sound_effects
        .globl  c64_sound_period, c64_sound_clock, c64_sound_kernal, c64_sound_ghost, c64_sound_volume
c64_sound_music: .zero 1        ; not 0: it plays, and timer A runs at its speed
        .p2align 1              ; an even address for jmp (c64_sound_play): at $xxFF the 6502 takes the high byte from $xx00
c64_sound_play: .zero 2         ; its routine for the next moment of music
c64_sound_count: .zero 1        ; ticks until then
c64_sound_every: .zero 1        ; it is called in every one of so many ticks (1 or 2)
c64_sound_effects: .zero 1      ; not 0: it writes to c64_sound_ghost, and effects may take voices
c64_sound_period: .zero 2       ; clock cycles of a tick
c64_sound_kernal: .zero 2       ; those of the KERNAL's, 60 per second
c64_sound_clock: .zero 2        ; cycles since the last of 60
c64_sound_volume: .zero 1       ; what the program has set
c64_sound_ghost: .zero 25       ; stands for $D400 to $D418

; --- The tick. A, X and Y are free; whoever uses __rc2 to __rc5 saves them.
; Nothing to do: 87 cycles; with everything around it (interrupt, c64-irq) 232: 222 were measured, and 10 counted
; for the question whether a SidTune plays, which came later.
; A tune with three voices: 560 on average.
        .section .text.c64_sound_tick,"ax",@progbits
        .globl  c64_sound_tick
c64_sound_tick:
        lda     c64_sound_music ; 4
        beq     .Lsixty         ; 3
        jsr     .Lmusic         ; 6
        bcs     .Lsixty         ; 3
        rts                     ; 6  not one of the 60 per second
.Lsixty:
; 1. The wishes, in their order.
.Lwishes:
        lda     c64_sound_done  ; 4
        and     #SLOTS-1        ; 2
        asl     a               ; 2
        asl     a               ; 2
        asl     a               ; 2
        asl     a               ; 2
        tay                     ; 2
        lda     c64_sound_slots,y ; 4
        beq     .Ltune          ; 3
        sty     tmp             ; 4  the wish, for whom it concerns
        jsr     .Lfulfil        ; 6
        ldy     tmp             ; 4
        lda     #0              ; 2
        sta     c64_sound_slots,y ; 5  empty
        inc     c64_sound_done  ; 6
        jmp     .Lwishes        ; 3

; 2. The tune.
.Ltune:
        lda     parts           ; 4
        beq     .Lvoices        ; 3
        jsr     .Ltune_tick     ; 6

; 3. The voices.
.Lvoices:
        ldx     #0              ; 2
.Lvoice:
        lda     state,x         ; 4
        beq     .Lnext          ; 3  READY
        cmp     #SOUNDING       ; 2
        beq     .Lsounding      ; 3
        bcs     .Lnext          ; 3  HELD
        ldy     timer,x         ; 4
        beq     .Lready         ; 3
        dey                     ; 2
        tya                     ; 2
        sta     timer,x         ; 5
        bne     .Lnext          ; 3
        lda     state,x         ; 4
        cmp     #FADING         ; 2
        bne     .Lnext          ; 3
        jsr     .Lrest          ; 6  faded
.Lnext: inx                     ; 2
        cpx     #3              ; 2
        bne     .Lvoice         ; 3
        rts                     ; 6  carry set: now the KERNAL

.Lready:                        ; RESTING or WAITING, and the time is over
        cmp     #WAITING        ; 2
        beq     .Lbegins        ; 3
        lda     #READY          ; 2
        sta     state,x         ; 5
        beq     .Lnext          ; 3
.Lbegins:
        jsr     .Lsound         ; 6
        jmp     .Lnext          ; 3

.Lsounding:
        lda     of_tune,x       ; 4
        bne     .Lnext          ; 3  the tune counts for itself
        dec     timer,x         ; 7
        beq     .Lover          ; 2
        lda     s_slide_lo,x    ; 4
        ora     s_slide_hi,x    ; 4
        beq     .Lnext          ; 3
        clc                     ; 2
        lda     tone_lo,x       ; 4
        adc     s_slide_lo,x    ; 4
        sta     tone_lo,x       ; 5
        lda     tone_hi,x       ; 4
        adc     s_slide_hi,x    ; 4
        sta     tone_hi,x       ; 5
        lda     s_slide_hi,x    ; 4  keeps the carry
        bmi     .Ldown          ; 2
        bcc     .Lslid          ; 3
        lda     #$ff            ; 2  not higher than the highest one
        bne     .Lstop_there    ; 3
.Ldown: bcs     .Lslid          ; 3
        lda     #0              ; 2
.Lstop_there:
        sta     tone_lo,x       ; 5
        sta     tone_hi,x       ; 5
.Lslid: jsr     .Lset_tone      ; 6
        jmp     .Lnext          ; 3
.Lover: lda     s_then_ticks,x  ; 4
        beq     .Lends          ; 2
        sta     timer,x         ; 5
        lda     #0              ; 2
        sta     s_then_ticks,x  ; 5
        ldy     s_then_note,x   ; 4
        jsr     .Lnew_tone      ; 6
        jmp     .Lnext          ; 3
.Lends: jsr     .Lfade          ; 6
        jmp     .Lnext          ; 3

; The voice's sound begins. 140 cycles.
.Lsound:
        ldy     s_note,x        ; 4
        jsr     .Lnew_tone      ; 6
        lda     s_width_lo,x    ; 4  Y: offset in the SID
        sta     SID+2,y         ; 5
        lda     s_width_hi,x    ; 4
        sta     SID+3,y         ; 5
        lda     s_ad,x          ; 4
        sta     SID+5,y         ; 5
        lda     s_sr,x          ; 4
        sta     SID+6,y         ; 5
        lda     s_control,x     ; 4
        ora     #1              ; 2  GATE
        sta     SID+4,y         ; 5
        lda     #SOUNDING       ; 2
        sta     state,x         ; 5
        lda     s_ticks,x       ; 4
        sta     timer,x         ; 5
        bne     .Lr1            ; 3
        lda     #HELD           ; 2
        sta     state,x         ; 5
.Lr1:   rts                     ; 6

; The tone of note Y. Returns with Y = the voice's offset in the SID.
.Lnew_tone:
        lda     ntsc            ; 4
        bne     .Lntsc          ; 2
        lda     c64_sound_tones,y ; 4
        sta     tone_lo,x       ; 5
        lda     c64_sound_tones+95,y ; 4
        jmp     .Lhi            ; 3
.Lntsc: lda     c64_sound_tones+190,y ; 4
        sta     tone_lo,x       ; 5
        lda     c64_sound_tones+285,y ; 4
.Lhi:   sta     tone_hi,x       ; 5
.Lset_tone:
        ldy     offset,x        ; 4
        lda     tone_lo,x       ; 4
        sta     SID+0,y         ; 5
        lda     tone_hi,x       ; 4
        sta     SID+1,y         ; 5
        rts                     ; 6

; Silences the voice and prepares its envelope for the next note. 45 cycles.
.Lrest: ldy     offset,x        ; 4
        lda     #0              ; 2
        sta     SID+5,y         ; 5
        sta     SID+6,y         ; 5
        lda     s_control,x     ; 4
        sta     SID+4,y         ; 5
        lda     #RESTART        ; 2
        sta     timer,x         ; 5
        lda     #RESTING        ; 2
        sta     state,x         ; 5
        rts                     ; 6

; Ends the note, if there is one: it fades as its instrument does.
.Lfade: lda     state,x         ; 4
        cmp     #WAITING        ; 2
        bcc     .Lr2            ; 2
        beq     .Lnot_yet       ; 2
        ldy     offset,x        ; 4
        lda     s_control,x     ; 4
        sta     SID+4,y         ; 5
        lda     s_sr,x          ; 4
        and     #15             ; 2
        tay                     ; 2
        lda     fade_ticks,y    ; 4
        sta     timer,x         ; 5
        lda     #FADING         ; 2
        sta     state,x         ; 5
        rts                     ; 6
.Lnot_yet:
        lda     #RESTING        ; 2
        sta     state,x         ; 5
.Lr2:   rts                     ; 6

; A new sound will begin in this tick, or as soon as the envelope is ready. Its properties are copied
; afterwards: what sounds now still needs the old ones.
.Lbegin:
        lda     state,x         ; 4
        beq     .Lat_once       ; 2
        cmp     #RESTING        ; 2
        beq     .Lsoon          ; 2
        cmp     #WAITING        ; 2
        beq     .Lsoon          ; 2
        jsr     .Lrest          ; 6
        jmp     .Lsoon          ; 3
.Lat_once:
        sta     timer,x         ; 5
.Lsoon: lda     #WAITING        ; 2
        sta     state,x         ; 5
        rts                     ; 6

; --- The wish in slot Y (also in tmp), its kind in A.
.Lfulfil:
        ldx     c64_sound_music ; 4
        beq     .Lall           ; 3
        ldx     c64_sound_effects ; 4
        bne     .Lall           ; 3
        cmp     #TUNE           ; 2
        bcc     .Lr2            ; 2  the music has all voices
.Lall:
        cmp     #START          ; 2
        bcc     .Lplay          ; 2
        beq     .Lstart         ; 2
        cmp     #TUNE           ; 2
        bcc     .Lend           ; 2
        bne     .Lsilence       ; 3
        jmp     .Lnew_tune      ; 3

.Lsilence:
        jsr     .Lend_music     ; 6
        ldx     #0              ; 2
        stx     parts           ; 4
.Ls1:   jsr     .Lrest          ; 6
        lda     #0              ; 2
        sta     of_tune,x       ; 5
        inx                     ; 2
        cpx     #3              ; 2
        bne     .Ls1            ; 3
        rts                     ; 6

.Lend:  ldx     c64_sound_slots+1,y ; 4
        lda     state,x         ; 4
        cmp     #HELD           ; 2
        bne     .Lnot_held      ; 3
        jmp     .Lfade          ; 3
.Lnot_held:
        cmp     #WAITING        ; 2
        bne     .Lr2            ; 3
        lda     s_ticks,x       ; 4
        bne     .Lr2            ; 3
        inc     s_ticks,x       ; 7  as short as possible, but it is heard
        rts                     ; 6

.Lplay: jsr     .Lfree_voice    ; 6
        bmi     .Lr2            ; 2  the program holds all three
        bpl     .Leffect        ; 3
.Lstart:
        ldx     c64_sound_slots+1,y ; 4
.Leffect:
        lda     c64_sound_music ; 4
        beq     .Lours          ; 3
        lda     state,x         ; 4
        bne     .Lours          ; 3
        jsr     .Lrest          ; 6  the music has used it: its envelope isn't at zero
.Lours: jsr     .Lbegin         ; 6
        ldy     tmp             ; 4
        lda     #0              ; 2
        sta     of_tune,x       ; 5
        .macro  COPY from, to
        lda     \from,y         ; 4
        sta     \to,x           ; 5
        .endm
        COPY    c64_sound_slots+2, s_control ; 9 each: 99
        COPY    c64_sound_slots+3, s_ad
        COPY    c64_sound_slots+4, s_sr
        COPY    c64_sound_slots+5, s_width_lo
        COPY    c64_sound_slots+6, s_width_hi
        COPY    c64_sound_slots+7, s_note
        COPY    c64_sound_slots+8, s_ticks
        COPY    c64_sound_slots+9, s_then_note
        COPY    c64_sound_slots+10, s_then_ticks
        COPY    c64_sound_slots+11, s_slide_lo
        COPY    c64_sound_slots+12, s_slide_hi
        rts                     ; 6

; The best voice for an effect, in X; X and the N flag are negative if the program holds notes on all three.
; Rank 0: silent. 1: fades. 2: the tune's, its last part first. 3: an effect, the one that is over first.
; About 100 to 200 cycles.
.Lfree_voice:
        lda     #$ff            ; 2
        sta     best_rank       ; 4
        sta     best            ; 4
        ldx     #2              ; 2
.Lf1:   jsr     .Ltune_may      ; 6
        bcs     .Lin_use        ; 2
        ldy     #2              ; 2
        cpx     parts           ; 4
        bcc     .Lrank          ; 2  a part of the tune plays here
        ldy     #0              ; 2
        lda     state,x         ; 4
        beq     .Lrank          ; 2
        iny                     ; 2
        bne     .Lrank          ; 3
.Lin_use:
        lda     s_ticks,x       ; 4
        beq     .Lf2            ; 2  a note of the program
        ldy     #3              ; 2
        lda     state,x         ; 4
        cmp     #WAITING        ; 2
        beq     .Lwaits         ; 2
        lda     timer,x         ; 4
        bcs     .Ltime          ; 3  always: the state is above WAITING
.Lwaits:
        lda     #$ff            ; 2
        bne     .Ltime          ; 3
.Lrank: lda     #0              ; 2
.Ltime: cpy     best_rank       ; 4  rank Y, time A
        bcc     .Lbetter        ; 2
        bne     .Lf2            ; 2
        cmp     best_time       ; 4
        bcs     .Lf2            ; 2
.Lbetter:
        sty     best_rank       ; 4
        sta     best_time       ; 4
        stx     best            ; 4
.Lf2:   dex                     ; 2
        bpl     .Lf1            ; 3
        ldx     best            ; 4
        rts                     ; 6

; Carry clear: the tune may use this voice. No effect and no note of the program is on it.
.Ltune_may:
        lda     of_tune,x       ; 4
        bne     .Lmay           ; 2
        lda     state,x         ; 4
        cmp     #WAITING        ; 2
        rts                     ; 6
.Lmay:  clc                     ; 2
        rts                     ; 6

; Makes the voice ready for the tune's next note.
.Lrest_for_tune:
        jsr     .Ltune_may      ; 6
        bcs     .Lr3            ; 2
        lda     state,x         ; 4
        beq     .Lr3            ; 2
        cmp     #RESTING        ; 2
        beq     .Lr3            ; 2
        jmp     .Lrest          ; 3
.Lr3:   rts                     ; 6

; The tune's notes fade.
.Lend_tune:
        jsr     .Lend_music     ; 6
        ldx     #0              ; 2
.Le1:   lda     of_tune,x       ; 4
        beq     .Le2            ; 2
        jsr     .Lfade          ; 6
.Le2:   inx                     ; 2
        cpx     #3              ; 2
        bne     .Le1            ; 3
        lda     #0              ; 2
        sta     parts           ; 4
        rts                     ; 6

; --- The music from a music program: its next moment, if it is time. 82 cycles (87 once in 256), and what the
; music needs. Carry set:
; another 60th of a second is over.
.Lmusic:
        dec     c64_sound_count ; 6
        bne     .Lm1            ; 3
        lda     c64_sound_every ; 4
        sta     c64_sound_count ; 4
        jsr     c64_sound_counted ; 6  the moment, counted
        lda     c64_sound_effects ; 4
        beq     .Lm1            ; 3
        jsr     .Lghost         ; 6
.Lm1:   clc                     ; 2
        lda     c64_sound_clock ; 4
        adc     c64_sound_period ; 4
        sta     c64_sound_clock ; 4
        lda     c64_sound_clock+1 ; 4
        adc     c64_sound_period+1 ; 4
        sta     c64_sound_clock+1 ; 4
        lda     c64_sound_clock ; 4
        cmp     c64_sound_kernal ; 4
        lda     c64_sound_clock+1 ; 4
        sbc     c64_sound_kernal+1 ; 4
        bcc     .Lr6            ; 3
        sta     c64_sound_clock+1 ; 4
        lda     c64_sound_clock ; 4
        sbc     c64_sound_kernal ; 4  carry is set, and stays so: the whole number is big enough
        sta     c64_sound_clock ; 4
        sec                     ; 2
.Lr6:   rts                     ; 6

; What the music has written goes to the SID, without the voices that we use. 280 cycles.
        .globl  c64_sound_show
c64_sound_show:
.Lghost:
        ldx     #2              ; 2
.Lg1:   lda     state,x         ; 4
        bne     .Lg2            ; 2
        ldy     offset,x        ; 4
        .irp    r,6,5,4,3,2,1,0
        lda     c64_sound_ghost+\r,y ; 4
        sta     SID+\r,y        ; 5
        .endr
.Lg2:   dex                     ; 2
        bpl     .Lg1            ; 3
        lda     c64_sound_ghost+21 ; 4
        sta     SID+21          ; 4
        lda     c64_sound_ghost+22 ; 4
        sta     SID+22          ; 4
        lda     c64_sound_ghost+23 ; 4
        sta     SID+23          ; 4
        lda     c64_sound_ghost+24 ; 4
        and     #$f0            ; 2  the filter's kind
        ora     c64_sound_volume ; 4  and the program's volume
        sta     SID+24          ; 4
        rts                     ; 6

; Calls the music. Where the program has BASIC's ROM on, it makes place for the RAM below: tunes may lie
; there. (Never switch the KERNAL: interrupts come meanwhile.)
        .globl  c64_sound_moment
c64_sound_moment:
        lda     $01             ; 3
        pha                     ; 3
        and     #7              ; 2
        cmp     #7              ; 2
        bne     .Lm2            ; 3
        dec     $01             ; 5
.Lm2:   jsr     .Lm3            ; 6
        pla                     ; 4
        sta     $01             ; 3
        cld                     ; 2
        rts                     ; 6
.Lm3:   jmp     (c64_sound_play) ; 5

; The music ends, if there is one: the timer belongs to the KERNAL again, and the SID to us.
.Lend_music:
        lda     c64_sound_music ; 4
        beq     .Lr6            ; 3
        lda     #0              ; 2
        sta     c64_sound_music ; 4
        sta     SID+23          ; 4  no filter
        lda     c64_sound_volume ; 4
        sta     SID+24          ; 4
        jsr     c64_sound_kernal_timer ; 6
        ldx     #2              ; 2
.Lm4:   lda     state,x         ; 4
        bne     .Lm5            ; 3  an effect goes on
        jsr     .Lrest          ; 6
.Lm5:   dex                     ; 2
        bpl     .Lm4            ; 3
        rts                     ; 6

; Timer A as the KERNAL wants it, from its next round on.
        .globl  c64_sound_kernal_timer
c64_sound_kernal_timer:
        lda     c64_sound_kernal ; 4  it counts down to 0: one less
        sec                     ; 2
        sbc     #1              ; 2
        sta     $dc04           ; 4
        lda     c64_sound_kernal+1 ; 4
        sbc     #0              ; 2
        sta     $dc05           ; 4
        rts                     ; 6

; void c64_sound_end_music(void), for the program, with IRQs blocked, before another music begins. No voice is ours
; afterwards, not even a resting one: the music would be without it, and .Lend_music wouldn't silence it.
        .globl  c64_sound_end_music
c64_sound_end_music:
        jsr     .Lsilence       ; 6
        lda     #READY          ; 2
        sta     state           ; 4
        sta     state+1         ; 4
        sta     state+2         ; 4
        rts                     ; 6

; --- Another tune, or none. Rare, so it may take its 1000 cycles.
.Lnew_tune:
        jsr     .Lend_tune      ; 6
        ldy     tmp             ; 4
        lda     c64_sound_slots+1,y ; 4
        sta     number          ; 4
        lda     c64_sound_slots+3,y ; 4
        bne     .Lload          ; 3  no tune lies in the zero page
        lda     number          ; 4
        sta     c64_sound_over  ; 4
        rts                     ; 6
.Lload: tax                     ; 2
        lda     __rc2           ; 3
        pha                     ; 3
        lda     __rc3           ; 3
        pha                     ; 3
        lda     __rc4           ; 3
        pha                     ; 3
        lda     __rc5           ; 3
        pha                     ; 3
        stx     __rc3           ; 3
        lda     c64_sound_slots+2,y ; 4
        sta     __rc2           ; 3
; Tune: speed, length, once, number of parts, address of the parts.
        ldy     #0              ; 2
        lda     (__rc2),y       ; 5
        sta     speed           ; 4
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     speed+1         ; 4
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     length          ; 4
        sta     to_go           ; 4
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     length+1        ; 4
        sta     to_go+1         ; 4
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     once            ; 4
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     parts           ; 4
        iny                     ; 2
        lda     (__rc2),y       ; 5
        tax                     ; 2
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     __rc3           ; 3
        stx     __rc2           ; 3
; limit = UNIT - RESTART * speed, at least 0.
        lda     #<UNIT          ; 2
        sec                     ; 2
        sbc     speed           ; 4
        sta     limit           ; 4
        lda     #>UNIT          ; 2
        sbc     speed+1         ; 4
        sta     limit+1         ; 4  not below 0: speed is at most UNIT
        lda     limit           ; 4
        sec                     ; 2
        sbc     speed           ; 4
        sta     limit           ; 4
        lda     limit+1         ; 4
        sbc     speed+1         ; 4
        sta     limit+1         ; 4
        bcs     .Llimit         ; 3
        lda     #0              ; 2
        sta     limit           ; 4
        sta     limit+1         ; 4
.Llimit:
; The parts, one behind the other: 11 bytes each.
        ldy     #0              ; 2
        ldx     #0              ; 2
.Lpart: .irp    to,p_control,p_ad,p_sr,p_width_lo,p_width_hi,p_begin_lo,p_begin_hi,p_end_lo,p_end_hi
        lda     (__rc2),y       ; 5
        sta     \to,x           ; 5
        iny                     ; 2
        .endr
        iny                     ; 2  the part's length was for the compiler
        iny                     ; 2
        tya                     ; 2
        pha                     ; 3
        lda     p_begin_lo,x    ; 4
        sta     __rc4           ; 3
        lda     p_begin_hi,x    ; 4
        sta     __rc5           ; 3
        ldy     #0              ; 2
        lda     (__rc4),y       ; 5
        sta     p_first,x       ; 5
        jsr     .Lrest_for_tune ; 6
        pla                     ; 4
        tay                     ; 2
        inx                     ; 2
        cpx     parts           ; 4
        bne     .Lpart          ; 3
        jsr     .Lfrom_the_start ; 6
        lda     #0              ; 2
        sta     clock           ; 4
        sta     clock+1         ; 4
        lda     #RESTART+1      ; 2  .Ltune_tick comes in this tick, too
        sta     wait            ; 4
        pla                     ; 4
        sta     __rc5           ; 3
        pla                     ; 4
        sta     __rc4           ; 3
        pla                     ; 4
        sta     __rc3           ; 3
        pla                     ; 4
        sta     __rc2           ; 3
        rts                     ; 6

; All parts go to their first step.
.Lfrom_the_start:
        ldx     #2              ; 2
.Lb1:   lda     p_begin_lo,x    ; 4
        sta     p_now_lo,x      ; 5
        lda     p_begin_hi,x    ; 4
        sta     p_now_hi,x      ; 5
        lda     #1              ; 2  over with the next unit
        sta     p_left,x        ; 5
        dex                     ; 2
        bpl     .Lb1            ; 3
.Lr4:   rts                     ; 6

; --- The tune's tick. 70 cycles if nothing happens.
.Ltune_tick:
        lda     wait            ; 4
        beq     .Lruns          ; 3
        dec     wait            ; 6
        bne     .Lr4            ; 3
        jmp     .Lunit          ; 3
.Lruns: clc                     ; 2
        lda     clock           ; 4
        adc     speed           ; 4
        sta     clock           ; 4
        lda     clock+1         ; 4
        adc     speed+1         ; 4
        sta     clock+1         ; 4
        lda     clock           ; 4
        cmp     #<UNIT          ; 2
        lda     clock+1         ; 4
        sbc     #>UNIT          ; 2
        bcc     .Lahead         ; 3
        sta     clock+1         ; 4
        lda     clock           ; 4
        sbc     #<UNIT          ; 2  carry is set, and the high byte knows of the borrow
        sta     clock           ; 4
        jsr     .Lunit          ; 6
; Shortly before the next note the one before it ends.
.Lahead:
        lda     clock           ; 4
        cmp     limit           ; 4
        lda     clock+1         ; 4
        sbc     limit+1         ; 4
        bcc     .Lr4            ; 3
        ldx     #0              ; 2
        lda     to_go           ; 4
        ora     to_go+1         ; 4
        beq     .Llast          ; 2
.La1:   cpx     parts           ; 4
        bcs     .Lr4            ; 2
        lda     p_left,x        ; 4
        cmp     #1              ; 2
        bne     .La2            ; 3
        lda     p_next,x        ; 4
        cmp     #REST_NOTE      ; 2
        beq     .La2            ; 2
        jsr     .Lrest_for_tune ; 6
.La2:   inx                     ; 2
        bne     .La1            ; 3
.Llast: lda     once            ; 4  the tune's last unit: all parts begin again after it
        bne     .Lr4            ; 2
.La3:   cpx     parts           ; 4
        bcs     .Lr4            ; 2
        lda     p_first,x       ; 4
        cmp     #REST_NOTE      ; 2
        beq     .La4            ; 2
        jsr     .Lrest_for_tune ; 6
.La4:   inx                     ; 2
        bne     .La3            ; 3

; --- Another twelfth of a beat begins. About 80 cycles, and 300 for each part with a new note.
.Lunit: lda     to_go           ; 4
        ora     to_go+1         ; 4
        bne     .Lgoes_on       ; 3
        lda     once            ; 4
        beq     .Lagain         ; 3
        jsr     .Lend_tune      ; 6
        lda     number          ; 4
        sta     c64_sound_over  ; 4
        rts                     ; 6
.Lagain:
        jsr     .Lfrom_the_start ; 6
        lda     length          ; 4
        sta     to_go           ; 4
        lda     length+1        ; 4
        sta     to_go+1         ; 4
.Lgoes_on:
        lda     to_go           ; 4
        bne     .Llow           ; 3
        dec     to_go+1         ; 6
.Llow:  dec     to_go           ; 6
        ldx     #0              ; 2
.Lu1:   dec     p_left,x        ; 7
        bne     .Lu2            ; 3
        jsr     .Lstep          ; 6
.Lu2:   inx                     ; 2
        cpx     parts           ; 4
        bne     .Lu1            ; 3
        rts                     ; 6

; The next step of part X.
.Lstep: lda     __rc2           ; 3
        pha                     ; 3
        lda     __rc3           ; 3
        pha                     ; 3
        lda     p_now_lo,x      ; 4
        sta     __rc2           ; 3
        lda     p_now_hi,x      ; 4
        sta     __rc3           ; 3
        ldy     #0              ; 2
        lda     (__rc2),y       ; 5
        sta     tmp             ; 4  the note
        iny                     ; 2
        lda     (__rc2),y       ; 5
        sta     p_left,x        ; 5
        iny                     ; 2
        lda     (__rc2),y       ; 5  the one after it. Behind the last step this
        sta     p_next,x        ; 5  is any byte, but then:
        clc                     ; 2
        lda     __rc2           ; 3
        adc     #2              ; 2
        sta     p_now_lo,x      ; 5
        lda     __rc3           ; 3
        adc     #0              ; 2
        sta     p_now_hi,x      ; 5
        cmp     p_end_hi,x      ; 4
        bne     .Lfetched       ; 3
        lda     p_now_lo,x      ; 4
        cmp     p_end_lo,x      ; 4
        bne     .Lfetched       ; 3
        lda     p_begin_lo,x    ; 4  it was the last: from the beginning
        sta     p_now_lo,x      ; 5
        lda     p_begin_hi,x    ; 4
        sta     p_now_hi,x      ; 5
        lda     p_first,x       ; 4
        sta     p_next,x        ; 5
.Lfetched:
        pla                     ; 4
        sta     __rc3           ; 3
        pla                     ; 4
        sta     __rc2           ; 3
        jsr     .Ltune_may      ; 6
        bcs     .Lr5            ; 2  an effect has the voice
        lda     tmp             ; 4
        cmp     #REST_NOTE      ; 2
        bne     .Lnote          ; 3
        jmp     .Lfade          ; 3
.Lnote: jsr     .Lbegin         ; 6
        lda     tmp             ; 4
        sta     s_note,x        ; 5
        lda     p_control,x     ; 4
        sta     s_control,x     ; 5
        lda     p_ad,x          ; 4
        sta     s_ad,x          ; 5
        lda     p_sr,x          ; 4
        sta     s_sr,x          ; 5
        lda     p_width_lo,x    ; 4
        sta     s_width_lo,x    ; 5
        lda     p_width_hi,x    ; 4
        sta     s_width_hi,x    ; 5
        lda     #1              ; 2
        sta     s_ticks,x       ; 5  not 0: no note of the program
        sta     of_tune,x       ; 5
.Lr5:   rts                     ; 6

; A moment of music, counted for music_time. Code and counter in sections of their own, so that the player's code
; and data keep their places.
        .section .bss.c64_sound_moments,"aw",@nobits
        .globl  c64_sound_moments
c64_sound_moments: .zero 2      ; moments of music since it began (music_time)

        .section .text.c64_sound_counted,"ax",@progbits
c64_sound_counted:
        inc     c64_sound_moments ; 6
        bne     1f              ; 3/2
        inc     c64_sound_moments+1 ; 6
1:      jmp     c64_sound_moment ; 3
