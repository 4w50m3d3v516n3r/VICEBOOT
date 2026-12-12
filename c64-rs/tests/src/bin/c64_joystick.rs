//! c64: the joysticks (joystick.rs). The switches are played by CIA 1 itself: as outputs,
//! the lines of port B go to 0 volts like a pressed switch. Port 2's lines can't be played
//! from here (the function drives them itself); the runner moves a stick there for the game
//! of `cargo c64 new --template game`.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sys::cia::CIA1;

/// Runs `f` with these lines of port B pulled down.
fn pulled(lines: u8, f: impl FnOnce()) {
    mem::without_irqs(|| {
        CIA1.prb().write(!lines);
        CIA1.ddrb().write(lines);
        f();
        CIA1.ddrb().write(0);
    });
}

fn nothing_pressed() {
    assert!(joystick::port1().idle());
    assert!(joystick::port2().idle());
}

fn each_switch() {
    for n in 0..8 {
        pulled(1 << n, || {
            let j = joystick::port1();
            let got = [j.up(), j.down(), j.left(), j.right(), j.fire(), false, false, false];
            for (i, on) in got.iter().enumerate() {
                assert!(*on == (i == n && n < 5), "line {}, switch {}", n, i);
            }
            // The lines above the fire button aren't the joystick's.
            assert!(j.idle() == (n >= 5));
            assert!(joystick::port2().idle());
        });
    }
}

fn diagonal_with_fire() {
    pulled(0b11010, || {
        let j = joystick::port1();
        assert!(j.down() && j.right() && j.fire() && !j.up() && !j.left());
    });
}

/// The KERNAL's interrupt looks for the STOP key without selecting its line again.
fn keyboard_line_stays_selected() {
    joystick::port1();
    joystick::port2();
    assert_eq!(CIA1.pra().read(), 0x7F);
    assert_eq!(CIA1.ddra().read(), 0xFF);
}

c64_test::tests!(nothing_pressed, each_switch, diagonal_with_fire, keyboard_line_stays_selected);
