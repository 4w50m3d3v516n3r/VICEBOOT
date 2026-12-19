//! c64-kernal: files on a 1541 with exact drive emulation. xtask puts a new disk with the
//! file TEST (300 bytes) into drive 8 and afterwards looks at what is on it
//! (`expect_file`). Texts: kernal_disk_text; errors: kernal_disk_errors; without the
//! KERNAL: kernal_disk_ram.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64_test::{expect_file, log};

const PRG: u8 = 0x82;

static mut BUFFER: [u8; 1000] = [0; 1000];

fn buffer() -> &'static mut [u8] {
    // SAFETY: one test at a time, each asks once.
    unsafe { &mut *core::ptr::addr_of_mut!(BUFFER) }
}

/// What xtask has put into TEST.
fn is_test_file(data: &[u8]) -> bool {
    data.len() == 300 && data.iter().enumerate().all(|(i, b)| *b == (i as u16).wrapping_mul(7) as u8)
}

/// Milliseconds since `start_ms`: CIA 2's timer A counts 985 clock
/// cycles, timer B the milliseconds. The KERNAL's clock loses time here.
fn ms() -> u16 {
    0xFFFF - c64::cia::CIA2.timer_b()
}

fn start_ms() {
    use c64::cia::{CIA2, ControlA, ControlB};
    CIA2.set_timer_a(984);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
}

fn loading() {
    let b = buffer();
    start_ms();
    let n = file::load("test", b).unwrap();
    log!("300 bytes in {} ms ... ", ms());
    assert!(is_test_file(&b[..n]), "{n}");
    // Exactly as much room as needed, and one byte less.
    assert!(file::load("TEST", &mut b[..300]) == Ok(300));
    b[299] = 0x99;
    assert!(file::load("te*", &mut b[..299]) == Err(file::Error::TooBig));
    assert!(b[299] == 0x99);
    assert!(file::load("test", &mut []) == Err(file::Error::TooBig));
}

fn saving() {
    let b = buffer();
    for (i, x) in b.iter_mut().enumerate() {
        *x = (i as u8).wrapping_mul(13) ^ (i >> 8) as u8;
    }
    start_ms();
    file::save("Level 1", b).unwrap();
    log!("1000 bytes in {} ms ... ", ms());
    let address = (b.as_ptr() as usize as u16).to_le_bytes();
    expect_file(8, "LEVEL 1", PRG, address.into_iter().chain(b.iter().copied()));
    assert!(file::save("level 1", &[1]) == Err(file::Error::FileExists));
    let copy = b[777];
    b.fill(0);
    start_ms();
    assert!(file::load("level 1", b) == Ok(1000));
    log!("loaded in {} ms ... ", ms());
    let mut f = c64::file::File::open("level 1").unwrap();
    start_ms();
    assert!(f.read(b) == Ok(1000));
    log!("without opening it: {} ms ... ", ms());
    drop(f);
    assert!(file::load("level 1", b) == Ok(1000));
    assert!(b[777] == copy && b[0] == 0 && b[999] == (999u16 as u8).wrapping_mul(13) ^ 3);
    // Over an old one, and where there is none.
    file::replace("score", &[1, 2, 3]).unwrap();
    file::replace("score", &[9, 8]).unwrap();
    assert!(file::load("score", b) == Ok(2) && b[..2] == [9, 8]);
    // Nothing at all.
    file::save("nothing", &[]).unwrap();
    assert!(file::load("nothing", b) == Ok(0));
}

fn the_kernals_own_functions() {
    // LOAD to an address of ours, and to the file's own would go to $1234.
    let b = buffer();
    let at = b.as_ptr() as usize as u16;
    b.fill(0);
    raw::setlfs(1, 8, 0);
    raw::setnam(b"TEST");
    // SAFETY: into our buffer, 300 bytes.
    let end = unsafe { raw::load(false, at) }.unwrap();
    assert!(end == at + 300, "{end}");
    assert!(is_test_file(&b[..300]));
    // The same compared.
    raw::setlfs(1, 8, 0);
    // SAFETY: writes nothing.
    unsafe { raw::load(true, at) }.unwrap();
    assert!(raw::readst() & 0x10 == 0);
    b[5] ^= 1;
    raw::setlfs(1, 8, 0);
    // SAFETY: as above.
    unsafe { raw::load(true, at) }.unwrap();
    assert!(raw::readst() & 0x10 != 0);
    // SAVE.
    raw::setnam(b"RAW");
    raw::save(at, at + 10).unwrap();
    disk::status().unwrap();
    expect_file(8, "RAW", PRG, at.to_le_bytes().into_iter().chain(b[..10].iter().copied()));
    raw::setnam(b"GONE");
    raw::setlfs(1, 8, 0);
    // For a file that isn't there, the drive's answer is a pulse of about 60 cycles, and the KERNAL waits for it without
    // end. A bad line can hide it (docs/c64-notes.md): it hung here once in 48 runs. Without a picture there are none; one
    // picture after switching it off, the VIC has noticed.
    vic::CONTROL1.modify(|c| c - vic::Control1::DISPLAY_ON);
    vic::wait_frames(1);
    // SAFETY: there is no such file.
    let gone = unsafe { raw::load(false, at) };
    vic::CONTROL1.modify(|c| c | vic::Control1::DISPLAY_ON);
    assert!(gone == Err(raw::Error(4)));
    assert!(disk::status() == Err(disk::Error::NotFound));
}

fn the_serial_bus_by_hand() {
    // "I": the drive reads the disk's directory again.
    raw::settmo(0);
    raw::listen(8);
    raw::second(0x6F);
    raw::ciout(b'I');
    raw::unlsn();
    // (Other bits can be there from before: the KERNAL only adds some.)
    assert!(raw::readst() & 0x83 == 0);
    raw::talk(8);
    raw::tksa(0x6F);
    // With the RETURN at the end: otherwise the next one who asks gets only that.
    let mut text = [0; 13];
    for b in &mut text {
        *b = raw::acptr();
    }
    raw::untlk();
    assert!(text == *b"00, OK,00,00\r", "{text:?}");
}

fn the_timer_of_the_kernal() {
    // The documentation says: CIA 1's timer B stops, A goes on.
    let cia = c64::cia::CIA1;
    irq::Timer::B1.start(0xFFFF, true);
    disk::status().unwrap();
    let b = cia.timer_b();
    vic::wait_frames(1);
    assert!(cia.timer_b() == b);
    let t = clock::ticks();
    vic::wait_frames(3);
    assert!(clock::since(t) >= 2);
    irq::uninstall();
}

c64_test::tests!(loading, saving, the_kernals_own_functions, the_serial_bus_by_hand, the_timer_of_the_kernal);
