// A shelf of records (the black ones), in a database on disk. The first time, the program puts some in. Then it shows all of
// them, sorted, and looks for what you type.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

data::table! {
    /// One record.
    struct Album in "albums" {
        #[index] artist: Text<15>,
        #[index] year: u16,
        title: Text<18>,
    }
}

const FIRST: [(&str, u16, &str); 7] = [
    ("Kraftwerk", 1975, "Radio-Aktivitaet"),
    ("Vangelis", 1975, "Heaven and Hell"),
    ("Jarre", 1976, "Oxygene"),
    ("Yello", 1985, "Stella"),
    ("Kraftwerk", 1981, "Computerwelt"),
    ("Tangerine Dream", 1974, "Phaedra"),
    ("Jarre", 1978, "Equinoxe"),
];

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    if let Err(e) = work() {
        println!("The database: {e}.");
    }
}

fn work() -> Result<(), data::Error> {
    println!("Opening the shelf. The first time,\nthat takes half a minute ...\n");
    let mut memory = data::Memory::<11>::new();
    let mut shelf = Database::open("shelf", &mut memory)?;
    if shelf.count::<Album>()? == 0 {
        println!("Putting the first records in ...\n");
        for (artist, year, title) in FIRST {
            shelf.add(&Album { artist: artist.into(), year, title: title.into() })?;
        }
        shelf.save()?;
    }

    println!("{} records, sorted by artist:\n", shelf.count::<Album>()?);
    let mut list = shelf.all(Album::artist);
    while let Some((_, album)) = list.next(&mut shelf)? {
        println!("{:15}{:5} {}", album.artist, album.year, album.title);
    }

    let mut line = [0; 16];
    loop {
        print!("\nArtist, or RETURN to end: ");
        let artist = screen::read_line(&mut line);
        if artist.is_empty() {
            return shelf.close();
        }
        let mut found = shelf.equal(Album::artist, artist);
        while let Some((_, album)) = found.next(&mut shelf)? {
            println!("  {} {}", album.year, album.title);
        }
    }
}
