// Northern lights over a lake, as an FLI picture: in every line of it other colours. The C64 has colours for
// squares of 8 x 8 dots; fx::fli() makes the VIC read new ones in each of the 200 lines, so that 4 x 1 dots
// can have four colours of their own. The picture comes from the disk with the IRQ loader, which brings its
// 17 KB in 22 seconds; the KERNAL would need 48.
//
// The disk holds "aurora", an FLI Graph 2.2 file that tools/make_fli.py drew. For a disk of your own, name the
// file in Cargo.toml; `cargo c64 run` then starts the program from a disk with it:
//
//     [[package.metadata.c64.files]]
//     path = "aurora.bml"
//     name = "aurora"
//     type = "prg"            # the file has its address already
#![no_std]
#![no_main]

use c64::prelude::*;

// The picture needs all of $C000 to $DFFF: the stack begins below.
c64::main!(start, stack_top = 0xC000);

static TABLE: [Raster; 1] = [fx::fli()];

fn start() {
    println!("Loading the northern lights...");
    // Room for the whole file; `load` leaves out its first two bytes, the address, as file::load does.
    let file = mem::claim(17_474).into_slice(0);
    let mut loader = match Loader::install() {
        Ok(loader) => loader,
        Err(_) => {
            // (Without the error's text: Rust's formatting would take 5 KB, which the picture needs.)
            println!("No fast loading: this needs a 1541, 1570 or 1571.");
            return;
        }
    };
    let loaded = loader.load("aurora", &mut file[2..]);
    drop(loader);
    if loaded.is_err() {
        println!("The picture isn't on the disk.");
        return;
    }
    vic::BORDER.write(Color::Black);
    fx::Fli::new(file).show();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    keyboard::wait_key();
    irq::uninstall();
    gfx::show_text();
}
