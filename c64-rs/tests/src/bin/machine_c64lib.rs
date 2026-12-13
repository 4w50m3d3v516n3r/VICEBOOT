//! c64lib's `detectNtsc`: which C64 is this? Runs on a PAL C64 and on two NTSC ones. The raster
//! beam is the witness, independent of what the KERNAL says.
#![no_std]
#![no_main]

use c64::prelude::*;

fn lines_and_clock() {
    let mut last = 0;
    for _ in 0..3000 {
        last = last.max(vic::raster_line());
    }
    let pal = last > 280;
    c64_test::log!("last line {}, PAL: {} ", last, pal);
    assert_eq!(kernal::is_pal(), pal);
    assert_eq!(kernal::clock_hz(), if pal { PAL_HZ } else { NTSC_HZ });
    // Compiled Rust looks at every second line or so; the oldest NTSC chip has one less.
    let lines = if pal { vic::PAL_LINES } else { vic::NTSC_LINES };
    assert!(last < lines && last >= lines - 4);
}

c64_test::tests!(lines_and_clock);
