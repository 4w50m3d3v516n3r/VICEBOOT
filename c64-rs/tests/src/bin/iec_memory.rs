//! c64::drive: the drive's memory, and a program that runs there.
#![no_std]
#![no_main]

use c64::prelude::*;

fn writes_and_reads() {
    // 100 bytes across a page, not at its beginning.
    let data: [u8; 100] = core::array::from_fn(|i| (i * 11 + 5) as u8);
    drive::write_memory(0x04C3, &data).unwrap();
    let mut back = [0; 102];
    drive::read_memory(0x04C2, &mut back).unwrap();
    assert!(back[1..101] == data);
    // One byte is a special case in the 1541.
    for (i, d) in data.iter().enumerate().step_by(33) {
        let mut one = [0];
        drive::read_memory(0x04C3 + i as u16, &mut one).unwrap();
        assert!(one[0] == *d, "{}", i);
    }
    assert!(drive::read_memory(0x0500, &mut []).is_ok() && disk::status().is_ok());
}

fn runs_a_program() {
    // LDX #0, TXA, CLC, loop: ADC $0500,X, INX, BNE loop, STA $0600, RTS
    drive::write_memory(0x0400, &[0xA2, 0, 0x8A, 0x18, 0x7D, 0, 5, 0xE8, 0xD0, 0xFA, 0x8D, 0, 6, 0x60]).unwrap();
    drive::write_memory(0x0500, &[0; 256]).unwrap();
    drive::write_memory(0x0510, &[40, 2]).unwrap();
    drive::run(0x0400).unwrap();
    let mut sum = [0];
    drive::read_memory(0x0600, &mut sum).unwrap();
    assert!(sum[0] == 42, "{}", sum[0]);
}

fn no_drive() {
    disk::select(11);
    let e = Err(disk::Error::NoDrive);
    assert!(drive::read_memory(0x0500, &mut [0]) == e && drive::write_memory(0x0500, &[0]) == e && drive::run(0x0500) == e);
    disk::select(8);
}

c64_test::tests!(writes_and_reads, runs_a_program, no_drive);
