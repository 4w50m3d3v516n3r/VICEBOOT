<!-- c64_ui: deutsch -->
<!-- entry: c64_ui en:90eec1b927a70184 -->
Zwei Oberflächen für Geschäftsprogramme: ein **Schreibtisch** mit Fenstern, aus Punkten gezeichnet, und ein
**Terminal** mit Panels aus Text, wie auf den großen Rechnern. Beide haben Menüs, Formulare und Listen.

**Neu beim C64?** Beginnen Sie mit dem Crate `c64`: Dort steht das erste Programm, und alles von hier finden Sie dort
als `ui`.

Der Schreibtisch, klar und ruhig, mit Buchstaben unterschiedlicher Breite:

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

Das Terminal, farbig auf Schwarz, mit einer Aktionsleiste, einer Befehlszeile und den Funktionstasten unten:

```ignore
// A program's main panel in the terminal look: menus in the action bar, a panel, the command line and the keys.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{self, Terminal};

c64::main!(start);

#[derive(Clone, Copy)]
enum Action {
    Help,
    End,
    New,
    Change,
    Print,
}

const MENUS: &[ui::Menu<Action>] = &[
    ui::Menu::new("Stock", &[
        ui::Entry::new("New article", Key::F(5), Action::New),
        ui::Entry::new("Change ...", Key::F(7), Action::Change),
        ui::Entry::new("End", Key::F(3), Action::End),
    ]),
    ui::Menu::new("Print", &[ui::Entry::new("Print the list", Key::F(6), Action::Print)]),
    ui::Menu::new("Help", &[ui::Entry::new("Help", Key::F(1), Action::Help)]),
];

/// A label with its dots, and a value behind it.
fn line(terminal: &mut Terminal, row: u8, label: &str, value: &str) {
    terminal.write(row, 1, label, Color::Cyan);
    terminal.write(row, 22, value, Color::White);
}

fn start() {
    let mut terminal = Terminal::open("STOCK 1.0");
    terminal.window("Inventory - Main Panel");
    line(&mut terminal, 1, "Shop . . . . . . . .", "Commodore Corner");
    line(&mut terminal, 2, "Articles . . . . . .", "1,284");
    line(&mut terminal, 3, "Value  . . . . . . .", "38,410.50");
    line(&mut terminal, 4, "Ordered  . . . . . .", "12, due Friday");
    terminal.note(6, 1, "Choose with a function key, from the");
    terminal.note(7, 1, "menus (RETURN), or type a command:");
    terminal.write(9, 3, "NEW     a new article", Color::Yellow);
    terminal.write(10, 3, "CHANGE  change one", Color::Yellow);
    terminal.write(11, 3, "PRINT   the whole list", Color::Yellow);
    terminal.write(12, 3, "END     leave the program", Color::Yellow);
    loop {
        match terminal.choose(MENUS) {
            Action::Help => terminal.message("Help", "Each panel says what you can do. F3 or END always goes back."),
            Action::End => break,
            Action::New | Action::Change | Action::Print => terminal.say("Not in this example."),
        }
    }
}
```

Ein Programm verwendet jeweils eine der beiden. Die Menüs ([`Menu`], [`Entry`]), die Felder der Formulare ([`field`],
[`checked`], [`choice`]) und die Zeilen der Listen ([`Row`]) sind in beiden dieselben.

# Wo Sie was finden {#where-to-find-what}

| Sie wollen | Sehen Sie hier nach |
|---|---|
| vom Textbildschirm zum Schreibtisch wechseln | [`Desk::open`] |
| oder zum Terminal, in seinen Farben | [`Terminal::open`], [`Theme`] |
| das Terminal mit 80 Spalten | [`Terminal::open_wide`], [`Terminal::columns`] |
| ein Programm, das auf beiden Oberflächen läuft | [`Screen`] |
| eine Liste von Tausenden Zeilen aus einer REU oder einem GeoRAM | [`Desk::browse_records`], [`Terminal::browse_records`] |
| in einer REU oder einem GeoRAM aufbewahren, was Kästen verdecken, und zwischen dort aufbewahrten ganzen Bildschirmen wechseln | [`Desk::use_expansion`], [`Desk::keep`], [`Desk::show`] |
| Panels, Hinweise, Meldungen im Terminal | [`Terminal::window`], [`Terminal::text`], [`Terminal::note`], [`Terminal::say`] |
| ein Fenster mit Textzeilen | [`Desk::window`], [`Desk::text`] |
| Menüs in der Leiste oben | [`Menu`], [`Entry`], [`Desk::choose`] |
| eine Meldung, oder eine Frage, bevor etwas verloren geht | [`Desk::message`], [`Desk::confirm`] |
| Ihre Variablen ausfüllen lassen | [`Desk::form`], mit [`field`], [`checked`] und [`choice`] |
| eine Liste von Datensätzen aus einer Datenbank, mit Menüs | [`Desk::browse`] und seine [`Row`] |
| Speicher für die Datenbank, der nichts kostet | [`Desk::text_memory`] |

# So funktioniert es {#how-it-works}

**Das Terminal** ist der eigene Textbildschirm des C64 bei `$0400`, mit den Kleinbuchstaben aus seinem ROM, mit Linien
und Ecken für die Menüs und Kästen und mit einem Strich unten in jedem leeren Platz eines Feldes. Jedes Zeichen hat
seine eigene Farbe. Es kostet Ihr Programm keinen Speicher; was ein Menü oder ein Kasten verdeckt, wird im RAM unter
den I/O-Chips aufbewahrt, wie beim Schreibtisch.

**Mit 80 Spalten** ([`Terminal::open_wide`]) wird das Terminal stattdessen in das Bild des Schreibtischs gezeichnet
(siehe unten), mit eigenen Buchstaben, 4 Punkte breit. Zwei Zeichen teilen sich eine Zelle aus 8 × 8 Punkten und damit
ihre Farbe. Seine Buchstaben liegen solange im Textbildschirm. Ein Zeichen zu zeichnen dauert etwa 330 Takte, eine
ganze Zeile mit 80 etwa 26.000, und 80 Spalten machen das Programm etwa 3,4 KB größer als 40.

Der Rest dieses Abschnitts handelt vom Schreibtisch.

Der Schreibtisch ist ein Bild aus 320 × 200 Punkten im Bitmap-Modus des VIC, schwarze Punkte auf Weiß, mit Buchstaben
unterschiedlicher Breite, 9 Punktzeilen hoch. Das Bild liegt dort, wo es Ihr Programm keinen Speicher kostet: seine
Punkte bei `$E000`–`$FF3F`, im RAM unter dem ROM des KERNAL, und seine Farben bei `$D000`–`$D3E7`, im RAM unter den
I/O-Chips. Der VIC sieht dort RAM, der Prozessor das ROM und die Chips. Solange ein Menü oder ein Kasten offen ist,
wird das, was er verdeckt, bei `$D400`–`$DFFF` aufbewahrt, 3 KB, und beim Schließen zurückgelegt. Mit einer REU oder
einem GeoRAM ([`Desk::use_expansion`]) wird es stattdessen dort aufbewahrt, mit Platz für viele Kästen übereinander, und
ganze Bilder können dort warten, um im Nu wieder gezeigt zu werden ([`Desk::keep`], [`Desk::show`]).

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
- **Das Terminal ist der Textbildschirm**: `println!` würde über sein Panel schreiben, schreiben Sie also mit
  [`Terminal::text`]. Eine Datenbank braucht dort eigenen Speicher: Ein `static mut`
  [`data::Memory`](c64_data::Memory) mit 4 Blöcken ist 1 KB groß. Mit 80 Spalten bewahrt der Textbildschirm die
  Buchstaben des Terminals auf: `println!` würde sie verderben.
- **Texte sind ASCII**, und die Schrift hat zusätzlich `£`. Jedes andere Zeichen erscheint als `?`.
- Der Schreibtisch, und das Terminal mit 80 Spalten, lassen sich nicht zusammen mit einem Bild von `c64-gfx` an dessen
  üblichem Platz zeigen, auch nicht mit einer SID-Musik oder einem Teil Ihres Programms unter dem KERNAL: siehe
  [`Desk::open`].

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

<!-- entry: c64_ui::Desk::browse_records en:64db443a02a11ced -->
Eine Liste von [`Records`] aus einer REU oder einem GeoRAM, so wie [`browse`](Desk::browse) die einer Datenbank zeigt:
im Fenster, mit den Menüs, bis jemand einen Eintrag wählt. Gibt zurück, was zu dem Eintrag gehört, und die Nummer des
Datensatzes in der dunklen Zeile (`None`: Die Liste ist leer).

```ignore
#[derive(Clone, Copy)]
struct Score {
    name: [u8; 8],
    points: u32,
}

const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Scores", &[ui::Entry::new("End", Key::F(7), ())])];

fn scores(desk: &mut ui::Desk, scores: &expansion::Records<Score>) {
    desk.browse_records("High scores", scores, MENUS, |score, row| {
        row.text(0, core::str::from_utf8(&score.name).unwrap_or("?"));
        row.value(200, &score.points);
    });
}
```

Die Liste darf lang sein: Tausende Zeilen kosten den Speicher des C64 nichts, und jede neue Zeile ist eine Kopie aus der
Erweiterung, kein Lesen von einer Diskette. Cursortasten, Klicks und Menüs funktionieren wie bei [`browse`](Desk::browse).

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

<!-- entry: c64_ui::Desk::keep en:cc10a8d5136ecac2 -->
Bewahrt das ganze Bild, Punkte und Farben, als Panel `panel` in der Erweiterung auf, um es später mit
[`show`](Desk::show) wieder zu zeigen. `false` ohne [`use_expansion`](Desk::use_expansion) oder wenn es dieses Panel
nicht gibt.

```ignore
let mut desk = ui::Desk::open("Inventory");
let mut found = expansion::find().expect("an expansion");
desk.use_expansion(&mut found, 2)?;
desk.window("Articles");
desk.keep(0);
desk.window("Customers");
desk.keep(1);
desk.show(0); // the articles again, at once
# Ok::<(), expansion::Error>(())
```

9.000 Bytes. Mit einer REU dauerte es 13.900 Takte, weniger als ein Bild des VIC (19.656 Takte bei einem PAL-C64), und
[`show`](Desk::show) 14.800; mit einem GeoRAM jeweils 166.000, eine Sechstelsekunde (Tests `ui_reu_desk`,
`ui_georam_desk`, bei eingeschaltetem Bildschirm).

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

<!-- entry: c64_ui::Desk::show en:96096a1e4669bb0e -->
Zeigt Panel `panel` wieder, so wie [`keep`](Desk::keep) es aufbewahrt hat. `false`, wenn es nicht aufbewahrt wurde.

```ignore
let mut desk = ui::Desk::open("Inventory");
let mut found = expansion::find().expect("an expansion");
desk.use_expansion(&mut found, 1)?;
desk.window("Help");
desk.text(0, 8, "F1 shows this page.");
desk.keep(0);
// ... later, as fast as the expansion copies:
desk.show(0);
# Ok::<(), expansion::Error>(())
```

Nur das Bild kommt zurück. Was der Schreibtisch darüber weiß, nicht: Eine [`browse`](Desk::browse)-Liste darauf ist
vorbei, und das nächste [`choose`](Desk::choose) zeichnet seine Menüleiste so, wie die Menüs jetzt sind.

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

<!-- entry: c64_ui::Desk::use_expansion en:e9ce40abcd1f3f0e -->
Von nun an wird das, was Menüs und Kästen verdecken, in einer REU oder einem GeoRAM aufbewahrt statt in den 3 KB unter
den I/O-Chips: 52 KB davon, sodass Kästen viele Male übereinander liegen dürfen. Und `panels` ganze Bilder (höchstens
16) können dort mit [`keep`](Desk::keep) aufbewahrt und mit [`show`](Desk::show) zurückgeholt werden.

```ignore
let mut desk = ui::Desk::open("Inventory");
if let Some(mut found) = expansion::find() {
    desk.use_expansion(&mut found, 2)?;
}
# Ok::<(), expansion::Error>(())
```

Es beansprucht den Teil `"c64-ui"` der Erweiterung ([`Expansion::claim`](c64_expansion::Expansion::claim)), 52 KB und
9 KB für jedes Panel; hat ein anderes Programm diesen Namen mit einer anderen Länge beansprucht, wird dieser Anspruch
zuerst zurückgegeben. Die Fehler sind die von `claim`: [`Error::Full`], wenn die Erweiterung keinen Platz mehr hat, und
der Schreibtisch arbeitet weiter wie bisher. Rufen Sie es auf, während kein Kasten offen ist, am besten gleich nach
[`open`](Desk::open).

**Warum:** Eine REU legt zurück, was ein Kasten verdeckt hat, mit etwa einem Byte pro Takt und einem Start für jede
Zeile von Feldern, die er berührt. Ein GeoRAM kopiert nicht schneller als der C64 selbst, hat aber Platz für viele Kästen
übereinander. Und nur ein Programm, das dies aufruft, enthält den Code dafür: Die anderen bleiben so klein, wie sie
waren.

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

<!-- entry: c64_ui::Screen en:adfb38b08b9a9998 -->
Was der [`Desk`] und das [`Terminal`] beide können. Ein Programm, das für `&mut impl Screen` geschrieben ist, läuft auf
beiden Oberflächen: Sein `start` öffnet eine davon und reicht sie weiter.

```ignore
/// The same panel on the desk and in the terminal.
fn hello(ui: &mut impl ui::Screen) {
    ui.window("Hello");
    ui.text(0, 8, "Which look do you like?");
    ui.message("Hello", "Both looks have boxes like this one.");
}

let mut desk = ui::Desk::open("Hello");
hello(&mut desk);
```

Die Methoden sind die der beiden Oberflächen, mit denselben Namen, und sie arbeiten genauso. Nur
[`text`](Screen::text) zählt in beiden in Punkten, wie eine [`Row`], und [`memory`](Screen::memory) gibt Speicher für
eine Datenbank, wo die Oberfläche welchen hat. Was nur das Terminal hat (Hinweise, Farben, die Meldungszeile), bleibt eine
Methode von [`Terminal`].

Ein Programm benutzt eine Oberfläche, also erzeugt der Compiler nur deren Code: `impl Screen` kostet nichts.

<!-- entry: c64_ui::Screen::browse en:4f7c0e4162d47aaf -->
Eine Liste von Datensätzen, mit Menüs: [`Desk::browse`], [`Terminal::browse`]. Das `x` einer [`Row`] zählt auf beiden
Punkte.

```ignore
data::table! { struct Item in "items" { #[index] name: Text<20>, price: Money, } }
fn items(ui: &mut impl ui::Screen, shop: &mut Database) -> Result<(), data::Error> {
    const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Items", &[ui::Entry::new("End", Key::F(7), ())])];
    let list = shop.all(Item::name);
    ui.browse("Items", shop, list, MENUS, |item, row| {
        row.text(0, &item.name);
        row.value(200, &item.price);
    })?;
    Ok(())
}
```

<!-- entry: c64_ui::Screen::browse_records en:b35563f58031b0b8 -->
Eine Liste von [`Records`](c64_expansion::Records) aus einer Erweiterung, mit Menüs: [`Desk::browse_records`],
[`Terminal::browse_records`].

```ignore
fn numbers(ui: &mut impl ui::Screen, numbers: &expansion::Records<u16>) -> Option<u32> {
    const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Numbers", &[ui::Entry::new("End", Key::F(7), ())])];
    let (_, chosen) = ui.browse_records("Numbers", numbers, MENUS, |n, row| row.value(0, n));
    chosen
}
```

<!-- entry: c64_ui::Screen::choose en:7ab01798a7e666da -->
Die Menüs, bis jemand einen Eintrag wählt: [`Desk::choose`], [`Terminal::choose`].

```ignore
fn ask(ui: &mut impl ui::Screen) -> bool {
    const MENUS: &[ui::Menu<bool>] = &[ui::Menu::new("Program", &[ui::Entry::new("Go on", Key::F(1), true), ui::Entry::new("End", Key::F(7), false)])];
    ui.choose(MENUS)
}
```

<!-- entry: c64_ui::Screen::confirm en:198bc66261658655 -->
Eine Frage, bevor etwas verloren geht; `true`: `yes`. [`Desk::confirm`], [`Terminal::confirm`].

```ignore
fn remove(ui: &mut impl ui::Screen) -> bool {
    ui.confirm("Remove", "Away with this article?", "Remove")
}
```

<!-- entry: c64_ui::Screen::form en:4b2bc56c1bf6fa76 -->
Ein Formular: Man füllt Ihre Variablen aus. `true`: OK. [`Desk::form`], [`Terminal::form`].

```ignore
fn price(ui: &mut impl ui::Screen, price: &mut Money) -> bool {
    ui.form("The price", &mut [ui::field("Price", price)])
}
```

<!-- entry: c64_ui::Screen::keep en:3a64d6741bd6d55a -->
Der ganze Bildschirm in Panel `panel` der Erweiterung: [`Desk::keep`], [`Terminal::keep`].

```ignore
fn prepare(ui: &mut impl ui::Screen) {
    ui.window("Help");
    ui.text(0, 0, "F1 shows this page.");
    ui.keep(0);
}
```

<!-- entry: c64_ui::Screen::memory en:196a3b480481add8 -->
1 KB für die Blöcke einer [`Database`]: beim ersten Mal, danach `None`. Auf dem Schreibtisch ist es der Textbildschirm
([`Desk::text_memory`]), der nichts kostet; das Terminal zeigt den Textbildschirm (oder hält dort seine Buchstaben),
also sind es 1 KB vom Speicher Ihres Programms, die nur ein Programm hat, das dies aufruft.

```ignore
fn open_shop(ui: &mut impl ui::Screen) -> Result<Database, data::Error> {
    let memory = ui.memory().expect("the first time");
    Database::open("shop", memory)
}
```

<!-- entry: c64_ui::Screen::message en:881640bfbbb812df -->
Ein Kasten mit einem Text, bis jemand RETURN drückt: [`Desk::message`], [`Terminal::message`].

```ignore
fn sold_out(ui: &mut impl ui::Screen) {
    ui.message("Sold out", "There is none left of it.");
}
```

<!-- entry: c64_ui::Screen::rows en:8bcf057c936678be -->
Wie viele Textzeilen das Fenster hat: 14 auf dem Schreibtisch, 19 im Terminal.

```ignore
fn last_row(ui: &mut impl ui::Screen) {
    let row = ui.rows() - 1;
    ui.text(row, 0, "The end.");
}
```

<!-- entry: c64_ui::Screen::show en:ab81fb361a6e9285 -->
Der Bildschirm von Panel `panel` wieder: [`Desk::show`], [`Terminal::show`].

```ignore
fn help(ui: &mut impl ui::Screen) {
    if !ui.show(0) {
        ui.message("Help", "F1 shows the help.");
    }
}
```

<!-- entry: c64_ui::Screen::text en:ce0dc38d566bc644 -->
Text im Fenster: seine Zeile (0 bis [`rows`](Screen::rows) - 1) und `x` Punkte von links, wie in einer [`Row`]. Was
sonst in der Zeile stand, verschwindet. Auf dem Schreibtisch wie [`Desk::text`], mit Platz für 280 Punkte; ein Text, der
jenseits von 255 beginnen würde, bleibt weg. Im Terminal ist eine Spalte 8 Punkte breit (4 bei 80 Spalten), und der Text
beginnt in Spalte 1, also ist `x = 160` Spalte 21 (41); die Zeile hat Platz für 312 Punkte.

```ignore
fn articles(ui: &mut impl ui::Screen) {
    ui.window("Articles");
    ui.text(0, 0, "Floppy disks");
    ui.text(0, 200, "12.90");
}
```

<!-- entry: c64_ui::Screen::use_expansion en:4ccc76fa7e69e198 -->
Was Kästen verdecken, und `panels` ganze Bildschirme, aufbewahrt in einer REU oder einem GeoRAM:
[`Desk::use_expansion`], [`Terminal::use_expansion`].

```ignore
fn faster(ui: &mut impl ui::Screen) {
    if let Some(mut found) = expansion::find() {
        let _ = ui.use_expansion(&mut found, 2);
    }
}
```

<!-- entry: c64_ui::Screen::window en:ffbab526b12bbda8 -->
Ein leeres Fenster oder Panel mit diesem Titel: [`Desk::window`], [`Terminal::window`].

```ignore
fn articles(ui: &mut impl ui::Screen) {
    ui.window("Articles");
}
```

<!-- entry: c64_ui::Terminal en:b4e77688824a6989 -->
Das Terminal: der Bildschirm eines Programms im Stil der Terminals der großen Rechner, mit 40 oder 80 Spalten.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.window("Articles");
terminal.text(1, 2, "Floppy disks, box of ten");
terminal.note(3, 2, "Press any key.");
keyboard::wait_key();
```

Der Bildschirm hat immer dieselben Teile, von oben nach unten:
- die **Aktionsleiste** mit den Titeln der Menüs ([`choose`](Terminal::choose)) und rechts dem Namen des
  Programms;
- eine gestrichelte Linie;
- der **Titel des Panels** ([`window`](Terminal::window));
- das **Panel**: 19 Zeilen für Ihren Text ([`text`](Terminal::text)), ein Formular ([`form`](Terminal::form)) oder
  eine Liste ([`browse`](Terminal::browse));
- eine Zeile für **Meldungen** ([`say`](Terminal::say));
- die **Befehlszeile**, `Command ===>`, in die die Leute den Namen eines Menüeintrags tippen, statt ihn zu wählen;
- die **Funktionstasten**, die gerade wirken: `F1=New F3=Change F7=End`.

Mit 40 Spalten ([`open`](Terminal::open)) ist es der eigene Textbildschirm des C64 bei `$0400`, mit den Buchstaben
aus seinem ROM, und kostet Ihr Programm deshalb keinen Speicher: Das RAM unter dem KERNAL bleibt frei für Bilder,
Musik und Code. Jedes Zeichen hat seine eigene Farbe, aus dem Farbschema ([`Theme`]). Mit 80 Spalten
([`open_wide`](Terminal::open_wide)) ist es ein Bild aus Punkten, mit Buchstaben, die 4 Punkte breit sind, wie auf
den großen Terminals. Die Menüs, Formulare und Listen sind dieselben wie auf dem
[`Desk`](crate::Desk): [`Menu`](crate::Menu), [`field`](crate::field), [`Row`](crate::Row). Ein Programm kann jede
der beiden Oberflächen verwenden, aber nur eine zur Zeit.

<!-- entry: c64_ui::Terminal::browse en:660cbc7c92dfb7a4 -->
Zeigt eine Liste von Datensätzen im Panel und wartet, bis jemand etwas aus den Menüs wählt. Gibt zurück, was zu dem
Eintrag gehört, und die [`Id`] des Datensatzes in der invertierten Zeile (`None`: Die Liste ist leer).

Es funktioniert wie [`Desk::browse`](crate::Desk::browse), mit demselben `show` und derselben [`Row`]: Das Panel
zeigt jeden Datensatz, sobald er gelesen ist, 18 Zeilen davon; die Cursortasten nach oben und unten bewegen die
invertierte Zeile, und geht es darüber hinaus, rückt die Liste weiter, und ein weiterer Datensatz wird gelesen; ein
Klick wählt eine Zeile. In einer [`Row`] zählt `x` in Punkten wie auf dem Schreibtisch: Eine Spalte sind 8 davon
(4 mit 80 Spalten), und die Zeilen beginnen in Spalte 1: `x = 160` ist also Spalte 21 (41).

Die Menüs funktionieren wie bei [`choose`](Terminal::choose), und die Befehlszeile kennt vier Befehle mehr: `UP` und
`DOWN` bewegen die Liste um eine Seite, `TOP` und `BOTTOM` an ihren Anfang und ihr Ende.

```ignore
data::table! {
    struct Item in "items" {
        #[index] name: Text<24>,
        price: Money,
    }
}

#[derive(Clone, Copy)]
enum Action { Delete, End }

const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ui::Entry::new("End", Key::F(7), Action::End),
])];

fn stock(terminal: &mut ui::Terminal, shop: &mut Database) -> Result<(), data::Error> {
    loop {
        let list = shop.all(Item::name);
        let (action, item) = terminal.browse("Articles", shop, list, MENUS, |item, row| {
            row.text(0, &item.name);
            row.value(220, &item.price);
        })?;
        match (action, item) {
            (Action::Delete, Some(id)) => _ = shop.remove(id)?,
            (Action::End, _) => return Ok(()),
            _ => {}
        }
    }
}
```

`Err`: Die Datenbank hatte beim Lesen ein Problem; die Liste hört sofort auf und gibt es zurück. Bricht ab, wenn eine
Aktion der Menüs mehr als etwa 250 Bytes hat; nehmen Sie eine Zahl oder ein `enum`.

<!-- entry: c64_ui::Terminal::browse_records en:e5765583c51b63d6 -->
Eine Liste von [`Records`](c64_expansion::Records) aus einer REU oder einem GeoRAM, so wie [`browse`](Terminal::browse)
die einer Datenbank zeigt: im Panel, mit den Menüs und den Befehlen `UP`, `DOWN`, `TOP` und `BOTTOM`, bis jemand einen
Eintrag wählt. Gibt zurück, was zu dem Eintrag gehört, und die Nummer des Datensatzes in der umgekehrten Zeile (`None`:
Die Liste ist leer).

```ignore
#[derive(Clone, Copy)]
struct Score {
    name: [u8; 8],
    points: u32,
}

const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Scores", &[ui::Entry::new("End", Key::F(7), ())])];

fn scores(terminal: &mut ui::Terminal, scores: &expansion::Records<Score>) {
    terminal.browse_records("High scores", scores, MENUS, |score, row| {
        row.text(0, core::str::from_utf8(&score.name).unwrap_or("?"));
        row.value(200, &score.points);
    });
}
```

<!-- entry: c64_ui::Terminal::choose en:e44159133598051d -->
Wartet, bis jemand etwas aus den Menüs wählt, und gibt zurück, was dazugehört.

Die Titel der Menüs stehen oben in der Aktionsleiste. Es gibt drei Wege zu wählen:
- **eine Funktionstaste**: Die Tastenleiste unten zeigt die Einträge, die eine haben, `F1=New F7=End`;
- **die Menüs**: `←`, Cursor nach oben oder RETURN bei leerer Befehlszeile öffnet das erste (oder das zuletzt
  geöffnete, solange dieses `choose` wartet); die Cursortasten gehen hindurch und zu den anderen, RETURN oder die
  Nummer des Eintrags wählt, RUN/STOP schließt;
- **ein Befehl**: Die Leute tippen das erste Wort eines Eintrags in die Befehlszeile, `new` oder `END`, und drücken
  RETURN. Ein Wort, das kein Eintrag hat, ergibt eine Meldung, und nichts geschieht.

Der Zeiger kann das auch, mit einem Joystick in Port 2 oder einer 1351-Maus in Port 1: Ein Klick auf einen Titel
öffnet sein Menü, ein Klick auf einen Eintrag wählt ihn, ein Klick auf `F1=New` in der Tastenleiste tut, was F1 tut.

Die Buchstaben und die Cursortasten nach links und rechts gehören hier der Befehlszeile. Ein Eintrag, dessen Taste ein
Buchstabe ist, lässt sich also nur in seinem Menü oder mit seinem Befehl wählen; geben Sie Ihren Einträgen
Funktionstasten.

```ignore
#[derive(Clone, Copy)]
enum Action { New, Delete, End }

const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ui::Entry::new("New ...", Key::F(1), Action::New),
    ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ui::Entry::new("End", Key::F(7), Action::End),
])];

let mut terminal = ui::Terminal::open("Inventory");
loop {
    match terminal.choose(MENUS) {
        Action::New => { /* ... */ }
        Action::Delete => { /* ... */ }
        Action::End => break,
    }
}
```

Währenddessen laufen nur die Menüs: Ihr Programm geht weiter, wenn etwas gewählt ist. Bricht ab, wenn eine Aktion mehr
als etwa 250 Bytes hat (nehmen Sie eine Zahl oder ein `enum`) oder wenn ein Menü, das sich öffnet, mehr als 22
Einträge hat.

<!-- entry: c64_ui::Terminal::columns en:9110a6d2d653aa53 -->
Wie viele Spalten es gibt: 40, oder 80 nach [`open_wide`](Terminal::open_wide). Für Texte, die von rechts aus oder
in die Mitte gesetzt werden.

```ignore
let mut terminal = ui::Terminal::open_wide("Inventory");
let right = terminal.columns() - 10;
terminal.text(0, right, "Page 1");
```

<!-- entry: c64_ui::Terminal::confirm en:05a84432fcdcb0c9 -->
Stellt eine Frage mit zwei Möglichkeiten: `yes`, dessen Text Sie angeben, und „Cancel“. `true`: Jemand hat `yes`
gewählt.

Anfangs ist „Cancel“ gewählt, damit niemand etwas löscht, nur weil er einmal zu oft RETURN gedrückt hat. Die
Cursortasten gehen zur anderen Möglichkeit, RETURN oder die Leertaste nimmt die gewählte, und RUN/STOP oder `←`
bedeuten „Cancel“. Oder jemand klickt auf eine. Der Kasten sieht aus wie der von [`message`](Terminal::message).

```ignore
let mut terminal = ui::Terminal::open("Inventory");
if terminal.confirm("Delete", "Really delete \"Disk drive 1541-II\"?", "Delete") {
    // ... delete it ...
}
```

<!-- entry: c64_ui::Terminal::form en:7ab8a2dacc085c7b -->
Ein Formular im Panel: Die Leute füllen Ihre Variablen aus. `true`: Es wurde F1 gedrückt. `false`: F3 oder RUN/STOP.

Jedes Feld hat eine Zeile: seine Beschriftung, Punkte bis zum Feld und das Feld, in dem jeder leere Platz unten einen
Strich hat, wie einen Unterstrich: `Price . . . . . 349.00______`. Ein Feld für ein `bool` ist ein einziger Platz: `/` für ja, `_` für
nein.

RETURN und die Cursortasten nach oben und unten gehen von Feld zu Feld; RETURN im letzten Feld ist dasselbe wie F1.
Buchstaben ersetzen den alten Text, oder erst Cursor nach links, um nur einen Teil zu ändern; die Leertaste ändert ein
`bool` oder eine [`choice`](crate::choice), ebenso die Cursortasten nach links und rechts. Mit dem Zeiger klickt man
auf ein Feld. Was nicht stimmen kann, bekommt eine Meldung in der Zeile unter dem Panel, und der Cursor bleibt dort.
Die Tastenleiste zeigt `F1=OK F3=Cancel`.

Bis zu 16 Felder passen hinein. Die Felder, [`field`](crate::field), [`checked`](crate::checked) und
[`choice`](crate::choice), sind dieselben wie bei [`Desk::form`](crate::Desk::form), ebenso die Werte, die sie
annehmen, und ihre Prüfungen; eine Beschriftung hat hier bis zu 13 Zeichen, ein Feld bis zu 23 (63 mit 80 Spalten).

```ignore
let (mut name, mut price, mut offer) = (Text::<24>::new("Disk drive 1541-II"), Money::new(34900), true);
let mut terminal = ui::Terminal::open("Inventory");
let ok = terminal.form("Change an article", &mut [
    ui::checked("Name", &mut name, |n| !n.is_empty(), "Every article needs a name."),
    ui::field("Price", &mut price),
    ui::field("Special offer", &mut offer),
]);
```

Nach „Cancel“ können manche der Variablen schon neue Werte haben. Lassen Sie die Leute also eine Kopie ändern, und
verwenden Sie sie erst nach `true`. Bricht ab, wenn `fields` leer ist oder mehr als 16 hat.

<!-- entry: c64_ui::Terminal::keep en:9152f0578cc86129 -->
Bewahrt den ganzen Bildschirm, Zeichen und Farben, als Panel `panel` in der Erweiterung auf, um ihn später mit
[`show`](Terminal::show) wieder zu zeigen. `false` ohne [`use_expansion`](Terminal::use_expansion) oder wenn es dieses
Panel nicht gibt.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
let mut found = expansion::find().expect("an expansion");
terminal.use_expansion(&mut found, 2)?;
terminal.window("Articles");
terminal.keep(0);
terminal.window("Customers");
terminal.keep(1);
terminal.show(0); // the articles again, at once
# Ok::<(), expansion::Error>(())
```

2.000 Bytes bei 40 Spalten: Mit einer REU dauerte es 6.500 Takte und [`show`](Terminal::show) 7.700; mit einem GeoRAM
jeweils 40.000. Bei 80 Spalten 9.000 Bytes: 14.500 und 14.900 Takte mit einer REU (Tests `ui_reu_term`,
`ui_reu_term80`, `ui_georam_term`).

<!-- entry: c64_ui::Terminal::message en:8db5d9f2790a0de2 -->
Zeigt einen Kasten mit einem Text, bis jemand RETURN drückt (oder RUN/STOP, die Leertaste, `←`) oder auf „OK“ klickt.

Der Kasten ist 32 Spalten breit (48 mit 80 Spalten), steht in der Mitte des Bildschirms, mit dem Titel in seinem
Rahmen, und ist so hoch,
wie der Text es braucht: bis zu 6 Zeilen, etwa 170 Zeichen; der Rest wird nicht gezeigt. Zeilen werden zwischen
Wörtern umbrochen. Danach sieht alles aus wie vorher.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.message("Drive 8", "There is no disk in the drive. Please put one in and try again.");
```

<!-- entry: c64_ui::Terminal::note en:5f6164512f7623de -->
Ein Hinweis im Panel, in der Farbe für Hinweise: wie [`write`](Terminal::write), für Tipps an die Leute an der
Tastatur.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.window("Articles");
terminal.note(17, 2, "Type END on the command line to stop.");
```

<!-- entry: c64_ui::Terminal::open en:9be6c566ee7dbf07 -->
Wechselt zum Terminal, mit dem Namen des Programms rechts in der Aktionsleiste und einem leeren Panel.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
keyboard::wait_key();
```

**Was es tut:** Es wartet, bis der Rasterstrahl unter dem Bildschirm ist, und schaltet den Bildschirm aus, damit
niemand sieht, wie er gezeichnet wird. Es schaltet den VIC auf Text mit den Kleinbuchstaben (`$0400`, und der Satz mit
Kleinbuchstaben aus dem ROM, den der VIC bei `$1800` sieht), und SHIFT + C= des KERNAL wechselt die Schrift nicht mehr. Es zeichnet die Leiste, die Linie, die
Befehlszeile und die leere Tastenleiste in den Farben des [`Theme`] (anfangs [`Theme::TERMINAL`]), bereitet die
beiden Sprites des Zeigers im Kassettenpuffer bei `$0380` und `$03C0` vor (versteckt, bis jemand den Joystick oder
die Maus bewegt) und schaltet den Bildschirm wieder ein.

Geben Sie nichts mit `println!` aus, solange das Terminal offen ist: Das schreibt in denselben Bildschirm.

<!-- entry: c64_ui::Terminal::open_wide en:c7c963717e39d8b4 -->
Dasselbe mit 80 Spalten: doppelt so viel in jeder Zeile, mit Buchstaben, die 4 Punkte breit sind, wie auf den großen
Terminals. Alles andere funktioniert wie mit 40 Spalten; nur gehen die Spalten bis 79.

```ignore
let mut terminal = ui::Terminal::open_wide("Inventory");
terminal.window("Articles - 80 columns");
terminal.text(1, 2, "Floppy disks, box of ten . . . . . . . . . . . . . . 12.90");
keyboard::wait_key();
```

**Was es tut:** Der Bildschirm ist ein Bild aus 320 × 200 Punkten im Bitmap-Modus des VIC, an den Stellen des
[`Desk`](crate::Desk): seine Punkte bei `$E000`–`$FF3F`, im RAM unter dem KERNAL, und die Farben bei `$D000`–`$D3E7`,
unter den I/O-Chips. Die Buchstaben, 4 × 8 Punkte, für dieses Crate gezeichnet, werden aus 512 Bytes des Programms in
den Textbildschirm bei `$0400` ausgepackt, den der VIC jetzt nicht zeigt. Was Menüs und Kästen verdecken, wird bei
`$D400`–`$DFFF` aufbewahrt, 9 Bytes für je zwei Zeichen.

**Geschwindigkeit:** Ein Zeichen dauert etwa 330 Takte, eine ganze Zeile mit 80 etwa 26.000, mehr als ein Bild. Zum
Zeichnen wird der KERNAL ausgeblendet, aber nach je zwei Zeichen kommen Interrupts dran, sodass Musik und die Uhr des
KERNAL weiterlaufen.

**Farben:** Zwei benachbarte Zeichen teilen sich eine Zelle aus 8 × 8 Punkten und damit ihre Farbe: Ein Zeichen in
einer anderen Farbe färbt seinen Nachbarn mit. Beginnen Sie Wörter in anderen Farben deshalb in einer geraden Spalte,
wie es das Terminal selbst tut, und lassen Sie davor ein Leerzeichen.

Bricht ab wie [`Desk::open`](crate::Desk::open): wenn eine SID-Musik von `c64-sound` ab `$E000` spielt, wenn ein Teil
Ihres Programms unter dem KERNAL liegt oder wenn Ihr Programm diesen Speicher belegt hat. Geben Sie nichts mit
`println!` aus, solange es offen ist: Das würde in die Buchstaben schreiben.

<!-- entry: c64_ui::Terminal::say en:a1a1ec54ca637b4f -->
Eine Meldung in der Zeile unter dem Panel, sofort, ohne zu warten. Sie bleibt bis zur nächsten oder bis sich das Panel
ändert. `say("")` leert die Zeile.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.say("12 articles read.");
```

<!-- entry: c64_ui::Terminal::set_theme en:9774b749c74db59a -->
Andere Farben, für alles, was von jetzt an gezeichnet wird. Es zeichnet die Leiste, die Linie, die Befehlszeile und
die Tastenleiste neu und leert das Panel: Rufen Sie es also gleich nach [`open`](Terminal::open) auf.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme::GREEN);
```

<!-- entry: c64_ui::Terminal::show en:a0fc4a018fb170a0 -->
Zeigt Panel `panel` wieder, so wie [`keep`](Terminal::keep) es aufbewahrt hat: auch seine Leisten, seine Meldung und
seine Befehlszeile. `false`, wenn es nicht aufbewahrt wurde.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
let mut found = expansion::find().expect("an expansion");
terminal.use_expansion(&mut found, 1)?;
terminal.window("Help");
terminal.text(0, 2, "F1 shows this page.");
terminal.keep(0);
// ... later, as fast as the expansion copies:
terminal.show(0);
# Ok::<(), expansion::Error>(())
```

Nur der Bildschirm kommt zurück. Das nächste [`choose`](Terminal::choose) zeichnet die Aktionsleiste, die Tasten und
die Befehlszeile so, wie sie jetzt sind.

<!-- entry: c64_ui::Terminal::text en:022cd4269ed19306 -->
Text im Panel, in der Farbe für Text: seine Zeile (0 bis 18) und Spalte (0 bis 39, oder 79). Was sonst in dieser Zeile stand,
verschwindet; `text(row, 0, "")` leert also eine Zeile. Was nicht in die Zeile passt, wird weggelassen, ebenso eine
Zeile jenseits von 18.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.window("Articles");
terminal.text(0, 2, "Floppy disks");
terminal.text(1, 2, "Joysticks");
```

<!-- entry: c64_ui::Terminal::use_expansion en:a1b4673c0a077da4 -->
Von nun an wird das, was Menüs und Kästen verdecken, in einer REU oder einem GeoRAM aufbewahrt statt in den 3 KB unter
den I/O-Chips: 52 KB davon, sodass Kästen viele Male übereinander liegen dürfen. Und `panels` ganze Bildschirme
(höchstens 16) können dort mit [`keep`](Terminal::keep) aufbewahrt und mit [`show`](Terminal::show) zurückgeholt
werden.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
if let Some(mut found) = expansion::find() {
    terminal.use_expansion(&mut found, 4)?;
}
# Ok::<(), expansion::Error>(())
```

Dasselbe wie [`Desk::use_expansion`](crate::Desk::use_expansion): der Teil `"c64-ui"` der Erweiterung, 52 KB und 9 KB für
jedes Panel. Rufen Sie es auf, während kein Kasten offen ist, am besten gleich nach [`open`](Terminal::open) oder
[`open_wide`](Terminal::open_wide). Nur ein Programm, das es aufruft, enthält den Code dafür.

<!-- entry: c64_ui::Terminal::window en:0738d356b09f78b2 -->
Ein leeres Panel mit diesem Titel, mittig in seiner Zeile. Was vorher im Panel war, verschwindet, und die Meldung
ebenso.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.window("Articles");
```

[`form`](Terminal::form) und [`browse`](Terminal::browse) zeichnen das Panel selbst, mit ihrem Titel.

<!-- entry: c64_ui::Terminal::write en:4e7bc73390b49761 -->
Text im Panel in einer Farbe Ihrer Wahl, über das geschrieben, was dort steht: Der Rest der Zeile bleibt. Für ein Wort
in einer anderen Farbe hinter einem [`text`](Terminal::text).

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.window("Articles");
terminal.text(0, 2, "Floppy disks:");
terminal.write(0, 16, "sold out", Color::Red);
```

<!-- entry: c64_ui::Theme en:6b33d70c3a40a30e -->
Die Farben eines [`Terminal`]: eine für jede Art von Inhalt auf dem Bildschirm.

Nehmen Sie eines der drei fertigen Farbschemas, oder machen Sie daraus Ihr eigenes:

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { field: Color::Yellow, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::AMBER en:9436fabc680619ce -->
Bernstein auf Schwarz, wie auf den Monitoren der frühen Achtziger: Orange, und Gelb für das, worauf es ankommt.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme::AMBER);
```

<!-- entry: c64_ui::Theme::GREEN en:2fc89fdb2ec593cf -->
Ein grüner Bildschirm: alles grün auf Schwarz, das, worauf es ankommt, in Hellgrün.

```ignore
let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme::GREEN);
```

<!-- entry: c64_ui::Theme::TERMINAL en:af00b7946d237893 -->
Das übliche: Weiß, Cyan und Hellrot auf Schwarz, mit blauen Linien.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
// Back to it after another one.
terminal.set_theme(ui::Theme::TERMINAL);
```

<!-- entry: c64_ui::Theme::background en:f6e6a56ab9d97e74 -->
Der Bildschirm und sein Rahmen.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
// Dark blue behind everything.
terminal.set_theme(ui::Theme { background: Color::Blue, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::bar en:5fcd3da12213df1d -->
Die Titel der Menüs oben in der Aktionsleiste, die Menüs und der Name des Programms.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { bar: Color::Yellow, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::error en:69476f6bfb1eff53 -->
Was falsch ist: ein Wert, der sich nicht annehmen lässt, ein Befehl, den es nicht gibt.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { error: Color::Red, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::field en:b8bc0e5ab3438d6b -->
Wo die Leute tippen: Felder und die Befehlszeile.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { field: Color::Yellow, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::keys en:c79a6f5d1c80a48e -->
Die Funktionstasten unten.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { keys: Color::Cyan, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::label en:6cf3b07af3a1bb9f -->
Die Beschriftungen der Felder, mit ihren Punkten, und `Command ===>`.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { label: Color::White, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::line en:18fe1adee75f3682 -->
Die gestrichelte Linie unter der Leiste und die Rahmen von Menüs und Kästen.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { line: Color::DarkGray, ..ui::Theme::TERMINAL });
```

<!-- entry: c64_ui::Theme::message en:600772bfb7c1c8c8 -->
Was [`Terminal::say`] meldet.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { message: Color::LightGreen, ..ui::Theme::TERMINAL });
terminal.say("Saved.");
```

<!-- entry: c64_ui::Theme::note en:a5bf58c4703ab188 -->
Was [`Terminal::note`] schreibt: Tipps für die Leute an der Tastatur.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { note: Color::LightGreen, ..ui::Theme::TERMINAL });
terminal.note(3, 1, "Press F1 for help.");
```

<!-- entry: c64_ui::Theme::text en:55570e76c505ed27 -->
Was [`Terminal::text`] schreibt, und der Text in Kästen.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { text: Color::LightGray, ..ui::Theme::TERMINAL });
terminal.text(0, 1, "Articles . . . 1,284");
```

<!-- entry: c64_ui::Theme::title en:8d59fc9ca13f500f -->
Der Titel des Panels.

```ignore
# let mut terminal = ui::Terminal::open("Inventory");
terminal.set_theme(ui::Theme { title: Color::White, ..ui::Theme::TERMINAL });
terminal.window("Inventory - Main Panel");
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
