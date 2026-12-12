// Changing the colour ten times while the VIC draws a single line. The upper
// lines use Raster::new: their colours tremble. The lower ones use
// Raster::stable: there they stand still.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// Each colour change takes 6 clock cycles; in that time the VIC draws 48 dots.
extern "C" fn rainbow() {
    vic::BACKGROUND0.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    vic::BACKGROUND0.write(Color::Red);
    vic::BACKGROUND0.write(Color::Orange);
    vic::BACKGROUND0.write(Color::Yellow);
    vic::BACKGROUND0.write(Color::Green);
    vic::BACKGROUND0.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::Purple);
    vic::BACKGROUND0.write(Color::White);
    vic::BACKGROUND0.write(Color::Black);
}

static TABLE: [Raster; 8] = [
    Raster::new(82, rainbow),
    Raster::new(98, rainbow),
    Raster::new(114, rainbow),
    Raster::new(130, rainbow),
    Raster::stable(167, rainbow),
    Raster::stable(183, rainbow),
    Raster::stable(199, rainbow),
    Raster::stable(215, rainbow),
];

fn start() {
    vic::BORDER.write(Color::DarkGray);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::White);
    screen::clear();
    println!("\n Raster::new: the colours tremble");
    screen::move_to(1, 12);
    print!("Raster::stable: they stand still");

    irq::start_stable_timer();
    irq::set_rasters(&TABLE);

    // Something to do for the main program, so that the interrupts come at
    // different moments.
    let mut n = 0u16;
    loop {
        n = n.wrapping_mul(5).wrapping_add(1);
        core::hint::black_box(n);
    }
}
