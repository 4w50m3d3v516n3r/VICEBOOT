//! c64::ui: forms, what is allowed, switches and the pointer. Somebody types, clicks and gives up, and the variables must be right in the end.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui;

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

/// "OK" looks at all fields, also at those where nobody was.
fn rules() {
    let mut desk = new_desk();
    let (mut name, mut pieces) = (Text::<10>::default(), 5u16);
    let ok = run(
        &mut desk,
        &mut [ui::field("Pieces", &mut pieces), ui::checked("Name", &mut name, |n| !n.is_empty(), "A name, please.")],
        &[
            Press(&[F1]), // it goes to the name: what is typed now belongs there
            Type("Ada"),
            Press(&[UP]),
            Type("12"),
            Press(&[F1]),
        ],
    );
    is(ok && name == *"Ada" && pieces == 12);

    let mut n = 5u16;
    let ok = run(&mut desk, &mut [ui::checked("Number", &mut n, |n| *n <= 999, "Up to 999.")], &[Type("1000"), Press(&[F1, RETURN, DOWN, DEL, F1])]);
    is(ok && n == 100);
    // What isn't allowed never gets into the variable, also if somebody gives up.
    let ok = run(&mut desk, &mut [ui::checked("Number", &mut n, |n| *n <= 999, "Up to 999.")], &[Type("1000"), Press(&[RETURN, STOP])]);
    is(!ok && n == 100);
    is(!run(&mut desk, &mut [ui::field("Number", &mut n)], &[Type("7"), Press(&[RETURN, RIGHT, RETURN])]));
}

fn switches() {
    let mut desk = new_desk();
    let (mut on, mut off, mut kind, mut odd) = (true, false, 1, 9);
    let names = ["One", "Two", "Three"];
    let mut fields = [ui::field("On", &mut on), ui::field("Off", &mut off), ui::choice("Kind", &mut kind, &names), ui::choice("Odd", &mut odd, &names)];
    is(run(&mut desk, &mut fields, &[Type(" "), Press(&[RETURN]), Type("  "), Press(&[LEFT, RETURN, RIGHT, RIGHT, RETURN, LEFT, F1])]));
    is(!on && off && kind == 0 && odd == 2);
    let mut kind = 0;
    is(run(&mut desk, &mut [ui::choice("Kind", &mut kind, &names)], &[Press(&[LEFT, LEFT, F1])]));
    is(kind == 1);
    // A variable that holds 255, with 3 names and with 256 (`now + 1` overflowed once).
    let mut odd = 255;
    is(run(&mut desk, &mut [ui::choice("Odd", &mut odd, &names)], &[Press(&[RIGHT, F1])]));
    is(odd == 0);
    static ALL: [&str; 256] = ["x"; 256];
    let mut last = 255;
    is(run(&mut desk, &mut [ui::choice("All", &mut last, &ALL)], &[Press(&[RIGHT, F1])]));
    is(last == 0);
    is(run(&mut desk, &mut [ui::choice("All", &mut last, &ALL)], &[Press(&[LEFT, F1])]));
    is(last == 255);
}

fn clicks() {
    let mut desk = new_desk();
    let (mut a, mut b, mut on) = (1u8, 2u8, false);
    // Field n has the lines 40 + 15 n to 52 + 15 n, from dot 112 on. The buttons: 173 to 187, from dot 72 and 176 on.
    let ok = run(&mut desk, &mut [ui::field("a", &mut a), ui::field("b", &mut b), ui::field("on", &mut on)], &[
        Click(115, 60),
        Type("22"),
        Click(115, 41),
        Type("256"),
        Click(115, 60), // not yet: 256 is too much
        Press(&[DEL]),
        Click(115, 75), // the box gets its tick with the same click
        Click(20, 75),  // its label takes it away again
        Click(115, 75),
        Click(250, 150), // nothing is there
        Click(100, 180),
    ]);
    is(ok && a == 25 && b == 22 && on);
    is(!run(&mut desk, &mut [ui::field("a", &mut a)], &[Type("3"), Click(200, 180)]));
    is(a == 25);
}

c64_test::tests_small!(rules, switches, clicks);
