# ADR 0082: a second look for `c64-ui`, a terminal of panels (3270 / ISPF style), in 40 or 80 columns

Status: accepted, 2026-12-20. Owner: "let's add another gui implementation, that makes my apps look like this [an
ISPF 'Edit Entry Panel' in a 3270 emulator] like terminal applications." Asked about the screen, the owner chose:
both, the app chooses.
- **40 columns:** the C64's text mode;
- **80 columns:** bitmap mode with a font 4 dots wide.

## What makes the look

Taken from the picture, as a genre (full-screen terminal panels), not as a copy of any product:
- an **action bar** at the top, with pull-down menus, the hotkey letter marked;
- a dashed line;
- a centred **panel title**;
- **labels with dot leaders** (`Project . . .`), and **input fields shown as underscores** in another colour;
- notes in green;
- **options** marked with `/` or `_`;
- a **command line** (`Command ===>`);
- the **function-key bar** at the bottom: `F1=HELP F3=END F7=UP F8=DOWN`;
- colours on black: turquoise, green, blue, white, yellow, red, pink.

## Decision

### One library, two looks

`c64-ui` gets `ui::Terminal` beside `ui::Desk`. Apps use the same things in both:
- `Menu`, `Entry`;
- `Field`, `field`, `checked`, `choice`;
- `Row`.

A trait `ui::Screen` holds what both can do, so an app written as `fn app(ui: &mut impl Screen)` runs in either look:
- `choose(menus)`, `form(title, fields)`, `browse(...)`;
- `message`, `confirm`;
- `text(row, x, text)`, `window(title)`.

What only the terminal has is a method of `Terminal`:
- free panels: text, fields and options at a row and column;
- the command line, with commands typed there;
- the key bar;
- colours.

### The two screens

`Terminal::open(name, Columns::Forty | Columns::Eighty)`.

- **40 columns.**
  - Text mode, VIC bank 3: the screen at `$D000` (under the I/O chips), the font at `$F800` (under the KERNAL).
    Neither costs the program memory, the same places the desk uses.
  - The font is the C64's own lower-case set, copied from the character ROM at the start (nothing is committed),
    plus a few shapes of our own: the underscore line and box corners.
  - Every character has its own colour.
  - The key bar is one line: `F1 Help F3 End F7 Up F8 Down`.
- **80 columns.**
  - Bitmap mode, as the desk: the dots at `$E000`, the colours at `$D000`.
  - A font of our own, 4 × 8 dots, drawn for this crate: 96 ASCII characters plus the line shapes.
  - Two neighbouring characters share one cell of 8 × 8 dots, and so its two colours. Fields and labels start on even
    columns where the colour changes; the documentation shows it.
  - Drawing a character: 8 bytes, done in assembly for whole rows.
- 25 rows in both: action bar, line, title, 19 rows for the panel, a message row, the command line, the key bar.

### How people use it

As on a terminal:
- the cursor goes anywhere;
- Tab and Shift-Tab jump between fields, and the cursor keys move in the screen;
- Return sends the panel;
- the function keys act at once (F1–F8; on 80 columns the bar shows all eight);
- RUN/STOP is Cancel;
- F10 or the left arrow key goes to the action bar;
- a mouse or joystick moves the cursor, as on the desk.

Commands typed on the command line (`END`, `UP`, `DOWN`, `TOP`, `BOTTOM`, and the program's own) come back to the
program as text.

### Themes

`Theme`: the colours of label, field, note, title, bar, key bar and message.
- `Theme::TERMINAL`, the default: turquoise, green, blue, white;
- `Theme::GREEN`: a green screen, one colour on black;
- `Theme::AMBER`.

### With an expansion (ADR 0081)

What windows cover, panels kept ready and lists from the expansion work in both looks. A whole screen saves in about
2,000 bytes (40 columns) or 9,000 (80 columns).

## Alternatives

- **A new crate `c64-term`.** It would repeat forms, menus and lists, and apps couldn't switch looks. Rejected.
- **80 columns only, as in the picture.** Text mode is faster and has a colour per character; many C64 owners use a
  TV, where 4-dot letters are hard to read. Rejected by the owner's choice.
- **80 columns with sprites or interlace tricks.** Fragile and costly in time. Rejected.
- **A copy of the 3270 font, or IBM's panel layouts.** We draw our own font and use the style only.

## Addendum 1 (2026-12-20): 40 columns on the usual text screen, with the ROM's font

Before writing code we looked at the character ROM's lower-case set (scratch script, read only). It already has every
shape the look needs:
- lines ─ (64) and │ (93);
- corners ┌ ┐ └ ┘ (112, 110, 109, 125) and ├ ┤ (107, 115);
- a line at the bottom, which serves as the underscore of input fields (100);
- a tick ✓ (122).

So the 40-column terminal uses no copied or own font. It also uses no RAM under the chips:
- the screen is the usual one at `$0400` (VIC bank 0), and the font is the ROM's lower-case set, which the VIC sees
  there;
- the pointer's two sprites lie in the tape buffer at `$0380` and `$03C0`. `$0340` stays free for the program.
- What a menu or box covers is kept at `$D400`–`$DFFF`, as on the desk: 2 bytes per character (the code and its colour).

Why this is better than `$D000`/`$F800`:
- every character is written directly, without switching `$01` for it;
- the 2 KB of the font aren't copied;
- the RAM under the KERNAL stays free for pictures of `c64-gfx`, SID tunes and parts of the program, which the desk
  forbids.

The cost: `$0400` is in use, so there is no `text_memory` for a database as on the desk. And `println!` must not be
used while the terminal is open. The 80 columns (T2) stay as planned, in bitmap mode.

## Addendum 2 (2026-12-20): 80 columns

**The call.** `Terminal::open_wide(name)` next to `Terminal::open(name)`, not `open(name, Columns)`:
- a program that never calls `open_wide` gets none of its code (the font, the drawing routines);
- every other function is the same for both widths, with columns up to 79;
- `Terminal::columns()` says which width is open.

**The screen.** As planned:
- the desk's places: dots at `$E000`, cell colours at `$D000`, the pointer's sprites at `$FF40`/`$FF80`;
- what boxes cover is kept at `$D400`–`$DFFF`, 9 bytes for each cell of two characters. Boxes are 48 columns wide
  instead of 32.

**The font.**
- Our own, `font/term80.txt`: 4 × 8 dots, drawn as text. `build.rs` packs it into 512 bytes.
- Its letters are indexed by the screen codes of the ROM's lower-case set, so both widths share their tables of codes.
- `open_wide` unpacks it into the text screen at `$0400`, which the VIC doesn't show in bitmap mode. It goes line by
  line, with the dots in both halves of each byte, so one load serves a character in either half of a cell.

**The drawing.** All of a call is assembly: `asm/term80.s`, `c64_t80_draw`, with its arguments in a block of 9 bytes
at a fixed address.
- The first version did the switching of `$01` with `mem::with` and a closure in Rust. That cost 2,000 cycles a call
  around 311 cycles a character; now it is 470 a call.
- A whole row of 80 takes 26,000 cycles. The routine lets interrupts in after every cell, unless the caller keeps
  them out. Without that pause, the KERNAL's clock lost every other tick.
- What boxes cover, and the rows a list moves, are copied by `c64_term_copy` (`asm/term.s`) in both widths, switching
  `$01` itself. The 40-column terminal got 899 bytes smaller by it.

**Keeping 40 columns small.** A flag `WIDE`, set only by `open_wide`, is folded to false by fat LTO only after rustc
has decided what c64-ui inlines. So the inlined code of 40 columns has no `if wide()`:
- the column count is a stored byte;
- `Covered` keeps character columns;
- the conversions sit in functions marked `#[inline(never)]` (`term::clicked`, `Covered::size`).

**Measured** (fat LTO, opt-level "s"):

| | 40 columns | 80 columns |
|---|---|---|
| the example (`terminal` / `terminal_wide`) | 22,752 bytes | 26,205 bytes |
| a whole row of text | 2,888 cycles | 26,152 cycles |
| an empty row | 2,195 cycles | 9,963 cycles |

**Not done: a list with a database in 80 columns has no test yet.**
- A test program with 80 columns, `c64-data` and the test harness ends at `$D8A6`. The room below the stack ends at
  `$CC00`, so it is 3.2 KB too big.
- The 80-column parts of lists are the same calls as the rest of the terminal (`screen::codes`, `turn`, the click
  column `x / 4`), which `ui_term80` tests only for text.
- To be tested when code can wait in an expansion (O1), or with a database made on the PC and put on the test's disk,
  so that the program needs no code to write records.

**A finding along the way.** `c64-data` shows a text with a comma, or with a space at either end, in quotes, as CSV
does (`show_text`). Forms show it that way on the desk and in the terminal, and when such a field is changed, the
quotes become part of the value. This is older than the terminal and is fixed separately.

## Addendum 3 (2026-12-20): one program for both looks, `ui::Screen`

**What.** A trait `ui::Screen` with what the desk and the terminal both have: `window`, `text`, `rows`, `choose`,
`form`, `message`, `confirm`, `browse` and `memory`. A program written for `&mut impl Screen` runs in either look; its
`start` opens one and hands it on. What only one look has stays a method of that look (the terminal's notes, colours
and 80 columns; the desk's pointer and pictures).

**Decisions inside it.**
- `text` counts in dots in both, as a list's `Row` already did: `x / 8 + 1` is the terminal's column (`x / 4 + 1` in 80
  columns). One number works in both looks without the program asking which one it has. On the desk, a text that
  would begin beyond 255 dots is left out, as one beyond the terminal's row is.
- `memory` gives 1 KB for a database's blocks once: on the desk the text screen, which the bitmap leaves free; in the
  terminal a static of 1 KB, which only a program that calls `memory` links. The terminal shows the text screen (and in
  80 columns keeps its letters there), so it has nothing free to give.
- A trait with generic methods, not `dyn Screen`: a program uses one look, and the compiler makes only that one's code.
  The desk's shop became 194 bytes bigger (48,037; 47,843 before); where exactly was not taken apart.

**The shop in both looks from one file.** c64-ui's `Cargo.toml` names `examples/shop.rs` a second time, as the example
`shop_terminal`; the file asks `env!("CARGO_CRATE_NAME")` which one it is, in a `const`, so each program has only its
look. xtask (`SAME_FILE` in `c64examples.rs`) gives the second one its own picture and its own test.

**It had to get smaller.** The terminal's shop ended 532 bytes above the room below the stack, because of the 1 KB.
Two changes made room, measured at the end of the program's variables (`__heap_start`):
- `screen::shift` copied the screen and the colours in `for base in [SCREEN, COLORS]`: an array on the soft stack, a
  bounds check, a frame. Two calls of a small function: 186 bytes fewer.
- `run_command` put its four words for moving a list (`UP`, `DOWN`, `TOP`, `BOTTOM`) together in an array on the stack
  each time. A `static` table: 368 fewer (the function went from 748 to 444 bytes).

**A bug the picture showed.** `Row::value` emptied the line of text that the command line shares, so a list that
redrew a row while somebody typed a command lost what was typed (the first picture of `shop_terminal` showed
`Unknown command: 599.00sell`). It now writes behind that text and puts the line back, in one function for all types
(`value_at` with the type's `show`, which forms have anyway): 118 bytes fewer than the first version of the fix.

**Tests**: `ui_screen` (desk, terminal, `memory`) and `ui_screen80` run the same steps (`tests/src/ui_steps.rs`) in
each look, and check what `text` and `rows` put where. All three in one program were 1,328 bytes too big.

**Measured**: the desk's shop 48,037 bytes, `__heap_start` `$CC9E`; the terminal's 47,390 bytes, `$CCD2`
(the limit is `$CD00`).
