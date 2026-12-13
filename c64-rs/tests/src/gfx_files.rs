// Picture files for the tests of c64::gfx (gfx_picture.rs, kernal_disk_picture.rs): every byte of a file is
// different from its neighbours, and where the parts are is written down here a second time, from the
// sources in docs/resources.md, not from the crate.

use c64::gfx::Format;
use c64::prelude::*;

/// The bytes of a file, with the load address at the beginning.
pub struct Kind {
    pub format: Format,
    pub len: u16,
    /// High byte of the load address.
    pub address: u8,
    pub dots: u16,
    pub screen: u16,
    /// 0: hires, there are none.
    pub colors: u16,
    pub background: u16,
}

pub const KINDS: [Kind; 4] = [
    Kind { format: Format::Koala, len: 10003, address: 0x60, dots: 2, screen: 8002, colors: 9002, background: 10002 },
    Kind { format: Format::AdvancedArtStudio, len: 10018, address: 0x20, dots: 2, screen: 8002, colors: 9018, background: 9003 },
    Kind { format: Format::ArtStudio, len: 9009, address: 0x20, dots: 2, screen: 8002, colors: 0, background: 0 },
    Kind { format: Format::Doodle, len: 9218, address: 0x5C, dots: 1026, screen: 2, colors: 0, background: 0 },
];

impl Kind {
    pub fn byte(&self, at: u16) -> u8 {
        match at {
            0 => 0,
            1 => self.address,
            // No period of 256, 1000 or 8000 bytes: a wrong place shows.
            _ => (at as u8).wrapping_mul(7) ^ (at >> 8) as u8 ^ self.address,
        }
    }

    /// 100 bytes at a time: reading each one under the KERNAL by itself takes far too long.
    fn same(&self, address: u16, start: u16, len: u16) {
        let mut part = [0; 100];
        for at in (0..len).step_by(100) {
            mem::ram_copy_out(address + at, &mut part);
            for (i, b) in part.iter().enumerate() {
                assert!(*b == self.byte(start + at + i as u16), "byte {} of the file", start + at + i as u16);
            }
        }
    }

    /// Whether the picture is on the screen as it should be.
    pub fn check(&self, place: VideoLayout) {
        self.same(place.chars(), self.dots, 8000);
        self.same(place.screen(), self.screen, 1000);
        if self.colors != 0 {
            for i in 0..1000 {
                assert!(color_ram::read(i) as u8 == self.byte(self.colors + i) & 15, "colour {}", i);
            }
        }
        let multicolor = self.colors != 0;
        if multicolor {
            assert_eq!(vic::BACKGROUND0.read() as u8, self.byte(self.background) & 15);
        }
        assert_eq!(VideoLayout::current(), place);
        let (c1, c2) = (vic::CONTROL1.read(), vic::CONTROL2.read());
        assert!(c1.contains(vic::Control1::BITMAP | vic::Control1::DISPLAY_ON) && !c1.contains(vic::Control1::EXTENDED_COLOR));
        assert_eq!(c2.contains(vic::Control2::MULTICOLOR), multicolor);
        assert_eq!(self.format.mode() == vic::Mode::MulticolorBitmap, multicolor);
    }
}
