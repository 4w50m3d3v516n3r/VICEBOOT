# ADR 0056: A user interface for business programs (`c64-ui`)

Status: **being built** (design from 2026-12-14). Done: the desk, a window, text, menus, boxes with
questions, the keyboard, the pointer and forms. The rest is a plan. **Open: a program with a database and forms doesn't fit
into the memory yet**, see below.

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
- **A form is a list of such fields**: `desk.form("New article", &mut [ui::field("Name", &mut item.name), ...])`. The code for
  editing exists once; for each type there are two small functions (show and read). A macro `form!` was planned, but this is
  short and declarative already, and a compiler explains mistakes in an array better than those in a macro.
- **Functions that wait and return an answer**: `ui::menu`, `ui::form`, `ui::ask`, `ui::confirm`, `ui::browse`. No event
  loop and no callbacks for events: a program reads from top to bottom, as a beginner expects.
- **Windows are placed by the crate**: a menu bar on top, one window for the content, one dialog box above it. A program
  gives titles and contents, not coordinates.
- **`ui::browse` shows each record as soon as it is read** and looks at the keyboard between two of them. The picture
  itself keeps the rows; in memory there are only their `Id`s (3 bytes each) and a list position for the top and one for
  the bottom, so going up and down reads only one new record.
- **A mistake is shown below the fields, and the cursor stays in the field**, with a text that says what is expected.
- **No `core::fmt` with its numbers and no panics with numbers in their message** inside the crate (notes: 4 to 12 KB).

### The pointer

- **No interrupt of its own**: the joystick, the mouse and the keyboard are read 60 times per second while a menu or a box
  waits. While the disk works, the pointer stands still (as in GEOS).
- **When to read the mouse**: the SID measures its position as two voltages, and the KERNAL's look at the keyboard
  disturbs that for 1.6 ms (1351 manual, 2.4). So it is read 40 lines, 2.5 ms, after the KERNAL's clock has gone on.
- **The mouse's button types**: it is a line of the keyboard. While it is down, keys are thrown away.
- **Not the manual's formula** for the movement: it halves the difference together with the bit that trembles, and loses
  dots. Halving the positions first doesn't (`ui_pointer` found it, its pointer was one dot off after three ways). A single dot
  can still be hidden by that bit for a moment, until it trembles the other way.
- **Hidden until somebody moves it**, so it isn't in the way of those who use the keyboard.

### Does it fit? Not yet

A rough inventory program, measured on 2026-12-14: one table on two drives, a form with four fields, a menu, a question, a simple
list. Available are about 50 KB ($0801 to $CC00), less 3 KB for the 12 blocks of `Memory`.

| Build | Bytes |
|---|---|
| as all programs are built now | 76,603 |
| `opt-level = "z"` instead of `"s"` | 77,313 |
| without overflow checks | 74,488 |
| without the texts of error messages (`panic_immediate_abort`) | 62,230 |
| without both | 60,649 |

What is in the last one: the database 20 KB, `c64-ui` 20 KB, the program itself with what the compiler has put into it 11 KB,
files and keyboard 5 KB. So at least 14 KB are missing even there.

The first draft of this ADR counted what the picture costs (nothing), but not the code. GEOS had the same amount of memory, and
was written in assembly, with parts that came from the disk. Both ways are open:

1. A build for finished programs without the texts of errors (14 KB). **Done:** `cargo c64 build --small` (ADR 0044,
   addendum). A program that stops then shows the address.
2. Repeated code as subroutines. **Done**, also in `--small` (ADR 0057): 52,557 bytes. The linker says
   1,358 bytes too many, and it doesn't count the stack and the 3 KB of `Memory`. Lists and the rest of the demo come on top:
   about 10 KB to go.
3. `c64-ui` itself smaller: keys as one byte, the edited text at a fixed place, no copies of tables and fields. **Done:** 44,074 bytes.
   The program can be linked now, and 3,928 bytes are free, plus 1 KB of stack. `Memory` needs 3 KB of them. So what is there fits, just,
   but lists and the rest of the demo don't yet.
   Next: the biggest parts of `c64-ui` and `c64-data` in assembly. First the text (`asm/text.s`: width, cutting into lines,
   letters into the strip; the font is assembly data, made by build.rs): 43,515 bytes, and a row of 24 letters takes 43,900
   cycles instead of 49,700.
   **The demo itself, measured 2026-12-15** (first draft of `c64-ui/examples/shop.rs`: articles and
   customers in `Database::open_on(&[8, 9], ..)`, two lists, a form for each, menus): with `--small` the linker finds it
   **4,224 bytes too big** for `$CC00`. And `Memory<12>` in `work()` would put 3 KB more onto the stack. Against `stock`
   (one table, one list, no form) the code grows by 13.8 KB:

   | What | Bytes |
   |---|---|
   | the forms (`Desk::form` 1,650, `Field::show` 1,079, `parse` 639, `parse_number` 557, `Form::store` 516, the rest) | about 6,900 |
   | `main`, with what the compiler put into it (both lists' closures, the `match`es) | +1,705 |
   | the list a second time, for `Customer` (`Records::step`, `shift`, `keep`, `List::go`) | about 1,650 |
   | the two form functions of the program | 1,173 |
   | more of `c64-data` (`catch::go`, `add`, `allocate`, ...) | about 1,300 |

   Ways out: (a) `Memory<4>` in the text screen at `$0400`, which is free while the desk is open (`data_browse` does it):
   3 KB less stack, if four blocks are enough for two tables on two drives; (b) the list without a type parameter (a table
   that describes the type, as in `c64-data`): about 1.5 KB; (c) smaller forms; (d) item 4.

   **Smaller SDK code: the demo fits** (2026-12-15, the owner chose this way). Each step measured with the linker on the
   demo, `--small`:

   | Step | Bytes less |
   |---|---|
   | The state of the list (`browse`: two places in it, the 14 `Id`s, the error, the dark row) at fixed places instead of a structure that the functions hand on; the type of the records only in a small function that loads one (`List::untyped`, `Id::last`/`cast`, hidden) | 2,256 |
   | Number to text and back in assembly (`c64-data/asm/number.s`, 93 + 238 bytes, instead of `parse_number`, `digits` and the 32-bit division) | 732 |
   | `ui::field` and `ui::checked` make a field through one function that isn't inlined: a `Field` built in place cost the program 80 bytes each | 584 |
   | The menus: where each title ends, kept when the bar is drawn, instead of adding up the widths again (`title_at`, `pull_down`); the open menu at fixed places | 603 |
   | A box's lines cut and drawn in one function; the buttons at constant places | 446 |
   | The form at fixed places (`FIELDS`, `COUNT`, `NOW`) | 390 |
   | The edited line drawn by `line.rs`, which has it at a fixed place (`Field::show`) | 156 |
   | Checking and storing a value of a form once for all types (`take`; types with `Drop` or more than 255 bytes keep the generic way) | 68 |
   | The list moves in place instead of being copied out of its `Cell` and back | 93 |

   Made it **bigger** (and were taken back): the width and letters of a field computed once when it is made (+76), two
   tables instead of a `match` that gives a number and a text (+46), the name of a key at a fixed place (+114), the
   common part of `browse` in one function that still returned a large `Result` (+320).

   Now the demo has 47,886 bytes and its variables end at `$CBF0`: 16 bytes below the line that `c64::run` checks at the
   start (1 KB for the stack). `cargo c64 build` finds the stack 600 bytes deep at most (ADR 0059). Its database lies in
   the text screen: `Desk::text_memory()` gives those 1 KB once, as a `Memory<4>`, safely, because the desk never gives the
   screen back. Four blocks are enough: the demo adds twelve records to two tables with indexes on two drives, sells,
   changes and removes (pictures with typed keys). 16 bytes are little: whatever the SDK gets in addition makes the
   demo's test fail, and then it has to become smaller again.
4. Loading parts when they are needed. A form doesn't need the database's code at the same moment and the other way round. But
   10 KB take 25 s with the KERNAL: only useful with the fast loader of S8.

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
| a menu with three entries opens and closes | 208,900 (0.2 s) |
| one entry further down | 58,100 (0.06 s) |
| a question opens and closes | 390,900 (0.4 s) |

The goal was to open a menu in under 0.1 s. It isn't reached: most of the time goes into the text of the entries.

What a box covers must fit into the 3 KB at $D400. So a question has at most 5 lines of text (about 190 letters).

## To be measured before this is accepted

- The inventory demo on two drives, when it fits: with 12 blocks of `Memory` and room for the stack.
- The memory each kind of field needs, for the table SPEC asks for.
- Whether the RAM under the I/O chips and at $FF40 is really free with `mem::prepare!`, `SidTune` and the database.
- How long a key takes in a form, and a row in `ui::browse`.
