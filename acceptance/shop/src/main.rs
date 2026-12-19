// The business program of c64-rs's acceptance (SPEC §6), as a project of its own: c64-ui's example `shop`, with its
// Cargo.toml saying which disks it needs. `cargo c64 run` puts the empty one for the indexes into drive 9, here and on a
// VICEBOOT machine (--target).
//
// A small shop: its articles and its customers, in one database on the disks of two drives. The records lie in drive 8,
// the indexes in drive 9, and the program doesn't have to care: it asks for a list, and the database knows where.
//
// The menus say what can be done; each entry also has a key. The first time, the program puts some articles and customers
// into the database.
//
// This is the business program of c64-rs. It fits with `cargo c64 build --small`.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{self, Desk, Entry, Menu};

// 768 bytes for the stack instead of 1 KB: `cargo c64 build` finds that it gets at most 500 bytes deep, and checks it.
// With Rust 1.100 the program needs the room (ADR 0077).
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

fn start() {
    let mut desk = Desk::open("Shop");
    // The database's room in memory: the text screen, which nobody sees now.
    let memory = desk.text_memory().expect("the first time");
    if work(&mut desk, memory).is_err() {
        desk.message("The database", "doesn't work. Are there disks in drives 8 and 9?");
    }
}

fn work(desk: &mut Desk, memory: &mut data::Memory<4>) -> Result<(), data::Error> {
    let mut shop = Database::open_on(&[8, 9], "shop", memory)?;
    if shop.count::<Article>()? == 0 {
        desk.window("Putting the first records in ...");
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
        let action = if customers { customer(desk, &mut shop)? } else { article(desk, &mut shop)? };
        match action {
            Action::Other => customers = !customers,
            Action::End => return shop.close(),
            _ => {}
        }
    }
}

/// The list of articles, and what is chosen there. Gives back what the list doesn't do itself.
fn article(desk: &mut Desk, shop: &mut Database) -> Result<Action, data::Error> {
    let list = shop.all(Article::name);
    let (action, id) = desk.browse("Articles", shop, list, ARTICLE_MENUS, |article, row| {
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
            if article_form(desk, "New article", &mut a) {
                shop.add(&a)?;
            }
        }
        (Action::Change, Some(id), Some(mut a)) => {
            if article_form(desk, "Change the article", &mut a) {
                shop.update(id, &a)?;
            }
        }
        (Action::Sell, Some(id), Some(mut a)) => {
            if a.pieces == 0 {
                desk.message("Sold out", "There is none left of it.");
            } else {
                a.pieces -= 1;
                shop.update(id, &a)?;
            }
        }
        (Action::Remove, Some(id), Some(_)) => {
            if desk.confirm("Remove", "Away with this article?", "Remove") {
                shop.remove(id)?;
            }
        }
        _ => {}
    }
    Ok(action)
}

fn article_form(desk: &mut Desk, title: &str, a: &mut Article) -> bool {
    desk.form(title, &mut [
        ui::checked("Name", &mut a.name, |n| !n.is_empty(), "Every article needs a name."),
        ui::checked("In stock", &mut a.pieces, |n| *n <= 9999, "The shelf has room for 9999."),
        ui::field("Price", &mut a.price),
    ])
}

/// The list of customers, and what is chosen there.
fn customer(desk: &mut Desk, shop: &mut Database) -> Result<Action, data::Error> {
    let list = shop.all(Customer::name);
    let (action, id) = desk.browse("Customers", shop, list, CUSTOMER_MENUS, |customer, row| {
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
            if customer_form(desk, "New customer", &mut c) {
                shop.add(&c)?;
            }
        }
        (Action::Change, Some(id), Some(mut c)) => {
            if customer_form(desk, "Change the customer", &mut c) {
                shop.update(id, &c)?;
            }
        }
        (Action::Remove, Some(id), Some(_)) => {
            if desk.confirm("Remove", "Away with this customer?", "Remove") {
                shop.remove(id)?;
            }
        }
        _ => {}
    }
    Ok(action)
}

fn customer_form(desk: &mut Desk, title: &str, c: &mut Customer) -> bool {
    desk.form(title, &mut [ui::checked("Name", &mut c.name, |n| !n.is_empty(), "Every customer needs a name."), ui::field("City", &mut c.city)])
}
