//! What somebody does: keys, and the pointer with a joystick in port 2 or a 1351 mouse in port 1.
//!
//! No interrupt of our own: everything here happens while a menu or a box waits.

use c64_kernal::keyboard;
use c64_mem::{self as mem, Area, ZeroPage, without_irqs};
use c64_sys::cia::CIA1;
use c64_sys::sid;
use c64_sys::vic::{self, Color, Sprite, Sprites};

use c64_mem::VideoLayout;

use crate::paint::PLACE;

/// Keys as the KERNAL calls them. One byte is much less code than a `Key`.
pub(crate) mod code {
    pub const STOP: u8 = 0x03;
    pub const RETURN: u8 = 0x0D;
    pub const DOWN: u8 = 0x11;
    pub const HOME: u8 = 0x13;
    pub const DELETE: u8 = 0x14;
    pub const RIGHT: u8 = 0x1D;
    pub const SPACE: u8 = 0x20;
    /// The key `←` at the top left.
    pub const ARROW: u8 = 0x5F;
    pub const F1: u8 = 0x85;
    pub const F3: u8 = 0x86;
    pub const UP: u8 = 0x91;
    pub const CLEAR: u8 = 0x93;
    pub const INSERT: u8 = 0x94;
    pub const LEFT: u8 = 0x9D;
}

/// RETURN and the space bar are the same with SHIFT.
pub(crate) const fn without_shift(code: u8) -> u8 {
    match code {
        0x8D => code::RETURN,
        0xA0 => code::SPACE,
        c => c,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Input {
    /// One of `code`, or another one of the KERNAL's.
    Key(u8),
    /// Fire or the left button, with the pointer in this column and line.
    Click(u8, u8),
}

/// The two sprites of the pointer lie behind the dots of the picture.
const EDGE_AT: u16 = 0xFF40;
const INSIDE_AT: u16 = 0xFF80;
/// For the terminal: in the tape buffer, where the VIC sees them with the text screen. `$0340` stays for the program.
pub(crate) const TAPE_EDGE: u16 = 0x0380;
pub(crate) const TAPE_INSIDE: u16 = 0x03C0;
const EDGE: [u16; 12] = [0x8000, 0xC000, 0xA000, 0x9000, 0x8800, 0x8400, 0x8200, 0x8F00, 0xA800, 0xD800, 0x9400, 0x0C00];
const INSIDE: [u16; 12] = [0, 0, 0x4000, 0x6000, 0x7000, 0x7800, 0x7C00, 0x7000, 0x5000, 0x0000, 0x0800, 0];

const fn shape(rows: &[u16; 12]) -> [u8; 63] {
    let mut s = [0; 63];
    let mut i = 0;
    while i < 12 {
        s[3 * i] = (rows[i] >> 8) as u8;
        s[3 * i + 1] = rows[i] as u8;
        i += 1;
    }
    s
}

static EDGE_SHAPE: [u8; 63] = shape(&EDGE);
static INSIDE_SHAPE: [u8; 63] = shape(&INSIDE);

/// Where the pointer's tip is, in dots of the picture.
static X: ZeroPage<u16> = ZeroPage::new(160);
static Y: ZeroPage<u8> = ZeroPage::new(100);
/// What the mouse said last.
static MOUSE_X: ZeroPage<u8> = ZeroPage::new(0);
static MOUSE_Y: ZeroPage<u8> = ZeroPage::new(0);
/// How long the stick has been pushed: the pointer gets faster.
static PUSHED: ZeroPage<u8> = ZeroPage::new(0);
/// Was the button down already?
static BUTTON: ZeroPage<bool> = ZeroPage::new(false);

/// What the joystick's and mouse's lines say: for tests, which can't move a real mouse.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Lines {
    /// Port 2: bits 0 to 4 are up, down, left, right, fire; 1 is pressed.
    pub stick: u8,
    /// Port 1: the mouse's left button.
    pub button: bool,
    pub mouse_x: u8,
    pub mouse_y: u8,
}

static PLAYED: ZeroPage<Option<fn() -> Lines>> = ZeroPage::new(None);

#[doc(hidden)]
pub fn play_lines(f: Option<fn() -> Lines>) {
    PLAYED.set(f);
}

const FIRE: u8 = 0x10;

/// The mouse first: the lines of the ports also choose whose voltages the SID measures, and it needs 1.6 ms for that.
fn lines() -> Lines {
    if let Some(f) = PLAYED.get() {
        return f();
    }
    let (mouse_x, mouse_y) = (sid::POTX.read(), sid::POTY.read());
    let (one, two) = ports();
    Lines { stick: !two & 0x1F, button: one & FIRE == 0, mouse_x, mouse_y }
}

/// The lines of both control ports. With a 1 in all lines of port A, no key can pull down one of port B.
fn ports() -> (u8, u8) {
    without_irqs(|| {
        CIA1.pra().write(0xFF);
        let r = (CIA1.prb().read(), CIA1.pra().read());
        // As the KERNAL leaves it. This also connects port 1 with the SID again.
        CIA1.pra().write(0x7F);
        r
    })
}

/// For a new desk: the pointer is in the middle, and hidden until somebody moves it.
pub(crate) fn start() {
    start_at(PLACE, EDGE_AT, INSIDE_AT);
}

/// The same, with the sprites' shapes at these places, for the screen of `layout`. Inlined: with the constants of
/// each look, its code is as small as with fixed places.
#[inline(always)]
pub(crate) fn start_at(layout: VideoLayout, edge_at: u16, inside_at: u16) {
    mem::ram_copy_in(edge_at, &EDGE_SHAPE);
    mem::ram_copy_in(inside_at, &INSIDE_SHAPE);
    let both = Sprites::S0 | Sprites::S1;
    vic::SPRITE_ENABLE.modify(|s| s - both);
    for register in [vic::SPRITE_MULTICOLOR, vic::SPRITE_EXPAND_X, vic::SPRITE_EXPAND_Y, vic::SPRITE_PRIORITY] {
        register.modify(|s| s - both);
    }
    // Blue: black gets lost above text.
    vic::set_sprite_color(Sprite::S0, Color::Blue);
    vic::set_sprite_color(Sprite::S1, Color::White);
    layout.set_sprite_data(Sprite::S0, edge_at);
    layout.set_sprite_data(Sprite::S1, inside_at);
    X.set(160);
    Y.set(100);
    let now = lines();
    MOUSE_X.set(now.mouse_x);
    MOUSE_Y.set(now.mouse_y);
    BUTTON.set(now.button || now.stick & FIRE != 0);
}

/// How far the mouse has moved. It counts up to 63 and begins again, in bits 1 to 6; bit 0 trembles and bit 7 means nothing.
///
/// A resting mouse can tremble from $7F to $80, so a difference of 1 is no movement, as in the 1351's manual (MOVCHK in
/// appendix A). But the manual halves the difference with that bit in it. Then a dot gets lost now and then, and the pointer
/// drifts away from the hand. Here the positions are halved first: what is missing once comes with the next movement, or
/// when the bit trembles again.
fn moved(old: &ZeroPage<u8>, new: u8) -> i8 {
    let before = old.get();
    if matches!(new.wrapping_sub(before) & 0x7F, 0 | 1 | 0x7F) {
        return 0;
    }
    old.set(new);
    let way = ((new >> 1) & 63).wrapping_sub((before >> 1) & 63) & 63;
    // 6 bits with a sign.
    if way & 32 == 0 { way as i8 } else { way as i8 - 64 }
}

/// `at` moved by `by`, but not below 0 or above `most`.
#[inline(never)]
fn go(at: u16, by: i8, most: u16) -> u16 {
    let at = at.wrapping_add(by as i16 as u16);
    // Below 0, it has come round to 65,535 or so.
    if at >= 0x8000 { 0 } else { at.min(most) }
}

/// Looks at the mouse and the joystick and moves the pointer. `true`: the button went down just now.
fn pointer() -> bool {
    let now = lines();
    let pushed = now.stick & 0x0F != 0;
    let n = if pushed { PUSHED.get().saturating_add(1) } else { 0 };
    PUSHED.set(n);
    // 1 dot at first, so one can aim, and 4 in the end: across the screen in 1.5 seconds.
    let step = 1 + (n >> 3).min(3) as i8;
    let way = |less: u8, more: u8| if now.stick & less != 0 { -step } else if now.stick & more != 0 { step } else { 0 };
    // At most 32 + 4 each way: it fits into a byte.
    let dx = moved(&MOUSE_X, now.mouse_x).wrapping_add(way(4, 8));
    // The mouse counts upwards when it moves away from you.
    let dy = way(1, 2).wrapping_sub(moved(&MOUSE_Y, now.mouse_y));
    if dx != 0 || dy != 0 {
        X.set(go(X.get(), dx, 319));
        Y.set(go(Y.get() as u16, dy, 199) as u8);
        show();
    }
    let button = now.button || now.stick & FIRE != 0;
    let click = button && !BUTTON.get();
    BUTTON.set(button);
    click
}

fn show() {
    // The picture begins at 24, 50 for sprites.
    let (x, y) = (X.get() + 24, Y.get() + 50);
    for s in [Sprite::S0, Sprite::S1] {
        vic::set_sprite_pos(s, x, y);
    }
    vic::SPRITE_ENABLE.modify(|s| s | Sprites::S0 | Sprites::S1);
}

/// The last byte of the KERNAL's clock, and the number of keys in its buffer.
fn kernal(at: u16) -> u8 {
    // SAFETY: the KERNAL's variables.
    unsafe { core::ptr::read_volatile(at as *const u8) }
}
const CLOCK: u16 = 0xA2;

/// Has somebody typed a key that nobody has taken yet?
pub(crate) fn waiting() -> bool {
    kernal(WAITING) != 0
}
const WAITING: u16 = 0xC6;

/// Where the pointer's tip is, in dots from the left: for the terminal's 80 columns, which are 4 dots wide.
pub(crate) fn pointer_x() -> u16 {
    X.get()
}

/// Waits for a key or a click.
pub(crate) fn wait() -> Input {
    let mut clock = kernal(CLOCK);
    loop {
        let key = keyboard::next_code();
        if key != 0 {
            // The mouse's button is on a line of the keyboard, and the KERNAL takes it for a key.
            let mouse = match PLAYED.get() {
                Some(f) => f().button,
                None => ports().0 & FIRE == 0,
            };
            if !mouse {
                return Input::Key(without_shift(key));
            }
        }
        // 60 times per second, right after the KERNAL has looked at the keyboard ...
        if mem::current().e000() == Area::Ram {
            vic::wait_frames(1);
        } else if kernal(CLOCK) == clock {
            continue;
        }
        clock = kernal(CLOCK);
        // ... and 40 lines later, 2.5 ms, when the SID has measured the mouse's voltages again.
        let (mut lines, mut line) = (0, vic::RASTER.read());
        while lines < 40 {
            let now = vic::RASTER.read();
            if now != line {
                line = now;
                lines += 1;
            }
        }
        if pointer() {
            return Input::Click((X.get() >> 3) as u8, Y.get());
        }
    }
}
