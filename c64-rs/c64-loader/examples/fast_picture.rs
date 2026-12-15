// Loads a picture from the disk while an interrupt changes the border's colour 50 times a second: that is what an IRQ
// loader is for. The KERNAL would need half a minute for these 40 blocks, and the stripes would stop while it loads.
//
// The disk holds the picture "sunset", a Koala file (the one of c64-gfx's example `sunset`). For a disk of your own,
// name the file in Cargo.toml; `cargo c64 run` then starts the program from a disk with it:
//
//     [[package.metadata.c64.files]]
//     path = "sunset.koa"
//     name = "sunset"
//     type = "prg"            # a Koala file has its address already
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

mem::zero_page! {
    static FRAME: u8 = 0;
}

const STRIPES: [Color; 4] = [Color::Blue, Color::LightBlue, Color::Cyan, Color::LightBlue];

/// At the top of every picture: the border gets the next colour.
extern "C" fn stripes() {
    FRAME.set(FRAME.get().wrapping_add(1));
    vic::BORDER.write(STRIPES[(FRAME.get() & 3) as usize]);
}

static RASTERS: [Raster; 1] = [Raster::new(0, stripes)];

fn start() {
    println!("Loading the sunset...");
    // Room for the whole Koala file; `load` leaves out its first two bytes, the address, as file::load does.
    let koala = mem::claim(10_003).into_slice(0);
    let mut loader = match Loader::install() {
        Ok(loader) => loader,
        Err(e) => {
            println!("No fast loading: {e}");
            return;
        }
    };
    irq::set_rasters(&RASTERS);
    let loaded = loader.load("sunset", &mut koala[2..]);
    irq::uninstall();
    drop(loader);
    match loaded {
        Ok(_) => {
            vic::BORDER.write(Color::Black);
            Picture::new(koala).show();
            keyboard::wait_key();
            gfx::show_text();
        }
        Err(e) => println!("{e}"),
    }
}
