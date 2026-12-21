<!-- c64_data: deutsch -->
<!-- entry: c64_data en:996320e24029db8b -->
Datenbanken auf Diskette: Kunden, ein Lager, Bestellungen, eine Plattensammlung. In ein, zwei Sekunden durchsucht und
sortiert, auf einem bis vier Laufwerken, und sicher, wenn jemand den Stecker zieht.

Sie beschreiben einen Datensatz als `struct`, alles andere wird für Sie erledigt:

```ignore
#![no_std]
#![no_main]
use c64::prelude::*;

c64::main!(start);

data::table! {
    /// Something we sell.
    struct Item in "items" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        pieces: u16,
        price: Money,
    }
}

fn start() {
    if let Err(e) = work() {
        println!("That didn't work: {e}");
    }
}

fn work() -> Result<(), data::Error> {
    let mut memory = data::Memory::<12>::new();
    let mut shop = Database::open("shop", &mut memory)?;

    // Put something into it, the first time.
    if shop.count::<Item>()? == 0 {
        shop.add(&Item { number: 64, name: "Computer".into(), pieces: 3, price: Money::new(59500) })?;
        shop.add(&Item { number: 1541, name: "Disk drive".into(), pieces: 2, price: Money::new(39900) })?;
    }

    // Find one, and change it.
    if let Some((id, mut item)) = shop.find(Item::number, 1541)? {
        item.pieces -= 1;
        shop.update(id, &item)?;
    }

    // All of them, sorted by name.
    let mut list = shop.all(Item::name);
    while let Some((_, item)) = list.next(&mut shop)? {
        println!("{:5} {:20} {:3} {:8}", item.number, item.name, item.pieces, item.price);
    }
    shop.close()
}
```

# Wo Sie was finden {#where-to-find-what}

| Sie wollen | Sehen Sie hier nach |
|---|---|
| einen Datensatz beschreiben | [`table!`], und [`Field`] für die Typen, die seine Felder haben können |
| eine Datenbank öffnen, auf einem Laufwerk oder mehreren, oder auf einer RAM-Disk | [`Database::open`], [`Database::open_on`], [`Database::open_on_ram_disk`] |
| hinzufügen, ändern, entfernen | [`add`](Database::add), [`update`](Database::update), [`remove`](Database::remove) |
| suchen | [`find`](Database::find), [`from`](Database::from), [`equal`](Database::equal) |
| eine sortierte Liste zeigen, vorwärts und rückwärts | [`all`](Database::all), [`List`] |
| Tabellen verbinden: eine Bestellung kennt ihren Kunden | [`Id`] |
| sichergehen, dass es auf der Diskette ist | [`save`](Database::save), [`together`](Database::together) |
| Daten mit einem PC austauschen | [`export`](Database::export), [`import`](Database::import) |
| es schneller machen | [`Memory`], und [wie lange alles dauert](Database#how-long-does-it-take) |
| wissen, was schiefgegangen ist | [`Error`] |
| Datensätze in einem Fenster zeigen, mit Formularen, um sie zu ändern | das Crate `c64-ui`: `Desk::browse` und `Desk::form` |

# So funktioniert es {#how-it-works}

Ein Laufwerk schickt etwa 400 Bytes pro Sekunde, 500 Datensätze durchzusehen würde also Minuten dauern. Ein **Index**
ist wie das Stichwortverzeichnis am Ende eines Buches: sortiert, mit der Seite, auf der Sie etwas finden. Und weil auch
das noch lang ist, hat es selbst wieder einen Index, auf einem einzigen Block der Diskette. Der C64 liest also diesen
einen Block, dann den richtigen Block des Index, dann den Datensatz: drei Blöcke von Hunderten. Was er gelesen hat,
bleibt im [`Memory`], und meist müssen nur die letzten ein oder zwei von der Diskette kommen.

Änderungen kommen zuerst in ein **Journal**: eine Liste dessen, was wo geändert werden soll. Erst wenn das sicher auf
der Diskette steht, werden die Blöcke selbst geändert. Fällt mittendrin der Strom aus, weiß das Journal beim nächsten
Öffnen der Datenbank, wie die Arbeit zu Ende zu bringen ist.

# Gut zu wissen {#good-to-know}

- **Eine Datei auf jeder Diskette**, vom Typ REL, mit allen Tabellen und Indizes darin. Löschen Sie sie nicht mit
  anderen Programmen, und kopieren Sie Ihre Disketten von Zeit zu Zeit: Disketten altern.
- **Die Laufwerke arbeiten nacheinander**, nicht gleichzeitig, denn sie hängen alle an einem Kabel.
- **Wie viel passt hinein?** Eine 1541-Diskette hat 664 Blöcke dafür. Bei Datensätzen von 60 Bytes passen vier in einen
  Block; ein Index auf einen Namen von 20 Zeichen braucht einen Block für 7 bis 10 davon. Das sind mehr als 1.500
  Datensätze mit einem Index auf einer Diskette.
- **Ein Block, der gerade geschrieben wird, wenn der Strom ausfällt, ist verloren**: Das Laufwerk braucht dafür einige
  Hundertstelsekunden. Das Journal und der Katalog sind selbst dann sicher, alle anderen nicht. Das Risiko ist sehr
  klein: nur während das Laufwerk Änderungen an ihren endgültigen Platz bringt.
- **Eine Datenbank zur Zeit**: Wer eine zweite öffnet, während die erste offen ist, bricht das Programm ab. Eine
  Datenbank kann 8 Tabellen haben.
- Solange das Laufwerk arbeitet, ruhen die Interrupts: siehe „Gut zu wissen“ bei [`file`](c64_kernal::file).

<!-- entry: c64_data::Database en:ef0b7d997fc4dbc6 -->
Tabellen auf Diskette, in einer Datei pro Laufwerk. Am [Anfang dieses Moduls](crate) steht ein ganzes Programm.

```ignore
data::table! {
    struct Friend in "friends" {
        #[index] name: Text<20>,
        born: Date,
    }
}

// Makes the database if there is none yet.
let mut memory = data::Memory::<12>::new();
let mut book = Database::open("addresses", &mut memory)?;

book.add(&Friend { name: "Ada".into(), born: Date::new(1815, 12, 10).unwrap() })?;
if let Some((_, friend)) = book.find(Friend::name, "ada")? {
    println!("{} was born on {}", friend.name, friend.born);
}
book.close()?;
# Ok::<(), data::Error>(())
```

# Wann ist es auf der Diskette? {#when-is-it-on-the-disk}

- Nach [`save`](Database::save) oder [`close`](Database::close). Bis dahin sind Änderungen vielleicht nur im Speicher.
- Jede Änderung ist ganz da oder gar nicht, auch wenn jemand mittendrin den Stecker zieht. Für mehrere, die
  zusammengehören, siehe [`together`](Database::together).
- Zwischen zwei `save`s speichert die Datenbank von selbst, wenn ihr Speicher voll wird. Nach einem Stromausfall finden
  Sie also womöglich mehr, als Sie gespeichert haben, nie weniger.

Geht etwas schief (Diskette voll, keine Diskette im Laufwerk), ist alles wie vor dieser einen Änderung. Sie können es
jemanden beheben lassen und es noch einmal versuchen.

# Wie lange dauert es? {#how-long-does-it-take}

Gemessen mit einer 1541, 60 Datensätzen von 63 Bytes mit zwei Indizes und `Memory::<12>`; und dasselbe auf einer
RAM-Disk ([`open_on_ram_disk`](Database::open_on_ram_disk)) in einer REU und in einem GeoRAM:

| Sekunden | 1541 | REU | GeoRAM |
|---|---|---|---|
| eine neue Datenbank anlegen, einmal | 27 | 0,4 | 0,7 |
| sie später öffnen | 3 | 0,04 | 0,06 |
| `find` | 1,5; noch einmal, aus dem Speicher: 0,03 | 0,07 | 0,08 |
| eine Liste, für jeden Datensatz auf dem Bildschirm | 0,9 | 0,04 | 0,05 |
| `add`, im Mittel | anfangs 0,7, etwa 3, wenn der Speicher voll ist | 0,08 bis 0,15 | 0,08 bis 0,17 |
| `save` | 1,5 | 0,02 | 0,03 |
| `close`, nach vielen Änderungen | 17 | 0,16 | 0,23 |

Mit einem Laufwerk sagen Sie den Leuten also, was gerade geschieht: „Die Datenbank wird angelegt, eine halbe Minute
…“. Eine Suche oder eine neue Adresse geht schnell genug, um damit zu arbeiten. Für viele Datensätze auf einmal holen
Sie sich einen Kaffee: 100 dauern etwa fünf Minuten. Auf einer RAM-Disk braucht der 6502 selbst die Zeit: Die Seiten
kommen im Nu.

Es kann nur eine Datenbank zur Zeit offen sein, sonst stoppt das Programm. Eine Datenbank kann 8 Tabellen haben.

Die `Database` selbst belegt keinen Speicher: Alles, was sie braucht, liegt an festen Stellen des Crates und in dem
[`Memory`], das Sie [`open`](Database::open) geben. Die `Database` leiht sich dieses `Memory`, bis sie geschlossen wird.

<!-- entry: c64_data::Database::add en:298bdc025391e59c -->
Fügt einen Datensatz hinzu und gibt seine [`Id`] zurück. Die Tabelle wird angelegt, wenn ihr erster Datensatz kommt.

[`Error::Exists`]: Ein mit `#[unique]` markiertes Feld hat einen Wert, den schon ein anderer Datensatz hat. Dann ist
der Datensatz, wie bei jedem anderen Fehler, nicht da.

Er kommt auf den ersten freien Platz der Tabelle und in jeden ihrer Indizes. Das dauerte mit einer 1541 im Mittel
0,7 Sekunden und etwa 3, sobald das [`Memory`] voll war (siehe [wie lange alles dauert](Database#how-long-does-it-take)).
Auf der Diskette ist er nach dem nächsten [`save`](Database::save).

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
let ada = book.add(&Friend { name: "Ada".into(), town: "London".into() })?;
# book.remove(ada)?;
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::all en:6025cbf2d358443b -->
Alle Datensätze, sortiert nach diesem Feld. Noch wird nichts gelesen: Das tut [`List::next`], einen Datensatz nach dem
anderen.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
let mut list = book.all(Friend::name);
while let Some((_, friend)) = list.next(&mut book)? {
    println!("{:20} {}", friend.name, friend.town);
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::close en:336f2e4150a786c0 -->
Speichert alles und schließt die Dateien. Verschwindet die Variable einfach, geschieht dasselbe, aber Sie erfahren
nichts von Problemen.

Zuerst bringt es alle Änderungen aus dem Journal an ihren endgültigen Platz auf der Diskette: Nach vielen Änderungen
dauerte das mit einer 1541 17 Sekunden. Danach kann eine andere Datenbank geöffnet werden, und das [`Memory`] ist
wieder frei.

```ignore
let mut memory = data::Memory::<12>::new();
let book = Database::open("addresses", &mut memory)?;
book.close()?;
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::count en:be43346146555fa9 -->
Wie viele Datensätze die Tabelle hat; 0 für eine Tabelle, die noch keinen hat. Die Zahl steht im Katalog der
Datenbank, gezählt wird also nichts.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
println!("You have {} friends", book.count::<Friend>()?);
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::equal en:21cafa72e8a8d083 -->
Nur die Datensätze, deren Feld diesen Wert hat: zum Beispiel alle Bestellungen eines Kunden. Die Liste endet nach dem
letzten davon. Noch wird nichts gelesen.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, #[index] town: Text<16>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
let mut list = book.equal(Friend::town, "London");
while let Some((_, friend)) = list.next(&mut book)? {
    println!("{} lives in London", friend.name);
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::export en:3771dc733f264c8d -->
Schreibt alle Datensätze in eine Textdatei auf dem [gewählten](disk::select) Laufwerk, sortiert nach diesem Feld: für
eine Tabellenkalkulation, für ein anderes Programm, oder um sie zu behalten, wenn die Tabelle andere Felder bekommt.

Die erste Zeile enthält die Namen der Felder, dann folgt eine Zeile pro Datensatz, mit Kommas zwischen den Werten:

```text
number,name,town,owes
1,Ada,London,12.50
2,"Babbage, Charles",London,0.00
```

Texte mit einem Komma, einem Anführungszeichen oder einem Leerzeichen an einem ihrer Enden bekommen Anführungszeichen,
und ein Anführungszeichen darin wird verdoppelt, wie Tabellenkalkulationen es erwarten. [`Date`](crate::Date) wird als
`1982-08-01` geschrieben, `bool` als `yes` oder `no`, und [`Id`] als zwei Zahlen, die außerhalb dieser Datenbank
nichts bedeuten. Gibt die Zahl der geschriebenen Datensätze zurück.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
let lines = book.export(Friend::name, "friends.csv")?;
println!("{lines} friends written");
# Ok::<(), data::Error>(())
```

Die Datei ist eine sequentielle Datei (SEQ), angelegt mit [`File::create`]: Gibt es schon eine mit diesem Namen,
bekommen Sie [`Error::Disk`] mit [`disk::Error::FileExists`]; löschen Sie sie vorher mit [`disk::delete`]. Siehe auch
[`import`](Database::import), den Weg zurück.

<!-- entry: c64_data::Database::find en:caa15c387c151e4a -->
Findet den ersten Datensatz, dessen Feld diesen Wert hat, mit seiner [`Id`]. In Texten sind große und kleine
Buchstaben gleich. `None`: Es gibt keinen.

Für alle, die ihn haben, siehe [`equal`](Database::equal); für „beginnt mit …“ [`from`](Database::from).

Es geht durch den Index von seinem obersten Block hinunter bis zum Eintrag und liest dann den Datensatz („So
funktioniert es“ am [Anfang des Crates](crate)). Das dauerte mit einer 1541 1,5 Sekunden und 0,03, wenn die Blöcke
noch im [`Memory`] waren (siehe [wie lange alles dauert](Database#how-long-does-it-take)).

```ignore
# data::table! { struct Item in "items" { #[unique] number: u16, #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut shop = Database::open("shop", &mut memory)?;
match shop.find(Item::number, 4711)? {
    Some((_, item)) => println!("That is {}", item.name),
    None => println!("We don't have that"),
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::from en:65f68f0d0fd18a68 -->
Alle Datensätze ab diesem Wert, sortiert nach diesem Feld. [`List::previous`] gibt die davor.

Den Wert muss es nicht geben: Die Liste beginnt dort, wo er stünde. Bei einem Text genügt ein Anfang, und große und
kleine Buchstaben sind gleich. Noch wird nichts gelesen.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
// Everybody whose name begins with M.
let mut list = book.from(Friend::name, "m");
while let Some((_, friend)) = list.next(&mut book)? {
    if !friend.name.starts_with(['m', 'M']) {
        break;
    }
    println!("{}", friend.name);
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::get en:f64e5bc97b32f29b -->
Der Datensatz mit dieser [`Id`]. `None`: Er wurde entfernt.

Die `Id` sagt, wo der Datensatz liegt, deshalb braucht es keinen Index: Es liest den Block des Datensatzes, falls der
nicht schon im [`Memory`] ist.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
# let ada = book.add(&Friend { name: "Ada".into(), town: "London".into() })?;
if let Some(friend) = book.get(ada)? {
    println!("{} lives in {}", friend.name, friend.town);
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::import en:4046e92d569bad26 -->
Fügt die Datensätze aus einer Textdatei auf dem [gewählten](disk::select) Laufwerk hinzu, so wie
[`export`](Database::export) sie schreibt. Eine erste Zeile mit den Namen der Felder wird übersprungen. Gibt die Zahl
der Datensätze zurück.

[`Error::BadLine`]: Diese Zeile hat zu wenige oder zu viele Werte, oder einen, der nicht passt, oder sie hat 255
Zeichen oder mehr. [`Error::Exists`]: Ein mit `#[unique]` markiertes Feld hat einen Wert, den schon ein anderer Datensatz hat. Die Zeilen davor sind dann in
der Tabelle. Leere Zeilen werden übersprungen. Jeder Wert wird mit [`Field::parse`] seines Typs gelesen: eine Zahl wie
`12.50`, ein Tag wie `1982-08-01`, `yes` oder `no`.

Jeder Datensatz wird wie mit [`add`](Database::add) hinzugefügt, es dauert also genauso lange: für 100 etwa fünf
Minuten mit einer 1541.

Liegt die Textdatei auf einer der eigenen Disketten der Datenbank, wird sie zweimal gelesen: Eine 1541 kann die
Datenbank nicht vergrößern, während eine andere Datei offen ist, deshalb werden zuerst die Zeilen gezählt.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
match book.import::<Friend>("friends.csv") {
    Ok(n) => println!("{n} new friends"),
    Err(data::Error::BadLine(n)) => println!("Please look at line {n}"),
    Err(e) => println!("{e}"),
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::open en:652f9d03a92cd309 -->
Öffnet eine Datenbank auf dem [gewählten](disk::select) Laufwerk oder legt eine neue an. `name`: 1 bis 16 Zeichen; das
Inhaltsverzeichnis der Diskette zeigt sie als REL-Datei.

Die Datenbank muss die erste Datei sein, die Sie in diesem Laufwerk öffnen: Eine 1541 hat zu wenig eigenen Speicher für
irgendetwas anderes davor. Eine normale [`File`] passt daneben.

```ignore
let mut memory = data::Memory::<12>::new();
match Database::open("shop", &mut memory) {
    Ok(mut shop) => println!("{:?}", shop.save()),
    Err(e) => println!("It can't be opened: {e}"),
}
```

**Wie lange es dauert:** Eine neue Datenbank anzulegen dauerte mit einer 1541 27 Sekunden, sie später zu öffnen 3
(siehe [wie lange alles dauert](Database#how-long-does-it-take)). Ist bei ihrer letzten Benutzung der Strom
ausgefallen, bringt das Öffnen zuerst die Änderungen zu Ende, die im Journal stehen.

Fehler: [`Error::NoDatabase`], wenn eine Datei mit diesem Namen etwas anderes ist; [`Error::Disk`] mit dem, was das
Laufwerk meldet; [`Error::Damaged`], wenn die Datei sich selbst widerspricht.

Bricht ab, wenn eine andere `Database` offen ist: Schließen Sie sie zuerst, mit [`close`](Database::close) oder indem
Sie ihre Variable verschwinden lassen.

Siehe auch [`open_on`](Database::open_on) für mehrere Laufwerke, und [`Memory`] dafür, wie viel Speicher Sie ihr geben.

<!-- entry: c64_data::Database::open_on en:1e19aaeb209ce94e -->
Öffnet eine Datenbank, die über die Disketten in bis zu vier Laufwerken verteilt ist, oder legt eine neue an.

Zwei Laufwerke haben doppelt so viel Platz. Die Indizes kommen auf das letzte, die Datensätze abwechselnd auf die
anderen; ist eine Diskette voll, nehmen die anderen, was übrig ist. Viel schneller als ein Laufwerk ist das nicht: Der
C64 kann immer nur mit einem reden, und die Bytes auf dem Kabel brauchen länger als die Wege der Schreib-Lese-Köpfe.

Die Disketten gehören von da an zusammen. Fehlt eine oder liegt sie im falschen Laufwerk, bekommen Sie
[`Error::WrongDisk`]. [`Error::Drives`]: Die Datenbank wurde mit einer anderen Zahl von Laufwerken angelegt.

```ignore
// Records in drives 8 and 9, indexes in drive 10.
let mut memory = data::Memory::<12>::new();
let mut shop = Database::open_on(&[8, 9, 10], "shop", &mut memory)?;
# shop.close()?;
# Ok::<(), data::Error>(())
```

Danach ist wieder das Laufwerk [gewählt](disk::select), das vorher gewählt war.

Bricht ab, wenn `drives` keines oder mehr als vier enthält, oder wenn eine andere `Database` offen ist.

<!-- entry: c64_data::Database::open_on_ram_disk en:072183ab08bd1906 -->
Öffnet eine Datenbank auf einer RAM-Disk, in einer REU oder einem GeoRAM, oder legt eine neue an: alles wie bei
[`open`](Database::open), ohne Laufwerk, und 10- bis 100-mal so schnell (siehe
[wie lange alles dauert](Database#how-long-does-it-take)).

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
let mut found = expansion::find().expect("an REU or a GeoRAM");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut memory = data::Memory::<12>::new();
let mut book = Database::open_on_ram_disk(&ram, "addresses", &mut memory)?;
book.add(&Friend { name: "Ada".into() })?;
book.close()?;
# Ok::<(), data::Error>(())
```

Die Datenbank ist dort eine Datei vom Typ SEQ: Seite `n` der Datenbank ist ihr Block `n`, 254 Bytes und zwei, die
zeigen, ob die Seite ganz geschrieben wurde. Hält das Programm an, während es eine schreibt, gilt die Seite als
unlesbar, so wie ein Sektor einer 1541, wenn ihr der Strom ausgeht: Das Journal schützt die Datenbank davor wie auf
einer Diskette. [`Error::Disk`] hat für die RAM-Disk die Nummer 0: [`disk::Error::DiskFull`], wenn sie keinen Platz
mehr hat; [`Error::NoDatabase`] für eine Datei dieses Namens, die keine Datenbank ist.

Kopieren Sie die Datei mit [`RamDisk::copy_to_drive`](c64_expansion::RamDisk::copy_to_drive) auf eine Diskette, um sie
zu behalten: Eine REU vergisst alles, wenn der C64 ausgeschaltet wird.

Bricht ab, wenn eine andere `Database` offen ist.

<!-- entry: c64_data::Database::remove en:3dafb8c717a7de55 -->
Entfernt einen Datensatz und seine Einträge in allen Indizes. Die nächsten, die hinzukommen, bekommen seinen Platz und
vielleicht seine [`Id`]. `false`: Er war nicht mehr da.

Die Datei auf der Diskette wird nicht kleiner: Der Platz wartet auf neue Datensätze.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
if let Some((id, _)) = book.find(Friend::name, "Ada")? {
    book.remove(id)?;
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::reserve en:ebad782e331c23d7 -->
Schafft Platz für so viele weitere Datensätze. Sie brauchen es nicht, aber das Hinzufügen läuft dann ohne die Pausen,
in denen die Datei wächst.

Es vergrößert die Datei auf der Diskette: um die Blöcke für die Datensätze und für ihre Einträge in den Indizes. Hat
die Diskette zu wenig Platz für alle, nimmt es die Hälfte davon, oder ein Viertel, und so weiter, so viel eben passt.
`Ok` verspricht also nicht Platz für alle Datensätze. Nur wenn nicht einmal ein Block mehr passt, bekommen Sie
[`Error::Disk`] mit [`disk::Error::DiskFull`].

Wie groß `records` auch ist, es reserviert so viel, wie die Disketten und die Datei fassen können (eine Datei hat
Platz für 16.382 Blöcke auf jedem Laufwerk).

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
book.reserve::<Friend>(200)?;
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::save en:a4ef5cfc3cd3ec55 -->
Schreibt alle Änderungen auf die Diskette. Danach kann sie nicht einmal ein Stromausfall mehr wegnehmen.

Es schreibt nur ein Journal, meist einen einzigen Block. Die Änderungen kommen später an ihren endgültigen Platz, alle
zusammen: Das macht manche Änderungen langsamer, und [`close`](Database::close). Ein `save` dauerte mit einer 1541
1,5 Sekunden. Rufen Sie es auf, wenn ein Stück Arbeit getan ist: nach einem Formular, nicht nach jedem Feld.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
book.add(&Friend { name: "Grace".into() })?;
book.save()?;
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Database::together en:b0e0807356273d49 -->
Macht aus mehreren Änderungen eine: Alle geschehen, oder keine. Gibt die Funktion einen Fehler zurück, oder fällt der
Strom vor dem nächsten [`save`](Database::save) aus, ist alles wie vorher.

```ignore
# data::table! { struct Item in "items" { #[unique] number: u16, pieces: u16, } }
# data::table! { struct Order in "orders" { #[index] item: Id<Item>, pieces: u16, } }
# let mut memory = data::Memory::<12>::new();
# let mut shop = Database::open("shop", &mut memory)?;
if let Some((id, mut item)) = shop.find(Item::number, 4711)? {
    // Never an order without its pieces taken from the stock.
    item.pieces -= 1;
    shop.together(|shop| {
        shop.update(id, &item)?;
        shop.add(&Order { item: id, pieces: 1 })
    })?;
    shop.save()?;
}
# Ok::<(), data::Error>(())
```

Es ist Platz für etwa zehn Datensätze von 60 Bytes. Ist es zu viel, bekommen Sie [`Error::TooMuch`], und nichts hat
sich geändert. `save` innerhalb der Funktion tut nichts, und `together` darin ist dasselbe, wie die Funktion
aufzurufen.

Es speichert zuerst, was davor kam, und kann deshalb so lange dauern wie ein [`save`](Database::save).

<!-- entry: c64_data::Database::update en:a668d522ac3ab294 -->
Schreibt einen Datensatz noch einmal, nachdem Sie ihn geändert haben. Indizes werden nur angefasst, wenn sich ihr Feld
geändert hat. `false`: Es gibt keinen Datensatz mit dieser [`Id`] mehr.

[`Error::Exists`]: Ein mit `#[unique]` markiertes Feld hat jetzt einen Wert, den ein anderer Datensatz hat; der
Datensatz bleibt, wie er war. Die `Id` bleibt dieselbe.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
if let Some((id, mut friend)) = book.find(Friend::name, "Ada")? {
    friend.town = "Paris".into();
    book.update(id, &friend)?;
    book.save()?;
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Date en:b64dfe7e332324b8 -->
Ein Tag: Jahr, Monat, Tag. `Date::default()` ist „kein Datum“ und zeigt nichts an.

```ignore
use c64::data::Date;
let birthday = Date::new(1982, 8, 1).unwrap();
println!("The C64 was born on {birthday}"); // 1982-08-01
assert!(birthday < Date::new(1985, 1, 1).unwrap());
```

Datumswerte lassen sich vergleichen und sortieren wie Tage: Der frühere ist kleiner, und „kein Datum“ kommt vor allen
anderen. In einem Datensatz belegt ein Datum 4 Bytes. Es wird als `1982-08-01` ausgegeben, exportiert und in ein
Formular getippt, und so sortiert es auch als Text richtig.

Der C64 hat keine Uhr, die den Tag kennt; Ihr Programm fragt also danach oder liest ihn aus einer Datei.

Siehe auch [`Date::new`].

<!-- entry: c64_data::Date::day en:cf8f7588b2db06f1 -->
Der Tag im Monat, 1 bis 31; 0, wenn es kein Datum ist.

```ignore
let day = data::Date::new(1982, 8, 1).unwrap();
assert_eq!(day.day(), 1);
```

<!-- entry: c64_data::Date::month en:dec149cfa7d8e015 -->
Der Monat, 1 bis 12; 0, wenn es kein Datum ist.

```ignore
let day = data::Date::new(1982, 8, 1).unwrap();
assert_eq!(day.month(), 8);
```

<!-- entry: c64_data::Date::new en:e6b326159f896402 -->
Der Tag mit diesem Jahr (1 bis 9999), Monat (1 bis 12) und Tag im Monat. `None`: Diesen Tag gibt es nicht, zum
Beispiel den 31. April oder den 29. Februar in einem Jahr, das kein Schaltjahr ist.

```ignore
use c64::data::Date;
assert!(Date::new(1984, 2, 29).is_some()); // a leap year
assert!(Date::new(1985, 2, 29).is_none());
```

<!-- entry: c64_data::Date::year en:d828b2a5b96528e7 -->
Das Jahr, 1 bis 9999; 0, wenn es kein Datum ist (`Date::default()`).

```ignore
let day = data::Date::new(1982, 8, 1).unwrap();
assert_eq!(day.year(), 1982);
```

<!-- entry: c64_data::Error en:b863d1e8aaa779f1 -->
Warum etwas mit einer [`Database`](crate::Database) nicht geklappt hat.

Geben Sie den Fehler mit `{}` aus: Der Text sagt, was falsch ist, und wo möglich, was zu tun ist.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut shop = Database::open("shop", &mut memory)?;
use c64::data::Error;
match shop.save() {
    Ok(()) => println!("Saved."),
    // What people can change, with the number of the drive:
    Err(Error::Disk(drive, disk::Error::WriteProtected)) => println!("Drive {drive}: please take the sticker off"),
    Err(Error::Disk(drive, e)) => println!("Drive {drive}: {e}"),
    Err(Error::WrongDisk(drive)) => println!("That is another disk in drive {drive}"),
    Err(Error::Exists) => println!("There is one with this number already"),
    Err(Error::BadLine(line)) => println!("Line {line} of the list can't be read"),
    // Mistakes in the program:
    Err(Error::OtherFields | Error::TooManyTables | Error::Drives(_) | Error::TooMuch) => println!("That can't work"),
    // Not our file, or it is destroyed:
    Err(Error::NoDatabase | Error::Damaged) => println!("This disk isn't right"),
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Error::BadLine en:83769cb8e56c1496 -->
[`import`](crate::Database::import): Diese Zeile der Textdatei passt nicht zur Tabelle. Die erste Zeile ist 1; eine
Zeile nach 65.535 wird als 65.535 gemeldet.

<!-- entry: c64_data::Error::Damaged en:0ac1a36d560cf29e -->
Was auf der Diskette steht, widerspricht sich selbst: eine Diskette, die schlecht geworden ist, oder eine Datei, die
ein anderes Programm verändert hat. Nehmen Sie Ihre Kopie der Diskette.

<!-- entry: c64_data::Error::Disk en:33b276a781ceabb6 -->
Etwas mit einer Diskette: die Nummer des Laufwerks und was es meldet, zum Beispiel [`disk::Error::DiskFull`] oder
[`disk::Error::WriteProtected`]. Meist können die Leute es beheben (eine Diskette einlegen, den
Schreibschutz-Aufkleber abziehen) und es noch einmal versuchen: Die Datenbank ist so, wie sie vor der Änderung war, die
nicht geklappt hat.

<!-- entry: c64_data::Error::Drives en:655b2d8007d023af -->
Die Datenbank wurde mit dieser Zahl von Laufwerken angelegt und mit einer anderen geöffnet. Öffnen Sie sie mit ebenso
vielen.

<!-- entry: c64_data::Error::Exists en:b99b2ddc9ff16ac1 -->
Ein mit `#[unique]` markiertes Feld: Es gibt schon einen Datensatz mit diesem Wert. Nichts wurde geändert.

<!-- entry: c64_data::Error::NoDatabase en:0fe34dd0000b2992 -->
Es gibt eine Datei mit diesem Namen, aber sie ist keine Datenbank: die Datei eines anderen Programms.

<!-- entry: c64_data::Error::OtherFields en:9eeeb48af6513744 -->
Die Tabelle auf der Diskette wurde mit anderen Feldern angelegt: Das `struct` hat sich seitdem geändert. Siehe „Wenn
Sie es später ändern“ bei [`table!`](crate::table).

<!-- entry: c64_data::Error::TooManyTables en:8559f2e8cdce333d -->
Eine Datenbank kann 8 Tabellen haben, und dies wäre die neunte.

<!-- entry: c64_data::Error::TooMuch en:5f5e8f5e7cc9e5a7 -->
Mehr Änderungen, als in das [`Memory`](crate::Memory) oder das Journal passen, bevor sie gespeichert werden können: in
[`together`](crate::Database::together) oder mit einem kleinen `Memory`. Nehmen Sie ein größeres `Memory`, oder machen
Sie weniger Änderungen auf einmal. Nichts wurde geändert.

<!-- entry: c64_data::Error::WrongDisk en:443a5c01016179a3 -->
Die Diskette in diesem Laufwerk gehört nicht zu den anderen der Datenbank: Entweder fehlt sie, oder es ist eine Diskette einer
anderen Datenbank. Nur bei einer Datenbank auf mehreren Laufwerken ([`Database::open_on`](crate::Database::open_on)).

<!-- entry: c64_data::Field en:8f3e66907b89823e -->
Typen, die die Felder einer [`table!`](crate::table) haben können.

Es gibt schon: `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `bool`, [`Text`], [`Date`], [`Money`] und andere
[`Fixed`]-Zahlen, und [`Id`] für einen Verweis auf einen anderen Datensatz. Diesen Trait brauchen Sie nur für einen
eigenen Typ.

**Wie ein Feld gespeichert wird:** Auf der Diskette ist ein Datensatz eine Reihe von Bytes, und jedes Feld hat darin
seinen Platz, [`SIZE`] Bytes lang. [`store`] schreibt diese Bytes, [`load`] liest sie zurück. Ein Index vergleicht sie
Byte für Byte, vom ersten an, wie Wörter in einem Wörterbuch: Größere Bytes sollten also „kommt später“ bedeuten, dann
hat eine nach diesem Feld sortierte Liste die richtige Reihenfolge. Deshalb stehen die Zahlen hier mit dem
höherwertigen Byte zuerst.

[`show`] und [`parse`] machen aus dem Wert Text und wieder zurück: für [`export`](crate::Database::export) und
[`import`](crate::Database::import), und für die Formulare und Listen von `c64-ui`, die Werte damit zeigen und lesen.

[`SIZE`]: Field::SIZE
[`store`]: Field::store
[`load`]: Field::load
[`show`]: Field::show
[`parse`]: Field::parse

```ignore
use core::fmt::{self, Write};
use c64::data::Field;

#[derive(Clone, Debug, Default, PartialEq)]
enum State { #[default] Ordered, Delivered, Paid }

impl Field for State {
    const SIZE: usize = 1;
    type Key<'a> = State;
    fn store(&self, to: &mut [u8]) {
        to[0] = self.clone() as u8;
    }
    fn load(from: &[u8]) -> State {
        match from[0] { 0 => State::Ordered, 1 => State::Delivered, _ => State::Paid }
    }
    fn store_key(key: State, to: &mut [u8]) {
        key.store(to);
    }
    // These two are for `export` and `import`.
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{}", self.clone() as u8)
    }
    fn parse(text: &str) -> Option<State> {
        Some(State::load(&[text.parse().ok()?]))
    }
}

data::table! {
    struct Order in "orders" {
        #[index] state: State,
        amount: u16,
    }
}
```

<!-- entry: c64_data::Field::Key en:c58573083ce9747a -->
Was Sie [`find`](crate::Database::find), [`from`](crate::Database::from) und [`equal`](crate::Database::equal) geben,
um nach diesem Feld zu suchen: meist den Typ selbst, bei [`Text`] ein `&str`, damit Sie nach `"Ada"` suchen können,
ohne erst einen `Text` zu machen.

<!-- entry: c64_data::Field::SIZE en:ece6411e6984bebb -->
Die Bytes, die es in einem Datensatz braucht. Ein ganzer Datensatz kann bis zu 240 Bytes haben, und ein Feld mit
`#[index]` oder `#[unique]` bis zu 40: [`table!`](crate::table) prüft beides beim Kompilieren.

```ignore
use c64::data::Field;
println!("{} bytes for a name", Text::<20>::SIZE); // 20
println!("{} for a price", Money::SIZE); // 4
```

<!-- entry: c64_data::Field::load en:6c545ecd5aeaa2c4 -->
Macht aus den Bytes wieder den Wert: der Weg zurück von [`store`](Field::store). `from` hat die Länge
[`SIZE`](Field::SIZE).

```ignore
use c64::data::Field;
assert!(u16::load(&[0x06, 0x05]) == 1541);
```

<!-- entry: c64_data::Field::parse en:63447d09825b08d2 -->
Liest einen Wert aus einem Text: für [`import`](crate::Database::import) und für das, was jemand in ein Feld eines
`c64-ui`-Formulars tippt. `None`: Er lässt sich nicht lesen; `import` meldet dann
[`Error::BadLine`](crate::Error::BadLine), und ein Formular fragt noch einmal.

```ignore
use c64::data::Field;
assert!(Money::parse("595.00") == Some(Money::new(59500)));
assert!(Money::parse("cheap").is_none());
```

<!-- entry: c64_data::Field::show en:7f5284279f05f0a6 -->
Schreibt den Wert als Text: für die Formulare und Listen von `c64-ui` und für [`export`](crate::Database::export), das
einen [`Text`] in Anführungszeichen setzt, wo eine Datei sie braucht. Was [`parse`](Field::parse) liest, sollte das
sein, was dies schreibt.

```ignore
use c64::data::Field;
Money::new(59500).show(&mut screen::Screen).ok(); // 595.00
```

<!-- entry: c64_data::Field::store en:18d9ca7af84736b7 -->
Schreibt die Bytes; `to` hat die Länge [`SIZE`](Field::SIZE). Größere Bytes, vom ersten an verglichen, müssen einen
Wert bedeuten, der in einer sortierten Liste später kommt.

```ignore
use c64::data::Field;
let mut b = [0; 2];
1541u16.store(&mut b);
assert!(b == [0x06, 0x05]); // the high byte first, so that greater numbers come later
```

<!-- entry: c64_data::Field::store_key en:6385ce63a1c6653e -->
Dieselben Bytes wie [`store`](Field::store), aus einem [`Key`](Field::Key): das, womit eine Suche den Index vergleicht.
Bei den meisten Typen ruft es `key.store(to)` auf.

```ignore
use c64::data::Field;
let mut b = [0; 4];
// The key of a `Text` is a `&str`.
Text::<4>::store_key("Ada", &mut b);
assert!(b == *b"Ada\0");
```

<!-- entry: c64_data::Fixed en:94168ebc86589d60 -->
Eine Zahl mit `D` Nachkommastellen, für Beträge, Gewichte und Preise: exakt, und viel schneller als Gleitkommazahlen.
Mit zwei Stellen heißt sie [`Money`].

```ignore
use c64::data::Fixed;
let weight = Fixed::<3>::new(1250); // 1.250
let both = weight + Fixed::new(500);
println!("{both} kg"); // 1.750 kg
```

**So funktioniert es:** Eine `Fixed`-Zahl hält alle Ziffern als eine ganze Zahl, ein `i32`: `1.250` ist 1250. Addieren und
Subtrahieren sind also die von ganzen Zahlen, und erst die Ausgabe setzt den Dezimalpunkt. Der Bereich ist der eines
`i32`, -2.147.483.648 bis 2.147.483.647, gezählt in Einheiten der letzten Stelle (Cent bei `Money`): für `Money` etwa 21 Millionen in beide
Richtungen. In einem Datensatz belegt sie 4 Bytes.

Man kann sie addieren, subtrahieren, negieren und mit einem `i32` multiplizieren (ein Preis mal eine Stückzahl). Für
alles andere rechnen Sie mit [`digits`](Fixed::digits) und machen mit [`new`](Fixed::new) eine neue.

`{}` gibt mindestens eine Ziffer vor dem Punkt aus und alle `D` dahinter (`0.05`); `{:8}` setzt sie rechtsbündig in 8
Stellen, wie bei allen Zahlen.

Bricht ab, wenn ein Ergebnis über den Bereich hinausgeht: Ein Projekt, das `cargo c64 new` angelegt hat, hat Rusts
Prüfungen auf Überlauf eingeschaltet (`overflow-checks = true` in seiner `Cargo.toml`).

<!-- entry: c64_data::Fixed::digits en:83256943d473d985 -->
Die Ziffern ohne den Dezimalpunkt: 1999 für `19.99`. Der Weg zurück von [`new`](Fixed::new): für das, was die
Operatoren nicht können, etwa Teilen.

```ignore
use c64::data::Money;
// Half of it, rounded down.
let price = Money::new(1999);
let half = Money::new(price.digits() / 2); // 9.99
```

<!-- entry: c64_data::Fixed::new en:810c541ef756e709 -->
Macht eine Zahl aus ihren Ziffern ohne den Dezimalpunkt: 1999 ist `19.99`. Es ist eine `const fn`, Preise können also
Konstanten sein.

```ignore
use c64::data::Money;
let debt = Money::new(-250); // -2.50
const SHIPPING: Money = Money::new(495); // 4.95
```

Für einen Text, den jemand getippt hat, siehe [`parse`](Fixed::parse). Mit `D` gleich 0 oder über 9 kompiliert das
Programm nicht.

<!-- entry: c64_data::Fixed::parse en:9b2059dedc6630b6 -->
Liest eine Zahl, die jemand getippt hat: `12.34`, `12.3`, `12`, `-0.5`. `None`: Es ist keine, sie hat zu viele
Nachkommastellen, oder sie ist zu groß.

Fehlende Nachkommastellen zählen als Nullen, `"12.3"` ist also `12.30`. Ein Formular von `c64-ui` liest ein Feld dieses
Typs damit, und [`import`](crate::Database::import) einen Wert aus einer Textdatei.

```ignore
use c64::data::Money;
assert!(Money::parse("12.5") == Some(Money::new(1250)));
assert!(Money::parse("12.345").is_none() && Money::parse("much").is_none());
```

<!-- entry: c64_data::Id en:309a33573755f747 -->
Sagt, welcher Datensatz einer Tabelle es ist. Sie bekommen eine von [`add`](crate::Database::add) und
[`find`](crate::Database::find), und mit ihr gehen [`get`](crate::Database::get), [`update`](crate::Database::update)
und [`remove`](crate::Database::remove) direkt zum Datensatz.

Eine `Id` kann ein Feld in einer anderen Tabelle sein: So kennt eine Bestellung ihren Kunden. `Id::default()` gehört zu
keinem Datensatz.

```ignore
data::table! {
    struct Customer in "customers" { #[index] name: Text<20>, }
}
data::table! {
    struct Order in "orders" {
        #[index] customer: Id<Customer>,
        amount: u16,
    }
}

fn order(shop: &mut Database, name: &str, amount: u16) -> Result<(), data::Error> {
    if let Some((customer, _)) = shop.find(Customer::name, name)? {
        shop.add(&Order { customer, amount })?;
    }
    shop.save()
}
```

Eine `Id` bleibt dieselbe, solange der Datensatz da ist. Nach `remove` kann ein neuer Datensatz sie bekommen: Behalten Sie
also nicht die `Id` von etwas, das Sie entfernt haben.

**So funktioniert es:** Eine `Id` ist der Platz des Datensatzes: die Nummer seines Blocks in der Datei der Datenbank
und sein Platz in diesem Block. Deshalb geht [`get`](crate::Database::get) direkt zu diesem Block, ohne Index. In einem
Datensatz belegt sie 3 Bytes. `{:?}` gibt die beiden Zahlen aus, als `27/3`, damit Sie sie ansehen können, während Sie
einen Fehler suchen. Der Typ `T` sagt, zu welcher Tabelle sie gehört; eine `Id<Customer>` lässt sich also keiner
Funktion geben, die eine `Id<Order>` will.

In einer Textdatei von [`export`](crate::Database::export) bedeutet eine `Id` außerhalb dieser Datenbank nichts: Geben
Sie den Datensätzen eine eigene Nummer oder einen eigenen Namen, wenn sie die Datenbank verlassen.

<!-- entry: c64_data::Index en:0d38470dbb1477ac -->
Ein Index der Tabelle `T`, für ein Feld vom Typ `F`: die Konstanten mit dem Namen eines Feldes, die
[`table!`](crate::table) anlegt, `Item::name` für ein Feld `name` mit `#[index]` oder `#[unique]`.

Er ist nur eine kleine Zahl, die sagt, welcher der Indizes der Tabelle gemeint ist; der Index selbst liegt auf der
Diskette. Geben Sie ihn [`find`](crate::Database::find), [`all`](crate::Database::all),
[`from`](crate::Database::from), [`equal`](crate::Database::equal) und [`export`](crate::Database::export). Mit
seinen beiden Typen prüft der Compiler, dass der Index zu der Tabelle gehört, die Sie meinen, und dass ein Schlüssel
den Typ des Feldes hat. Er lässt sich kopieren.

```ignore
data::table! {
    struct Friend in "friends" {
        #[index] name: Text<20>,
        #[index] born: Date,
    }
}

fn print_by_age(shop: &mut Database) -> Result<(), data::Error> {
    // `Friend::born` is an `Index<Friend, Date>`.
    let mut list = shop.all(Friend::born);
    while let Some((_, friend)) = list.next(shop)? {
        println!("{} {}", friend.born, friend.name);
    }
    Ok(())
}
```

<!-- entry: c64_data::List en:f66f3aaadf3b2c75 -->
Ein Platz in einer sortierten Tabelle, um von dort weiterzugehen: das, was Ihnen [`all`](Database::all),
[`from`](Database::from) und [`equal`](Database::equal) geben.

Eine Liste hält die Datenbank nicht fest. Mitten in einer Liste können Sie also etwas anderes suchen und Datensätze ändern
oder entfernen.

**So funktioniert es:** Eine Liste merkt sich nur ihren Platz im Index, den letzten Eintrag, den sie geliefert hat, in
45 Bytes. Jeder Schritt sucht den Eintrag hinter (oder vor) diesem und liest seinen Datensatz: So findet sie ihren Weg
auch, wenn inzwischen Datensätze hinzugekommen oder entfernt worden sind. Eine Kopie ([`Clone`]) geht vom selben Platz
aus weiter.

```ignore
# data::table! { struct Item in "items" { #[unique] number: u16, pieces: u16, } }
# let mut memory = data::Memory::<12>::new();
# let mut shop = Database::open("shop", &mut memory)?;
// Away with everything that is sold out.
let mut list = shop.all(Item::number);
while let Some((id, item)) = list.next(&mut shop)? {
    if item.pieces == 0 {
        shop.remove(id)?;
    }
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::List::next en:d7394d896c18b280 -->
Der nächste Datensatz, mit seiner [`Id`]. `None`: Das war der letzte. [`previous`](List::previous) geht dann zu ihm
zurück.

Einen Datensatz, dessen Blöcke nicht im [`Memory`] sind, liest eine 1541 in etwa einer Sekunde (0,9 Sekunden pro
Datensatz in der Messung bei [wie lange alles dauert](Database#how-long-does-it-take)). Geben Sie ihr dieselbe
`Database`, die die Liste gemacht hat.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
let mut list = book.all(Friend::name);
if let Some((_, friend)) = list.next(&mut book)? {
    println!("The first one is {}", friend.name);
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::List::previous en:75419726790dbde8 -->
Der Datensatz vor dem, den Sie zuletzt bekommen haben, mit seiner [`Id`]. `None`: Das war der erste.
[`next`](List::next) gibt ihn dann noch einmal. Bei einer Liste von [`from`](Database::from) gibt das erste
`previous` den letzten Datensatz vor dem Wert.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
# let mut memory = data::Memory::<12>::new();
# let mut book = Database::open("addresses", &mut memory)?;
// Who comes before M in the alphabet?
let mut list = book.from(Friend::name, "m");
if let Some((_, friend)) = list.previous(&mut book)? {
    println!("{}", friend.name);
}
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Memory en:f0ca4e817152aca9 -->
Der Platz im Speicher für eine [`Database`](crate::Database): `N` Blöcke der Diskette, je 256 Bytes.

Was darin steht, muss nicht noch einmal von der Diskette gelesen werden. Mehr davon macht eine Datenbank also
schneller; ein Zugriff auf die Diskette dauert etwa eine Sekunde. **12 ist ein guter Anfang**, 3 KB: Das genügt, um in
jeder Tabelle hinzuzufügen und zu entfernen. Ändern Sie drei oder vier Felder mit Index auf einmal, nehmen Sie 16. Mit
weniger kann das mit [`Error::TooMuch`] scheitern.

Es kostet `N` × 256 Bytes Ihres Speichers, und sonst nichts: Die [`Database`](crate::Database) leiht es sich, solange
sie offen ist, und nach [`close`](crate::Database::close) können Sie es wieder benutzen. Ein Programm mit dem
Schreibtisch von `c64-ui` kann stattdessen das 1 KB des Textbildschirms nehmen, das dann niemand sieht:
`Desk::text_memory` gibt dort ein `Memory<4>`.

```ignore
let mut memory = data::Memory::<12>::new();
let mut shop = Database::open("shop", &mut memory)?;
shop.close()?;
# Ok::<(), data::Error>(())
```

<!-- entry: c64_data::Memory::new en:a5d860b9bc38b9c7 -->
Leerer Platz, für 4 bis 64 Blöcke. Es ist eine `const fn`; `Memory::default()` tut dasselbe.

```ignore
// For a program with much free memory: 8 KB.
let memory = data::Memory::<32>::new();
```

Mit `N` unter 4 oder über 64 kompiliert das Programm nicht.

<!-- entry: c64_data::Money en:2bec67f21b601899 -->
Ein Geldbetrag: zwei Nachkommastellen, von -21.474.836,48 bis 21.474.836,47.

Der C64 rechnet ihn in ganzen Cent, also wird nichts gerundet: 0,10 + 0,20 ist 0,30, was für Gleitkommazahlen nicht
stimmt.

```ignore
use c64::data::Money;
let price = Money::new(1999); // 19.99
println!("Three of them: {}", price * 3); // 59.97
```

`Money` ist eine [`Fixed`]-Zahl mit 2 Stellen: Alles, was dort steht, gilt auch dafür, auch wann das Programm abbricht.

<!-- entry: c64_data::Table en:ece5c4a8f00b3320 -->
Was [`table!`](crate::table) aus einem `struct` macht: wie seine Felder zu den Bytes eines Datensatzes werden und
zurück, und sein Name auf der Diskette. Das Makro schreibt das alles; implementieren Sie es nicht selbst. Den Namen
brauchen Sie nur für Funktionen, die mit jeder Tabelle arbeiten:

```ignore
use c64::data::Table;

fn print_count<T: Table>(shop: &mut Database, what: &str) -> Result<(), data::Error> {
    println!("{} {what}", shop.count::<T>()?);
    Ok(())
}
```

<!-- entry: c64_data::Text en:6343febae069e503 -->
Ein Text mit bis zu `N` Zeichen, direkt an Ort und Stelle gespeichert: für Namen, Orte, Beschreibungen.

Er verhält sich wie ein `&str`: Geben Sie ihn aus, vergleichen Sie ihn, nutzen Sie alle Methoden von `str`.

```ignore
use c64::data::Text;
let town: Text<16> = "London".into();
println!("{town} has {} letters", town.len());
assert!(town == "London" && town.starts_with("Lon"));
```

Er belegt genau `N` Bytes, im Speicher und im Datensatz, wie lang der Text auch ist: Ein Text, der kürzer als `N` ist,
hat Nullen dahinter. Wählen Sie `N` also für den längsten Text, den Sie erwarten, und nicht viel mehr: Vier Datensätze
von 60 Bytes teilen sich einen Block der Diskette. `N` kann 1 bis 240 sein.

Was länger ist, wird abgeschnitten, und Zeichen, die ASCII nicht hat, werden zu `?` (ein `?` für jedes Zeichen).

In einem Index zählen große und kleine Buchstaben als gleich: `find(Customer::name, "ada")` findet `Ada`.

Siehe auch [`Text::new`], und [`Field`] für die anderen Typen, die ein Datensatz haben kann.

<!-- entry: c64_data::Text::as_str en:d2234007af162aa2 -->
Der Text ohne die Nullen dahinter, als `&str`, das in den `Text` zeigt: Nichts wird kopiert. Meist brauchen Sie es
nicht, weil sich ein `Text` schon wie ein `&str` verwenden lässt; nehmen Sie es, wo eine Funktion genau ein `&str`
will.

```ignore
use c64::data::Text;
let name = Text::<20>::new("Ada");
screen::print(name.as_str());
```

<!-- entry: c64_data::Text::new en:9ae1e08b1a1658db -->
Macht einen `Text` aus einem Text. `"...".into()` tut dasselbe.

Es kopiert die ersten `N` Zeichen; was länger ist, wird abgeschnitten, und jedes Zeichen, das ASCII nicht hat, wird
zu einem `?`.

```ignore
use c64::data::Text;
let name = Text::<8>::new("Commodore"); // 9 letters
assert!(name == "Commodor");
let town = Text::<8>::new("Zürich");
assert!(town == "Z?rich");
```

Mit `N` gleich 0 oder über 240 kompiliert das Programm nicht.

<!-- entry: c64_data::table! en:0eabce6f57d7be00 -->
Beschreibt, wie die Datensätze einer Tabelle aussehen: ein `struct`, das sich speichern, durchsuchen und sortieren
lässt.

```ignore
data::table! {
    /// Somebody who buys from us.
    pub struct Customer in "customers" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        town: Text<16>,
        owes: Money,
    }
}

let mut ada = Customer { number: 1, name: "Ada".into(), town: "London".into(), owes: Money::new(0) };
ada.owes += Money::new(1250);
println!("{} owes us {}", ada.name, ada.owes);
```

Es sieht aus wie ein `struct`, und es ist eins. Dazu kommt:

- **`in "customers"`**: der Name der Tabelle auf der Diskette, bis zu 14 Zeichen.
- **`#[index]`** vor einem Feld: Die Tabelle lässt sich danach durchsuchen und sortieren. Mindestens ein Feld braucht
  es, und bis zu vier können es haben; jedes kostet etwa eine Sekunde, wenn ein Datensatz hinzukommt. Im Index kann ein
  Feld bis zu 40 Bytes haben.
- **`#[unique]`**: dasselbe, und keine zwei Datensätze können denselben Wert haben. [`add`](crate::Database::add) und
  [`update`](crate::Database::update) geben dann [`Error::Exists`](crate::Error::Exists).
- Für jedes dieser Felder gibt es eine Konstante mit demselben Namen: `Customer::name`. Die geben Sie
  [`find`](crate::Database::find), [`all`](crate::Database::all) und den anderen.
- Das `struct` lässt sich klonen, vergleichen und mit `{:?}` ausgeben, und `Customer::default()` ist ein leeres. Sie
  können also Felder weglassen: `Customer { number: 7, ..Default::default() }`.

Welche Typen ein Feld haben kann: [`Field`]. Ein Datensatz kann bis zu 240 Bytes haben; vier von 60 teilen sich einen
Block der Diskette.

# Beim Kompilieren geprüft {#checked-while-compiling}

Verwendet ein Programm die Tabelle mit einer [`Database`](crate::Database), prüft der Compiler sie und stoppt mit
einer Meldung, die sagt, was falsch ist:

- der Name hinter `in` hat 1 bis 14 Zeichen;
- mindestens ein Feld und höchstens vier haben `#[index]` oder `#[unique]`;
- jedes dieser Felder hat höchstens 40 Bytes;
- der ganze Datensatz hat höchstens 240 Bytes.

# Wenn Sie es später ändern {#when-you-change-it-later}

Dann hat die Tabelle auf der Diskette andere Felder als Ihr Programm, und Sie bekommen
[`Error::OtherFields`](crate::Error::OtherFields) statt Unsinn. Um die Daten zu behalten: Lassen Sie das alte Programm
sie mit [`export`](crate::Database::export) ausgeben und das neue sie mit [`import`](crate::Database::import) in eine
Tabelle mit einem anderen Namen einlesen.
