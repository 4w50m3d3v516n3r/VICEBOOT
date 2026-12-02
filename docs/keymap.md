# VICEBOOT keyboard mapping

Two mappings, selectable in the settings menu (F12 > Keyboard). Source of truth:
`shared/c64keymap/src/lib.rs`. Its tests check the C64 matrix and every symbolic character
against the KERNAL's own keyboard decode tables (`c64-rom-src/kernal/editor.3.s`).

The keys work the same on PS/2 and USB keyboards (both deliver USB HID usage codes).

## Positional (default)

A PC key presses the C64 key **at the same place**, no matter what is printed on it. That's the
mapping C64 software (games, demos, editors) expects. The layout of your PC keyboard
(US, German, ...) doesn't matter: the key next to `1` is always the C64 `←`.

| C64 key | PC key (US label / German label) |
|---|---|
| `←` | `` ` `` / `^` (left of 1) |
| `1`–`0` | `1`–`0` |
| `+` | `-` / `ß` |
| `-` | `=` / `´` |
| `£` | Insert |
| CLR/HOME | Home |
| INST/DEL | Backspace |
| CTRL | Tab |
| `Q`…`P` | `Q`…`P` (by position: German `Z` key = C64 `Y`) |
| `@` | `[` / `Ü` |
| `*` | `]` / `+` |
| `↑` | `\` (US only) |
| RESTORE | Page Up |
| RUN/STOP | Escape |
| SHIFT LOCK | Caps Lock |
| `A`…`L` | `A`…`L` |
| `:` | `;` / `Ö` |
| `;` | `'` / `Ä` |
| `=` | `#` (ISO keyboards, left of Enter), or End |
| RETURN | Enter, keypad Enter |
| C= (Commodore) | left Ctrl |
| left SHIFT / right SHIFT | left Shift / right Shift |
| `Z`…`M`, `,` `.` `/` | `Z`…`M`, `,` `.` `/` (US) / `-` (German) |
| SPACE | Space |
| CRSR ↓ / CRSR → | Cursor down / Cursor right |
| CRSR ↑ / CRSR ← | Cursor up / Cursor left (the C64 types SHIFT + CRSR ↓/→) |
| F1 F3 F5 F7 | F1 F3 F5 F7 |
| F2 F4 F6 F8 | F2 F4 F6 F8 (the C64 types SHIFT + F1/F3/F5/F7) |

Not used by the C64: right Ctrl, Alt, AltGr, Windows keys, Menu, F9–F12, Page Down, Delete, the
keypad except Enter, and the ISO `<>` key. F12 opens the settings menu (Phase 10; the key is configurable in Keyboard > Menu key). In the menu: cursor keys, RETURN = select, Esc (RUN/STOP) = back, F12 = close, PgUp/PgDn/Home/End, a letter jumps to the next item starting with it; joystick up/down/fire and the mouse work as well.

## Symbolic

The **character printed on your PC key** is typed on the C64, with whatever SHIFT the C64 needs.
For example, German `Shift+0` is `=`: the C64 gets an unshifted `=`. Supported layouts: US and
German (more can be added in `pc_char`). Keys that don't produce a character (cursor keys, F-keys,
RETURN, RUN/STOP, ...) work as in the positional mapping. Characters the C64 doesn't have
(`§`, `{`, `ä`, ...) do nothing.

| Character | C64 key |
|---|---|
| `a`–`z`, `0`–`9`, `+ - . : @ , * ; = /`, `£`, space | the key itself |
| `A`–`Z` | SHIFT + letter |
| `! " # $ % & ' ( )` | SHIFT + `1`…`9` |
| `< > ?` | SHIFT + `,` `.` `/` |
| `[` `]` | SHIFT + `:` `;` |
| `^` | `↑` |
| `_` | `←` |

German specifics: `@` = AltGr+Q, `[` `]` = AltGr+8 / AltGr+9, `<` `>` = the ISO `<>` key.

## Checking it on a real PC

Boot `out/viceboot-debug.img`. After the boot report, every key press shows the C64 key it maps
to (positional), e.g. `key Escape down -> C64 RUN/STOP (Ps2, usage 0x29)`.
