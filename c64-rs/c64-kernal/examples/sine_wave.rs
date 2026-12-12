// Decimals: a sine wave, calculated by the C64's BASIC ROM.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::DarkGray);
    screen::clear();
    screen::move_to(0, 12);
    print!("----------------------------------------");

    // Two waves side by side: 40 columns are two full turns.
    for column in 0..40 {
        let angle = Float::PI * 4 * column / 40;
        // Row 12 is the middle, 10 rows up and down. Rows count downwards.
        let row = Float::from(12.5) - angle.sin() * 10;
        screen::set_text_color(Color::Yellow);
        screen::move_to(column as u8, row.to_i32() as u8);
        print!("*");
    }

    screen::set_text_color(Color::White);
    screen::move_to(22, 1);
    print!("sin(1) = {:.4}", Float::ONE.sin());

    // The picture stays until somebody presses a key.
    keyboard::wait_key();
}
