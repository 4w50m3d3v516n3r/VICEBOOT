//! c64::ui, the desk with a GeoRAM (x64sc gets it for this name): what boxes cover and whole screens kept there. See ui_keep.rs.
#![no_std]
#![no_main]

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

#[path = "../ui_keep.rs"]
mod keep;

fn boxes() {
    keep::boxes(&mut new_desk(), keep::picture_sum);
}

fn panels() {
    keep::panels(&mut new_desk(), keep::picture_sum, 180_000);
}

c64_test::tests_small!(boxes, panels);
