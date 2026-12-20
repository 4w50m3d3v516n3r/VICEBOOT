// Four screens kept in an REU or a GeoRAM, and shown in turn: each one comes back in a blink.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

/// A screen: 1,000 characters at $0400, then its 1,000 colours from $D800, each in 1 KB of the expansion.
const SCREEN: u32 = 2048;
/// Each screen's two colours.
const COLORS: [(Color, Color); 4] = [(Color::Blue, Color::LightBlue), (Color::Brown, Color::Yellow), (Color::Green, Color::LightGreen), (Color::Red, Color::LightRed)];

fn start() {
    let Some(mut found) = expansion::find() else {
        println!("No REU or GeoRAM here.");
        println!("In VICE: -reu -reusize 512");
        return;
    };
    let Ok(screens) = found.claim("screens", 4 * SCREEN) else {
        println!("The expansion is full.");
        return;
    };
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    // Draw each screen once, and put it away.
    for n in 0..4u8 {
        draw(n, &found);
        screens.stash(n as u32 * SCREEN, 0x0400, 1000);
        screens.stash_io(n as u32 * SCREEN + 1024, color_ram::BASE, 1000);
    }
    // Then only bring them back: no drawing any more.
    let mut n = 0;
    loop {
        vic::wait_line(vic::LAST_LINE + 1);
        screens.fetch(n * SCREEN, 0x0400, 1000);
        screens.fetch_io(n * SCREEN + 1024, color_ram::BASE, 1000);
        vic::wait_frames(50);
        n = (n + 1) % 4;
    }
}

/// Screen `n`: diagonal stripes of its colours, and a box with words in the middle.
fn draw(n: u8, found: &expansion::Expansion) {
    screen::clear();
    let (dark, light) = COLORS[n as usize];
    for row in 0..25u8 {
        // Two codes that both look like a block: a space and a shifted space, with their colours turned.
        let mut stripe = [0xA0u8; 40];
        for (column, code) in stripe.iter_mut().enumerate() {
            if (column as u8 + row + 2 * n) % 8 < 4 {
                *code = 0xE0;
            }
        }
        screen::draw_block(0, row, 40, &stripe, |code| if code == 0xE0 { light } else { dark });
    }
    let blank = [0x20u8; 28 * 7];
    screen::draw_block(6, 9, 28, &blank, |_| Color::White);
    screen::set_text_color(Color::White);
    screen::move_to(8, 10);
    println!("Screen {} of 4", n + 1);
    screen::move_to(8, 12);
    let kind = match found.kind() {
        expansion::Kind::Reu => "REU",
        expansion::Kind::GeoRam => "GeoRAM",
    };
    println!("kept in the {kind}");
    screen::move_to(8, 13);
    println!("of {} KB", found.size() / 1024);
}
