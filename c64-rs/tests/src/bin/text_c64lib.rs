//! c64lib's `text` without the tiles, with the cases of its 64spec files
//! (<https://github.com/c64lib/text>, MIT).
#![no_std]
#![no_main]

use c64::prelude::*;

const SCREEN: u16 = 0x0400;

fn row(n: u8) -> [u8; 40] {
    let mut b = [0; 40];
    mem::ram_copy_out(SCREEN + screen::cell(0, n), &mut b);
    b
}

fn dots() {
    mem::fill(SCREEN, 1000, b'.');
    color_ram::fill(Color::Black);
}

/// Everything else is still a dot, and black.
fn only(places: core::ops::Range<u16>) {
    for i in 0..1000 {
        if !places.contains(&i) {
            assert!(mem::ram_read(SCREEN + i) == b'.' && color_ram::read(i) == Color::Black, "place {}", i);
        }
    }
}

/// outText, outTextXYC: and then c64lib's two mistakes, the second call and row 0.
fn text_at() {
    dots();
    screen::set_text_color(Color::LightBlue);
    screen::move_to(4, 3);
    screen::print("bez wegla nie ma a8i");
    const AT: u16 = screen::cell(4, 3);
    let want: [u8; 20] = screen::codes("bez wegla nie ma a8i", 0);
    assert!(row(3)[4..24] == want);
    assert!((AT..AT + 20).all(|i| color_ram::read(i) == Color::LightBlue));
    only(AT..AT + 20);
    dots();
    screen::move_to(4, 3);
    screen::print("again");
    only(AT..AT + 5);
    dots();
    screen::move_to(4, 0);
    screen::print("top");
    only(4..7);
}

/// outHex, outHexNibble, outNumberXYC.
fn numbers() {
    dots();
    screen::move_to(4, 3);
    screen::print_hex(0x59);
    const AT: u16 = screen::cell(4, 3);
    assert!(row(3)[4..6] == *b"59");
    assert_eq!(color_ram::read(AT + 1), Color::LightBlue);
    only(AT..AT + 2);
    for n in 0..=255u8 {
        screen::move_to(0, 0);
        screen::print_hex(n);
        print!("{:02X}", n);
        let r = row(0);
        assert!(r[..2] == r[2..4], "{}", n);
    }
}

/// incText, outHexNibbleOfs.
fn codes() {
    const _: () = {
        let [b, c] = screen::codes("bc", 0);
        let [one_more, two_more] = screen::codes("ab", 1);
        assert!(b == 2 && c == 3 && one_more == b && two_more == c);
        let [a, zero, at] = screen::codes("A0@", 128);
        assert!(a == 0x41 + 128 && zero == 0x30 + 128 && at == 128);
        let [over] = screen::codes("a", 255);
        assert!(over == 0);
    };
    // What `print` writes for all of ASCII that is printable.
    static ALL: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
    static ALL_CODES: [u8; 95] = screen::codes(ALL, 0);
    screen::move_to(0, 10);
    screen::print(ALL);
    let mut have = [0; 95];
    mem::ram_copy_out(SCREEN + screen::cell(0, 10), &mut have);
    assert!(have == ALL_CODES);
}

/// copyScreenBlock: its 6 x 3 block at (4, 3), and the last corner of the screen.
fn block() {
    static BLOCK: [u8; 18] = [0, 1, 2, 0, 1, 2, 3, 4, 5, 3, 4, 5, 0, 3, 5, 0, 3, 5];
    const COLORS: [Color; 6] = [Color::LightRed, Color::Gray, Color::LightBlue, Color::White, Color::Cyan, Color::Green];
    for (column, first) in [(4, 3), (34, 22)] {
        dots();
        screen::draw_block(column, first, 6, &BLOCK, |code| COLORS[code as usize]);
        let mut n = 0;
        for r in 0..25 {
            for c in 0..40 {
                let at = screen::cell(c, r);
                let (code, color) = (mem::ram_read(SCREEN + at), color_ram::read(at));
                if (column..column + 6).contains(&c) && (first..first + 3).contains(&r) {
                    assert!(code == BLOCK[n] && color == COLORS[code as usize]);
                    n += 1;
                } else {
                    assert!(code == b'.' && color == Color::Black);
                }
            }
        }
        assert_eq!(n, 18);
    }
}

/// scroll1x1, in the last row.
fn scroller() {
    dots();
    let mut s = screen::Scroller::new("ab\u{a3}1", 24);
    s.step();
    assert!(row(24)[38..] == [b'.', 1]);
    for _ in 0..39 {
        s.step();
    }
    // 40 characters: ten times the text.
    assert!(row(24).chunks(4).all(|c| c == [1, 2, 0x1C, b'1']));
    s.step();
    assert!(row(24)[..4] == [2, 0x1C, b'1', 1] && row(24)[39] == 1);
    only(960..1000);
}

/// In dots: after 8 of them it has moved by one character, whatever the steps were.
fn scroller_in_dots() {
    for dots in 1..=8u8 {
        mem::fill(SCREEN, 1000, b'.');
        let mut s = screen::Scroller::new("abcdefghijklmnopqrstuvwxyz", 5);
        for n in 1..=16u8 {
            let fine = s.advance(dots);
            let last = row(5)[39];
            let characters = if last == b'.' { 0 } else { last };
            // The first one starts behind the edge, at 7.
            assert_eq!(characters as i16 * 8 - fine as i16, n as i16 * dots as i16 - 7);
        }
    }
}

c64_test::tests!(text_at, numbers, codes, block, scroller, scroller_in_dots);
