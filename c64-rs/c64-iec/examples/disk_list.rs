// Which drives are there, and what is on the disk in the first one?
#![no_std]
#![no_main]

use c64::drive::{Directory, FileKind};
use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightGray);
    screen::clear();

    if let Err(e) = show() {
        println!("That didn't work: {e}.");
    }
}

fn show() -> Result<(), disk::Error> {
    for n in drive::all() {
        println!("Drive {n}: {}", drive::kind(n)?);
    }

    let mut directory = Directory::open()?;
    screen::set_text_color(Color::White);
    println!("\nOn \"{}\":\n", directory.title());

    // "?" gives an error to our caller, start.
    while let Some(file) = directory.next()? {
        // Each kind of file in its own colour.
        screen::set_text_color(match file.kind {
            FileKind::Prg => Color::LightGreen,
            FileKind::Seq => Color::Yellow,
            FileKind::Rel => Color::LightRed,
            _ => Color::Gray,
        });
        println!("{:16}  {}  {:3} blocks", file.name, file.kind, file.blocks);
    }

    screen::set_text_color(Color::White);
    println!("\n{} blocks are free.", directory.free_blocks());
    Ok(())
}
