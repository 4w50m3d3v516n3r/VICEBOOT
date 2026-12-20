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
- every character is written directly, without switching `$01` (about ten times faster);
- the 2 KB of the font aren't copied;
- the RAM under the KERNAL stays free for pictures of `c64-gfx`, SID tunes and parts of the program, which the desk
  forbids.

The cost: `$0400` is in use, so there is no `text_memory` for a database as on the desk. And `println!` must not be
used while the terminal is open. The 80 columns (T2) stay as planned, in bitmap mode.
