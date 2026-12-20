//! c64::ui, a list of `expansion::Records` in the terminal, with an REU (x64sc gets it for this name). See
//! ui_records.rs.
#![no_std]
#![no_main]

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

#[path = "../ui_records.rs"]
mod records;

fn lists() {
    records::lists(&mut new_terminal());
}

fn rows() {
    records::rows_in_terminal(&mut new_terminal());
}

c64_test::tests_small!(lists, rows);
