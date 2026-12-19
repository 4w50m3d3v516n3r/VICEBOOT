# Joystick und Tastatur {#joystick-and-keyboard}

Der C64 hat an seiner Seite zwei Control-Ports für Joysticks und eine Tastatur mit 66 Tasten. Ein Chip liest beide:
CIA 1 ([die Maschine](machine.md#the-cias-keyboard-joystick-timers-drives)).

## Der Joystick {#the-joystick}

Ein Joystick besteht aus fünf Schaltern: vier Richtungen und dem Feuerknopf. Fragen Sie sie einmal pro Bild ab:

```rust
let mut x: u16 = 160;
loop {
    vic::wait_frames(1);
    let stick = joystick::port2();
    if stick.left() && x > 24 {
        x -= 2;
    }
    if stick.right() && x < 320 {
        x += 2;
    }
    vic::set_sprite_x(Sprite::S0, x);
    if stick.fire() {
        break;
    }
}
```

Zwei Richtungen zugleich sind eine Diagonale. **Port 2 ist für Spiele mit einem Spieler**: Port 1 teilt seine
Leitungen mit der Tastatur, darum tippt sein Joystick Buchstaben, und manche Tasten sehen dort wie ein Joystick aus.
Deshalb steht bei C64-Spielen „Joystick in Port 2“. [`joystick::port1`] ist der des zweiten Spielers.

Kein Joystick zur Hand? VICE kann stattdessen Tasten Ihres PCs verwenden: Wählen Sie in seinen Einstellungen unter
*Input devices*, *Joystick* den Ziffernblock für Port 2. VICEBOOT findet USB-Gamepads von selbst.

## Tasten {#keys}

[`keyboard::key`] sagt, welche Taste getippt wurde, falls eine, und macht sofort weiter: richtig für Spiele.
[`keyboard::wait_key`] wartet auf eine: richtig für Menüs.

```rust
println!("Space to start, Q to quit");
loop {
    match keyboard::wait_key() {
        Key::Char(' ') => break,
        Key::Char('q') => return,
        Key::F(1) => println!("Help!"),
        _ => {}
    }
}
```

[`Key`] hat die Buchstaben und Zeichen, Return, die Cursortasten, die Funktionstasten F1 bis F8, Run/Stop und den
Rest. Der KERNAL liest die Tastatur 60-mal in der Sekunde und merkt sich bis zu zehn Tasten; [`keyboard::clear`]
vergisst sie, und [`keyboard::modifiers`] sagt, ob Shift, Commodore oder Control gehalten werden.
[`keyboard::stop_pressed`] ist die schnelle Frage nach der Run/Stop-Taste.

## Eine Zeile Text {#a-line-of-text}

[`screen::read_line`] lässt den Benutzer eine Zeile tippen, mit einem Cursor, wie BASIC es tut, und gibt Ihnen den
Text:

```rust
print!("Your name: ");
let mut buffer = [0; 10]; // 10 characters at most
let name = screen::read_line(&mut buffer);
println!("Hello, {name}!");
```

Für eine Zahl lassen Sie Rust den Text ansehen: `screen::read_line(&mut buffer).parse::<u8>()`.
[your_name](../../../c64-rs/c64-kernal/examples/your_name.rs) fragt nach einem Namen und steuert einen Stern mit den
Cursortasten; Formulare mit Feldern, die wissen, was in sie hineingehört, gibt es in [`ui`].

## Die Maus {#the-mouse}

Eine Maus 1351 in Port 1 bewegt den Zeiger von [`ui`], mit seinen Menüs und Knöpfen. Das Beispiel
[desk](../../../c64-rs/c64-ui/examples/desk.rs) verwendet sie, und Tastatur und Joystick ebenso.
