//! c64::ui: forms, every type of field and editing a text. Somebody types and makes mistakes, and the variables must be right in the end.
#![no_std]
#![no_main]

use c64::data::Fixed;
use c64::prelude::*;
use c64::ui;

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

/// Every type, and what it doesn't take.
fn types() {
    let mut desk = new_desk();
    let (mut text, mut a, mut b, mut c) = (Text::<10>::new("old"), 7u8, 1000u16, 70_000u32);
    let ok = run(&mut desk, &mut [ui::field("Text", &mut text), ui::field("u8", &mut a), ui::field("u16", &mut b), ui::field("u32", &mut c)], &[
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
    let ok = run(
        &mut desk,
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
            Press(&[RETURN, CLR, RETURN, RETURN]), // an empty one, then OK with RETURN
        ],
    );
    is(ok && a == -128 && b == -32768 && c == i32::MIN && d == Money::new(1250) && e == Fixed::new(-125));
    is(Date::new(1985, 2, 28) == Some(day) && no_day == Date::default());
}

/// In the middle of a text; and nothing changes without a key.
fn editing() {
    let mut desk = new_desk();
    let mut edit = |text: &str, steps| {
        let mut t = Text::<12>::new(text);
        is(run(&mut desk, &mut [ui::field("Text", &mut t)], steps));
        t
    };
    is(edit("abcdef", &[Press(&[F1])]) == *"abcdef");
    // The first cursor key keeps the old text.
    is(edit("abcdef", &[Press(&[LEFT, LEFT, DEL, F1])]) == *"abcef");
    is(edit("abcdef", &[Press(&[HOME]), Type("XY"), Press(&[RIGHT, DEL, F1])]) == *"XYbcdef");
    is(edit("abcdef", &[Press(&[HOME, DEL, LEFT, F1])]) == *"abcdef");
    is(edit("abcdef", &[Press(&[RIGHT]), Type("ghijklmnop"), Press(&[F1])]) == *"abcdefghijkl");
    // Full: nothing more gets in, at no place.
    is(edit("abcdefghijkl", &[Press(&[HOME]), Type("Z"), Press(&[F1])]) == *"abcdefghijkl");
    is(edit("abcdef", &[Press(&[DEL, F1])]) == *"");
    is(edit("abcdef", &[Press(&[DEL]), Type("new"), Press(&[F1])]) == *"new");

    // Much longer than its box, and longer than what can be edited: it stays whole while nobody changes it.
    let long = "The quick brown fox jumps over the lazy dog, and then once more: the quick brown fox jumps over it.";
    let mut t = Text::<100>::new(long);
    is(run(&mut desk, &mut [ui::field("Long", &mut t)], &[Press(&[LEFT, LEFT, HOME, RIGHT, F1])]));
    is(t == *long);
}

c64_test::tests_small!(types, editing);
