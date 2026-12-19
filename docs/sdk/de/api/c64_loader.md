<!-- c64_loader: deutsch -->
<!-- entry: c64_loader en:2970f22f3ed35e8a -->
Laden, während die Show weitergeht: Dateien von einer 1541 mit mehr als dem doppelten Tempo des
KERNALs, während Ihre Interrupts Musik spielen, den Bildschirm teilen und Sprites bewegen.

Mit dem Crate `c64` haben Sie es als `c64::loader`.

```ignore
# use c64::loader::Loader;
let mut loader = Loader::install()?;
let picture = mem::claim(10_003).into_slice(0);
let length = loader.load("sunset", picture)?;
drop(loader); // the drive is the DOS's again
# Ok::<(), disk::Error>(())
```

# Warum noch eine Art zu laden {#why-another-way-to-load}

[`file::load`](c64_kernal::file::load) des KERNALs funktioniert mit jedem Laufwerk, und das ist seine
Stärke. Aber es schafft 365 Bytes pro Sekunde, und der C64 muss dem Laufwerk in festen Zeiten
antworten: ein langer Interrupt im falschen Moment, und das Byte ist verloren. Eine Demo oder ein
Spiel, das seinen nächsten Level lädt, während die Musik spielt, braucht mehr.

Das Laufwerk ist ein eigener Computer (siehe [`c64_iec`]). [`Loader::install`] gibt ihm ein
Programm: 549 Bytes, die eine Datei im Verzeichnis finden, ihre Blöcke lesen und sie so über das
Kabel schicken, dass das Laufwerk auf den C64 wartet, nie umgekehrt. Interrupts auf dem C64 dürfen
jederzeit kommen und so lange dauern, wie sie wollen; die Bytes kommen dann nur etwas später.

# Gut zu wissen {#good-to-know}

- [`Loader::load`] funktioniert wie [`file::load`](c64_kernal::file::load): dieselben Namen,
  dieselben Fehler, PRG-Dateien, und die zwei Bytes der Adresse werden weggelassen.
- Solange der Loader installiert ist, ist er der Einzige auf dem Bus: Benutzen Sie währenddessen
  weder `file` noch `disk` noch `drive`, auch nicht mit einem anderen Laufwerk. Geben Sie den
  [`Loader`] zuerst frei (`drop`); das Laufwerk startet dann neu und gehört nach etwa einer Sekunde
  wieder dem DOS. Andere Laufwerke dürfen eingeschaltet bleiben.
- Nur die Laufwerke mit dem Computer der 1541 können ihn ausführen: die 1541 und 1541-II, die 1570
  und 1571. Bei anderen meldet [`Loader::install`] [`Error::WrongDrive`], und `file::load` ist der
  Weg.
- Ihre Interrupts dürfen die VIC-Bank mit `vic::set_bank` wechseln, während der Loader arbeitet.
  Schreiben sie `$DD00` selbst, dann nur die Werte 0 bis 3.
- Nachdem Sie die Diskette gewechselt haben, geben Sie den Loader frei und installieren ihn neu.

# Für Experten {#for-experts}

Das Programm des Laufwerks (`asm/drive.s`) liest über die Job-Warteschlange des DOS, sodass das DOS
die Blöcke liest und dekodiert und es erneut versucht, wenn ein Block schwer zu lesen ist. Der C64
(`asm/bus.s`) macht jede Flanke auf CLK, und das Laufwerk legt das nächste Bit innerhalb von 13 µs
auf DATA; der C64 liest es 20 Takte nach seiner Flanke. CLK und DATA werden mit dem Richtungsregister
`$DD02` geschaltet, sodass `$DD00` für die VIC-Bank frei bleibt. ATN wird nicht benutzt: Die anderen
Laufwerke am Bus merken nichts.

Gemessen in VICE mit einer echten 1541: 790 Bytes pro Sekunde (PAL; NTSC 758), der
KERNAL 365. Den größten Teil der Zeit eines Blocks braucht das DOS für das eigene Lesen: 50 bis
60 ms vom Job bis zum dekodierten Block. Mit den 60 ms der Übertragung ist der nächste Block einer
Datei, 10 Sektoren weiter auf der Diskette, gerade am Kopf vorbeigelaufen, und das Laufwerk wartet
fast eine ganze Umdrehung auf ihn. Warum das so ist und was schneller wäre: ADR 0061 im Repository.

<!-- entry: c64_loader::Loader en:00afc4da991feaf1 -->
Der Loader, installiert im gewählten Laufwerk. Wird er freigegeben (`drop`), bekommt das DOS das
Laufwerk zurück.

Solange es einen `Loader` gibt, führt das Laufwerk unser Programm statt seines DOS aus, und der
serielle Bus gehört dem Loader: Benutzen Sie nur [`load`](Loader::load), nicht `file`, `disk` oder
`drive`, auch nicht mit einem anderen Laufwerk. Geben Sie ihn zuerst frei; das dauert etwa eine
Sekunde (gemessen: 1,0 Millionen Takte), bis das DOS wieder antwortet.

Der `Loader` selbst ist ein Byte, die Nummer des Laufwerks: Das Programm liegt im eigenen Speicher
des Laufwerks.

```ignore
# use c64::loader::Loader;
let mut loader = Loader::install()?;
let mut level = [0u8; 2000];
let length = loader.load("level 2", &mut level)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_loader::Loader::device en:245a25550437afa5 -->
Die Nummer des Laufwerks, in dem der Loader ist: des Laufwerks, das bei
[`install`](Loader::install) [gewählt](c64_kernal::disk::select) war.

```ignore
# use c64::loader::Loader;
let loader = Loader::install()?;
println!("Loading from drive {}", loader.device());
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_loader::Loader::install en:95c635b3768cc6a7 -->
Installiert den Loader im [gewählten](c64_kernal::disk::select) Laufwerk: etwa 3,5 Sekunden (gemessen:
3,5 Millionen Takte bei PAL, 3,6 Millionen bei NTSC).

Es findet heraus, was für ein Laufwerk es ist ([`kind`](c64_iec::kind)), lässt es die Diskette neu
einlesen (`I`), schreibt das Programm in den Speicher des Laufwerks bei `$0500` (dafür geht die
meiste Zeit drauf, über den KERNAL), startet es und wartet, bis es antwortet. Einmal installieren,
dann so viele Dateien laden, wie Sie mögen.

[`Error::WrongDrive`], wenn es keine 1541, 1570 oder 1571 ist; dann ist
[`file::load`](c64_kernal::file::load) der Weg. [`Error::NoDrive`], wenn kein Laufwerk da ist oder
es dem Programm nicht antwortet.

```ignore
# use c64::loader::Loader;
match Loader::install() {
    Ok(_loader) => println!("fast"),
    Err(disk::Error::WrongDrive) => println!("the KERNAL's way"),
    Err(e) => println!("{e}"),
}
```

<!-- entry: c64_loader::Loader::load en:cadec219638c2e4d -->
Lädt eine Datei in `buffer` und gibt die Zahl der Bytes zurück, wie
[`file::load`](c64_kernal::file::load): für Dateien vom Typ PRG, deren erste zwei Bytes, eine
Adresse, weggelassen werden. `*` am Ende des Namens steht für den Rest.

[`Error::TooBig`], wenn sie nicht hineinpasst; `buffer` enthält dann ihren Anfang, und nichts
dahinter wird angerührt. [`Error::NotFound`], wenn es keine solche Datei gibt, und auch für eine
Datei mit einem anderen Typ als PRG (`file::load` liest diese). [`Error::BadName`] für einen Namen,
der nicht erlaubt ist; die anderen Fehler des Laufwerks wie bei `file::load`. Nach einem Fehler
bleibt der Loader installiert und kann die nächste Datei laden.

Er schafft 790 Bytes pro Sekunde (PAL; 758 bei NTSC), gemessen in VICE mit einer echten 1541,
während Ihre Interrupts weiterlaufen. Die meiste Zeit liest das Laufwerk; Ihr Programm
wartet hier nur, bis die ganze Datei in `buffer` ist.

```ignore
# use c64::loader::Loader;
# let mut loader = Loader::install()?;
let music = mem::claim(4096).into_slice(0);
let length = loader.load("music*", music)?;
# Ok::<(), disk::Error>(())
```
