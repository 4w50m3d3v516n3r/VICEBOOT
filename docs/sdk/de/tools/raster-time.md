# Rasterzeit-Rechner {#raster-time-calculator}

Wie viele Takte bekommt der Prozessor zwischen zwei Zeilen des Bildes? Der VIC nimmt sich einige selbst: 43 in jeder
Bad Line, in der er eine Reihe Zeichen liest, und 2 für jedes Sprite in einer Zeile plus 3, um den Prozessor
anzuhalten. Wählen Sie die Zeilen, die Sprites und die Maschine; der Rechner zählt und zeigt eine Zeile Takt für Takt.

![Die Takte von Rasterzeilen zählen](tool:raster-time)

## Wie er zählt {#how-it-counts}

- **Eine Zeile** hat 63 Takte auf einem PAL-C64, 65 bei NTSC und 64 auf den ersten NTSC-C64; ein Bild hat 312, 263
  oder 262 Zeilen ([die Maschine](../machine.md#a-lines-63-cycles)).
- **Eine Bad Line** ist jede 8. Zeile von `$30` bis `$F7`, in der die untersten drei Bits der Zeile gleich YSCROLL in
  `$D011` sind. Dort hält der VIC den Prozessor von Takt 12 bis 54 an: 3 Takte, um ihn anzuhalten, 40, um 40 Zeichen
  und ihre Farben zu lesen. Bei abgeschaltetem Bildschirm gibt es keine.
- **Ein Sprite** braucht 2 Takte in jeder seiner 21 Zeilen (Sprites 3 bis 7 am Anfang der Zeile, 0 bis 2 an ihrem
  Ende), und der VIC hält den Prozessor 3 Takte vorher an. Sprites mit benachbarten Nummern teilen sich diese 3 Takte:
  Ein Sprite kostet 5, alle acht 19.

Die Takte werden gezählt wie in Christian Bauers Artikel über den VIC-II. Die Zahlen stimmen mit dem überein, was die
Tests des SDK in VICE gemessen haben: 44 von 63 Takten mit 8 Sprites in einer Zeile, etwa 1 in einer Bad Line mit ihnen
([Rasterzeit in den Notizen zu den Effekten](../effects/multiplexer.md#cycle-budget-why-sprites-are-left-out)).
Den Rest entscheiden die Befehle des Prozessors selbst: Er hält erst bei seinem nächsten Lesezugriff an, so dass ein
Schreibzugriff in den 3 Takten noch stattfinden kann.
