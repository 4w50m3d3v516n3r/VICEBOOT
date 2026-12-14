# ADR 0056: A user interface for business programs (`c64-ui`)

Status: **being built** (design from 2026-12-14). Done: the desk, a window, text, menus, boxes with
questions, all with the keyboard. The rest is a plan.

## The question

SPEC §6 asks for forms, menus, lists and dialogs, bound to the records of `c64-data`, so that somebody can write an
inventory program in an evening. Two things decide how:

1. **Memory.** A program with a database is big: the example `record_shelf` has 45,693 bytes, and about 47,000 fit.
   Part of that is Rust's formatting (`println!`), which programs with an interface don't need if the interface can show
   values by itself.
2. **The disk is slow.** A record of a list takes about 0.9 s on a 1541 (ADR 0055). A list that first reads a full
   screen would let people wait for 16 s.

The owner, 2026-12-14: memory is not really an issue, see GEOS, and the interface should be **nice and clean, just like GEOS**.

GEOS had the same 64 KB. It managed with a picture under the ROMs and with programs that load their parts from disk
when they need them. The first we can do at once (below), the second is the loader of S8.

## Decision

### The look: a desktop like that of GEOS, drawn by ourselves

- **A hires picture**, black on white: a menu bar with menus that drop down, windows with a striped title bar and
  a shadow, dialog boxes with buttons, a scroll bar, a patterned desk behind it all.
- **A proportional font of our own**, 9 lines high, about 900 bytes. Nothing is copied from GEOS: its fonts, icons and
  code are copyrighted.
- **A pointer** (a sprite), moved with a joystick in port 2 or a 1351 mouse in port 1. Everything also works with the
  keyboard alone, and each menu entry shows its key.

Where it lies, so that programs lose next to nothing:

| What | Where | Costs the program |
|---|---|---|
| 8,000 bytes of dots | $E000, under the KERNAL | nothing |
| the pointer's two shapes (inside, outline) | $FF40 and $FF80, behind the dots | nothing |
| 1,000 colours | $D000, RAM under the I/O chips: in this bank the VIC sees the RAM there | nothing |
| what a menu or dialog covers | $D400 to $DFFF, the rest of that RAM, 3 KB | nothing |
| the font | in the program | 960 bytes |

`Canvas::text` needs 3,100 cycles for a letter (ADR 0050), so 600 letters would take two seconds. Text for the interface is
therefore put together in a buffer for one row (9 lines of up to 40 bytes) and then written as whole bytes: no
reading under the KERNAL, no switching of memory, and the old text disappears at the same time.

(The first draft had the colours at $CC00. The compiler's stack is there: it grows down from $D000.)

### How programs use it

A crate `c64-ui`, as `c64::ui`.

- **Values, not widgets, are what a program talks about.** `ui::field("Price", &mut item.price)`: the type decides what
  appears. `Text` is a text field, numbers, `Money` and `Date` accept only what fits them, `bool` is a checkbox, an
  `enum` of one's own a choice. This uses `c64_data::Field`, which can already show every type and read it again, so
  the same code serves `export`, `import` and forms.
- **A form is a list of such fields**, worked on through one `dyn` trait: the code for editing exists once, not once for
  each type or form. `ui::form!` is the declarative way to write it.
- **Functions that wait and return an answer**: `ui::menu`, `ui::form`, `ui::ask`, `ui::confirm`, `ui::browse`. No event
  loop and no callbacks for events: a program reads from top to bottom, as a beginner expects.
- **Windows are placed by the crate**: a menu bar on top, one window for the content, one dialog box above it. A program
  gives titles and contents, not coordinates.
- **`ui::browse` shows each record as soon as it is read** and looks at the keyboard between two of them. The picture
  itself keeps the rows; in memory there are only their `Id`s (3 bytes each) and a list position for the top and one for
  the bottom, so going up and down reads only one new record.
- **A mistake is shown below the fields, and the cursor stays in the field**, with a text that says what is expected.
- **No `core::fmt` with its numbers and no panics with numbers in their message** inside the crate (notes: 4 to 12 KB).

## Alternatives

- **Objects for each widget with events**, as on a PC: every program needs a loop that distributes events, and each widget
  its own code and memory. Too big here, and harder to begin with.
- **A form generated from `table!` alone**: the least to write, but field names such as `in_stock` as labels, and no way
  to leave a field out. It can be added on top of the fields.
- **Text mode with own characters for frames**: smaller and several times as fast, and the first plan here. But letters all have
  the same width and everything sits on a grid of 8 dots: not the look the owner wants.
- **Any number of windows that overlap and can be moved**: each needs a copy of what is behind it. GEOS's applications
  have one window area too, with menus and dialog boxes above it.

## Measured (PAL, screen and KERNAL on, clock cycles)

| | first version | now |
|---|---|---|
| `Desk::open` | 334,100 | 196,400 |
| `window`, 37 columns, 170 lines | 514,100 | 156,700 |
| an empty row of the window | 20,600 | 20,200 |
| a row with 24 letters | 52,100 | 49,700 |

So a letter needs 1,200 cycles instead of the 3,100 of `Canvas::text`, and a window full of text two thirds of a second.
The first version had the loops for areas, the shadow and the empty strip in Rust.

| With the keyboard (`ui_menu`) | |
|---|---|
| a menu with three entries opens and closes | 198,500 (0.2 s; 240,100 when each line switched the memory) |
| one entry further down | 51,800 (0.05 s) |
| a question opens and closes | 390,900 (0.4 s) |

The goal was to open a menu in under 0.1 s. It isn't reached: most of the time goes into the text of the entries.

What a box covers must fit into the 3 KB at $D400. So a question has at most 5 lines of text (about 190 letters).

## To be measured before this is accepted

- The size of a program with a database, a form and a list. The goal: the inventory demo on two drives fits, with 12 blocks
  of `Memory` and 2 KB for the stack.
- The memory each kind of field needs, for the table SPEC asks for.
- Whether the RAM under the I/O chips and at $FF40 is really free with `mem::prepare!`, `SidTune` and the database.
- The pointer: none of it is written yet.
- How long a key takes in a form, and a row in `ui::browse`.
