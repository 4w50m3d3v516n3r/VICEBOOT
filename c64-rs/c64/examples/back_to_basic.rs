// A program that ends. It has switched the KERNAL (the C64's operating system)
// off and has an interrupt running: c64::main! puts everything back.
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io);
c64::main!(start);

// Called in every frame: a red line in the border.
extern "C" fn stripe() {
    vic::BORDER.write(Color::Red);
    vic::wait_line(112);
    vic::BORDER.write(Color::LightBlue);
}

static TABLE: [Raster; 1] = [Raster::new(100, stripe)];

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    irq::set_rasters(&TABLE);
    for seconds in (1..=3).rev() {
        println!("The end in {seconds}...");
        vic::wait_frames(50);
    }
    println!("Over to BASIC.");
}
