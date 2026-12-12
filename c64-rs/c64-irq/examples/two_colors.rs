// Two background colours on one screen: a blue sky and green grass.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// The C64 calls these two functions in every frame, at the lines in TABLE.
extern "C" fn sky() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::LightBlue);
}

extern "C" fn grass() {
    vic::BORDER.write(Color::Green);
    vic::BACKGROUND0.write(Color::Green);
}

// Line 5 is above the picture, 180 in the lower half of the screen.
static TABLE: [Raster; 2] = [Raster::new(5, sky), Raster::new(180, grass)];

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    irq::set_rasters(&TABLE);

    // The main program knows nothing about the colours and goes on.
    let mut seconds = 0u16;
    loop {
        screen::move_to(12, 5);
        print!("{seconds} seconds");
        vic::wait_frames(50);
        seconds += 1;
    }
}
