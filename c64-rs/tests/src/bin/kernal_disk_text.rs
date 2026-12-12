//! c64-kernal: files piece by piece: texts, several files at once, names. The disk: see
//! kernal_disk.
#![no_std]
#![no_main]

use c64::file::File;
use c64::prelude::*;
use c64_test::{expect_file, expect_no_file};
use core::fmt::Write;

const SEQ: u8 = 0x81;

fn a_diary() {
    let mut f = File::create("diary").unwrap();
    writeln!(f, "Dear Diary, {} + {}", 1, 2).unwrap();
    write!(f, "caf\u{e9}").unwrap();
    f.close().unwrap();
    let mut f = File::append("diary").unwrap();
    writeln!(f, " au lait").unwrap();
    f.write(&[b'E', b'N', b'D']).unwrap();
    f.close().unwrap();
    let text = b"\xC4EAR \xC4IARY, 1 + 2\rCAF? AU LAIT\rEND";
    expect_file(8, "DIARY", SEQ, text.iter().copied());

    let mut f = File::open("diary").unwrap();
    let mut line = [0; 40];
    assert!(f.read_line(&mut line) == Ok(Some("Dear Diary, 1 + 2")));
    assert!(f.read_line(&mut line) == Ok(Some("caf? au lait")));
    assert!(f.read_line(&mut line) == Ok(Some("end")));
    assert!(f.read_line(&mut line) == Ok(None));
    assert!(f.read(&mut line) == Ok(0));
    f.close().unwrap();
    // In pieces, when the buffer is short.
    let mut f = File::open("diary").unwrap();
    assert!(f.read_line(&mut line[..8]) == Ok(Some("Dear Dia")));
    assert!(f.read_line(&mut line) == Ok(Some("ry, 1 + 2")));
}

fn an_empty_text() {
    File::create("empty").unwrap().close().unwrap();
    let mut f = File::open("empty").unwrap();
    // Two quirks of the 1541: it writes a RETURN into an empty file, and gives a file with one
    // byte back as four: the byte, 0, 2 (its own "end at byte 2"), and the byte again.
    let mut b = [0x55; 6];
    let n = f.read(&mut b);
    assert!(n == Ok(4) && b == [13, 0, 2, 13, 0x55, 0x55], "{n:?} {b:?}");
    expect_file(8, "EMPTY", SEQ, [13].into_iter());
}

fn several_at_once() {
    file::save("level 1", &[0x77; 300]).unwrap();
    let mut f = File::open("test").unwrap();
    let mut g = File::open("level 1").unwrap();
    let (mut x, mut y) = ([0; 3], [0; 3]);
    f.read(&mut x).unwrap();
    g.read(&mut y).unwrap();
    assert!(x == [0x34, 0x12, 0] && y[2] == 0x77);
    // Reading from one and writing into another.
    drop(g);
    let mut h = File::create("copy").unwrap();
    f.read(&mut x).unwrap();
    h.write(&x).unwrap();
    f.read(&mut y).unwrap();
    h.write(&y).unwrap();
    h.close().unwrap();
    f.close().unwrap();
}

fn names() {
    disk::rename("copy", "New Name").unwrap();
    expect_file(8, "NEW NAME", SEQ, [7, 14, 21, 28, 35, 42].into_iter());
    expect_no_file(8, "COPY");
    file::save("x", &[0]).unwrap();
    disk::delete("X").unwrap();
    expect_no_file(8, "X");
    // 16 characters, the longest name.
    file::save("abcdefghijklmnop", &[5]).unwrap();
    assert!(file::load("abcdefghijklmnop", &mut [0; 4]) == Ok(1));
}

c64_test::tests!(a_diary, an_empty_text, several_at_once, names);
