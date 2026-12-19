; c64-irq: interrupt entry and exit. Cycle counts: 6502, no page crossings.
;
; What an entry must do before it can call compiled Rust (ADR 0040):
; - save A, X, Y and the compiler's caller-saved registers __rc2..__rc19
;   (the called function itself keeps __rc20..__rc31);
; - switch to a soft stack of its own: compiled code changes the stack
;   pointer __rc0/__rc1 one byte at a time, an interrupt between the two
;   bytes sees an address up to 256 bytes off.
; Programs must be built without static stack frames (checked in build.rs).

        .include "imag.inc"
        .zeropage c64_irq_ptr
        .zeropage c64_irq_cur

; Lines between a stable entry's interrupt and its handler (Rust:
; STABLE_LEAD): about 320 cycles of entry code, a bad line (43), the KERNAL's
; interrupt just before (about 90), and the line in which c64_stable_wait works.
STABLE_LEAD = 8

        .section .zp.bss.c64_irq,"aw",@nobits
        .globl  c64_irq_ptr, c64_irq_cur
; The table entry whose line is in the VIC's compare register now.
c64_irq_ptr:    .zero 2
; The entry that is being handled. A direct routine reads its arguments there (bytes 4 to 6)
; and can then use the two bytes for itself.
c64_irq_cur:    .zero 2

        .section .bss.c64_irq,"aw",@nobits
        .globl  c64_irq_first, c64_irq_count, c64_irq_left, c64_irq_chain
        .globl  c64_irq_old, c64_irq_compare8, c64_irq_other_vec
        .globl  c64_irq_cia, c64_irq_tick, c64_irq_vec
        .globl  c64_irq_stack, c64_irq_stack_top
        .globl  c64_nmi_vec, c64_nmi_config, c64_nmi_missed
        .globl  c64_nmi_stack, c64_nmi_stack_top
        .globl  c64_irq_tick_vec, c64_background_vec, c64_background_next
        .globl  c64_background_busy
        .globl  c64_irq_frames
; Vectors for `jmp (...)` first, at even addresses: with a vector at $xxFF the 6502
; takes the high byte from $xx00 (this happened: ADR 0042).
        .p2align 1
c64_irq_old:    .zero 2         ; the KERNAL's handler ($0314 before install)
c64_irq_tick_vec: .zero 2       ; where timer A's interrupts go: c64_irq_old or c64_background_entry
c64_background_vec: .zero 2     ; the background routine
c64_background_next: .zero 2    ; where its interrupt goes on: c64_irq_old or c64_irq_exit
c64_irq_vec:    .zero 2         ; the handler to call
c64_irq_again_vec: .zero 2      ; the direct routine that waits for its line again (c64_irq_again)
c64_nmi_vec:    .zero 2         ; the program's NMI handler
c64_irq_first:  .zero 2         ; the table's first entry
c64_irq_count:  .zero 1         ; its number of entries
c64_irq_left:   .zero 1         ; entries left in this frame, with c64_irq_ptr's
c64_irq_chain:  .zero 1         ; not 0: go on to the KERNAL's handler
c64_irq_frames: .zero 2         ; rounds of the raster table: frames (irq::frames)
c64_irq_compare8: .zero 1       ; bit 7: bit 8 of the compare line
c64_irq_cia:    .zero 1         ; $DC0D as the last interrupt found it
c64_irq_tick:   .zero 1         ; 1: timer A's interrupts go on to the KERNAL
c64_irq_other_vec: .zero 2      ; the Rust function for the other sources
irq_flags:      .zero 1         ; the entry's flags (Rust: STABLE, DIRECT)
not_raster:     .zero 1         ; 1 while another source than a raster entry is handled
c64_irq_stack:  .zero 256
c64_irq_stack_top:
c64_nmi_config: .zero 1         ; $01 bits 0-2 while it runs
c64_nmi_missed: .zero 1         ; NMIs that came while it was running
nmi_busy:       .zero 1
nmi_flags:      .zero 1
c64_background_busy: .zero 1    ; not 0: it is running
c64_nmi_stack:  .zero 128
c64_nmi_stack_top:

; 18 * 6 + 2 * 6 = 120 cycles, 20 bytes of CPU stack
        .macro  SAVE_RC
        .irp    n,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,0,1
        lda     __rc\n          ; 3
        pha                     ; 3
        .endr
        .endm

; 20 * 7 = 140 cycles
        .macro  RESTORE_RC
        .irp    n,1,0,19,18,17,16,15,14,13,12,11,10,9,8,7,6,5,4,3,2
        pla                     ; 4
        sta     __rc\n          ; 3
        .endr
        .endm

        .section .text.c64_irq_entry,"ax",@progbits
        .globl  c64_irq_entry_ram, c64_irq_entry_kernal, c64_irq_next, c64_irq_again
        .globl  c64_irq_finish, c64_irq_again_off, c64_irq_raster
        .globl  c64_background_entry, c64_irq_exit

; Entry through the CPU's vector $FFFE (KERNAL out).
c64_irq_entry_ram:
        pha                     ; 3
        txa                     ; 2
        pha                     ; 3
        tya                     ; 2
        pha                     ; 3

; Entry through $0314: the KERNAL ($FF48) has saved A, X, Y (29 cycles).
c64_irq_entry_kernal:
        cld                     ; 2
        lda     $d019           ; 4
        and     $d01a           ; 4
        lsr     a               ; 2  raster interrupt?
        bcs     .Lraster        ; 3

; Only CIA 1's timer A, and it is the KERNAL's: straight on to its handler,
; 50 cycles after the entry, so that a raster interrupt right after it isn't
; late.
        lda     $dc0d           ; 4  acknowledges CIA 1
        sta     c64_irq_cia     ; 4
        cmp     #$81            ; 2
        bne     .Lslow          ; 2
        lda     $d019           ; 4
        and     $d01a           ; 4
        and     #$0e            ; 2  (unused bits read as 1; a raster
        bne     .Lslow          ; 2  interrupt just now can wait for the cli)
        lda     c64_irq_tick    ; 4
        beq     .Lslow          ; 2
        cli                     ; 2
        jmp     (c64_irq_tick_vec) ; 5

; Every other source: `other` (Rust, set by install) acknowledges the VIC,
; calls the handlers and sets c64_irq_chain for the KERNAL's interrupt.
.Lslow:
        lda     c64_irq_other_vec ; 4
        sta     c64_irq_vec     ; 4
        lda     c64_irq_other_vec+1 ; 4
        sta     c64_irq_vec+1   ; 4
        lda     #0              ; 2
        sta     irq_flags       ; 4
        lda     #1              ; 2
        sta     not_raster      ; 4  for .Lreturn: no frame to count
        jmp     .Lcall          ; 3

; Raster: note the handler, program the next line, then call the handler. While a direct routine
; waits for its own line (c64_irq_again), `jmp .Lagain_in` stands over the first 3 bytes: the
; ordinary way pays no cycle for it, and c64_irq_raster's first byte, $4C, says that it waits.
.Lraster:
c64_irq_raster:
        lda     c64_irq_ptr+1   ; 3
        sta     c64_irq_cur+1   ; 3
        lda     c64_irq_ptr     ; 3
        sta     c64_irq_cur     ; 3
        clc                     ; 2
        adc     #8              ; 2  size_of::<Raster>()
        sta     c64_irq_ptr     ; 3
        bcc     .Lhandler       ; 3
        inc     c64_irq_ptr+1   ; 5
.Lhandler:
        ldy     #2              ; 2
        lda     (c64_irq_cur),y ; 5
        sta     c64_irq_vec     ; 4
        iny                     ; 2
        lda     (c64_irq_cur),y ; 5
        sta     c64_irq_vec+1   ; 4
        ldy     #1              ; 2
        lda     (c64_irq_cur),y ; 5
        sta     irq_flags       ; 4
        dec     c64_irq_left    ; 6
        bne     .Lnext          ; 3/2
        lda     c64_irq_first   ; 4
        sta     c64_irq_ptr     ; 3
        lda     c64_irq_first+1 ; 4
        sta     c64_irq_ptr+1   ; 3
        lda     c64_irq_count   ; 4
        sta     c64_irq_left    ; 4
.Lnext:
        ldy     #0              ; 2
        lda     (c64_irq_ptr),y ; 5
        sta     $d012           ; 4
        iny                     ; 2
        lda     (c64_irq_ptr),y ; 5
        and     #$80            ; 2
        sta     c64_irq_compare8 ; 4
        lda     $d011           ; 4
        and     #$7f            ; 2
        ora     c64_irq_compare8 ; 4
        sta     $d011           ; 4
; Acknowledge only now: between the two writes the compare line can have been
; the current one by accident, which would latch a false interrupt.
        lda     #1              ; 2
        sta     $d019           ; 4
; About 150 cycles from the CPU's vector to here, 166 through the KERNAL:
; the next line must be at least 4 lines away (Raster table rule).
        lda     irq_flags       ; 4
        and     #2              ; 2
        beq     .Lordinary      ; 3/2
; A direct entry: its routine is assembly, needs no saved registers, and goes back with
; `jmp c64_irq_next`.
        jmp     (c64_irq_vec)   ; 5
.Lordinary:
.Lcall:
        SAVE_RC                 ; 120
        lda     #mos16lo(c64_irq_stack_top) ; 2
        sta     __rc0           ; 3
        lda     #mos16hi(c64_irq_stack_top) ; 2
        sta     __rc1           ; 3
        lsr     irq_flags       ; 6
        bcs     .Lstable        ; 2
        jsr     .Ljump          ; 6
.Lreturn:
        RESTORE_RC              ; 140
; After the table's last entry a frame is over (irq::frames). Counted here, after the handler, so that it delays
; no entry: 17 cycles for an entry, 8 more for the last (16 once in 256); 19 after another source (6 of
; them in .Lslow). Checked against the disassembly: absolute addresses, the branches in their page.
        lda     not_raster      ; 4
        bne     .Lother         ; 2
        lda     c64_irq_left    ; 4
        cmp     c64_irq_count   ; 4
        bne     .Lcounted       ; 3/2  not the last entry: the table goes on
        inc     c64_irq_frames  ; 6
        bne     .Lcounted       ; 3/2
        inc     c64_irq_frames+1 ; 6
        jmp     .Lcounted       ; 3
.Lother:
        lda     #0              ; 2
        sta     not_raster      ; 4
.Lcounted:
        lda     c64_irq_chain   ; 4
        bne     .Lchain         ; 2
.Lexit:
c64_irq_exit:
        pla                     ; 4
        tay                     ; 2
        pla                     ; 4
        tax                     ; 2
        pla                     ; 4
        rti                     ; 6
.Ljump:
        jmp     (c64_irq_vec)   ; 5

; A stable start: the interrupt came STABLE_LEAD lines early, wait for the
; exact cycle.
.Lstable:
        ldy     #0              ; 2
        lda     (c64_irq_cur),y ; 5
        adc     #STABLE_LEAD-2  ; 2  carry is set
        sta     c64_stable_line ; 4
        jsr     c64_stable_wait ; 6
        jmp     .Lreturn        ; 3

; On to the KERNAL's handler (keyboard, jiffy clock, cursor; a thousand
; cycles and more). It finds the stack as it left it. IRQs are allowed from
; here, so it doesn't delay raster interrupts: CIA 1 is acknowledged, the
; next 60 Hz interrupt is far away.
.Lchain:
        lda     #0              ; 2
        sta     c64_irq_chain   ; 4
        cli                     ; 2
        jmp     (c64_irq_tick_vec) ; 5

; The background routine (c64-sound's player), 60 times per second on PAL and NTSC. It comes here in
; place of the KERNAL's handler, with IRQs allowed: raster interrupts stay on time however long it
; takes. It is assembly: A, X and Y are free, what else it uses it saves itself. It may make timer
; A faster, and leaves the KERNAL out with carry clear: so that one still gets its 60 per second. If one is still
; running when the next one comes (handlers took all the time), that one is left out.
c64_background_entry:
        lda     c64_background_busy ; 4
        bne     .Lbackground_done ; 2
        inc     c64_background_busy ; 6
        jsr     .Lbackground    ; 6
        dec     c64_background_busy ; 6
        bcs     .Lbackground_done ; 3
        jmp     c64_irq_exit    ; 3
.Lbackground_done:
        jmp     (c64_background_next) ; 5
.Lbackground:
        jmp     (c64_background_vec) ; 5

; The end of a direct entry. If the next one is a direct entry, too, and its interrupt is less than 3
; lines away or over, handle it at once: its routine waits for the right line by itself. That saves
; about 80 cycles, and the KERNAL's interrupt (90 cycles) can't come in between. So direct
; entries can follow each other after 8 lines.
c64_irq_next:
        lda     c64_irq_left    ; 4
        cmp     c64_irq_count   ; 4
        beq     .Lframe         ; 2  the next one is the first of the next picture
        ldy     #1              ; 2
        lda     (c64_irq_ptr),y ; 5
        and     #2              ; 2
        beq     .Lout           ; 2
.Lbeam: lda     $d011           ; 4
        ldx     $d012           ; 4
        cmp     $d011           ; 4
        bne     .Lbeam          ; 2  bit 8 has just changed
        stx     c64_irq_vec     ; 4  the beam's line
        asl     a               ; 2
        lda     #0              ; 2
        rol     a               ; 2
        sta     c64_irq_vec+1   ; 4
        lda     (c64_irq_ptr),y ; 5  the entry's
        asl     a               ; 2
        lda     #0              ; 2
        rol     a               ; 2
        tax                     ; 2
        dey                     ; 2
        lda     (c64_irq_ptr),y ; 5
        sec                     ; 2
        sbc     c64_irq_vec     ; 4
        tay                     ; 2
        txa                     ; 2
        sbc     c64_irq_vec+1   ; 4
        bmi     .Lagain         ; 2/3 over
        bne     .Lout           ; 2
        cpy     #3              ; 2
        bcs     .Lout           ; 2
.Lagain:
        jmp     .Lraster        ; 3
; The table's last entry was a direct one: a frame is over (irq::frames). 9 cycles, 14 once in 256.
.Lframe:
        inc     c64_irq_frames  ; 6
        bne     .Lout           ; 3/2
        inc     c64_irq_frames+1 ; 6
.Lout:  pla                     ; 4
        tay                     ; 2
        pla                     ; 4
        tax                     ; 2
        pla                     ; 4
        rti                     ; 6

; Only in programs that use it: its own section.
        .section .text.c64_irq_again,"ax",@progbits
; A direct routine that wants to be called again in this picture: `jmp c64_irq_again` with the line
; in A (bits 0-7) and X (bit 7: bit 8 of the line), and at its end `jmp c64_irq_finish` instead of
; c64_irq_next. The line must come before the table's next entry, within the routine's lines
; (Raster::direct_lines). The interrupt for it goes the short way, about 70 cycles from the CPU's
; vector to the routine (110 less than through the table: c64::fx's multiplexer needs them). If the
; beam is on the line or past it, the routine is called at once.
c64_irq_again:
        sta     .Lline+1        ; 4
        stx     c64_irq_compare8 ; 4
        sta     $d012           ; 4
        lda     $d011           ; 4
        and     #$7f            ; 2
        ora     c64_irq_compare8 ; 4
        sta     $d011           ; 4
        lda     #1              ; 2
        sta     $d019           ; 4
        lda     #$4c            ; 2  jmp
        cmp     .Lraster        ; 4
        beq     1f              ; 3/2
        lda     c64_irq_vec     ; 4  the first time: the routine is the entry's handler
        sta     c64_irq_again_vec ; 4
        lda     c64_irq_vec+1   ; 4
        sta     c64_irq_again_vec+1 ; 4
        lda     #$4c            ; 2  the raster interrupt's way: straight to .Lagain_in
        sta     .Lraster        ; 4
        lda     #mos16lo(.Lagain_in) ; 2
        sta     .Lraster+1      ; 4
        lda     #mos16hi(.Lagain_in) ; 2
        sta     .Lraster+2      ; 4
; Is the beam on the line or past it? Then its interrupt doesn't come (or came just now: c64_irq_finish
; acknowledges it).
1:      lda     $d011           ; 4
        ldy     $d012           ; 4
        cmp     $d011           ; 4
        bne     1b              ; 2  bit 8 has just changed
        and     #$80            ; 2
        cmp     c64_irq_compare8 ; 4
        bne     3f              ; 2
.Lline: cpy     #0              ; 2  the line, bits 0-7
        bcs     .Lagain_now     ; 2
        jmp     .Lexit          ; 3
3:      bcs     .Lagain_now     ; 2  the beam is past line 255, the line isn't
        jmp     .Lexit          ; 3
.Lagain_now:
        jmp     (c64_irq_again_vec) ; 5

; The short way in: the routine is known, its line too.
.Lagain_in:
        lda     #1              ; 2
        sta     $d019           ; 4
        jmp     (c64_irq_again_vec) ; 5

; The end of a direct routine that has used c64_irq_again: the VIC waits for the table's next entry
; again. Also right without c64_irq_again.
c64_irq_finish:
        jsr     c64_irq_again_off ; 6
        ldy     #0              ; 2
        lda     (c64_irq_ptr),y ; 5
        sta     $d012           ; 4
        iny                     ; 2
        lda     (c64_irq_ptr),y ; 5
        and     #$80            ; 2
        sta     c64_irq_compare8 ; 4
        lda     $d011           ; 4
        and     #$7f            ; 2
        ora     c64_irq_compare8 ; 4
        sta     $d011           ; 4
        lda     #1              ; 2
        sta     $d019           ; 4
        jmp     c64_irq_next    ; 3

        .section .text.c64_irq_again_off,"ax",@progbits
; The ordinary way for raster interrupts again (c64_irq_finish; set_rasters, for a routine of the old
; table that waited): the first bytes of .Lraster as they were, `lda c64_irq_ptr+1` and the opcode
; of `sta zp`. In every program with a raster table: 16 bytes. Changes A.
c64_irq_again_off:
        lda     #$a5            ; 2  lda zp
        sta     .Lraster        ; 4
        lda     #mos16lo(c64_irq_ptr+1) ; 2
        sta     .Lraster+1      ; 4
        lda     #$85            ; 2  sta zp
        sta     .Lraster+2      ; 4
        rts                     ; 6

        .section .text.c64_nmi_entry,"ax",@progbits
        .globl  c64_nmi_entry
; NMI, through $FFFA or the KERNAL's $0318: nothing saved yet.
c64_nmi_entry:
        pha                     ; 3
        txa                     ; 2
        pha                     ; 3
        tya                     ; 2
        pha                     ; 3
        cld                     ; 2
        lda     $01             ; 3  the program can be anywhere in a
        pha                     ; 3  with(): I/O in
        and     #$f8            ; 2
        ora     c64_nmi_config  ; 4
        sta     $01             ; 3
        ldy     $dd0d           ; 4  acknowledges CIA 2: from here on a new
                                ;    NMI can come
        lda     nmi_busy        ; 4
        beq     .Lfree          ; 3
        inc     c64_nmi_missed  ; 6
        jmp     .Lnmiexit       ; 3
.Lfree:
        inc     nmi_busy        ; 6
        sty     nmi_flags       ; 4
        SAVE_RC                 ; 120
        lda     #mos16lo(c64_nmi_stack_top) ; 2
        sta     __rc0           ; 3
        lda     #mos16hi(c64_nmi_stack_top) ; 2
        sta     __rc1           ; 3
        lda     nmi_flags       ; 4  the handler's argument
        jsr     .Lnmijump       ; 6
        RESTORE_RC              ; 140
        dec     nmi_busy        ; 6
.Lnmiexit:
        pla                     ; 4
        sta     $01             ; 3
        pla                     ; 4
        tay                     ; 2
        pla                     ; 4
        tax                     ; 2
        pla                     ; 4
        rti                     ; 6
.Lnmijump:
        jmp     (c64_nmi_vec)   ; 5
