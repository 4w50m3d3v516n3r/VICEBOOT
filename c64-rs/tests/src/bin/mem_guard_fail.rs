//! Must fail in test 2: c64-mem stops a program that would write over itself
//! (`check_target`), before it happens.
#![no_std]
#![no_main]

use c64_mem::{program_end, ram_copy_in, ram_read, ram_write};

fn free_memory_is_fine() {
    let free = program_end();
    ram_write(free, 0x5A);
    assert_eq!(ram_read(free), 0x5A);
    ram_write(0x0340, 1); // the tape buffer
    ram_copy_in(0xD000, &[1, 2]); // under the I/O
    ram_copy_in(0xDFFF, &[3, 4]); // from there to the RAM under the KERNAL
    assert_eq!((ram_read(0xDFFF), ram_read(0xE000)), (3, 4));
}

fn the_program_is_not() {
    ram_write(0x1000, 0);
    c64_test::log!("written\n");
}

c64_test::tests!(free_memory_is_fine, the_program_is_not);
