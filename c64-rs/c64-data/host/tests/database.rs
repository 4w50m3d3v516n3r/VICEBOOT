//! c64-data against a model, on disk drives that lose their power and refuse to work.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use c64_data::{Database, Date, Error, Id, Memory, Money, Table, Text};
use c64_expansion::RamDisk;
use c64_kernal::{Content, Cut, PowerCut, disk, new_disks, power_on, with};

/// "Drive 0": the database on the RAM disk.
const RAM: &[u8] = &[0];

fn open_db<'a, const N: usize>(drives: &[u8], memory: &'a mut Memory<N>) -> Result<Database<'a>, Error> {
    if drives == RAM { Database::open_on_ram_disk(&RamDisk::mock(), "shop", memory) } else { Database::open_on(drives, "shop", memory) }
}

/// The blocks a drive's disk uses, or the RAM disk's.
fn used(drive: u8) -> usize {
    with(|w| if drive == 0 { w.ram.values().map(|f| f.bytes.len().div_ceil(256)).sum() } else { w.drives[&drive].used() })
}

c64_data::table! {
    pub struct Customer in "customers" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        town: Text<16>,
        owes: Money,
    }
}

c64_data::table! {
    /// With an index on a link.
    struct Order in "orders" {
        #[index] customer: Id<Customer>,
        #[index] day: Date,
        pieces: u16,
    }
}

c64_data::table! {
    /// The biggest possible one.
    struct Big in "big" {
        #[unique] key: Text<40>,
        text: Text<200>
    }
}

/// The first number for the random tests. `SEED=1000 cargo test` tries others.
fn first() -> u64 {
    std::env::var("SEED").map_or(1, |s| s.parse().unwrap())
}

/// Only one database can be open, so the tests have to wait for each other.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // If the last one has failed.
    c64_data::power_cut();
    guard
}

/// Like `rand`, but always the same.
#[derive(Clone)]
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

#[derive(Clone, Default, PartialEq)]
struct Model {
    customers: Vec<(Id<Customer>, Customer)>,
    orders: Vec<(Id<Order>, Order)>,
    big: Vec<(Id<Big>, Big)>,
}

const NAMES: [&str; 12] = ["Ada", "ada", "Grace", "Charles", "Alan", "Bill", "Jack", "Chuck", "Bob", "Al", "Alanis", "Zoe"];

fn customer(r: &mut Random) -> Customer {
    Customer {
        number: r.below(400) as u16,
        name: format!("{}{}", NAMES[r.below(12)], if r.below(2) == 0 { String::new() } else { format!(" {}", r.below(50)) }).as_str().into(),
        town: ["London", "", "Paris, Texas"][r.below(3)].into(),
        owes: Money::new(r.below(100_000) as i32 - 50_000),
    }
}

fn order(r: &mut Random, m: &Model) -> Order {
    let customer = if m.customers.is_empty() { Id::default() } else { m.customers[r.below(m.customers.len())].0 };
    Order { customer, day: Date::new(1982 + r.below(3) as u16, r.below(12) as u8 + 1, r.below(28) as u8 + 1).unwrap(), pieces: r.below(1000) as u16 }
}

fn big(r: &mut Random) -> Big {
    Big { key: format!("key {}", r.below(60)).as_str().into(), text: "x".repeat(r.below(201)).as_str().into() }
}

/// One random change, in the database and in the model.
fn change(db: &mut Database, m: &mut Model, r: &mut Random, grow: usize) -> Result<(), Error> {
    match r.below(10 + grow) {
        0 | 1 if !m.customers.is_empty() => {
            let i = r.below(m.customers.len());
            assert!(db.remove(m.customers[i].0)?);
            m.customers.swap_remove(i);
        }
        2 if !m.orders.is_empty() => {
            let i = r.below(m.orders.len());
            assert!(db.remove(m.orders[i].0)?);
            m.orders.swap_remove(i);
        }
        3 if !m.big.is_empty() => {
            let i = r.below(m.big.len());
            assert!(db.remove(m.big[i].0)?);
            m.big.swap_remove(i);
        }
        4 | 5 if !m.customers.is_empty() => {
            let i = r.below(m.customers.len());
            let mut c = m.customers[i].1.clone();
            match r.below(3) {
                0 => c.owes += Money::new(1),
                1 => c.name = customer(r).name,
                _ => c = customer(r),
            }
            let clash = m.customers.iter().enumerate().any(|(k, (_, other))| k != i && other.number == c.number);
            match db.update(m.customers[i].0, &c) {
                Ok(there) => {
                    assert!(there && !clash);
                    m.customers[i].1 = c;
                }
                Err(Error::Exists) => assert!(clash),
                Err(e) => return Err(e),
            }
        }
        6 => {
            let b = big(r);
            match db.add(&b) {
                Ok(id) => m.big.push((id, b)),
                Err(Error::Exists) => assert!(m.big.iter().any(|(_, o)| o.key.eq_ignore_ascii_case(&b.key))),
                Err(e) => return Err(e),
            }
        }
        7 | 8 => {
            let o = order(r, m);
            m.orders.push((db.add(&o)?, o));
        }
        _ => {
            let c = customer(r);
            let clash = m.customers.iter().any(|(_, other)| other.number == c.number);
            match db.add(&c) {
                Ok(id) => {
                    assert!(!clash && m.customers.iter().all(|(other, _)| *other != id));
                    m.customers.push((id, c));
                }
                Err(Error::Exists) => assert!(clash),
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

/// All of a table in the order of an index, forwards and backwards.
fn listed<T: Table, F: c64_data::Field>(db: &mut Database, index: c64_data::Index<T, F>) -> Vec<(Id<T>, T)> {
    let mut list = db.all(index);
    let mut v = Vec::new();
    while let Some(x) = list.next(db).unwrap() {
        v.push(x);
    }
    assert!(list.next(db).unwrap().is_none());
    for x in v.iter().rev() {
        assert!(list.previous(db).unwrap().unwrap().0 == x.0);
    }
    assert!(list.previous(db).unwrap().is_none());
    assert!(list.next(db).unwrap().map(|x| x.0) == v.first().map(|x| x.0));
    v
}

fn same<T: PartialEq + Clone, K: Ord>(found: &[(Id<T>, T)], model: &[(Id<T>, T)], key: impl Fn(&T) -> K) -> bool {
    found.len() == model.len() && found.is_sorted_by_key(|x| key(&x.1)) && model.iter().all(|x| found.contains(x))
}

fn equals(db: &mut Database, m: &Model) -> bool {
    db.count::<Customer>().unwrap() as usize == m.customers.len()
        && db.count::<Order>().unwrap() as usize == m.orders.len()
        && same(&listed(db, Customer::number), &m.customers, |c| c.number)
        && same(&listed(db, Customer::name), &m.customers, |c| c.name.to_ascii_uppercase())
        && same(&listed(db, Order::customer), &m.orders, |o| format!("{:?}", 0 * o.pieces))
        && same(&listed(db, Order::day), &m.orders, |o| o.day)
        && same(&listed(db, Big::key), &m.big, |b| b.key.to_ascii_uppercase())
}

fn searches(db: &mut Database, m: &Model, r: &mut Random) {
    let number = r.below(400) as u16;
    let want = m.customers.iter().find(|(_, c)| c.number == number);
    assert!(db.find(Customer::number, number).unwrap().as_ref() == want);
    let name = NAMES[r.below(12)];
    let mut list = db.equal(Customer::name, name);
    let mut n = 0;
    while let Some((id, c)) = list.next(db).unwrap() {
        assert!(c.name.eq_ignore_ascii_case(name) && db.get(id).unwrap() == Some(c));
        n += 1;
    }
    assert!(n == m.customers.iter().filter(|(_, c)| c.name.eq_ignore_ascii_case(name)).count());
    assert!(list.previous(db).unwrap().is_some() == (n != 0));
    // From a place in the middle, in both directions.
    let smaller = m.customers.iter().filter(|(_, c)| c.name.to_ascii_uppercase() < name.to_ascii_uppercase()).map(|(_, c)| c.name.to_ascii_uppercase()).max();
    let mut list = db.from(Customer::name, name);
    assert!(list.previous(db).unwrap().map(|(_, c)| c.name.to_ascii_uppercase()) == smaller);
}

fn random_steps<const N: usize>(drives: &[u8], seed: u64, steps: usize) {
    new_disks(drives, 664);
    let mut r = Random(seed);
    let mut m = Model::default();
    let mut memory = Memory::<N>::new();
    let mut step = 0;
    while step < steps {
        let mut db = open_db(drives, &mut memory).unwrap();
        for _ in 0..r.below(400) {
            step += 1;
            change(&mut db, &mut m, &mut r, if step < steps * 2 / 3 { 6 } else { 0 }).unwrap();
            if r.below(5) == 0 {
                searches(&mut db, &m, &mut r);
            }
            if r.below(40) == 0 {
                db.save().unwrap();
            }
        }
        assert!(equals(&mut db, &m), "seed {seed}, step {step}");
        db.close().unwrap();
    }
}

#[test]
fn behaves_like_the_model() {
    let _alone = alone();
    for seed in (1..=6).map(|n| first() + n) {
        random_steps::<12>(&[8], seed, 3000);
        random_steps::<12>(&[8, 9], seed, 2000);
        random_steps::<32>(&[10, 8, 9], seed, 2000);
        random_steps::<12>(RAM, seed, 3000);
    }
}

/// Writing the same once more must not harm what was saved before. (It did: only found with the 1000th and 11000th seed.)
#[test]
fn the_same_once_more() {
    let _alone = alone();
    for saves in 0..4 {
        new_disks(&[8], 664);
        let mut memory = Memory::<12>::new();
        let mut db = Database::open("shop", &mut memory).unwrap();
        let mut c = customer(&mut Random(5));
        let id = db.add(&c).unwrap();
        db.close().unwrap();
        let mut db = Database::open("shop", &mut memory).unwrap();
        c.owes = Money::new(4711);
        assert!(db.update(id, &c).unwrap());
        for _ in 0..saves {
            db.save().unwrap();
            assert!(db.update(id, &c).unwrap());
        }
        db.close().unwrap();
        let mut db = Database::open("shop", &mut memory).unwrap();
        assert!(db.get(id).unwrap() == Some(c), "with {saves} saves");
    }
}

c64_data::table! {
    /// With as many indexes as possible.
    struct Book in "books" {
        #[index] title: Text<30>,
        #[index] author: Text<20>,
        #[index] about: Text<30>,
        #[unique] number: u16,
    }
}

/// With little memory, what earlier changes occupy has to make room for the next one. The sizes are the ones that `Memory`
/// promises to be enough.
#[test]
fn little_memory() {
    let _alone = alone();
    little::<12>(false);
    little::<16>(true);
}

fn little<const N: usize>(update: bool) {
    let mut r = Random(first() + 77);
    for drives in [&[8][..], &[8, 9], RAM] {
        new_disks(drives, 664);
        let mut memory = Memory::<N>::new();
        let mut db = open_db(drives, &mut memory).unwrap();
        let mut book = |number: u16| {
            let mut word = |n: usize| format!("{:05}", r.below(n));
            Book { number, title: word(100_000).as_str().into(), about: word(30).as_str().into(), author: word(1000).as_str().into() }
        };
        let mut ids: Vec<_> = (0..250).map(|n| db.add(&book(n * 7 % 250)).unwrap()).collect();
        // All four keys change at once.
        if update {
            for (n, id) in ids.iter().enumerate() {
                assert!(db.update(*id, &book(1000 - n as u16)).unwrap());
            }
        }
        for id in ids.split_off(100) {
            assert!(db.remove(id).unwrap());
        }
        assert!(listed(&mut db, Book::title).len() == 100 && listed(&mut db, Book::about).len() == 100 && listed(&mut db, Book::number).len() == 100);
        db.close().unwrap();
    }
}

/// The drive does what it should, but its answer gets lost: so nobody knows whether the new catalogue is on the disk, and with it
/// the old journal invalid. Whatever is saved after that has to be there.
#[test]
fn lost_answers() {
    let _alone = alone();
    let mut errors = 0;
    for at in 0..60 {
        new_disks(&[8], 664);
        let mut memory = Memory::<32>::new();
        let mut db = Database::open("shop", &mut memory).unwrap();
        // So many saves that a group needs a new journal, but a single change doesn't.
        for number in 0..15 {
            db.add(&Customer { number, ..Default::default() }).unwrap();
            db.save().unwrap();
        }
        with(|w| (w.fail, w.late) = (Some((at, 1, disk::Error::NoDisk)), true));
        let group = db.together(|db| db.add(&Customer { number: 100, ..Default::default() }).map(|_| ()));
        errors += group.is_err() as usize;
        with(|w| w.fail = None);
        let want = 16 + group.is_ok() as u16;
        db.add(&Customer { number: 200, ..Default::default() }).unwrap();
        db.save().unwrap();
        std::mem::forget(db);
        c64_data::power_cut();
        with(|w| w.drives.values_mut().for_each(|d| d.flush(0)));
        power_on();
        let mut db = Database::open("shop", &mut memory).unwrap();
        assert!(db.count::<Customer>().unwrap() == want && db.find(Customer::number, 200).unwrap().is_some(), "answer {at} lost");
        db.close().unwrap();
    }
    assert!(errors > 3, "{errors}");
}

/// So much at once that the journal gets full, up to its last page: it works, or nothing has happened.
#[test]
fn a_full_journal() {
    let _alone = alone();
    let mut worked = [0, 0];
    for before in 0..40 {
        for many in (1..30).step_by(2) {
            new_disks(&[8], 664);
            let mut memory = Memory::<64>::new();
            let mut db = Database::open("shop", &mut memory).unwrap();
            let key = |n: usize| Big { key: format!("{n}").as_str().into(), text: "x".repeat(200).as_str().into() };
            for n in 0..before {
                db.add(&key(1000 + n)).unwrap();
            }
            let r = db.together(|db| (0..many).try_for_each(|n| db.add(&key(n)).map(|_| ())));
            assert!(matches!(r, Ok(()) | Err(Error::TooMuch)), "{r:?}");
            worked[r.is_err() as usize] += 1;
            let want = before + if r.is_ok() { many } else { 0 };
            for _ in 0..2 {
                assert!(listed(&mut db, Big::key).len() == want && db.count::<Big>().unwrap() as usize == want);
                db.save().unwrap();
                std::mem::forget(db);
                c64_data::power_cut();
                power_on();
                db = Database::open("shop", &mut memory).unwrap();
            }
            db.close().unwrap();
        }
    }
    assert!(worked[0] > 20 && worked[1] > 20, "{worked:?}");
}

#[test]
fn empties_and_fills_again() {
    let _alone = alone();
    new_disks(&[8], 664);
    let mut memory = Memory::<12>::new();
    let mut db = Database::open("shop", &mut memory).unwrap();
    let mut blocks = Vec::new();
    for round in 0..6 {
        let ids: Vec<_> = (0..300u16)
            .map(|n| db.add(&Customer { number: if round % 2 == 0 { n } else { 999 - n }, name: format!("{}", n as u32 * 7919 % 1000).as_str().into(), ..Default::default() }).unwrap())
            .collect();
        assert!(db.count::<Customer>().unwrap() == 300);
        for id in &ids {
            assert!(db.remove(*id).unwrap() && !db.remove(*id).unwrap());
            assert!(db.get(*id).unwrap().is_none());
        }
        assert!(listed(&mut db, Customer::number).is_empty() && listed(&mut db, Customer::name).is_empty());
        blocks.push(with(|w| w.drives[&8].used()));
    }
    // Nothing gets lost: the same room every time.
    assert!(blocks.iter().all(|b| *b <= blocks[0] + 16), "{blocks:?}");
}

/// What the program does until the power goes: the models after each step, and after which one `save` came back last.
fn story(drives: &[u8], seed: u64, models: &mut Vec<Model>, saved: &mut usize) {
    let mut r = Random(seed);
    let mut m = Model::default();
    let mut memory = Memory::<12>::new();
    models.push(m.clone());
    let mut db = open_db(drives, &mut memory).unwrap();
    for _ in 0..70 {
        if r.below(6) == 0 {
            // Several at once. The states in between aren't in `models`: they must never be seen.
            let mut now = m.clone();
            db.together(|db| {
                for _ in 0..3 {
                    change(db, &mut now, &mut r, 6)?;
                }
                Ok(())
            })
            .unwrap();
            m = now;
        } else {
            change(&mut db, &mut m, &mut r, 6).unwrap();
        }
        models.push(m.clone());
        if r.below(4) == 0 {
            db.save().unwrap();
            *saved = models.len() - 1;
        }
    }
    db.close().unwrap();
    *saved = models.len() - 1;
}

/// Opens the database after a power cut: one of the states since the last `save`.
fn check_after_cut(drives: &[u8], models: &[Model], saved: usize, what: &str) {
    power_on();
    let mut memory = Memory::<12>::new();
    let mut db = open_db(drives, &mut memory).unwrap_or_else(|e| panic!("{what}: {e}"));
    let found = (saved..models.len()).find(|i| equals(&mut db, &models[*i]));
    let Some(found) = found else { panic!("{what}: none of the states {saved} to {}", models.len() - 1) };
    // And it can be used.
    let mut m = models[found].clone();
    let mut r = Random(99);
    for _ in 0..12 {
        change(&mut db, &mut m, &mut r, 6).unwrap();
    }
    assert!(equals(&mut db, &m), "{what}: afterwards");
    db.close().unwrap();
    let mut db = open_db(drives, &mut memory).unwrap();
    assert!(equals(&mut db, &m), "{what}: opened once more");
}

fn cut_at<R>(at: usize, how: Cut, f: impl FnOnce() -> R) -> Option<R> {
    with(|w| (w.writes, w.cut) = (0, Some((at, how))));
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(e) if e.is::<PowerCut>() => {
            c64_data::power_cut();
            None
        }
        Err(e) => std::panic::resume_unwind(e),
    }
}

/// The power goes at every single write, in three ways, and then again at every write of the repair.
#[test]
fn survives_power_cuts() {
    let _alone = alone();
    std::panic::set_hook(Box::new(|info| {
        if !info.payload().is::<PowerCut>() {
            eprintln!("{info}");
        }
    }));
    let mut cuts = 0;
    for (drives, seed) in [(&[8][..], 1), (&[8, 9], 2), (&[9, 8, 10], 3), (RAM, 4)] {
        let seed = first() + seed;
        // Cuts whose database was checked afterwards: not those that tore a page.
        let mut checked = 0;
        for how in [Cut::Lost, Cut::Written, Cut::Torn] {
            for at in 0.. {
                new_disks(drives, 664);
                let (mut models, mut saved) = (Vec::new(), 0);
                let done = cut_at(at, how, || story(drives, seed, &mut models, &mut saved)).is_some();
                if done {
                    break;
                }
                // Nothing is safe in the middle of the creation, but it has to work then.
                cuts += 1;
                let torn_pages = torn(drives);
                if torn_pages {
                    // A torn page that isn't the journal or the catalogue: that is the known gap.
                    continue;
                }
                let disks = with(|w| (w.drives.clone(), w.ram.clone()));
                let what = format!("{drives:?} {how:?} at write {at}");
                // The change that was cut can be there, too: redo it in the model.
                check_after_cut(drives, &with_next(drives, seed, &models), saved, &what);
                checked += 1;
                if at % 7 == 0 {
                    for again in 0..40 {
                        with(|w| (w.drives, w.ram) = disks.clone());
                        power_on();
                        let mut memory = Memory::<12>::new();
                        if cut_at(again, how, || open_db(drives, &mut memory).map(|_| ())).is_some() {
                            break;
                        }
                        if !torn(drives) {
                            check_after_cut(drives, &with_next(drives, seed, &models), saved, &format!("{what}, repair cut at {again}"));
                        }
                    }
                }
            }
        }
        println!("{drives:?}: {checked} power cuts checked");
        assert!(checked > 100, "{drives:?}: {checked}");
    }
    let _ = std::panic::take_hook();
    println!("{cuts} power cuts");
    assert!(cuts > 200);
}

thread_local! {
    static WHOLE: std::cell::RefCell<BTreeMap<(Vec<u8>, u64), Vec<Model>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// The states up to the one that comes after those in `models`.
fn with_next(drives: &[u8], seed: u64, models: &[Model]) -> Vec<Model> {
    let key = (drives.to_vec(), seed);
    let whole = WHOLE.with(|w| w.borrow().get(&key).cloned()).unwrap_or_else(|| {
        let world = with(|w| (w.drives.clone(), w.ram.clone(), w.ram_room));
        new_disks(drives, 664);
        let mut all = Vec::new();
        story(drives, seed, &mut all, &mut 0);
        with(|w| (w.drives, w.ram, w.ram_room) = world);
        WHOLE.with(|w| w.borrow_mut().insert(key, all.clone()));
        all
    });
    whole[..(models.len() + 2).min(whole.len())].to_vec()
}

/// Is a page torn that has no second copy?
fn torn(drives: &[u8]) -> bool {
    if drives == RAM {
        // Its two marks differ.
        return with(|w| w.ram.get("shop").is_some_and(|f| f.bytes.chunks(256).skip(26).any(|p| p.len() == 256 && p[254] != p[255])));
    }
    with(|w| {
        drives.iter().enumerate().any(|(v, d)| match w.drives[d].files.get("shop") {
            Some(Content::Records { records, .. }) => records.iter().enumerate().any(|(i, r)| *r == c64_kernal::Record::Torn && (v != 0 || i >= 26)),
            _ => false,
        })
    })
}

#[test]
fn errors_change_nothing() {
    let _alone = alone();
    for (drives, seed) in [(&[8][..], 5), (&[8, 9], 6), (&[8], 7), (&[8, 9, 10], 8), (&[8, 9], 9), (&[8, 9, 10, 11], 10)] {
        let seed = first() + seed;
        new_disks(drives, 664);
        let mut r = Random(seed);
        let mut m = Model::default();
        let mut memory = Memory::<12>::new();
        let mut db = open_db(drives, &mut memory).unwrap();
        let mut errors = 0;
        // The states that a power cut may lead to.
        let mut since = vec![m.clone()];
        for step in 0..3000 {
            // From time to time the disk is gone for some accesses.
            if r.below(4) == 0 {
                let e = [disk::Error::NoDisk, disk::Error::WriteProtected, disk::Error::ReadError][r.below(3)];
                // Sometimes the drive has done what it should, and only its answer gets lost.
                with(|w| (w.fail, w.late) = (Some((r.below(6), r.below(5) + 1, e)), r.below(2) == 0));
            }
            let before = (m.clone(), r.clone());
            let group = r.below(5) == 0;
            let result = if group {
                let mut now = m.clone();
                let result = db.together(|db| {
                    for _ in 0..r.below(4) {
                        change(db, &mut now, &mut r, 3)?;
                    }
                    Ok(())
                });
                m = now;
                result
            } else {
                change(&mut db, &mut m, &mut r, 3)
            };
            if let Err(e) = result {
                // Three changes together can be too much for the memory.
                assert!(matches!(e, Error::Disk(..)) || group && e == Error::TooMuch, "step {step}: {e}");
                errors += 1;
                m = before.0;
            }
            since.push(m.clone());
            if r.below(10) == 0 && db.save().is_ok() {
                since = vec![m.clone()];
            }
            if r.below(20) == 0 {
                // The power goes. Some drives had the time to write what they had, others hadn't.
                with(|w| {
                    w.fail = None;
                    w.drives.values_mut().for_each(|d| if r.below(2) == 0 { d.flush(0) });
                });
                power_on();
                std::mem::forget(db);
                c64_data::power_cut();
                db = open_db(drives, &mut memory).unwrap();
                let found = since.iter().position(|m| equals(&mut db, m));
                m = since[found.unwrap_or_else(|| panic!("seed {seed}, step {step}: none of {} states", since.len()))].clone();
                since = vec![m.clone()];
            }
            if step % 50 == 0 {
                with(|w| w.fail = None);
                assert!(equals(&mut db, &m), "seed {seed}, step {step}");
            }
        }
        with(|w| w.fail = None);
        db.close().unwrap();
        let mut db = open_db(drives, &mut memory).unwrap();
        assert!(equals(&mut db, &m) && errors > 50, "{errors} errors");
        drop(db);
    }
}

#[test]
fn a_full_disk_changes_nothing() {
    let _alone = alone();
    for drives in [&[8][..], &[8, 9], RAM] {
        new_disks(drives, 60);
        let mut r = Random(first());
        let mut m = Model::default();
        let mut memory = Memory::<12>::new();
        let mut db = open_db(drives, &mut memory).unwrap();
        let mut full = 0;
        while full < 60 {
            match change(&mut db, &mut m, &mut r, 10) {
                Ok(()) => {}
                Err(Error::Disk(_, disk::Error::DiskFull)) => full += 1,
                Err(e) => panic!("{e}"),
            }
        }
        assert!(equals(&mut db, &m));
        assert!(drives.iter().all(|d| used(*d) == 60), "every block of every disk is used");
        while let Some((id, _)) = m.big.pop() {
            assert!(db.remove(id).unwrap());
        }
        assert!(db.add(&customer(&mut r)).is_ok() || db.save().is_ok());
        db.close().unwrap();
        assert!(open_db(drives, &mut memory).unwrap().count::<Order>().unwrap() as usize == m.orders.len());
    }
}

/// Any number of records can be reserved: what fits is taken (65,535 overflowed once, and a wish beyond the file's
/// 16,382 blocks failed at once instead of taking what fits).
#[test]
fn reserve_any_number() {
    let _alone = alone();
    for drives in [&[8][..], &[8, 9], RAM] {
        new_disks(drives, 664);
        let mut memory = Memory::<12>::new();
        let mut db = open_db(drives, &mut memory).unwrap();
        for records in [60_000, u16::MAX, u16::MAX] {
            match db.reserve::<Big>(records) {
                Ok(()) | Err(Error::Disk(_, disk::Error::DiskFull)) => {}
                Err(e) => panic!("{records}: {e}"),
            }
        }
        assert!(drives.iter().all(|d| used(*d) > 332), "more than half of each disk is reserved");
        let id = db.add(&Customer { number: 7, ..Default::default() }).unwrap();
        assert!(db.get(id).unwrap().unwrap().number == 7);
        db.close().unwrap();
    }
}

#[test]
fn uses_the_room_well() {
    let _alone = alone();
    new_disks(&[8, 9], 664);
    let mut memory = Memory::<12>::new();
    let mut db = Database::open_on(&[8, 9], "shop", &mut memory).unwrap();
    // In order, as numbers mostly come: the pages of the index get full. 254 bytes have room for 40 entries of 5 bytes, and
    // further up for 31 of 7.
    for number in 0..400 {
        db.add(&Customer { number, ..Default::default() }).unwrap();
    }
    let records = db.count::<Customer>().unwrap() / 5;
    db.close().unwrap();
    with(|w| {
        let used = |d: u8| match &w.drives[&d].files["shop"] {
            Content::Records { records, .. } => records.iter().filter(|r| matches!(r, c64_kernal::Record::Written(b) if b[0] != 0)).count(),
            _ => 0,
        };
        // And the catalogues and the journal.
        assert!(used(8) >= records as usize && used(8) <= records as usize + 2 + 24, "{} pages with records", used(8));
        // Numbers: 11 + 1; names, all the same: ordered by id, so 400 / 10 + 5; the first pages of the others.
        assert!(used(9) < 75, "{} pages with indexes", used(9));
    });
    // Both disks get full, whatever it is that comes.
    new_disks(&[8, 9], 60);
    let mut db = Database::open_on(&[8, 9], "shop", &mut memory).unwrap();
    let mut n = 0;
    while db.add(&Big { key: format!("{n}").as_str().into(), ..Default::default() }).is_ok() {
        n += 1;
    }
    with(|w| assert!([8, 9].iter().all(|d| w.drives[d].used() == 60)));
    // 120 blocks; the catalogues, the journal and the index need the others.
    assert!(db.count::<Big>().unwrap() >= 60, "{} records", db.count::<Big>().unwrap());
}

#[test]
fn a_damaged_catalogue_is_noticed() {
    let _alone = alone();
    let mut results = Vec::new();
    for (which, then_saved) in [(0, false), (1, false), (0, true), (1, true)] {
        new_disks(&[8], 664);
        let mut memory = Memory::<12>::new();
        for n in 0..4 {
            let mut db = Database::open("shop", &mut memory).unwrap();
            db.add(&Customer { number: n, ..Default::default() }).unwrap();
            db.close().unwrap();
        }
        if then_saved {
            // Now the journal belongs to the newer catalogue.
            let mut db = Database::open("shop", &mut memory).unwrap();
            let first = db.all(Customer::number).next(&mut db).unwrap().unwrap().0;
            db.remove(first).unwrap();
            db.save().unwrap();
            std::mem::forget(db);
            c64_data::power_cut();
            power_on();
        }
        // Not by a power cut, but because the disk is old.
        with(|w| {
            let Some(Content::Records { records, .. }) = w.drives.get_mut(&8).unwrap().files.get_mut("shop") else { panic!() };
            records[which] = c64_kernal::Record::Torn;
        });
        results.push(Database::open("shop", &mut memory).and_then(|mut db| db.count::<Customer>()));
    }
    // Never an old state. With the newer one lost, the older one and its journal give the same, if they are still there.
    results.sort_by_key(|r| *r == Err(Error::Disk(8, disk::Error::ReadError)));
    assert!(results == [Ok(4), Ok(4), Ok(3), Err(Error::Disk(8, disk::Error::ReadError))], "{results:?}");
}

#[test]
fn together_or_not_at_all() {
    let _alone = alone();
    new_disks(&[8], 664);
    let mut memory = Memory::<12>::new();
    let mut db = Database::open("shop", &mut memory).unwrap();
    let mut m = Model::default();
    let mut r = Random(1);
    for _ in 0..40 {
        change(&mut db, &mut m, &mut r, 6).unwrap();
    }
    // The program changes its mind.
    let stopped = db.together(|db| {
        for n in 0..5 {
            db.add(&Customer { number: 900 + n, ..Default::default() })?;
        }
        db.remove(m.customers[0].0)?;
        db.save()?;
        Err::<(), _>(Error::Damaged)
    });
    assert!(stopped == Err(Error::Damaged) && equals(&mut db, &m));
    // Too much.
    let mut done = 0;
    let too_much = db.together(|db| {
        for n in 0..500 {
            db.add(&Customer { number: 1000 + n, name: format!("{}", n as u32 * 7919 % 1000).as_str().into(), ..Default::default() })?;
            done += 1;
        }
        Ok(())
    });
    assert!(too_much == Err(Error::TooMuch) && done >= 10, "{done} records fit");
    assert!(equals(&mut db, &m));
    for _ in 0..100 {
        change(&mut db, &mut m, &mut r, 6).unwrap();
    }
    db.close().unwrap();
    assert!(equals(&mut Database::open("shop", &mut memory).unwrap(), &m));
}

#[test]
fn export_and_import() {
    let _alone = alone();
    new_disks(&[8, 9], 664);
    let mut memory = Memory::<12>::new();
    let mut db = Database::open("shop", &mut memory).unwrap();
    let mut m = Model::default();
    let mut r = Random(7);
    while m.customers.len() < 150 {
        change(&mut db, &mut m, &mut r, 10).unwrap();
    }
    m.customers[0].1.name = "the \"King\", of".into();
    db.update(m.customers[0].0, &m.customers[0].1).unwrap();
    // On its own disk, and on another one.
    for (drive, name) in [(8, "a"), (9, "b")] {
        disk::select(drive);
        assert!(db.export(Customer::number, name).unwrap() == 150);
    }
    disk::select(8);
    let text = with(|w| match &w.drives[&8].files["a"] {
        Content::Text(t) => String::from_utf8(t.clone()).unwrap(),
        _ => panic!(),
    });
    assert!(text.starts_with("number,name,town,owes\n") && text.contains("\"the \"\"King\"\", of\",") && text.contains("\"Paris, Texas\",-"), "{text}");
    assert!(db.import::<Customer>("a") == Err(Error::Exists));
    db.close().unwrap();
    for drive in [8, 9] {
        let mut db = Database::open("copy", &mut memory).unwrap();
        disk::select(drive);
        assert_eq!(db.import::<Customer>(if drive == 8 { "a" } else { "b" }), Ok(150));
        disk::select(8);
        let found = listed(&mut db, Customer::number);
        assert!(found.len() == 150 && m.customers.iter().all(|(_, c)| found.iter().any(|(_, f)| f == c)));
        db.close().unwrap();
        with(|w| w.drives.get_mut(&8).unwrap().files.remove("copy"));
    }
    for (line, text) in [(1, "1,Ada,London"), (2, "number,name,town,owes\n1,Ada,London,1.00,\n"), (2, "1,Ada,London,1\nx,Ada,London,1.00"), (1, "1,Ada,London,1.005")] {
        with(|w| w.drives.get_mut(&9).unwrap().files.insert("c".into(), Content::Text(text.into())));
        let mut db = Database::open("copy", &mut memory).unwrap();
        disk::select(9);
        assert!(db.import::<Customer>("c") == Err(Error::BadLine(line)), "{text}");
        disk::select(8);
        db.close().unwrap();
        with(|w| w.drives.get_mut(&8).unwrap().files.remove("copy"));
    }
    // More lines than a u16 counts (empty ones, which add nothing; they overflowed once), then one bad line.
    for (text, want) in [("\n".repeat(70_000), Ok(0)), ("\n".repeat(70_000) + "x,Ada,London,1.00\n", Err(Error::BadLine(u16::MAX)))] {
        with(|w| w.drives.get_mut(&9).unwrap().files.insert("c".into(), Content::Text(text.into())));
        let mut db = Database::open("copy", &mut memory).unwrap();
        disk::select(9);
        assert!(db.import::<Customer>("c") == want);
        disk::select(8);
        db.close().unwrap();
        with(|w| w.drives.get_mut(&8).unwrap().files.remove("copy"));
    }
}

#[test]
fn says_what_is_wrong() {
    let _alone = alone();
    let mut memory = Memory::<12>::new();
    let mut other = Memory::<12>::new();
    let open = |drives: &[u8], memory: &mut Memory<12>| Database::open_on(drives, "shop", memory).map(|_| ());
    new_disks(&[8, 9, 10], 664);
    open(&[8, 9], &mut memory).unwrap();
    assert!(open(&[8], &mut memory) == Err(Error::Drives(2)));
    assert!(open(&[8, 10], &mut memory) == Err(Error::WrongDisk(10)));
    with(|w| assert!(w.drives[&10].files.is_empty(), "nothing is written on a foreign disk"));
    assert!(open(&[10, 9], &mut memory) == Err(Error::WrongDisk(10)));
    with(|w| assert!(w.drives[&10].files.is_empty(), "nothing is written on a foreign disk"));
    assert!(open(&[9, 8], &mut memory).is_err());
    open(&[10, 8], &mut memory).unwrap_err();
    open(&[10], &mut memory).unwrap();
    assert!(open(&[8, 10], &mut memory) == Err(Error::WrongDisk(10)));
    open(&[8, 9], &mut memory).unwrap();
    with(|w| w.drives.get_mut(&10).unwrap().files = BTreeMap::from([("shop".to_string(), Content::Text(vec![1, 2, 3]))]));
    assert!(open(&[10], &mut memory) == Err(Error::NoDatabase));
    with(|w| w.drives.get_mut(&10).unwrap().files = BTreeMap::from([("shop".to_string(), Content::Records { size: 30, records: vec![] })]));
    assert!(open(&[10], &mut memory) == Err(Error::NoDatabase));
    assert!(open(&[11], &mut memory) == Err(Error::Disk(11, disk::Error::NoDrive)));

    mod changed {
        c64_data::table! { pub struct Customer in "customers" { #[unique] pub number: u16, #[index] pub name: c64_data::Text<21>, } }
    }
    let mut db = Database::open_on(&[8, 9], "shop", &mut other).unwrap();
    db.add(&Customer::default()).unwrap();
    assert!(db.count::<changed::Customer>() == Err(Error::OtherFields));
    assert!(db.add(&changed::Customer::default()).err() == Some(Error::OtherFields));
    macro_rules! tables {
        ($($name:literal)*) => { [$({
            c64_data::table! { struct T in $name { #[index] a: u8 } }
            db.add(&T { a: 1 }).err()
        }),*] };
    }
    assert!(tables!("1" "2" "3" "4" "5" "6" "a name with 14" "8") == [None, None, None, None, None, None, None, Some(Error::TooManyTables)]);
    assert!(db.count::<Customer>() == Ok(1));
}

#[test]
fn fields() {
    let _alone = alone();
    use c64_data::{Field, Fixed};
    fn around<F: Field + PartialEq + Clone>(values: &[F], texts: &[&str]) {
        let mut last = vec![0; F::SIZE];
        for (i, (v, text)) in values.iter().zip(texts).enumerate() {
            let mut b = vec![0xAA; F::SIZE];
            v.store(&mut b);
            assert!(i == 0 || b > last, "{text}: the bytes have the same order");
            assert!(F::load(&b) == *v, "{text}");
            let mut shown = String::new();
            v.show(&mut shown).unwrap();
            assert!(shown == *text, "{shown} and {text}");
            assert!(F::parse(text) == Some(v.clone()), "{text}");
            last = b;
        }
    }
    around(&[0u8, 7, 255], &["0", "7", "255"]);
    around(&[0u16, 255, 256, 65535], &["0", "255", "256", "65535"]);
    around(&[0u32, 65536, u32::MAX], &["0", "65536", "4294967295"]);
    around(&[i8::MIN, -1, 0, 1, i8::MAX], &["-128", "-1", "0", "1", "127"]);
    around(&[i16::MIN, -256, -1, 0, 255, 256], &["-32768", "-256", "-1", "0", "255", "256"]);
    around(&[i32::MIN, -1, 0, i32::MAX], &["-2147483648", "-1", "0", "2147483647"]);
    around(&[false, true], &["no", "yes"]);
    around(&[Date::default(), Date::new(1, 2, 3).unwrap(), Date::new(1982, 12, 31).unwrap(), Date::new(1983, 1, 1).unwrap()], &["", "0001-02-03", "1982-12-31", "1983-01-01"]);
    around(&[-250, -5, 0, 5, 100, 123456].map(Money::new), &["-2.50", "-0.05", "0.00", "0.05", "1.00", "1234.56"]);
    around(&[-1, 1, i32::MAX].map(Fixed::<9>::new), &["-0.000000001", "0.000000001", "2.147483647"]);
    assert!(format!("[{:>8}] [{:8}] [{:<8}]", Money::new(i32::MIN), Money::new(150), Money::new(-150)) == "[-21474836.48] [    1.50] [-1.50   ]");
    for wrong in ["", "-", ".", "1.2.3", "1.234", "x", "1 ", "+1", "99999999999", "--1", "21474836.48"] {
        assert!(Money::parse(wrong).is_none(), "{wrong}");
    }
    assert!(Money::parse("12.5") == Some(Money::new(1250)) && Money::parse(".5") == Some(Money::new(50)) && Money::parse("7.") == Some(Money::new(700)));
    for wrong in ["1982-02-29", "1982-13-01", "1982-00-01", "1982-01-00", "0000-01-01", "1982-1", "1982-01-01-01", "today"] {
        assert!(<Date as Field>::parse(wrong).is_none(), "{wrong}");
    }
    assert!(Date::new(2000, 2, 29).is_some() && Date::new(1900, 2, 29).is_none() && Date::new(1982, 11, 31).is_none());
    // A form shows a text as it is; a file has quotation marks around it where it needs them.
    let t = Text::<24>::new("Babbage, \"Charles\" ");
    let (mut shown, mut in_file) = (String::new(), String::new());
    t.show(&mut shown).unwrap();
    t.show_in_file(&mut in_file).unwrap();
    assert!(shown == "Babbage, \"Charles\" " && in_file == "\"Babbage, \"\"Charles\"\" \"", "{shown} {in_file}");
    assert!(Text::<24>::parse(&shown) == Some(t));
    let t = Text::<8>::new("K\u{f6}ln \u{20ac} and more");
    assert!(t == "K?ln ? a" && t.len() == 8 && Text::<3>::default().is_empty());
    assert!(format!("{t:?}|{:>5}|", Text::<5>::new("ab")) == "K?ln ? a|   ab|");
}
