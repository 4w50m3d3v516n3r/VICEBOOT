//! Sprites drawn as text, and c64lib's `rotateCharRight` and `rotateCharBottom` with the bytes
//! of its 64spec files.
#![no_std]
#![no_main]

use c64::prelude::*;

const fn row(n: usize, text: &'static str) -> [u8; 63] {
    let mut rows = ["........................"; 21];
    rows[n] = text;
    shape::sprite(rows)
}
const fn wide(n: usize, text: &'static str) -> [u8; 63] {
    let mut rows = ["............"; 21];
    rows[n] = text;
    shape::multicolor_sprite(rows)
}

/// sh, sm.
fn sprites() {
    static FIRST: [u8; 63] = row(0, "#......##.#.#.#.########");
    static LAST: [u8; 63] = row(20, "#......##.#.#.#.########");
    static WIDE: [u8; 63] = wide(5, ".+o#####+...");
    let mut want = [0; 63];
    want[..3].copy_from_slice(&[0x81, 0xAA, 0xFF]);
    assert!(*core::hint::black_box(&FIRST) == want);
    want.rotate_left(3);
    assert!(*core::hint::black_box(&LAST) == want);
    let mut want = [0; 63];
    want[15..18].copy_from_slice(&[0x1B, 0xFF, 0x40]);
    assert!(*core::hint::black_box(&WIDE) == want);
}

const CHARACTER: [u8; 8] = [0, 0b1000_0001, 0b0111_1110, 0xFF, 0b1010_1010, 0b1000_0000, 1, 0b0101_0101];

fn rotations() {
    let mut c = core::hint::black_box(CHARACTER);
    shape::rotate_right(&mut c);
    assert!(c == [0, 0b1100_0000, 0b0011_1111, 0xFF, 0b0101_0101, 0b0100_0000, 0b1000_0000, 0b1010_1010]);
    shape::rotate_left(&mut c);
    assert!(c == CHARACTER);
    shape::rotate_left(&mut c);
    assert!(c == [0, 0b0000_0011, 0b1111_1100, 0xFF, 0b0101_0101, 1, 0b0000_0010, 0b1010_1010]);
    c = CHARACTER;
    shape::rotate_down(&mut c);
    assert!(c == [0b0101_0101, 0, 0b1000_0001, 0b0111_1110, 0xFF, 0b1010_1010, 0b1000_0000, 1]);
    shape::rotate_up(&mut c);
    assert!(c == CHARACTER);
    for _ in 0..8 {
        shape::rotate_right(&mut c);
        shape::rotate_down(&mut c);
    }
    assert!(c == CHARACTER);
}

c64_test::tests!(sprites, rotations);
