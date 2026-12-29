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

Dies ist eine frühe Version (`v0.3.0`). Sie läuft auf den PCs, auf denen sie getestet wurde, viele
PCs sind aber noch nicht ausprobiert.

Was heute funktioniert:

- startet auf UEFI-PCs und auf PCs mit klassischem BIOS (CSM) von einem USB-Stick;
- VICE x64sc in Echtzeit mit Ton (Intel HD Audio), PC-Tastatur, USB-Gamepads als Joysticks,
  USB-Maus als 1351-Maus;
- das Einstellungsmenü auf **F12** im C64-Stil: Laufwerke, Module, Joysticks, Bild, Ton,
  C64-Modell, Netzwerk, Snapshots und ein Datei-Browser, der Programme und Disk-Images startet;
- Einstellungen, Snapshots, gespeicherte Disks, Druckerausgaben und Protokolle landen auf dem
  Stick;
- ein echtes Commodore-Diskettenlaufwerk an einem USB-Adapter (XU1541, ZoomFloppy) als Laufwerk 8
  des C64: echte Disketten laden, speichern und formatieren;
- Netzwerk über Ethernet (Intel, Realtek, virtio, USB-Adapter mit CDC ECM): WiC64, RS232 über
  TCP, VICEs Fern-Monitor.
  Der Binär-Monitor ist von Anfang an **an**, damit `cargo c64 run --target` die Maschine erreicht.
  Er hat kein Passwort: Jeder in Ihrem Netzwerk kann den C64 verändern und Dateien auf den Stick
  schreiben. In einem Netzwerk, dem Sie nicht trauen, schalten Sie ihn unter F12 → Network → *Binary
  monitor* aus (die Einstellung bleibt).

![Das Einstellungsmenü auf F12](docs/images/settings-menu.png)

*Das Einstellungsmenü auf F12.*

Neu in v0.3.0: **Ihr eigenes 1541-Diskettenlaufwerk und seine Disketten** an einem USB-Adapter,
als Laufwerk 8 des C64 oder unter VICEs emulierter 1541 für Schnelllader
([unten](#ein-echtes-diskettenlaufwerk)). Es läuft mit einem echten XU1541 und einer 1541; eine
ZoomFloppy ist noch nicht ausprobiert. Noch nicht: weitere C64-Hardware über USB
(Module), WLAN, USB-Soundkarten.
Getestete Rechner: [docs/hardware-compat.md](docs/hardware-compat.md).

## Was Sie brauchen

- Einen 64-Bit-PC (x86-64), dessen Firmware von USB starten kann. **Secure Boot muss aus sein.**
- Einen USB-Stick mit mindestens 256 MB. **Beim Schreiben von VICEBOOT wird alles darauf
  gelöscht.**
- Einen Windows-PC, um den Stick vorzubereiten (Linux geht auch, siehe unten).
- Ein Netzwerkkabel, falls Sie Netzwerkfunktionen nutzen möchten (optional).

## Kurzfassung

1. `viceboot-v0.3.0.zip` von der Release-Seite laden und entpacken.
2. `viceboot-v0.3.0.img` mit [Rufus](https://rufus.ie) auf den USB-Stick schreiben.
3. VICE für Windows laden und dessen Ordner `C64` und `DRIVES` in den Ordner `roms` auf dem Stick
   kopieren.
4. Den PC vom Stick starten.

Die Schritte im Einzelnen:

## Schritt 1: Das Image auf den USB-Stick schreiben

1. `viceboot-v0.3.0.zip` von der Release-Seite (*Assets*) herunterladen und entpacken
   (Rechtsklick → *Alle extrahieren*). Darin ist `viceboot-v0.3.0.img`.
2. Rufus von <https://rufus.ie> laden (die portable Version genügt) und starten.
3. *Laufwerk*: Ihren USB-Stick auswählen. Laufwerksbuchstaben und Größe genau prüfen: dieses
   Laufwerk wird gelöscht.
4. *Startart*: **AUSWAHL** → `viceboot-v0.3.0.img`. Fragt Rufus, wie das Image geschrieben werden
   soll, **„Im DD-Abbild-Modus schreiben“** wählen.
5. **START**, die Warnung bestätigen und warten, bis Rufus *BEREIT* meldet.

Statt Rufus geht auch [balenaEtcher](https://etcher.balena.io) („Flash from file“ → die `.img` →
der Stick → „Flash!“). Unter Linux: `sudo dd if=viceboot-v0.3.0.img of=/dev/sdX bs=4M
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

Ihre eigene 1541 und ihre Disketten arbeiten in VICEBOOT. Sie brauchen einen USB-Adapter für
Commodore-Laufwerke: eine **ZoomFloppy** oder einen selbst gebauten xum1541 oder XU1541. Verbinden
Sie das Laufwerk über sein serielles Kabel mit dem Adapter, schalten Sie das Laufwerk ein und
stecken Sie den Adapter an den PC, **bevor** Sie den PC vom Stick starten: VICEBOOT sucht ihn
einmal, beim Start.

![Das Menü für das echte Diskettenlaufwerk](docs/images/real-drive-menu.png)

Es gibt zwei Wege. Der erste ist der übliche: Das Laufwerk ist einfach das Laufwerk des C64.

**Das echte Laufwerk als Laufwerk 8.** Der C64 spricht selbst mit Ihrem Laufwerk, als steckte
dessen Kabel im C64. Nichts wird kopiert, nichts im Voraus gelesen: Das Laufwerk arbeitet, wenn
der C64 es darum bittet.

1. F12 → *Real floppy drive (USB)* → *Use the real drive as drive 8*. Eine Meldung sagt, dass
   Laufwerk 8 jetzt Ihr echtes Laufwerk ist, oder was fehlt (kein Adapter, das Laufwerk antwortet
   nicht).
2. Schließen Sie das Menü. `LOAD"$",8` und `LIST` zeigen das Inhaltsverzeichnis der Diskette im
   Laufwerk, `LOAD"NAME",8` und `RUN` starten ein Programm, `SAVE"NAME",8` speichert eines.

Was Sie eintippen, falls der C64 neu für Sie ist (BASIC hat kein Wort für „löschen“ oder
„formatieren“: Solche Befehle gehen als Text an das Laufwerk, auf dessen Kanal 15):

| Sie möchten | Tippen Sie |
|---|---|
| sehen, was auf der Diskette ist | `LOAD"$",8`, dann `LIST` |
| ein BASIC-Programm laden und starten | `LOAD"NAME",8`, dann `RUN` |
| das erste Programm einer Diskette laden, wie die meisten Spiele es wollen | `LOAD"*",8,1`, dann `RUN` |
| Ihr Programm speichern | `SAVE"NAME",8` |
| eine Datei löschen | `OPEN15,8,15,"S0:NAME":CLOSE15` |
| eine Datei umbenennen | `OPEN15,8,15,"R0:NEUERNAME=ALTERNAME":CLOSE15` |
| eine neue Diskette formatieren (**alles darauf geht verloren**; anderthalb Minuten) | `OPEN15,8,15,"N0:DISKNAME,01":CLOSE15` |
| eine schon formatierte Diskette leeren (Sekunden) | `OPEN15,8,15,"N0:DISKNAME":CLOSE15` |
| eine Diskette nach einem Fehler aufräumen („validieren“) | `OPEN15,8,15,"V0":CLOSE15` |
| wissen, warum die Lampe des Laufwerks blinkt | `10 OPEN15,8,15:INPUT#15,A,B$,C,D:PRINT A;B$;C;D:CLOSE15`, dann `RUN` |

`01` im Formatierbefehl ist die ID der Diskette: zwei beliebige Zeichen, am besten für jede
Diskette andere. Die letzte Zeile ist ein kleines Programm, weil `INPUT#` nur in einem Programm
arbeitet; `0 OK 0 0` heißt: alles in Ordnung. Ein Name darf 16 Zeichen haben.

Gut zu wissen:

- **Alles, was das Laufwerk kann, tut es auch**, denn sein eigenes DOS erledigt die Arbeit:
  Formatieren (`OPEN15,8,15,"N0:NAME,ID":CLOSE15`), Löschen, Umbenennen, Validieren, sequentielle
  und relative Dateien, die Block- und Speicherbefehle, der Fehlerkanal. Das gilt für jedes
  Laufwerk am seriellen Bus, auch für eine 1571 oder 1581.
- **Wechseln Sie die Diskette, wann Sie wollen**, wie am C64. VICEBOOT muss davon nichts erfahren
  (die Taste für eine neue Diskette, F11, gehört zum zweiten Weg).
- **Die Wahl wird mit den Einstellungen gespeichert**: Nach dem nächsten Start ist Laufwerk 8
  wieder das echte Laufwerk. *Back to VICE's own drive 8* im selben Menü ist für Disk-Images. Ein
  Programm, das Sie aus dem Dateibrowser starten, legt für den Moment seine eigene Disk in
  Laufwerk 8; F12 → *Disk drives* → *Detach disk image from drive 8* bringt das echte Laufwerk
  zurück.
- **Geschwindigkeit:** 1,1 Sekunden für einen Block von 254 Bytes mit einem XU1541 und einer
  1541, gemessen: Ein Programm von 87 Blöcken lädt in 96 Sekunden, ein kurzes Inhaltsverzeichnis
  kommt in anderthalb Sekunden. Ein C64 braucht 0,6 Sekunden je Block. **Bild und Ton des C64
  stehen still, während das Laufwerk arbeitet**: während ein Stück einer Datei kommt und während
  der anderthalb Minuten, die ein Formatieren dauert. Das ist der Emulator, der auf das Laufwerk
  wartet, kein Absturz.
- **Was auf diesem Weg nicht gehen kann: Schnelllader.** Ein Speeder-Modul, JiffyDOS im C64 oder
  ein Spiel mit eigenem Lader spricht mit dem Prozessor des Laufwerks in seinem eigenen Takt,
  wenige Millionstelsekunden je Bit. Kein USB-Adapter kann das weiterreichen; USB selbst antwortet
  tausendmal langsamer. Solche Programme bleiben stehen oder fallen auf die normale
  Geschwindigkeit zurück. Für sie gibt es den zweiten Weg.

**VICEs emulierte 1541 auf der echten Diskette.** Für Programme mit eigenem Schnelllader: VICEs
emulierte 1541 erledigt die ganze Arbeit, und nur die Blöcke der Disk kommen von Ihrer Diskette.

1. Legen Sie die Diskette ins Laufwerk und schließen Sie die Klappe.
2. F12 → *Real floppy drive (USB)* → *Emulated 1541 on the floppy*. Eine Meldung sagt, dass VICEs
   1541 jetzt auf Ihrer Diskette arbeitet, oder was fehlt.
3. Schließen Sie das Menü und laden Sie wie am C64: `LOAD"*",8,1` und `RUN`.

Gut zu wissen:

- **Gelesen wird nur, wonach der C64 fragt**: die Spur des Inhaltsverzeichnisses, wenn Sie den
  Eintrag wählen, danach jede Spur, wenn VICEs Laufwerk zum ersten Mal zu ihr kommt. Der C64 steht
  still, während eine Spur geholt wird, und läuft danach aus dem Speicher weiter. ***How far is
  it?*** sagt, wie viele der 683 Blöcke der Diskette im Speicher sind und ob alles, was der C64
  geschrieben hat, auf der Diskette steht.
- **Wie lange eine Spur dauert.** Mit den eigenen Befehlen des Laufwerks braucht ein Block
  1,2 Sekunden, gemessen mit einem XU1541 und einer 1541: etwa 25 Sekunden für eine Spur. Ein
  XU1541 mit einer 1541 (1540, 1541, 1541C, 1541-II, auch mit JiffyDOS, SpeedDOS, DolphinDOS oder
  Professional DOS darin) als **einzigem Laufwerk am Kabel** nimmt stattdessen eine schnelle
  Übertragung: VICEBOOT schickt dem Laufwerk ein kleines Programm, das ganze Blöcke auf dem
  eigenen, schnellen Weg des Adapters übergibt, so wie es die Kopierprogramme für den PC tun.
  Etwa vier Sekunden für eine Spur, errechnet, noch nicht an einem echten Laufwerk gemessen. Sie
  ändert nur, wie schnell eine Spur ankommt, nie, was Ihr C64-Programm sieht, und hat mit dem
  Schnelllader eines Spiels nichts zu tun.
- Was der C64 speichert, umbenennt oder löscht, ist sofort im Speicher und einen Moment später
  auf der echten Diskette. **Wählen Sie *Let go of the floppy*, bevor Sie die Diskette
  herausnehmen oder den PC ausschalten:** Der Eintrag wartet, bis alles auf der Diskette steht.
- **Eine andere Diskette: wechseln und F11 drücken**, auch mitten in einem Spiel, das nach seiner
  zweiten Diskette fragt. VICEs 1541 lässt die alte Diskette los und nimmt die, die jetzt im
  Laufwerk liegt; eine Meldung sagt es (RETURN schließt sie). Dasselbe steht im Menü: *New floppy
  is in (F11)*. Wenn F11 Ihre Taste für das Menü ist, ist es F12. Wenn Sie es vergessen, merkt
  VICEBOOT es beim nächsten Block, den es holt: Nichts von der neuen Diskette wird unter die alte
  gemischt, und nichts wird auf sie geschrieben; der C64 bekommt Lesefehler, bis Sie F11 drücken.
  Ein SAVE auf die falsche Diskette endet **am C64 ohne Fehler**; die Meldung nach F11, *How far
  is it?* und *Let go of the floppy* sagen Ihnen, dass etwas keine Diskette erreicht hat.
- Eine schreibgeschützte Diskette bleibt unberührt: Der C64 bekommt `WRITE PROTECT ON`.
- Blöcke, die das Laufwerk nicht lesen kann, gelten als leer. Kopierschutz, der mit solchen
  Blöcken arbeitet, schlägt fehl.
- Wenn das Laden mit einem Fehler oder mit Unsinn endet: VICEBOOT versucht jeden Block dreimal und
  gibt eine Disk auf, wenn zwei Blöcke jedes Mal fehlgeschlagen sind. *Let go of the floppy*,
  Kabel und Diskette prüfen, und noch einmal nehmen. Sagt das Menü dann, dass das Laufwerk nicht
  antwortet: Ziehen Sie den Stecker des Adapters am PC ab und stecken Sie ihn wieder ein, schalten
  Sie das Laufwerk aus und ein und starten Sie den PC neu vom Stick.
- Möchten Sie lieber wie in früheren Versionen die ganze Diskette im Voraus in den Speicher lesen
  lassen? Ergänzen Sie in `limine.conf` auf dem Stick die Zeile `cmdline:` um das Wort
  `real.ahead`.
- Schalten Sie das Laufwerk nicht aus, während seine Lampe leuchtet.

Für beide:

- Wenn das Menü sagt, dass kein Adapter gefunden wurde: Sehen Sie unter F12 → *System info* →
  *Hardware and drivers* nach einer Zeile, die mit `iec:` beginnt.
- Die Datei `logs/kernel.log` auf dem Stick sagt, was mit dem Laufwerk geschehen ist (Zeilen, die
  mit `real:` und `iec` beginnen). Bitte schicken Sie sie mit, wenn etwas nicht klappt.
- **Wie weit das getestet ist:** mit simulierten Adaptern und Laufwerken, in jedem Testlauf:
  Laden, Speichern, Formatieren, ein volles Inhaltsverzeichnis, eine gewechselte Diskette, ein
  langsames und ein ausgeschaltetes Laufwerk. **Mit einem echten XU1541 und einer 1541:** Das
  echte Laufwerk als Laufwerk 8 hat Inhaltsverzeichnisse gezeigt, ein Programm von 87 Blöcken
  ohne ein verlorenes Byte geladen, ein Programm gespeichert und einen Befehl angenommen; die
  emulierte 1541 hat ein Spiel von der echten Diskette geladen, mit 1,2 Sekunden je Block.
  **Noch nicht an einem echten Adapter bestätigt:** die schnelle Übertragung für die emulierte
  1541 (oben), die Taste F11 mit der emulierten 1541 (mit dem echten Laufwerk als Laufwerk 8 hat
  sie geantwortet, wie sie soll) und das Formatieren über das echte Laufwerk als Laufwerk 8. Alle
  drei bestehen mit dem simulierten Adapter. Eine echte ZoomFloppy ist noch gar nicht
  ausprobiert. Alle
  Einzelheiten (auf Englisch): [docs/protocols/iec-bridge.md](docs/protocols/iec-bridge.md).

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
  `viceboot-v0.3.0-debug.zip`: dasselbe System, das beim Start sein Protokoll auf dem Bildschirm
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
dann `cargo xtask build`. `cargo xtask release v0.3.0` erzeugt die Release-Images **ohne** ROMs,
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
