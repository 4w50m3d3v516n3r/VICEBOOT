//! What the `ui_reu_*` and `ui_georam_*` programs do: boxes and whole screens kept in an expansion, in each look.

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;
use c64::ui::{self, Screen};
use c64_test::{Log, log};

use crate::hands::*;

const F7: u8 = 0x88;

const MENUS: &[ui::Menu<u8>] = &[ui::Menu::new("Test", &[ui::Entry::new("Go on", Key::F(1), 1), ui::Entry::new("End", Key::F(7), 7)])];

/// Where the UI keeps what boxes cover without an expansion: it must stay as it is with one.
const UNDER_IO: u16 = 0xD400;
const PATTERN: [u8; 64] = [0x5A; 64];

/// With an expansion, menus and boxes put back what they covered, and the RAM under the I/O chips isn't used.
pub fn boxes(ui: &mut impl Screen, sum: fn() -> u16) {
    let mut at = UNDER_IO;
    while at < 0xE000 {
        mem::ram_copy_in(at, &PATTERN);
        at += 64;
    }
    let mut found = expansion::find().expect("an expansion");
    // Another program claimed the name with another length: given back and claimed again.
    is(found.claim("c64-ui", 256).is_ok());
    is(ui.use_expansion(&mut found, 2).is_ok());
    is(found.claimed("c64-ui").is_some_and(|r| r.len() == 0xD000 + 2 * 9216));
    ui.window("Boxes");
    ui.text(0, 0, "Under the boxes");
    // The menu bar (and the terminal's keys) as `choose` draws them, before anything is compared.
    play(&[Press(&[F7])]);
    is(ui.choose(MENUS) == 7);
    played();
    let before = sum();
    play(&[Press(&[RETURN])]);
    ui.message("Box", "What it covers is in the expansion.");
    played();
    is(sum() == before);
    play(&[Press(&[RETURN])]);
    is(!ui.confirm("Sure", "Really?", "Yes"));
    played();
    is(sum() == before);
    // A menu that opens: RETURN, the second entry, RETURN.
    play(&[Press(&[RETURN, DOWN, RETURN])]);
    is(ui.choose(MENUS) == 7);
    played();
    is(sum() == before);
    let mut back = [0u8; 64];
    let mut at = UNDER_IO;
    while at < 0xE000 {
        mem::ram_copy_out(at, &mut back);
        is(back == PATTERN);
        at += 64;
    }
}

/// Two whole screens kept and shown again; a third panel doesn't exist. Keeping and showing take at most `most` cycles
/// each (the docs of `Desk::keep` and `Terminal::keep` give the measured times).
pub fn panels(ui: &mut impl Screen, sum: fn() -> u16, most: u32) {
    let mut found = expansion::find().expect("an expansion");
    is(ui.use_expansion(&mut found, 2).is_ok());
    // Nothing kept yet, also if an earlier test kept something.
    is(!ui.show(0));
    ui.window("First");
    ui.text(0, 0, "Panel one");
    let one = sum();
    let keep = cycles(|| is(ui.keep(0)));
    ui.window("Second");
    ui.text(1, 0, "Panel two");
    let two = sum();
    is(one != two);
    is(ui.keep(1));
    let show = cycles(|| is(ui.show(0)));
    is(sum() == one);
    is(ui.show(1) && sum() == two);
    is(!ui.keep(2) && !ui.show(2));
    log!("keep ");
    Log::number((keep / 100) as u16);
    log!("00 cycles, show ");
    Log::number((show / 100) as u16);
    log!("00 cycles");
    is(c64_test::SMALL || (keep <= most && show <= most));
}

/// The cycles `f` takes, the screen on, interrupts as they come: as a program sees it.
fn cycles(f: impl FnOnce()) -> u32 {
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    f();
    CIA2.control_a().write(ControlA::empty());
    (0xFFFF - CIA2.timer_b() as u32) << 16 | (0xFFFF - CIA2.timer_a() as u32)
}

/// A sum of the desk's picture, and of the terminal's in 80 columns: dots at `$E000`, colours at `$D000`.
pub fn picture_sum() -> u16 {
    sum_of(0xE000, 8000) ^ sum_of(0xD000, 1000).rotate_left(5)
}

/// A sum of the terminal's screen in 40 columns: the characters, and the colours (their low 4 bits).
pub fn text_sum() -> u16 {
    let mut sum = sum_of(0x0400, 1000);
    for at in 0xD800u16..0xD800 + 1000 {
        // SAFETY: the colour RAM, read with the I/O chips in.
        let c = unsafe { core::ptr::read_volatile(at as *const u8) } & 15;
        sum = (sum ^ c as u16).wrapping_mul(0x6255).rotate_left(3);
    }
    sum
}

/// RAM, also under the ROMs and the I/O chips.
fn sum_of(from: u16, len: u16) -> u16 {
    let mut sum = 0x1541u16;
    let mut bytes = [0; 200];
    let mut at = from;
    while at < from + len {
        mem::ram_copy_out(at, &mut bytes);
        for b in bytes {
            sum = (sum ^ b as u16).wrapping_mul(0x6255).rotate_left(3);
        }
        at += 200;
    }
    sum
}
