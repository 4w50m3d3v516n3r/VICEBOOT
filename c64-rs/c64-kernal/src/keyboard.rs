//! Which keys somebody presses.
//!
//! ```ignore
//! println!("Press any key");
//! keyboard::wait_key();
//! ```
//!
//! 60 times per second the KERNAL looks at the keyboard and puts newly pressed keys into a
//! small buffer (10 keys). [`key`] takes the next one out. So no key is lost while your
//! program is busy, but old keys can wait there: [`clear`] forgets them, for example before
//! a question that somebody could answer by accident.
//!
//! For steering in a game, this is how to do it:
//!
//! ```ignore
//! let mut x = 160;
//! loop {
//!     vic::wait_frames(1);
//!     match keyboard::key() {
//!         Some(Key::Left) => x -= 2,
//!         Some(Key::Right) => x += 2,
//!         _ => {}
//!     }
//!     vic::set_sprite_pos(Sprite::S0, x, 120);
//! }
//! ```
//!
//! # Good to know
//!
//! - Only the cursor keys, the space bar and INST/DEL repeat while you hold them.
//!   [`set_repeat`] changes that.
//! - A joystick in port 1 shares its wires with the keyboard and types nonsense. Players
//!   use port 2.
//! - In VICE, some C64 keys are elsewhere on your PC's keyboard: RUN/STOP is Escape, the
//!   C= key is the left Ctrl key, CTRL is Tab.
//! - Without the KERNAL (`mem::prepare!(mem::Config::Io)`) nobody looks 60 times per
//!   second. [`key`] looks itself then: call it once per frame.

use c64_mem::{Area, current, without_irqs};

use crate::{petscii, raw, read, write};

/// A key, or a key together with SHIFT: what the person meant.
///
/// ```ignore
/// match keyboard::wait_key() {
///     // Steering
///     Key::Up | Key::Down | Key::Left | Key::Right => println!("One step"),
///     Key::Char(' ') => println!("Fire!"),
///     Key::F(1) => println!("Help"),
///     Key::F(n) => println!("Function key {n}"),
///     // Typing
///     Key::Char(c) => println!("The character {c}"),
///     Key::Return => println!("Done"),
///     Key::Delete | Key::Insert => println!("Change the text"),
///     Key::Home | Key::Clear => println!("Back to the beginning"),
///     // The rest
///     Key::Stop | Key::Run => println!("The end"),
///     Key::Other(code) => println!("PETSCII code {code}"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// A letter, a digit, a sign or the space. With SHIFT, letters are capitals.
    Char(char),
    /// RETURN.
    Return,
    /// INST/DEL: delete the character before the cursor.
    Delete,
    /// SHIFT and INST/DEL: insert a space.
    Insert,
    /// Cursor up.
    Up,
    /// Cursor down.
    Down,
    /// Cursor left.
    Left,
    /// Cursor right.
    Right,
    /// CLR/HOME: to the top left corner.
    Home,
    /// SHIFT and CLR/HOME: empty the screen.
    Clear,
    /// The function keys: 1 to 8 (2, 4, 6 and 8 with SHIFT).
    F(u8),
    /// RUN/STOP.
    Stop,
    /// SHIFT and RUN/STOP.
    Run,
    /// Anything else, as its PETSCII code: colours (CTRL and a digit), graphic
    /// characters (C= and a letter).
    Other(u8),
}

impl Key {
    /// The key for a code from the KERNAL ([`raw::getin`]).
    ///
    /// ```ignore
    /// assert_eq!(Key::from_petscii(0x11), Key::Down);
    /// ```
    pub const fn from_petscii(code: u8) -> Key {
        match code {
            0x0D | 0x8D => Key::Return,
            0x14 => Key::Delete,
            0x94 => Key::Insert,
            0x91 => Key::Up,
            0x11 => Key::Down,
            0x9D => Key::Left,
            0x1D => Key::Right,
            0x13 => Key::Home,
            0x93 => Key::Clear,
            // F1, F3, F5, F7, then F2, F4, F6, F8.
            0x85..=0x88 => Key::F((code - 0x85) * 2 + 1),
            0x89..=0x8C => Key::F((code - 0x89) * 2 + 2),
            0x03 => Key::Stop,
            0x83 => Key::Run,
            0x5C => Key::Char('£'),
            0x5E => Key::Char('↑'),
            0x5F => Key::Char('←'),
            _ => match petscii::to_ascii(code) {
                Some(c) => Key::Char(c as char),
                None => Key::Other(code),
            },
        }
    }
}

/// The KERNAL's number of keys in the buffer.
const WAITING: u16 = 0xC6;

/// The next key somebody has typed, or `None`. Doesn't wait.
///
/// ```ignore
/// if let Some(Key::F(1)) = keyboard::key() {
///     println!("Help!");
/// }
/// ```
pub fn key() -> Option<Key> {
    match next_code() {
        0 => None,
        code => Some(Key::from_petscii(code)),
    }
}

/// The same as the KERNAL's code, 0 for none: a [`Key`] has 5 bytes, and comparing them takes much more code.
#[doc(hidden)]
pub fn next_code() -> u8 {
    if current().e000() == Area::Ram {
        raw::scnkey();
    }
    without_irqs(|| {
        let n = read(WAITING);
        if n == 0 {
            return 0;
        }
        // The buffer: $0277 to $0280. Not GETIN: that reads from a file after CHKIN.
        const BUFFER: u16 = 0x0277;
        let code = read(BUFFER);
        for i in 1..n as u16 {
            write(BUFFER + i - 1, read(BUFFER + i));
        }
        write(WAITING, n - 1);
        code
    })
}

/// Waits until somebody presses a key. (One that is in the buffer already counts:
/// [`clear`].)
///
/// ```ignore
/// match keyboard::wait_key() {
///     Key::Char(c) => println!("You pressed {c}"),
///     Key::Return => println!("RETURN"),
///     other => println!("{other:?}"),
/// }
/// ```
pub fn wait_key() -> Key {
    loop {
        if let Some(k) = key() {
            return k;
        }
    }
}

/// Forgets the keys typed so far.
///
/// ```ignore
/// keyboard::clear();
/// println!("Really delete everything? (y/n)");
/// let sure = keyboard::wait_key() == Key::Char('y');
/// ```
pub fn clear() {
    write(WAITING, 0);
}

/// Is RUN/STOP held down now? A good way out of something that takes long.
///
/// ```ignore
/// while !keyboard::stop_pressed() {
///     // ... draw one more star ...
/// }
/// ```
pub fn stop_pressed() -> bool {
    if current().e000() == Area::Ram {
        raw::udtim();
    }
    // What the KERNAL's interrupt saw on the keyboard's last line.
    read(0x91) == 0x7F
}

/// Which keys repeat while somebody holds them, for [`set_repeat`].
///
/// ```ignore
/// use c64::keyboard::Repeat;
/// keyboard::set_repeat(Repeat::All); // a game: steering with letters
/// keyboard::set_repeat(Repeat::None); // a menu: one step for each press
/// keyboard::set_repeat(Repeat::CursorKeys); // as at the start
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    /// The cursor keys, the space bar and INST/DEL, as when the C64 is switched on.
    CursorKeys = 0x00,
    /// None.
    None = 0x40,
    /// All of them.
    All = 0x80,
}

/// Chooses which keys repeat.
///
/// ```ignore
/// use c64::keyboard::Repeat;
/// keyboard::set_repeat(Repeat::All); // steering with letters
/// ```
pub fn set_repeat(which: Repeat) {
    write(0x028A, which as u8);
}

/// The keys that are held together with another one.
///
/// ```ignore
/// let held = keyboard::modifiers();
/// if held.shift {
///     println!("SHIFT: faster");
/// }
/// if held.commodore || held.control {
///     println!("C= or CTRL: a special move");
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Modifiers {
    /// One of the SHIFT keys, or SHIFT LOCK.
    pub shift: bool,
    /// The key with the Commodore sign.
    pub commodore: bool,
    /// CTRL.
    pub control: bool,
}

/// Which of SHIFT, C= and CTRL are held down now.
///
/// ```ignore
/// let fast = keyboard::modifiers().shift;
/// ```
pub fn modifiers() -> Modifiers {
    let m = read(0x028D);
    Modifiers { shift: m & 1 != 0, commodore: m & 2 != 0, control: m & 4 != 0 }
}
