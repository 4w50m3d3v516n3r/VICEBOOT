//! Positive control for the runner's SID write check: the program expects
//! volume 15 but writes 14, so the check must fail (the program itself
//! passes, exit 0).
#![no_std]
#![no_main]

fn wrong_volume() {
    c64_test::expect_sid_writes(&[(24, 15)]);
    c64_sys::sid::MODE_VOLUME.write(14);
}

c64_test::tests!(wrong_volume);
