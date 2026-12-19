<!-- c64_iec: deutsch -->
<!-- entry: c64_iec en:b22646550b55344d -->
Mehr aus einem Diskettenlaufwerk: was auf der Diskette ist, Karteien, einzelne Blöcke und der
Computer im Laufwerk.

Zum Speichern und Laden genügt [`file`](c64_kernal::file). Dieses Modul ist für Programme, die mehr
mit Disketten machen:

| Sie wollen | Schauen Sie hier |
|---|---|
| zeigen, was auf einer Diskette ist, jemanden eine Datei wählen lassen | [`Directory`] |
| eine Kartei führen: Adressen, einen Lagerbestand, Kunden | [`Records`] |
| wissen, welche Laufwerke es gibt und was sie sind | [`all`], [`kind`] |
| einzelne Blöcke der Diskette lesen und schreiben | [`Sectors`] |
| in den Speicher des Laufwerks schauen oder dort ein Programm ausführen | [`read_memory`], [`write_memory`], [`run`] |

Alles hier benutzt das Laufwerk, das [gewählt](c64_kernal::disk::select) ist, so wie `file`: anfangs
das, von dem Ihr Programm kam. Was geöffnet ist, bleibt bei seinem Laufwerk; ein Programm kann also
mit mehreren gleichzeitig arbeiten.

```ignore
let mut directory = drive::Directory::open()?;
while let Some(file) = directory.next()? {
    println!("{:4} {}", file.blocks, file.name);
}
println!("{} blocks free", directory.free_blocks());
# Ok::<(), disk::Error>(())
```

# Ein Laufwerk ist ein Computer {#a-drive-is-a-computer}

Eine 1541 hat einen eigenen 6502, wie der C64, mit 2 KB RAM und einem ROM, das alles über Disketten
weiß. Der C64 schickt ihr nur Sätze über ein dünnes Kabel, den seriellen Bus, und das Laufwerk
antwortet. Darum braucht ein Laufwerk nichts von Ihrem Speicher, und darum ist es so langsam: etwa
400 Bytes pro Sekunde.

Alle Laufwerke hängen am selben Kabel, und nur eines kann gleichzeitig reden. Zwei Laufwerke geben
Ihnen doppelt so viel Platz, aber nicht das doppelte Tempo.

Das meiste hier sind die eigenen Befehle des Laufwerks, geschickt über seinen Kanal 15 (das Handbuch
des Laufwerks listet sie auf): `M-R` und `M-W` lesen und schreiben seinen Speicher, `M-E` führt dort
ein Programm aus, `U1` und `U2` lesen und schreiben einen Block, `P` geht zu einer Karte einer
Kartei. Die Funktionen hier schicken sie, lesen die Antwort des Laufwerks und machen daraus einen
[`Error`](c64_kernal::disk::Error).

Während der C64 einem Laufwerk zuhört, setzen die Interrupts immer wieder aus: siehe „Gut zu wissen"
in [`file`](c64_kernal::file).

<!-- entry: c64_iec::Directory en:06783979e2f72cff -->
Die Liste der Dateien auf einer Diskette, eine nach der anderen: was `LOAD"$",8` in BASIC zeigt,
als Daten für Ihr Programm.

Das Laufwerk schickt das Verzeichnis, als wäre es ein BASIC-Programm, eine Zeile für jede Datei;
`Directory` liest es mit [`next`](Directory::next) zeilenweise, 32 Bytes auf einmal, und braucht
deshalb für beliebig viele Dateien dasselbe kleine Stück Ihres Speichers. Währenddessen ist es eine
geöffnete Datei im Laufwerk: eine der drei, für die eine 1541 Platz hat.

```ignore
let mut directory = drive::Directory::open()?;
println!("On the disk \"{}\":", directory.title());
while let Some(file) = directory.next()? {
    println!("{:3} {} {}", file.blocks, file.name, file.kind);
}
println!("{} blocks free", directory.free_blocks());
# Ok::<(), disk::Error>(())
```

Solange es geöffnet ist, öffnen oder löschen Sie keine Dateien im selben Laufwerk: Die Reihenfolge
auf der Diskette kann sich darunter ändern. Lassen Sie die Liste zu Ende gehen (oder die Variable
verschwinden), und tun Sie dann, wofür sie gedacht war.

<!-- entry: c64_iec::Directory::free_blocks en:73899a695f479199 -->
Wie viele Blöcke zu 254 Bytes frei sind. Das Laufwerk sagt es am Ende der Liste: Vorher ist dies 0.
[`disk::free_blocks`](c64_kernal::disk::free_blocks) ist für alle, die nur das wissen wollen.

```ignore
let mut directory = drive::Directory::open()?;
while directory.next()?.is_some() {}
println!("{} blocks free", directory.free_blocks());
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Directory::matching en:3f4653c32f401b89 -->
Nur die Dateien, deren Name so beginnt: `"level*"`. Das Laufwerk wählt aus, darum ist das schneller
als die ganze Liste. Ohne `*` nur die Datei mit genau diesem Namen.

[`Error::BadName`] für einen Namen, der nicht erlaubt ist (`?` ist so einer); andere Fehler wie bei
[`open`](Directory::open).

```ignore
let mut levels = drive::Directory::matching("level*")?;
while let Some(level) = levels.next()? {
    println!("{}", level.name);
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Directory::next en:d7487587170788c2 -->
Die nächste Datei, `None` am Ende und auch danach. Die Dateien kommen in der Reihenfolge des
Verzeichnisses auf der Diskette.

Jeder Aufruf liest die nächste Zeile vom Laufwerk, über den seriellen Bus: Währenddessen setzen die
Interrupts immer wieder aus (siehe „Gut zu wissen" in [`file`](c64_kernal::file)).
[`Error::ReadError`], wenn die Diskette oder das Kabel versagt.

```ignore
let mut directory = drive::Directory::open()?;
while let Some(file) = directory.next()? {
    println!("{}", file.name);
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Directory::open en:3cacaf0bd138d472 -->
Das ganze Verzeichnis der Diskette im [gewählten](c64_kernal::disk::select) Laufwerk. Es öffnet es
und liest seine erste Zeile, den [`title`](Directory::title) der Diskette; [`next`](Directory::next)
liefert die Dateien.

[`Error::NoDrive`], wenn das Laufwerk nicht da ist; andere wie bei
[`File::open`](c64_kernal::file::File::open), und [`Error::ReadError`], wenn es kein Verzeichnis
zu lesen gibt.

```ignore
let mut directory = drive::Directory::open()?;
let mut n = 0;
while directory.next()?.is_some() {
    n += 1;
}
println!("{n} files");
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Directory::title en:dc42f8561d04e1f5 -->
Der Name der Diskette, wie ihn die erste Zeile ihres Verzeichnisses zeigt, ohne die Leerzeichen am
Ende.

```ignore
println!("This is \"{}\"", drive::Directory::open()?.title());
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Entry en:a98c87e0e6428398 -->
Eine Datei in einem [`Directory`], von [`Directory::next`]: was ihre Zeile im Verzeichnis sagt.

```ignore
let mut directory = drive::Directory::open()?;
while let Some(file) = directory.next()? {
    if file.kind == drive::FileKind::Seq && file.finished {
        println!("A text: {}", file.name);
    } else if file.blocks > 100 && !file.locked {
        println!("{} is big, and can be deleted", file.name);
    }
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Entry::blocks en:997590acf23c2a04 -->
Ihre Größe in Blöcken zu 254 Bytes, wie das Verzeichnis sagt.

<!-- entry: c64_iec::Entry::finished en:0f93dce2e34c7bba -->
`false`: Sie hat einen `*` im Verzeichnis, weil sie geöffnet ist oder nie geschlossen wurde. Siehe
[`Error::Unfinished`](c64_kernal::disk::Error::Unfinished).

<!-- entry: c64_iec::Entry::kind en:b3a2e9d6952e1e65 -->
Was für eine Datei es ist.

<!-- entry: c64_iec::Entry::locked en:b19a89afab6e65e5 -->
Sie hat ein `<` im Verzeichnis: Das Laufwerk löscht sie nicht.

<!-- entry: c64_iec::Entry::name en:48e74576c62f0bbb -->
Wie sie heißt. [`Name::as_str`] gibt den Namen an [`File::open`](c64_kernal::file::File::open)
und die anderen weiter.

<!-- entry: c64_iec::FileKind en:7062028503bbced4 -->
Die Art einer Datei in einem [`Directory`]. Sie ist nur ein Name für das, was darin ist; `Rel` ist
die eine, die das Laufwerk anders behandelt. Geben Sie sie mit `{}` aus, dann erscheinen die drei
Buchstaben, die das Verzeichnis zeigt, etwa `PRG`.

```ignore
use c64::drive::FileKind;
let what = |kind| match kind {
    FileKind::Prg => "a program",
    FileKind::Seq => "a text or data",
    FileKind::Rel => "a card index",
    FileKind::Usr => "somebody's own",
    FileKind::Del => "a line, only to look at",
    FileKind::Other => "a folder perhaps",
};
println!("{}", what(FileKind::Prg));
```

<!-- entry: c64_iec::FileKind::Del en:a61c921cc9879c2c -->
`DEL`: nichts; man zeichnet damit Linien in Verzeichnisse.

<!-- entry: c64_iec::FileKind::Other en:0328b6085f76ca52 -->
Alles andere: Partitionen einer 1581 (`CBM`), Ordner eines SD2IEC (`DIR`).

<!-- entry: c64_iec::FileKind::Prg en:6d162f7b64bf239c -->
`PRG`: Programme, und was [`file::save`](c64_kernal::file::save) schreibt.

<!-- entry: c64_iec::FileKind::Rel en:08c508bbc197eae1 -->
`REL`: Datensätze gleicher Größe, eine Kartei ([`Records`](crate::Records)).

<!-- entry: c64_iec::FileKind::Seq en:837144a8a3f20b93 -->
`SEQ`: Texte und Daten, von [`File::create`](c64_kernal::file::File::create).

<!-- entry: c64_iec::FileKind::Usr en:82d6c76c76367cd6 -->
`USR`: was immer ihr Programm will.

<!-- entry: c64_iec::Kind en:80bd608148d80997 -->
Was ein Laufwerk ist, von [`kind`]. Geben Sie es mit `{}` aus, dann erscheint sein Name, etwa
„1541".

Es zählt für das, was ein Laufwerk über Dateien hinaus kann: [`run`](crate::run) braucht ein
Laufwerk mit eigenem Prozessor, `c64::loader` eines mit dem der 1541 (eine 1541, 1570 oder 1571).

```ignore
use c64::drive::Kind;
match drive::kind(8)? {
    Kind::C1581 => println!("Room for 790 KB"),
    Kind::C1571 => println!("It can use both sides of a disk"),
    Kind::C1540 | Kind::C1541 | Kind::C1570 => println!("One side, 166 KB"),
    Kind::Sd2Iec => println!("No disk at all: a memory card"),
    Kind::Other => println!("Something else"),
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Kind::C1540 en:3a416102225b64e4 -->
Die 1540, gebaut für den VC-20. Sie ist zu schnell für einen C64 und hängt bei allem, auch bei
[`kind`], außer der Bildschirm ist aus: `vic::CONTROL1.write(vic::Control1::empty())`.

<!-- entry: c64_iec::Kind::C1541 en:600ec6e19f041166 -->
Die 1541, auch die 1541-II: das übliche Laufwerk des C64. Die Laufwerke einer 1541 Ultimate und der
meisten Emulatoren sagen das ebenfalls, weil sie alles so machen wie eine 1541.

<!-- entry: c64_iec::Kind::C1570 en:b025b96c87fcda60 -->
Die 1570: eine 1571 mit einem Kopf.

<!-- entry: c64_iec::Kind::C1571 en:7a580d891dcc390b -->
Die 1571, für beide Seiten einer Diskette.

<!-- entry: c64_iec::Kind::C1581 en:dbf68ae6943e0ea7 -->
Die 1581, für kleine Disketten von 3 1/2 Zoll.

<!-- entry: c64_iec::Kind::Other en:bd194a3cd8403476 -->
Es antwortet, aber mit einem ROM, das [`kind`] nicht kennt, zum Beispiel JiffyDOS.

<!-- entry: c64_iec::Kind::Sd2Iec en:dca6f4473d273fc3 -->
Ein SD2IEC oder uIEC: Dateien auf einer Speicherkarte. Es hat keinen Prozessor für Ihre Programme
([`run`](crate::run)).

<!-- entry: c64_iec::Name en:29217b74cf1e7dec -->
Der Name einer Datei oder einer Diskette, bis zu 16 Zeichen, aus einem [`Directory`]. Geben Sie ihn
aus, oder geben Sie [`as_str`](Self::as_str) an eine Funktion weiter. `{:16}` füllt ihn mit
Leerzeichen auf, für Spalten.

Er steht im `Name` selbst, 17 Bytes, sodass ein [`Entry`] weiterleben kann, nachdem das Verzeichnis
geschlossen ist.

```ignore
let mut directory = drive::Directory::matching("level*")?;
if let Some(first) = directory.next()? {
    drop(directory);
    let mut level = File::open(first.name.as_str())?;
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Name::as_str en:9535f7f724eaabb9 -->
Der Name für Funktionen wie [`File::open`](c64_kernal::file::File::open).

Grafikzeichen sind zu `?` geworden, und mit SHIFT getippte Buchstaben zu Großbuchstaben; Dateien
mit solchen Namen lassen sich auflisten, aber nicht unter diesem Namen öffnen.

```ignore
let mut directory = drive::Directory::open()?;
while let Some(file) = directory.next()? {
    if file.name.as_str().starts_with("level") {
        println!("{}", file.name);
    }
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Records en:746538fa3f486221 -->
Eine Kartei auf Diskette: Karten gleicher Größe, nummeriert ab 1. Lesen oder schreiben Sie jede
davon, ohne die anderen anzurühren.

Eine Adressliste, ein Lagerbestand, Highscores: In einer normalen [`File`] müssten Sie alles von
Anfang an lesen, um an den letzten Eintrag zu kommen, und alles neu schreiben, um einen zu ändern.
Hier geht das Laufwerk direkt zu Karte 250. Der C64 nennt das eine **relative Datei**, REL im
Verzeichnis.

Das Laufwerk macht die Arbeit: Es weiß, in welchem Block jede Karte liegt (aus zusätzlichen Blöcken
der Datei, den Side-Sektoren), und der Befehl `P` geht zu einer Karte. Ihr Programm braucht nur
Speicher für die Karte, die es liest oder schreibt.

Gemessen an einer 1541 in VICE, mit Karten von 37 Bytes: Eine Karte an einer zufälligen Stelle zu
lesen dauert etwa 0,8 Sekunden, die nächste Karte der Reihe nach 0,13 bis 0,16 Sekunden, eine zu
schreiben 0,9 bis 1 Sekunde.

```ignore
// 30 bytes per card. Makes the file if there is none.
let mut friends = drive::Records::open("friends", 30)?;
friends.write(7, b"Ada, London")?;

let mut card = [0; 30];
if friends.read(7, &mut card)? {
    println!("{}", core::str::from_utf8(&card).unwrap_or("?"));
} else {
    println!("Card 7 is empty");
}
friends.close()?;
# Ok::<(), disk::Error>(())
```

# Gut zu wissen {#good-to-know}

- **Nummer 1 ist die erste.** Eine solche Datei darf 720 Blöcke haben, mehr als eine Diskette der 1541 fasst (664 frei):
  Sie kann also die ganze Diskette füllen, etwa 5.500 Karten zu 30 Bytes.
- **Schreiben Sie die letzte Karte zuerst**, wenn Sie wissen, wie viele es werden. Das Laufwerk legt
  alle Karten bis dorthin auf einmal an; das dauert eine Weile, aber dann gehört der Platz Ihnen,
  und jede neue Karte geht schnell.
- **Die Datei wächst nur, solange nichts anderes geöffnet ist** im selben Laufwerk. Sonst liefert
  `write` für eine Karte hinter der letzten [`Error::TooManyFiles`] und ändert nichts. Jede Karte
  dauert dann etwas länger: Das Laufwerk schreibt zuerst die Blöcke der anderen Datei fertig, weil
  eine 1541 sonst hängen bleiben kann.
- **Öffnen Sie sie zuerst**, vor jeder anderen Datei im selben Laufwerk: Sie braucht drei der vier
  Puffer einer 1541. Sonst bekommen Sie [`Error::TooManyFiles`]. Eine normale Datei, ein
  [`Directory`](crate::Directory) oder [`Sectors`](crate::Sectors) passen daneben, eine zweite
  Kartei nicht. Mit zwei Laufwerken kann jedes seine eigene haben.
- **Eine Karte, die mit dem Byte 255** (`$FF`) beginnt und dahinter nur Nullen hat, gilt als leer:
  So kennzeichnet das Laufwerk neue Karten. Wenn Sie von jeder Karte nur ein Byte lesen, sehen alle,
  die mit 255 beginnen, leer aus.

<!-- entry: c64_iec::Records::close en:eadf63282604b7eb -->
Schließt die Datei und sagt, ob alles auf der Diskette ist: Das Laufwerk schreibt jetzt die Karten,
die es noch in seinem Speicher hat. Ohne `close` wird die Datei geschlossen, wenn die Variable
verschwindet, und ein Fehler geht verloren.

```ignore
let mut friends = drive::Records::open("friends", 30)?;
friends.write(1, b"Grace, New York")?;
friends.close()?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Records::open en:81fddd902e12a779 -->
Öffnet die Kartei mit diesem Namen oder legt eine neue an, im [gewählten](c64_kernal::disk::select)
Laufwerk. `size`: die Bytes einer Karte, 1 bis 254, aber nicht 42, 58 oder 63: Als Zeichen sind
das `*`, `:` und `?`, und eine 1541 hält sie für einen Teil des Namens.

[`Error::RecordSize`]: Es gibt eine Datei mit diesem Namen, aber ihre Karten haben eine andere Größe.
[`Error::WrongType`]: Sie ist keine Kartei.
[`Error::TooManyFiles`]: In diesem Laufwerk ist schon etwas geöffnet.
[`Error::BadName`]: Der Name ist nicht erlaubt (hier kein `*`).

Bricht ab, wenn `size` 0, 255, 42, 58 oder 63 ist.

```ignore
let mut stock = drive::Records::open("stock", 64)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Records::read en:4fc311608a6842d0 -->
Liest Karte `number` in `buffer`. `false`: Niemand hat sie bisher geschrieben, oder sie liegt hinter
der letzten Karte der Datei; dann enthält der Puffer nur Nullen.

Was am Ende einer Karte fehlt, wird mit Nullen aufgefüllt. Ist der Puffer kleiner als die Karte,
bekommen Sie ihren Anfang. Ein leerer Puffer liest nichts und liefert `false`.

Bricht ab, wenn `number` 0 ist: Die erste Karte ist Nummer 1.

```ignore
let mut scores = drive::Records::open("scores", 4)?;
let mut score = [0; 4];
for number in 1..=10 {
    if scores.read(number, &mut score)? {
        println!("{number}: {}", u32::from_le_bytes(score));
    }
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Records::room en:9f44cc647cb7139e -->
Für wie viele Karten die Datei jetzt Platz hat. Das können ein paar mehr sein als die höchste
geschriebene Nummer, weil die Datei aus ganzen Blöcken besteht.

Das Laufwerk weiß es nicht, also probiert diese Funktion Nummern aus, einige Sekunden lang (4,5 bei
150 Karten). Schreiben Sie besser die Zahl Ihrer Karten auf Karte 1.

```ignore
let mut friends = drive::Records::open("friends", 30)?;
println!("room for {}", friends.room()?);
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Records::size en:daf7b748bc082370 -->
Die Bytes einer Karte: die `size`, die [`open`](Records::open) bekommen hat. Fragt nicht das
Laufwerk.

```ignore
let friends = drive::Records::open("friends", 30)?;
println!("{} bytes", friends.size()); // 30
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Records::write en:0bec7e8d09d9d29a -->
Schreibt Karte `number`. Ist es die erste mit einer so hohen Nummer, wächst die Datei.

`data` darf kürzer sein als eine Karte: Der Rest wird zu Nullen.

Das Laufwerk sammelt kleine Karten, bis ein Block voll ist oder Sie zu einem anderen gehen. Füllt
diese Karte ihren Block, wartet `write`, bis der Block wirklich auf der Diskette ist, und lässt das
Laufwerk es wiederholen, wenn etwas schiefging. [`close`](Records::close) kümmert sich um den Rest,
vergessen Sie es also nicht.

[`Error::DiskFull`]: Für diese Nummer ist kein Platz; alles andere ist wie vorher.
[`Error::TooManyFiles`]: Die Datei muss für diese Nummer wachsen, und in diesem Laufwerk ist etwas
anderes geöffnet.
[`Error::WriteProtected`], [`Error::ReadError`]: Das Laufwerk hat es mehrmals versucht.

Bricht ab, wenn `data` länger ist als eine Karte ([`size`](Records::size)) oder wenn `number` 0
ist: Die erste Karte ist Nummer 1.

```ignore
let mut scores = drive::Records::open("scores", 4)?;
scores.write(1, &1000u32.to_le_bytes())?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Sectors en:8b266c071fd242d7 -->
Die Blöcke einer Diskette, ohne Dateien: für Diskettenwerkzeuge und für Programme mit einer eigenen
Ordnung.

Eine Diskette hat Ringe, die **Spuren**, und jede davon hat **Sektoren** zu 256 Bytes. Auf einer
1541 gibt es 35 Spuren, ab 1 gezählt, mit 21 Sektoren außen und 17 innen, ab 0 gezählt. Auf Spur 18
liegt das Verzeichnis.

```ignore
// The disk's name stands in track 18, sector 0, from byte 144 on.
let mut block = [0; 256];
drive::Sectors::open()?.read(18, 0, &mut block)?;
# Ok::<(), disk::Error>(())
```

**Vorsicht:** [`write`](Self::write) fragt niemanden. Liegt dort eine Datei, wird sie beschädigt.
Belegen Sie Blöcke zuerst mit [`allocate`](Self::allocate), oder benutzen Sie eine eigene Diskette.

Solange es geöffnet ist, braucht es einen der wenigen Puffer des Laufwerks: Zwei Dateien oder eine
[`Records`](crate::Records) passen daneben.

Es arbeitet mit den Befehlen des Laufwerks für einzelne Blöcke: `U1` liest einen Block in den
Puffer des Laufwerks, `U2` schreibt ihn, `B-A` und `B-F` belegen einen Block in der Liste der
freien Blöcke der Diskette (der BAM, auf der Spur des Verzeichnisses) und geben ihn wieder frei.

<!-- entry: c64_iec::Sectors::allocate en:af8712fb348a3227 -->
Belegt diesen Block oder den nächsten freien dahinter, sodass dort keine Datei abgelegt wird.
Liefert Spur und Sektor des Blocks, den Sie bekommen haben.

[`Error::DiskFull`]: Von dort an ist keiner frei. Die Spur mit dem Verzeichnis wird ausgelassen.

`disk::command("v")` („validate") gibt alle Blöcke frei, die zu keiner Datei gehören: Sagen Sie
den Leuten, dass sie es auf Ihrer Diskette nicht benutzen sollen.

```ignore
let mut sectors = drive::Sectors::open()?;
let (track, sector) = sectors.allocate(1, 0)?; // from the beginning of the disk
println!("mine: {track}, {sector}");
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Sectors::close en:27561a4ca3120605 -->
Beendet die Arbeit. Erst dann steht die Liste der freien Blöcke auf der Diskette, mit den
Änderungen von [`allocate`](Self::allocate) und [`free`](Self::free). Ohne `close` wird geschlossen,
wenn die Variable verschwindet, und ein Fehler geht verloren.

```ignore
let mut sectors = drive::Sectors::open()?;
sectors.allocate(1, 0)?;
sectors.close()?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Sectors::free en:9c1bca388268e1a0 -->
Gibt einen Block zurück, den [`allocate`](Self::allocate) belegt hat.

```ignore
let mut sectors = drive::Sectors::open()?;
let (track, sector) = sectors.allocate(1, 0)?;
sectors.free(track, sector)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Sectors::open en:5f09349110256fce -->
Macht sich bereit, mit den Blöcken der Diskette im [gewählten](c64_kernal::disk::select) Laufwerk
zu arbeiten: Es öffnet einen Puffer im Laufwerk (die Datei `#`) und findet mit
[`kind`](crate::kind) heraus, auf welcher Spur das Verzeichnis liegt (18, bei einer 1581 40), eine
Viertelsekunde.

[`Error::TooManyFiles`], wenn das Laufwerk keinen Puffer mehr frei hat, [`Error::NoDrive`], wenn es
nicht da ist.

```ignore
let mut sectors = drive::Sectors::open()?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Sectors::read en:1193c4a9694acc92 -->
Liest einen Block, in etwa einer Sekunde: Das Laufwerk liest ihn in seinen Puffer und schickt dann
die 256 Bytes.
[`Error::NoSuchBlock`]: Die Diskette hat keine solche Spur oder keinen solchen Sektor.
[`Error::ReadError`]: Der Block lässt sich nicht lesen.

```ignore
let mut sectors = drive::Sectors::open()?;
let mut block = [0; 256];
sectors.read(1, 0, &mut block)?;
println!("begins with {:?}", &block[..4]);
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::Sectors::write en:aec8e21b273a745f -->
Schreibt einen Block, egal, was dort war: Die 256 Bytes gehen in den Puffer des Laufwerks, dann
schreibt das Laufwerk ihn auf die Diskette. Er markiert den Block nicht als belegt: Das tut
[`allocate`](Self::allocate).

[`Error::NoSuchBlock`]: Die Diskette hat keine solche Spur oder keinen solchen Sektor.
[`Error::WriteProtected`]: Die Diskette ist schreibgeschützt.

```ignore
let mut sectors = drive::Sectors::open()?;
let (track, sector) = sectors.allocate(1, 0)?;
sectors.write(track, sector, &[0x55; 256])?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::all en:19cf7dc8cf43d195 -->
Die Nummern der Laufwerke, die da und eingeschaltet sind, von 8 bis 11, die kleinste zuerst.

Sie fragt jede Nummer mit [`disk::is_there`](c64_kernal::disk::is_there) ab, wenn die Schleife bei
ihr ankommt. Das liest auch die Meldung jedes Laufwerks, eine Meldung, die noch wartete, ist danach
also weg.

```ignore
for n in drive::all() {
    println!("Drive {n}: {}", drive::kind(n)?);
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::kind en:43fa20d44fc2f1b3 -->
Was das Laufwerk mit dieser Nummer ist.

Es dauert eine Viertelsekunde und stört nichts: Dateien bleiben geöffnet. (Viele Programme schicken
`UI`, um es herauszufinden. Das setzt eine 1541 zurück.)

Wie: zuerst der Befehl `X?`, auf den nur ein SD2IEC mit seinem Namen antwortet (die anderen sagen
„syntax error"). Dann liest es mit `M-R` vier Bytes aus dem ROM des Laufwerks, dort, wo die Laufwerke
von Commodore ihren Namen haben: bei `$E5C4` („1541", „1570", „1571" oder „V170" in einer 1540) und
bei `$A6E7` („1581"). [`Kind::Other`], wenn keins passt.

[`Error::NoDrive`](c64_kernal::disk::Error::NoDrive), wenn es kein Laufwerk mit dieser Nummer gibt.

```ignore
if drive::kind(9)? == drive::Kind::C1541 {
    println!("A 1541 is number 9");
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::read_memory en:ba6333e7009fcc45 -->
Liest aus dem Speicher des Laufwerks, RAM, ROM oder Chips, in `buffer`: so viele Bytes, wie er
fasst, ab `address`. Sie benutzt das [gewählte](c64_kernal::disk::select) Laufwerk.

Sie schickt den Befehl `M-R` des Laufwerks für jedes Stück von bis zu 32 Bytes (das Laufwerk zählt
nur innerhalb einer Page von 256 Bytes, also endet ein Stück auch dort). [`Error::NoDrive`], wenn
das Laufwerk nicht da ist, [`Error::ReadError`], wenn die Bytes nicht kommen.

```ignore
// Byte 3 of its zero page in a 1541: the job for buffer 3.
let mut job = [0];
drive::read_memory(0x0003, &mut job)?;
# Ok::<(), disk::Error>(())
```

256 Bytes dauern fast eine Sekunde.

Der Speicher einer 1541: das RAM von `$0000` bis `$07FF`, ihre Chips (zwei VIA 6522) bei `$1800` und
`$1C00`, das ROM ab `$C000`.

<!-- entry: c64_iec::run en:786efa34b7b4c88c -->
Lässt das Laufwerk den Maschinencode an dieser Adresse seines Speichers ausführen, mit dem Befehl
`M-E`. Er muss mit RTS enden, und das Laufwerk muss eines mit einem 6502 sein (siehe
[`kind`](crate::kind)); legen Sie ihn vorher mit [`write_memory`] dort ab.

Der C64 wartet, bis das Programm beendet ist, und fragt dann nach der Meldung des Laufwerks: Ein
Programm kann eine hinterlassen. [`Error::NoDrive`], wenn das Laufwerk nicht da ist.

```ignore
// A short one for the 1541: the LED on. (LDA $1C00, ORA #8, STA $1C00, RTS)
drive::write_memory(0x0500, &[0xAD, 0x00, 0x1C, 0x09, 0x08, 0x8D, 0x00, 0x1C, 0x60])?;
drive::run(0x0500)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_iec::write_memory en:0ebe17e7c672b79e -->
Schreibt in den Speicher des Laufwerks. Für Programme, die dort laufen sollen ([`run`]), oder um zu
ändern, wie das Laufwerk arbeitet. 256 Bytes dauern fast eine Sekunde. Sie benutzt das
[gewählte](c64_kernal::disk::select) Laufwerk.

Sie schickt den Befehl `M-W` des Laufwerks für jedes Stück von bis zu 32 Bytes und fragt nach jedem
nach der Meldung des Laufwerks. [`Error::NoDrive`], wenn das Laufwerk nicht da ist.

```ignore
// For 1541s: look five times for a block that can't be read, and don't rattle.
drive::write_memory(0x006A, &[0x85])?;
# Ok::<(), disk::Error>(())
```

Das falsche Byte an der falschen Stelle, und das Laufwerk hängt, bis Sie es aus- und wieder
einschalten. In einer 1541 ist `$0500` bis `$05FF` ein guter Platz für ein Programm, solange nicht
mehr als eine Datei geöffnet ist.
