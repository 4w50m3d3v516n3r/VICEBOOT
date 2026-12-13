//! Text on the screen: [`println!`](crate::println), colours, cursor, and
//! [`read_line`] for what somebody types.
//!
//! The C64's text screen has 25 rows of 40 characters. Columns count from 0
//! (left) to 39, rows from 0 (top) to 24. Text appears at the **cursor**, which
//! moves along; at the bottom the screen scrolls up.
//!
//! ```ignore
//! screen::clear();
//! screen::set_text_color(Color::Yellow);
//! screen::move_to(10, 12);
//! let lives = 3;
//! print!("Lives: {lives}");
//! ```
//!
//! # Which characters there are
//!
//! Letters, digits and the usual punctuation, `£`, `↑` and `←`. The C64's
//! character set has no `{`, `}`, `~`, backtick or accented letters: you get a
//! `?` for them, and `£` for a backslash. If you switch to the C64's other
//! character set (capitals and graphics), small letters appear as capitals.
//!
//! # How it works, and its limits
//!
//! The screen is 1000 bytes of memory, one per character, and the **colour RAM**
//! holds the colour of each ([`color_ram`]). The functions here
//! write straight into both, without the KERNAL (the C64's built-in operating
//! system), so they also work when it is switched off. They find the screen
//! where the VIC is looking for it, also after
//! [`VideoLayout::apply`](crate::mem::VideoLayout::apply), if the processor can see
//! that memory (not below the chips at `$D000`, and not below the KERNAL at `$E000`
//! while it is switched in). Don't call them from interrupt handlers.

use core::fmt;

use c64_kernal::keyboard::{self, Key};
use c64_mem::{Area, VideoLayout, ZeroPage};
use c64_sys::color_ram;
use c64_sys::vic::Color;

/// Characters per row.
///
/// ```ignore
/// let title = "SPACE TAXI";
/// screen::move_to((screen::COLUMNS - title.len() as u8) / 2, 3); // in the middle of row 3
/// println!("{title}");
/// ```
pub const COLUMNS: u8 = 40;
/// Rows on the screen.
///
/// ```ignore
/// screen::move_to(0, screen::ROWS - 1); // the last row
/// print!("Lives: 3");
/// ```
pub const ROWS: u8 = 25;

const CELLS: u16 = COLUMNS as u16 * ROWS as u16;

// Ordinary RAM: only the volatile cell of ZeroPage is wanted here.
/// The cursor's column (0-39) and row. Row 25 is behind the last character: the screen
/// scrolls when the next one comes.
static COLUMN: ZeroPage<u8> = ZeroPage::new(0);
static ROW: ZeroPage<u8> = ZeroPage::new(0);
static TEXT_COLOR: ZeroPage<Color> = ZeroPage::new(Color::LightBlue);
/// Anything printed? Then the cursor belongs below it when BASIC comes back.
static USED: ZeroPage<bool> = ZeroPage::new(false);

/// The screen's address.
fn base() -> u16 {
    let s = VideoLayout::current().screen();
    // Scrolling reads the screen, so it has to be visible to the processor.
    let visible = s < 0xD000 || (s >= 0xE000 && c64_mem::current().e000() == Area::Ram);
    assert!(visible, "c64::screen: the processor can't see a screen at $D000-$DFFF, and one at $E000-$FFFF only without the KERNAL: mem::prepare!(mem::Config::Io)");
    s
}

/// The screen code of an ASCII character in the character set the VIC shows now.
const fn screen_code(c: u8, capitals_only: bool) -> u8 {
    match c {
        b'a'..=b'z' => c - 0x60,
        b'A'..=b'Z' if capitals_only => c - 0x40,
        b' '..=b'?' | b'A'..=b'Z' => c,
        // \ is a pound sign, ^ an arrow: as on the C64's keyboard.
        b'@' | b'['..=b'^' => c - 0x40,
        b'_' => 0x64,
        b'|' => 0x5D,
        _ => b'?',
    }
}

/// The screen code of a character with more than one byte, from its bytes on.
fn special_code(rest: &[u8]) -> u8 {
    match rest {
        [0xC2, 0xA3, ..] => 0x1C,       // £
        [0xE2, 0x86, 0x91, ..] => 0x1E, // ↑
        [0xE2, 0x86, 0x90, ..] => 0x1F, // ←
        _ => b'?',
    }
}

/// Empties the screen and puts the cursor into the top left corner. The
/// characters printed from now on have the colour of [`set_text_color`].
///
/// ```ignore
/// screen::clear();
/// ```
pub fn clear() {
    let base = base();
    // SAFETY: the 1000 cells of the screen.
    unsafe { (base as *mut u8).write_bytes(b' ', CELLS as usize) };
    color_ram::fill(TEXT_COLOR.get());
    COLUMN.set(0);
    ROW.set(0);
    USED.set(true);
}

#[inline(always)]
fn poke(a: u16, v: u8) {
    // SAFETY: a screen cell (callers keep to base() + 0..1000).
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

/// The colour of everything printed from now on. What is on the screen
/// already keeps its colour.
///
/// ```ignore
/// screen::set_text_color(Color::Green);
/// println!("All right.");
/// ```
pub fn set_text_color(c: Color) {
    TEXT_COLOR.set(c);
}

/// Moves the cursor: the next character goes to `column` (0–39) and `row`
/// (0–24).
///
/// Panics if that is outside the screen.
///
/// ```ignore
/// screen::move_to(0, 24); // the start of the last row
/// print!("Press fire");
/// ```
pub fn move_to(column: u8, row: u8) {
    assert!(column < COLUMNS, "screen::move_to: the column must be 0 to 39");
    assert!(row < ROWS, "screen::move_to: the row must be 0 to 24");
    COLUMN.set(column);
    ROW.set(row);
}

/// The number of a place on the screen: `column` (0–39) and `row` (0–24), counted from the top
/// left corner, row by row. It is the same for the character and for its colour.
///
/// Panics if that is outside the screen (in a `const`: the program doesn't compile).
///
/// ```ignore
/// // A red star in column 10 of row 3. The screen begins at $0400.
/// const PLACE: u16 = screen::cell(10, 3);
/// mem::ram_write(0x0400 + PLACE, b'*');
/// color_ram::write(PLACE, Color::Red);
/// ```
#[inline]
pub const fn cell(column: u8, row: u8) -> u16 {
    assert!(column < COLUMNS, "screen::cell: the column must be 0 to 39");
    assert!(row < ROWS, "screen::cell: the row must be 0 to 24");
    row as u16 * COLUMNS as u16 + column as u16
}

/// Where the next character goes: (column, row).
///
/// After a character in the last column this is the start of the next row; after
/// one in the bottom right corner the row is 25, and the screen scrolls up when
/// the next character comes.
///
/// ```ignore
/// let (column, row) = screen::cursor();
/// ```
pub fn cursor() -> (u8, u8) {
    (COLUMN.get(), ROW.get())
}

/// Moves everything up by one row; the last row becomes empty.
fn scroll_up(base: u16) {
    const W: u16 = COLUMNS as u16;
    // SAFETY: the screen and colour RAM, 24 of 25 rows; both are visible (base() checked
    // the screen, this crate's programs have the I/O in).
    unsafe {
        c64_mem::copy_down(base, base + W, CELLS - W);
        c64_mem::copy_down(0xD800, 0xD800 + W, CELLS - W);
    }
    for i in CELLS - W..CELLS {
        poke(base + i, b' ');
        color_ram::write(i, TEXT_COLOR.get());
    }
}

/// Prints text at the cursor. `\n` starts a new row.
///
/// [`print!`](crate::print) does the same and can also print numbers and other
/// values. A program that only ever prints fixed text with this function is
/// several KB smaller, because it doesn't need Rust's number formatting.
///
/// ```ignore
/// screen::print("GAME OVER\n");
/// ```
pub fn print(text: &str) {
    print_bytes(text.as_bytes());
}

/// [`print`] for UTF-8 bytes: cheaper than `char`s, which have 32 bits.
#[inline(never)]
pub(crate) fn print_bytes(text: &[u8]) {
    let base = base();
    // $1000 and $9000: the character ROM's set without small letters.
    let capitals_only = VideoLayout::current().chars() & 0x7FFF == 0x1000;
    let color = TEXT_COLOR.get();
    let (mut column, mut row) = cursor();
    let mut at = row as u16 * COLUMNS as u16 + column as u16;
    for (i, &c) in text.iter().enumerate() {
        let code = match c {
            b'\n' => 0,
            0..=0x7F => screen_code(c, capitals_only),
            // The further bytes of a character that is done already.
            0x80..=0xBF => continue,
            // get: no panic with numbers in its message, see print_number.
            _ => special_code(text.get(i..).unwrap_or(&[])),
        };
        if row == ROWS {
            scroll_up(base);
            row -= 1;
            at -= COLUMNS as u16;
        }
        if c == b'\n' {
            at += (COLUMNS - column) as u16;
            column = COLUMNS;
        } else {
            poke(base + at, code);
            color_ram::write(at, color);
            at += 1;
            column += 1;
        }
        if column == COLUMNS {
            column = 0;
            row += 1;
        }
    }
    COLUMN.set(column);
    ROW.set(row);
    USED.set(true);
}

/// Prints a byte as two hexadecimal digits: 255 is `FF`. `print!("{:02X}", byte)` does the same,
/// but this one doesn't need Rust's number formatting, which takes several KB.
///
/// It also prints **BCD** numbers, which have one decimal digit in each half of a byte. Many games
/// count their points that way, because the 6502 can add such numbers directly.
///
/// ```ignore
/// screen::print_hex(0xD0); // D0
/// screen::print_hex(0x20); // 20
/// ```
pub fn print_hex(byte: u8) {
    let digit = |d: u8| if d < 10 { b'0' + d } else { b'A' - 10 + d };
    print_bytes(&[digit(byte >> 4), digit(byte & 15)]);
}

/// Text as the numbers of its characters in the C64's character set with small letters, its
/// **screen codes**. For everything that writes into the screen's memory itself.
///
/// `add` is added to each of them. With 128 you get the characters with inverted colours, and
/// with 64, 128 and 192 the other backgrounds of [`Mode::ExtendedColorText`](c64_sys::vic::Mode).
///
/// Panics if the length is wrong or a character is not ASCII (in a `const`: the program doesn't
/// compile).
///
/// ```ignore
/// const MENU: [u8; 6] = screen::codes(" MENU ", 128); // dark on a light bar
/// mem::ram_copy_in(0x0400 + screen::cell(17, 0), &MENU);
/// ```
pub const fn codes<const N: usize>(text: &str, add: u8) -> [u8; N] {
    let text = text.as_bytes();
    assert!(text.len() == N, "screen::codes: the array must have as many places as the text has characters");
    let mut codes = [0; N];
    let mut i = 0;
    while i < N {
        assert!(text[i].is_ascii(), "screen::codes: only letters, digits and signs that ASCII has");
        codes[i] = screen_code(text[i], false).wrapping_add(add);
        i += 1;
    }
    codes
}

/// Draws a block of characters: a title, a frame, a big letter. `codes` has the characters
/// ([screen codes](codes)), row by row, `width` in each. `color` says which colour a
/// character has: a function that gets its code.
///
/// The cursor stays where it is. Panics if the block doesn't fit on the screen there.
///
/// ```ignore
/// // A house of 4 x 3 characters, from the built-in ones.
/// static HOUSE: [u8; 12] = screen::codes("/--*I[]II[]I", 0);
/// screen::draw_block(18, 10, 4, &HOUSE, |code| match code {
///     0x1B | 0x1D => Color::Yellow, // [ and ]: a window
///     _ => Color::Brown,
/// });
/// ```
///
/// With many colours a table is faster: `|code| COLORS[code as usize]`.
pub fn draw_block(column: u8, row: u8, width: u8, codes: &[u8], color: impl Fn(u8) -> Color) {
    assert!(width > 0 && codes.len() as u16 % width as u16 == 0, "screen::draw_block: the last row of the block is not complete");
    let height = codes.len() as u16 / width as u16;
    assert!(column as u16 + width as u16 <= COLUMNS as u16, "screen::draw_block: the block is too wide for this column");
    assert!(row as u16 + height <= ROWS as u16, "screen::draw_block: the block is too high for this row");
    let base = base();
    let mut at = row as u16 * COLUMNS as u16 + column as u16;
    for line in codes.chunks_exact(width as usize) {
        for (at, &code) in (at..).zip(line) {
            poke(base + at, code);
            color_ram::write(at, color(code));
        }
        at += COLUMNS as u16;
    }
    USED.set(true);
}

/// One line of text that runs from the right to the left, without an end: the demo scene's
/// favourite. Its colours are yours, see [`color_ram`].
///
/// ```ignore
/// let mut news = screen::Scroller::new("PRESS FIRE TO START ...   ", 24); // in the last row
/// while !joystick::port2().fire() {
///     vic::wait_frames(6);
///     news.step();
/// }
/// ```
pub struct Scroller {
    text: &'static str,
    /// The next character that comes in.
    next: usize,
    row: u8,
    fine: u8,
}

impl Scroller {
    /// A scroller in this row (0–24). It starts with what is there now. After the end of the text
    /// it begins again: put some spaces there.
    ///
    /// ```ignore
    /// static HELLO: &str = "Hello, world! This is a Commodore 64 ...          ";
    /// let mut scroller = screen::Scroller::new(HELLO, 12);
    /// ```
    pub const fn new(text: &'static str, row: u8) -> Scroller {
        assert!(!text.is_empty(), "Scroller::new: the text is empty");
        assert!(row < ROWS, "Scroller::new: the row must be 0 to 24");
        Scroller { text, next: 0, row, fine: 7 }
    }

    /// Moves the row by one character, and the next one comes in on the right.
    ///
    /// ```ignore
    /// let mut scroller = screen::Scroller::new("Hello!   ", 24);
    /// for _ in 0..40 {
    ///     scroller.step(); // faster than you can read it
    /// }
    /// ```
    pub fn step(&mut self) {
        let start = base() + self.row as u16 * COLUMNS as u16;
        // SAFETY: one row of the screen, and it is visible (see `base`).
        unsafe { c64_mem::copy_down(start, start + 1, COLUMNS as u16 - 1) };
        let text = self.text.as_bytes();
        let rest = text.get(self.next..).unwrap_or(&[]);
        let c = rest.first().copied().unwrap_or(b' ');
        let capitals_only = VideoLayout::current().chars() & 0x7FFF == 0x1000;
        let code = if c < 0x80 { screen_code(c, capitals_only) } else { special_code(rest) };
        poke(start + COLUMNS as u16 - 1, code);
        // Behind this character, which can have more than one byte.
        self.next += 1;
        while matches!(text.get(self.next), Some(0x80..=0xBF)) {
            self.next += 1;
        }
        if self.next >= text.len() {
            self.next = 0;
        }
        USED.set(true);
    }

    /// Moves the text by 1 to 8 dots, for smooth scrolling. Call it once per frame when the raster
    /// beam is not in the row.
    ///
    /// It gives you the number for [`vic::set_scroll_x`](c64_sys::vic::set_scroll_x). That moves
    /// the whole screen, so a raster interrupt switches it on above this row and off below. The
    /// example `scroll_text` is a complete program.
    ///
    /// ```ignore
    /// let mut scroller = screen::Scroller::new("Smooth as silk ...   ", 24);
    /// loop {
    ///     vic::wait_line(251);
    ///     vic::set_scroll_x(scroller.advance(2)); // here the whole screen trembles
    /// }
    /// ```
    pub fn advance(&mut self, dots: u8) -> u8 {
        assert!(dots >= 1 && dots <= 8, "Scroller::advance: 1 to 8 dots");
        if dots > self.fine {
            self.step();
            self.fine += 8;
        }
        self.fine -= dots;
        self.fine
    }
}

/// Prints a number without `core::fmt`. For the error screen: it is in every
/// program, and the formatting code would be, too (6 KB).
pub(crate) fn print_number(mut n: u32) {
    let mut digits = [b' '; 10];
    let mut first = digits.len();
    for (i, d) in digits.iter_mut().enumerate().rev() {
        *d = b'0' + (n % 10) as u8;
        n /= 10;
        first = i;
        if n == 0 {
            break;
        }
    }
    print_bytes(digits.get(first..).unwrap_or(&[]));
}

/// Lets somebody type a text, with a blinking cursor, until RETURN. INST/DEL deletes the last
/// character. Not more than fits into `buffer` can be typed.
///
/// The text appears at the cursor, in the colour of [`set_text_color`]. Afterwards a new row
/// begins.
///
/// ```ignore
/// print!("Your name: ");
/// let mut buffer = [0; 10]; // 10 characters at most
/// let name = screen::read_line(&mut buffer);
/// println!("Hello, {name}!");
/// ```
///
/// For a number, let Rust look at the text:
///
/// ```ignore
/// let mut buffer = [0; 3];
/// match screen::read_line(&mut buffer).parse::<u8>() {
///     Ok(age) => println!("Next year: {}", age as u16 + 1),
///     Err(_) => println!("That is not a number from 0 to 255"),
/// }
/// ```
///
/// Keys typed before this call count, too: [`keyboard::clear`]
/// forgets them.
pub fn read_line(buffer: &mut [u8]) -> &str {
    let base = base();
    let mut n = 0;
    let mut frame = 0u8;
    loop {
        // Behind the last character of the screen: the cursor needs a row.
        if ROW.get() == ROWS {
            scroll_up(base);
            ROW.set(ROWS - 1);
        }
        let at = ROW.get() as u16 * COLUMNS as u16 + COLUMN.get() as u16;
        // The cursor: a space with inverted colours, half of the time.
        let visible = frame & 31 < 16;
        poke(base + at, if visible { 0xA0 } else { 0x20 });
        color_ram::write(at, TEXT_COLOR.get());
        c64_sys::vic::wait_frames(1);
        frame = frame.wrapping_add(1);
        let Some(key) = keyboard::key() else { continue };
        frame = 0;
        poke(base + at, 0x20);
        match key {
            Key::Return => break,
            Key::Delete if n > 0 => {
                n -= 1;
                // Back over the end of a row, too.
                let at = at - 1;
                poke(base + at, 0x20);
                COLUMN.set((at % COLUMNS as u16) as u8);
                ROW.set((at / COLUMNS as u16) as u8);
            }
            Key::Char(c) if c.is_ascii() => {
                if let Some(b) = buffer.get_mut(n) {
                    *b = c as u8;
                    n += 1;
                    print_bytes(&[c as u8]);
                }
            }
            _ => {}
        }
    }
    print_bytes(b"\n");
    // ASCII only, see above.
    core::str::from_utf8(buffer.get(..n).unwrap_or(&[])).unwrap_or("")
}

/// The screen as a target for `write!` and for functions that want a
/// [`core::fmt::Write`], like [`mem::report`](crate::mem::report).
///
/// ```ignore
/// mem::report(mem::current(), &mut screen::Screen).unwrap();
/// ```
pub struct Screen;

impl fmt::Write for Screen {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        print(s);
        Ok(())
    }
}

/// For the macros: fixed text without the formatting code.
#[doc(hidden)]
#[inline(always)]
pub fn print_args(a: fmt::Arguments) {
    if let Some(s) = a.as_str() {
        print(s);
    } else {
        let _ = fmt::Write::write_fmt(&mut Screen, a);
    }
}

/// Puts BASIC's cursor below our text, so that `READY.` doesn't land in it.
pub(crate) fn leave_to_basic() {
    if USED.get() {
        let (column, row) = cursor();
        let row = if column == 0 { row.saturating_sub(1) } else { row };
        // SAFETY: the KERNAL's cursor column and row; it starts with a new
        // line, which works out everything else from them.
        unsafe {
            core::ptr::write_volatile(0xD3 as *mut u8, 0);
            core::ptr::write_volatile(0xD6 as *mut u8, row.min(ROWS - 1));
        }
    }
}

/// Prints text and values on the C64's screen, at the cursor, like `print!`
/// on a PC. See [`screen`](crate::screen) for colours and positions.
///
/// ```ignore
/// let score = 1200;
/// print!("Score: {score}");
/// print!("Score: {:05}", score); // always 5 digits: 01200
/// ```
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => { $crate::screen::print_args(format_args!($($arg)*)) };
}

/// Like [`print!`], and starts a new row afterwards.
///
/// ```ignore
/// println!("Hello");
/// println!();
/// println!("2 + 3 = {}", 2 + 3);
/// ```
#[macro_export]
macro_rules! println {
    () => { $crate::screen::print("\n") };
    ($($arg:tt)*) => { $crate::screen::print_args(format_args!("{}\n", format_args!($($arg)*))) };
}
