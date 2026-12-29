# VICEBOOT

**Ein PC, der direkt als Commodore 64 startet.** VICEBOOT ist ein kleines Betriebssystem für
x86-64-PCs, das den C64-Emulator [VICE](https://vice-emu.sourceforge.io) (x64sc) direkt von einem
USB-Stick startet: kein Windows, kein Linux, keine Installation. Etwa zwei Sekunden nach dem
Einschalten erscheint `READY.`, und Sie tippen auf der PC-Tastatur wie auf einem C64.

*English version: [README.md](README.md)*

![Der C64-Startbildschirm unter VICEBOOT](docs/images/c64-ready.png)

*Zwei Sekunden nach dem Einschalten: der C64-Startbildschirm (Bildschirmfotos aus den
automatischen Tests, QEMU mit 1280×800).*

> **Wichtig: VICEBOOT enthält die Commodore-ROMs nicht.** Sie kopieren sie selbst aus dem
> kostenlosen VICE-Download für Windows auf den Stick. Das dauert etwa fünf Minuten und ist in
> [Schritt 2](#schritt-2-die-c64-roms-aus-vice-für-windows-auf-den-stick-kopieren) Schritt für
> Schritt beschrieben.

## Stand

Dies ist eine frühe Version (`v0.2.0`). Sie läuft auf den PCs, auf denen sie getestet wurde, viele
PCs sind aber noch nicht ausprobiert.

Was heute funktioniert:

- startet auf UEFI-PCs und auf PCs mit klassischem BIOS (CSM) von einem USB-Stick;
- VICE x64sc in Echtzeit mit Ton (Intel HD Audio), PC-Tastatur, USB-Gamepads als Joysticks,
  USB-Maus als 1351-Maus;
- das Einstellungsmenü auf **F12** im C64-Stil: Laufwerke, Module, Joysticks, Bild, Ton,
  C64-Modell, Netzwerk, Snapshots und ein Datei-Browser, der Programme und Disk-Images startet;
- Einstellungen, Snapshots, gespeicherte Disks, Druckerausgaben und Protokolle landen auf dem
  Stick;
- Netzwerk über Ethernet (Intel, Realtek, virtio, USB-Adapter mit CDC ECM): WiC64, RS232 über
  TCP, VICEs Fern-Monitor.
  Der Binär-Monitor ist von Anfang an **an**, damit `cargo c64 run --target` die Maschine erreicht.
  Er hat kein Passwort: Jeder in Ihrem Netzwerk kann den C64 verändern und Dateien auf den Stick
  schreiben. In einem Netzwerk, dem Sie nicht trauen, schalten Sie ihn unter F12 → Network → *Binary
  monitor* aus (die Einstellung bleibt).

![Das Einstellungsmenü auf F12](docs/images/settings-menu.png)

*Das Einstellungsmenü auf F12.*

Neu und noch nicht mit echter Hardware ausprobiert: Ihr eigenes 1541-Diskettenlaufwerk und seine
Disketten an einem ZoomFloppy-USB-Adapter, Schnelllader eingeschlossen ([unten](#ein-echtes-diskettenlaufwerk)). Noch nicht: weitere C64-Hardware über USB
(Module), WLAN, USB-Soundkarten.
Getestete Rechner: [docs/hardware-compat.md](docs/hardware-compat.md).

## Was Sie brauchen

- Einen 64-Bit-PC (x86-64), dessen Firmware von USB starten kann. **Secure Boot muss aus sein.**
- Einen USB-Stick mit mindestens 256 MB. **Beim Schreiben von VICEBOOT wird alles darauf
  gelöscht.**
- Einen Windows-PC, um den Stick vorzubereiten (Linux geht auch, siehe unten).
- Ein Netzwerkkabel, falls Sie Netzwerkfunktionen nutzen möchten (optional).

## Kurzfassung

1. `viceboot-v0.2.0.zip` von der Release-Seite laden und entpacken.
2. `viceboot-v0.2.0.img` mit [Rufus](https://rufus.ie) auf den USB-Stick schreiben.
3. VICE für Windows laden und dessen Ordner `C64` und `DRIVES` in den Ordner `roms` auf dem Stick
   kopieren.
4. Den PC vom Stick starten.

Die Schritte im Einzelnen:

## Schritt 1: Das Image auf den USB-Stick schreiben

1. `viceboot-v0.2.0.zip` von der Release-Seite (*Assets*) herunterladen und entpacken
   (Rechtsklick → *Alle extrahieren*). Darin ist `viceboot-v0.2.0.img`.
2. Rufus von <https://rufus.ie> laden (die portable Version genügt) und starten.
3. *Laufwerk*: Ihren USB-Stick auswählen. Laufwerksbuchstaben und Größe genau prüfen: dieses
   Laufwerk wird gelöscht.
4. *Startart*: **AUSWAHL** → `viceboot-v0.2.0.img`. Fragt Rufus, wie das Image geschrieben werden
   soll, **„Im DD-Abbild-Modus schreiben“** wählen.
5. **START**, die Warnung bestätigen und warten, bis Rufus *BEREIT* meldet.

Statt Rufus geht auch [balenaEtcher](https://etcher.balena.io) („Flash from file“ → die `.img` →
der Stick → „Flash!“). Unter Linux: `sudo dd if=viceboot-v0.2.0.img of=/dev/sdX bs=4M
conv=fsync status=progress` (`/dev/sdX` ist der ganze Stick, keine Partition).

Danach zeigt Windows den Stick als Laufwerk **VICEBOOT**. Öffnen Sie es: Sie sehen die Ordner
`boot`, `EFI`, `roms`, `config`, `disks`, `logs`, `output` und einige Textdateien. Der Ordner
`roms` ist noch leer.

## Schritt 2: Die C64-ROMs aus VICE für Windows auf den Stick kopieren

Ein C64 braucht drei Programme aus Commodores ROM-Chips: den **KERNAL**, das **BASIC** und den
**Zeichensatz**. Das Diskettenlaufwerk 1541 braucht ein eigenes ROM. Diese Dateien sind
urheberrechtlich geschützt (Commodore, heute Cloanto), deshalb darf VICEBOOT sie nicht
mitliefern. VICE für Windows bringt sie alle mit, und Sie kopieren sie von dort.

1. **VICE für Windows herunterladen.** <https://vice-emu.sourceforge.io> öffnen, *Download* →
   *Binary distributions* → *Windows*, und **VICE 3.10 (64bit GTK3)** laden: die Datei
   `GTK3VICE-3.10-win64.zip` (etwa 47 MB). Die SDL2-Version (`SDL2VICE-3.10-win64.zip`) geht
   genauso.
2. **Entpacken.** Rechtsklick auf die ZIP-Datei → *Alle extrahieren* → *Extrahieren*. Sie
   erhalten einen Ordner `GTK3VICE-3.10-win64`.
3. **Diesen Ordner öffnen.** Er enthält unter anderem die Ordner `bin`, `C64`, `DRIVES`, `C128`,
   `VIC20` ... Sie brauchen nur **`C64`** und **`DRIVES`**.
4. **Beide Ordner in den Ordner `roms` auf dem Stick kopieren.** `C64` und `DRIVES` markieren
   (Strg-Klick), *Kopieren*, auf dem Stick den Ordner `roms` öffnen, *Einfügen*.
5. **Prüfen:** auf dem Stick gibt es jetzt

   ```text
   VICEBOOT (Stick)
   └── roms
       ├── C64
       │   ├── basic-901226-01.bin
       │   ├── chargen-901225-01.bin
       │   ├── kernal-901227-03.bin
       │   └── ... (weitere Dateien: Paletten, Tastaturbelegungen, andere ROM-Versionen)
       └── DRIVES
           ├── dos1541-325302-01+901229-05.bin
           ├── dos1541ii-251968-03.bin
           └── ... (andere Laufwerke)
   ```

6. **Den Stick sicher auswerfen** (Explorer: Rechtsklick auf das Laufwerk → *Auswerfen*), damit
   Windows alles fertig schreibt.

Gut zu wissen:

- Sie können stattdessen auch den ganzen Ordner `GTK3VICE-3.10-win64` nach `roms` kopieren:
  VICEBOOT findet die ROMs auch in Unterordnern. Einzelne Dateien gehen ebenfalls: die drei
  C64-Dateien und `dos1541-325302-01+901229-05.bin` direkt in `roms` genügen.
- VICEBOOT erkennt die ROMs an ihrem **Inhalt** (Prüfsumme), nicht am Namen. Eine Datei mit dem
  Namen eines VICE-ROMs, aber anderem Inhalt (andere Version, beschädigte Kopie), wird nicht
  benutzt, und der Startbildschirm nennt sie.
- Die übrigen Dateien in diesen Ordnern (Paletten, Tastaturbelegungen, ...) werden ignoriert;
  VICEBOOT hat eigene.
- Eigene ROMs (zum Beispiel JiffyDOS) gehen auch: nach `roms\C64` oder `roms\DRIVES` legen und
  unter F12 → *Machine* → *ROM files* auswählen.
- Die ROMs werden bei jedem Start vom Stick gelesen. Sonst muss am Stick nichts geändert werden.
- Andere Quellen: das VICE-Quellarchiv `vice-3.10.tar.gz` enthält dieselben Dateien in
  `data/C64` und `data/DRIVES`. Die VICE-Pakete mancher Linux-Distributionen kommen **ohne**
  ROMs.

**Fehlen die ROMs**, zeigt VICEBOOT einen blauen Bildschirm *VICEBOOT: CANNOT START VICE*, der die
fehlenden Dateien nennt und diese Schritte auf Englisch und Deutsch wiederholt. Ordner kopieren,
dann den PC erneut vom Stick starten.

![Der Bildschirm, wenn die ROMs fehlen](docs/images/no-roms.png)

## Schritt 3: Den PC vom Stick starten

1. Stick einstecken (bei Bedarf auch das Netzwerkkabel) und den PC einschalten.
2. Das Startmenü öffnen: meist **F12**, **F11**, **F8** oder **Esc** direkt nach dem Einschalten
   (je nach PC). Den USB-Stick auswählen (bei UEFI-PCs den Eintrag, der mit *UEFI:* beginnt).
3. Verweigert der PC den Start: ins Firmware-Setup gehen (meist **Entf** oder **F2**) und
   **Secure Boot ausschalten**. Alte PCs ohne UEFI brauchen *CSM* / *Legacy Boot* an.

Nach etwa zwei Sekunden erscheint der C64-Startbildschirm mit `READY.`.

Hat der PC keine Netzwerkkarte, die VICEBOOT unterstützt, erscheinen unten für 10 Sekunden zwei
Zeilen: *No network card detected: WiC64, RS232/TCP, monitors won't work.* Alles andere
funktioniert normal.

![Der Hinweis auf einem PC ohne Netzwerkkarte](docs/images/no-network-card.png)

## VICEBOOT benutzen

| PC-Taste | C64 / VICEBOOT |
|---|---|
| **F12** | Einstellungsmenü (Cursortasten, Eingabe, Esc = zurück) |
| Esc | RUN/STOP |
| Bild ↑ | RESTORE |
| Strg links | C= (Commodore-Taste) |
| Tab | CTRL |
| Pos1 | CLR/HOME |
| Rücktaste | INST/DEL |
| F1–F8 | F1–F8 |

Die Tasten wirken nach ihrer **Lage** (die Taste neben `1` ist immer das C64-`←`), so wie
C64-Spiele es erwarten. F12 → *Keyboard* schaltet auf symbolische Belegung um (eine Taste tippt,
was auf ihr steht) und zwischen US- und deutscher Tastatur. Die vollständige Tabelle:
[docs/keymap.md](docs/keymap.md).

- **Joysticks:** USB-Gamepads sind C64-Joysticks; das erste steckt in Port 2 (die meisten Spiele
  nutzen Port 2). F12 → *Joysticks and gamepads* tauscht die Ports.
- **Ihre C64-Programme:** `.d64`, `.prg`, `.t64`, `.crt` ... in den Ordner `disks` auf dem Stick
  kopieren. Starten mit F12 → *File browser (autostart)*.
- **Speichern:** im Menü geänderte Einstellungen werden beim Schließen gespeichert (F12 → *Save
  settings* speichert sofort). Snapshots, gespeicherte Disks und Druckerausgaben landen ebenfalls
  auf dem Stick.
- **Ausschalten:** einfach den PC ausschalten. Nach dem Speichern ein paar Sekunden warten.
- **Netzwerk:** mit Netzwerkkabel bekommt VICEBOOT eine Adresse von Ihrem Router (DHCP). Eine
  feste Adresse lässt sich unter F12 → *Network* einstellen.

### Ein echtes Diskettenlaufwerk

Ihre eigene 1541 und ihre Disketten funktionieren in VICEBOOT. Dafür brauchen Sie einen USB-Adapter
für Commodore-Laufwerke: eine **ZoomFloppy** oder einen selbst gebauten xum1541 oder XU1541.
Verbinden Sie das Laufwerk über sein serielles Kabel mit dem Adapter, schalten Sie das Laufwerk ein
und stecken Sie den Adapter an den PC, **bevor** Sie den PC vom Stick starten: VICEBOOT sucht ihn
einmal, beim Start.

Es gibt zwei Wege. Der erste ist der für Spiele und Demos.

**Die echte Diskette in VICEs Laufwerk.** VICEs nachgebildete 1541 erledigt die ganze Arbeit,
Schnelllader eingeschlossen; nur die Diskette darin ist Ihre echte.

1. Legen Sie eine Diskette ins Laufwerk und schließen Sie die Klappe.
2. F12 → *Real floppy drive (USB)* → *Use the floppy in real drive 8*. Eine Meldung sagt, dass
   Laufwerk 8 jetzt mit Ihrer Diskette arbeitet, oder was fehlt (kein Adapter, das Laufwerk antwortet
   nicht, keine Diskette).
3. Schließen Sie das Menü und tippen Sie `LOAD"$",8` und dann `LIST` für das Inhaltsverzeichnis oder
   `LOAD"*",8,1` und `RUN` für das erste Programm, wie am C64.

Gut zu wissen:

- **Die ganze Diskette wird in den Speicher gelesen, während der C64 läuft.** Sie können sofort
  tippen und laden. Die Lampe des Laufwerks leuchtet und sein Motor läuft, bis die ganze Diskette
  im Speicher ist; was der C64 verlangt, kommt zuerst. In dieser Zeit kann ein Programm in kurzen
  Schritten laden (der C64 wartet auf die Blöcke, die noch fehlen); danach wartet nichts mehr auf
  das echte Laufwerk.
- ***How far is it?*** im selben Menü sagt, wie viele der 683 Blöcke der Diskette im Speicher sind
  und ob alles, was der C64 geschrieben hat, auf der Diskette ist.
- **Wie lange das dauert.** Ein XU1541 mit einer 1541 (auch 1540 und 1541-II) nutzt eine schnelle
  Übertragung: etwa zwei Minuten für eine ganze Diskette, errechnet, an einem echten Laufwerk noch
  nicht gemessen. Dafür muss die 1541 das **einzige Laufwerk am Kabel** sein. Alles andere (eine
  ZoomFloppy, andere Laufwerke, zwei Laufwerke) liest mit den eigenen Befehlen des Laufwerks. Mit
  einem XU1541 ist das gemessen: eine Sekunde je Block, zwölf Minuten für eine Diskette.
- Was der C64 speichert, umbenennt oder löscht, ist sofort im Speicher und einen Augenblick später
  auf der echten Diskette (VICE übergibt eine Spur, wenn sein Laufwerk zu einer anderen
  weitergeht). **Wählen Sie im selben Menü *Let go of it*, bevor Sie die Diskette herausnehmen oder
  den PC ausschalten:** Das wartet, bis alles auf der Diskette ist. Die Lampe des Laufwerks
  erlischt einige Sekunden später.
- Eine schreibgeschützte Diskette bleibt unberührt: Der C64 bekommt `WRITE PROTECT ON`.
- Wenn Sie die Diskette wechseln, wählen Sie *Let go of it* und dann wieder *Use the floppy in
  real drive 8*. Eine Diskette, die Sie erneut nehmen, wird erkannt und kein zweites Mal gelesen.
  Wenn Sie es vergessen, sieht der C64 weiter die alte Diskette, aber auf die neue wird nichts
  geschrieben: VICEBOOT sieht sich die Diskette vor dem Schreiben an. **Der C64 selbst meldet das
  nicht** (sein SAVE endet ohne Fehler); *How far is it?* und *Let go of it* sagen Ihnen, dass
  etwas keine Diskette erreicht hat.
- Blöcke, die das Laufwerk nicht lesen kann, gelten als leer. Kopierschutz, der mit solchen Blöcken
  arbeitet, schlägt fehl.
- Der lange Weg leistet dasselbe: F12 → *Disk drives* → *Attach disk image to drive 8*, im
  Dateibrowser nach oben (`..`) bis ganz oben, `real` öffnen und `drive8.d64` wählen.
- Wenn das Laden mit einem Fehler oder mit Unsinn endet: VICEBOOT versucht jeden Block dreimal und
  gibt eine Diskette auf, wenn zwei Blöcke jedes Mal gescheitert sind. Wählen Sie *Let go of it*,
  prüfen Sie Kabel und Diskette und benutzen Sie sie erneut. Wenn das Menü dann meldet, dass das
  Laufwerk nicht antwortet: Ziehen Sie den Stecker des Adapters aus dem PC und stecken Sie ihn
  wieder ein, schalten Sie das Laufwerk aus und ein und starten Sie den PC erneut vom Stick. Die
  Datei `logs/kernel.log` auf dem Stick sagt, was geschehen ist (Zeilen, die mit `real:` und `iec`
  beginnen).
- Schalten Sie das Laufwerk nicht aus, solange seine Lampe leuchtet.

**Das echte Laufwerk am Bus des C64.** Der C64 spricht selbst mit dem echten Laufwerk, Byte für
Byte, wie ohne Emulator: etwa so schnell wie eine 1541 ohne Beschleuniger (noch nicht gemessen), und
**ohne Schnelllader**.

1. F12 → *Disk drives* → *Drive 8 settings* → *Drive 8 type* → *Real drive*. Schließen Sie das Menü.
2. Tippen Sie `LOAD"$",8` und dann `LIST`: Das ist das Inhaltsverzeichnis der echten Diskette.
   `LOAD"NAME",8` und `RUN` starten ein Programm von ihr.
3. Ein Programm, das Sie aus dem Dateibrowser starten, legt seine eigene Diskette in Laufwerk 8, an
   die Stelle des echten Laufwerks. F12 → *Disk drives* → *Detach disk image from drive 8* holt das
   echte Laufwerk zurück.

Für beide:

- Wenn `real` fehlt oder Laufwerk 8 stattdessen die Dateien des Ordners `output` auf dem Stick zeigt,
  hat VICEBOOT keinen Adapter gefunden: Sehen Sie unter F12 → *System info* → *Hardware and drivers*
  nach einer Zeile, die mit `iec:` beginnt.
- **Wie weit das getestet ist:** mit simulierten Adaptern, in jedem Testlauf. Mit einem echten
  XU1541 und einer 1541: Ein Spiel hat von der echten Diskette geladen, mit einer Sekunde je Block.
  Die schnelle Übertragung und das Lesen im Hintergrund sind seitdem neu, und noch kein echter
  Adapter hat sie bestätigt. Eine echte ZoomFloppy ist noch gar nicht ausprobiert. Alle
  Einzelheiten (auf Englisch):
  [docs/protocols/iec-bridge.md](docs/protocols/iec-bridge.md).

### Die Ordner auf dem Stick

| Ordner | Inhalt |
|---|---|
| `roms` | die Commodore-ROMs, die Sie kopiert haben (Schritt 2) |
| `disks` | Ihre C64-Dateien; Disks und Dateien, die der C64 speichert |
| `config` | Einstellungen (`vice\.config\vice\vicerc`, `network.conf`), Snapshots |
| `logs` | `vice.log`, `kernel.log`, `crash.txt` (bitte einem Fehlerbericht beilegen) |
| `output` | Druckerausgaben |
| `boot`, `EFI` | das System selbst: **nicht verändern** |

## Wenn etwas nicht klappt

- **Blauer Bildschirm „CANNOT START VICE“:** die ROMs fehlen oder sind beschädigt. Siehe
  [Schritt 2](#schritt-2-die-c64-roms-aus-vice-für-windows-auf-den-stick-kopieren).
- **Der PC startet nicht vom Stick:** Secure Boot muss aus sein; den Stick im Startmenü wählen;
  den anderen Eintrag (UEFI / nicht UEFI) desselben Sticks probieren.
- **Schwarzer Bildschirm:** nach 8 Sekunden zeigt VICEBOOT einen blauen Bildschirm „boot stalled“
  mit Einzelheiten; bitte fotografieren. Das Release enthält außerdem
  `viceboot-v0.2.0-debug.zip`: dasselbe System, das beim Start sein Protokoll auf dem Bildschirm
  zeigt. Dieses Image genauso schreiben (und die ROMs erneut kopieren).

  ![Das Startprotokoll des Debug-Images](docs/images/debug-log.png)

- **Fehlerberichte:** am meisten helfen die Dateien in `logs` auf dem Stick, das PC-Modell und ein
  Foto des Bildschirms.

Mehr zu echten PCs: [docs/usb-stick.md](docs/usb-stick.md) (Englisch).

## Eigene C64-Programme schreiben: das SDK

Zu jeder Version gehört auch das **C64-SDK für Rust**: Programme, Spiele und Demos für den C64 in
Rust schreiben, mit einem Befehl bauen und in VICE auf dem PC starten oder über das Netz auf einem
VICEBOOT-Rechner (`cargo c64 run --target <seine Adresse>`).

1. Installieren Sie **Rust** von [rustup.rs](https://rustup.rs). Unter Windows bietet dessen
   Installationsprogramm Microsofts C++-Build-Tools an, die Rust dort braucht: mit Ja antworten.
2. Laden Sie das Installationsprogramm des SDK von der Release-Seite und starten Sie es:
   - Windows: `c64-sdk-<version>-windows-setup.exe` (Doppelklick). Windows warnt eventuell vor
     einem unbekannten Programm: *Weitere Informationen* → *Trotzdem ausführen*. Es installiert
     nur für Sie, ohne Administratorrechte, nach `%LOCALAPPDATA%\Programs\c64-sdk` und steht unter
     *Installierte Apps*, zum Entfernen.
   - Linux: `chmod +x c64-sdk-<version>-linux-setup`, dann `./c64-sdk-<version>-linux-setup`. Es
     installiert nach `~/.local/share/c64-sdk`, mit `cargo-c64` in `~/.local/bin`.

   Es bietet an, gleich den Compiler für den C64 zu holen (etwa 700 MB, einmalig), und baut ein
   kleines Programm, das zeigt, dass alles da ist.
3. In einem neuen Terminal:

   ```sh
   cargo c64 new mein-spiel --template game
   cd mein-spiel
   cargo c64 run
   ```

Die Einführung mit Bildern der vier Vorlagen ist `c64-rs/README.md` im installierten Ordner (auf
Englisch), die Dokumentation auf Deutsch und Englisch `doc/index.html` dort.

## Aus dem Quelltext bauen

VICEBOOT wird unter Windows 11 mit WSL2 (Ubuntu 24.04) gebaut: [SETUP.md](SETUP.md). Für
Entwicklungs-Images die ROM-Dateien nach `roms/` legen (siehe [roms/README.md](roms/README.md)),
dann `cargo xtask build`. `cargo xtask release v0.2.0` erzeugt die Release-Images **ohne** ROMs,
`cargo xtask test qemu` startet die Testsuite. Entwurfsentscheidungen stehen in
[docs/adr/](docs/adr/), der Fortschritt in [PROGRESS.md](PROGRESS.md) (alles auf Englisch).

## Lizenz

VICEBOOT ist freie Software unter der GNU General Public License, Version 2 oder später
([LICENSE](LICENSE)). Es enthält VICE (GPL-2.0-or-later) und weitere freie Software; deren
Lizenzen stehen in `THIRD-PARTY-NOTICES.txt` auf dem Stick.

Die Commodore-64-ROMs sind **nicht** Teil von VICEBOOT und fallen nicht unter dessen Lizenz. Sie
sind urheberrechtlich geschützt (Commodore, heute Cloanto). VICEBOOT liest nur die Dateien, die
Sie auf Ihren eigenen Stick kopiert haben.

Commodore und Commodore 64 sind Marken ihrer jeweiligen Inhaber. VICEBOOT steht in keiner
Verbindung zu ihnen oder zum VICE-Team.
