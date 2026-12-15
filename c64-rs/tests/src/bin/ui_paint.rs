//! c64::ui: each letter at each place, dot by dot against the font's source; what must stay as it was; and times.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::{Log, log};

static FONT: &str = include_str!("../../../c64-ui/font/desk.txt");

/// Row 0 of the window's text begins in this line, with an empty one above the letters. It has the columns 2 to 36.
const Y: u8 = 37;

/// A line of the picture, as bytes from the left to the right.
fn line(y: u8, to: &mut [u8; 40]) {
    let mut at = 0xE000 + (y >> 3) as u16 * 320 + (y & 7) as u16;
    mem::with(mem::Config::AllRam, || {
        for to in to.iter_mut() {
            // SAFETY: a byte of the bitmap.
            *to = unsafe { core::ptr::read_volatile(at as *const u8) };
            at += 8;
        }
    });
}

/// A row of the window as it must be: 9 lines of 35 bytes.
type Row = [[u8; 35]; 9];

/// Draws a letter into it, from its line in the font's source. Gives the place for the next one.
fn letter(row: &mut Row, x: u16, rows: &[u8]) -> u16 {
    let (mut y, mut at) = (0, x);
    let mut end = x;
    for c in rows {
        match c {
            b'/' => {
                y += 1;
                at = x;
                continue;
            }
            b'#' => row[y % 9][(at >> 3) as usize % 35] |= 0x80 >> (at & 7),
            _ => {}
        }
        at += 1;
        end = at;
    }
    end + 1
}

/// All letters, some in a row, beginning at 8 places one dot apart: so each is drawn with each shift.
fn letters() {
    let mut desk = ui::Desk::open("Test");
    desk.window("Letters");
    let mut now = [0; 40];
    let mut n = 0;
    for shift in 0..8 {
        let mut lines = FONT.lines();
        loop {
            let mut want: Row = [[0; 35]; 9];
            let mut text = [0u8; 24];
            let (mut x, mut len) = (shift, 0);
            for line in lines.by_ref().take(20) {
                let bytes = line.as_bytes();
                // The character has one byte, or two (£), and a space behind it.
                let size = if bytes[0] < 0x80 { 1 } else { 2 };
                for b in bytes.iter().take(size) {
                    text[len % 24] = *b;
                    len += 1;
                }
                x = letter(&mut want, x, bytes.get(size + 1..).unwrap_or(&[]));
                n += 1;
            }
            if len == 0 {
                break;
            }
            desk.text(0, shift as u8, core::str::from_utf8(text.get(..len).unwrap_or(&[])).unwrap_or("?"));
            for (y, want) in (Y + 1..).zip(&want) {
                line(y, &mut now);
                if now[2..37] != want[..] {
                    log!("wrong, beginning with ");
                    Log::byte(text[0]);
                    Log::number(shift);
                    Log::number(y as u16);
                    panic!("letters");
                }
            }
        }
    }
    assert!(n == 8 * 95);
}

/// Lines of the picture, for comparisons.
fn lines(from: u8, n: u8, to: &mut [[u8; 40]; 11]) {
    for (y, to) in (from..from + n).zip(to.iter_mut()) {
        line(y, to);
    }
}

/// Characters that aren't in the font are a `?`, with one or more bytes; `£` has two. Also in a title, which is placed by its width.
fn others() {
    let mut desk = ui::Desk::open("Test");
    let (mut want, mut got) = ([[0; 40]; 11], [[0; 40]; 11]);
    desk.window("x??y£?");
    lines(22, 11, &mut want);
    desk.window("x\u{e9}\ny£\u{20ac}");
    lines(22, 11, &mut got);
    assert!(want == got);
    desk.text(0, 3, "a????b£?");
    lines(Y, 11, &mut want);
    desk.text(0, 3, "a\u{e9}\n\u{7f}\u{a9}b£\u{20ac}");
    lines(Y, 11, &mut got);
    assert!(want == got);
}

/// What is cut off, and what a text leaves alone.
fn borders() {
    let mut desk = ui::Desk::open("Test");
    desk.window("Borders");
    let mut before = [0; 40];
    let mut now = [0; 40];
    line(Y + 5, &mut before);
    // 100 letters don't fit; nothing reaches the frame.
    let long = "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW";
    desk.text(0, 0, long);
    line(Y + 5, &mut now);
    assert!(now[0..2] == before[0..2] && now[37..] == before[37..] && now[2] != 0 && now[35] != 0);
    // The row behind it is empty, and an empty text takes the old one away.
    line(Y + 11, &mut now);
    assert!(now[2..37].iter().all(|b| *b == 0));
    desk.text(0, 0, "");
    line(Y + 5, &mut now);
    assert!(now == before);
    // Rows that don't exist don't harm anything.
    desk.text(255, 255, long);
    desk.window(long);
    // The colours, the two places for the pointer and the interrupt vectors are not the desk's dots.
    for at in [0xD000, 0xD000 + 999] {
        assert!(mem::ram_read(at) == 0x01);
    }
    mem::ram_write(0xFFC0, 0x5A);
    let vector = mem::ram_read(0xFFFA);
    let _ = ui::Desk::open("Again");
    assert!(mem::ram_read(0xFFC0) == 0x5A && mem::ram_read(0xFFFA) == vector);
}

/// Clock cycles, with both timers of CIA 2 in a row: the second one counts how often the first went through 0.
fn cycles(what: &str, f: impl FnOnce()) -> u32 {
    use c64::cia::{CIA2, ControlA, ControlB};
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    f();
    CIA2.control_a().write(ControlA::empty());
    let n = ((0xFFFF - CIA2.timer_b()) as u32) << 16 | (0xFFFF - CIA2.timer_a()) as u32;
    what.bytes().for_each(Log::byte);
    Log::number((n / 100) as u16);
    log!("00 cycles\n");
    n
}

/// With the screen and the KERNAL's interrupt on, as in a program.
fn times() {
    let mut desk = ui::Desk::open("Test");
    cycles("the desk", || desk = ui::Desk::open("Test"));
    cycles("a window", || desk.window("Articles"));
    cycles("an empty row", || desk.text(0, 8, ""));
    let row = cycles("a row with 24 letters", || desk.text(0, 8, "Floppy disks, box of ten"));
    // 50,000 when this was written: 13 of them fill the window in two thirds of a second.
    assert!(row < 55_000);
}

c64_test::tests_small!(letters, others, borders, times);
