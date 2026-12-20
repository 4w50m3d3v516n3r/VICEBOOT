//! c64::expansion without one: `find` says so, and looking leaves the I/O areas alone.
#![no_std]
#![no_main]

use c64::prelude::*;

fn none() {
    assert!(expansion::find().is_none(), "no expansion");
    expansion::forget();
    assert!(expansion::find().is_none(), "still none");
}

c64_test::tests!(none);
