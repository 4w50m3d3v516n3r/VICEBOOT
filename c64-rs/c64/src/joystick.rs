//! The joysticks.
//!
//! The C64 has two control ports on its side. A joystick is five switches: four
//! directions and the fire button. Ask for them once per frame:
//!
//! ```ignore
//! let mut x = 160;
//! loop {
//!     vic::wait_frames(1);
//!     let stick = joystick::port2();
//!     if stick.left() && x > 24 {
//!         x -= 2;
//!     }
//!     if stick.right() && x < 320 {
//!         x += 2;
//!     }
//!     vic::set_sprite_x(Sprite::S0, x);
//!     if stick.fire() {
//!         break;
//!     }
//! }
//! ```
//!
//! # Which port?
//!
//! **Port 2 for games with one player.** Port 1 shares its wires with the keyboard: its
//! joystick types letters, and some keys look like the joystick. That's why C64 games
//! say "joystick in port 2".
//!
//! # How it works
//!
//! Each joystick hangs on a port of CIA 1, one of the two chips for input and timers:
//! port 2 on `$DC00`, port 1 on `$DC01`. The five switches are the lowest five bits:
//! up, down, left, right, fire. A switch that is pressed pulls its line to 0 volts, so
//! the bit reads 0. [`port1`] and [`port2`] read the port and turn the bits round, so
//! that [`Joystick`] says `true` for pressed. Reading is immediate: what the joystick
//! does at that moment, nothing is stored in between. Ask once per picture, after
//! [`vic::wait_frames`](crate::vic::wait_frames), as the example above does.
//!
//! # No joystick?
//!
//! VICE, the C64 emulator, can use keys of your PC instead: in its settings under *Input
//! devices*, *Joystick*, choose the number pad for port 2. VICEBOOT finds USB joysticks by
//! itself.

use c64_mem::without_irqs;
use c64_sys::cia::CIA1;

/// What a joystick was doing when you asked ([`port1`], [`port2`]).
///
/// Two directions at once are a diagonal. Two opposite ones at once (left and right, up and
/// down) never come from a real joystick, but some gamepads can do it.
///
/// It is a copy of the five switches at the moment you asked: ask again for the
/// next picture. Two of them can be compared with `==`, to see whether anything changed.
///
/// ```ignore
/// let (mut x, mut y) = (160, 120);
/// loop {
///     let stick = joystick::port2(); // ask once per frame
///     if stick.left() && x > 24 {
///         x -= 1;
///     }
///     if stick.right() && x < 320 {
///         x += 1;
///     }
///     if stick.up() && y > 50 {
///         y -= 1;
///     }
///     if stick.down() && y < 229 {
///         y += 1;
///     }
///     vic::wait_frames(1);
///     vic::set_sprite_pos(Sprite::S0, x, y);
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Joystick(u8);

impl Joystick {
    /// Pushed away from the player (bit 0 of the port).
    ///
    /// ```ignore
    /// if joystick::port2().up() {
    ///     println!("Climb!");
    /// }
    /// ```
    pub fn up(self) -> bool {
        self.0 & 1 != 0
    }

    /// Pulled towards the player (bit 1).
    ///
    /// ```ignore
    /// if joystick::port2().down() {
    ///     println!("Duck!");
    /// }
    /// ```
    pub fn down(self) -> bool {
        self.0 & 2 != 0
    }

    /// Pushed to the left (bit 2).
    ///
    /// ```ignore
    /// let stick = joystick::port2();
    /// if stick.left() && stick.up() {
    ///     println!("Jump to the left!");
    /// }
    /// ```
    pub fn left(self) -> bool {
        self.0 & 4 != 0
    }

    /// Pushed to the right (bit 3).
    ///
    /// ```ignore
    /// // The car is faster as long as the player pushes to the right.
    /// let speed = if joystick::port2().right() { 3 } else { 1 };
    /// ```
    pub fn right(self) -> bool {
        self.0 & 8 != 0
    }

    /// The fire button is held down (bit 4). To react once per press, remember what it was in the
    /// last frame.
    ///
    /// ```ignore
    /// let mut before = false;
    /// loop {
    ///     let now = joystick::port2().fire();
    ///     if now && !before {
    ///         println!("Bang!"); // once, however long the button is held
    ///     }
    ///     before = now;
    ///     vic::wait_frames(1);
    /// }
    /// ```
    pub fn fire(self) -> bool {
        self.0 & 16 != 0
    }

    /// Nothing is pressed: no direction, no fire.
    ///
    /// ```ignore
    /// while !joystick::port2().idle() {} // wait until the player lets go
    /// ```
    pub fn idle(self) -> bool {
        self.0 == 0
    }
}

/// The joystick in control port 2, the one for a single player.
///
/// It reads CIA 1's port A (`$DC00`), whose lines also drive the keyboard. It sets all of
/// them to 1 for the moment of reading, and afterwards to `$7F`, what the KERNAL leaves
/// there (it needs that for the STOP key). Interrupts are blocked for that moment, so the
/// KERNAL's look at the keyboard can't come in between.
///
/// ```ignore
/// println!("Press fire");
/// while !joystick::port2().fire() {}
/// ```
pub fn port2() -> Joystick {
    read(|| CIA1.pra().read())
}

/// The joystick in control port 1, for a second player.
///
/// It shares its wires with the keyboard: it reads CIA 1's port B (`$DC01`), where the
/// keyboard answers. This function lets go of the keyboard first (all lines of port A
/// to 1, interrupts blocked for that moment), so keys don't count as the joystick. The other
/// way round can't be helped: this joystick types. Empty the keyboard's buffer with
/// [`keyboard::clear`](crate::keyboard::clear) before you ask somebody for text.
///
/// ```ignore
/// let (one, two) = (joystick::port1(), joystick::port2());
/// if one.fire() && two.fire() {
///     println!("Both at once!");
/// }
/// ```
pub fn port1() -> Joystick {
    read(|| CIA1.prb().read())
}

/// A pressed switch connects its line to 0 volts. The keyboard hangs between ports A and B:
/// with a 1 on all lines of port A, no key can pull a line down.
fn read(lines: impl FnOnce() -> u8) -> Joystick {
    without_irqs(|| {
        CIA1.pra().write(0xFF);
        let v = lines();
        // What the KERNAL leaves there after each look at the keyboard: it needs this line
        // for the STOP key. The old value can't be read back, only the joystick's lines.
        CIA1.pra().write(0x7F);
        Joystick(!v & 0x1F)
    })
}
