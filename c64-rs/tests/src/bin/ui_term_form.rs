//! c64::ui::Terminal: forms, every type of field and editing a text, as for the desk; and how the terminal shows them.
#![no_std]
#![no_main]

use c64::data::Fixed;
use c64::prelude::*;
use c64::ui;

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

const F3: u8 = 0x86;

/// Every type, and what it doesn't take: the same keys as on the desk, but RETURN in the last field is OK.
fn types() {
    let mut terminal = new_terminal();
    let (mut text, mut a, mut b, mut c) = (Text::<10>::new("old"), 7u8, 1000u16, 70_000u32);
    let ok = run_term(&mut terminal, &mut [ui::field("Text", &mut text), ui::field("u8", &mut a), ui::field("u16", &mut b), ui::field("u32", &mut c)], &[
        Type("Ada L., and more"), // only 10 letters fit
        Press(&[RETURN]),
        Type("2x5-6"), // no letters, no minus: 256 is too much, so the cursor stays there
        Press(&[RETURN, DEL]),
        Type("5"),
        Press(&[DOWN]),
        Type("65535"),
        Press(&[RETURN]),
        Type("4294967295"),
        Press(&[F1]),
    ]);
    is(ok && text == *"Ada L., an" && a == 255 && b == 65535 && c == 4294967295);

    let (mut a, mut b, mut c, mut d, mut e) = (-1i8, -2i16, 3i32, Money::new(5), Fixed::<3>::new(-1));
    let (mut day, mut no_day) = (Date::new(1982, 8, 1).unwrap_or_default(), Date::new(1990, 1, 1).unwrap_or_default());
    let ok = run_term(
        &mut terminal,
        &mut [ui::field("i8", &mut a), ui::field("i16", &mut b), ui::field("i32", &mut c), ui::field("Money", &mut d), ui::field("Fixed", &mut e), ui::field("Day", &mut day), ui::field("No day", &mut no_day)],
        &[
            Type("-128"),
            Press(&[RETURN]),
            Type("-32768"),
            Press(&[RETURN]),
            Type("-2147483648"),
            Press(&[RETURN]),
            Type("12.5"),
            Press(&[RETURN]),
            Type("-0.125"),
            Press(&[RETURN]),
            Type("1985-02-29"), // there is no such day
            Press(&[RETURN, DEL, DEL]),
            Type("28"),
            Press(&[RETURN, CLR, RETURN]), // an empty one, and RETURN in the last field is OK
        ],
    );
    is(ok && a == -128 && b == -32768 && c == i32::MIN && d == Money::new(1250) && e == Fixed::new(-125));
    is(Date::new(1985, 2, 28) == Some(day) && no_day == Date::default());
}

/// In the middle of a text; and nothing changes without a key.
fn editing() {
    let mut terminal = new_terminal();
    let mut edit = |text: &str, steps| {
        let mut t = Text::<12>::new(text);
        is(run_term(&mut terminal, &mut [ui::field("Text", &mut t)], steps));
        t
    };
    is(edit("abcdef", &[Press(&[F1])]) == *"abcdef");
    is(edit("abcdef", &[Press(&[LEFT, LEFT, DEL, F1])]) == *"abcef");
    is(edit("abcdef", &[Press(&[HOME]), Type("XY"), Press(&[RIGHT, DEL, F1])]) == *"XYbcdef");
    is(edit("abcdef", &[Press(&[RIGHT]), Type("ghijklmnop"), Press(&[F1])]) == *"abcdefghijkl");
    is(edit("abcdef", &[Press(&[DEL]), Type("new"), Press(&[RETURN])]) == *"new");
    // Much longer than its field: it stays whole while nobody changes it.
    let long = "The quick brown fox jumps over the lazy dog, and then once more: the quick brown fox jumps over it.";
    let mut t = Text::<100>::new(long);
    is(run_term(&mut terminal, &mut [ui::field("Long", &mut t)], &[Press(&[LEFT, LEFT, HOME, RIGHT, F1])]));
    is(t == *long);
}

/// How it looks: labels with dots up to two columns before the field, fields with lines where nothing is, `/` for
/// yes. And how it ends: F3 and RUN/STOP cancel, a wrong value gives a message below the panel.
fn look() {
    let mut terminal = new_terminal();
    let (mut name, mut pieces, mut offer, mut kind) = (Text::<8>::new("Disk"), 5u8, false, 0u8);
    let kinds = ["Computer", "Drive"];
    let ok = run_term(
        &mut terminal,
        &mut [ui::field("Name", &mut name), ui::field("Pieces", &mut pieces), ui::field("Offer", &mut offer), ui::choice("Kind", &mut kind, &kinds)],
        &[Press(&[DOWN, DOWN]), Type("/"), Press(&[DOWN, RIGHT, F3])],
    );
    // Cancelled, but the switches have changed already.
    is(!ok && offer && kind == 1);
    is(shows(2, 18, "Form"));
    is(shows(4, 1, "Name  . . . . . Disk____"));
    is(shows(5, 1, "Pieces  . . . . 5__"));
    is(shows(6, 1, "Offer . . . . . /"));
    is(shows(7, 1, "Kind  . . . . . Drive   "));
    is(shows(24, 0, "F1=OK  F3=Cancel  RETURN=Next "));
    let t = ui::Theme::TERMINAL;
    is(color_at(4, 1) == t.label as u8 && color_at(4, 17) == t.field as u8 && color_at(4, 21) == t.field as u8);

    // A wrong value: the message, in the colour for errors, and the cursor stays; then RUN/STOP.
    let ok = run_term(&mut terminal, &mut [ui::field("Pieces", &mut pieces)], &[Type("300"), Press(&[RETURN, STOP])]);
    is(!ok && pieces == 5);
    is(shows(22, 1, "A number from 0 to 255, please."));
    is(color_at(22, 1) == t.error as u8);
    // The pointer: a click into the second field, typing there, and a click at `F1=OK`.
    static CLICKS: [Do; 3] = [at(18, 5), Type("9"), at(1, 24)];
    let (mut first, mut second) = (1u8, 2u8);
    let ok = run_term(&mut terminal, &mut [ui::field("First", &mut first), ui::field("Second", &mut second)], &CLICKS);
    is(ok && first == 1 && second == 9);
}

c64_test::tests_small!(types, editing, look);
