//! c64::gfx::Canvas: lines in hires, under the KERNAL and without it.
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

fn hires_under_the_kernal() {
    all(Canvas::hires(Color::White, Color::Black), PLACE, SECOND_PLACE.chars(), false);
}

fn hires_without_the_kernal() {
    mem::with(mem::Config::Io, || all(Canvas::hires(Color::White, Color::Black), PLACE, SECOND_PLACE.chars(), false));
}

c64_test::tests!(hires_under_the_kernal, hires_without_the_kernal);
