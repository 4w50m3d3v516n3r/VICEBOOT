# C64 notes: what this project has learned

Working knowledge for writing the C64 SDK (`c64-rs/`). Read it before writing
6502 code or SDK code; add to it when something new is learned.

**Rules for an entry:** one fact, what follows from it, and where it comes from.
*Tested* = a test or measurement of ours in x64sc shows it. *Known* = general
C64 knowledge, not checked by a test here. A wrong entry is corrected, not
left standing. x64sc is an emulator: nothing here has been confirmed on a
real C64 yet.

## VIC-II

- **Three machines, three line lengths.** PAL 63 cycles × 312 lines, NTSC 65 ×
  263, the oldest NTSC VIC 64 × 262. Measure, don't assume (`start_stable_timer`).
  *Tested* (`irq_stable`).
- **`$D012` restarts at 0 twice**: after line 255 and at the end of the frame. A
  wait with "less than" can then last a whole frame. Wait only while the target
  is a few lines ahead. *Tested* (ADR 0041).
- **`$D012` shows line 0 one cycle later** than it shows other lines. Don't take
  cycle-exact samples across the end of the frame. *Known*; samples off by one
  on NTSC fit it (ADR 0041).
- **`$D011` bit 7 is two things**: bit 8 of the beam's line when read, bit 8 of
  the compare line when written. Read-change-write moves the raster interrupt by
  256 lines. Use `c64_irq::modify_control1`. *Tested* (`irq_raster`).
- **A collision tells the mode.** Sprites collide only with foreground dots. In the multicolour modes
  the pair `01` is background, and with four background colours character 65 looks like 1. So a
  program can test what the VIC draws without seeing it. *Tested* (`chipset_modes`).
- **The screen is lines 51 to 250**, and a sprite appears one line below its Y position. *Tested*
  (`chipset_modes`).
- **A raster function starts 4 to 5 lines late** (`Raster::new`), and changing mode and memory takes
  about 3 more. Leave an empty row of text for it, and ask 5 lines earlier. *Tested*: the first
  version of `picture_and_text` had a stray line.
- **38 columns hide column 39 whole** if the fine scrolling is 7 minus the dots: the new column can
  come in there. The first dot we see is at sprite X 31 and Y 54. *Tested* for sprites (`text_tiles_sprite`:
  a dot of a sprite meets a dot of the map).
- **Moving 1000 characters takes 11,248 cycles**, more than half a PAL picture and, with bad lines and
  the KERNAL's interrupt, about 13,000. So two screens, and the work in advance. *Tested* (ADR 0047).
- **Colours for a scrolling map: row by row from the top.** 6,491 cycles to the side for a whole
  screen if only every second column changes. The beam needs 8 lines for a row, so any routine with
  less than 500 cycles per row stays ahead of it. *Tested* (`machine_tiles`).
- **Never read behind `$DBFF` by accident**: `$DC0D` acknowledges the CIA's interrupts. Before `$D800`
  is the SID, where reading changes nothing. *Known*.
- **Where a change between two lines must land** (cycle 0 = the first that shows the new `$D012`): the right
  border ends at about cycle 59, the left one begins at about 11, the first column at 15. The VIC
  takes cycles 11 to 53 of a bad line. *Tested* (`c64rs-picture-copper_*`, ADR 0048).
- **A bad line hides the moment before it**: an instruction that reads in cycle 10 still runs, one in
  cycle 11 waits 43 cycles. A loop that can be 0 to 6 cycles late must not read a timer there; two more
  cycles made it safe. *Tested* (`copper_colors`, one NTSC picture).
- **After the VIC's cycles in a bad line, about 20 are left to prepare the next line.** Sprites take some of
  them: by the VIC's timing 5 for one, 7 for two neighbours (calculated). *Tested* with a change of
  `$D016` in every line: right with one sprite, the left edge late with two (`machine_copper_lines`).
- **Unused bits of `$D019` and `$D01A` read as 1.** Mask them before comparing
  with 0. *Tested* (ADR 0040: a fast path that was never taken).
- **Bits 6 and 7 of `$D016` read as 1, too**: a base value taken from it must be masked (`& $38` for 38/40 columns,
  multicolour and bit 5). *Happened*: the tech-tech's tables had `$D0` where the test expected `$10`.
- **An interrupt's worst case is the sum of all delays**: longest way through the code, a bad line (43), and the
  KERNAL's interrupt just before (90). `Raster::stable` had room for the first two only, and its last
  entry came a line late after 24 more cycles of code. *Tested* (`irq_stable_lines`, ADR 0041 addendum 1).
- **A bad line takes about 40 cycles** from the CPU; it moves the code after it by
  the same amount every frame. *Tested* for "the same every frame" (`irq_stable`).
- **The side border opens with a write in cycle 55** (Bauer's 56): 38 columns between X 335 and X 344. One cycle
  earlier or later and it stays shut. Use `dec $d016` / `inc $d016` with `$D016 = %00x01000`: the read-modify-write
  writes in cycles 54 and 55, and writes go on for 3 cycles after the VIC pulls BA for sprite 0 (cycle 54); a `sta`
  would have to read in 54 and stop. *Tested* (`fx_borders_full`: 8 sprites in the lines, three machines; ADR 0062).
- **The lower border must stay at 24 rows through all of line 251**: the VIC compares the line also at the left
  border, not only in the line's last cycle. RSEL = 0 from line 248 to 251, 1 again from 252. *Known* (Bauer 3.9,
  rule 4); our routine does so (`asm/borders.s`).
- **Effects over many lines: read the timer again in every line**, after the sprites' cycles, and wait the rest in a
  slide. Then the sprites (0 to 19 cycles per line) don't matter. The NTSC VICs' extra cycles come after cycle 55:
  a cycle counted from the line's beginning needs the line's length (`c64_beam_cycles`). *Tested* (ADR 0062).
- **A sprite's Y has 8 bits**: on PAL (312 lines) Y 0 to 55 come twice, a sprite with Y 10 shows at line 11 and at
  line 267. Only visible with the border open. *Seen* (`fx_borders`, `no_borders`).
- **`c64_test::wait_frames` waits for line 256**; on NTSC an effect that works from line 251 into the next picture
  hides all of 256 to 262 from the main program, and the test hangs. `vic::wait_frames` notices a skipped line.
  *Happened* (`fx_borders` on NTSC).

- **Picture files are memory dumps without a mark**: only the length tells the format, so while loading you know it
  at the end. Park the last part in the RAM under `$D800`. *Tested* (`kernal_disk_picture`, ADR 0049).
- **A `const fn` can paint a whole Koala picture** (32,000 dots); Rust then wants
  `#![allow(long_running_const_eval)]`. *Tested* (`sunset`).
- **Drawing on a bitmap under the KERNAL**: writing reaches the RAM, reading shows the ROM. Switching for each dot costs
  25 cycles and keeps interrupts within a line of their time; whole bytes need no switching. *Measured* (ADR 0050).
- **Clip a line by calculation, not dot by dot**: with the first visible step and its error value the fast routine draws
  exactly the dots of the whole line. 16 bits are enough up to 319 x 199 steps; 32-bit division cost 6000 cycles per line.
  *Tested* (`gfx_canvas_lines`).
- **Turning a solid body**: turn the three axes and add them up for the corners (20 multiplications for a cube, not 80).
  *Measured* (`cube`).
- **The RAM under the chips, $D000-$DFFF, is the best place for sprite shapes and characters**: the VIC sees RAM there, and no program
  misses it. Screen at $C000, bitmap at $E000: everything in one bank. *Tested* (`gfx_actors`, ADR 0051).
- **Check your own collision test against `$D01E`**: the VIC is an exact judge, also for multicolor, where every dot but `00`
  counts between sprites. *Tested*, 400 pairs (`gfx_actors`).
- **A sprite is drawn on lines Y + 1 to Y + 21; its hardware sprite is free from line Y + 22.** The VIC compares Y in cycle 55;
  the pointer is fetched from cycle 58 of line Y, X and colour count from line Y + 1. A new Y while the sprite is drawn changes
  nothing, so a multiplexer writes **Y first**, then pointer, X, `$D010` and colour in the same line. *Tested* (`fx_mux`:
  every write before line Y, rows and columns complete as the model says).
- **With 8 sprites in a line the processor gets about 44 of 63 cycles; in a bad line with sprites about 1.** Every rule that
  plans writes in lines has to take the worst case and a line more for each bad line. *Measured* (`fx_mux`, CPU history in
  VICE's monitor: a write of 79 cycles over 2 lines, 3 with a bad line).
- **A multiplexer's density, measured**: rows of 8 from 41 lines apart, a column from 4 lines from sprite to sprite (32 from
  one to the 8th below), with each write 2 lines (3 when it waits for its line) and interrupts 5 lines ahead. *Tested* (ADR 0063).
- **FLI: write `$D011` in our cycle 13, the second half of Bauer's cycle 14.** One cycle earlier the VIC resets the row
  counter (every line shows row 0's dots, and the bug is 2 columns wide); one later the bug is 4 columns wide. 13 gives
  exactly 3 columns, the least possible. The VIC times the loop itself: after each bad line the processor goes on in
  cycle 54, so a block needs N − 44 cycles to its write (19/20/21). *Tested* dot by dot on all three machines, with both
  controls (`fx_fli`, ADR 0064).
- **Lines 248 to 250 can't be bad lines, but the row counter goes on there**: their colours are line 247's, their dots
  their own row's. My first check script expected line 247's dots and reported 4 false errors. *Tested* (`fx_fli`).
- **In the FLI bug columns the screen colours read `$FF` (light grey); the colour RAM's 4 bits come through D8–D11 but not
  from the cell** (Bauer 3.14.6). Only the background is under control there, and 24 hires dots are **12 multicolour
  dots**: `make_fli.py` first kept 6 free, and the third column showed garbage. *Seen* (`aurora`).
- **Bit 7 of `$D011` is bit 8 of the raster compare, also while an effect writes `$D011` in every line.** Writing it as 0
  and writing the right one back at the end, plus acknowledging the raster interrupt, is cheaper than patching it into
  the code per table: that patch (196 blocks of 81 cycles, 15,900 in all, in the interrupt) made pictures late on NTSC
  at every table change. *Measured* (`fx_fli`'s `switching_tables`, CPU history).
- **An FLI picture leaves 296 ‰ of an ordinary bitmap picture's time on PAL, 167 ‰ on NTSC**: the same 208 lines (43 to
  250) are two thirds of 312 but four fifths of 263. *Measured* (`fx_fli`'s `time_left`).
- **The VIC's bank 3 is the FLI files' bank 1 plus `$8000`**: FLI Graph's `$3B00` file would lie at `$BB00` with the
  screens at `$C000` and the bitmap at `$E000`. Only `$D000`–`$DFFF`, under the chips, keeps a plain loader from putting it
  there directly. *Read* (codebase64's format list, ADR 0064).
- **The bad line condition counts in every cycle** (VICE `check_badline`, Bauer 3.7.1): true in any cycle puts the VIC
  in display state; in cycle 11 it asks for the bus, in 13 it sets RC = 0. So a YSCROLL that fits a line in cycles 0 to
  11 and not after it **crunches** the line (display state, no new row, VCBASE + 40), one that fits from cycle 12 makes an
  ordinary row, and a value that fits only in the line before makes nothing. *Tested* on all three machines, the write
  moved cycle by cycle (`fx_crunch`, ADR 0065).
- **An FLD gap needs no exact cycle**: write YSCROLL = (line + 3) & 7 at least once a line, read from `$D012`; it fits
  neither this line nor the next two. Only the first write must come before the gap's first line begins: a value that
  fits it for one cycle is a crunch, not a gap. *Tested* (`fx_fld`, picture tests on three machines).
- **A direct entry needs its 8 lines of lead even when it doesn't wait for a cycle.** With 4, `fx::fld`'s routine
  arrived after the bad line it had to prevent: the gap came one row late. *Measured* (picture test `fx_fld`).
- **A slide proves a loop's length only if the loop runs long enough to leave its window.** The crunch's window is 12
  cycles: 2 crunched rows looked right with any loop; 20 rows fail with one cycle more or less per line (after 6 or 7
  lines). Write the test that the control can fail. *Tested* (`fx_crunch` with both controls).
- **The VIC's idle byte sits at the end of its bank**: `$3FFF` in bank 0 lies inside most test programs (they end
  above `$4000`); the picture test switched to bank 2 (screen `$8400`, ROM characters at `$9000`, idle byte `$BFFF`).
  *Seen* (`fx_fld` stopped on its own assertion first). **And knowing it wasn't enough**: `fx_sides`, `fx_sides_end` and
  the example `dysp` still wrote a 0 there "for a clean band". Their normal builds survived by luck; built with `--small`,
  `fx_sides`'s interrupt handler lay across `$3FFF` and ran into the `BRK` (`READY.` instead of the picture). *Happened*
  (2026-12-19, traced: `$3FFD LDA ($24),Y`, then `$3FFF BRK`). The cure: `fx::clean_gaps()`, which writes only where
  neither program, stack nor claimed memory is (`fx_clean_gaps`), or a black background, on which the dots are black.
- **VSP (DMA delay): a write that makes the line a bad line in our cycle 14 + k begins the screen at 39 − k**; cycle 53
  gives 0 (display state, nothing read), 54 and later nothing. After the write the processor always goes on in cycle 54.
  *Tested* on all three machines, all 25 rows character by character, also across the wrap after 1023 (`fx_vsp`, ADR 0066).
- **VSP corrupts RAM on some machines, and VICE shows it with `-VICIIvspbug`**: only the bytes at `$xx07`, `$xx0F` ...
  `$xxFF` of each page, taking bits of each other (Åkesson, "Safe VSP"). VICE picks safe "channels" (old YSCROLL xor
  new) per power-on; with `-seed 1` to `6` our VSP (channel 1) ran on four emulated machines and **stopped after 6 and
  22 pictures on the other two**. Its log line `VSP Bug: Line: 2/50  Cycle: 41  Channel: 1` counts cycles from 1.
  *Measured* (picture test `fx_vsp`, ADR 0066). A per-run `-seed` is the knob; a fixed seed in a script hides it.
- **AGSP: VSP must be the last line before the first row.** Its old mode comes back in cycle 59, but the VIC decides
  "row over?" in 58 while YSCROLL still fits: display state stays, RC goes 7 → 0, and the next 7 lines are a row. A
  crunch after a VSP line moved the screen by `max(1, r − 7)` rows instead of `r`. *Measured* (picture test
  `fx_agsp`, first version).
- **A start that is a multiple of 40 needs no VSP**: the crunch alone gets there, and the VSP write can be one that fits
  no line. VICE with `-VICIIvspbug` logs no VSP line for AGSP starts 0 and 40. *Measured* (ADR 0066).
- **The AGSP entry needs its lead for line 48**: the last picture may have left YSCROLL at 0, so line 48 is a bad line
  unless the gap writes first. Its preparation takes about 4 lines (a first version with 8 lines of lead arrived late:
  the band showed rows). With 14 the entry runs from line 37 and the gap's first read comes in line 41, 6 lines to
  spare. *Measured* (CPU history in VICE's monitor).
- **With AGSP, 22 rows are visible, not 21**: row 21 begins at line 243 + fine and shows for fine 0 to 3, also with
  24 rows. A program that writes only 21 rows' edges shows stale cells there. *Seen* (`wander`, first version). With
  25 rows and fine 5 to 7, row 21 would begin at 248 to 250, where no row can begin: the idle byte shows until the border
  at 251; 24 rows hide that. *Derived* (bad lines only from 48 to 247).
- **A scrolling screen's start and its fine scrolling must change together, between two pictures.** `wander`
  wrote its edges from line 247 and then changed both: with a row and a column coming in, that took up to 233 lines
  and ended in line 168 to 222 of the next picture (PAL, NTSC, old NTSC). XSCROLL then changed in the middle of a
  picture whose start was still the old one, and the AGSP entry (line 34) got its new start a picture late: the
  screen jumped by 8 pixels, a flicker on its way. Fixed by writing each new character where the shown picture
  can't see it, before the change (left column, top and bottom rows) or after it (right column), and changing
  start, fine and XSCROLL at line 250. *Measured* (test `fx_wander`: 1024 rounds in 1024 pictures, the change done
  13 to 15 lines after 250, the screen right to the place; `docs/sdk/en/effects/agsp.md`).
- **38 columns hide 7 pixels on the left and 9 on the right** (pixels 31 to 334 instead of 24 to 343): column 0, at
  24 + XSCROLL, always shows 1 to 8 pixels, column 39 never shows. So a new column on the right can only be
  written once it is column 39. *Derived* (Bauer's VIC article, the X coordinates of CSEL; seen in `wander`).
- **What looks cheap in Rust can cost a frame's tenth**: a parabola in `u32` (`x * (512 − x) * 15`) took about
  1,000 cycles per call; `fx::agsp(start, fine)` at run time 957 because of `start / 40` and `% 40` (now a table
  of n / 5 for start / 8: 451). A row of 40 characters with colours, copied by a Rust loop, 3,300 cycles; a column
  of 22, stepping 40 and 64, 4,800. *Measured* (`fx_wander`'s `time`).
- **A drawing effect's budget is the time between two passes of the beam, measured with the screen on.** DYCP's
  routine took 11,200 cycles in the test (screen off) and 14,600 in the example; on NTSC only 215 lines lie between two
  bands. A test that runs the example's own loop on all three machines and asserts the end line (`fx_dycp`'s
  `schedule`) found what the cycle counts didn't: 1 and 15 late pictures of 160. *Measured* (ADR 0067).
- **Two buffers can make a drawing effect slower**: each one is redrawn every second picture, so what moves in it
  moves twice as far. For DYCP the clearing doubled. *Measured* (the first `dycp` example still needed two
  pictures per loop on NTSC).
- **The first measurement of a loop starts from whatever the last test left.** DYCP's "wave" timing showed the worst
  case 14,100 for every wave until the first picture was left out: it came from letters standing at 30. *Happened*.
- **A gentle wave is a fast one**: when a scroll text moves on by a column, every column's height jumps by a column's
  angle plus a picture's; 8 + 3 steps instead of 16 + 4 took the worst DYCP picture from 12,715 to 11,496 cycles.
  *Measured* (`fx_dycp`).
- **Index arithmetic in `u8` overflows in release builds too** (overflow checks are on): `8 * c as u8` for c ≥ 32,
  `c as u8 * 7` for c ≥ 37. Compute in `usize` and cast, or `wrapping_mul`. *Happened* four times in one day (the
  programs stopped with "attempt to multiply with overflow").
- **The assembler's alignment runs as code.** `.p2align` in a code section fills with `nop` ($EA): blocks of 61 bytes
  with `.p2align 6` before each ran 3 `nop`s, 6 cycles, in every line of `fx::open_sides`. Make an aligned block
  exactly as long as its alignment, or jump over the gap. *Happened*, seen in VICE's CPU history (`chis`).
- **Side borders in the screen's lines: FLD plus `dec`/`inc $d016`, and the timer read in every line.** With all 8
  sprites in a line the read comes in cycle 31 to 34, without sprites in 13 to 17 (PAL, NTSC, old NTSC): a slide of 36
  covers both with 6 and 8 cycles to spare. No table of sprite cycles needed (Compyx's DYSP has one). *Measured*
  (`fx_sides`, ADR 0068).
- **A slide of `lda #$a9` ... `bit $ea`, `nop` keeps the carry** (`cmp #` doesn't): the timer arithmetic `K - t`
  leaves it set, so a loop needs no `sec`. *Tested* (`fx::open_sides`).
- **A band of open side borders must not start in a row's second line**: the routine's first `$D011` write lands in
  cycle 17 of the line before the band, and would crunch it if that line were a bad one. *Derived* from the line
  crunch rule above (writes in cycles 0 to 11 of a bad line crunch it; the bad line's own cycles come after).
- **VICE's tracepoints take conditions and go on**: `trace b0a if A > $2d` prints the line, the cycle and the
  registers each time, for a whole picture in one run, where a breakpoint stops at the first. *Used* (`fx_sides`).
- **VICE's breakpoint condition `RL > $64 && RL < $c8` stopped at line 93**: whatever `RL` is there, it isn't
  the raster line as I assumed. Test schedules in the test program instead. *Happened*.
- **For a scroll text whose dots move, code per letter beats loops over its bytes.** A sine scroller (each dot column
  at its own height) drawn as runs with masks (`lda (font),y : and mask : ora (strip),y : sta (strip),y`, all 8 bytes
  per run) took 30,107 to 44,534 cycles a picture, more the steeper the wave; a routine per letter that sets only its
  dots (`lda (strip),y : ora #dot : sta (strip),y`, 13 cycles a dot, about 26 dots a capital) 20,250 to 26,268 for any
  smooth wave. *Measured* (`fx_sine`, ADR 0069).
- **The flat case is still worth its own path**: where all 8 dot columns of a letter stand at one height, copying the
  letter's 8 bytes (13 cycles a byte) is about 3 times faster than its dots one by one. Tables of the least and most
  height of each 8 wave indices make that test one compare. *Measured* (flat wave: 16,430 cycles, against 20,809 with
  runs).
- **Generating code is a job for assembly**: the letter generator in Rust took about 52,000 cycles a letter with iterators,
  24,000 with plain loops, and 2.7 KB of program; in assembly 20,000 (counting first, then writing) and about 180 bytes.
  *Measured* (`fx_sine`'s `new`).
- **Bits 6 and 7 of `$D016` are free for flags in a table of values written to it**: the VIC ignores them (they read
  as 1). The tech-tech marks a bad line with bit 6 and the line after its band with bit 7, so one `cpx #$40 : bcs`
  replaces copper's counters of lines left and lines to the next bad one: 22 cycles a line instead of 36. *Tested*
  (picture tests `fx_techtech`, `fx_techtech_end`: 0 wrong dots on three machines with the flags written).
- **Changing `$D018` in every line moves a character row by 8 dots a set**: the VIC reads a row's codes only in its
  bad line, but each line's dots from the set named at that moment. Written in cycle 10 (also in a bad line: the
  VIC stops reads from cycle 11, writes go through) it is in time for the line's first dots (cycle 15). *Tested*
  (same picture tests).
- **A longer setup needs a longer lead**: copper's 11 lines before a list were too few for the tech-tech's
  setup (about 300 cycles) on PAL when a bad line comes right before the band: its first line showed the old place,
  the second half the new. The line-counting check at the end didn't see it, because the per-line timer wait
  catches up; only the picture did. Now 13 lines, and the routine also counts it late if it reaches
  `c64_beam_wait` after the line two before the band has begun. *Tested* (`fx_techtech_end`, PAL).
- **A sprite in the bad line just before a direct entry's line can make it a line late**: `c64_beam_wait` waits
  through that bad line counting on exactly 43 cycles of the VIC. With sprite 5, 6 or 7 there, 27 of 40 pictures
  were late on PAL, none on NTSC; sprites 0 to 4 did no harm. *Measured* (`fx_techtech_band`).
- **Filling a table of a few dozen bytes each picture is worth 6502**: `TechTech::set` in Rust took about 100 cycles a
  line (4,855 for 48 lines), a loop over a lookup table in assembly 33 (1,928). *Measured* (`fx_techtech`).
- **`slice.contains(&byte)` pulls in core's word-at-a-time `memchr`**: `TechTech::new` (8 checks of 8 bytes) had
  2,063 bytes with it, 1,254 with a plain loop. *Measured* (`llvm-nm --size-sort`).
- **For the same work on every cell of the screen, write the code once instead of looping**: the plasma's
  generated `lda X+c,y : adc yv : sta target+c` is 11 cycles a cell with every address in the instruction; a loop
  with indexes and an indirect store counts 22. A full screen: 11,486 cycles, 8,877 bytes of code. *Measured*
  (`fx_plasma`).
- **An index register makes a per-row shift free**: `lda X+c,y` with Y = the row's shift slides each row along the
  table; with the table at a multiple of 256 no page is crossed while `c + Y < 256`. *Tested* (`fx_plasma`, model).
- **Leaving out `CLC` in a sum chain carries into the next sum**: in a plasma, a cell gets one more where the cell
  to its left passed 255. Fine for the eye; a test's model must carry it too (2,903 carries in 15 random
  pictures). *Tested*.
- **Reading `$D012` from Rust can miss a whole line**: a loop to find the picture's last line saw 261 on NTSC,
  whose line 262 lasts 65 cycles, while Rust looks about every 100. Set the raster compare to the line and look
  at the flag in `$D019` instead. *Happened* (`fx_plasma`).
- **CIA 2's timers measure only one thing at a time**: a measurement inside another restarts both timers, and the
  outer one gave "1 picture" for 50 rounds. *Happened* (`fx_plasma`).
- **Leave an example room on old NTSC**: its picture has 16,768 cycles. The plasma example's loop was 16,487 with a
  second wave in the rows, 281 to spare once the Rust code had moved a little; 15,455 without it. *Measured*.
- **A texture position in a 4.4 byte wraps exactly with a 16-texel texture**: the high nibble is the texel, and
  the byte's own wrap at 256 is the tiling, no compare. The index `(v & $F0) | NIB[u]` (NIB: x >> 4) costs 8
  cycles. *Tested* (`fx_roto`, model and exact texels at 0 and 90 degrees).
- **`sta base+c,y` with Y = 40 × (row mod 6) lets one routine write 6 rows**: `sta abs,y` takes 5 cycles against 4,
  so 1 cycle a cell buys a sixth of the code (a full rotozoomer screen 6,214 bytes instead of 23,000).
  *Measured* (`fx_roto`: 33 cycles a cell, as counted).
- **Products you already have don't need a multiplication**: the rotozoomer's way from the middle cell to the
  corner is `hc × step`, and the table of the columns' steps holds it. With high bytes only, off by 2/16 of a
  texel. The setup fell from 2,869 cycles (16-bit products in Rust) to 1,846 (four products in assembly) to
  about 1,050. *Measured* (`fx_roto`'s `time`).
- **8 × 8 multiplication by shifting into the result** (`lsr` the multiplier, `adc`, `ror a`, `ror` the low
  byte, 8 times) takes about 140 cycles, against 39 a bit for a 16 × 8 loop. *Counted*.
- **The raster line has 9 bits in two registers: read the low byte, `$D011`, the low byte again**, and take them only
  if both low bytes agree. Read once each, the step from line 255 to 256 can give bit 8 of the old line with the low
  byte of the new one: line 0, a frame that never ended. *Happened* (`loader_demo`'s `frames`: 50 frames counted
  wrong until the read was fixed).
- **The colours' brightness** (Pepto, levels of 32, all VIC revisions after the first): black 0; blue, brown 8; red,
  dark grey 10; purple, orange 12; grey, light blue 15; green, light red 16; light grey, cyan 20; yellow, light
  green 24; white 32. The first VIC had four levels: red, blue, brown, dark grey 8; purple, green, orange, light red,
  grey, light blue 16; cyan, yellow, light green, light grey 24; white 32. Fades to black: `demo::darker`. *Read*
  (https://www.pepto.de/projects/colorvic/).

## SID

- **The envelope bug is the normal case, not an exception**: the envelope's rate counter compares for "equal". Set to a shorter time
  than it has already counted, it goes once around, up to 33 ms, before anything is heard. With AD and SR at 0 and GATE off for two
  60ths of a second before each note, none is late; without it 97 of 120 were. *Tested* with ENV3 (`sound_background`).
- **Nobody needs a raster interrupt for music**: CIA 1's timer A runs at 60 Hz in every program, on PAL and NTSC, for the KERNAL's
  keyboard. A player in front of the KERNAL's handler, after the `cli`, delays no raster interrupt, however long it takes.
  *Tested*: the same line with and without music.
- **Share a queue with a player by reserving**: block interrupts only to count a slot, fill it afterwards, and write a "full" byte
  last. Copying 14 bytes with interrupts blocked made raster interrupts up to 3 lines late. *Measured*.
- **A table per property, the voice in X**: the player in Rust (structures, 16-bit pointers) took 3,300 cycles per tick, the same one in
  assembly 560, with 4 KB less. Write it in Rust first, with tests; then the assembly was right at once. *Measured*.
- **One timer can serve two speeds**: timer A runs at the tune's speed (50 per second, or 4 times as often), and a sum of its
  cycles says when the KERNAL's next 60th of a second is over. The KERNAL's clock stays right. *Tested* (`machine_sidtune`).
- **What timer A counts from can't be read**, only where it is: stop it, set LOAD, read. Needed for tunes that set it
  themselves. *Tested*.
- **"Not 0" isn't "busy".** The player's voices rest for 2 ticks after a stop; a tune that began in that time was taken for an
  effect: its notes hung after `stop_tune`, and its first 50 ms were silent. Only NTSC showed it, where 3 frames are shorter. A longer wait
  in the test would have hidden it. *Tested* (`stops_at_once`).
- **BASIC's SQR isn't exact**: SQR(9) isn't 3. Compare with what the same calculation gives without your code. *Tested*.
- **A tune at `$A000` needs BASIC's ROM out while it plays**, whatever the program has switched in. *Tested*
  (`sound_sidtune_basic`).
- **The envelope falls in six straight pieces, not along a curve**: going down, each step of the counter takes 1 rate
  period above level 93, then 2 above 54, 4 above 26, 8 above 14, 16 above 6 and 30 below (reSID's `envelope.cc`, from
  measurements on the chip). A data sheet's decay or release time is the whole way from 255 to 0. Attack 1, decay 1,
  sustain 0 take 32,352 cycles: the sum of reSID's own periods. Its comment says "756*32" for the same; the steps add
  up to 1,011 periods, not 756. Count it yourself. *Counted* (`docs/sdk/assets/tools.test.js`, ADR 0080 addendum 2).
- **Logging takes time in which music goes on**: 56 values of `expect_sid_writes` take 26 frames. A comparison of "now" looked at
  the wrong moments and missed an error. Announce later moments. *Measured*.

## CIA

- **A timer never shows 0.** Started with N it has a period of N + 1 cycles and
  shows N for two cycles. One of the two is ambiguous for cycle-exact code.
  *Tested* (ADR 0041: one start in 63 was a cycle early).
- **Reading `$DC0D`/`$DD0D` acknowledges everything** in it. Read once, keep the
  value. *Known*.
- **An NMI whose source isn't acknowledged blocks all later ones.** With I/O
  switched out, the handler has to switch it in first. *Tested* (`mem_alloc`).
- **A key can be pressed by the program itself**: switch CIA 1's port B line to an output at 0 (`$DC03`, `$DC01`),
  and a keyboard read sees the key down in every column. Space is line 4, as joystick 1's fire button. *Tested*
  (`loader_demo`'s `space_key`).
- **Two-byte counters that interrupts change: read high, low, high again** and repeat if the high bytes differ.
  No `sei`, so a loop that asks again and again delays no raster entry. *Tested* (`irq::frames`, `sound::music_time`).

## KERNAL and BASIC ROM

- **Many KERNAL routines end with CLI.** Save the interrupt flag around calls. *Tested*
  (`kernal_raw`).
- **IOINIT writes `$E7` to `$01`**: BASIC's ROM appears over `$A000`–`$BFFF`, where a program can
  be. Call it from low memory and switch back. *Tested* (`kernal_raw`).
- **RAMTAS clears `$02`–`$101` and `$0200`–`$03FF`**: the vectors and the keyboard's (`$028F`) are
  gone until RESTOR and CINT; so is anything of yours in BASIC's input buffer. *Tested*.
- **LOAD overwrites the secondary address.** Without a new SETLFS the next LOAD goes to the
  file's own address, over your program. *Tested* (`kernal_disk`).
- **READST only collects bits**; OPEN, LOAD and SAVE clear them. Look at single bits (`& 0x83`
  for errors), don't compare with 0. *Tested*.
- **A key repeats only when the KERNAL's buffer is empty.** *Tested* (`kernal_keyboard`).
- **CHRIN from the screen** gives the rest of the row with its spaces, RETURN instead of the
  last column. *Tested* (`kernal_raw`).
- **OPEN for RS-232 returns carry and `$F0`**, which isn't an error, and takes 512 bytes below
  MEMTOP. From the ROM source.
- **`$02A6` ≠ 0 means PAL.** *Tested*. `$BA` is the last device used: the drive a program came from.
- **BASIC's arithmetic uses `$12`, `$22`–`$2A` and `$4E`–`$72`** (FIN also `$73`–`$8A`). The `$2A` is easy
  to miss: FDIV writes one byte behind its result (`sta reslo,x` with x = 1). Errors jump through
  `$0300`. *Tested* with a pattern in the whole zero page (`kernal_float`).

## Serial bus and 1541

- **The KERNAL blocks interrupts for up to 1.5 seconds** while it waits for the drive; half of all
  raster interrupts don't happen. *Tested* (`kernal_disk_ram`). The first measurement, by raster
  line, said 12 ms: the line counter wraps.
- **An NMI during a transfer hangs the C64.** The drive sends bits without a handshake; some get
  lost while the handler runs. *Tested* (a handler every 5,003 cycles: never came back).
- **CIA 1 timer B and `$DC0D` belong to the bus routines**: a timer B of yours stops. *Tested*.
- **`LOAD` of a file that isn't there can hang the C64 for good.** After `TALK` and the secondary address, the KERNAL's
  `TKSA` waits for the drive to pull the clock line (`$EDD6`, no time limit). A 1541 without such a channel pulls it only
  for about 60 cycles (`atns20`: `clklow`, `talk` finds no channel, `jmp ilerr` lets go of everything). The KERNAL looks
  every 27 cycles, two reads 4 cycles apart that must agree. If a bad line holds the processor (43 cycles) in that moment,
  its next two reads straddle the end of the pulse, and it waits forever. *Seen* in VICE (`kernal_disk`, `--small` build,
  seed 1; trace: the polls 27 cycles apart, once 70, then the drive's `ilerr`), 1 of 48 seeds. Bad lines are real, so a
  real C64 should do the same; not checked on one.
  - Ours: `File::open` and `file::load` ask the command channel after `OPEN` and never `TALK` to a channel that isn't
    there. `raw::load` (the KERNAL's own) warns; with the screen off since the last picture there are no bad lines
    (`kernal_disk` does that for its missing file). `CHKIN` of a file whose `OPEN` failed should be the same case (*read*
    in the ROM, not tried).
  - How: VICE's remote monitor on a hanging run (`-remotemonitor`, then `r`, `chis`, `dev 8:`, `r`), then `trace exec` of
    `$EDBE`, `$EDD3`, `$EEA9`, `$EDDB` and the drive's `$E8F1`-`$E8FA`, with `-limitcycles` just past the hang. The drive's
    times in a trace are only approximate (it runs in batches); the C64's are exact.
- **Is a drive there?** With several drives, all of them acknowledge what is sent under ATN, so
  `$90` says nothing, and TKSA waits forever for an absent one. After LISTEN + SECOND, wait 2 ms
  and read `$DD00` bit 7: low = the addressed drive is there. *Tested* (`kernal_disk_errors`).
- **Never scratch a file that was left unfinished** (`*` in the directory) after "disk full": its
  last block was never written, and the drive follows the old link in it into other files, or
  says 67. VALIDATE ("v") removes it safely. *Tested*; seen in the disk image.
- **A block holds 254 bytes, and the drive takes the next one as soon as one is full**: a file that
  fits exactly needs one more. *Tested* (1,267 bytes fit in 5 blocks, 1,268 don't).
- **A file with one byte reads back as four** (X, 0, 2, X): the 1541 forgets the "last byte" mark
  when it opens the file. An empty file gets a RETURN. *Tested*, and in `opnrch`, `clswrt`.
- **Closing channel 15 closes all files in the drive.** Use TALK/LISTEN with `$6F`. *Known*.
- **Open files can't be scratched**: the drive skips them without an error (0 files). *Tested*.
- **A directory with a name (`$:NAME`) is short** and still ends with the free blocks. *Tested*.
- **Read the drive's message up to its RETURN**, or the next one gets only the rest. *Tested*.
- A 1541 with the KERNAL's routines: 410 bytes per second. *Tested*.
- **The bug of relative files, and its cause** (1541; `iec_records_open`, `iec_records_many`). *Tested*, and read in
  `record.s`, `rel1.s`, `rel4.s` of the DOS. The drive keeps two blocks of the file in memory and believes that the
  second one follows the first. When it leaves a **changed** block B for B+1 (`nrbuf`), it doesn't read ahead, and the
  second buffer still holds B. Writing a record that reaches the end of its block is enough, because the drive moves
  on to the next record by itself. Then:
  - `P` to a record in B+2 only switches buffers (`posbuf` looks at the link, not at what is in the buffer):
    reading gives what stands at that place in B, writing **destroys** it.
  - `P` to a record that goes from B+1 to B+2 finds the data, but looks for its last byte in B: the record comes
    too short.

  The usual advice, "send `P` twice", cures only the first. What cures both: before the next `P`, one to the
  record that was just written. Its block isn't active any more, so both are loaded again. It is needed only if
  something was written and the record reaches the end of its block: `((n-1)*size) % 254 + size >= 254`.
- **With records of 254 bytes, the cure is cheaper**: each is a block of its own, so the second error can't happen, and `P`
  to the new record twice is enough. After that, the two neighbours still are dangerous: the drive loads nothing for them, so the next `P` needs it
  again. 1.45 instead of 1.88 s per written block. *Tested* (`iec_records_blocks`, with 5 of 8 steps to a near record).
- **A 1541 can read a block again before it has written it.** At the end of a block `nrbuf` (`rel1.s`) starts the job to write
  it and doesn't wait. If `P` then goes to the same block, `strdbl` adds a job to read it, into the other buffer. The disk
  controller (`wsect` in `lcc.seek.s`) takes a read if its sector comes within the next 5, but a write only if it is 9 to
  11 sectors away. So sometimes the **old** block comes, mostly for the last block of a track: the head is on the next one
  already, for the block loaded in advance. With small records, changing a neighbour then writes the old block back, and
  the change before is **lost for good**. *Tested*: `iec_records_again` (without the cure, cards 18 and 39 of 45 are old)
  and `iec_records_pairs` (36 and 78 of 84 are lost). In another order, 30 of 48 were old. The cure: see the next one.
- **A 1541 can lose a block because of decimal mode.** To make its message ("00, OK,00,00"), the DOS switches to decimal
  mode (`hexdec` in `erproc.s`: `SED`), twice for each command and after each message that was read. It lets interrupts come
  meanwhile, and its disk controller, which runs in the interrupt, has no `CLD`. So it calculates wrong, too: for a job in
  buffer 2, `4 + 6` gives `$10` instead of `$0A` (`setjb` in `lcc.cntrl.s`). There it reads track 0, drives the head against
  the stop, comes back a track wrong, doesn't find the header and ends the job with error 2. **Nobody looks at that** if it
  was the job that `nrbuf` started, so the block is never written, and the status says OK. *Seen* in VICE's log of the
  drive (`trace store 8:$0000 $0004`, flag D in the controller's interrupt), in 1 of 2,850 turns of the controller.
  - Which drives: 1540, 1541 (ROM 901229-05) and 1570. The 1541-II, 1571 and 1581 have Commodore's cure, "patch 67" of
    May 1986: `PHP`, `SEI` before the `SED`. *Read* in all six ROMs.
  - **Asking the drive makes it worse**: each question is a command. My first cure for the error above asked until the job was
    done and took "bit 7 is clear" for success: 8 of 400 runs of `iec_records_blocks` failed with it.
  - The cure, in `Records::write`: at the end of a block, **let the drive wait for itself**. Its DOS has all that is needed in
    `WATJOB` (`$D599`: waits, repeats the job with the data that is still in the buffer, moves the head back, or makes an
    error message), it only doesn't call it here. 26 bytes of 6502 code do, for each buffer of an open file (`$A7`) whose last
    job was to write (`$025B`). `WATJOB` is at the same place in the ROMs of the 1540, 1541, 1541-II, 1570 and 1571, not in the
    1581's. It costs 1.6 to 3 % of the time with cards, and 6 to 9 % for adding records to a database. *Measured*.
  - **`M-E` can bring its program along**: a command lies at `$0200` in the drive, so code behind `M-E`, `$05`, `$02` runs at
    `$0205`. Up to 36 bytes, without a buffer, and the next message says how it went. *Tested*.
  - What I had before that: questions with `M-R`, and the job written again with `M-W` after an error and 2 to 3 seconds of
    quiet. It worked too, but took 7 % more time and 1.2 KB more, which was too much for the biggest programs.
  - *Tested*: `iec_records_decimal`, with a copy of the ROM that makes the mistake about 100 times as often: 6 of 30 blocks lost
    without a cure, 12 with my first one, none now.
  - Normal files don't lose a block that way: their next block waits for the job and repeats it (`watjob`, `recov`). *Read*.
    **But until then, the buffer is locked**, and that hits a card index open beside them (next entry).
- **A card index beside another file can get "70, no channel" from a job that went wrong.** A 1541 has four buffers for
  files; a relative file takes three, a normal file the fourth, and they lend each other their second one (`stlbuf` in
  `tst3.s`). Since ROM 901229-05 (`ptch54`), the drive no longer lends a buffer whose last job ended with an error, and
  then has none for the relative file: `dblbuf` ends with error 70. When the other file's block is still being written
  while the drive answers us, decimal mode (entry above) makes exactly such errors: the write's verify (`$A0`, made by
  the controller itself in `lcc.wrt.s`) doesn't find its header, error 2. **The 70 can even be lost**: the cure for the
  bug of relative files sends two `P` commands, and only the message of the second is read. *Happened*: rust-mos-sync's
  author saw `iec_records_many` fail in 7 of 48 code placements (every function at the same address, only data moved:
  timing); VICE's log of the drive (`trace store 8:$0000 $0004`, `trace exec 8:cf76`, `trace store 8:02d5 02d6` for the
  messages) showed: `LOG`'s block written from buffer 2 at cycle 107.65 M, its verify running while our `P 42` was
  answered, error 2 at 108.96 M, error 70 at 109.84 M, then `P 19`'s "00", then 70 for writing card 19.
  - The cure, in `Records::go_to`: while another file is open in the drive, it lets the drive finish or repeat every
    block that is being written (the same 26 bytes of `M-E` as above) before each card. *Tested*:
    `iec_records_decimal_other` (the ROM with 100 times the mistake, and a file written beside): without it, "70" at
    step 77; with it, passes. And their sweep, today's code: 2 of 48 placements of data fail without it, none with it.
    Costs: 753 → 823 ms per read and 1033 → 1101 ms per write in `iec_records_many`, on average (*measured*; half of
    its steps have another file open). Cheaper would be to cure only after a 70, but the 70 of the first `P` is lost.
  - The 70 the other way round, for the normal file, is still possible if one of the card index's own reads went wrong
    and that file's block fills before the next card: `File::write` would report it. Not seen.
- **A test with a drive or another chip always sees the same timing**: the emulator starts the same way each time. Random
  pauses between the steps, and many different runs, find what one run can't: 18 errors in 18,000 steps. *Happened* with
  the errors above; the random test without pauses had missed them. The easiest way: the same program with other
  values of `-seed`, which changes VICE's delay before a program starts (`C64RS_SEED=<n> cargo xtask test qemu --only
  c64rs-<name>`). Two more ways, tried on `iec_records_many` (2026-12-18): move all code with NOPs in `.init.999` (the
  start-up pieces run straight through, then `.text` begins; a `#[used] #[unsafe(link_section = ".init.999")]` static
  of 0xEA bytes, since the target has no inline assembly), and a loop of N rounds in a function between two drive
  commands. Over seeds the C64's times in ms barely change (7 different logs of 24); the loop moves them most.
- **A test for an error has to fail without the cure.** Five tests for the error above didn't, although each seemed to aim
  at it. Only a list of all 18 cases showed what they have in common (15 of them: the last block of a track). *Happened*.
- **A program that is too big doesn't always say so.** The linker only knows that it ends below `$CC00`. Two databases of 47 KB
  then overwrote their own variables with the stack, and said "drives have the numbers 8 to 30". Nonsense errors in a big program:
  look at `__heap_start` first. *Happened*. Since ADR 0059 `cargo c64 build` adds up the frames along the deepest way and warns
  (see "rust-mos and llvm-mos").
- **60 good runs don't prove a cure** for something that happens once in 50. *Happened*: I had already reported the first cure
  as complete. For rare errors, find out what happens in a failed run, and make it happen more often.
- **Opening a relative file without saying its type works** (`OPEN 2,8,2,"NAME"`): the drive takes the size from the
  directory. To find out what a file is, ask for another type: `"NAME,S,R"` gives error 64. *Tested*: the simulated
  drive of `c64-data`'s PC tests said 64 for both, and so every second opening failed only on a 1541.
- **A 1541 needs half a second for each new block** of a relative file, however many are made at once. *Tested* (36
  blocks 18.4 s).
- **After `UJ` a drive disturbs the bus** while it starts: wait 3 seconds before you talk to another one, or to it.
  `OPEN` or a status request at once hangs. *Tested* (`data_power`).
- **A relative file must not grow while another file is open in the drive.** A 1541 has four buffers, the file
  needs three, and growing needs more: errors 51 and 66, or written records that were empty. *Tested* (random
  tests; without the other file, or without growing, all was right). Reading and writing records that exist is fine beside a
  file that is read or written.
- **Opening a relative file when buffers are short can hang the drive later**, at the next directory. *Tested* (a
  second one, then `#`, then `$`). Open it before anything else.
- **The record size goes as a character behind `,L,`**: 42 (`*`), 58 (`:`) and 63 (`?`) are taken for a part of
  the name. *Tested* with 27 sizes. Opening with another size than the file's gives error 50. The drive ends the file
  behind the last whole record in its last block.
- **`M-R` sends a RETURN behind the bytes**: read on until EOI, or the drive's next message is empty. It counts only
  within a page. *Tested* (`iec_memory`).
- **READST only collects**: bit 6 ("last byte") of the message before is still set when the next file sends its
  first byte. Clear `$90` before TALK, or a loop until EOI ends after one byte. *Tested*.
- **`UI` resets a 1541** and closes its files; many programs send it to find out what a drive is. `M-R` of `$E5C4`
  ("1541", "1570", "1571", "V170" for the 1540) and `$A6E7` ("1581"), without bit 7, tells it without side effects.
  *Tested* with the ROMs of six drives. An SD2IEC answers that like a 1541, so ask it first: `X?` makes it tell its
  version, for the others it is a syntax error. From its source, *not tested*.
- **A 1540 works with a C64 only while the screen is off**: its bits are too short for the VIC's bad lines, and the
  bus hangs. *Tested* (`iec_kind_old`).
- Records of 37 bytes on a 1541: 0.8 s at random places, 0.13 to 0.16 s each in order, writing 0.9 to 1.0 s; making
  150 of them 14 s. *Tested*.
- **The DOS needs 50 to 60 ms to read a block through its job queue** (job `$80` until the result), even when the
  sector is under the head: the controller looks at the queue every 15 ms (VIA 2 timer interrupt), waits for the header
  and the data, decodes 325 GCR bytes and checks the sum. With the usual interleave 10 (95 ms in zone 1, 105 ms in
  zone 2) a fast loader that reads with the DOS has about 35 ms left per block to send it, or the next block of the file
  has passed and it waits a turn. Setting VIA 2's timer to run out right after the job changed nothing. *Measured*
  (S8c, ADR 0061: 128 bytes sent per block caught every next block, 190 only in zone 2, 254 none).
- **An ATN during a drive's reset hangs the bus for good.** On reset the 1541 pulls DATA at once (`patch5`); the idle
  loop lets it go only after the ATN interrupt is on. That interrupt reacts to an edge, and init clears it: an ATN
  that came in between is never seen, and the hardware (ATN against ATNA, the XOR) keeps DATA pulled. Before you talk
  to a drive that was just reset (`UJ`, a jump through `$FFFC`), wait until it releases DATA. *Happened* (S8c: the
  loader's `drop` asked "is a drive there?" at once and hung).
- **The C64 can switch CLK and DATA with `$DD02` alone**: leave the latch bits 4 and 5 of `$DD00` at 0, and a direction
  bit of 1 (output) pulls the line, 0 releases it (VICE `ciacore.c`: the pin is `PRA | ~DDRA`). Then `$DD00` is free
  for an interrupt that switches the VIC bank, as long as it writes 0 into bits 3 to 5 where they are inputs. The
  KERNAL sets `$DD02 = $3F`. *Tested* (`loader_load`, `with_interrupts`).
- **Drive code inside a C64 program**: assemble it with the C64 program's addresses, and write every absolute address
  of it as `label - start + $0500` (where it runs); branches are relative and need nothing. Numeric local labels can't
  be used in such expressions: name them. *Tested* (`c64-loader/asm/drive.s`).

## 6502 and timing

- **A raster interrupt starts up to 7 cycles late** (the interrupted
  instruction), and later if other code blocks interrupts. *Tested*: ordinary
  entries vary by 5 to 25 cycles in `irq_stable`.
- **A taken branch across a page costs a cycle more.** Put timed loops and clock
  slides inside one page with `.p2align`, and look at the disassembly.
  *Known*. **Not only loops**: in `fli.s` a single `beq` after `c64_beam_wait` ("3 cycles") crossed a page in some
  programs, because where a routine lies depends on the size of the Rust code before it. Then `sta $d018` reached
  cycle 11 with a read, the VIC took the bus for line 51's bad line, and line 52's block wrote `$d011` in cycle 14
  instead of 13: no FLI in line 52 (`fx_afli`'s picture, 2026-12-18, after a compiler update moved the code). The
  cure without bytes: let the timed way go through the branch **not taken** (2 cycles, wherever it lies), the rare
  way jumps. Between a point that synchronizes (the beam wait, a bad line, a slide on the stable timer) and a write
  that must come in one cycle, no taken branch may count, unless its section is aligned. Checked for all of
  `c64-fx` and `c64-irq` on that day: the others have windows (polls) or synchronize again (`sides.s`'s slides).
  *Measured* (VICE trace: `sta $d018` writes in cycle 10, line 52's `$d011` in 13).
- **A poll loop of L cycles sees an event 0 to L − 1 cycles late.** L samples whose
  distance, modulo L, is constant and shares no factor with L see every case
  once. L = 7 is a prime, so nearly every distance works. *Tested* (ADR 0041).
- **`jmp ($xxFF)` takes the high byte from `$xx00`**, not from the next page. Put vectors
  at even addresses (`.p2align 1`). It shows only when the program happens to have the
  wrong size: ours passed every test, then hung after an unrelated change. *Tested*
  (ADR 0042, `irq_raster`). A section's alignment is 1 unless said otherwise, so every vector in `.bss` needs its
  own `.p2align 1`: `c64_sound_play` (behind a 1-byte variable) and `c64_sound_init` had none, found when rereading
  `lines.s`'s new `jmp (vector)` (2026-12-16). Grep for `jmp *(` after writing one.
- **Dividing:** with a divisor below 256 the remainder fits into A (25 to 32 cycles per
  bit); with a larger one the quotient has only 8 bits, so 8 steps are enough. Check
  "dividend smaller than divisor" first, it is frequent. After `rol`, a set carry means
  the remainder is larger than any divisor: subtract without comparing. *Tested*
  (`sys_div`).
- **One raster interrupt of `c64-irq` costs about 420 cycles plus its handler** (280 until the
  handler starts, 140 after it: ADR 0040). With 8 sprites on those lines the processor gets
  only about 44 of 63 cycles, so that is 10 to 12 lines: keep them 16 lines apart or more.
  *Tested* (`demo` template: 14 lines apart, half of the colour changes came late or never).
- **Set first, prepare afterwards.** An interrupt handler writes the value that is ready, then
  works out the next one. With `Raster::stable` the write lands before the visible part of
  the line. *Tested* (`demo` template, measured pixel by pixel).
- **Reset a counter for interrupts in the last interrupt of the picture**, not in the main
  program: when that misses a frame, the counter runs on. *Tested* (the demo stopped with
  "attempt to add with overflow").
- **The KERNAL's interrupt right before a raster interrupt delays it by about 90 cycles**, even though
  it allows interrupts again at once. Which machine shows it is luck (the oldest NTSC one did). Close
  entries are therefore handled in one go. *Tested* (`machine_copper_lines`).
- **No multiplication in handlers or waiting loops**: `14 * n` in a loop condition made a
  handler several lines late. Add instead. *Tested*.
- **The KERNAL's interrupt entry takes 29 cycles** (`$FF48` to `jmp ($0314)`),
  after the CPU's 7. Counted from the ROM source.
- **`dey` / `sta (zp),y` / `bne`**: a store leaves the flags alone, so the branch still sees `dey`.
  11 cycles per byte to fill memory, 8.75 with four stores per loop. *Tested* (`sys_mem`).
- **Multiplying without `clc`**: keep the factor minus 1. `bcc` skips the addition, so the carry is
  always set when `adc` runs and adds the missing 1. The factor must not be 0. *Tested* (`sys_mul`).
- **Moving overlapping memory**: upwards is right unless `to - from`, as a `u16`, is smaller than the
  length; one comparison covers all cases. *Tested* (`sys_mem`).
- **An interrupt in the middle of a raster effect needs a short way in.** Through the whole table of `c64-irq` a raster
  interrupt starts its routine about 180 cycles after its line, 3 to 6 lines late with sprites; `c64_irq_again` (same entry,
  next line, no table) takes about 70. Add 100 for a KERNAL timer interrupt that comes first: ask for the interrupt 5 lines
  before, then wait in a loop. *Measured* (`fx_mux`, ADR 0063).
- **Measuring cycles with the screen on but without bad lines**: switch the screen on after line 48 (`DEN` in
  `$D011`); the VIC makes bad lines only if it was on in line 48, so the rest of that picture has none. *Tested*
  (`fx_mux`'s `cost`: the plan with bad lines in it, no VIC cycles counted).
- **No table that a scroller makes stale**: a 256-byte bad-line table rebuilt on a YSCROLL change cost 9,250 cycles,
  a whole picture in a vertical scroller. From line L the next bad line is L + ((YSCROLL − L) & 7), if it lies in
  48 to 247: 26 cycles when needed. *Measured* (`fx_mux`).
- **Zero cycles for an optional path in an interrupt entry**: patch a `jmp` over the first bytes and put the
  constants back afterwards, instead of a flag that every interrupt checks (6 cycles moved five example pictures).
  The opcode itself (`$4C`) serves as the flag. *Tested* (`c64_irq_again`, ADR 0063).
- **A test program right at its memory's end breaks from a few bytes in a library**: `shop` was 2 bytes over and
  panicked at start (a link-time limit compared in `main`: `ldx #$CC / cpx #$CC`, then the low byte). Find it with
  `break` at the panic and `chis`. *Happened* (S8e).
- **`start_stable_timer` with a table running holds its interrupts for about 5 pictures**: an entry for line 160
  then runs at line 31 of a later picture. Call it before `set_rasters`. *Tested* (`fx_mux`).
- **A safety rule for timing needs a test that breaks it**: one line less in the multiplexer's model gave 34 to 58 late writes,
  so the counter really sees them. Keep the test that would fail. *Tested* (ADR 0063).
- **A timing control must keep the code's size**: replacing `bit $ea` by `nop` (or adding one) moved every block by a byte, the
  routine that patches the blocks at fixed offsets wrote into the wrong bytes, and both controls "failed" with garbage. Use
  `cmp #imm` (2 cycles, 2 bytes) for one cycle less and `nop / nop` (4 cycles, 2 bytes) for one more. *Happened* (`fx_fli`).
- **Measure what an interrupt routine costs before calling it cheap**: the FLI setup's comment said 6,000 cycles; the CPU
  history showed 81 per block, 196 blocks, 15,900 cycles, about 250 lines. *Measured* (ADR 0064).

- **A taken branch to another page costs a cycle, and the linker decides where code lands.** After unrelated code moved,
  `clear` took 11,833 cycles instead of 11,578 (its loop's `bne` across a page, 256 times) and a straight line 2,755
  instead of 2,636. Small loops whose speed matters get a section of their own with `.p2align` (5 or 6), so they stay in
  one page. *Measured* (`fx_lines`, ADR 0073).
- **Multiply with a table of squares**: `a × b = f(a + b) − f(a − b)`, `f(x) = x² / 4`, exact because both squares
  leave the same remainder; with the operand's low byte as the table address's low byte, `lda sq+a,x` adds `a + b` for
  free. Signed: the high byte loses b if a < 0 and a if b < 0. 61 to 69 cycles. For values with 127 = 1 use
  `g(x) = round(x² / 508)`: `a × b / 127` in one byte, within 1. *Tested*: all 65,536 products (`fx_vectors`).
- **Products with the factor written into the code** (Codebase64, `base:3d_rotation`): for many points times the same
  9 entries of a turn, write `127 + m` and `127 - m` into the low bytes of two lookups once per call
  (`lda g+127+m,x : sec : sbc g+127-m,x`, X = the coordinate + 128), and a product is 10 cycles; x in X and y in Y
  give two products a row without moving anything. 281 cycles a projected point instead of 764 with exact 16-bit
  products. A perspective factor of 0 to 127 (64 = 1) keeps `(q + f)² / 256` within a byte. *Measured* (`fx_vectors`).
- **Coordinates with 128 added work as indexes**, and sums of bytes may wrap: only the final place must fit (a place
  on a canvas of 256 is right modulo 256). *Tested*: places off the canvas wrap round, the test compares modulo 256.
- **Values with 127 standing for 1: divide products by 127, not 128.** By 128 and rounded down, a turn's rows came out 3 %
  short and `turn(0, 0, 0)` gave 126 instead of 127. *Measured* (`fx_vectors`).

## rust-mos and llvm-mos

- **`core::sync::atomic::compiler_fence` doesn't compile**: "rustc-LLVM ERROR: unable to legalize instruction: G_FENCE
  7, 0". So nothing keeps the compiler from moving ordinary accesses to a `static` out of a block with IRQs off
  (`mem::without_irqs`); only volatile ones stay (`ZeroPage`, `read_volatile`). *Tried* with 1.87 and again with
  1.100.1-mos.5 (2026-12-20, a project of `cargo c64 new` with one fence).

- **`i16` arithmetic in a loop with more than about ten live bytes goes to the soft stack and is slow**: a circle's loop
  took 2700 cycles per step, with `u8` in a function of its own half of the whole time. Look at the type of each
  variable before you think about assembly. *Measured* (ADR 0050).
- **An address that counts on past `$FFFF` wraps to `$0000`, and with overflow checks a subtraction then stops the
  program before the check that would explain it.** Memory under the KERNAL ends at `$FFFA`: `fx::SineScroller`'s
  `letter.at - self.end` overflowed when a letter's code ran past `$FFFF`, so the user saw "attempt to subtract with
  overflow" instead of "the work area is too small". Compare addresses before subtracting (`a >= b && a - b <= free`), or
  use `wrapping_sub` and check the order. Every area that may reach `$FFFF` needs this. *Happened* (the ClockCycleIDE
  session, 43 different letters; test `fx_sine_full_fail`, which also failed without the fix). The same in
  `SineScroller::free`: `area.start + area.len` is `$10000` for an area that ends at `$FFFF`, and `u16` stops there; it
  uses `Region::end()` (a `u32`) now, as `Plasma::free` did. *Found* by reading (D4b review of the docs).
- **Every count that comes from outside overflows a `u16` or `u8` somewhere, and overflow checks make that a stop.** The
  review of the docs found six: `SidTune::play_song(256)` (`256 as u8 - 1`), a `choice` holding 255 (`now + 1`), an
  import of 70,000 lines, `reserve(65535)` (three sums, one of them found only by the test of the other two),
  `Float::to_i32` refusing `i32::MIN`, Delete at the corner of a scrolled line (`at - 1`). Test the edge itself (255,
  256, 65,535, the first and last place), not a value near it. *Happened* (D4b, each with a test now).
- **A time measured with a CIA timer includes the interrupts that came meanwhile**: `Float` addition logged 3,605 to
  4,348 cycles with VICE seeds 1 to 4, multiplication 5,714 to 6,542; a reader took the difference for a regression.
  Give the least of several runs (`C64RS_SEED`) as the cost, or block interrupts while measuring. *Measured*
  (`kernal_float`).
- **A CIA timer read as 16 bits wraps at 65,536 cycles**: a measured 39,000 were 104,000. Chain timer A and B for anything longer
  than three pictures. *Happened* (S6b).
- **llvm-mos assembles addressing modes the 6502 doesn't have**: `sty abs,x` became `$8B`, an illegal opcode, without a
  word; the program crashed. Every `build.rs` of `c64-rs` now disassembles its object and stops at `<unknown>`
  (`check_opcodes`). *Happened* (`fx_mux`, found with `watch store` in VICE's monitor).
- **`.byte mos16lo(sym)` in data is wrong; `.byte sym@mos16lo` is right.** In an instruction it is the other way round:
  `lda #mos16lo(sym)`; `#sym@mos16lo` fails at link with "IMM8 out of range". *Happened* (`fx_mux`).
  *Happened again* (`lines.s`): `.byte <(sym)` and `.byte mos16lo(sym)` both end at link with "R_MOS_ADDR8 out of range";
  `<` and `>` are not low and high byte here. Read this list before writing tables of addresses.
- **In `.irp`, `\n+1` is text, not a number.** For the next block's label use a macro with two parameters
  (`BLOCK 0, 1`). *Happened*.
- **No interrupt calling convention, no inline assembly.** 6502 code lives in `.s`
  files; interrupt entries are assembly that saves A, X, Y and `__rc2`–`__rc19`
  and switches the soft stack (ADR 0040). *Tested* (`irq_stress`).
- **Static stack frames must be off** (`-C target-feature=-static-stack`), else a
  function used by both the program and a handler overwrites its own variables.
  Even `memcpy` did. *Tested*.
- **C calling convention**: 8-bit argument and result in A, next in X; 16-bit in A
  (low) and X (high); pointers in `__rc2/3`, `__rc4/5`. A function may change
  `__rc2`–`__rc19`; it must leave `__rc20`–`__rc31` as they were.
  *Happened* (S8c): `fn(to: *mut u8, room: u16)` was written in assembly as if `room` came in `__rc4/5`, as a second
  pointer would; it comes in A/X. The loader read a size of garbage, and only the test of a too-small buffer saw it.
  Two `u8` arguments say plainly where they are.
  **A third byte argument comes in `__rc6`** after two pointers: `fn(table: *const u8, out: *mut u8, len: u8,
  angle: u8, step: u8)` gets len in A, angle in X, step in `__rc6`. *Read* in the caller's disassembly (`fx::sample`).
- **`.include "imag.inc"`** in `.s` files, else `__rc*` are assembled as 16-bit
  addresses. **An alias loses it too**: with `DX = __rc6`, `sbc DX` became `sbc $0009`, absolute, 3 bytes and 4
  cycles. Write `__rcN` itself and say in a comment what it holds. *Happened* twice in one day (`lines.s`, `vectors.s`,
  ADR 0073): a dot's code was 17 bytes instead of 15, its entry table pointed into the middle of instructions. Check
  the sizes of unrolled code in the disassembly (`llvm-nm -n`).
- **Rust's arithmetic on the 6502 is slow where it looks cheap**, with the overflow checks this SDK keeps on: turning and
  projecting 8 points with `i16` multiplications took 50,000 cycles (with tables of squares in assembly: 7,000); a loop over a
  slice of pairs costs 70 to 140 cycles a pair (16-bit pointers, bounds checks): checking a wireframe's edges cost more
  than drawing them, and a hidden-face test with two products per face 7,880 cycles for 6 faces. Put such loops into
  assembly, or into tables built at compile time. *Measured* (ADR 0073).
- **Passing a pointer from a Rust method to assembly costs about 100 cycles more than passing bytes**: `Lines::line`
  with `&mut self.bounds` as a fifth argument took 654 cycles, with the box kept by the assembly itself (one for each
  character set, chosen with the canvas) 537. The wrapper saved five registers and made a frame of 14 bytes on the soft
  stack. Keep small state that assembly updates in the assembly's own memory. *Measured* (`fx_lines`, ADR 0073).
- **Rust's `min` and `max` are no cheaper**: four of them per line, on a `[u8; 4]` in `self`, cost 185 cycles.
  *Measured* (same test).
- **A `static`'s initializer can't call a closure** (const evaluation): write `while` loops with plain expressions.
  *Happened* (`SHOWN` in the example `vectors`).
- **No inline assembly, and `compiler_fence` doesn't compile** ("cannot select: G_FENCE"). What
  the compiler must not see through goes into a `.s` file (`breakpoint.s`). Values shared with a handler must be
  volatile (`ZeroPage`); more than one byte is read inside `critical`. *Tested*.
- **`core::fmt` is big**: test programs with it have 11 to 44 KB; a `BTreeMap` adds
  about 12 KB. One `assert_eq!` on an array or a slice index that can fail is enough to
  pull in number formatting. Where size counts: `get()` instead of `[]`, fixed messages.
  *Tested* (ADR 0042: 5 KB of 15).
- **`{:?}` of a text costs about 20 KB** (Unicode tables for the quotation marks), and
  `assert_eq!` of two texts contains it: a program with three small tests had 49,236 bytes, with
  `assert!(a == b)` 27,229. *Tested* (`c64rs-test-command`). An `assert_eq!` of a tuple of two `u8`s added 3,771 bytes to
  `fx_sine` (39,116 → 42,887) and pushed its memory into the character sets: `assert!(a == b && c == d)`. *Happened*.
- **Cutting a `str` with `[a..b]` costs 12 KB or more** (the error message for a cut inside a
  character): the demo had 31,493 bytes, with `get(a..b)` 12,885. *Tested* (size report).
- **`opt-level = "z"` makes programs larger than `"s"`** here: 37,113 bytes instead of 35,169,
  20,436 instead of 18,447. *Tested*.
- **`char` costs 32-bit arithmetic.** Go through text as bytes. *Tested* (2 KB).
- **Replacing a runtime function** (`__udivhi3`, `memcpy`): a weak symbol in a library
  that comes first wins over compiler_builtins and llvm-mos. Never call such a symbol by
  name from your own assembly, use a local label: the linker may have taken another one,
  which leaves its results elsewhere. *Tested* (ADR 0042).
- **A build script that lists `asm/*.s` must also watch the folder**
  (`cargo:rerun-if-changed=asm`), else a new file is silently not built. *Tested*.
- **Returning to BASIC** needs `save-basic.o` (its zero page) and `exit-return`; by
  default llvm-mos ends in a loop. *Tested* (`back_to_basic`).
- **Printing an `f32` crashes rustc** (SIGSEGV). Calculating with it works, and is 3 to 7 times
  faster than BASIC's arithmetic: 534 cycles for an addition. *Tested* (ADR 0043).
- **Up to 4 bytes are returned in registers** (A, X, `__rc2`, `__rc3`) as a `u32`; a struct of 4
  bytes goes through memory. That made ROM calls 6 times faster. *Tested* (ADR 0043).
- **A generic function with a closure: call the closure in one place only**, or its code is there
  twice. *Tested* (2 KB in `start_counter`).
- **`#[derive(Debug)]` on an error type costs 4 KB** as soon as somebody writes `unwrap()`. Print the
  `Display` text instead. *Tested*.
- **`.s` files aren't preprocessed**, and `.if` with the difference of two labels fails. Symbols
  like `LEN = end - start` work as operands. *Tested*.
- **rust-mos can't compile `core` with `opt-level = 3`** (128-bit remainder). Use the
  workspace's profile. *Tested*.
- **A `MEMORY` region with attributes attracts sections.** `c64_high (rw)` got the BASIC line with the
  SYS at $E000, because that output section names no region. Without attributes only what is sent
  there lands there. *Tested* (ADR 0044 addendum 4).
- **A link script can come from a crate**: `cargo:rustc-link-lib=dylib:+verbatim=x.ld`; lld reads it
  like one after `-T`, also `MEMORY` and `INSERT`. *Tested*.
- **A function that switches its own memory off must not be inlined** into one that can lie there:
  `#[inline(never)]`, also for generic ones. Their code then stays in `.text`. *Tested*: inlined, the
  program hangs.
- **`static T: &str` with a `link_section`** moves the address and the length, not the letters; so do
  texts inside of functions. Bytes (`[u8; N] = *b"..."`) move whole.
- **llvm-mos fills memory with `__memset`** (value in A, length in X and `__rc4`), not `memset`; it took
  30 cycles per byte, `memmove` 48. A multiplication with overflow check, the normal `*` for `u16`,
  is a 32-bit one: 1,190 cycles, 590 with our `__mulsi3`. *Tested* (ADR 0045).
- **Rust's `rotate_left(1)` of a slice takes 84 cycles per byte, `rotate_right(1)` 62.** By one place,
  `mem::rotate_left` takes 18. *Tested*.
- **A copy of fixed arrays at 8 cycles per byte** needs volatile accesses with constant places;
  otherwise the compiler makes a loop. *Tested* (`mem::copy_fast`, `mem_copy`).

- **Compiled Rust keeps its values on the stack in big functions**, and the compiler makes them
  big by inlining. `#[inline(never)]` for functions that must be fast, and
  loops over the screen in assembly. *Measured*: 1,400 cycles for twenty additions and comparisons in
  `View::scroll_to`.
- **Measure only what you mean, and in more than one place**: `60 * i` with overflow check inside a
  measurement cost 600 cycles, about as much as the function it was about. And `copper::bar` took 317 cycles in one
  program and 910 in another, where the compiler knew less about the arguments. *Tested*.
- **Small structs passed through several `const fn` are copied each time.** Building the 8 bytes once, with
  `#[inline(always)]` around it, made `copper::bar` three times as fast. *Tested* (`Raster::placed`).
- **`%` takes about 550 cycles**, three of them and some multiplications let a loop miss a picture. Add a step and
  subtract the end instead. *Tested* (`machine_copper`).
- **A big library needs another style than on a PC.** `c64-data` (B+ trees, a journal) had 42 KB as one writes Rust for a
  PC, now 16 KB in the same program. All of it *measured*, with S7b (ADR 0055). What brought it, the biggest first:
  - State in `static`s with `Cell`s instead of `&mut self`: an address that is known needs no pointer.
  - Places in a 256-byte block as `u8`, into a `[Cell<u8>; 256]`: no range check, and the 6502 has `,y` for it.
  - One function for all types, called with a table that describes them, instead of a generic one per type.
  - Several arrays of bytes instead of one array of structs: no multiplication to find an entry.
  - Error messages in a `static` table, not a `match` with a `write!` per error.
  - No `split`, `trim`, `contains`, no chains of iterators: `split(',').map(..)` alone was 2 KB.
- **`str::from_utf8(b).unwrap()` costs 6 to 7 KB**: the check 1 KB, the rest is how to print its error. For bytes that are
  known to be ASCII, `from_utf8_unchecked`. *Measured*.
- **A single `&b[..n]` costs a program without `println!` about 4 KB**: its message has numbers in it. `b.get(..n)` doesn't.
  *Measured*: Rust's
  `core` in `data_database` went from 6,717 to 2,909 bytes, with a few such places gone.
- **A macro that calls `write_fmt` puts 120 bytes at each place where it is used.** One function that isn't inlined, which takes
  `fmt::Arguments`, and only a call remains. *Measured* (`println!`, `log!`).
- **`?` costs about 6 bytes after every call.** With functions that can all fail, an assembly `try`/`throw` (`asm/try.s`, 76
  bytes) made the functions in between up to a quarter smaller (`split` 868 to 640), but the closures for it
  ate that up again in a small program. It pays only for deep call trees. *Measured*.
- **What brings nothing** (1 to 2 % at most): `opt-level = "z"`, no overflow checks, more zero page for the compiler
  (`-zp-avail=80`), LLVM's outliner flags. *Measured*. Look at the list of functions by size instead.
- **Names like `.Lrow` are for the whole `.s` file**, not for the section. *Tested* (the assembler
  says so).
- **The compiler can give the stack pointer a wrong value** (rust-mos 1.87.0-dev, llvm-mos clang 24.0.0git `a40207a`). At the
  end of `<Records<T,S> as Source>::step` in `c64::ui` (a `bool` returned in the carry flag, a frame of 42 bytes):
  ```text
  9e3: 69 2a  adc #$2a
  9e5: 85 02  sta $2      ; __rc0
  9e7: a5 03  lda $3      ; __rc1
  9e9: 69 00  adc #$0
  9eb: a5 13  lda $13     ; __rc17: put aside before, but it belongs behind the STA
  9ed: 85 03  sta $3      ; so __rc1 gets __rc17 ($00); and the carry, the answer, is the ADC's
  9ef: b0 03  bcs ...
  ```
  Nothing happens there; later the stack lies in the zero page or on the text screen ($000E, $001C, $0016 seen), results are
  wrong, and a test's panic report is garbled (its `PanicInfo` lay in $0400-$07FF, which the report clears). *Happened*
  (`data_browse`, 2026-12-15); found with VICE's monitor: `watch store 0003` with `command 1 "m 0100 01ff"` in the
  `-moncommands` file logs each change and goes on; the first wrong one at PC $09ED. It depends on how a function happens to
  be compiled: the same code with a few lines more for a test was right. Of 1,883 programs built until then, only this one had
  it. What helped: the function written differently (one call `go(list, forward)` for `next` and `previous`, the error in a
  variable instead of three `return`s). **`cargo c64 build` and every test, example and template run look for the pattern**
  (`ADC #`/`SBC #`, a load into A, `STA $02`/`$03`; `cargo-c64/src/check.rs`, ADR 0058) and stop with the function's name.
  Not reported to llvm-mos yet (QUESTIONS.md).
- **`Option::expect` and `panic!()` without a text cost 1.6 KB**: they format their message (`panic_display`, `Display::fmt`).
  `let Some(x) = .. else { panic!("literal") }` doesn't. *Measured* (`c64::ui`'s `menu::action`).
- **Each `assert!` stores the text of its condition.** In a test program with many, one
  `#[track_caller] #[inline(never)] fn check(ok: bool)` with `panic!("wrong")` saved about 700 bytes; the report still says
  the line. Without `#[inline(never)]` it got bigger. *Measured* (`data_browse`).
- **An overflow check costs about 20 bytes at its place**, 12 of them a `Location` in `.data.rel.ro`. But switching them off
  made `.text` of `data_browse` 1.8 KB *bigger*: the compiler then inlined other things. Look at the list of functions by
  size, don't guess. *Measured*.
- **The compiler tells each function's stack frame**: `-Z emit-stack-sizes` (on in `c64-rs/.cargo/config.toml`) writes the
  section `.stack_sizes`, a 2-byte address and the size as ULEB128 per function (`llvm-readobj --stack-sizes` reads the address
  as 4 bytes and shows nonsense). The section isn't loaded: 158 of 158 programs byte for byte the same with and without it.
  Assembly has no entry. *Tested* (ADR 0059).
- **How compiled code calls, as seen in the machine code**: a frame is `CLC; LDA $02; ADC #lo; STA $02; LDA $03; ADC #hi;
  STA $03` with a negative number (main of `record_shelf`: 3,388 bytes). A call through a pointer is `JSR __call_indir` with the
  address in `__rc18/19` (`__call_indir` is a `JMP ($14)`); `JMP (__rc2)` in compiled code is the jump table of a `match`. The
  start-up code is one piece per step without sizes, each running on into the next (`_start`, `__do_init_stack`,
  `__do_zero_bss`, ..., `JSR main`). Function addresses as arguments: `LDX #<f; STX __rc2; LDX #>f; STX __rc3`, the two
  immediate loads right after each other. *Read* in the disassembly, used by `cargo-c64/src/stack.rs`.
- **Where the stack goes deepest is often a panic**: the bound for `data_browse` is 777 bytes, measured 595; the difference is
  the error message that an overflow check deep down could print. *Measured* (ADR 0059). A test program with three frames of
  300, 400 and 500 bytes measured 1,228, exactly what the analysis says (`stack_measured`).
- **"Every function whose address is taken" is far too many for a pointer call**: it let a KERNAL call "call" a test, and
  named 152 of 157 programs recursive. Per call: the tables, and what is loaded on the way to it. *Measured* (ADR 0059).
- **`#[inline(never)]` on a big function called from several generic ones** (`menu_input`, `pull_down`) leaves its code
  there once instead of in each. *Measured*: the list in `c64::ui` went from 3.6 to 2.5 KB with that and smaller steps.
- **llvm-mos's C64 link script sets `__stack = 0xD000` without `PROVIDE`**: `--defsym` can't move it. A program that needs
  `$C000`–`$CFFF` switches `__rc0/__rc1` in `main` and calls on from there (`c64::main!(start, stack_top = 0xC000)`,
  `c64-mem/asm/stack.s`). *Read* in `mos-platform/c64/lib/link.ld`, *tested* (`fx_fli`, ADR 0064).
- **`#[used]` doesn't keep a static through the linker's section GC**: `c64_stack_top` was missing from the `.elf` until
  `main` read it (`read_volatile`). *Happened* (ADR 0064).
- **In assembly, `__rc*` need `.include "imag.inc"`**: without it the assembler takes them for absolute addresses, 3 bytes
  and a cycle more per access (`c64_mem_on_stack`: 61 bytes instead of 51). *Measured* in the disassembly.
- **Rust's formatting costs about 5 KB**: two `println!("{e}")` with a `disk::Error` made `aurora` 31,740 bytes instead of
  26,680, and too big for its FLI picture. Print fixed texts where memory is short. *Measured*.
- **A constant that becomes a variable costs where it was inlined**: `$D000` replaced by an inlined `mem::stack_top()` made
  `free_memory` 372 bytes bigger (`main` +274: `free_low` and `claim` inlined, nothing folded any more); with
  `#[inline(never)]` on `stack_top` 124. And every argument of a `writeln!` is code: `mem::report` with `stack_top()` in six
  arguments went from about 8 to 9.2 KB, `mem_report` lost 900 bytes of stack room; with the value read once and three
  arguments it is 8,005 bytes. Compare function sizes against a build of `HEAD` (`git worktree`, `llvm-nm -S --size-sort`).
  *Measured* (ADR 0064).
- **rust-mos-sync 1.100.1 compares every `f32` and `f64` wrongly**: `0.0 == 0.0` and `1.0 < 2.0` are false, only `!=` is
  right; adding and dividing are right. The MOS backend takes the result of `__eqsf2`, `__ltdf2` ... as 32 bits
  (`legalizeFCmp` in `MOSLegalizerInfo.cpp`: `getInt32Ty`), the newer `compiler_builtins` returns `isize`, 16 bits on the
  6502 (`CmpResult` in `compiler-builtins/src/float/cmp.rs`; aarch64 and wasm get `i32` there). The two bytes above are
  whatever was in `__rc4/__rc5`. rust-mos 1.87.0-dev was right. *Tested* (a probe program of three lines; `kernal_float`'s
  `to_and_from_f32` failed with it), passed to rust-mos-sync (2026-12-16), fixed there in patch 0011.
- **Rust 1.100's `fmt::Arguments` keeps a flag in the lowest bit of a pointer**: odd means "a plain string, no
  arguments". The 6502 has no alignment, so an argument array on our soft stack can lie at an odd address; then the
  template and the memory after it are printed as text, and every `write!` with arguments after that is garbage. That is
  why it came and went with the layout of the program (`kernal_float_text`, `machine_sound`). Lesson: a bug that moves
  with the layout can be a pointer's spare bits, not only memory being overwritten. rust-mos-sync keeps the flag in a field
  of its own on MOS (patch 0013, 0.14 % bigger programs). *Found* by the rust-mos-sync session (2026-12-16), with its test
  program `regress`.
- **From cargo 1.100 on the linker's `.elf` lies in `build/<package>/<hash>/out/<name>.elf`**, beside the linked program
  (no hash in the name), not in `deps/<name>-<hash>.elf`. `cargo_c64::project::find_elf` looks in both. *Seen* in the build
  folder of the Windows toolchain (test `elf_files`).
- **Rust 1.100 warns about two things 1.87 took silently**: a function cast straight to a number (`f as usize as u16`,
  for an interrupt vector) must go through a pointer, `f as *const () as usize as u16` (lint `function_casts_as_integer`;
  the same code), and a declaration of `memcpy`/`memmove`/`memset` must use `c_void` like the standard library (lint
  `suspicious_runtime_symbol_definitions`). Both spellings build with 1.87 too. *Tested* (the SDK and its 140 test
  programs build without warnings with 1.100, apart from `static-stack`, which rust-mos-sync's patch 0012 knows).
- **On Windows the llvm-mos SDK's platform drivers are `.bat` files** (`mos-c64-clang.bat` calls `mos-clang --config
  mos-c64.cfg`). `Command::new("mos-c64-clang")` doesn't find them: Rust adds only `.exe`. The build scripts of the SDK call
  `mos-c64-clang.bat` on Windows, and cargo needs `CARGO_TARGET_MOS_UNKNOWN_NONE_LINKER` with the full path. A stable compiler
  (rust-mos-sync 1.100.1, unlike 1.87.0-dev) also refuses `-Z` and `build-std` without `RUSTC_BOOTSTRAP=1`. *Tested*
  (all 140 test programs built on Windows in 16 s).
- **A `--config <file>` on cargo's command line wins against `CARGO_TARGET_<triple>_LINKER`** (the file is a command-line
  value, the variable only an environment value). `cargo c64 build` gives projects outside `c64-rs` our config file that
  way, with `linker = "mos-c64-clang"` in it, so on Windows a second `--config target.mos-unknown-none.linker=<full path to
  the .bat>` must follow it; of two `--config` the later wins. *Tested* (`linker mos-c64-clang not found` before).
- **Rust 1.100 made `panic_immediate_abort` a panic strategy of its own**: `build-std-features = ["panic_immediate_abort"]`
  stops `core` with a `compile_error!`. Now: `-Z panic-immediate-abort` for cargo and `panic = "immediate-abort"` in the
  profile, as variables `CARGO_UNSTABLE_PANIC_IMMEDIATE_ABORT=true` and `CARGO_PROFILE_RELEASE_PANIC=immediate-abort`
  (`cargo_c64::shrink::smallest`, for `--small` and the examples that need it). *Tested* (the quick suite: 58
  cases failed with the old feature).
- **Rust 1.100 names functions in the v0 way by default**: `_RNvNtCs5LptatdTK4S_3c646screen6COLUMN` instead of
  `_ZN3c646screen6COLUMN17h…E`. `cargo c64 debug` found no `add` and no `SCORE` then, `cargo c64 test` no `c64_test::tests!`
  and the size report no crates, and VICE's monitor showed the long names. Our `config.toml` asks for the old way:
  `-Z unstable-options -C symbol-mangling-version=legacy` (also for `core`, which build-std compiles with the same flags).
  If `legacy` ever goes away, `cargo_c64::names::readable` and `report::origin` must learn v0. *Tested* (the quick suite).
- **Rust 1.100 makes code-heavy programs about 5 % bigger than 1.87** (before `--small`'s shrink step: the shop 51,915
  against 49,288 bytes of code), spread over nearly every function; programs that print numbers got smaller through the
  new `core`. Measured on the acceptance shop with `--small` (bytes over the limit; 624 at first): `-C
  llvm-args=-inline-threshold=0` is the best (-1,145; 25: less, -30: far worse, 1,590 over), and `--small` uses it now
  (`cargo_c64::shrink::smallest`). Worse: also `-inlinehint-threshold=0` (1,476 over), `opt-level = "z"` with it (966
  over), `-C jump-tables=no` (+80). No change: `-Z inline-mir=no`, and `--two-entry-phi-node-folding-threshold=0`, which
  rust-mos 1.87's target had (1.100's has `--speculate-blocks=0`). Small code changes that paid: `Text::new`
  `#[inline(always)]` (-233: alone it zeroed an array, called `write_text` and copied the result), `mem::with`'s work in
  `enter`/`leave` instead of in each copy (-104), `rotate_left(1)` replaced by `copy_within` (-28). One loop for
  `File::begin`'s three made it 120 bytes *worse*: with `--small` every change moves what the shrink step finds, so
  measure each one. The last 139 bytes came from a smaller stack room (ADR 0077). *Measured*.
- **A program that links has not been shown to fit.** The linker only knows the link script's regions; the 1 KB (or
  `stack_reserve`) below the stack's top is checked by `cargo c64 build` (`report::problem`) and by `c64::run` at the
  start. c64-ui's example `shop` linked with Rust 1.100 and then showed only "the program stopped at $172A" (with
  `--small` there is no message): VICE's monitor with `break 172a` and `command 1 "chis 1500"` (`-moncommands`, `log
  on`) showed the check at cycle 3.1 M, the program's end $CC8C against $CC00. xtask's example cases now ask
  `report::problem` as well, before they start a program. *Measured*.
- **Debug information cost `--small` a seventh of its gain, until the shrink step let it pass** (2026-12-21, reported
  by the ClockCycleIDE session). With `debug = 2` in the profile the compiler writes a `.loc` line and an `.Ltmp<n>:`
  label between nearly every two instructions (the shop: 4,329 and 5,090 in the code). Each one ended a block of
  `cargo_c64::shrink`, so fewer repeated sequences were found: it saved 8,315 bytes instead of 9,704, and the shop was
  217 bytes too big. `.Ltmp` labels are named only by `.long` in the debug sections (all 10,099 uses), never by an
  instruction. So both now travel with the next instruction (`shrink::is_note`), and in front of the call when it
  becomes part of a subroutine, in their order: DWARF's ranges stay ranges, only shorter. Since then 9,695 saved
  with `debug = 2`, 41,331 bytes of code with and without. The `debug = false` result is byte for byte the same as
  before. The shop built with `debug = 2` starts and shows the same screen after 20 s as without. **To measure it:**
  `cargo c64` removes every `CARGO_*` variable from cargo's environment (`Toolchain::cargo`), so
  `CARGO_PROFILE_RELEASE_DEBUG=2` does nothing. Put `debug = 2` into the project's `[profile.release]` instead.
  `SHRINK_FILE=<the compiler's .s> cargo test -p cargo-c64 shrink_a_file -- --ignored --nocapture` runs the step on a
  file alone. *Measured*.
- **Never run `cargo xtask` in a git worktree**: it shares `~/.cache/viceboot` with the main checkout, also the VICE
  build tree. A worktree of the commit before copied its `vice/` there, and VICE's configure failed (the C compiler of
  `out/` is missing in a worktree): 343 cases failed, and the shared tree was marked unbuilt until a run from the main
  checkout built it again. For a comparison with an older commit, build its programs with cargo directly (its own
  `CARGO_TARGET_DIR`) and run them in the existing x64sc. *Measured* (2026-12-18). It also left a trap that went off
  ten days later: the kernel's build script had run in the worktree (`/home/hack/wt187`) and cargo kept its output,
  `-T/home/hack/wt187/kernel/linker-x86_64.ld`, because its hashes don't depend on where the checkout is and the
  script watched only a relative path. The first change that relinked the kernel (Phase 11.1) failed with "cannot
  find linker script". `kernel/build.rs` now watches the absolute path, so a vanished path makes it run again.
  *Measured* (2026-12-28).
- **The `--small` run (ADR 0057) had not been made for months**, and timing tests added since then failed there with
  Rust 1.87 already (`fx_lines`, `fx_wander` on NTSC, `irq_stable` on the old NTSC machine). A run that is made only
  "after a change of X" falls behind; PROGRESS.md has the list.
- **Faster code moves what the pictures of animated examples show** (16 of them with Rust 1.100, plus the template
  `demo`): sprites, scrollers and counters at another moment, more free bytes. Each was looked at beside the old one
  before it was taken again; the parts that must not change (`stable_split`'s stable lines) were the same.
- **`cargo c64 debug` with commands from a file waits for ever after `c`** if the program never stops again: only a
  person's Return key ends the wait. One debug session of the suite hung for 8 hours that way; xtask now ends every
  `cargo c64` it starts after 20 minutes (`timeout`).
- **On Windows a started program inherits every handle of ours that may be inherited, our output pipe too.** `cargo c64
  run` leaves VICE open, so whoever reads the tool's output (a pipe, an editor's task) waited until VICE was closed.
  `run::own_handles_only` makes our three standard handles non-inheritable first (`SetHandleInformation`); Rust gives a
  program that shares our output a copy of its own. `CREATE_NEW_PROCESS_GROUP` keeps Ctrl-C from VICE, as
  `process_group(0)` does under Linux. *Tested* (PowerShell waited 5 minutes for the pipe before, returned at once after).
- **Windows 10 and 11 bring `curl.exe` and `tar.exe` (bsdtar) in `System32`**; bsdtar unpacks `.tar.xz` and `.7z` both,
  so the toolchain needs no other program. Git for Windows' `tar` must not be the one: it can't read 7z and takes `C:` for
  the name of another computer. `cargo-c64/src/toolchain.rs` calls them by their full path. *Tested* (install from
  nothing in 133 s).
- **A rare case inside a hot function costs on every call: give it a `#[cold]` function of its own.** `reu::moved`
  called itself for the rare transfer across a 512 KB border and kept `u32` values over that call, so llvm-mos saved
  `__rc20`–`__rc29` and built a soft-stack frame on *every* call, also for one byte: about 400 cycles. With the split in
  a `#[cold] #[inline(never)] fn split`, and the panics of `Region::go` in two `#[cold] fn ... -> !`, a 1-byte REU stash
  went from 1,230 to 722 cycles; writing the registers by hand takes 44. Look at a function's prologue in
  `llvm-objdump` before tuning its body. *Measured* (`expansion_reu` test `speed`; cycles per function from `chis`).
- **A change in a library moves the code of every program that uses it** (fat LTO, one module): the shop example had
  5 bytes left with `--small`. c64-ui's lists got a generic helper `finish(menus, chosen)` for the error and the
  action, which LLVM inlined as before, yet `main` of the shop grew by 117 instructions (230 bytes): the error path was no
  longer one block shared by both lists. Written in place again, it was gone. Neither `#[inline(never)]` on
  `Desk::browse` (+557 bytes) nor on the example's own functions (+265) helped. Build the programs at the edge (`shop`,
  `acceptance/shop`) after every change of a library they use, and compare `.s` files (`out/<name>.s` beside the
  `.elf` in the build folder) before the shrink pass, function by function. *Measured* (T1).
- **A function that keeps its arguments across a call saves registers on the soft stack**: `start(list, draw, show)`
  calling `menu::bar()` first and then `begin(list, draw, show)` kept 6 bytes over the call, so llvm-mos saved
  `__rc20`–`__rc31` and made a frame: 67 instructions more than `begin(..); menu::bar()`, where nothing is needed after
  the call. Call what uses the arguments first. *Measured* (T1, c64-ui `browse::start`).
- **Overflow checks in UI code that counts columns**: the release profile checks every `+` and `-`; in the terminal's
  menus, sums of columns and rows that can't be large went to `wrapping_add` (a wrong sum only lands outside the screen,
  where nothing is written), and a 40-byte buffer that a line was put together in went away: the key bar is written
  straight onto the screen, piece by piece. `Covered::copy` went from 1,449 to 907 bytes, `key_bar` from 873 to 816,
  and the list test with the terminal and a database fits again (it was 498 bytes too big). What is left is mostly
  soft-stack frames and closures' captured state: candidates for assembly. *Measured* (`data_term_list`).
- **Cycles per function from VICE's CPU history**: `-moncommands` with `break <address>` and `command 1 "chis 700"`
  (via `C64RS_VICE`), then add up the clock differences of each line by the symbol its address falls in (`llvm-nm -n`
  of the `.elf`). Interrupts show up as one long step: leave those out. *Used* (X1, a scratch script).
- **A flag that only one function sets is folded late, after the library's inlining**: rustc optimises c64-ui before
  the link, on its own, and decides there what it inlines; fat LTO finds out only at the end that `WIDE` (set only by
  `Terminal::open_wide`) stays false in a program without 80 columns. By then the 80-column branches were copied into
  every inlined 40-column path, and the 40-column programs grew. Keep `if wide()` out of code that gets inlined: store
  the number (the column count is a byte), keep both kinds of value in one form (`Covered` keeps character columns),
  and convert in one function marked `#[inline(never)]` (`term::clicked`, `Covered::size`). *Measured* (T2: terminal
  22,752 bytes, 899 fewer than before 80 columns existed).
- **`mem::with` and a closure cost about 2,000 cycles a call in a function with many arguments**: the closure reads
  every captured value through a pointer (`lda ($18),y` at many offsets), and the copy of `with` saves `__rc20`–`__rc31`.
  `mem::with(AllRam, || ())` alone takes 165. An empty 80-column `write` took 2,275 cycles; with the arguments in a
  9-byte block at a fixed address and the switching of `$01` in the assembly (`c64_t80_draw`), 472. Where a whole call
  can be assembly, let it switch the memory itself; `mem::with` once beforehand puts the NMI vector under the KERNAL.
  *Measured* (`ui_term80` test `speed`).
- **Copying with `$01` in a routine of its own is smaller than `mem::with` with copies in it**: `c64_term_copy(from, to,
  n, read, write)` replaced three closures, and a 40-byte buffer for the colours, which can now go straight from the
  colour RAM to the RAM under it (`$01` switched for each byte, 33 cycles). The list test with the terminal and a
  database became 748 bytes smaller, the terminal example 899. *Measured*.
- **What a form shows is not what a file needs**: `Text::show` once wrote the CSV form, with quotation marks around
  a text with a comma; forms showed them, and an edited field kept them in its value. The quoting belongs to the
  export alone (`Field::show_in_file`). *Happened* (T2, `ui_term80`'s form); *tested* (`host-c64-data` `fields`).
- **Function pointers in a test helper cost about 300 bytes**: `ui_hands` with `fn` arguments for the 40- and
  80-column readers made the 40-column list test 68 bytes too big; two plain functions each fit. *Measured*
  (`data_term_list`).
- **The `.s` files of a crate are checked for opcodes the 6502 lacks**: c64-ui's `build.rs` disassembles them, so a
  table in `.text` fails the build as `<unknown>` code. Put tables into a `.rodata.*` section. And a `.L` label is
  known in the whole file: two routines in one `.s` file can't both have `.Ldone`. *Happened* (T2).
- **An array written out in a function is put together on the soft stack each time it runs**: `for base in [SCREEN,
  COLORS] { ptr::copy(..) }` made `term::screen::shift` 311 bytes (a frame, the array, a bounds check with `abort`);
  two calls of a small `#[inline(never)]` function took 186 bytes off the program. `run_command`'s four words with
  their meanings, `[(&b"UP"[..], Page::Up), ..]`, cost 304 of its 748 bytes; a `static` table of 20 bytes doesn't.
  Tables belong in `static`s, short loops over two things become two calls. *Measured* (T3, `shop_terminal`).
- **A generic method of a library is made again for every type it is used with**: `Row::value<F>` was one copy per
  field type in a program. Put the work into one function that takes a `*const ()` and the type's function pointer
  (`browse::value_at` with `form::show::<F>`, which forms have anyway), and keep only the call generic. *Measured*
  (T3: 118 bytes fewer than a generic version).
- **Cargo remembers a failed `rustc --print` in the target folder's `.rustc_info.json`**, keyed on the compiler alone:
  one build by hand without `RUSTC_BOOTSTRAP=1` made every later xtask build fail with "the option `Z` is only
  accepted on the nightly compiler". Delete the file. Build the SDK only through xtask or `cargo c64`. *Happened* (T3).
- **One example source, two programs**: a second `[[example]]` with the same `path` (cargo warns, and builds both), and
  `const TERMINAL: bool = same(env!("CARGO_CRATE_NAME").as_bytes(), b"shop_terminal")` with a `const fn` comparison,
  so each program has only its own branch. *Used* (T3, `shop` and `shop_terminal`).

## REU and GeoRAM

- **Finding an REU**: `$DF02`–`$DF05` keep what is written to them (address and length registers); without an REU
  the I/O area reads open bus. Write two different patterns and read them back. A **GeoRAM**: write two patterns to
  `$DE00`/`$DE01` with page 0, then page 1, and see both kept. *Tested* (`expansion_none`, `_reu*`, `_georam*`).
- **The size, without destroying anything**: save two bytes at banks (16K blocks for a GeoRAM) 0, 1, 3, 7, 15, ... 255,
  write a different pair to each from the highest down, then read from the lowest up: the first one that doesn't
  match was overwritten by a wrap, and the size ends there. Put the saved bytes back afterwards. *Tested* (128 KB,
  256 KB, 512 KB, 16 MB REU; 512 KB and 4 MB GeoRAM).
- **VICE's REUs are like the real ones at their edges**: a 1700 (128 KB) wraps at 128 KB; a 1764 (256 KB) has no
  memory in banks 4–7 (what is written there doesn't stay); above 512 KB the REU's address counter carries only
  19 bits, so a transfer that crosses a 512 KB border wraps inside its 512 KB. Split such
  transfers (`reu::moved`). *Tested* (`borders` on every size, VICE `reu.c`, read only).
- **REU DMA sees the memory as `$01` shows it**: a transfer to `$D000` goes to the VIC's registers unless the RAM is
  switched in. To reach RAM under the I/O, set the command *without* bit 4 ("now"): it then waits for a write to
  `$FF00`. Switch to all-RAM, `lda $FF00 / sta $FF00`, switch back. With the KERNAL off, point `$FFFA`/`$FFFE` at
  handlers in RAM first. *Tested* (`moves`: `$D000`, `$E000`, `$DF00`).
- **REU status bits 7–5 clear when read**: read `$DF00` once before a transfer, so that the FAULT bit (5) afterwards
  belongs to it. A VERIFY sets FAULT at the first difference and stops there. *Tested* (`reu_registers`).
- **GeoRAM's `$DFFE` (page) and `$DFFF` (block) are write-only**: keep a copy of what you wrote. The block number
  wraps at the size. *Tested* (`georam_registers`).
- **What moving costs**, 4 KB at a time, screen off: REU 1.1 cycles a byte (stash, fetch, also under the chips), swap
  2.2, fill 1.3, plus 720 to start, which is mostly Rust; GeoRAM through the processor 15.8 a byte, 26 under the chips
  (`$01` switched for each byte), swap 29, fill 11.2, plus 1,460. *Measured* (`expansion_reu`, `expansion_georam`).
  With the screen on, the VIC takes some cycles of the REU's DMA too.
- **A whole screen with the screen on**: 9,000 bytes (a bitmap and its colours) took 13,900–14,900 cycles to keep or
  bring back with an REU, not the 10,000 that the screen-off numbers suggest; 2,000 bytes (a text screen and the colour
  RAM, two transfers) 6,500–7,700, mostly the two starts. A GeoRAM: 166,000 and 40,000. Few large transfers beat many
  small ones: the desk keeps whole rows of cells of a box (at most 25 transfers), not its lines (up to 200).
  *Measured* (`ui_reu_*`, `ui_georam_*`, U1).
- **Put the opt-in path into a function of its own, at the top**: `if let Some(go) = GO.get() { return
  records_step(..) }` before the database's code left `browse::step` as it was in programs without `Records`;
  folding the same branch into the middle of `step` (`let found = if let Some(go) = .. else { .. }`) made it 11 bytes
  longer, although `GO` was folded away. *Measured* (U1: shop, shop_terminal).
- **Reading Rust values back from an expansion, soundly**: read into `MaybeUninit::<T>::zeroed()` (all its bytes
  are then written, so a `&mut [u8]` over them is allowed), write from the value's address with `stash` (a `&[u8]`
  over a value would include the unwritten padding), and only trust records this program wrote: `Records` starts
  empty in each program. *Used* (U1, `expansion::Records`).
- **Code that only an opt-in call reaches costs the others nothing**: the UIs copy through a function pointer that only
  `use_expansion` sets; fat LTO sees that no other store exists and folds it away. Programs without an expansion kept
  their sizes to the byte. *Measured* (U1: `terminal`, `terminal_wide`, `shop_terminal`).
- **Count the accesses, not the bytes**: each access to the expansion costs 700 to 1,500 cycles before its first byte
  moves (mostly Rust), so small reads and writes of a table dominate. The RAM disk's first version made nine for each
  new block of a file and saved 8,000 bytes in 346,400 cycles with an REU; two fields of its header read and written
  together, and a link that must be the end left unread, made it six and 273,800. *Measured* (R1, `ramdisk_reu16m`;
  GeoRAM 717,100 → 577,300).
- **Rust with 32-bit places and a 32-byte struct is big on the 6502**: the RAM disk's code is 9.7 to 13.7 KB in a
  program; `RamDisk::load`, three calls and a check, is 469 instructions, 102 of them `lda` and 95 `sta`: the 32-byte
  `File` and its `u32` fields moved through the soft stack. Keeping four small helpers with `u32` arithmetic out of line
  (`#[inline(never)]`) saved only a tenth (`File::copy` 2,342 → 2,067 bytes). One test of it was 3 to 5 KB: its tests
  needed five programs. *Measured* (R1, `llvm-nm -S`, `llvm-objdump`).
- **New code in a crate can change the code of functions that don't call it**: with the RAM disk in c64-expansion,
  `Expansion::claim` (source unchanged, same calls) became 118 bytes bigger: the disassemblies differ only in which
  zero-page registers hold what and in a few more values kept on the soft stack. Compare sizes of programs that don't
  use a new feature too, with `llvm-nm -S` and the hashes cut off. *Measured* (R1, `ui_reu_records_term`).
- **The same RAM disk in hand-written 6502 is 2.6 times as fast and 4 KB smaller**: `asm/ramdisk.s` (2,244 bytes, a
  control block of 151 bytes, a 17-byte channel per open file) under the same Rust API and the same tests. REU: saving
  8,000 bytes 273,800 → 105,100 cycles, loading 95,800 → 48,000, an entry of the directory 1,700 → 372; GeoRAM 577,300
  → 309,200 and 245,600 → 168,400. The programs became 3.2 to 4.9 KB smaller. What made the difference: the places are
  pages (16 bits) and a byte in the page, never `u32`; the arguments sit at fixed addresses, not on the soft stack; and
  one REU transfer is about 80 cycles of register writes. Only formatting got slower (142,000 → 293,000 cycles for
  16 MB): the core fills a page per transfer, so that a transfer never crosses an REU bank. *Measured* (R2,
  `ramdisk_reu16m`, `ramdisk_georam`).
- **The tape buffer is not free memory for a resident routine**: BASIC programs commonly keep sprites at 832–1023
  (`$0340`–`$03FF`, pointers 13 to 15), the SDK's docs recommend those places for sprites, and c64-ui's 40-column terminal
  keeps its pointer at `$0380` and `$03C0`. Code hooked into the KERNAL's vectors from there dies at the next `PRINT`.
  Search the SDK for an address before calling it unused. *Happened* (R2: the owner chose the tape buffer for the RAM
  drive on a question that called it free; asked again, `$CF00`).
- **`llvm-nm -S` gives assembly labels no size** unless the source says `.size`: sums of symbol sizes leave hand-written
  code out. Compare whole programs, or read `llvm-size -A` of the object file. *Happened* (R2).
- **The system's `ld.lld` doesn't know the 6502**: Ubuntu's `/usr/bin/ld.lld` comes before llvm-mos on PATH when the
  site's rustdoc runs the build scripts (it puts the system's PATH first so that its cargo wins), and a build script that
  calls `ld.lld` by name fails there. Take llvm-mos's tools from the folder of `mos-c64-clang` (`mos_tool` in
  c64-expansion's `build.rs`). *Happened* (R2, `cargo xtask c64 --site`).
- **lld puts an input section into the first output rule that matches it**: a `.text.resident` meant for its own place
  lands in `*(.text .text.*)` if that rule comes first. Put the special rules first. And data in a section whose name
  begins with `.text` makes `check_opcodes` fail (`<unknown>`): `.data.resident`. *Happened* (R2, `asm/drive/drive.ld`).
- **Swapping 6 KB through a GeoRAM's window costs 166,000 cycles each way**: 27 cycles a byte for an exchange (two reads,
  two writes, `tax`/`txa`), against 2 for an REU's SWAP. The RAM drive's LOAD of 8,000 bytes takes 503,500 cycles with a
  GeoRAM, two thirds of it the swap in and out; with an REU 61,100. *Measured* (R2, `ramdrive_georam`, `ramdrive_reu`;
  the swap counted from the loop).
- **A drive in the KERNAL's vectors must answer CHRIN as the serial bus does**: the KERNAL's CHRIN for a serial device
  gives 13 (carry clear) without reading while the status isn't 0 (`bn30`, `c64-rom-src/kernal/channelio.s`), and
  CHKIN sets the status to 0 (`lookup` in `close.s`). BASIC's GET# calls CHKIN, CHRIN and CLRCHN for each byte, so after
  a file's last byte (status 64) the next GET# reads again and must get 13 with the status 66 (64 + 2, a read past the
  end), not a byte of whatever comes next. A program that calls CHRIN in a loop after one CHKIN keeps getting 13 with
  the status unchanged. *Tested* (R2b, `ramdrive_files_reu`, `sequential`: lengths 1, 255, 256, 257, 600).
- **A test that checks one error code can pass by chance**: the RAM drive's GeoRAM swap used the byte where the
  resident part kept A as its scratch, so a LOAD's error code was what the swap left there; the test for error 16
  passed because the last byte it moved happened to give 16 (1,048 >> 6). The fix keeps A on the stack across the swap.
  Run every error test on every kind of expansion, and check more than one error. *Happened* (R2a, found in R2b's
  rewrite; `ramdrive_georam` now runs `errors` too).
- **512 bytes of resident code: what made the RAM drive's fit** (from 580 with an REU and 635 with a GeoRAM to 465 and
  497): one entry for OPEN, LOAD and SAVE (`ldx #2` / `.byte $2c` / `ldx #0` / `.byte $2c` / `ldx #1`, the `BIT abs`
  skipping the next `ldx`); A, X and P on the stack across the swap instead of in variables; the bytes left in a block
  as an offset and a limit (two bytes a channel) with "last block" a bit of the mode, instead of a 3-byte count; the old
  vectors packed (only the hooked ones, 20 bytes instead of 26); CLALL left alone (the KERNAL's own just forgets the
  table, which the drive notices at the next OPEN of the secondary address); the GeoRAM's swap variables inside the
  REU's register image, which the GeoRAM doesn't need. *Measured* (R2b, `llvm-size` of the two links).
- **A GeoRAM is slow for byte files when each block start swaps code**: the RAM drive swaps its 4.8 KB work area in for
  every 256th byte, about 146,000 cycles each way through the GeoRAM's window (30 cycles a byte), so a byte through
  CHROUT costs 1,518 cycles on average against 439 with an REU, most of it the swaps. A GeoRAM-only path for block
  starts in the resident part is the way to make it faster (not tried). *Measured* (R2b, `ramdrive_speed_georam`,
  `ramdrive_speed_reu`; the swap counted from its loop).
- **Overlays fit more code into a swapped work area** (the RAM drive's, R2c): one part common to every call, which the
  resident part swaps, and a place after it that holds one overlay at a time, each overlay linked for that place in a
  link of its own with the whole common part. Two things make it safe: the overlay's code only calls into the common
  part (never another overlay), and everything that must last from one call to the next (the channels, the listing's
  place, the status) lives in the common part; an overlay's variables live only while it runs. `build.rs` compares the
  common part's bytes across all links: a symbol of an overlay that ends up in a common section would make them
  differ. The most frequent call (a byte at a block's start) then swaps only the common part: 3.9 KB instead of 4.8,
  so GeoRAM byte files got 12 % faster; LOAD and SAVE, which bring an overlay in and out, 6 to 13 % slower. *Measured*
  (`ramdrive_speed_*`, `ramdrive_reu`, `ramdrive_georam`).
- **A helper that sets a shared "current place" variable can be undone by a call in between**: the RAM drive's listing
  set `x_page` to its page, then called `dir_byte` for the next byte, which reads the disk's header and directory
  through `x_page`; the bytes then went into the header's block. Only the first byte, handed out directly, was right.
  Set such a variable in the routine that uses it (`send` now does), not once before a loop. *Happened* (R2c,
  `ramdrive_dir_reu`: byte 1 of OPEN "$" was 0).
- **A 1541 knows its channels by secondary address**: two files opened on the same drive with the same secondary
  address share one channel, the second OPEN replacing the first. A test that opened two listings on SA 0 read the first
  one's bytes from the second file. *Happened* (R2c, a mistake in the test).
- **The directory of a 1541 shows an unfinished file with 0 blocks** and `*` before its type: the drive writes the block
  count into the entry only when it closes the file (`1541-rom-src/close.s`). The RAM drive does the same. *Tested*
  (`ramdrive_dir_*`).
- **llvm-mos passes the first two byte arguments in A and X, also when a pointer comes between them**: for
  `f(u8 device, *mut u8 buffer, u8 name, u8 most)`, `name` arrives in X and `most` in `__rc4`, while the pointer takes
  `__rc2`/`__rc3`. The assembly read `name` from `__rc4` and `most` from `__rc5`, and `file::save` on the RAM drive
  failed. Order such signatures as A, X, pointers, the rest, or read the compiler's choice from a call in the
  disassembly. *Happened* (R2e, `c64_kernal_15`).
- **`with_kernal_here` around a few KERNAL calls is big in Rust**: OPEN, CHKIN, CHRIN and CLRCHN through `raw` in one
  closure came to 1,391 bytes (the function and its closure), the same as `File::begin` (1,388); the closure around one
  assembly call still 312. Logic for an existing assembly routine that a wrapper already calls costs nothing but its
  own bytes: the RAM drive's command channel as a jump from `c64_kernal_in`/`_out` grew programs with files by 130 to
  200 bytes instead of 1,570. And a short Rust function full of `raw` calls is worth moving into such a routine:
  `disk::answers` (LISTEN, SECOND, a wait, UNLSN) was 181 bytes in a `--small` build and more without; as 39 bytes of
  assembly behind one wrapper, the disk programs got 340 bytes smaller. *Measured* (R2e, `llvm-nm -S --size-sort` of
  `kernal_disk` and `shop_terminal`, their sizes before and after).
- **A drive that hooks the KERNAL's vectors is invisible to code that uses the serial bus directly**: LISTEN, TALK,
  SECOND and ACPTR aren't vectored. c64-kernal asked the bus for a drive's message and found no device 12. It now goes
  through OPEN with secondary address 15 when the bus says nothing and OPEN points into RAM. *Happened* (R2e).
- **A program can leave the KERNAL's vectors pointing into memory the next one overwrites**: the RAM drive's resident
  part at `$CE00` under the next SDK program's stack. RESTOR's own code tells where its table of the ROM's routines is
  (`LDX #<table`, `LDY #>table` at the address `$FF8A` jumps to; `$FD30` in 901227-03), and with HIRAM set in `$01`
  under SEI the table can be read from any memory configuration. Every SDK program copies it at its start when a
  vector points into its memory. *Tested* (`ramdrive_errors_*`, `vectors_released`).
- **RESTOR writes into the RAM under the KERNAL, and doesn't stop interrupts**: its loop (`movos1`, shared with
  VECTOR) does `lda (tmp2),y`, `sta (tmp2),y`, `sta cinv,y`, so the 32 bytes of its table land in the RAM at
  `$FD30`-`$FD4F` as well, over whatever a program keeps there. It writes from `$0333` down to `$0314`, the IRQ
  vector last, high byte before low byte: an interrupt between the two jumps to half an address. Copy the table
  yourself under SEI when a program may live under the KERNAL (`c64_kernal_release` does). *Read* (c64-rom-src,
  `kernal/init.s`, `restor` and `vector`).
- **INPUT# (and INPUT, GET, GET#) are illegal in direct mode**: typed at READY. they give `?ILLEGAL DIRECT  ERROR`.
  A BASIC session that reads a file must put those lines into a program and RUN it. PRINT#, OPEN and CLOSE work
  directly. *Happened* (R2e, `c64rs-ramdrive-basic`'s first version).
- **The monitor types into BASIC through the keyboard buffer**: up to ten PETSCII codes at `$0277`, their number at
  `$C6`, resume, and wait for `$C6` to be 0 before the next ten; `$93` first clears the screen, so the answer is all
  that stands between the typed line and READY. *Tested* (`c64rs-ramdrive-basic`).
- **A linker overflow leaves no ELF**, even with `-Wl,--noinhibit-exec` (rustc drops the output when the linker
  fails): to see what is big, build a smaller program with one test and read its symbols (`llvm-nm -S --size-sort`).
  *Tried* (R1).

## The screen

- **The ROM's lower-case set has what a terminal needs**: with `$D018` pointing at it (VideoLayout's text at `$0400`
  and font `$1800`), the screen codes are ─ 64, │ 93, ┌ 112, ┐ 110, └ 109, ┘ 125, ├ 107, ┤ 115, a line at the bottom
  of the cell 100 (an empty place of a field, as the underscores of a 3270), ✓ 122 and £ `$1C`; `a`–`z` are 1–26,
  `A`–`Z` 65–90. `$0291 = $80` keeps SHIFT + C= from switching to the other set. *Tested* (`terminal.png`,
  `ui_term_menu`).
- **The colour RAM is gone while the I/O chips are switched off**: to keep what a box covers in the RAM under them
  (`$D400`–`$DFFF`), switch `$01` for each byte: read the colour with the chips, write it without them (`asm/term.s`,
  `c64_term_copy`, 33 cycles a byte; a buffer in between took more code). *Tested* (`ui_term_menu`: the sum of the
  screen and its colours is the same after a message and three questions).
- **80 columns of text in the bitmap, 4 × 8 dots a character**: the dots at `$E000` (under the KERNAL), the colours of
  the cells at `$D000` (under the I/O chips), where the desk has its picture. Two characters share a cell and so its
  colour: writing one colours the whole cell. The font (`font/term80.txt`, 512 bytes packed) is unpacked to `$0400`
  line by line, `$0400 + 128 × line + screen code`, with the 4 dots in *both* halves of the byte: one `lda
  $0400+k*128,x` then serves the left and the right character, and the mask `$F0`/`$0F` picks the half (`eor` the old
  byte, `and` mask, `eor` the old byte again: 26 cycles a line, 226 a character). A whole row of 80 takes 26,152
  cycles, a row of spaces 9,963; in 40 columns, 2,888 and 2,195. *Measured* (`ui_term80`, `speed`).
- **Let interrupts in between, not with the KERNAL switched out**: the IRQ vector in the RAM under the KERNAL
  (`c64-mem`'s stub) only acknowledges an interrupt and drops it. A whole row of 80 kept them out for 26,000 cycles,
  and the KERNAL's clock lost every other tick (10 instead of 17 for ten rows). After each cell of two characters,
  `c64_t80_draw` now puts `$01` back, lets a waiting interrupt in with `cli / nop / sei` (one that waits is taken
  after the instruction behind `cli`), and switches again: 28 cycles a cell, and only if the caller hadn't set I
  (`php / pla / and #4` at the start). *Tested* (`ui_term80` test `pauses`; without the pauses it counts 10 ticks
  and fails).
- **80 columns cost about 3.4 KB more than 40** (the terminal example 22,752 bytes, `terminal_wide` 26,205), all of
  it below `$D000`: the text screen, `$D000`–`$DFFF` and the RAM under the KERNAL are taken by the picture, its
  letters and what boxes cover. A list test with 80 columns, a database and the test harness ends at `$D8A6`, 3.2 KB above what the stack
  leaves free (`$CC00`). *Measured* (built once with the linker's `ram` region made longer: `-C link-arg=-T<copy of
  link.ld>`).

- **`screen::print` is too slow for moving text**: 40 characters took longer than a frame, and
  the demo lost one in eight (674 ticks for 500 frames, with `ram_copy_in` 597). Copy screen
  codes instead. *Tested*. To do: make `print_bytes` faster.

## CIA 1's port A

- **Reading `$DC00` gives the lines, not what was written**: with a joystick in port 2 the old
  value can't be saved and put back. The KERNAL leaves `$7F` there (`scnrts`), and needs it
  for the STOP key. *Tested* (`c64_joystick`).

- **The 1351 mouse**: POTX and POTY are valid only 1.6 ms after the KERNAL's look at the keyboard (its manual, 2.4). Read them 40
  lines after the clock at `$A2` has changed, and before you write to `$DC00` yourself. Halve the positions before you subtract
  them: the manual's MOVCHK halves the difference, with the trembling bit 0 in it, and the pointer drifts. *Tested* with a
  played mouse (`ui_pointer`), not with a real one.

## The documentation site in a browser

- **WSL can run Windows' Node and Chrome**: `/mnt/c/Program Files/nodejs/node.exe` with a script path from `wslpath -w`,
  and Chrome opens a page on WSL's disk as `file://wsl.localhost/<distribution>/...` (Node's `pathToFileURL` makes that
  from the `\\wsl.localhost\...` path). Chrome holds its profile folder a moment after it is killed: wait for its exit
  before deleting it. *Tested* (`c64rs-site-browser`, 57 pages).
- **Headless Chrome plays an APNG in real time only**: `--virtual-time-budget` didn't advance it. Screenshots of the
  picture through the DevTools protocol differ when it moves, but take them at uneven times: `fld`'s bouncing logo
  was the same after exactly 1.5 s once, a whole number of bounces. Lazily loaded pictures must be scrolled to first.
  *Happened* (the suite failed on it); *tested* (29 animations, three runs; a still picture in their place failed).

## VICE by remote control (binary monitor)

- **Starting a program as `LOAD` and `RUN` do**: write it to RAM (bank 1), its end to $2D and $AE,
  8 to $BA, `RUN` and RETURN to $0277 and 4 to $C6. Before that wait for READY: $CC is 0 (the cursor
  blinks) and a line of the screen begins with it. *Tested* (`c64rs-run-*`).
- **Every command stops the C64** until EXIT ($AA), also a mere look at the memory.
- **JOYPORT_SET moves only VICE's device "I/O simulation"** (number 37), not the normal joystick, and
  takes the lines as they are: a 0 bit is a closed switch, and at first all are closed. *Tested*.
- **Checkpoints survive the connection.** Clear them at the beginning. *Tested* (control run).
- **A measured difference can be a register loaded again**: after any call the compiler reloads
  A, 2 cycles. Compare five calls with one, not with none. *Tested* (`c64_breakpoint`).
- **No `-warp` when something is moved by hand**: a game is over in a second.
- **VICE's text monitor for a hang or a crash**: x64sc with `-remotemonitor -remotemonitoraddress ip4://127.0.0.1:6599`,
  commands through `nc`: `break`, `watch store <addr>`, `chis N` (the last N instructions with their clock: cycles per
  instruction, VIC cycles taken). From WSL it must start with `env -i HOME=<a home of its own>`, otherwise it crashes at
  start. *Tested* (S8e).
- **A disk for drive 9 over the network**: `RESOURCE_SET` `Drive9Type` = 1541 switches the drive on, VICEBOOT's
  `ATTACH_IMAGE` (0xdf, unit + image, `vice-port/patches/0005`) puts the disk in. `JoyPort2Device` = 37 the same way
  plugs in the joystick the monitor moves. *Tested* (`c64rs-acceptance-*`, also on VICEBOOT in QEMU).
- **`DISPLAY_GET` of VICE 3.10 sends 4 bytes too few** and writes them behind its buffer: the length it allocates
  forgets the buffer's own length field. Patched (`0006`); a client should accept the short answer. Its dots are
  colour numbers: compare those, not RGB, and another VICE's palette doesn't matter. *Tested* (S9, found by the
  shop's check: 157,244 bytes for 504 × 312 dots).
- **VICE's `-autostart <file>.prg` puts the program on a disk of its own in drive 8** unless
  `-autostartprgmode 1` (inject): `AUTOSTART_PRG_MODE_DEFAULT` is `DISK` (`vice/src/autostart-prg.h`). A program
  that needs its own disk in drive 8 must be injected. *Read in the source.*
- **Loading 32 KB with the KERNAL takes about 89 million cycles** (90 seconds) in a true-drive 1541: for pictures
  and tests, inject the program and attach the disk. `cargo c64 run` does so now (ADR 0075). *Measured* (S9).
- **After a power cycle (`reset 1`) the 1541 is ready first**: its idle loop ($EBE7) after 1,016,304 cycles, BASIC's
  key wait ($E5CD) after 1,827,289. A program that touches drive 8 as soon as READY shows doesn't meet a drive still
  starting. *Measured* in our x64sc, true drive (2026-12-21).
- **Stops don't cost the C64 time**: 1,230 stops in 25 s (monitor in, `x`) and the demo still reached about 28 million
  cycles, as without. The demo's loader install, stopped that often, came through 8 times of 9 (the ninth hadn't shown
  its text after 25 s and wasn't looked at again); with `RUN` at a random moment 0 to 2 s after READY, four VICEs at
  once, 32 of 32. *Measured* (2026-12-21).
- **Drive 8's processor and memory**: memory space 1 in `REGISTERS_GET`/`REGISTERS_AVAILABLE` and `MEM_GET`
  (`Monitor::drive_register`, `drive_read`); in the text monitor `dev 8:` (and `dev c:` back). *Tested* (an acceptance
  wait set to 0 s once).
- **A wait of the KERNAL without a time limit**: `TKSA` ($EDC7) waits at $EDD6-$EDD9 until the talker takes the bus.
  The 1541's hardware answers ATN by itself (its ATNA gate), so a drive that doesn't then become the talker leaves the C64
  there for ever. Seen once (`c64rs-acceptance-linux`, the demo's `Loader::install`, drive in its idle loop), not yet
  explained. *Seen* (2026-12-21).

## VICE's real drive (OpenCBM, Phase 11.1c)

A real 1541 on a ZoomFloppy or XU1541 reaches the C64 in VICE through `src/serial/realdevice.c`, which calls 13
OpenCBM functions (ours: `vice-port/vbui/opencbm_vb.c` → `/dev/iec0`). Found while making `ktest-viceiec` pass:

- **The unit's serial device type decides, not the setting.** `serial-iec-bus.c` sends a unit to the real drive only
  while `serial_device_type_get(unit)` is `SERIAL_DEVICE_REAL`. Attaching a disk image sets the type to `VIRT` *before*
  trying the image, and nothing set it back. Autostart tries every file as a disk image first ("Unknown image device"
  in the log), so autostarting a PRG cut the real drive off: the C64 talked to an empty virtual drive. Fixed in
  `vice-port/patches/0007-attach-real-device-type.patch`. *Happened*: exit 11, the adapter got 2 resets and nothing
  else.
- **VICE's own file-system drive answers too, with "73" as well.** The program's first check (status 73) passed with
  no call to the adapter at all. A test of a real drive must check that the *adapter* was asked:
  `ktest-viceiec` wraps the simulated adapter and counts TALK, LISTEN and reads. *Happened*.
- **The SDL menu's "Real drive" left true drive emulation on** (the default for unit 8): the emulated 1541 kept
  answering and the menu showed the type as "????". `vice-port/patches/0008-sdl-menu-real-drive-tde.patch`.
- **vbui builds its own copies of VICE's SDL menus** (`vice-port/vbui/sdl-files.txt`). A patch to one of them reached
  `src/arch/sdl/` but not the copy that is compiled; `xtask/src/vice.rs` now takes the patched text for the copy.
  *Happened*: patch 0008 had no effect at first.
- **Without an adapter VICE falls back to its file-system device** ("Falling back to fs device"): unit 8 still answers,
  as a directory. Not a read timeout, as ADR 0031 first expected. *Tested* (two cases).
- **Two ways onto the bus, both tested.** `TrapDevice8` is off by default; then the KERNAL drives the bus itself and
  VICE's bus device (`BusDevice8`, `serial-iec-device.c`) answers it. With `-trapdevice8` VICE catches the KERNAL's
  routines first. The same calls reach the adapter either way.
- **Each BASIC `GET#` talks to the drive again**: the test program makes 121 TALKs, one for each of the 116 bytes it
  reads with `GET#`, one for each of its 4 `INPUT#` lines and one for the LOAD. A BASIC
  loop of `GET#` is slow over USB for this reason, not because of the bytes.
- **VICEBOOT's fast cold start reaches READY in warp**, so `-autostart-delay 3` (C64 seconds) delays nothing a menu
  script can see: the script opens the menu 10 frames after READY, when the autostarted program is already running.
  The menu test's program waits a second by `TI` first (`iec-wait.prg`). *Happened*.
- **The debug cartridge ends VICE at the write to `$D7FF`**, at once: a later `POKE55295` can't overwrite an exit code.
- **`-keybuf` typed nothing here** (x64sc `-default` on VICEBOOT, no autostart): cycle limit, no bus call. Not
  investigated; the tests autostart instead.
- **VICE's log under VICEBOOT**: only its errors came out on stdout; `-logfile <file>` gives the whole log, and
  `-verbose` floods it with VIC-II tables.
- **Looking inside VICE for one run**: a patch `vice-port/patches/9999-*.patch` with `log_message(LOG_DEFAULT, ...)`
  lines (the build copies only patched files; an edit in the build tree is overwritten by `rsync`). Delete it before
  committing. My mistake on the way: when the test didn't compile, I read the *previous* run's log three times and
  drew conclusions from it. Check the run's summary line or the log's time first.

## A real disk behind VICE's emulated drive (Phase 11.1f, ADR 0084)

`/real/drive8.d64` is the floppy of a real drive as a D64 file, block by block; VICE's emulated 1541 works on it.
Found while making `ktest-vicereal` pass:
- **Single blocks with the 1541's own commands**, on a channel opened with `#`: `U1:2,0,t,s` reads a block and sets
  the buffer pointer to 0 with the last byte at 255, so the channel gives all 256 bytes, the last with EOI (`ublkrd`
  in `block.s`). `B-R` is different: it takes byte 0 of the block as the number of bytes. To write: `B-P:2,0`, the
  256 bytes on the channel, `U2:2,0,t,s` (`ublkwt`: the buffer as it is). *Read* in the ROM; *tested* against the
  simulated drive only.
- **After a read error, `U1` leaves through `cmderr` before it sets the pointer**: what the channel then gives, and
  where its EOI comes, is undefined. Don't read the data after an error. *Read* in `block.s`.
- **The write-protect notch is bit 4 of `$1C00`** (VIA 2 port B), 1 for a writable disk: `lcc.wrt.s` tests it before
  each write and gives error 26 (job code 8). `M-R` of `$1C00` reads it from the C64 side. *Read* in the ROM.
- **VICE opens a disk image read-write first and read-only when that fails** (`fsimage_open`), and then treats the
  disk as write-protected: its emulated drive answers `26,WRITE PROTECT ON`. *Tested* (`a_write_protected_real_disk`).
- **VICE converts the whole image into its track format when it attaches a D64** (`fsimage_read_dxx_image`: all 683
  blocks), after a probe that opened the file and read 5 blocks. *Measured*: 688 block reads before the program ran.
- **VICE writes a track back each time the emulated head leaves it** (`drive_move_head` → `drive_gcr_data_writeback`,
  only if the drive wrote to it), and every dirty track when it detaches the disk, also at its exit
  (`machine_shutdown` → `file_system_detach_disk_shutdown`). It writes all blocks of the track: compare to see which
  changed. A rename, a scratch and a SEQ file of one block wrote blocks 18/0, 18/1 and 17/2, six writes in all, while
  the DOS went between tracks 18 and 17. *Measured*.
- **VICE's D64 probe reads every byte of the file** with `fgetc` to "test" it (`fsimage-probe.c`), before anything
  else. For the real disk that alone was the whole floppy; patch 0009 skips it for slow files. *Measured* (the
  kernel's log of the reads: from offset 0 to the end, 1 KB at a time).
- **The emulated 1541's head leaves track 18 at power-on** (a step to 18.5, `via2d.c`: "can in fact be observed at
  real 1541-II drives as well"), and VICE converted track 19 too before the program's first access. With
  `/real` that is 19 more blocks from the floppy. *Measured* (the order of the blocks read).
- **The XU1541 on real hardware (owner, 2026-12-28, firmware 1.18):** found and its `INFO` read at boot, then every
  control request timed out from the first bus job on, and our xHCI driver could not take the timed-out transfers
  off EP0 ("could not be stopped"), so the endpoint stayed stuck. From its firmware (OpenCBM `xu1541/firmware`):
  the IEC work runs in the main loop, where `usbPoll` isn't called, so USB is NAKed meanwhile (and not answered at
  all inside `cli()` while it reads a byte); `RESET` runs inside the setup handler (up to 2 s); and after TALK
  `cbm_raw_write` waits for the drive to take CLK **without a time limit**: a TALK nobody answers hangs the adapter
  until it is unplugged. The driver now resets a halted endpoint before moving its dequeue pointer and logs each
  step; `iec:` lines log the first 40 failed requests.
- **Second try (2026-12-29): the abort works, and the XU1541's read waits only 1 s for a talker.** The log showed
  `GET_RESULT` failing with completion code 4 (USB transaction error) after 0 ms, dozens of times: the adapter is
  deaf inside `cli()` while it reads a byte, the driver resets EP0 and asks again, as intended. One block read
  came through in 621 ms; the others ended in `Protocol`. The firmware's read waits at most 1 s (50000 × 20 µs)
  for the drive to release CLK, then ends with **no bytes and no EOI** ("typically times out during directory
  read"). After `U1` a 1541 starts its motor, seeks and finds the block: often more than a second. Such an empty
  read is not an answer; ask again, as a C64 would wait on (`Xu1541::read`, up to `drive_ms`). A drive with
  nothing to send (a missing file) lets go of the bus instead: the firmware sees EOI and no byte (ST $42 on a
  C64), so the two cases can be told apart. *Measured on the owner's XU1541; the waiting is in the host tests
  (`a_drive_that_is_slow_to_talk`), not yet on hardware.*
- **Third try (2026-12-29): the drive spun on, nothing attached, and the kernel log stopped at 4.8 s** (it is saved
  only when VICE makes a system call, and VICE sat in one, reading `/real`). Three faults found by reading, not
  measured:
  - **After `M-R` the drive sends a RETURN with EOI** (`geterc`, tst4.s: at the end of the error buffer it sends
    CR and sets the message back to 00, OK; `memrd` leaves the pointer there, `ge15`). Our `read_memory` read
    only the bytes, so the next status was a lone RETURN: `Protocol`, as on line 105 of the second log (the
    write-protect check). *ROM source*; OpenCBM's `cbm_download` says "skip the trailing CR" too.
  - **A LISTEN can't find a drive**: every drive that is on acknowledges every ATN byte, whatever the number
    (see "Is a drive there?" above), so `/real` listed `drive9.d64` to `drive11.d64` too; and **a TALK to a
    drive that isn't there hangs an XU1541 for good**: `cbm_raw_write` waits for CLK with no time limit and
    never polls USB meanwhile. Only data shows a drive: `blocks::present` sends `M-R` and talks only to a drive
    that took it (OpenCBM's `cbm_identify`).
  - **usbtiny's interrupt runs for every USB packet, and an xHCI controller repeats a NAKed request at once**,
    so a question for the result that waits while the XU1541 works the bus keeps it in its interrupt routine.
    Only its bit reads are under `cli`; sending a byte and the turnaround (which the firmware's own comment
    calls timing-critical: "must be reached in less than ~150us") are not, and the drive then sees a false
    EOI. Now: wait as long as the work takes, then short questions (8 ms) with pauses (15 ms).
  - Not the cause, checked: the XU1541's watchdog. Its delay routines reset it (`delay_wait`), and the
    firmware's own `wdt_enable` is in a `main` that is compiled out (`#if 0`).
- **Fourth try (2026-12-29): not one block, and the third try's cure was the disease.** The log: `GET_RESULT`
  failed with completion code 4 after 0 ms, timed out after 8 ms, then failed with code 4 again and again; no
  `real:` line at all. Read once more, this time the boot loader too, where the firmware's main loop and its USB
  code live (`xu1541/bootloader/main.c`: `usbPoll(); if (use_firmware && usb_idle()) firmware_handle_idle();`):
  - **Wrong above: the USB code is AVR-USB (V-USB), not usbtiny.** Odd major versions of firmware and boot loader
    mean AVR-USB, even ones USBtiny (`bootloader/readme.txt`); the owner's firmware is 1.18. `INFO` answers 6
    bytes, the last two are the boot loader's version; the kernel logs it now (`iec: XU1541, firmware 1.18, boot
    loader ...`).
  - **V-USB keeps one received packet until the main loop takes it** (`usbRxLen`), and the main loop is away while
    the adapter works the bus. Until then it answers every further data packet with NAK, the eight bytes of a new
    request included. A host may not get NAK there, so xHCI reports a transaction error (code 4) at once. So: a
    question the adapter took and the host then gave up on (our 8 ms window) stays in that buffer, and **every
    later request fails with code 4 until the bus work is over. Code 4 "after 0 ms" means "still at work"**, not
    "deaf" as the second try's note says.
  - **Every USB packet costs the adapter an interrupt**, and only the eight bits of a byte are protected (`cli`).
    A question while bytes move can stretch a pause between bytes into an EOI or lose the place in a byte. Our
    waiting time before the first question was 1.2 ms a byte; the second try had the real number in its log (one
    block in 621 ms: 2 ms a byte and more). So every read was asked about in the middle.
  - **The rule now: leave it alone while it works.** After a request the driver is silent for the time the bytes
    need (2 ms a byte sent, 3 ms a byte received, 5 ms for an address), asks once (6 ms), and after "not yet", a
    timeout or code 4 pauses 25 ms (OpenCBM's `TIMEOUT_DELAY`) before it asks again. A read cut short without EOI
    is an error (`Protocol`), and the driver gives the bytes more time from then on (up to 6 ms each).
  - **A failed transfer leaves the drive in the middle of something**: `Blocks::recover` sends UNTALK and
    UNLISTEN, closes every channel (CLOSE of channel 15 does that on a 1541) and opens `#` again; `/real` then
    tries the block again, three times. Two blocks in a row that fail every try: the disk is given up, so the C64
    doesn't stand still for half a minute per block.
  - *All of this is read from the firmware's source and from two logs, none of it measured on hardware.* The
    simulated XU1541 (`iecbridge::sim::XuDevice`) now has a clock and behaves as read: it counts requests that
    reach it while bytes move (`disturbed`) and spoils that transfer. On a failure the kernel log gets the last 48
    calls to the adapter with their times (`iec.trace:`) and the driver's counts (`iec.stats:`).
  - **The mistake worth not repeating:** the third try's numbers were an estimate, and the log of the second try
    already held the measurement that contradicted it. Look for a number in the logs before choosing one.
- **Fifth try (2026-12-29): it works, slowly, and then the adapter hangs for good.** A game loaded from the real
  floppy. *Measured* (the owner's log, 143 blocks): **1045 ms a block**, slowest 1597 ms; VICE's log says "Sync is
  20310 ... 22138 ms behind" for each track. One block, from the trace of the last calls:

  | step | time |
  |---|---|
  | the `U1` command, 11 bytes | 51 ms |
  | TALK for the drive's message (the adapter waits for the drive's job) | 291 to 301 ms; 725 ms when the motor starts |
  | the message, 13 bytes | 53 ms |
  | the block, 256 bytes | 788 ms |
  | an address with the drive idle | 5 ms |

  - **The fourth try's model was half wrong.** "Any question while bytes move spoils them": the log has 143
    commands written that were each asked about once too early, and none failed. *Receiving* is the fragile
    direction (and was never asked about early, so the 3 ms of silence a byte are longer than needed; how much is
    not measured).
  - **The hang, read from `xu1541/firmware/xu1541.c`, `cbm_raw_write`:** when a byte under ATN fails, the function
    still runs a TALK's turnaround (`iec_set(DATA); iec_release(CLK | ATN); while(!iec_get(CLK));`) and waits for a
    drive that will never take the bus, with no time limit and without looking at USB again. A byte fails when the
    drive is kept waiting more than 255 µs for it at the moment it becomes ready (`acptr` in
    `1541-rom-src/ser.listn.s` takes that for an EOI); the firmware's own comment: "This delay is the most likely to
    be hit by an USB irq". We sent the TALK while the drive was still reading the block, the adapter waited in
    `wait_for_listener`, and we asked for the result every 25 ms. A question that is refused costs the adapter's
    processor three packets in a row. **1 hang in 146 such waits.** After it: `talk 8/15 Timeout! 25516ms`, then
    every request fails with code 4 at once, the reset too. *Not tried:* what frees it (pulling CLK low should, so
    switching the drive off and on may; pulling the adapter's plug does).
  - **The rule: a TALK never waits for the drive.** The wait is done with an empty LISTEN (LISTEN 8/15, UNLISTEN),
    which the DOS ignores (`cmdwat` is only set by a byte with EOI, `1541-rom-src/tst2.s`). A LISTEN whose byte
    fails is only an error, and is sent again. The simulated adapter has the hang now
    (`XuDevice::disturbed_atn`, `wedged`): with jobs of 150 to 250 ms, 9 of 101 hang the old way and none the new,
    while 48 LISTENs had to be sent again.
- **The XU1541's `s2` transfer needs no timing, and that is why it is fast here** (ADR 0085). Read from
  `xu1541/firmware/s2.c`, `main.c` and OpenCBM's `libd64copy/s2.a65`:
  - A byte moves in four steps of two bits, low bit first. The sender puts a bit on DATA; the PC changes ATN, the
    drive changes CLK, each waiting for the other. No step has a time limit on either side.
  - USB: request 33, class, value 2 to write and 1 to read, **index = number of bytes** (at most 128); the bytes
    move inside the data stage. Single lines: request 16 reads them (a bit is set when the line is low: DATA 1,
    CLK 2, ATN 4), request 18 sets (low byte of the value) and lets go (high byte).
  - **The firmware's `s2` routines wait for the drive without a time limit.** Call them only when the drive is
    known to be ready. The drive's program shows it on the bus: between bytes it holds CLK low
    (`lda #$08 : sta $1800`), and when it has a byte to send it lets go of CLK with the first bit on DATA
    (`sbyte`). So: look at CLK over single lines before a block is asked for and before the loop is ended (low:
    the loop runs), and wait for CLK high with a time limit of our own before the status byte is read. After a
    failure, reset the bus; do not send the loop its end (track 0) with `s2`.
  - The drive side is OpenCBM's, unchanged (`shared/iecbridge/drivecode/`, 3-clause BSD): 142 bytes at `$0700`,
    196 at `$0500`, sent with `M-W` (32 bytes a command) and read back with `M-R` before `U4:` starts them.
    `$0700` is the DOS's BAM buffer: after any standard disk command the programs must be sent again.
  - **ATN is the clock, and every drive on the cable answers ATN** (its hardware pulls DATA when ATN changes): one
    drive only. And nothing else may be said on the bus while the loop runs.
  - **Which block next matters.** The drive reads a block in one pass of the head; sending it takes longer than
    half a turn, so the next block in order has just passed. Ask for the first wanted block the head has not
    reached, reckoned from the moment the last status byte came (`turbo::next_sector`); when a block still takes
    most of a turn, aim one further (`Turbo::lead`). *Simulated, with 450 µs assumed for a byte:* 166 ms a block
    against 209 ms in order.
  - *None of the fast way is measured on hardware yet.* The kernel log has the figures after a run (`real: drive 8:
    the whole disk is in memory ...`).
- **Sixth try (2026-12-29): no hang, and a quarter of an hour of reading.** *Measured* (the owner's log): 679
  blocks with `U1` at **1216 ms** each, the whole floppy after 835 s; VICE waited 125 s for 105 blocks. Per step:
  `listen 8/15` 5 ms, a command of 11 bytes 51 to 102 ms, the wait for the drive (empty LISTEN) 139 to 444 ms,
  `talk 8/15` 12 ms, the message 53 ms, the 256 bytes 788 ms (our 3 ms of silence a byte, not the drive's pace:
  that is still unknown). Five LISTENs failed after a wait and went through when sent again; one block write
  failed once. What it taught:
  - **The fast way was refused, by our own list.** `$FF40` of the drive's ROM was compared with `AA AA` only.
    OpenCBM (`lib/detect.c`) runs its 1541 programs on eight signatures (low byte first): `AA AA` 1540/1541,
    `0F F0` 1541-II, `18 CD` 1541C, `CA 10` DolphinDOS, `10 6F` SpeedDOS, `10 27` Professional DOS, `85 80`
    JiffyDOS, `EA AE` 64'er DOS. (`D7 FE` is a 1570, `AC 02` a 1571: not for these programs.) A refusal must
    say which condition failed and with which bytes: `Turbo::unfit`, in the kernel log.
  - **Where a 1541 stops while it talks** (read in `1541-rom-src/`, *not measured*). A byte goes out under `sei`;
    between two bytes come `cli`, `jsr get`, `sei` (`ser.talk.s`). The disk jobs run in the timer interrupt, so
    they only get their turn there. At a buffer switch `dblbuf` (`tst2.s`) starts reading the next block
    (`rdab`) and waits for the *active* buffer's job (`watjob`): within the first bytes of every block of a
    file the drive stops for as long as the next block needs to come under the head, 20 to 220 ms. Not after
    the last block (link track 0). A directory is built entry by entry, a stop every 32 bytes. While it waits
    for the listener the drive is under `sei`. For whoever fetches bytes with a time limit per byte (an
    XU1541's host): end a request at the block's end, and give the first request of a block the stop on top.
  - **The XU1541 puts EOI on the last byte of every write request** (`if((len == 1) && !atn)` in
    `xu1541/firmware/xu1541.c`). One request is one "record": VICE's one `cbm_raw_write` per byte would end the
    file at every byte. Collect until UNLISTEN (128 bytes at most, the firmware's buffer). What stays wrong: a
    record of a relative file longer than 128 bytes gets an EOI in its middle.
  - **A listener shows itself on DATA; a 1541 that refuses lets go without a word.** After LISTEN + secondary
    address the addressed drive holds DATA low (see "Is a drive there?"); the XU1541 can read the line
    (`IEC_POLL`: a set bit is a **low** line). But a 1541 addressed for a channel that is not open for writing
    jumps to `ilerr` (`ser.listn.s`): it releases every line and sets no error. So a free DATA line means
    "nobody" only on a channel that always listens (15), or after the line showed a listener there before.
  - **Zero bytes and no EOI is not "the talker is late".** After bytes were lost, the adapter's read ended with
    `io_buffer_fill = 0` and no EOI; our driver asked again and got the *following* bytes: a loaded program
    with bytes missing from its byte 2032 on and nothing to show it. *Found in the simulation* (test
    `lost_bytes_cost_time_not_the_load`), not on hardware. A talker that holds CLK is late (the line shows it);
    a talker that was ready and sent nothing has lost its place: an error, and the file is read again.
  - **Formatting holds the bus for a minute and a half; the firmware waits 20 s for a listener**
    (`XU1541_W4L_TIMEOUT`) and then fails the LISTEN with nothing sent. Sending it again is harmless and is
    what a C64 does by waiting. Resetting the bus instead ends the format. `Bridge::patience`.
  - **A cache read on demand needs the look at the floppy before every read after a pause**, not only before
    a write (the next note): blocks of two floppies in one picture of a disk are garbage that looks right.
    `realfs` reads 18/0 before a block after 2 s of rest. Test `only_the_tracks_asked_for_are_read`.
  - **VICE's log has every line twice** when it writes to a file and to stdout: count with that in tests.
- **Seventh try (2026-12-29): the real drive as the C64's drive 8 works.** *Measured* (the owner's log, XU1541
  firmware 1.18, a 1541): a program of 22,105 bytes (87 blocks) in 95,876 ms: **1.10 s a block, 230 bytes a
  second**; directories of 160 bytes in 1499 and 1199 ms, of 64 bytes in 815 and 738 ms; 9 bytes to channel 15 in
  121 ms. No file opened again, no read lost, no write refused. The simulation (a drive of 2 ms a byte that
  stops 150 ms a block) had said 1088 ms: **a simulation built from the ROM's and the firmware's source was
  right to 2 %**; worth the work before the next hardware try. Not in that log: SAVE, format, the fast way.
  - **`VSync: Sync reset` once for every byte.** VICE's `realdevice.c` calls `vsync_suspend_speed_eval()` after
    every OpenCBM call (the call took real time; VICE must not try to catch it up), and `vsync.c` logs each
    reset: 22,612 lines, 400 KB, for a LOAD of 22 KB, onto the boot stick. Patch `0010-quiet-sync-reset.patch`
    makes the line `log_verbose`. A log line in a path that runs per byte is a flood: look at the size of the
    logs a hardware try brings back, not only at their content.
- **A drive at rest invites changing the floppy** (found by thinking a session through, 2026-12-29, before any
  hardware saw it). Once `/real` has a whole disk in memory, the real drive's motor stops and its light goes
  out: exactly when one changes the floppy at a C64. The emulated drive still holds the old blocks, and its
  next SAVE writes the old directory and BAM, track 18, onto the new floppy. A cache of a removable medium
  needs a look at the medium before it writes: `/real` reads block 18/0 and compares it after 2 s without a
  block from or to the disk (`SAME_DISK_NS`), and writes nothing if it differs. Test
  `a_changed_floppy_is_not_written_to`. The 1541 itself knows a change by its write-protect light barrier (the
  disk's edge passes it; flag at `$1C`), which is the way to notice it without being asked.
- **A second CPU for a slow device.** `/real` reads the disk ahead on another CPU as a chain of short jobs
  (`smp::requeue`), one block each, so `run_on` from elsewhere still gets its turn within its 5 s. The xHCI
  driver was made for this (`process_events` gives way if another CPU is at it; the completion table is under an
  `IrqMutex`), and `ktest-usb` now does control transfers from two CPUs at once. Two things had to move: the log
  is saved only by CPU 0 (`Xhci::sleep_ms`), and the menu's question "is there an adapter?" no longer takes the
  adapter's lock, which the worker holds for a whole block.
- **picolibc's stdio refills 1 KB behind each block VICE reads**: an `fread` of 256 bytes after `fseek` became a read
  of 255 bytes and one of 1024. `setvbuf(fd, NULL, _IOFBF, 256)` changed nothing. The kernel answers such a read
  with only the blocks it has (a short read) instead of fetching four more. *Measured*: 68 blocks became 60.

## Testing on the C64

- **A program can reach past its stack's top** and `tests_small!` didn't notice: with `stack_top = 0xCE00`, a test program
  of 50 KB ended at `$CE6E`, and `c64-test` computed the room for the stack as `$CE00 - $CE6E`, which wrapped to
  `$FF92` and passed. The stack then grew over the program's variables (`expansion::find`'s `FOUND` at `$CD3F`: no
  expansion found) and the RAM drive's resident part over the rest; one program hung, the other failed in a line that
  had nothing to do with it. Now `saturating_sub`: such a program stops with "too few bytes left for the stack".
  Lesson: a subtraction of addresses that can go below 0 must not wrap. *Happened* (R2c).
- **A test that writes to a fixed address must count what fits there.** `crunch_unpack`'s `to_an_address` unpacked
  1,521 bytes of text to the screen, which has 1,000: the rest went over $0800-$09F0, the beginning of the program. Until
  now only code that never ran again lay there; with Rust 1.100's other names the linker put
  `Packed::unpacked_len` at $0954, the next test called it and the processor ran into text until a JAM opcode. Found
  with VICE's monitor (`chis`: the last instructions, then `m`: the memory, which ended with the text's last line).
  Lesson: a hang that comes with another layout can be the program overwriting itself; look at what is at the place
  that is jumped to. *Happened* (now the noise, exactly 1,000 bytes, with an `assert!` on its length).
- **The samples in the documentation are compiled, not run**: one used `~`, which the C64 doesn't have, and only the example program
  with the same mistake showed it. Run a new sample once. *Happened* (S6c). And again: `fx::Multiplexer`'s
  sample called `irq::set_rasters` without `irq::start_stable_timer()` first. It compiled, and on the C64 it stopped
  at once with `set_rasters`' message, since `fx::multiplexer` is a stable entry. Found when the site's pictures of
  samples ran it (ADR 0080, D2; mark a sample `ignore,picture` and `c64rs-doc-pictures` runs it). A search of all
  samples with `set_rasters` found no other one: those without the call use only `Raster::new`. *Happened*.
- **Count interrupts against a clock, not against each other**: a lost raster interrupt makes a table wait for a whole
  picture, so a multiple of its length is missing and "divisible by six" still holds. With a CIA timer as the clock, the test
  found that half of them were gone without `sei`. *Happened* (`gfx_canvas_irq`).
- **Test drawing with a second, simple program of the same shapes** and compare all 8000 bytes. `Pen::Invert` shows dots drawn
  twice. *Tested* (`gfx_model.rs`).
- **Count the memory of a demo before writing it**: the runtime with its error screen, the loader and the music
  player are 30 KB before the first part; `little_demo` had 43 KB, and a 10 KB picture buffer plus a tune at `$A000`
  didn't fit (`SidTune::play` stopped with its message). Load what has a fixed place straight there (a Koala
  picture's dots to `$E000`) and keep only what must change. Claims stay below a kept tune (`free_low`). *Happened*.
- **A picture that shows how far a program counts measures where its code lies**: `music_box` counted 353, 346 or
  another number depending on which of two changes (code that never runs there) was in. Retake such pictures
  after a change of code size; don't read a slowdown into them. *Happened* (S8k).
- **Find out how long a raster handler takes before adding entries after it**: write the border colour at its
  start and end and take a picture. The demo's `glide` took 87 lines (from 156 to 243), so the open-borders entry
  at 241 came a picture late and the balls in the borders vanished; at line 60 it had pushed the copper bar 50
  lines down. Rewritten (colours shifted by one instead of computed, sprite registers written directly): 24 lines.
  *Happened* (S9).
- **`Shapes::load` puts the shapes into the VIC bank of the moment**: called in a part's `prepare` while the FLI
  picture (bank 3) still showed, the next part's balls showed bits of its text. Load them in `start`, after the
  switch. *Happened* (S9).
- **A long copy into the RAM under the I/O area blocks interrupts for its whole length**: `Fli::show`'s 8 KB took
  2.6 pictures, and 11 to 13 of 16 to 20 raster interrupts were lost (music stumbles). Copy a page at a time: then
  4,100 cycles at most, none lost, 93,000 cycles more for 16 KB. *Tested* (`fx_fli_irq`, positive control).
- **Nothing timing-related before an interrupt handler**: 9 cycles added where the raster table starts its next
  round made the last entry late in every table, and `fx_sides` and five example pictures failed. Count after
  the handler. *Happened* (S8k).
- **`ram_read` in a loop is slow under the KERNAL**: it switches the memory for each byte, and 18,000 of them broke the
  20 M cycle limit. `ram_copy_out` 100 bytes at a time. *Tested* (`gfx_picture`).
- **A test program that is short of memory can declare its stack and have it measured**: `tests_small!(stack = 700; ..)`
  paints the free memory before the tests, looks afterwards how far the stack came, logs it ("stack used: 595 bytes (up to 32
  more)") and fails if it was more than declared. Without `stack =` it keeps 2 KB free. *Tested* (`data_browse`).
- **An example that fits only with `cargo c64 build --small`** gets `required-features = ["small-examples"]` in its crate's
  `Cargo.toml`, so `cargo build --examples` leaves it out, and xtask's `SMALL_ONLY` builds it with shrinking *and* without
  error texts (`panic = "immediate-abort"`, before Rust 1.100 `panic_immediate_abort`), in a target folder of its own (another `core`). With error texts the
  program `stock` had 48,189 bytes and the start check stopped it ("must end below $CC00"), without them 39,257. *Tested*.
- **While `c64::ui`'s desk is open, the text screen $0400-$07FF is free**: a test can keep `data::Memory<4>` there.
  *Tested* (`data_browse`).
- **Border colours can't be read back**: compare pictures (`c64-rs/tests/examples`, ADR 0048). A picture shows one
  moment; for rare errors let sprites watch, whose dots may never touch anything. *Tested*.
- **Let a test say when it is too slow itself**, and look at the whole log, not at lines picked by a
  filter: both together made a slow test look like a bug in `Copper::set`. *Tested* (ADR 0048).
- **A sample that compiles can still be wrong.** One for `File` wrote text with `write`, and reading it
  gave `BUY MILK?`: only `write!` and `writeln!` translate into PETSCII. Run what claims a result.
  *Tested* (ADR 0042 addendum).
- **Look at the byte behind the data.** c64lib's own test of `rotateMemRight` passes although it
  rotates one byte too many: the right letter happens to follow. *Tested* (ADR 0045).
- **Show that the test can fail.** Run it once without the protection it checks.
  Three of four first versions in ADR 0040 passed without it.
- **Use a control in the same run**: `irq_stable` has ordinary entries that must
  jitter, else the measurement proves nothing.
- **Sweep the phase.** Timing errors hide in 1 of 63 positions; one pass is luck.
- **Measure your own wrapper, not only the routine.** A `Float` addition took
  8,465 cycles where the documentation estimated 4,000; 4,800 went away by copying the
  numbers in assembly instead of Rust.
  *Tested* (ADR 0043).
- **Look at the disk image from the PC**, not through the C64's own functions (`expect_file`).
- **VICE's `-keybuf` works with autostart**: it types when the KERNAL's buffer is empty.
- **Watch for 8-bit wraps in the check itself**: 256 lines late looks like 0 lines
  late, and line 256 of the next frame like line 256 of this one.
- **A picture of something that moves needs a fixed start.** Loading from a disk takes longer or
  shorter with every change of the program, and a seed from the clock changes with it. *Tested*
  (the `game` template's second apple).
- **A log from the C64 that works in every VICE**: bytes written to $D41F (no SID register) are in the
  file of `-sounddev dump -soundarg <file>`. The userport printer's file is never written by VICE 3.8
  for Windows. *Tested* (ADR 0044 addendum 3).
- **A still picture doesn't show a lost frame.** Count frames against the KERNAL's clock: 500
  frames are 599 ticks on PAL. *Tested* (`demo` template).
- **Check that a repeated test really ran**: a script printed the same old log five times,
  because `cargo` wasn't found. Print only logs newer than the start.
- **Compare pictures.** A test asks only what its author thought of; the picture of an
  example showed the `jmp ($xxFF)` bug that all interrupt tests had missed.
- **x64sc for pictures:** `-speed 1000`, not `-warp` (it skips frames by the PC's
  clock). For the SID record (`-sounddev dump`) the other way round. *Tested*.
- **A heavy handler starves the main program**: `wait_frames` then misses frames.
- **`$CC00` to `$CFFF` is not free**: the compiler's stack grows down from `$D000`. In bank 3 the VIC sees the RAM at
  `$D000`, so a picture's colours can lie under the I/O chips. *Tested* (S7c, `ui_paint`).
- **The texts of error messages cost 14 KB of 77** in a big program: `panic_immediate_abort` in `build-std-features` (since Rust 1.100: `panic = "immediate-abort"`, see above). Overflow
  checks cost 2 KB. (`cargo c64 build --small`; llvm-mos's `abort` hangs silently, so c64-sys has its own.) `opt-level = "z"` is bigger than `"s"`, by 1 %. *Measured* with a database, menus and a form (S7c).
- **The compiler's code repeats itself**: saving registers, pointers through the zero page. LLVM's outliner doesn't know the
  6502. Repeated sequences as subroutines (`cargo-c64/src/shrink.rs`) make programs 13 to 18 % smaller and about 13 % slower.
  `JSR` and `RTS` change no register and no flag; only the stack needs care. *Measured*.
- **A tool that changes programs has to prove each time that it didn't change them**: `shrink` puts everything back and compares.
  (The first time that failed, the mistake was in the way back: a subroutine can end with a `JMP` to another one.)
- **An `enum` with a `char` in it is a 32-bit number.** `Key` has 5 bytes, so each `key == Key::Char(' ')` compares 4 of them, and a
  `match` with ten keys is hundreds of bytes. Inside of a library, one byte is better (here the KERNAL's code); a `const fn` translates what the
  program gives, at compile time. Together with the next two, `c64-ui` went from 13.7 to 11.0 KB, and the code that the compiler
  had put into the program itself from 7.7 to 5.3 KB. *Measured* with the inventory draft, S7c.
- **Structures that are built, returned and handed on are expensive**: each step copies them over the software stack. A form's field had its
  type's table (6 bytes) in it, now a `&'static` to it (an associated `const` gives one for each type). The line that is being edited
  (85 bytes, as an `Option` and moved) is now at a fixed place. *Measured*, as above.
- **Byte loops over a text are three to four times smaller in assembly**: width, cutting into lines and drawing took 1.3 KB in Rust
  (16-bit indexes, `Option`s, slices), 560 bytes less in `c64-ui/asm/text.s`, and 12 % faster. A pointer and an end pointer
  instead of an index; what doesn't fit into A, X and `__rc2/3` goes through two variables of the assembly file. *Measured*, S7c.
- **`dyn Trait` only to forget a type parameter** costs a copy of each function per type, and calls through a table. If only the
  last field is of that type, `#[repr(C)]` and the size of an element do the same with one copy (`menu.rs`, `entry`).
- **What several functions share belongs at fixed places, not into a structure they hand on.** A `static` is one `LDA abs`;
  a field behind `&mut self` is a pointer in the zero page, `LDY #n` and `LDA (zp),Y`, plus saving and restoring that pointer
  in every function. The list of `c64-ui` (`browse.rs`: its places in the list, 14 `Id`s, the error, the dark row) became
  2,256 bytes smaller, the form 390, the open menu 131. Where only one exists at a time (one list, one form, one menu), nothing
  is lost. *Measured* with the 2-drive demo, S7c (ADR 0056).
- **`Cell::get` and `set` of a larger `Copy` value copy all of it**: a cursor of 30 bytes out of its `static` and back on every
  step. `&mut *cell.as_ptr()` works in place: 93 bytes less. *Measured*, as above.
- **A generic constructor that builds a structure costs at every call**: `ui::field` built its 18 bytes in the caller, 80 bytes
  of code per field. One `#[inline(never)]` function without type parameters that builds it, called by the generic one: 584
  bytes less in a program with five fields. *Measured*, as above.
- **Number to text and back: assembly.** `parse_number` (560 bytes), `digits` (280) and the 32-bit division they pulled in became
  `c64-data/asm/number.s`, 93 + 238 bytes; a program with numbers in fields is 732 bytes smaller. Division by 10 one bit at a time
  (32 steps of `ASL`/`ROL` and a compare, the bit of the quotient by `INC`), about 1,100 cycles per digit; times ten as
  `(n * 4 + n) * 2`, with the carry as the overflow. *Measured*; the cases of the PC's test run on the C64 too (`data_numbers`).
- **Guesses about size are wrong half of the time.** Made bigger, each measured with the linker: a field's width computed once
  when it is made instead of at each drawing (+76), two tables instead of a `match` that gives a number and a text (+46), a
  key's name at a fixed place instead of a buffer of the caller (+114), a function for the common part of `browse` that
  returned a large `Result` (+320); passing a 30-byte structure by reference instead of by value changed nothing. Measure each
  step (`.small.o` and the linker's "overflowed by"), and keep only what helps.
- **Rust that walks data bit by bit is very slow on the 6502.** The check of packed data (`c64-crunch`, a `const fn` with a
  reader struct, `Result`s and `match`es) took 1,680 cycles per packed byte and 2.8 KB; the same check in assembly
  (`asm/check.s`) 1.2 to 121 cycles per unpacked byte (`crunch_unpack`: long repeats 1.2, text 120.8, slower than
  unpacking text, 98.5) and 406 bytes. A `const fn` that the compiler evaluates (`Packed::new`
  in a `static`) costs nothing in the program; the same function called at run time costs all that. *Measured*
  (`crunch_unpack`).
- **Unpacking ZX0** (`c64-crunch/asm/unpack.s`, 396 bytes), cycles per unpacked byte: 18 for long runs, 22 for noise
  (literals), 35 for copies from far back, 99 for text. Each block costs about 250 cycles besides its bytes (its bit, the
  gamma codes, the place), and text has many short blocks. *Measured*, screen off, interrupts off.
- **An error deep in subroutines can leave through the stack pointer of the beginning**: `TSX`/`STX` at the entry, and at
  the error `LDX`/`TXS`/`RTS` returns from the whole routine (`check.s`). Several error codes in a row with `.byte $2C`
  (`BIT abs` over the next `LDA #n`): it reads `$01A9` to `$05A9`, stack and screen, which is harmless; at `$DCxx` it
  wouldn't be (a read of `$DC0D` clears the CIA's interrupts).
- **A test that takes longer than its limit looks like a hang**: "timeout: no exit after 20000000 cycles". Run the program
  in x64sc without `-limitcycles` and with `-sounddev dump`, and read the log from the SID record (register `$1F`): the
  test had passed after 56 million cycles, and the next one failed. I had looked for an endless loop first. *Happened*
  (`crunch_unpack`, 2026-12-15).
- **Packing on the PC (ZX0's optimal parser) is slow for large files**: 28 s for 48 KB; with copies limited to 2,176
  bytes back (`--quick`) 1.5 s and 4 to 10 % bigger. The reference program in C takes 5 to 20 % less, and gives the same
  bytes as `cargo-c64/src/zx0.rs`. *Measured* (`cargo c64 pack`, five files).
- **Test programs in VICE can run side by side**: VICE counts the C64's cycles, so a busy PC makes a run slower but doesn't
  change what the program sees. All SDK cases on 12 threads: 7.8 instead of 21 minutes, the same 205 results; with the examples and
  picture tests side by side too, 5.5 minutes. What has to be separate is VICE's home and any file it writes. Pictures are only safe
  without warp: in warp mode VICE leaves out frames by the PC's clock (`vsync_should_skip_frame`), at `-speed 1000` never. *Measured*, S7c.
- **Own CPUs in WSL don't protect a test that measures time.** The QEMU cases that run alone, on CPUs 0 to 3 (`taskset`), with 8 busy
  loops on CPUs 4 to 11: 2 or 3 of 16 failed in each of three runs (`ktest-vice-*` over 60 s instead of 48, `ktest-smp-uefi`). WSL's CPUs
  are threads of Windows and share the real ones. So the SDK cases can't run while those do. *Measured*, 2026-12-15.
- **What a library does at the start can hang on something else entirely.** Every program had small letters because llvm-mos's
  `abort` uses `raise`, that uses `putchar`, and `char-conv` beside it has an `.init` with CHR$(14). With our own `abort` they
  were gone: 37 cases of the quick suite failed at once. Now c64-mem does it itself (`asm/start.s`, asked for with `EXTERN`
  in the link script). *Happened*, S7c; to look at: `llvm-objdump -d`, from `_start` to `main`.
- **The KERNAL can be off before `main` begins**: `mem::prepare!` runs at `.init.300`. Start code that calls the KERNAL
  belongs before that (`.init.250`), or it hangs. *Happened* with the same two instructions: four examples never started.
- **Measure the whole program early**: two crates that fit alone, with 16 KB of database and 20 KB of interface, didn't fit
  together. *Happened* (ADR 0056).
- **Keep 2 KB for the stack**: a test with two 600-byte buffers overwrote itself. And `mem::check_target` only looks at the
  stack pointer of the moment: a work area at `$B000` to `$CBFF` passed it, then deeper calls put their stack into the
  area; the panic message printed a sine table as text. *Happened* (`fx_sine`); the RAM under the KERNAL was the way out.
- **Checking a picture dot by dot needs VICE without its PAL filter**: `-VICIIfilter 0`; the stored PNGs are blurred, and two
  colours side by side mix. *Tested* (FLI checks: `VICEBOOT_LASTFRAME` gives the raw frame).
- **`pgrep -f "<words>"` inside `bash -lc '...'` finds its own shell**: a wait loop `while pgrep -f "xtask test quick"` never
  ends. Wait on a PID or a file instead. *Happened* (two waits from an earlier session ran for hours).
- **Test programs with `tests!` end high**: `fx_lines` ended at $A678, `fx_vectors` with the 3 KB of 3D tables at $B154; a canvas or work area
  placed after the program in one version overlapped it in the next (`check_target` panics, good). Split a big test
  program by subject (`fx_cube` beside `fx_vectors`) and read `__heap_start` in `llvm-nm`. And `xtask test qemu --only`
  takes one pattern: given twice, the last wins. *Happened* (ADR 0073).
- **A test entry's lateness must count across the picture's end**: on NTSC an entry at line 260 plus the usual 5 lines starts
  at line 2 of the next picture, and looked "early". *Happened* (`fx_fli`).

## A RAM disk under a journal: torn pages need marks (R3, 2026-12-21)

- A 1541 tells a torn sector by its checksum (READ ERROR); RAM has none. A page of 254 bytes in a 256-byte block with
  a mark in its first and its last spare byte, written in the order mark, page, mark with a new number each time,
  gives the same: different marks are a torn page. Without the check the host power-cut test fails at once (a
  database state that never was).
- In Rust for the 6502, `u32` file positions and `Result<File, _>` (a 17-byte channel inside) by value are expensive:
  the RAM disk's store was 3,350 bytes, 2,580 with one `ram_go(page, byte)` that seeks and one `ram_put` that writes.
  Building the `File` through `if .. { open } else { create }` in one `match` made it 44 bytes bigger, not smaller.
- Function pointers in a table set at open (not in a static's initializer) keep both kinds of code out of a program
  that uses only one: 8.2 KB less for a RAM-disk-only program, 37-61 bytes more for a drive-only one.
- Test programs end at `$D000` (llvm-mos's `ram` region, `$0801` + `$C7FF`); c64-data with the RAM disk and four
  tests needed about 53 KB, so they are two programs per expansion.
