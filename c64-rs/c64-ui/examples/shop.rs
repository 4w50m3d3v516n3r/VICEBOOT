// A small shop: its articles and its customers, in one database on the disks of two drives. The records lie in drive 8,
// the indexes in drive 9, and the program doesn't have to care: it asks for a list, and the database knows where.
//
// The menus say what can be done; each entry also has a key. The first time, the program puts some articles and customers
// into the database.
//
// This is the business program of c64-rs. It fits with `cargo c64 build --small`, and with 768 bytes for its stack
// instead of 1 KB: `cargo c64 build` finds that it gets at most 500 bytes deep, and checks it (ADR 0077).
//
// It is written for `ui::Screen`, so it runs on the desk and in the terminal alike. Built as `shop_terminal` (see
// c64-ui's Cargo.toml), the same file opens the terminal; the program has only the look it uses.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{self, Desk, Entry, Menu, Screen, Terminal};

c64::main!(start, stack_reserve = 768);

data::table! {
    /// An article on the shelf.
    struct Article in "articles" {
        #[index] name: Text<20>,
        pieces: u16,
        price: Money,
    }
}

data::table! {
    /// Somebody who buys here.
    struct Customer in "customers" {
        #[index] name: Text<20>,
        city: Text<14>,
    }
}

/// Name, pieces, price in cents.
const ARTICLES: [(&str, u16, i32); 8] = [
    ("Commodore 64", 12, 59900),
    ("Disk drive 1541-II", 4, 34900),
    ("Datasette 1530", 9, 7900),
    ("Joystick", 25, 2990),
    ("Mouse 1351", 6, 6900),
    ("Monitor 1084S", 3, 49900),
    ("Disks, 10 pieces", 40, 1990),
    ("Programmer's guide", 6, 2990),
];

const CUSTOMERS: [(&str, &str); 4] = [("Ada Lovelace", "London"), ("Grace Hopper", "New York"), ("Alan Turing", "Manchester"), ("Konrad Zuse", "Berlin")];

#[derive(Clone, Copy, PartialEq)]
enum Action {
    New,
    Change,
    Sell,
    Remove,
    Other,
    End,
}

const ARTICLE_MENUS: &[Menu<Action>] = &[
    Menu::new("Shop", &[Entry::new("Customers", Key::F(3), Action::Other), Entry::new("End", Key::F(7), Action::End)]),
    Menu::new("Article", &[
        Entry::new("New ...", Key::Char('n'), Action::New),
        Entry::new("Change ...", Key::Char('c'), Action::Change),
        Entry::new("Sell one", Key::Char('s'), Action::Sell),
        Entry::new("Remove", Key::Char('r'), Action::Remove),
    ]),
];

const CUSTOMER_MENUS: &[Menu<Action>] = &[
    Menu::new("Shop", &[Entry::new("Articles", Key::F(1), Action::Other), Entry::new("End", Key::F(7), Action::End)]),
    Menu::new("Customer", &[
        Entry::new("New ...", Key::Char('n'), Action::New),
        Entry::new("Change ...", Key::Char('c'), Action::Change),
        Entry::new("Remove", Key::Char('r'), Action::Remove),
    ]),
];

/// The terminal, if this program is built as `shop_terminal`: decided while compiling.
const TERMINAL: bool = same(env!("CARGO_CRATE_NAME").as_bytes(), b"shop_terminal");

const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

fn start() {
    if TERMINAL { shop(&mut Terminal::open("Shop")) } else { shop(&mut Desk::open("Shop")) }
}

fn shop(ui: &mut impl Screen) {
    // The database's room in memory: on the desk the text screen, which nobody sees now.
    let memory = ui.memory().expect("the first time");
    if work(ui, memory).is_err() {
        ui.message("The database", "doesn't work. Are there disks in drives 8 and 9?");
    }
}

fn work(ui: &mut impl Screen, memory: &mut data::Memory<4>) -> Result<(), data::Error> {
    // Not "shop": a project of that name has its program by that name on the disk in drive 8.
    let mut shop = Database::open_on(&[8, 9], "shop data", memory)?;
    if shop.count::<Article>()? == 0 {
        ui.window("Putting the first records in ...");
        for (name, pieces, cents) in ARTICLES {
            shop.add(&Article { name: name.into(), pieces, price: Money::new(cents) })?;
        }
        for (name, city) in CUSTOMERS {
            shop.add(&Customer { name: name.into(), city: city.into() })?;
        }
        shop.save()?;
    }
    let mut customers = false;
    loop {
        let action = if customers { customer(ui, &mut shop)? } else { article(ui, &mut shop)? };
        match action {
            Action::Other => customers = !customers,
            Action::End => return shop.close(),
            _ => {}
        }
    }
}

/// The list of articles, and what is chosen there. Gives back what the list doesn't do itself.
fn article(ui: &mut impl Screen, shop: &mut Database) -> Result<Action, data::Error> {
    let list = shop.all(Article::name);
    let (action, id) = ui.browse("Articles", shop, list, ARTICLE_MENUS, |article, row| {
        row.text(0, &article.name);
        row.value(170, &article.pieces);
        row.value(220, &article.price);
    })?;
    let old = match id {
        Some(id) => shop.get(id)?,
        None => None,
    };
    match (action, id, old) {
        (Action::New, _, _) => {
            let mut a = Article { name: Text::default(), pieces: 0, price: Money::new(0) };
            if article_form(ui, "New article", &mut a) {
                shop.add(&a)?;
            }
        }
        (Action::Change, Some(id), Some(mut a)) => {
            if article_form(ui, "Change the article", &mut a) {
                shop.update(id, &a)?;
            }
        }
        (Action::Sell, Some(id), Some(mut a)) => {
            if a.pieces == 0 {
                ui.message("Sold out", "There is none left of it.");
            } else {
                a.pieces -= 1;
                shop.update(id, &a)?;
            }
        }
        (Action::Remove, Some(id), Some(_)) => {
            if ui.confirm("Remove", "Away with this article?", "Remove") {
                shop.remove(id)?;
            }
        }
        _ => {}
    }
    Ok(action)
}

fn article_form(ui: &mut impl Screen, title: &str, a: &mut Article) -> bool {
    ui.form(title, &mut [
        ui::checked("Name", &mut a.name, |n| !n.is_empty(), "Every article needs a name."),
        ui::checked("In stock", &mut a.pieces, |n| *n <= 9999, "The shelf has room for 9999."),
        ui::field("Price", &mut a.price),
    ])
}

/// The list of customers, and what is chosen there.
fn customer(ui: &mut impl Screen, shop: &mut Database) -> Result<Action, data::Error> {
    let list = shop.all(Customer::name);
    let (action, id) = ui.browse("Customers", shop, list, CUSTOMER_MENUS, |customer, row| {
        row.text(0, &customer.name);
        row.text(170, &customer.city);
    })?;
    let old = match id {
        Some(id) => shop.get(id)?,
        None => None,
    };
    match (action, id, old) {
        (Action::New, _, _) => {
            let mut c = Customer { name: Text::default(), city: Text::default() };
            if customer_form(ui, "New customer", &mut c) {
                shop.add(&c)?;
            }
        }
        (Action::Change, Some(id), Some(mut c)) => {
            if customer_form(ui, "Change the customer", &mut c) {
                shop.update(id, &c)?;
            }
        }
        (Action::Remove, Some(id), Some(_)) => {
            if ui.confirm("Remove", "Away with this customer?", "Remove") {
                shop.remove(id)?;
            }
        }
        _ => {}
    }
    Ok(action)
}

fn customer_form(ui: &mut impl Screen, title: &str, c: &mut Customer) -> bool {
    ui.form(title, &mut [ui::checked("Name", &mut c.name, |n| !n.is_empty(), "Every customer needs a name."), ui::field("City", &mut c.city)])
}
