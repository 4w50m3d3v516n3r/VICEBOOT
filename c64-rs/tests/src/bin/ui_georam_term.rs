//! c64::ui, the terminal with a GeoRAM (x64sc gets it for this name), its colours copied through the I/O: what boxes
//! cover and whole screens kept there. See ui_keep.rs.
#![no_std]
#![no_main]

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

#[path = "../ui_keep.rs"]
mod keep;

fn boxes() {
    keep::boxes(&mut new_terminal(), keep::text_sum);
}

fn panels() {
    keep::panels(&mut new_terminal(), keep::text_sum, 45_000);
}

c64_test::tests_small!(boxes, panels);
