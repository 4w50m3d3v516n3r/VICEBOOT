//! c64::ui, a list of `expansion::Records` on the desk, with an REU (x64sc gets it for this name). See ui_records.rs.
#![no_std]
#![no_main]

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

#[path = "../ui_records.rs"]
mod records;

fn lists() {
    records::lists(&mut new_desk());
}

c64_test::tests_small!(lists);
