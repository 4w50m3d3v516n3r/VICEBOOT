# Disketten und Dateien {#disks-and-files}

Eine Diskette der 1541 fasst 170 KB, mehr als doppelt so viel wie der Speicher des C64: Levels, Bilder, Musik,
Highscores, ganze Datenbanken. Diese Seite zeigt, wie Dateien auf eine Diskette kommen, wie Ihr Programm sie liest und
schreibt und wann Sie welchen Weg wählen.

## Eine Diskette mit Ihrem Programm {#a-disk-with-your-program}

`cargo c64 build --d64` macht `target/c64/<name>.d64`: eine Diskette mit Ihrem Programm darauf und den Dateien, die
Ihre `Cargo.toml` nennt:

```toml
[package.metadata.c64]
disk-name = "my game"            # up to 16 characters
disk-id = "26"

[[package.metadata.c64.files]]
path = "data/level1.bin"         # on the PC, seen from Cargo.toml
name = "level1"                  # on the disk

[[package.metadata.c64.files]]
path = "data/story.txt"
type = "text"                    # for File::read_line: the PC's line ends become the C64's
```

`cargo c64 run` legt die Diskette in Laufwerk 8 von VICE, sobald es Dateien für sie gibt. Eine Datei kann auf die
Diskette eines anderen Laufwerks gehen (`drive = 9`), und eine Diskette kann leer beginnen
(`[[package.metadata.c64.disks]]`); die ganze Liste steht in `cargo c64 build --help`.

## Laden und Speichern {#load-and-save}

[`file::load`] und [`file::save`] sind die zwei Zeilen, die die meisten Programme brauchen:

```rust
let mut count = [0u8];
match file::load("counter", &mut count) {
    Ok(_) => {}
    Err(file::Error::NotFound) => println!("No file yet: this is the first time."),
    Err(e) => println!("That didn't work: {e}."),
}
count[0] += 1;
file::replace("counter", &count)?; // save, and overwrite the old one
# Ok::<(), file::Error>(())
```

[start_counter](../../../c64-rs/c64-kernal/examples/start_counter.rs) zählt auf der Diskette, wie oft es gestartet
wurde. Das Laufwerk ist zuerst das, von dem Ihr Programm kam; [`disk::select`] wählt ein anderes. Ein Fehler ist ein
[`file::Error`], den Sie ausgeben können: „die Diskette ist voll“, „keine Diskette im Laufwerk“ und der Rest.

Dateien Byte für Byte oder Zeile für Zeile: [`File::open`], [`File::create`] und [`File::append`], mit `read`,
`read_line` und `write`. [`disk`] schickt dem Laufwerk seine Befehle: [`disk::delete`], [`disk::rename`],
[`disk::free_blocks`].

## Was auf der Diskette ist {#what-is-on-the-disk}

[`drive::Directory`] listet die Dateien auf, wie `LOAD"$",8` es tut:

```rust
let mut directory = drive::Directory::open()?;
while let Some(file) = directory.next()? {
    println!("{:4} {}", file.blocks, file.name);
}
println!("{} blocks free", directory.free_blocks());
# Ok::<(), disk::Error>(())
```

[`drive`] kann auch, was BASIC nicht kann: Karteien mit nummerierten Datensätzen ([`drive::Records`]), einzelne Blöcke
der Diskette ([`drive::Sectors`]) und Programme, die im eigenen Prozessor des Laufwerks laufen ([`drive::run`]).
[disk_list](../../../c64-rs/c64-iec/examples/disk_list.rs) findet die Laufwerke und listet eine Diskette auf;
[address_book](../../../c64-rs/c64-iec/examples/address_book.rs) führt Karteikarten mit Nummern.

## Ein Laufwerk ist ein Computer {#a-drive-is-a-computer}

Eine 1541 hat einen eigenen 6502, 2 KB RAM und ein ROM, das alles über Disketten weiß. Der C64 schickt ihr nur Sätze
über ein dünnes Kabel, den seriellen Bus, und das Laufwerk antwortet. Darum braucht ein Laufwerk nichts von Ihrem
Speicher, und darum ist es langsam: Der KERNAL bewegt etwa 365 Bytes in der Sekunde.

Alle Laufwerke hängen am selben Kabel, und nur eines kann zur selben Zeit sprechen. Während der C64 zuhört, sperrt er
immer wieder die Interrupts: Musik stolpert, und Raster-Effekte flimmern. Zwei Auswege:

- **Vorher laden**: alles am Anfang, dann beginnt die Vorstellung.
- **Der Loader**: [`loader::Loader`] schickt dem Laufwerk ein eigenes Programm, etwa 550 Bytes, das die Datei so über
  das Kabel schickt, dass es auf den C64 wartet, nie umgekehrt. Interrupts dürfen jederzeit kommen; die Bytes kommen
  dann nur etwas später. Er ist doppelt so schnell, 790 Bytes in der Sekunde, und die Musik spielt weiter:

```rust
use c64::loader::Loader;
let mut loader = Loader::install()?;
let picture = mem::claim(10_003).into_slice(0);
let length = loader.load("sunset", picture)?;
drop(loader); // the drive is the DOS's again
# Ok::<(), disk::Error>(())
```

Er funktioniert mit der 1541, 1541-II, 1570 und 1571; bei anderen Laufwerken sagt [`Loader::install`] das, und
`file::load` erledigt die Arbeit. [fast_picture](../../../c64-rs/c64-loader/examples/fast_picture.rs) lädt ein Bild,
während ein Interrupt die Farbe des Rahmens 50-mal in der Sekunde wechselt.

## Eine Datenbank {#a-database}

Kunden, ein Lager, eine Plattensammlung: [`data`] hält sie auf einem bis vier Laufwerken, findet und sortiert sie in
ein, zwei Sekunden und verliert nichts, wenn jemand den Stecker zieht. Sie beschreiben einen Datensatz als `struct`:

```rust
data::table! {
    /// Something we sell.
    struct Item in "items" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        pieces: u16,
        price: Money,
    }
}
```

und [`Database`] erledigt den Rest: `add`, `find`, `update`, `remove` und Listen, nach einem Index sortiert. [`Text`],
[`Money`] und [`Date`] sind Felder, wie ein Laden sie braucht. Der [Laden](../../../acceptance/shop/src/main.rs) aus
`acceptance/` ist ein ganzes Programm mit Artikeln, Kunden und Bestellungen auf zwei Laufwerken.

## Eine RAM-Disk {#a-ram-disk}

Eine [REU oder eine GeoRAM](memory.md#megabytes-more-an-reu-or-a-georam) kann auch eine Diskette sein, 10- bis 100-mal
so schnell wie eine 1541: Dateien mit Namen, ein Inhaltsverzeichnis, Laden und Speichern. [`expansion::ramdisk::RamDisk`] ist die
RAM-Disk für Ihr Programm:

```rust
let mut found = expansion::find().expect("an REU or a GeoRAM");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.save("level", 0x4000, 2048)?;
ram.load("level")?;
# Ok::<(), disk::Error>(())
```

Die Dateien bleiben, wenn Ihr Programm endet oder der C64 zurückgesetzt wird; nur Ausschalten löscht sie.
[`expansion::ramdisk::RamDisk::copy_to_drive`] bringt eine Datei auf eine echte Diskette, und
[`expansion::ramdisk::RamDisk::copy_from_drive`] holt eine von dort.

**Die RAM-Disk als Laufwerk.** [`expansion::ramdisk::RamDisk::install_drive`] macht sie zu einem Laufwerk des KERNAL, zum
Beispiel Gerät 12. Dann funktionieren `LOAD"GAME",12`, `SAVE`, `OPEN 2,12,2,"NOTES,S,W"`, `PRINT#` und der Fehlerkanal
15 wie bei einer 1541: aus BASIC, aus jedem Programm, das den KERNAL benutzt, und aus [`file`] und [`disk`] nach
`disk::select(12)`. Ein LOAD von 8.000 Bytes dauert mit einer REU eine Fünfzehntelsekunde. Der Code des Laufwerks liegt
bei `$CE00`–`$CFFF`; Ihr Programm hält diesen Bereich also frei.

**Eine Datenbank auf der RAM-Disk.** [`Database::open_on_ram_disk`] legt eine Datenbank dort ab. Wie auf einer Diskette
übersteht sie ein Programm, das mitten im Schreiben stehen bleibt. Das Öffnen dauert 0,04 Sekunden statt 3 auf einer
1541, das Schließen 0,16 statt 17. Kopieren Sie sie auf eine Diskette, bevor Sie ausschalten.

## Ein echtes Diskettenlaufwerk {#a-real-floppy-drive}

Ihr Programm kann einer echten 1541 begegnen, ganz ohne C64. VICEBOOT, der startfähige C64, zu dem dieses SDK
gehört, nimmt ein Diskettenlaufwerk an einem USB-Adapter (XU1541, ZoomFloppy) als Laufwerk 8 des C64, und
`cargo c64 run --target <Adresse>` schickt Ihr Programm wie immer dorthin. Dann dreht sich eine echte Diskette,
mit dem Geräusch und der Geduld eines echten Laufwerks. In VICEBOOTs Menü (F12, *Real floppy drive (USB)*) gibt
es zwei Wege, und welcher passt, hängt davon ab, was Ihr Programm benutzt:

| Weg | Wofür | Geschwindigkeit |
|---|---|---|
| *Use the real drive as drive 8* | alles, was das Laufwerk über das KERNAL fragt: [`file`], [`disk`], [`drive::Records`], [`drive::Sectors`], [`data`] | 1,1 Sekunden je Block, gemessen mit einem XU1541 (ein C64: 0,6) |
| *Emulated 1541 on the floppy* | Programme mit einem eigenen Protokoll auf dem Kabel: [`loader::Loader`] und [`drive::run`] mit einem Programm, das selbst über das Kabel antwortet | jede Spur wird geholt, wenn sie zum ersten Mal gebraucht wird |

Warum zwei? Ein USB-Adapter antwortet in Millisekunden, und die Bits des Laders werden in Mikrosekunden gezählt:
Sie können nicht durch USB reisen. Auf dem zweiten Weg ist VICEs emulierte 1541 das Laufwerk, mit dem Ihr Programm
spricht, in voller Geschwindigkeit, und das echte Laufwerk reicht nur Blöcke herüber und nimmt sie zurück. Wenn
Sie dort die Diskette wechseln, drücken Sie F11.

Bisher ist das mit BASIC-Programmen und Spielen gelaufen, in jedem Testlauf mit simulierten Adaptern und mit
einem echten XU1541 an einer 1541; Programme dieses SDK sind an einem echten Laufwerk noch nicht ausprobiert.
Die ganze Geschichte steht in VICEBOOTs README.

## Dateien auf dem PC {#files-on-the-pc}

Die Laufwerke von VICE können statt einer Diskette auch ein Ordner Ihres PCs sein: in seinen Einstellungen unter
*Peripheral devices*, *Drive*, *File system device*. Praktisch, während Sie etwas ausprobieren; ein echter C64 kann
dasselbe mit einem SD-Karten-Adapter.
