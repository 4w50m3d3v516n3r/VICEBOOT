//! c64::ui::Terminal in 80 columns (`open_wide`): text up to column 79, forms with wide fields, menus and the key bar,
//! clicks with characters 4 dots wide, boxes that put back what they cover, colours by cells, themes. The screen is
//! read back from the picture: `hands::screen` finds the letter drawn at each place.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;
use c64::ui::{self, Theme};
use c64_test::{Log, log};

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

const F3: u8 = 0x86;

const MENUS: &[ui::Menu<u8>] = &[
    ui::Menu::new("File", &[
        ui::Entry::new("New article", Key::F(5), 10),
        ui::Entry::new("Change ...", Key::F(7), 11),
        ui::Entry::new("Find ...", Key::F(2), 13),
        ui::Entry::new("Copy", Key::F(4), 14),
        ui::Entry::new("Paste", Key::F(6), 15),
        ui::Entry::new("Save", Key::F(8), 16),
        ui::Entry::new("End", Key::F(3), 12),
    ]),
    ui::Menu::new("Help", &[ui::Entry::new("Help", Key::F(1), 20), ui::Entry::new("About", Key::Char('a'), 21)]),
];

#[track_caller]
fn chosen(terminal: &mut ui::Terminal, steps: &'static [Do]) -> u8 {
    play(steps);
    let got = terminal.choose(MENUS);
    played();
    got
}

fn text() {
    let mut terminal = new_wide_terminal();
    is(terminal.columns() == 80);
    terminal.window("A title");
    // In the middle of 80 columns.
    is(shows80(2, 36, "A title") && color80(2, 36) == Theme::TERMINAL.title as u8);
    is(shows80(0, 75, "Test"));
    is(shows80(1, 0, "----") && shows80(1, 76, "----"));
    terminal.text(0, 2, "Hello, World");
    is(shows80(3, 2, "Hello, World") && color80(3, 2) == Theme::TERMINAL.text as u8);
    // Behind column 39, and up to 79; what doesn't fit is left out.
    terminal.write(0, 60, "@ 5 and more", Color::Yellow);
    is(shows80(3, 2, "Hello, World") && shows80(3, 60, "@ 5 and more") && color80(3, 60) == Color::Yellow as u8);
    terminal.text(1, 74, "abcdefgh");
    is(shows80(4, 74, "abcdef") && shows80(5, 0, " "));
    // Every character of the font comes back as itself.
    terminal.text(2, 0, "ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789");
    is(shows80(5, 0, "ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789"));
    terminal.text(3, 0, "!\"#$%&'()*+,-./:;<=>?@_ [] ^ |");
    is(shows80(6, 0, "!\"#$%&'()*+,-./:;<=>?@_"));
    is(screen80(6, 24) == 0x1B && screen80(6, 25) == 0x1D && screen80(6, 27) == 0x1E && screen80(6, 29) == 93);
    terminal.text(4, 1, "£{é}");
    is(screen80(7, 1) == 0x1C && screen80(7, 2) == b'?' && screen80(7, 3) == b'?' && screen80(7, 4) == b'?');
    // An odd column: the cell's other half stays.
    terminal.text(5, 0, "ab");
    terminal.write(5, 1, "X", Color::Yellow);
    is(shows80(8, 0, "aX") && color80(8, 0) == Color::Yellow as u8);
    terminal.say("Saved.");
    is(shows80(22, 1, "Saved.") && color80(22, 2) == Theme::TERMINAL.message as u8);
    // Another theme: everything again in its colours.
    terminal.set_theme(Theme::GREEN);
    is(color80(1, 0) == Theme::GREEN.line as u8 && color80(23, 0) == Theme::GREEN.label as u8 && color80(0, 76) == Theme::GREEN.bar as u8);
    is(shows80(0, 75, "Test") && shows80(3, 0, "                "));
    terminal.set_theme(Theme::TERMINAL);
}

fn menus() {
    let mut terminal = new_wide_terminal();
    is(chosen(&mut terminal, &[Press(&[F3])]) == 12);
    is(shows80(0, 0, " File  Help"));
    // All eight function keys fit.
    is(shows80(24, 0, "F1=Help F2=Find F3=End F4=Copy F5=New F6=Paste F7=Change F8=Save "));
    is(shows80(23, 0, "Command ===> ____________________________________________________________"));
    is(chosen(&mut terminal, &[Type("save"), Press(&[RETURN])]) == 16);
    // A longer command than 40 columns allow.
    is(chosen(&mut terminal, &[Type("a long command, longer than the 26 of 40 columns"), Press(&[RETURN, F3])]) == 12);
    is(shows80(22, 1, "Unknown command: a long command, longer than the 26 of 40 columns"));
    // The menus with keys, and with the pointer: a title, then an entry; and `F7=Change` in the key bar.
    is(chosen(&mut terminal, &[Press(&[RETURN, DOWN, DOWN, RETURN])]) == 13);
    static TITLE_THEN_ENTRY: [Do; 2] = [at80(3, 0), at80(4, 3)];
    is(chosen(&mut terminal, &TITLE_THEN_ENTRY) == 11);
    static OTHER_TITLE: [Do; 2] = [at80(8, 0), at80(8, 2)];
    is(chosen(&mut terminal, &OTHER_TITLE) == 20);
    static KEY_BAR: [Do; 1] = [at80(52, 24)];
    is(chosen(&mut terminal, &KEY_BAR) == 11);
}

/// The picture and the colours of its cells, before and after.
fn sum() -> u32 {
    mem::with(mem::Config::AllRam, || {
        // SAFETY: the picture and its colours, read with the RAM switched in.
        let dots = (0xE000u16..0xFF40).map(|a| unsafe { core::ptr::read_volatile(a as *const u8) } as u32 * ((a as u32 & 7) + 1)).sum::<u32>();
        let cells = (0xD000u16..0xD3E8).map(|a| unsafe { core::ptr::read_volatile(a as *const u8) } as u32).sum::<u32>();
        dots + cells
    })
}

fn boxes() {
    let mut terminal = new_wide_terminal();
    terminal.window("Boxes");
    terminal.text(0, 2, "Behind the box, and further right where only 80 columns go");
    terminal.write(8, 33, "x", Color::Yellow);
    // The bar and the key bar as `choose` draws them.
    is(chosen(&mut terminal, &[Press(&[F3])]) == 12);
    let before = sum();
    play(&[Press(&[RETURN])]);
    terminal.message("Note", "A text long enough to be broken into more than one line of the box, which is 48 columns wide here.");
    played();
    is(sum() == before);
    play(&[Press(&[RIGHT, RETURN])]);
    is(terminal.confirm("Delete", "Really?", "Delete"));
    played();
    // The menus: the first one at column 0, the other one at column 5, an odd one.
    is(chosen(&mut terminal, &[Press(&[RETURN, RIGHT, STOP, F3])]) == 12);
    is(sum() == before);
}

fn form() {
    let mut terminal = new_wide_terminal();
    let (mut name, mut pieces, mut offer) = (Text::<60>::new("Disk, new"), 5u8, false);
    static STEPS: [Do; 5] = [Press(&[RIGHT]), Type(" drive 1541-II with a long note that needs more than forty columns"), Press(&[DOWN, DOWN]), Type("/"), Press(&[F3])];
    let ok = run_term(&mut terminal, &mut [ui::field("Name", &mut name), ui::field("Pieces", &mut pieces), ui::field("Offer", &mut offer)], &STEPS);
    // Cancelled; only 60 letters fit into the text, and it was taken when the cursor left it. The comma is just a
    // letter: no quotation marks as in a text file, neither shown nor kept.
    is(!ok && offer && pieces == 5);
    is(name == *"Disk, new drive 1541-II with a long note that needs more tha");
    is(shows80(2, 38, "Form"));
    is(shows80(4, 1, "Name  . . . . . Disk, new drive 1541-II with a long note that needs more tha"));
    is(shows80(5, 1, "Pieces  . . . . 5__"));
    is(shows80(6, 1, "Offer . . . . . /"));
    let t = Theme::TERMINAL;
    is(color80(4, 1) == t.label as u8 && color80(4, 17) == t.field as u8 && color80(4, 70) == t.field as u8);
}

/// A form that ends: F1, and a click at the second field.
fn clicks() {
    let mut terminal = new_wide_terminal();
    static CLICKS: [Do; 3] = [at80(18, 5), Type("9"), at80(1, 24)];
    let (mut first, mut second) = (1u8, 2u8);
    is(run_term(&mut terminal, &mut [ui::field("First", &mut first), ui::field("Second", &mut second)], &CLICKS));
    is(first == 1 && second == 9);
    let mut name = Text::<60>::new("x");
    is(run_term(&mut terminal, &mut [ui::field("Name", &mut name)], &[Press(&[RIGHT]), Type(" and much more than 23 letters which 40 columns show"), Press(&[F1])]));
    is(name == *"x and much more than 23 letters which 40 columns show");
}

/// Cycles of `f`: CIA 2's timer B counts timer A's underflows. Without the picture, the VIC takes no cycles.
fn cycles(f: impl FnOnce()) -> u32 {
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    let mut n = 0;
    mem::without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.set_timer_b(0xFFFF);
        CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
        CIA2.control_a().write(ControlA::LOAD | ControlA::START);
        f();
        CIA2.control_a().write(ControlA::empty());
        CIA2.control_b().write(ControlB::empty());
        n = (0xFFFF - CIA2.timer_b() as u32) << 16 | (0xFFFF - CIA2.timer_a() as u32);
    });
    vic::CONTROL1.write(picture);
    n
}

fn report(what: &str, n: u32) {
    what.bytes().for_each(Log::byte);
    log!(": ");
    Log::number(n as u16);
    log!(" ");
}

/// A whole row of text, and an empty one, in both widths: the numbers in the docs and in c64-notes.
const ROW: &str = "Articles . . . . . . 1,284  Value  . . . . . 38,410.50  Ordered  . . . 12 Friday";

fn speed() {
    is(ROW.len() == 80);
    let mut terminal = new_wide_terminal();
    let text80 = cycles(|| terminal.write(0, 0, ROW, Color::White));
    let empty80 = cycles(|| terminal.text(1, 0, ""));
    let mut terminal = new_terminal();
    let text40 = cycles(|| terminal.write(0, 0, &ROW[..40], Color::White));
    let empty40 = cycles(|| terminal.text(1, 0, ""));
    report("80 columns, text", text80);
    report("empty", empty80);
    report("40 columns, text", text40);
    report("empty", empty40);
    if !c64_test::SMALL {
        // Measured: 26,152, 9,965, 2,888 and 2,234 cycles; inside `without_irqs`, so without pauses for interrupts.
        is(text80 < 27_500 && empty80 < 10_500 && text40 < 3_200 && empty40 < 2_400);
    }
}

/// The KERNAL's clock, `$A1`/`$A2`: it counts a tick in each of its interrupts.
fn clock() -> u16 {
    // SAFETY: the KERNAL's clock, read while its interrupt can't change it.
    mem::without_irqs(|| unsafe { (core::ptr::read_volatile(0xA1 as *const u8) as u16) << 8 | core::ptr::read_volatile(0xA2 as *const u8) as u16 })
}

/// While the KERNAL is switched out for drawing, interrupts wait, but only for a cell: none is lost.
fn pauses() {
    let mut terminal = new_wide_terminal();
    let before = clock();
    for row in 3..13 {
        terminal.write(row, 0, ROW, Color::White);
    }
    let ticks = clock().wrapping_sub(before);
    report("ticks", ticks as u32);
    // 10 rows take 265,000 cycles or more: 16 ticks of 16,421 cycles (PAL). If an interrupt waited for the end of a
    // row, about 26,500 cycles, every other one would be lost, and there would be about 10.
    is(ticks >= 15);
    // Interrupts kept out by the caller stay out: 3 rows would be 5 ticks, but only the one that waited comes, afterwards.
    let before = clock();
    mem::without_irqs(|| {
        for row in 3..6 {
            terminal.write(row, 0, ROW, Color::White);
        }
    });
    is(clock().wrapping_sub(before) <= 1);
}

c64_test::tests_small!(text, menus, boxes, form, clicks, speed, pauses);
