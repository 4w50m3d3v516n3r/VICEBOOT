//! Must fail in test 2: the check that `under_kernal!` makes at the start, in a program where
//! the KERNAL is back.
#![no_std]
#![no_main]

use c64_mem::*;

prepare!(Config::Io);

under_kernal! {
    static TABLE: [u8; 100] = [7; 100];
}

unsafe extern "C" {
    static __init_array_start: [extern "C" fn(); 2];
    static __init_array_end: u8;
}

/// `prepare!`, then the check.
fn it_runs_at_the_start() {
    let (start, end) = (&raw const __init_array_start as u16, &raw const __init_array_end as u16);
    assert_eq!(end - start, 4);
    // SAFETY: the C runtime's table, see above.
    unsafe { __init_array_start[1]() };
    assert_eq!(TABLE[core::hint::black_box(50)], 7);
}

fn without_prepare_it_stops() {
    finish();
    // SAFETY: as above.
    unsafe { __init_array_start[1]() };
    c64_test::log!("went on\n");
}

c64_test::tests!(it_runs_at_the_start, without_prepare_it_stops);
