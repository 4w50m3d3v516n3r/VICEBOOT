<!-- c64_ui: deutsch -->
<!-- entry: c64_ui en:53f032f8de048b60 -->
Ein Schreibtisch für Geschäftsprogramme: Fenster, Menüs, Formulare und Listen, aus Punkten gezeichnet, klar und ruhig.

**Neu beim C64?** Beginnen Sie mit dem Crate `c64`: Dort steht das erste Programm, und alles von hier finden Sie dort
als `ui`.

```ignore
// A desk with menus and a window, and a question before something gets lost.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{Desk, Entry, Menu};

c64::main!(start);

/// What somebody can choose from the menus.
#[derive(Clone, Copy)]
enum Action {
    Fill,
    Delete,
    About,
    End,
}

const MENUS: &[Menu<Action>] = &[
    Menu::new("Stock", &[Entry::new("Delete the last ...", Key::F(1), Action::Delete), Entry::new("Fill it up again", Key::F(3), Action::Fill)]),
    Menu::new("Program", &[Entry::new("About ...", Key::F(5), Action::About), Entry::new("End", Key::F(7), Action::End)]),
];

const ARTICLES: [&str; 6] = ["Floppy disks, box of ten", "Joystick, two buttons", "Datasette 1530", "Printer ribbon MPS 801", "Disk drive 1541-II", "Colour monitor 1702"];

fn start() {
    let mut count = ARTICLES.len();
    let mut desk = Desk::open("Inventory");
    desk.window("Articles");
    loop {
        // An empty text for the rows behind the last article.
        for (i, article) in ARTICLES.into_iter().enumerate() {
            desk.text(i as u8 + 1, 8, if i < count { article } else { "" });
        }
        match desk.choose(MENUS) {
            Action::Delete if count == 0 => desk.message("Delete", "There is nothing left."),
            Action::Delete => {
                if desk.confirm("Delete", "Really delete the last article? Your customers may miss it.", "Delete") {
                    count -= 1;
                }
            }
            Action::Fill => count = ARTICLES.len(),
            Action::About => desk.message("About", "A desk for the C64, written in Rust."),
            Action::End => return,
        }
    }
}
```

# Wo Sie was finden {#where-to-find-what}

| Sie wollen | Sehen Sie hier nach |
|---|---|
| vom Textbildschirm zum Schreibtisch wechseln | [`Desk::open`] |
| ein Fenster mit Textzeilen | [`Desk::window`], [`Desk::text`] |
| Menüs in der Leiste oben | [`Menu`], [`Entry`], [`Desk::choose`] |
| eine Meldung, oder eine Frage, bevor etwas verloren geht | [`Desk::message`], [`Desk::confirm`] |
| Ihre Variablen ausfüllen lassen | [`Desk::form`], mit [`field`], [`checked`] und [`choice`] |
| eine Liste von Datensätzen aus einer Datenbank, mit Menüs | [`Desk::browse`] und seine [`Row`] |
| Speicher für die Datenbank, der nichts kostet | [`Desk::text_memory`] |

# So funktioniert es {#how-it-works}

Der Schreibtisch ist ein Bild aus 320 × 200 Punkten im Bitmap-Modus des VIC, schwarze Punkte auf Weiß, mit Buchstaben
unterschiedlicher Breite, 9 Punktzeilen hoch. Das Bild liegt dort, wo es Ihr Programm keinen Speicher kostet: seine
Punkte bei `$E000`–`$FF3F`, im RAM unter dem ROM des KERNAL, und seine Farben bei `$D000`–`$D3E7`, im RAM unter den
I/O-Chips. Der VIC sieht dort RAM, der Prozessor das ROM und die Chips. Solange ein Menü oder ein Kasten offen ist,
wird das, was er verdeckt, bei `$D400`–`$DFFF` aufbewahrt, 3 KB, und beim Schließen zurückgelegt.

Bedient wird er mit der Tastatur, einem Joystick in Port 2 oder einer 1351-Maus in Port 1. Der Zeiger besteht aus den
Sprites 0 und 1; er erscheint, sobald jemand den Joystick oder die Maus bewegt, und der Feuerknopf oder die linke
Maustaste klickt.

Es gibt keinen eigenen Interrupt: Die Tasten kommen aus dem Interrupt des KERNAL, und der Zeiger bewegt sich nur,
während ein Menü, ein Kasten, ein Formular oder eine Liste auf die Leute wartet.

# Gut zu wissen {#good-to-know}

- **Von allem eins zur Zeit**: ein Schreibtisch, ein Formular, eine Liste, ein offenes Menü. Diese bewahren, was sie
  brauchen, an festen Stellen im Speicher auf: Das macht den Code auf dem 6502 viel kleiner.
- **Der Textbildschirm ist nicht zu sehen**, solange der Schreibtisch offen ist. `println!` schreibt trotzdem hinein;
  [`Desk::text_memory`] gibt ihn stattdessen einer Datenbank.
- **Texte sind ASCII**, und die Schrift hat zusätzlich `£`. Jedes andere Zeichen erscheint als `?`.
- Der Schreibtisch lässt sich nicht zusammen mit einem Bild von `c64-gfx` an dessen üblichem Platz zeigen, auch nicht
  mit einer SID-Musik oder einem Teil Ihres Programms unter dem KERNAL: siehe [`Desk::open`].

<!-- entry: c64_ui::Desk en:d80433987a869a40 -->
Der Schreibtisch: die Menüleiste oben und ein Fenster darauf.

```ignore
let mut desk = ui::Desk::open("Inventory");
desk.window("Articles");
desk.text(0, 8, "Floppy disks, box of ten");
keyboard::wait_key();
```

Sie bekommen ihn von [`Desk::open`], und alles, was auf den Bildschirm zeichnet, ist eine Methode von ihm: So kann
nichts zeichnen, bevor der Schreibtisch da ist. Er hat keine eigenen Daten, und nichts geschieht, wenn er
verschwindet: Das Bild bleibt.

Das Fenster ist immer an derselben Stelle: unter der Leiste, 37 Spalten breit (eine Spalte sind 8 Punkte), mit einer
Titelleiste und einem Schatten. [`window`](Desk::window) zeichnet es leer, und [`text`](Desk::text),
[`form`](Desk::form) und [`browse`](Desk::browse) füllen es. Kästen ([`message`](Desk::message),
[`confirm`](Desk::confirm)) und Menüs liegen eine Weile darüber.

<!-- entry: c64_ui::Desk::browse en:0049629af646409f -->
Zeigt eine Liste von Datensätzen im Fenster und wartet, bis jemand etwas aus den Menüs wählt. Gibt zurück, was zu dem
Eintrag gehört, und die [`Id`] des Datensatzes in der dunklen Zeile (`None`: Die Liste ist leer).

Das Fenster zeigt jeden Datensatz, sobald er gelesen ist: Eine 1541 braucht fast eine Sekunde für jeden. Währenddessen
kann man schon Tasten drücken. Die Cursortasten nach oben und unten bewegen die dunkle Zeile, und geht es darüber
hinaus, rückt die Liste weiter, und ein weiterer Datensatz wird gelesen. Ein Klick wählt eine Zeile. Die Menüs
funktionieren wie bei [`choose`](Desk::choose), aber Cursor nach unten gehört der Liste: Ein Menü öffnet sich mit
RETURN oder `←`, oder sofort mit der Taste des Eintrags.

`show` schreibt in seine [`Row`], was man von einem Datensatz sieht. 14 Zeilen passen hinein.

**So funktioniert es:** Das Bild selbst bewahrt die Zeilen. Im Speicher stehen nur ihre [`Id`]s und zwei Plätze in der
Liste, bei der obersten Zeile und bei der untersten: Weitergehen liest also einen neuen Datensatz, und die Zeilen, die
schon da sind, rücken nach oben oder unten. Es endet, wenn jemand einen Eintrag eines Menüs wählt; dann tun Sie, was er
sagt, und rufen `browse` wieder auf, mit einer neuen Liste, die die Änderungen zeigt.

`Err`: Die Datenbank hatte beim Lesen ein Problem; die Liste hört sofort auf und gibt es zurück.

Bricht ab, wenn eine Aktion der Menüs mehr als etwa 250 Bytes hat; nehmen Sie eine Zahl oder ein `enum`.

```ignore
data::table! {
    struct Item in "items" {
        #[index] name: Text<24>,
        price: Money,
    }
}

#[derive(Clone, Copy)]
enum Action { Change, Delete, End }

const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ui::Entry::new("Change ...", Key::F(1), Action::Change),
    ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ui::Entry::new("End", Key::F(7), Action::End),
])];

fn stock(desk: &mut ui::Desk, shop: &mut Database) -> Result<(), data::Error> {
    loop {
        let list = shop.all(Item::name);
        let (action, item) = desk.browse("Articles", shop, list, MENUS, |item, row| {
            row.text(0, &item.name);
            row.value(220, &item.price);
        })?;
        match (action, item) {
            (Action::Delete, Some(id)) => {
                shop.remove(id)?;
            }
            (Action::End, _) => return Ok(()),
            _ => {}
        }
    }
}
```

<!-- entry: c64_ui::Desk::choose en:8b7339b5e56a6a30 -->
Wartet, bis jemand etwas aus den Menüs wählt, und gibt zurück, was dazugehört.

Ein Menü öffnet sich mit RETURN, Cursor nach unten oder der Taste `←`. Dann gehen die Cursortasten durch das Menü und
zu den anderen Menüs, RETURN wählt, und RUN/STOP schließt es. Oder jemand drückt gleich die Taste eines Eintrags.

Der Zeiger kann das auch, mit einem Joystick in Port 2 oder einer 1351-Maus in Port 1: Er erscheint, sobald jemand ihn
bewegt, und der Feuerknopf oder die linke Maustaste klickt. (Er besteht aus den Sprites 0 und 1.) Ein Klick auf einen
Titel öffnet sein Menü, ein Klick auf einen Eintrag wählt ihn, ein Klick irgendwo sonst schließt das Menü.

Währenddessen laufen nur die Menüs: Ihr Programm geht weiter, wenn etwas gewählt ist. Das offene Menü wird über das
Fenster gezeichnet, und das Fenster sieht wieder aus wie vorher, wenn es sich schließt.

```ignore
#[derive(Clone, Copy)]
enum Action { New, Delete, End }

const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ui::Entry::new("New ...", Key::F(1), Action::New),
    ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ui::Entry::new("End", Key::F(7), Action::End),
])];

let mut desk = ui::Desk::open("Inventory");
loop {
    match desk.choose(MENUS) {
        Action::New => { /* ... */ }
        Action::Delete => { /* ... */ }
        Action::End => break,
    }
}
```

Ohne einen einzigen Eintrag lässt sich nichts wählen, und es wartet für immer. Bricht ab, wenn eine Aktion mehr als
etwa 250 Bytes hat; nehmen Sie eine Zahl oder ein `enum`. Wie viele Einträge ein Menü haben kann, steht bei
[`Menu::new`].

<!-- entry: c64_ui::Desk::confirm en:21e6ecf2ab5a2a59 -->
Stellt eine Frage mit zwei Schaltflächen: `yes`, dessen Text Sie angeben, und „Cancel“. `true`: Jemand hat `yes`
gewählt.

Anfangs ist „Cancel“ gewählt, damit niemand etwas löscht, nur weil er einmal zu oft RETURN gedrückt hat. Die
Cursortasten gehen zur anderen Schaltfläche, RETURN oder die Leertaste drückt die gewählte, und RUN/STOP oder `←`
bedeuten „Cancel“. Oder jemand klickt auf eine Schaltfläche.

Der Kasten sieht aus wie der von [`message`](Desk::message), mit demselben Platz für Text, und verschwindet auf
dieselbe Weise. Halten Sie `yes` kurz: Eine Schaltfläche ist 9 Spalten breit.

```ignore
let mut desk = ui::Desk::open("Inventory");
if desk.confirm("Delete", "Really delete \"Disk drive 1541-II\"?", "Delete") {
    // ... delete it ...
}
```

<!-- entry: c64_ui::Desk::form en:50064bedaee0df8b -->
Ein Formular im Fenster: Die Leute füllen Ihre Variablen aus. `true`: Es wurde „OK“ gedrückt. `false`: „Cancel“ oder
RUN/STOP.

RETURN und die Cursortasten nach oben und unten gehen von Feld zu Feld, Buchstaben ersetzen den alten Text, oder erst
Cursor nach links, um nur einen Teil zu ändern. F1 ist dasselbe wie „OK“. Mit dem Zeiger klickt man auf Felder und
Schaltflächen. Was nicht stimmen kann, bekommt eine Meldung, und der Cursor bleibt dort.

Bis zu 8 Felder passen hinein. Das Formular braucht das ganze Fenster; zeichnen Sie also erst danach, was Sie darin
sehen wollen.

Das Formular zeichnet das Fenster mit diesem Titel, eine Zeile für jedes Feld (Beschriftung links, Eingabekasten
rechts), eine Zeile für Meldungen und die Schaltflächen. Der Cursor beginnt im ersten Feld. Es wartet, bis die Leute
fertig sind; währenddessen läuft nur das Formular.

```ignore
data::table! {
    struct Item in "items" {
        #[unique] number: u16,
        name: Text<24>,
        price: Money,
    }
}

fn new_item(desk: &mut ui::Desk, shop: &mut Database) -> Result<(), data::Error> {
    let mut item = Item::default();
    let ok = desk.form("New article", &mut [
        ui::field("Number", &mut item.number),
        ui::checked("Name", &mut item.name, |n| !n.is_empty(), "Every article needs a name."),
        ui::field("Price", &mut item.price),
    ]);
    if ok {
        shop.add(&item)?;
    }
    Ok(())
}
```

Nach „Cancel“ können manche der Variablen schon neue Werte haben. Lassen Sie die Leute also, wie hier, eine Kopie
ändern, und verwenden Sie sie erst nach `true`.

Bricht ab, wenn `fields` leer ist oder mehr als 8 hat. Für mehr machen Sie zwei Formulare, eins nach dem anderen.

Siehe auch [`field`], [`checked`] und [`choice`] für die Arten von Feldern.

<!-- entry: c64_ui::Desk::message en:7ddb37162bc45808 -->
Zeigt einen Kasten mit einem Text, bis jemand RETURN drückt (oder RUN/STOP, die Leertaste, `←`) oder auf „OK“ klickt.

Lange Texte bekommen bis zu 5 Zeilen, etwa 190 Buchstaben; der Rest wird nicht gezeigt. Zeilen werden zwischen Wörtern
umbrochen. Danach sieht alles aus wie vorher: Was der Kasten verdeckt, wird aufbewahrt, solange er offen ist, und
zurückgelegt.

Der Kasten ist 26 Spalten breit, steht in der Mitte des Bildschirms und ist so hoch, wie der Text es braucht. Nehmen
Sie ihn für das, was die Leute lesen müssen, bevor sie weitermachen; für eine Frage siehe [`confirm`](Desk::confirm).

```ignore
let mut desk = ui::Desk::open("Inventory");
desk.message("Drive 8", "There is no disk in the drive. Please put one in and try again.");
```

<!-- entry: c64_ui::Desk::open en:f458d094f8a97fdf -->
Wechselt vom Textbildschirm zum Schreibtisch, mit dem Namen des Programms rechts in der Leiste oben.

Das Bild liegt unter dem KERNAL und unter den I/O-Chips, wo es Ihr Programm keinen Speicher kostet. Solange der
Schreibtisch offen ist, ist deshalb kein Platz für ein anderes Bild bei `gfx::PLACE`.

```ignore
let mut desk = ui::Desk::open("My first desk");
keyboard::wait_key();
```

**Was es tut:** Es wartet, bis der Rasterstrahl unter dem Bildschirm ist, und schaltet den Bildschirm aus, damit
niemand sieht, wie das Bild gezeichnet wird. Es setzt die Farben (schwarze Punkte auf Weiß), zeichnet eine graue
Schreibtischfläche aus Punkten und die Leiste mit dem Namen, macht den Rahmen hellgrau und schaltet den VIC in den
Bitmap-Modus, mit dem Bild bei `$E000` und seinen Farben bei `$D000`. Es bereitet die beiden Sprites des Zeigers vor,
versteckt, bis jemand ihn bewegt, und schaltet den Bildschirm wieder ein. Ein Fenster gibt es noch nicht:
[`window`](Desk::window) zeichnet es.

Ein erneutes Öffnen zeichnet einen neuen, leeren Schreibtisch.

Bricht ab, wenn eine SID-Musik von `c64-sound` ab `$E000` spielt (exportieren Sie die Musik für eine andere Adresse).
Das Bild des Schreibtischs liegt unter dem KERNAL: Es bricht also auch ab, wenn ein Teil Ihres Programms dort liegt
([`under_kernal!`](c64_mem::under_kernal)) oder wenn Ihr Programm diesen Speicher angefordert hat
([`mem::claim_under_kernal`](c64_mem::claim_under_kernal)).

<!-- entry: c64_ui::Desk::text en:c4e0f1d9f4c7a21e -->
Text im Fenster: seine Zeile (0 bis 13), und wie viele Punkte vom linken Rand des Fensters entfernt er beginnt. Was
sonst in dieser Zeile stand, verschwindet; `text(row, 0, "")` leert also eine Zeile.

Eine Zeile ist 11 Punktzeilen hoch und hat Platz für 280 Punkte: Ein Buchstabe, der darüber hinausginge, wird
weggelassen, mit allem dahinter. Die Buchstaben haben unterschiedliche Breiten, wie in einem Buch. Die Zeile wird
erst zusammengesetzt und dann in ganzen Bytes geschrieben, so ersetzt der neue Text den alten in einem Schritt. Eine
Zeile mit 24 Buchstaben brauchte im Test `ui_paint` etwa 50.000 Takte, eine Zwanzigstelsekunde.

```ignore
let mut desk = ui::Desk::open("Inventory");
desk.window("Articles");
desk.text(0, 8, "Floppy disks");
desk.text(1, 8, "Joysticks");
```

<!-- entry: c64_ui::Desk::text_memory en:a77c9ba9a3504c1c -->
Platz für die Blöcke einer [`Database`](c64_data::Database), der Ihr Programm nichts kostet: das 1 KB des
Textbildschirms, das niemand sieht, solange der Schreibtisch offen ist. Ein Programm mit Schreibtisch braucht fast den
ganzen Speicher für seinen Code, und vier Blöcke genügen, um Datensätze hinzuzufügen, zu ändern und zu entfernen.

Es gibt ihn nur einmal: Beim zweiten Mal kommt `None`. Geben Sie währenddessen nichts mit `println!` aus, das schreibt
in den Textbildschirm.

Es ist der Speicher von `$0400` bis `$07FF`, geleert, als [`Memory<4>`](c64_data::Memory). Vier Blöcke machen eine
Datenbank langsamer als die 12, die [`Memory`](c64_data::Memory) empfiehlt, weil mehr noch einmal von der Diskette
gelesen werden muss; mehrere Felder mit Index auf einmal zu ändern, kann
[`Error::TooMuch`](c64_data::Error::TooMuch) ergeben.

```ignore
let mut desk = ui::Desk::open("Inventory");
let memory = desk.text_memory().expect("the first time");
let mut shop = Database::open("shop", memory)?;
# Ok::<(), data::Error>(())
```

<!-- entry: c64_ui::Desk::window en:aafe52d7ec964ed2 -->
Ein leeres Fenster mit diesem Titel, mittig in der gestreiften Titelleiste. Was vorher im Fenster war, verschwindet.

Das Fenster ist immer dasselbe: ab Spalte 1, Punktzeile 22, 37 Spalten breit und 170 Punktzeilen hoch, mit einem
Schatten rechts und unten. Innen hat es Platz für 14 Textzeilen ([`text`](Desk::text)). Ein Titel, der zu lang für
die Leiste ist, wird abgeschnitten.

```ignore
let mut desk = ui::Desk::open("Inventory");
desk.window("Articles");
```

[`form`](Desk::form) und [`browse`](Desk::browse) zeichnen das Fenster selbst, mit ihrem Titel.

<!-- entry: c64_ui::Entry en:4493527c32d866cc -->
Eine Zeile eines [`Menu`]: was darin steht, die Taste, die dasselbe tut, und was Ihnen [`Desk::choose`] dafür gibt.

Die Aktion `A` ist irgendein kleiner `Copy`-Typ von Ihnen, meist ein `enum` mit einem Wert für jede Sache, die Ihr
Programm tut. Das Menü zeigt den Namen der Taste rechts in der Zeile (`F1`, `A`, `RETURN`), damit die Leute ihn
lernen.

```ignore
#[derive(Clone, Copy)]
enum Action { New, End }

const NEW: ui::Entry<Action> = ui::Entry::new("New ...", Key::F(1), Action::New);
```

<!-- entry: c64_ui::Entry::new en:50e3674c1e1afd6e -->
Die Taste wirkt auch, wenn das Menü geschlossen ist. Am besten eignen sich dafür die Funktionstasten: Buchstaben
tippen die Leute vielleicht anderswo.

```ignore
let end = ui::Entry::new("End", Key::F(7), 0);
```

Es ist eine `const fn`: In Menüs, die Konstanten sind, wird die Taste schon beim Kompilieren in den Code kompiliert,
den der KERNAL für sie hat. Eine Taste ohne einen solchen Code ([`Key::F`] außerhalb von 1 bis 8, ein Zeichen, das
auf keiner Taste liegt) wählt den Eintrag nie: Dann lässt er sich nur in seinem Menü wählen. Nehmen Sie nicht RETURN,
Cursor nach unten oder `←`: Diese Tasten öffnen die Menüs, und ein Eintrag mit einer davon würde sie ihnen wegnehmen.

<!-- entry: c64_ui::Field en:fc75a829fe0b961f -->
Ein Feld eines [Formulars](Desk::form): eine Beschriftung und eine Ihrer Variablen. Gemacht von [`field`], [`checked`]
und [`choice`].

```ignore
let mut name = Text::<20>::default();
let first: ui::Field = ui::field("Name", &mut name);
```

Es leiht sich die Variable, bis das Formular fertig ist; das Formular schreibt direkt hinein. Die Beschriftung steht
links vom Eingabekasten des Feldes, in 12 Spalten: Eine längere wird abgeschnitten.

<!-- entry: c64_ui::Menu en:4485e21bca49a1d9 -->
Ein Menü, das aus der Leiste oben herunterklappt: siehe [`Desk::choose`].

Sein Titel steht in der Leiste, seine [`Entry`]s in einem Kasten darunter, der sich mit einer Taste oder einem Klick
öffnet. Die Titel aller Menüs stehen nebeneinander, von links an, in der Reihenfolge des Slices, den Sie `choose`
geben.

```ignore
#[derive(Clone, Copy)]
enum Sort { Number, Name }

const SORT: ui::Menu<Sort> = ui::Menu::new("Sort", &[
    ui::Entry::new("By number", Key::F(3), Sort::Number),
    ui::Entry::new("By name", Key::F(5), Sort::Name),
]);
```

<!-- entry: c64_ui::Menu::new en:64debc69534452ec -->
Ein Menü mit diesem Titel in der Leiste. Machen Sie es zu einer `const`, außerhalb Ihrer Funktionen oder darin; mit
`let` kompiliert es nicht („temporary value dropped while borrowed“), weil die Einträge so lange bleiben müssen, wie
das Programm läuft.

```ignore
const PROGRAM: ui::Menu<u8> = ui::Menu::new("Program", &[ui::Entry::new("End", Key::F(7), 0)]);
```

**Wie viele Einträge:** 16 passen auf den Bildschirm. Solange ein Menü offen ist, wird das, was es verdeckt, in 3 KB
Speicher aufbewahrt: (seine Spalten + 1) × (11 Punktzeilen pro Eintrag + 4) Bytes müssen innerhalb von 3.072 bleiben.
Sechs Einträge passen immer, sechzehn in einem Menü bis zu 16 Spalten Breite (eine Spalte sind 8 Punkte). Sonst
bricht das Programm ab, wenn sich das Menü öffnet, und sagt, welches. Ein Menü mit mehr Einträgen funktioniert,
solange es nicht geöffnet wird: Seine Einträge werden über ihre Tasten gewählt.

<!-- entry: c64_ui::Row en:86e92a6e26b0e8ef -->
Eine Zeile von [`Desk::browse`]: Hier schreibt Ihr Programm hinein, was man von einem Datensatz sieht.

Sie machen keine selbst: `browse` gibt sie Ihrer Funktion, einmal für jeden Datensatz, den es liest, und zeichnet die
Zeile, wenn die Funktion zurückkehrt. Eine Zeile hat Platz für 280 Punkte; setzen Sie die Spalten mit `x` an feste
Stellen, damit sie untereinander stehen.

```ignore
# data::table! { struct Item in "items" { #[index] name: Text<24>, price: Money, } }
fn row(item: &Item, row: &mut ui::Row) {
    row.text(0, &item.name);
    row.value(200, &item.price);
}
```

<!-- entry: c64_ui::Row::text en:3a5f0735700dd7c5 -->
Text, `x` Punkte vom linken Rand der Zeile (0 bis 279). Was nicht passt, wird weggelassen: ein Buchstabe, der über die
Zeile hinausginge, und alles dahinter. Texte lassen sich nacheinander in dieselbe Zeile schreiben.

```ignore
# data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
fn row(friend: &Friend, row: &mut ui::Row) {
    row.text(0, &friend.name);
    row.text(160, &friend.town);
}
```

<!-- entry: c64_ui::Row::value en:d4eed9ef75383d58 -->
Ein Wert, so wie ein Formular ihn zeigt: eine Zahl, ein Geldbetrag, ein Tag. Er wird mit [`show`](c64_data::Field::show)
seines Typs geschrieben und beginnt `x` Punkte von links, wie bei [`text`](Row::text); bis zu 80 Zeichen davon.

```ignore
# data::table! { struct Item in "items" { #[index] name: Text<24>, pieces: u16, price: Money, } }
fn row(item: &Item, row: &mut ui::Row) {
    row.text(0, &item.name);
    row.value(180, &item.pieces);
    row.value(220, &item.price);
}
```

<!-- entry: c64_ui::checked en:e35cc187364592d1 -->
Ein [`field`], das nur manche Werte annimmt: `allowed` sieht sich jeden neuen an, und wenn es `false` sagt, lesen die
Leute `message` und können den Wert korrigieren.

`allowed` wird gefragt, wenn jemand ein Feld verlässt, in das er getippt hat, und für jedes Feld, wenn „OK“ gedrückt
wird: So wird auch ein Wert erwischt, der von Anfang an falsch war (ein leerer Name), und „OK“ bringt den Cursor
dorthin. Es ist eine `fn` oder eine Closure, die nichts aus ihrer Umgebung verwendet.

```ignore
let (mut name, mut pieces) = (Text::<20>::default(), 0u16);
let fields = [
    ui::checked("Name", &mut name, |n| !n.is_empty(), "Every article needs a name."),
    ui::checked("In stock", &mut pieces, |n| *n <= 999, "The shelf has room for 999."),
];
```

<!-- entry: c64_ui::choice en:d9f8e28f1bc26631 -->
Einer von mehreren Namen. Die Variable ist die Nummer des Namens, von 0 an gezählt. Die Leertaste und die Cursortasten
nach links und rechts gehen durch die Namen, ebenso ein Klick. Nach dem letzten Namen kommt wieder der erste.

Der Kasten ist 14 Spalten breit; ein längerer Name wird abgeschnitten. Eine Nummer ohne Namen zeigt `?`; ein Schritt
weiter führt von dort zum ersten Namen.

Bricht ab, wenn es mehr als 256 Namen sind: Die Variable ist ein `u8`.

```ignore
let mut state = 0;
let fields = [ui::choice("State", &mut state, &["Ordered", "Delivered", "Paid"])];
```

<!-- entry: c64_ui::field en:8d99999cdc65fc48 -->
Ein Feld für eine Variable. Der Typ der Variablen entscheidet, was man sieht und was man tippen kann:

| Die Variable | Das Feld |
|---|---|
| `Text<N>` | Text mit bis zu N Buchstaben, höchstens 80 |
| `u8` bis `u32`, `i8` bis `i32` | eine ganze Zahl, die in den Typ passt: Ziffern, und `-` bei `i8` bis `i32` |
| `Money` und andere `Fixed` | eine Zahl wie `12.50` |
| `Date` | ein Tag, wie 1982-08-01, oder nichts |
| `bool` | ein Kästchen zum Ankreuzen, mit der Leertaste oder einem Klick |
| ein eigener Typ ([`c64_data::Field`]) | Ziffern, `-` und `.`, bis zu 12; gelesen mit seinem `parse` |

Tasten, die das Feld nicht brauchen kann, werden übergangen: keine Buchstaben in einer Zahl. Das Formular zeigt den
Wert mit [`show`](c64_data::Field::show) des Typs und liest, was getippt wurde, mit seinem
[`parse`](c64_data::Field::parse), wenn man das Feld verlässt; ergibt das `None`, sagt eine Meldung, was erwartet wird
(„A number from 0 to 255, please.“), und der Cursor bleibt stehen.

```ignore
let (mut name, mut price, mut sold) = (Text::<20>::default(), Money::new(0), false);
let fields = [
    ui::field("Name", &mut name),
    ui::field("Price", &mut price),
    ui::field("Sold", &mut sold),
];
```
