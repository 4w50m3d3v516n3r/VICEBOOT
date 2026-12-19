# Die 16 Farben {#the-16-colours}

Der C64 hat 16 Farben, und jede hat eine Nummer von 0 bis 15. Wählen Sie den Rahmen, den Hintergrund und den Text,
und sehen Sie, wie sie zusammen wirken; der Code unter den Farben tut dasselbe auf dem C64.

![Farben für Rahmen, Hintergrund und Text wählen](tool:colors)

## Gut zu wissen {#good-to-know}

- **Vier Bits pro Farbe.** Der VIC hält eine Farbe in 4 Bits: den Rahmen in [`vic::BORDER`] (`$D020`), den
  Hintergrund in [`vic::BACKGROUND0`] (`$D021`) und die eigene Farbe jedes Zeichens im Farb-RAM bei `$D800`
  ([die Maschine](../machine.md#16-colours)). [`Color`] benennt sie.
- **Auf einem Fernseher** laufen Farben ineinander, und manche Paare, die hier gut aussehen, sind dort schwer zu
  lesen: Die Seite warnt, wenn Text und Hintergrund in der Helligkeit zu nah beieinander liegen. Hellblau auf Blau,
  der Startbildschirm des C64, ist gut lesbar, weil sich ihre Helligkeit unterscheidet, nicht ihr Farbton.
- **Das sind die Farben von VICE.** Echte C64 unterscheiden sich ein wenig von Maschine zu Maschine und von Fernseher
  zu Fernseher; es gibt nicht den einen richtigen RGB-Wert. Die Bilder des SDK sind mit der Palette von VICE
  aufgenommen.
