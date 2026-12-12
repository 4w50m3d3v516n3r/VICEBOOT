//! c64-irq's stable raster with the KERNAL in: its 60 Hz interrupt and
//! keyboard scan go on and must not disturb it. Runs on PAL and two NTSC
//! machines. The tests: `irq_stable_common.rs` ([`start_stable_timer`]).
#![no_std]
#![no_main]

include!("../irq_stable_common.rs");

fn needs_the_timer() {
    // Compile time: Raster::stable checks its line.
    const R: Raster = Raster::stable(263, top);
    assert_eq!(R.line(), 263);
    assert_eq!(TABLE.map(|r| r.line()), [20, 40, 73, 103, 132, 256, 261]);
}

c64_test::tests!(needs_the_timer, same_cycle_every_frame, again_after_a_restart, late_means_a_later_line);
