//! c64-kernal: files in a program without the KERNAL ROM, with data in the RAM under it, while
//! raster interrupts and sprites go on. (Not NMIs: see c64_kernal::file.) Drive 9 is there, without a disk (xtask).
#![no_std]
#![no_main]

use c64::file::File;
use c64::prelude::*;
use c64_test::{expect_file, log};

mem::prepare!(mem::Config::Io);

mem::zero_page! {
    static RASTERS: u16 = 0;
    static LAST: u16 = 0;
    static GAP: u16 = 0;
}

const LINE: u16 = 100;

extern "C" fn raster() {
    RASTERS.set(RASTERS.get() + 1);
    let now = ms();
    let gap = now - LAST.get();
    LAST.set(now);
    if gap > GAP.get() {
        GAP.set(gap);
    }
}

static TABLE: [Raster; 1] = [Raster::new(LINE, raster)];

/// The RAM under the KERNAL: nothing else is there in this program.
fn under_the_kernal() -> &'static mut [u8] {
    // SAFETY: free; the vectors at $FFFA are behind it. One test at a time.
    unsafe { core::slice::from_raw_parts_mut(0xE000 as *mut u8, 700) }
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

fn pattern(i: usize) -> u8 {
    (i as u8).wrapping_mul(31) ^ (i >> 8) as u8
}

fn files_while_everything_runs() {
    let m = under_the_kernal();
    for (i, b) in m.iter_mut().enumerate() {
        *b = pattern(i);
    }
    vic::SPRITE_ENABLE.write(vic::Sprites::all());
    start_ms();
    irq::set_rasters(&TABLE);
    let saved = file::save("under", m);
    m.fill(0);
    let loaded = file::load("under", m);
    let (r, time, gap) = (RASTERS.get(), ms(), GAP.get());
    irq::uninstall();
    vic::SPRITE_ENABLE.write(vic::Sprites::empty());
    log!("{r} raster interrupts in {time} ms, the longest time without one: {gap} ms ... ");
    saved.unwrap();
    assert!(loaded == Ok(700), "{loaded:?}");
    assert!(m.iter().enumerate().all(|(i, b)| *b == pattern(i)));
    assert!(r > 100);
    assert!(mem::current() == mem::Config::Io);
    expect_file(8, "UNDER", 0x82, [0x00, 0xE0].into_iter().chain((0..700).map(pattern)));
}

fn text_and_lines() {
    use core::fmt::Write;
    let mut f = File::create("text").unwrap();
    writeln!(f, "one").unwrap();
    writeln!(f, "two").unwrap();
    f.close().unwrap();
    let mut f = File::open("text").unwrap();
    // The buffer, too, is under the KERNAL: written there, and read from there.
    let m = under_the_kernal();
    assert!(f.read_line(m) == Ok(Some("one")));
    assert!(f.read_line(m) == Ok(Some("two")));
    assert!(f.read_line(m) == Ok(None));
    // The drive doesn't delete open files.
    assert!(disk::delete("text") == Err(disk::Error::NotFound));
    f.close().unwrap();
    disk::rename("text", "t").unwrap();
    disk::delete("t").unwrap();
}

fn no_disk() {
    assert!(disk::is_there(9));
    disk::select(9);
    let mut b = [0; 4];
    let r = file::load("a", &mut b);
    assert!(r == Err(disk::Error::NoDisk), "{r:?}");
    let r = file::save("a", &b);
    assert!(r == Err(disk::Error::NoDisk), "{r:?}");
    disk::select(8);
    assert!(file::load("test", under_the_kernal()) == Ok(300));
}

c64_test::tests!(files_while_everything_runs, text_and_lines, no_disk);
