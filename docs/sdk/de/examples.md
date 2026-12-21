<!-- example: address_book en:10cfb5b6a54e0300 -->
Ein Adressbuch auf Diskette. Jeder Freund hat eine Karte mit einer Nummer; das Laufwerk findet Karte 60 so schnell wie Karte 1.

<!-- example: aurora en:a9ce58e7bd22955b -->
Nordlicht über einem See, als FLI-Bild: in jeder seiner Zeilen andere Farben. Der C64 hat Farben für Quadrate aus 8 x 8 Punkten; fx::fli() lässt den VIC in jeder der 200 Zeilen neue lesen, sodass 4 x 1 Punkte vier eigene Farben haben können. Das Bild kommt mit dem IRQ-Lader von der Diskette, der seine 17 KB in 22 Sekunden bringt; der KERNAL bräuchte 48.

Auf der Diskette liegt „aurora“, eine Datei im Format FLI Graph 2.2, die tools/make_fli.py gezeichnet hat. Für eine eigene Diskette nennen Sie die Datei in Cargo.toml; `cargo c64 run` startet das Programm dann von einer Diskette mit ihr:

```text
[[package.metadata.c64.files]]
path = "aurora.bml"
name = "aurora"
type = "prg"            # the file has its address already
```

<!-- example: back_to_basic en:0a6d4e6afc1ced76 -->
Ein Programm, das endet. Es hat den KERNAL (das Betriebssystem des C64) abgeschaltet und lässt einen Interrupt laufen: c64::main! stellt alles wieder her.

<!-- example: bounce en:8eabffc1bd807093 -->
Ein Logo, das hüpft, und kein Byte davon bewegt sich: Der VIC bekommt gesagt, seine Textzeilen später zu beginnen. Über dem Logo eine Lücke von 0 bis 40 Zeilen (fx::fld), darunter eine zweite von 40 Zeilen minus der ersten: Das Logo fällt und springt, der Text darunter bleibt, wo er ist. Beide Lücken zusammen sind 40 Zeilen, fünf Textzeilen: Deshalb beginnen die Textzeilen darunter immer in Zeile 131, 40 Zeilen tiefer als ohne die Lücken, und das vertikale Scrollen ist dort das übliche.

<!-- example: bouncing_ball en:7dfddea173003bd7 -->
Ein Sprite: ein Ball, der über den Bildschirm hüpft.

<!-- example: chart en:35acfba88adfcb8f -->
Ein Diagramm mit Titel, Zahlen und Namen: Linien, Rechtecke und Text auf einem Bild.

<!-- example: color_bars en:1872d7a60a74dd25 -->
Drei Farbbalken schwingen auf und ab, über das ganze Bild.

<!-- example: cube en:14c698bf5f8be76f -->
Ein Würfel, der sich dreht. Wie er gezeichnet wird, sehen Sie nie: Das geschieht auf einem zweiten Bild, und flip() zeigt es, wenn es fertig ist.

<!-- example: desk en:62b76ff99a99233d -->
Ein Schreibtisch mit Menüs und einem Fenster, und eine Rückfrage, bevor etwas verloren geht.

<!-- example: disk_list en:02226a60ddf512fe -->
Welche Laufwerke gibt es, und was ist auf der Diskette im ersten?

<!-- example: dycp en:747d2d241ed9117f -->
Ein Lauftext auf einer Welle: jeder Buchstabe in seiner eigenen Höhe, weich, 50-mal in der Sekunde. fx::Dycp zeichnet die Buchstaben in einen Zeichensatz, in dem jeder Platz eines Bands aus 6 Textzeilen ein eigenes Zeichen hat; das feine Scrollen ($D016) schiebt das Band Punkt für Punkt zur Seite, und alle 8 Punkte rückt der Text um einen Buchstaben weiter. Die Farben stehen auf dem Bildschirm still, ein Regenbogen, durch den die Buchstaben laufen. Der Ablauf ist der klassische: Während der Strahl das Band zeigt, bereitet das Programm die nächsten Buchstaben und Höhen vor; wenn der Strahl es verlassen hat, zeichnet es, und es ist fertig, bevor das Band wiederkommt.

<!-- example: dysp en:6461f0cadc02da46 -->
DYSP, „Different Y Sprite Positions“: acht Bälle, die in Wellen durch die seitlichen Rahmen ziehen. fx::open_sides öffnet die Rahmen in einem Band von 160 Zeilen: Dort erscheinen die Sprites über die ganze Breite des Bildes, vom linken Rand bis zum rechten, in jeder Höhe, und der VIC beginnt keine Textzeile. Jeder Ball folgt zwei Wellen zur Seite und einer auf und ab, ein wenig hinter dem vorigen: eine Schlange.

<!-- example: error_screen en:61a26c84b66065ba -->
Was Sie sehen, wenn ein Programm einen Fehler hat: hier ein Array-Index, der zu groß ist. Der C64 zeigt die Meldung und die Zeile, statt abzustürzen.

<!-- example: fast_picture en:092547dff1f6ee32 -->
Lädt ein Bild von der Diskette, während ein Interrupt die Farbe des Rahmens 50-mal in der Sekunde wechselt: Dafür ist ein IRQ-Lader da. Der KERNAL bräuchte für diese 40 Blöcke eine halbe Minute, und die Streifen würden stehen bleiben, solange er lädt.

Auf der Diskette liegt das Bild „sunset“, eine Koala-Datei (die des Beispiels `sunset` von c64-gfx). Für eine eigene Diskette nennen Sie die Datei in Cargo.toml; `cargo c64 run` startet das Programm dann von einer Diskette mit ihr:

```text
[[package.metadata.c64.files]]
path = "sunset.koa"
name = "sunset"
type = "prg"            # a Koala file has its address already
```

<!-- example: free_memory en:464917383c2f8e81 -->
Wie viel Speicher es gibt, und wie man etwas davon bekommt.

<!-- example: hello en:50e6e3745fd2531f -->
Das erste Programm: Farben und Text.

<!-- example: little_demo en:237769b8dfee8303 -->
Eine kleine Demo in drei Teilen, mit c64::demo: Farbbalken, während der Sonnenuntergang von der Diskette lädt, der Sonnenuntergang, der zu Schwarz verblasst, und das Ende. Die Musik spielt die ganze Zeit, und die Teile wechseln im Takt der Musik: die Balken bei ihrem Moment 900 (18 Sekunden), der Sonnenuntergang bei 1.500. Die Balken sind Raster-Interrupts bei ausgeschaltetem Bildschirm: die Farbe des Rahmens, alle 12 Zeilen gewechselt. Während sie zu sehen sind, lädt das `prepare` des Sonnenuntergangs seine 40 Blöcke mit dem Schnelllader und legt das Bild unsichtbar dorthin, wo der VIC es finden wird. Sein `start` schaltet nur den VIC um. Sein `fade` macht jede Farbe des Bildes um eine Stufe dunkler, viermal, mit `demo::darker`. Speicher ist das, was einer Demo zuerst ausgeht: Dieses Programm hat 43 KB. Deshalb liegt der Sonnenuntergang (der des Beispiels `sunset` von c64-gfx, eine Koala-Datei) als zwei Dateien auf der Diskette: „sunset dots“ mit seinen 8.000 Bytes an Punkten, direkt nach $E000 geladen, wo der VIC sie zeigt (das RAM unter dem KERNAL: Schreibzugriffe landen dort, und der VIC sieht immer das RAM), und „sunset colors“ mit seinen Farben, 2.001 Bytes. Die Melodie liegt bei $BC00, über dem Programm und den Farben.

<!-- example: melody en:ec6b1dc1cca1fce0 -->
Klang: der Anfang von Beethovens „Ode an die Freude“.

<!-- example: meteors en:5e750bfe5805c30b -->
Ein kleines Spiel: Fliegen Sie zwischen den Meteoren hindurch, mit dem Joystick in Port 2. Wie lange schaffen Sie das?

<!-- example: music_box en:0802e67b2877a6c3 -->
Eine Melodie mit zwei Stimmen spielt, während das Programm zählt: das Menuett in G-Dur von Christian Petzold (1725).

<!-- example: new_article en:2f8b461310e1883f -->
Ein Formular für einen neuen Artikel: Jedes Feld weiß, was man hineintippen kann.

<!-- example: no_borders en:a9c1cfee1c4d71f5 -->
Sprites, wo der C64 keine zeigen kann: Bälle fliegen durch den Rahmen unter dem Text und über ihm, vom linken Rand des Bildes bis zum rechten. Der Schalter des Rahmens wird 50-mal in der Sekunde abgeschaltet (fx::open_borders); zwischen dem Text und den Rändern bleibt er, und mit ihm das Hellblau dort. Acht Sprites, sechzehn Bälle: Das Y eines Sprites hat 8 Bits, und ein PAL-C64 hat 312 Zeilen. Also zählt der VIC nach Zeile 255 Y wieder ab 0, und ein Sprite mit Y 10 wird zweimal gezeichnet: ab Zeile 11, über dem Text, und ab Zeile 267, unter ihm.

<!-- example: own_characters en:6ada39f6913a5615 -->
Eigene Zeichen: '#' wird zu einem Herz und '$' zu einer kleinen Rakete.

<!-- example: packed_picture en:f5cf58ed403336b8 -->
Ein Bild, das der Compiler packt: Aus 720 Bytes werden 125.

<!-- example: picture_and_text en:e6e34f1a0aecbab6 -->
Oben ein Bild, unten Text: zwei Modi auf einem Bildschirm.

<!-- example: plasma en:f7432127587fb7a2 -->
Ein Plasma: Feuer, das über den ganzen Bildschirm fließt, 50 Bilder in der Sekunde (60 bei NTSC). Jede Zelle des Bildschirms bekommt einen Wert aus drei Wellen, und der Wert ist das Zeichen der Zelle: ein Zeichensatz aus 256 Abstufungen, von Schwarz über Rot und Orange zu Gelb und zurück, zu Beginn erzeugt mit den Farben des Multicolor-Modus und einem Dither-Muster. fx::Plasma schreibt eine Routine ohne Schleifen für die 1.000 Zellen, 11 Takte je Zelle: etwa 11.500 Takte der 19.656 eines PAL-Bildes.

<!-- example: record_shelf en:b3819ba73f26b4b6 -->
Ein Regal mit Schallplatten (den schwarzen), in einer Datenbank auf Diskette. Beim ersten Mal stellt das Programm einige hinein. Dann zeigt es alle, sortiert, und sucht, was Sie tippen.

<!-- example: roll en:51deb954ff84210f -->
Der Bildschirm rollt nach oben, Zeile für Zeile, und kein Byte davon bewegt sich: Der VIC bekommt gesagt, Textzeilen zu überspringen. fx::line_crunch quetscht jede der ersten r Textzeilen in eine einzige Zeile (schwarz, über dem Text), und das feine Scrollen ($D011) verschiebt den Rest um bis zu 3 Zeilen in beide Richtungen. Jede gequetschte Textzeile spart 7 Zeilen, und das feine Scrollen füllt die Schritte dazwischen: Der Text rückt Zeile für Zeile nach oben. Unter der letzten Textzeile würde der VIC über die 1.000 Zeichen des Bildschirms hinaus weitermachen; eine Lücke von fx::fld verdeckt das.

<!-- example: rotozoomer en:37eb45b75e2b7fa4 -->
Ein Rotozoomer: ein Boden aus Kacheln, der sich dreht und auf Sie zu und wieder davon schwingt, 25 Bilder in der Sekunde. Die Kachel ist 16 × 16 Texel groß: ein Schachbrett aus Blau und Hellblau mit einem weißen Ring. fx::Rotozoomer schreibt eine Routine für 40 × 18 Zellen, die für jede Zelle das Texel darunter liest, gedreht und skaliert: 33 Takte je Zelle. Das dauert länger als ein Bild, also zeichnet sie in einen von zwei Bildschirmen, während der VIC den anderen zeigt, und das Hauptprogramm zeigt den neuen, wenn der Strahl unter dem Bildschirm ist. Jede Zelle ist ein Zeichen eines winzigen Zeichensatzes: vier volle Blöcke in den vier Farben des Multicolor-Modus.

<!-- example: screens en:1f429d7a88ca0fd4 -->
Vier Bildschirme, aufbewahrt in einer REU oder einer GeoRAM und reihum gezeigt: Jeder ist im Nu wieder da.

<!-- example: scroll_text en:0d9dd58503788cdc -->
Eine Textzeile, die weich von rechts nach links läuft, unter einem Titel, der stillsteht.

<!-- example: sea en:3b76fe86fbb3d7cc -->
Ein Boot auf dem Meer. Hunderte Wellen bewegen sich, aber nur ein Zeichen ändert sich: 8 Bytes.

<!-- example: shop en:224626d766f0bf62 -->
Ein kleiner Laden: seine Artikel und seine Kunden, in einer Datenbank auf den Disketten zweier Laufwerke. Die Datensätze liegen in Laufwerk 8, die Indizes in Laufwerk 9, und das Programm muss sich nicht darum kümmern: Es fragt nach einer Liste, und die Datenbank weiß, wo. Die Menüs sagen, was man tun kann; jeder Eintrag hat außerdem eine Taste. Beim ersten Mal legt das Programm einige Artikel und Kunden in die Datenbank. Dies ist das Geschäftsprogramm von c64-rs. Es passt mit `cargo c64 build --small` in den Speicher, und mit 640 Bytes für seinen Stack statt 1 KB: `cargo c64 build` findet heraus, dass er höchstens 500 Bytes tief wird, und prüft das (ADR 0077). Es ist für `ui::Screen` geschrieben und läuft daher auf dem Schreibtisch und im Terminal gleichermaßen. Als `shop_terminal` gebaut (siehe die `Cargo.toml` von c64-ui), öffnet dieselbe Datei das Terminal; das Programm enthält nur die Oberfläche, die es benutzt.

<!-- example: shop_terminal en:224626d766f0bf62 -->
Ein kleiner Laden: seine Artikel und seine Kunden, in einer Datenbank auf den Disketten zweier Laufwerke. Die Datensätze liegen in Laufwerk 8, die Indizes in Laufwerk 9, und das Programm muss sich nicht darum kümmern: Es fragt nach einer Liste, und die Datenbank weiß, wo. Die Menüs sagen, was man tun kann; jeder Eintrag hat außerdem eine Taste. Beim ersten Mal legt das Programm einige Artikel und Kunden in die Datenbank. Dies ist das Geschäftsprogramm von c64-rs. Es passt mit `cargo c64 build --small` in den Speicher, und mit 640 Bytes für seinen Stack statt 1 KB: `cargo c64 build` findet heraus, dass er höchstens 500 Bytes tief wird, und prüft das (ADR 0077). Es ist für `ui::Screen` geschrieben und läuft daher auf dem Schreibtisch und im Terminal gleichermaßen. Als `shop_terminal` gebaut (siehe die `Cargo.toml` von c64-ui), öffnet dieselbe Datei das Terminal; das Programm enthält nur die Oberfläche, die es benutzt.

<!-- example: sid_player en:f13a38aea47de2fe -->
Eine Melodie aus einer .sid-Datei, wie Musikprogramme sie schreiben. Die Leertaste feuert einen Laser ab, und die Musik spielt weiter.

<!-- example: side_scroller en:764ba6f712d95ff0 -->
Der Anfang eines Spiels: Unter Ihrem Schiff zieht eine Landschaft vorbei, und der Punktestand steht unten still. Hoch und runter mit dem Joystick in Port 2.

<!-- example: sine_scroller en:030e065bb3cd29f8 -->
Ein Sinus-Scroller: eine Textzeile, die an einer Welle entlangläuft, und jede ihrer 320 Punktspalten fährt in ihrer eigenen Höhe, sodass sich die Buchstaben mit der Welle biegen. fx::SineScroller schreibt zu Beginn für jeden Buchstaben ein kleines Programm (im RAM unter dem KERNAL), das nur die Punkte setzt, die der Buchstabe hat. Der Ablauf: Ein Bild braucht etwa 25.000 Takte zum Zeichnen, mehr als der VIC braucht, um eines zu zeigen. Also zeichnet der Scroller in einen von zwei Zeichensätzen, während der VIC den anderen zeigt, und ein Raster-Interrupt unter dem Bildschirm tauscht sie: sobald ein neues Bild fertig ist und seit dem letzten Tausch zwei Bilder vergangen sind. 25 Bilder in der Sekunde, gleichmäßig, bei PAL und NTSC (der Test fx_sine fährt diesen Zeitplan).

<!-- example: sine_wave en:9a8319b7e7f082cf -->
Dezimalzahlen: eine Sinuskurve, berechnet vom BASIC-ROM des C64.

<!-- example: small_sunset en:83f6fff9898a0170 -->
Ein Bild, das im Programm 763 Bytes braucht statt 10.003. Es wurde auf dem PC gepackt, in diesem Ordner:

```text
cargo c64 pack sunset.koa
sunset.koa.packed: 763 instead of 10,003 bytes (7%)
```

und der C64 entpackt es kurz bevor er es zeigt, in Speicher, den das Programm anfordert. (Dieses Bild lässt sich so gut packen, weil es von einem Programm gemalt ist, dem des Beispiels `sunset`; ein Foto schrumpft beim Packen auf 50 oder 60 Prozent.)

<!-- example: sound_board en:7671f9959be232a1 -->
Drücken Sie eine Taste, und hören Sie einen Klang: die fertigen Effekte und drei eigene. Das Schlagzeug spielt die ganze Zeit.

<!-- example: stable_split en:08c86e6cfad05cd0 -->
Die Farbe zehnmal wechseln, während der VIC eine einzige Zeile zeichnet. Die oberen Zeilen benutzen Raster::new: Ihre Farben zittern. Die unteren benutzen Raster::stable: Dort stehen sie still.

<!-- example: start_counter en:69b03487cd3d3f0f -->
Eine Datei auf Diskette: Wie oft wurde dieses Programm gestartet?

<!-- example: stock en:e31604cc00b3f13e -->
Der Lagerbestand eines kleinen Ladens als Liste auf dem Schreibtisch: Die Cursortasten wählen einen Artikel, das Menü sagt, was mit ihm geschieht. Beim ersten Mal legt das Programm einige Artikel in eine Datenbank auf der Diskette in Laufwerk 8. Eine Datenbank und der Schreibtisch zusammen sind groß: Dieses Programm passt mit `cargo c64 build --small` in den Speicher, und 8 KB bleiben übrig.

<!-- example: stopwatch en:ade6cbc899b0d3fb -->
Ein Timer, der 100-mal in der Sekunde eine Funktion aufruft, ganz gleich, was das Hauptprogramm gerade tut: eine Stoppuhr.

<!-- example: sunset en:932439174f4d036a -->
Ein Bild auf dem ganzen Bildschirm. Ihres kommt aus einem Malprogramm:

```text
static SUNSET: Picture = Picture::new(include_bytes!("sunset.koa"));
```

Dieses hier hat keine Datei: Der Compiler malt es, Punkt für Punkt, während er das Programm kompiliert.

<!-- example: swarm en:1e35f0fa9e6aaf74 -->
32 Bälle auf 8 Sprites. Der VIC hat 8 Sprites und zeichnet jedes über 21 Zeilen; darunter kann er es noch einmal zeichnen, an einer anderen Stelle, wenn jemand rechtzeitig seinen Platz geändert hat. fx::Multiplexer macht das 50-mal in der Sekunde: Er sortiert die Bälle von oben nach unten und gibt jeden dem Sprite, das gerade mit dem Ball 8 Plätze darüber fertig ist. Wo zu viele aufeinandertreffen, lässt er den untersten für ein Bild weg: Dort sehen Sie sie flackern.

<!-- example: tech_tech en:d9743550dc5ba6b4 -->
Ein Tech-Tech: ein großes Logo, dessen Zeilen zur Seite schwingen, jede für sich, 50-mal in der Sekunde. Das Logo ist „C64“ aus den eigenen Buchstaben des C64, jeder ihrer Punkte ein Zeichen: ein Ball. fx::TechTech schreibt es in 7 Zeichensätze, jeden 8 Punkte weiter rechts, und der Eintrag fx::tech_tech wechselt den Zeichensatz und das feine Scrollen in jeder Zeile des Bands. So kann jede Zeile irgendwo zwischen 0 und 55 Punkten weiter rechts stehen, während sich kein Byte des Bildschirms bewegt: Das Hauptprogramm füllt nur 64 Plätze.

<!-- example: terminal en:0688132ba8e0640a -->
Das Hauptpanel eines Programms im Stil eines Terminals: Menüs in der Aktionsleiste, ein Panel, die Befehlszeile und die Tasten.

<!-- example: terminal_form en:47da6adb879e3504 -->
Ein Formular im Stil eines Terminals: Beschriftungen mit Punkten, Felder zum Hineintippen und Meldungen für das, was nicht stimmen kann.

<!-- example: terminal_wide en:d951e05d7eeb6b50 -->
Das Terminal mit 80 Spalten: dasselbe Panel wie in `terminal`, mit Platz für zwei Spalten mit Werten.

<!-- example: title_screen en:78a5b30006633b60 -->
Ein Titelbildschirm: oben ein Bild aus einzelnen Punkten, unten Text. Drei Einträge in einer Copper-Liste erledigen das.

<!-- example: title_under_kernal en:b119cbc39f29fcb0 -->
Ein Titelbild, das dem Programm keinen Platz wegnimmt: Es liegt unter dem KERNAL.

<!-- example: two_colors en:0db04e5b1764ec8f -->
Zwei Hintergrundfarben auf einem Bildschirm: ein blauer Himmel und grünes Gras.

<!-- example: vectors en:cfd68b8b5828b3ec -->
Ein Würfel aus Linien, der sich perspektivisch überschlägt, 25 Bilder in der Sekunde (30 bei NTSC). fx::Lines zeichnet in eine Leinwand aus 14 × 14 Zeichen (112 × 112 Punkte): einen Zeichensatz, dessen Codes die Spalten hinunterlaufen, sodass eine Linie mit einem einzigen Befehl von Punkt zu Punkt geht. Es gibt zwei Leinwände, in zwei Zeichensätzen: Das Programm löscht die eine und zeichnet hinein, während der VIC die andere zeigt, und schaltet unter dem Bildschirm um. Beide benutzen dieselben Codes, also ändert sich der Bildschirm nie, nur $D018. fx::Matrix::turn berechnet die Drehung für zwei Winkel aus Tabellen (ohne Multiplikation), und fx::Projection dreht damit die 8 Ecken und setzt sie perspektivisch auf die Leinwand: Eine weiter entfernte Ecke wird zur Mitte hin gezogen. Nur die Flächen, die zum Auge schauen, werden gezeigt: fx::facing erkennt sie an den Ecken auf der Leinwand (eine Fläche, die zum Auge schaut, dreht sich im Uhrzeigersinn), ihre Kanten kommen aus einer Tabelle, die beim Kompilieren entsteht, und `edges` zeichnet sie mit einem Aufruf. Der Würfel wirkt massiv und hat 3 bis 5 Linien weniger zu zeichnen. Das Farb-RAM gibt den Zeilen einen Glanz, von Blau an den Rändern bis Weiß in der Mitte.

<!-- example: wander en:b9ce845b7e8f00fd -->
Eine Welt aus 64 x 64 Zeichen, viermal so groß wie der Bildschirm, gleitet weich in jede Richtung vorbei, und der Bildschirm wird nie kopiert. fx::agsp lässt den Bildschirm bei jedem seiner 1.024 Zeichen beginnen: Ein Schritt um ein Zeichen zur Seite verschiebt den Anfang um 1, ein Schritt um eine Textzeile um 40. Nur die Zeichen, die an den Rändern hereinkommen, werden geschrieben: 22 bei einem Schritt zur Seite, 40 bei einem Schritt nach oben oder unten, und ihre Farben. Das feine Scrollen ($D016 zur Seite, `fine` von fx::agsp nach oben und unten) verschiebt den Rest punktweise; 38 Spalten und 24 Textzeilen verdecken die Ränder, die gerade geschrieben werden. Das VSP in fx::agsp kann auf manchen C64 Speicher beschädigen (docs/sdk/en/effects/vsp.md): Die Bytes der Welt bei $xx07, $xx0F, ... wären die ersten, die leiden. Eine Demo nimmt dieses Risiko in Kauf; ein Spiel, das seine Daten behalten muss, schützt sie.

<!-- example: waterfall en:203599c2b4b312de -->
Ein Wasserfall unter ziehenden Sternen. Nur 24 Bytes ändern sich, aber der halbe Bildschirm bewegt sich.

<!-- example: waving_text en:49dfee86f6676b43 -->
Fünf Textzeilen wehen wie eine Fahne, der Rest des Bildschirms steht still.

<!-- example: world_map en:992f0563923cd9c4 -->
Fliegen Sie über eine Insel, die sechsmal so groß ist wie der Bildschirm, in alle Richtungen. Der Flug geht von allein, bis Sie den Joystick in Port 2 nehmen.

<!-- example: your_name en:c0b93eca0fe88013 -->
Die Tastatur: erst nach einem Namen fragen, dann nach einer Taste.
