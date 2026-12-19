# Joystick and keyboard

The C64 has two control ports for joysticks on its side, and a keyboard of 66 keys. One chip reads both: CIA 1
([the machine](machine.md#the-cias-keyboard-joystick-timers-drives)).

## The joystick

A joystick is five switches: four directions and the fire button. Ask for them once per picture:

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

Two directions at once are a diagonal. **Port 2 is for games with one player**: port 1 shares its wires with the
keyboard, so its joystick types letters, and some keys look like a joystick there. That is why C64 games say
"joystick in port 2". [`joystick::port1`] is the second player's.

No joystick at hand? VICE can use keys of your PC instead: in its settings, under *Input devices*, *Joystick*, choose
the number pad for port 2. VICEBOOT finds USB gamepads by itself.

## Keys

[`keyboard::key`] tells which key was typed, if any, and goes on at once: right for games.
[`keyboard::wait_key`] waits for one: right for menus.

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

[`Key`] has the letters and signs, Return, the cursor keys, the function keys F1 to F8, Run/Stop and the rest.
The KERNAL reads the keyboard 60 times a second and keeps up to ten keys; [`keyboard::clear`] forgets them, and
[`keyboard::modifiers`] says whether Shift, Commodore or Control are held. [`keyboard::stop_pressed`] is the quick
question for the Run/Stop key.

## A line of text

[`screen::read_line`] lets the user type a line, with a cursor, as BASIC does, and gives you the text:

```rust
print!("Your name: ");
let mut buffer = [0; 10]; // 10 characters at most
let name = screen::read_line(&mut buffer);
println!("Hello, {name}!");
```

For a number, let Rust look at the text: `screen::read_line(&mut buffer).parse::<u8>()`.
[your_name](../../../c64-rs/c64-kernal/examples/your_name.rs) asks for a name and steers a star with the cursor
keys; forms with fields that know what belongs into them are in [`ui`].

## The mouse

A 1351 mouse in port 1 moves [`ui`]'s pointer, with its menus and buttons. The [desk](../../../c64-rs/c64-ui/examples/desk.rs)
example uses it, and keyboard and joystick as well.
