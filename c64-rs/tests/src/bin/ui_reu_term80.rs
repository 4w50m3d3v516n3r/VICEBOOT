//! c64::ui, the terminal in 80 columns with an REU (x64sc gets it for this name): what boxes cover and whole screens kept there. See ui_keep.rs.
#![no_std]
#![no_main]

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

#[path = "../ui_keep.rs"]
mod keep;

fn boxes() {
    keep::boxes(&mut new_wide_terminal(), keep::picture_sum);
}

fn panels() {
    keep::panels(&mut new_wide_terminal(), keep::picture_sum, 16_500);
}

c64_test::tests_small!(boxes, panels);
