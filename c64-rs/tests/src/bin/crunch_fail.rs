//! Must fail in test 2: `Packed::unpack` stops if the room is too small.
#![no_std]
#![no_main]

use c64::prelude::*;

// "HELLO HELLO HELLO, C64!", 23 bytes.
static HELLO: Packed = Packed::new(&[0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80]);

fn it_fits() {
    assert!(HELLO.unpack(&mut [0; 23]) == b"HELLO HELLO HELLO, C64!");
}

fn it_does_not() {
    HELLO.unpack(&mut [0; 22]);
    c64_test::log!("written\n");
}

c64_test::tests_small!(it_fits, it_does_not);
