# Register-Explorer {#register-explorer}

Die Chips werden über ihre Register gesteuert: Bytes an festen Adressen, deren Bits Dinge ein- und ausschalten. Wählen
Sie ein Register, klicken Sie seine Bits an, und sehen Sie den Wert und die Zeile Rust, die ihn schreibt. Die Register
und ihre Bits kommen aus den Quelltexten des SDK selbst, darum zeigt diese Seite sie immer so, wie das SDK sie nennt.

![Die Bits eines Registers anklicken](tool:registers)

## Die Bits lesen {#reading-the-bits}

Bit 7 ist links, wie in einem binär geschriebenen Byte (`%00011011`). Ein Name, der mehrere Bits umfasst, ist ein
Feld: `YSCROLL` in [`vic::CONTROL1`] sind die Bits 0 bis 2, eine Zahl von 0 bis 7. Bits ohne Namen werden mit
`from_bits_retain` geschrieben.

Manche Register bedeuten beim Lesen etwas anderes: [`vic::IRQ_STATUS`] sagt, welche Interrupts geschehen sind, und
das Schreiben einer 1 löscht einen davon; das Interrupt-Register der CIAs sagt, was geschehen ist, und wird durch das
Lesen gelöscht. Die Register des SID können nur geschrieben werden. Die Seite jedes Registers in der API sagt, was
Lesen und Schreiben tun.

Solange Raster-Interrupts laufen, ändern Sie `$D011` mit [`irq::modify_control1`]
([Interrupts](../interrupts.md#the-rules-for-handlers)).
