//! c64-kernal: Float as text: reading, printing, places behind the point.
#![no_std]
#![no_main]

use c64::prelude::*;
use core::fmt::Write;

/// Text in a buffer, to compare what is printed.
struct Text([u8; 24], usize);

impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            *self.0.get_mut(self.1).ok_or(core::fmt::Error)? = b;
            self.1 += 1;
        }
        Ok(())
    }
}

#[track_caller]
#[inline(never)]
fn prints(x: Float, want: &str) {
    let mut t = Text([0; 24], 0);
    write!(t, "{x}").unwrap();
    let got = core::str::from_utf8(&t.0[..t.1]).unwrap();
    assert!(got == want, "{got} instead of {want}");
}

const C: fn(f64) -> Float = Float::new;

fn from_text() {
    for (t, x) in [("3.5", 3.5), ("-12", -12.0), ("+7", 7.0), ("1E3", 1000.0), ("2.5e-2", 0.025), (".5", 0.5), ("5.", 5.0), (" 42 ", 42.0), ("0", 0.0)] {
        match Float::parse(t) {
            Some(got) => assert!((got - x).abs() <= Float::new(1.0e-9), "{t}: {got}"),
            None => panic!("{t}"),
        }
    }
    for t in ["", "-", ".", "abc", "1.2.3", "1E", "1E+", "1E999", "12X", "1 2", "--1", "1E99", "0000000000000000000000000000000000"] {
        assert!(Float::parse(t).is_none(), "{t}");
    }
}

fn printing_with_places() {
    let mut t = Text([0; 24], 0);
    write!(t, "{:.2} {:.0} {:6.1}", C(3.14159), C(2.5), C(-1.25)).unwrap();
    let got = core::str::from_utf8(&t.0[..t.1]).unwrap();
    assert!(got == "3.14 3   -1.3", "{got}");
    let mut t = Text([0; 24], 0);
    write!(t, "{:.2} {:.3} {:5}", C(0.005), C(0.0), C(7.0)).unwrap();
    let got = core::str::from_utf8(&t.0[..t.1]).unwrap();
    assert!(got == "0.01 0.000     7", "{got}");
    // Too many digits for this: as without places.
    let mut t = Text([0; 24], 0);
    write!(t, "{:.2} {:?}", C(1.0e12), C(1.5)).unwrap();
    let got = core::str::from_utf8(&t.0[..t.1]).unwrap();
    assert!(got == "1E+12 1.5", "{got}");
}

fn as_basic_prints_them() {
    prints(const { Float::new(0.25) }, "0.25");
    prints(const { Float::new(-0.5) }, "-0.5");
    prints(const { Float::new(1.0e38) }, "1E+38");
    // Rounded up to the next power of two: 2^32 - 0.001.
    prints(const { Float::new(4294967295.999) }, "4.2949673E+09");
    prints(Float::PI, "3.14159265");
    prints(Float::from(-10) / 3, "-3.33333333");
    prints(Float::ZERO, "0");
    prints(Float::from(123_456_789), "123456789");
    prints(C(0.001), "1E-03");
}

c64_test::tests!(as_basic_prints_them, from_text, printing_with_places);
