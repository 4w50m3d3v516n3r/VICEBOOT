//! c64-kernal in programs with functions and tables under the KERNAL (`mem::under_kernal!`):
//! calls from there, texts and data from there, interrupt handlers there.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::{expect_file, log};

mem::prepare!(mem::Config::Io);

mem::zero_page! {
    static RASTERS: u16 = 0;
}

mem::under_kernal! {
    static DATA: [u8; 300] = [0x5C; 300];
    static NUMBER: [u8; 7] = *b" 12.5e1";
    static COMMAND: [u8; 10] = *b"s0:nothing";
    static NAME: [u8; 4] = *b"high";

    /// The calls are in a function that the KERNAL covers meanwhile.
    fn save() -> Result<(), file::Error> {
        kernal::with_kernal(|| raw::chrout(b'.'));
        assert!(raw::screen() == (40, 25));
        file::save(text(&NAME), &DATA)
    }

    /// Everything in c64-kernal that switches the KERNAL in by itself.
    fn texts_from_there() {
        // From the ROM these would be other bytes: no number, and a syntax error.
        assert!(Float::parse(text(&NUMBER)) == Some(Float::from(125)));
        assert!(Float::from(16).sqrt() == Float::from(4));
        assert!(disk::command(text(&COMMAND)).is_ok());
        assert!(disk::command("there is no such command").is_err());
        let mut f = File::create("lines").unwrap();
        f.write(b"one\rtwo\r").unwrap();
        f.close().unwrap();
        let mut f = File::open("lines").unwrap();
        let mut b = [0; 8];
        assert!(f.read(&mut b) == Ok(8) && b == *b"one\rtwo\r");
    }

    /// Interrupts come also while the KERNAL is in.
    extern "C" fn raster() {
        RASTERS.set(RASTERS.get() + 1);
    }
}

fn text(b: &'static [u8]) -> &'static str {
    core::str::from_utf8(core::hint::black_box(b)).unwrap()
}

static TABLE: [Raster; 1] = [Raster::new(100, raster)];

fn files() {
    irq::set_rasters(&TABLE);
    let r = save();
    let n = RASTERS.get();
    irq::uninstall();
    r.unwrap();
    log!("{n} interrupts ... ");
    assert!(n > 50);
    let address = &raw const DATA as u16;
    assert!(address >= 0xE000);
    expect_file(8, "HIGH", 0x82, address.to_le_bytes().into_iter().chain([0x5C; 300]));
}

fn texts() {
    texts_from_there();
}

c64_test::tests!(files, texts);
