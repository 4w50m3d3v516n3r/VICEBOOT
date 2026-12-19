# Die Hüllkurve des SID {#the-sids-envelope}

Wie ein Ton laut wird und wieder ausklingt, ist seine **Hüllkurve**: Attack, Decay, Sustain und Release, vier Zahlen
von 0 bis 15 für jede Stimme. Verschieben Sie sie, und sehen Sie die Kurve und wie lange sie dauert.

![Die Hüllkurve eines Tons](tool:sid-envelope)

## Wie der SID sie macht {#how-the-sid-makes-it}

Jede Stimme hat einen Zähler von 0 bis 255: die Lautstärke des Tons. Solange das Gate an ist (der Ton gehalten wird),
steigt der Zähler in der Zeit des Attack auf 255, fällt dann in der Zeit des Decay auf den Sustain-Pegel
(Sustain × 17) und bleibt dort. Geht das Gate aus, fällt er in der Zeit des Release auf 0
([die Maschine](../machine.md#the-sid-sound)).

Nach oben ist es eine gerade Linie. Nach unten verlangsamt der SID den Zähler bei den Pegeln 93, 54, 26, 14 und 6, um
das 2-, 4-, 8-, 16- und 30-Fache: sechs gerade Stücke, die wie ein natürliches Ausklingen klingen. Darum scheint ein
langes Release am Ende ewig zu dauern. Diese Zahlen hat der Autor von reSID am Chip gemessen, und VICE verwendet sie;
die Kurve hier kommt aus denselben Zahlen.

Die Zeiten im Datenblatt gelten für den ganzen Weg: Attack von 0 bis 255, Decay und Release von 255 bis 0. Ein Decay,
das bei einem Sustain-Pegel stoppt, ist kürzer.

## In einem Programm {#in-a-program}

[`sid::set_envelope`] setzt die Hüllkurve einer Stimme für Ihre eigenen Töne; [`Instrument::envelope`] macht eine für
die Melodien und Effekte von [`sound`] ([Klang und Musik](../sound.md)).
