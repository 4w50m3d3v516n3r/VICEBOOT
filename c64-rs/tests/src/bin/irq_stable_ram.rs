//! c64-irq's stable raster without the KERNAL. Runs on PAL and two NTSC
//! machines.
#![no_std]
#![no_main]

c64_mem::prepare!(c64_mem::Config::Io);

include!("../irq_stable_common.rs");

c64_test::tests!(same_cycle_every_frame, again_after_a_restart, late_means_a_later_line);
