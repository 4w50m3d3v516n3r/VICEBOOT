//! c64::data: numbers to text and back, as fields show and read them (c64-data/asm/number.s). The same cases as the test
//! `fields` of `host-c64-data`, which checks the Rust version of the same functions on the PC.
#![no_std]
#![no_main]

use core::fmt::{self, Write};

use c64::data::{Date, Field, Fixed, Money};

/// A short text, without `alloc`.
struct Line {
    bytes: [u8; 24],
    len: usize,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            *self.bytes.get_mut(self.len).ok_or(fmt::Error)? = b;
            self.len += 1;
        }
        Ok(())
    }
}

fn shown<F: Field>(value: &F) -> Line {
    let mut line = Line { bytes: [0; 24], len: 0 };
    assert!(value.show(&mut line).is_ok(), "too long");
    line
}

/// Each value shows as its text, and the text gives the value again.
fn around<F: Field + PartialEq>(values: &[F], texts: &[&str]) {
    for (value, text) in values.iter().zip(texts) {
        let line = shown(value);
        assert!(line.bytes.get(..line.len) == Some(text.as_bytes()), "shown wrong");
        assert!(F::parse(text).as_ref() == Some(value), "read wrong");
    }
}

fn whole_numbers() {
    around(&[0u8, 7, 255], &["0", "7", "255"]);
    around(&[0u16, 255, 256, 65535], &["0", "255", "256", "65535"]);
    around(&[0u32, 65536, 4_294_967_295], &["0", "65536", "4294967295"]);
    around(&[i8::MIN, -1, 0, 1, i8::MAX], &["-128", "-1", "0", "1", "127"]);
    around(&[i16::MIN, -256, -1, 0, 255, 256], &["-32768", "-256", "-1", "0", "255", "256"]);
    around(&[i32::MIN, -1, 0, i32::MAX], &["-2147483648", "-1", "0", "2147483647"]);
    // One more than fits, and what isn't a number.
    assert!(u8::parse("256").is_none() && u16::parse("65536").is_none() && u32::parse("4294967296").is_none());
    assert!(i8::parse("-129").is_none() && i32::parse("2147483648").is_none() && u32::parse("99999999999").is_none());
    for wrong in ["", "-", "+1", "1 ", "x", "--1", "1.5", "."] {
        assert!(u16::parse(wrong).is_none() && i16::parse(wrong).is_none(), "a number");
    }
}

fn money() {
    around(&[-250, -5, 0, 5, 100, 123_456].map(Money::new), &["-2.50", "-0.05", "0.00", "0.05", "1.00", "1234.56"]);
    around(&[-1, 1, i32::MAX].map(Fixed::<9>::new), &["-0.000000001", "0.000000001", "2.147483647"]);
    // The smallest can be shown, but not read: `Fixed::parse` reads the digits as a positive `i32` (on the PC as well).
    let line = shown(&Money::new(i32::MIN));
    assert!(line.bytes.get(..line.len) == Some(b"-21474836.48".as_slice()), "shown wrong");
    for wrong in ["", "-", ".", "1.2.3", "1.234", "x", "1 ", "+1", "99999999999", "--1", "21474836.48"] {
        assert!(Money::parse(wrong).is_none(), "money");
    }
    assert!(Money::parse("12.5") == Some(Money::new(1250)) && Money::parse(".5") == Some(Money::new(50)) && Money::parse("7.") == Some(Money::new(700)));
    assert!(Money::parse("-0.5") == Some(Money::new(-50)) && Money::parse("0012") == Some(Money::new(1200)));
}

fn dates() {
    let days = [Date::default(), Date::new(1, 2, 3).expect("a day"), Date::new(1982, 12, 31).expect("a day")];
    around(&days, &["", "0001-02-03", "1982-12-31"]);
}

c64_test::tests_small!(whole_numbers, money, dates);
