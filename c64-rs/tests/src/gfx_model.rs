// For the tests of gfx::Canvas: a second picture that is drawn dot by dot with the simplest arithmetic there is.
// Whatever the canvas draws, the model draws as well, and then every byte of both must be the same.

use c64::prelude::*;

pub struct Model {
    pub place: VideoLayout,
    /// Where the copy is: 8000 bytes that nobody else uses, perhaps under a ROM.
    pub copy: u16,
    pub multicolor: bool,
    pub pen: Pen,
}

const EDGE: u8 = 0x5A;

impl Model {
    // Not inlined: otherwise each test gets a copy of everything, and the program is too large.
    /// For a canvas that is empty.
    #[inline(never)]
    pub fn new(place: VideoLayout, copy: u16, multicolor: bool) -> Model {
        for at in (0..8000).step_by(100) {
            mem::ram_copy_in(copy + at, &[0; 100]);
        }
        // Behind the dots and the colours of the fields nothing may change.
        mem::ram_write(place.chars() + 8000, EDGE);
        mem::ram_write(place.chars() - 1, EDGE);
        Model { place, copy, multicolor, pen: Pen::Draw }
    }

    #[inline(never)]
    pub fn dot(&self, x: i16, y: i16) {
        let width = if self.multicolor { 160 } else { 320 };
        if x < 0 || y < 0 || x >= width || y >= 200 {
            return;
        }
        let (x, y) = (x as u16, y as u16);
        let (column, shift, all) = if self.multicolor { (x / 4, 6 - 2 * (x % 4), 3) } else { (x / 8, 7 - x % 8, 1) };
        let at = self.copy + y / 8 * 320 + column * 8 + y % 8;
        let byte = mem::ram_read(at);
        let before = byte >> shift & all;
        let after = match self.pen {
            Pen::Draw => 1,
            Pen::Draw2 => 2,
            Pen::Draw3 => 3,
            Pen::Erase => 0,
            Pen::Invert => all - before,
        };
        mem::ram_write(at, byte & !(all << shift) | after << shift);
    }

    #[inline(never)]
    pub fn line(&self, x1: i16, y1: i16, x2: i16, y2: i16) {
        let (x1, y1, x2, y2) = if x1 <= x2 { (x1, y1, x2, y2) } else { (x2, y2, x1, y1) };
        let (dx, dy) = (x2 - x1, (y2 - y1).abs());
        let (long, short) = (dx.max(dy) as u32, dx.min(dy) as u32);
        for i in 0..=long {
            // How many steps to the side there were until here: i * short / long, rounded; half goes down.
            let side = if long == 0 { 0 } else { ((i * short + long - 1 - long / 2) / long) as i16 };
            let i = i as i16;
            let (a, b) = if dx >= dy { (i, side) } else { (side, i) };
            self.dot(x1 + a, if y2 < y1 { y1 - b } else { y1 + b });
        }
    }

    #[inline(never)]
    pub fn round(&self, x: i16, y: i16, r: i16, filled: bool) {
        let half = |dy: i16| {
            let w = (0..=r).rev().find(|w| w * w + dy * dy <= r * r + r).unwrap_or(0);
            if self.multicolor { w / 2 } else { w }
        };
        for dy in -r..=r {
            let (here, next) = (half(dy), half(dy.abs() + 1));
            for dx in -here..=here {
                if filled || dy.abs() == r || dx.abs() == here || dx.abs() > next {
                    self.dot(x + dx, y + dy);
                }
            }
        }
    }

    #[inline(never)]
    pub fn letter_a(&self, x: i16, y: i16) {
        // The capital A of the character ROM, seen on every C64.
        for (row, bits) in [0x18, 0x3C, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00].into_iter().enumerate() {
            for i in 0..8 {
                if bits & 0x80 >> i != 0 {
                    self.dot(x + i, y + row as i16);
                }
            }
        }
    }

    /// Whether the picture is the same as the model, down to the last byte.
    #[inline(never)]
    pub fn check(&self, what: &str) {
        let (mut a, mut b) = ([0u8; 100], [0u8; 100]);
        for at in (0..8000u16).step_by(100) {
            mem::ram_copy_out(self.place.chars() + at, &mut a);
            mem::ram_copy_out(self.copy + at, &mut b);
            if a != b {
                let i = a.iter().zip(&b).position(|(a, b)| a != b).unwrap_or(0);
                panic!("{}: byte {} is {:02X}, not {:02X}", what, at + i as u16, a[i], b[i]);
            }
        }
        assert!(mem::ram_read(self.place.chars() + 8000) == EDGE && mem::ram_read(self.place.chars() - 1) == EDGE, "{}: drawn outside", what);
    }
}
