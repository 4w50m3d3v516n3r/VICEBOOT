//! c64lib-common: shapes drawn as text, and run-length packing.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::log;

// The cases c64lib checks while it assembles, checked while this is compiled.
const _: () = {
    assert!(shape::hires("........") == 0);
    assert!(shape::hires(".......#") == 1);
    assert!(shape::hires("########") == 255);
    assert!(shape::multicolor("....") == 0);
    assert!(shape::multicolor("...#") == 3);
    assert!(shape::multicolor("####") == 255);
    assert!(shape::multicolor(".+o#") == 0b00_01_10_11);
};

static ARROW: [u8; 8] = shape::character(["#.......", "##......", "###.....", "####....", "###.....", "##......", "#.......", "........"]);
static DOTS: [u8; 8] = shape::multicolor_character(["+...", ".o..", "..#.", "...+", "o...", ".#..", "..+.", "...o"]);

fn shapes() {
    assert!(*core::hint::black_box(&ARROW) == [0x80, 0xC0, 0xE0, 0xF0, 0xE0, 0xC0, 0x80, 0]);
    assert!(*core::hint::black_box(&DOTS) == [0x40, 0x20, 0x0C, 0x01, 0x80, 0x30, 0x04, 0x02]);
}

/// Runs of 1, 2, 254, 255, 256, 600 bytes; then bytes that change all the time.
const fn runs() -> [u8; 1400] {
    let (mut a, mut at, mut r) = ([0; 1400], 0, 0);
    let lengths = [1, 2, 254, 255, 256, 600];
    while r < lengths.len() {
        let end = at + lengths[r];
        while at < end {
            a[at] = r as u8 * 3;
            at += 1;
        }
        r += 1;
    }
    while at < a.len() {
        a[at] = at as u8;
        at += 1;
    }
    a
}

const RUNS: [u8; 1400] = runs();
static PACKED: &[u8] = rle::pack!(&RUNS);

fn there_and_back() {
    // 1 + 1 + 1 + 1 + 2 + 3 runs, 32 single bytes, the end.
    assert_eq!(PACKED.len(), 2 * (9 + 32) + 1);
    assert_eq!(rle::packed_len(&RUNS), PACKED.len());
    assert_eq!(rle::unpacked_len(PACKED), Some(1400));
    let to = mem::claim(1402).into_slice(0xEE);
    assert_eq!(rle::unpack(PACKED, &mut to[1..]), 1400);
    assert!(to[0] == 0xEE && to[1401] == 0xEE);
    const fn at(i: usize) -> u8 {
        match i {
            0 => 0,
            1..=2 => 3,
            3..=256 => 6,
            257..=511 => 9,
            512..=767 => 12,
            768..=1367 => 15,
            _ => i as u8,
        }
    }
    for (i, b) in to[1..1401].iter().enumerate() {
        assert!(*b == at(i), "byte {}: {} instead of {}", i, b, at(i));
    }
}

/// More than 128 pairs: the packed data goes over a page, at all its distances to the next.
fn packed_over_a_page() {
    let m = mem::claim(1600).into_slice(0);
    let (packed, to) = m.split_at_mut(1100);
    for start in (0..256).step_by(17) {
        for i in 0..400 {
            packed[start + 2 * i] = 1;
            packed[start + 2 * i + 1] = i as u8;
        }
        packed[start + 800] = 0;
        let p = &packed[start..start + 801];
        assert!(rle::unpack(p, to) == 400, "start {}", start);
        assert!(to[..400].iter().enumerate().all(|(i, b)| *b == i as u8), "start {}", start);
        // The last byte is the end: without it the data is damaged.
        assert!(rle::unpacked_len(&p[..800]).is_none() && rle::unpacked_len(&p[..799]).is_none());
        assert!(rle::unpacked_len(&p[..512]).is_none() && rle::unpacked_len(&p[..256]).is_none());
    }
}

fn damaged_and_empty() {
    const NOTHING: [u8; 1] = rle::pack_array(b"");
    assert_eq!(NOTHING, [0]);
    assert_eq!(rle::unpack(&NOTHING, &mut []), 0);
    assert_eq!(rle::unpack_to(&NOTHING, 0x0400), 0);
    assert_eq!(rle::unpacked_len(&[]), None);
    assert_eq!(rle::unpacked_len(&[5]), None);
    assert_eq!(rle::unpacked_len(&[5, 1]), None);
    // A 0 as a value isn't the end.
    assert_eq!(rle::unpacked_len(&[5, 0]), None);
    assert_eq!(rle::unpacked_len(&[5, 0, 0]), Some(5));
    // 258 * 255 = 65,790 is more than the C64 has.
    let many = mem::claim(518).into_slice(255);
    many[514] = 0;
    assert_eq!(rle::unpacked_len(&many[..515]), None);
    // 256 * 255 = 65,280 isn't.
    many[512] = 0;
    assert_eq!(rle::unpacked_len(&many[..513]), Some(65_280));
}

static ROWS: &[u8] = rle::pack!(&[0x2A; 1000]);

fn fixed_address() {
    assert_eq!(rle::unpack_to(ROWS, 0x0400), 1000);
    let peek = |a: u16| unsafe { core::ptr::read_volatile(a as *const u8) };
    assert!((0x0400..0x07E8).all(|a| peek(a) == 0x2A));
    assert_eq!(rle::unpack_to(rle::pack!(&[0x07; 1000]), 0xD800), 1000);
    assert!((0xD800..0xDBE8).all(|a| peek(a) & 15 == 7));
}

fn speed() {
    use c64::cia::{CIA2, ControlA, ControlB};
    let to = mem::claim(1000).into_slice(0);
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    mem::without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.control_b().write(ControlB::empty());
        CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
        rle::unpack(ROWS, to);
        CIA2.control_a().write(ControlA::empty());
    });
    let n = 0xFFFF - CIA2.timer_a();
    log!("1000 equal bytes: {} cycles ", n);
    assert!(n < 12_500);
}

c64_test::tests!(shapes, there_and_back, packed_over_a_page, damaged_and_empty, fixed_address, speed);
