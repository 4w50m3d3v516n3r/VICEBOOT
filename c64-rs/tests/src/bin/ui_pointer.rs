//! c64::ui: the pointer, with a mouse and a joystick that this program plays; and their real lines, with nothing connected.
#![no_std]
#![no_main]

use c64::mem::ZeroPage;
use c64::prelude::*;
use c64::ui::{Desk, Entry, Lines, Menu, play_lines};
use c64_test::{Log, log};

const MENUS: &[Menu<u8>] = &[
    Menu::new("One", &[Entry::new("First", Key::F(1), 11), Entry::new("Second ...", Key::F(3), 12), Entry::new("Third", Key::Char('t'), 13)]),
    Menu::new("A longer title", &[Entry::new("X", Key::F(5), 21)]),
];

const NOTHING: Lines = Lines { stick: 0, button: false, mouse_x: 0x40, mouse_y: 0x40 };

/// Where the pointer is, as the sprites show it.
fn at() -> (i16, i16) {
    let (x, y) = (vic::sprite_x(Sprite::S0), vic::SPRITE_Y.get(Sprite::S0).read());
    assert!(vic::sprite_x(Sprite::S1) == x && vic::SPRITE_Y.get(Sprite::S1).read() == y);
    (x as i16 - 24, y as i16 - 50)
}

fn visible() -> bool {
    vic::SPRITE_ENABLE.read().contains(vic::Sprites::S0 | vic::Sprites::S1)
}

// ---- A hand with a mouse: it goes from one place to the next and clicks there ----

static PLACES: ZeroPage<&[(i16, i16)]> = ZeroPage::new(&[]);
static HAND: ZeroPage<(i16, i16)> = ZeroPage::new((160, 100));
static MOUSE: ZeroPage<(u8, u8)> = ZeroPage::new((0, 0));
static DOWN: ZeroPage<bool> = ZeroPage::new(false);
/// How many looks the hand has rested.
static RESTED: ZeroPage<u8> = ZeroPage::new(0);
static LOOKS: ZeroPage<u8> = ZeroPage::new(0);

fn hand() -> Lines {
    let (x, y) = HAND.get();
    let (mut mx, mut my) = MOUSE.get();
    let mut button = false;
    if DOWN.get() {
        // Up again: only then the next one is a click.
        DOWN.set(false);
    } else if let Some(((to_x, to_y), rest)) = PLACES.get().split_first() {
        let (dx, dy) = ((to_x - x).clamp(-31, 31), (to_y - y).clamp(-31, 31));
        HAND.set((x + dx, y + dy));
        mx = mx.wrapping_add((2 * dx) as u8);
        my = my.wrapping_sub((2 * dy) as u8);
        MOUSE.set((mx, my));
        // It rests before it clicks: the trembling bit can hide a movement of one dot, but not twice in a row.
        RESTED.set(if dx == 0 && dy == 0 { RESTED.get() + 1 } else { 0 });
        if RESTED.get() == 3 {
            RESTED.set(0);
            button = true;
            DOWN.set(true);
            PLACES.set(rest);
        }
    }
    // Bit 7 means nothing, and bit 0 trembles: from one look to the next, and after some looks the other way round.
    LOOKS.set(LOOKS.get().wrapping_add(1));
    let tremble = (LOOKS.get() ^ LOOKS.get() >> 4) & 1 | vic::RASTER.read() & 0x80;
    Lines { stick: 0, button, mouse_x: mx & 0x7E | tremble, mouse_y: my & 0x7E | tremble }
}

fn new_desk() -> Desk {
    play_lines(Some(hand));
    HAND.set((160, 100));
    DOWN.set(false);
    let mut desk = Desk::open("Test");
    desk.window("Window");
    desk
}

fn clicked(desk: &mut Desk, places: &'static [(i16, i16)], want: u8) {
    PLACES.set(places);
    let got = desk.choose(MENUS);
    if got != want || !PLACES.get().is_empty() || at() != HAND.get() {
        log!("got ");
        Log::number(got as u16);
        log!(" instead of ");
        Log::number(want as u16);
        log!(" at ");
        Log::number(at().0 as u16);
        Log::number(at().1 as u16);
        panic!("clicks");
    }
}

fn mouse() {
    let mut desk = new_desk();
    assert!(!visible());
    // The title, and each entry: at its first and last line.
    clicked(&mut desk, &[(12, 5), (12, 15)], 11);
    assert!(visible());
    clicked(&mut desk, &[(0, 0), (40, 25)], 11);
    clicked(&mut desk, &[(12, 13), (40, 26)], 12);
    clicked(&mut desk, &[(12, 13), (0, 47)], 13);
    // Its own title closes a menu, another one opens that, and anything else closes it.
    clicked(&mut desk, &[(12, 5), (12, 5), (12, 5), (20, 30)], 12);
    clicked(&mut desk, &[(12, 5), (60, 5), (60, 20)], 21);
    clicked(&mut desk, &[(12, 5), (200, 150), (60, 5), (60, 20)], 21);
    // Places with nothing: the bar behind the titles, the window, below an open menu's entries.
    clicked(&mut desk, &[(300, 5), (100, 100), (319, 199), (12, 5), (12, 48), (12, 5), (12, 20)], 11);
}

fn boxes() {
    let mut desk = new_desk();
    let mut confirm = |places: &'static [(i16, i16)]| {
        PLACES.set(places);
        let answer = desk.confirm("Delete", "Really?", "Delete");
        assert!(PLACES.get().is_empty());
        answer
    };
    // With one line of text the box has 60 lines, from 70 on, and the buttons are in the lines 108 to 122. Their columns: 9 to
    // 17 and 22 to 30.
    assert!(confirm(&[(100, 115)]));
    assert!(!confirm(&[(200, 115)]));
    // Beside, above, below and between them.
    assert!(confirm(&[(71, 115), (100, 90), (100, 140), (144, 115), (175, 115), (72, 115)]));
    assert!(!confirm(&[(248, 115), (247, 115)]));
    PLACES.set(&[(20, 20), (160, 115)]);
    desk.message("Message", "Text");
    assert!(PLACES.get().is_empty());
}

// ---- A joystick ----

static STICK: ZeroPage<(u8, u8)> = ZeroPage::new((0, 0));

fn type_return() {
    mem::without_irqs(|| {
        mem::ram_write(0x0277, 0x0D);
        // SAFETY: the KERNAL's number of keys in the buffer.
        unsafe { core::ptr::write_volatile(0xC6 as *mut u8, 1) };
    });
}

/// Pushes it so many times, and then presses RETURN on the keyboard.
fn stick() -> Lines {
    let (lines, times) = STICK.get();
    if times == 0 {
        type_return();
        return NOTHING;
    }
    STICK.set((lines, times - 1));
    Lines { stick: lines, ..NOTHING }
}

/// Where the pointer is after these pushes, from the middle (160, 100) on.
fn pushed(lines: u8, times: u8) -> (i16, i16) {
    play_lines(Some(|| NOTHING));
    let mut desk = Desk::open("Test");
    STICK.set((lines, times));
    play_lines(Some(stick));
    desk.message("Message", "Text");
    keyboard::clear();
    at()
}

const UP: u8 = 1;
const DOWNWARDS: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

fn joystick() {
    assert!(pushed(RIGHT, 1) == (161, 100));
    assert!(pushed(LEFT, 1) == (159, 100));
    assert!(pushed(UP, 1) == (160, 99));
    // 7 times one dot, then 3 times two: it gets faster.
    assert!(pushed(DOWNWARDS | LEFT, 10) == (147, 113));
    // 7 x 1 + 8 x 2 + 8 x 3 + 7 x 4
    assert!(pushed(UP, 30) == (160, 25));
    // Up to the borders and not further.
    assert!(pushed(UP | LEFT, 100) == (0, 0));
    assert!(pushed(DOWNWARDS | RIGHT, 100) == (319, 199));
}

/// The lines themselves: nobody moves anything, so there is no pointer, and the keyboard works.
fn real_lines() {
    play_lines(None);
    let mut desk = Desk::open("Test");
    c64_test::wait_frames(5);
    type_return();
    desk.message("Message", "Text");
    assert!(!visible() && keyboard::key().is_none());
    // As the KERNAL needs it for the STOP key, and the mouse for its voltages.
    assert!(c64::cia::CIA1.pra().read() == 0x7F);
}

c64_test::tests_small!(mouse, boxes, joystick, real_lines);
