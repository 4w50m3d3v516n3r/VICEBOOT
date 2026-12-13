//! Must fail in test 2: what `under_kernal!` has put under the KERNAL is part of the program,
//! and c64-mem stops a program that would write over it.
#![no_std]
#![no_main]

use c64_mem::*;

prepare!(Config::Io);

under_kernal! {
    static TABLE: [u8; 100] = [7; 100];
}

fn behind_it_is_fine() {
    ram_write(&raw const TABLE as u16 + 100, 0x5A);
    assert_eq!(ram_read(&raw const TABLE as u16 + 100), 0x5A);
    assert_eq!(ram_read(&raw const TABLE as u16 + 99), 7);
}

fn the_table_is_not() {
    ram_write(&raw const TABLE as u16 + 99, 0);
    c64_test::log!("written\n");
}

c64_test::tests!(behind_it_is_fine, the_table_is_not);
