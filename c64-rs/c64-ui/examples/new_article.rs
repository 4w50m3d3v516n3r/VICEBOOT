// A form for a new article: each field knows what can be typed into it.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{self, Desk};

c64::main!(start);

const KINDS: [&str; 4] = ["Computer", "Disk drive", "Monitor", "Accessories"];

fn start() {
    let mut name = Text::<24>::new("Disk drive 1541-II");
    let mut kind = 1;
    let mut price = Money::new(34900);
    let mut pieces = 4u16;
    let mut since = Date::new(1988, 3, 1).unwrap_or_default();
    let mut offer = true;

    let mut desk = Desk::open("Inventory");
    let ok = desk.form("Change an article", &mut [
        ui::checked("Name", &mut name, |n| !n.is_empty(), "Every article needs a name."),
        ui::choice("Kind", &mut kind, &KINDS),
        ui::field("Price", &mut price),
        ui::checked("In stock", &mut pieces, |n| *n <= 999, "The shelf has room for 999."),
        ui::field("Since", &mut since),
        ui::field("Special offer", &mut offer),
    ]);
    desk.window("Articles");
    desk.text(1, 8, if ok { "Changed:" } else { "Still the old one:" });
    desk.text(3, 8, &name);
    keyboard::wait_key();
}
