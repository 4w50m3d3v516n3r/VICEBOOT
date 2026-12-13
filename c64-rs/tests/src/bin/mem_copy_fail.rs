//! Must fail in test 2: `mem::copy` stops before it writes over the program.
#![no_std]
#![no_main]

use c64_mem::{copy, program_end};

fn beside_it_is_fine() {
    copy(0x0801, program_end(), 100);
}

fn the_program_is_not() {
    copy(0x0400, program_end() - 1, 100);
    c64_test::log!("written\n");
}

c64_test::tests!(beside_it_is_fine, the_program_is_not);
