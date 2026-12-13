//! c64::gfx::Canvas: lines in multicolor, under the KERNAL and without it.
#![no_std]
#![no_main]

use c64::gfx::{PLACE, SECOND_PLACE};
use c64::prelude::*;

#[path = "../gfx_model.rs"]
#[allow(dead_code)] // each program uses a part of it
mod gfx_model;
#[path = "../gfx_lines.rs"]
mod gfx_lines;
use gfx_lines::all;

fn multicolor_under_the_kernal() {
    all(Canvas::multicolor(Color::Black, [Color::Red, Color::Green, Color::White]), PLACE, SECOND_PLACE.chars(), true);
}

fn multicolor_without_the_kernal() {
    mem::with(mem::Config::Io, || all(Canvas::multicolor(Color::Black, [Color::Red, Color::Green, Color::White]), PLACE, SECOND_PLACE.chars(), true));
}

c64_test::tests!(multicolor_under_the_kernal, multicolor_without_the_kernal);
