// A picture that takes 763 bytes in the program instead of 10,003. It was packed on the PC, in this folder:
//
//     cargo c64 pack sunset.koa
//     sunset.koa.packed: 763 instead of 10,003 bytes (7%)
//
// and the C64 unpacks it just before it shows it, into memory that the program asks for. (This picture packs so well
// because it is painted by a program, the one of the example `sunset`; a photo packs to 50 or 60 percent.)
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static SUNSET: Packed = Packed::new(include_bytes!("sunset.koa.packed"));

fn start() {
    // Room for the picture as it was before packing.
    let room = mem::claim(SUNSET.unpacked_len() as u16).into_slice(0);
    let koala = SUNSET.unpack(room);

    vic::BORDER.write(Color::Black);
    Picture::new(koala).show();

    keyboard::wait_key();
    gfx::show_text();
    screen::clear();
    println!("Good night!");
}
