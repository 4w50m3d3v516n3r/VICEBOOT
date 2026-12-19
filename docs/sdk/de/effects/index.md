# Demo-Effekte {#demo-effects}

Der C64 wurde 1982 gebaut, um 40 Spalten Text, 8 Sprites und einen Rahmen zu zeigen. Seitdem haben Leute
herausgefunden, was seine Chips noch alles können, wenn ein Programm sie im richtigen Takt verändert: Farben in
jeder Zeile, Sprites im Rahmen, 32 Sprites statt 8, Bilder, die scrollen, ohne dass ein Byte bewegt wird. Die
Demo-Szene erfindet seit vierzig Jahren neue Tricks, und sie ist noch nicht fertig.

Jeder dieser Artikel erklärt einen Trick: was Sie sehen, warum der VIC das überhaupt kann, wie das SDK es macht,
mit gezählten Takten, was es kostet und was Sie verändern können. Zu jedem gibt es ein vollständiges
Beispielprogramm und eine Funktion in [`fx`], die Sie mit ein paar Zeilen aufrufen. Sie müssen die Artikel nicht
lesen, um die Effekte zu benutzen; Sie werden es aber wollen.

Neu bei Raster-Tricks? Lesen Sie zuerst [die Maschine](../machine.md#the-raster-beam) und
[Interrupts](../interrupts.md).

## Farben und Zeilen {#colours-and-lines}

| | |
|---|---|
| ![tech_tech](../../../../c64-rs/c64-fx/examples/tech_tech.png) | **[Tech-Tech](techtech.md)**: jede Zeile eines Logos an ihrem eigenen Platz, eine Welle durch ein Bild. |
| ![aurora](../../../../c64-rs/c64-fx/examples/aurora.png) | **[FLI und AFLI](fli.md)**: ein Bild mit anderen Farben in jeder Zeile, nicht nur in jeder achten. |
| ![plasma](../../../../c64-rs/c64-fx/examples/plasma.png) | **[Plasma](plasma.md)**: fließende Farbwolken, Zeichen für Zeichen berechnet. |

## Sprites {#sprites}

| | |
|---|---|
| ![swarm](../../../../c64-rs/c64-fx/examples/swarm.png) | **[Der Multiplexer](multiplexer.md)**: 32 Sprites mit den 8 des VIC, weiter unten auf dem Bildschirm erneut verwendet. |
| ![no_borders](../../../../c64-rs/c64-fx/examples/no_borders.png) | **[Den Rahmen öffnen](borders.md)**: Sprites über und unter dem Bildschirm, wo vorher der Rahmen war. |
| ![dysp](../../../../c64-rs/c64-fx/examples/dysp.png) | **[DYSP](dysp.md)**: Sprites auch im seitlichen Rahmen, jedes in beliebiger Höhe. |

## Bewegter Text {#moving-text}

| | |
|---|---|
| ![dycp](../../../../c64-rs/c64-fx/examples/dycp.png) | **[DYCP](dycp.md)**: jeder Buchstabe eines Scrollers in seiner eigenen Höhe. |
| ![sine_scroller](../../../../c64-rs/c64-fx/examples/sine_scroller.png) | **[Sinus-Scroller](sine.md)**: jede Punktspalte in ihrer eigenen Höhe. |
| ![bounce](../../../../c64-rs/c64-fx/examples/bounce.png) | **[FLD und Line Crunch](fld.md)**: Textzeilen, die nach unten und oben wandern, ohne dass ein Byte kopiert wird. |

## Scrollen {#scrolling}

| | |
|---|---|
| ![world_map](../../../../c64-rs/c64lib-text/examples/world_map.png) | **[Hardware-Scrolling](scrolling.md)**: Welten, größer als der Bildschirm, in jede Richtung. |
| ![wander](../../../../c64-rs/c64-fx/examples/wander.png) | **[VSP](vsp.md)**: Der Bildschirm beginnt weiter hinten, und nichts muss kopiert werden. |
| ![agsp](../../../../c64-rs/tests/examples/fx_agsp.png) | **[AGSP](agsp.md)**: Der Bildschirm beginnt an beliebiger Stelle und scrollt mit voller Geschwindigkeit in jede Richtung. |

## 3D {#3d}

| | |
|---|---|
| ![vectors](../../../../c64-rs/c64-fx/examples/vectors.png) | **[Vektoren](lines.md)**: schnelle Linien, Matrizen und ein Würfel, der sich dreht. |
| ![rotozoomer](../../../../c64-rs/c64-fx/examples/rotozoomer.png) | **[Rotozoomer](rotozoomer.md)**: ein Kachelboden, der sich dreht und heranstürzt. |

## Alles zusammen {#putting-it-together}

| | |
|---|---|
| ![little_demo](../../../../c64-rs/c64/examples/little_demo.png) | **[Eine Demo: Teile, Übergänge, Musik](demo.md)**: Teile, die laden, während der vorige noch zu sehen ist, und genau auf den Schlag der Musik wechseln. |

## Woher sie kommen {#where-they-come-from}

Die meisten dieser Tricks wurden in den 1980er-Jahren gefunden und später aufgeschrieben, bei
[Codebase64](https://codebase.c64.org/) und in den Artikeln der Leute, die sie gefunden haben. Jeder Artikel nennt
seine Quellen; `docs/resources.md` im Repository führt sie alle auf, mit ihren Lizenzen. Der Code hier ist unser
eigener, geschrieben nach diesen Erklärungen und in VICE auf PAL- und NTSC-Maschinen gemessen.
