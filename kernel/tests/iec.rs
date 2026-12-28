//! Real drives on a USB adapter (Phase 11.1, ADR 0031), without the hardware:
//! a simulated xum1541 (ZoomFloppy) and a simulated XU1541, each with a
//! simulated drive, sit behind `/dev/iec0`, and the program
//! `/bin/iectests/iec` talks to the drive through the OpenCBM functions that
//! VICE uses (`vice-port/vbui/opencbm_vb.c`), one byte per call.
//!
//! This covers the path from the C functions through the ioctls and
//! `iecbridge`'s host code to the simulated device. It does not cover the
//! xHCI side of `usb/iec.rs` (QEMU has no such device) and no real adapter.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;

use iecbridge::sim::testdisk::{bus, transcript};
use iecbridge::sim::{XuDevice, XumDevice};
use iecbridge::xu1541::Xu1541;
use iecbridge::xum1541::Xum1541;
use iecbridge::{Bridge, Error};
use kernel::usb::iec;
use kernel::{fs, kprintln, time, user};

kernel::test_entry!(test_main);

const PROGRAM: &str = "/bin/iectests/iec";

fn run_program(what: &str, adapter: &str) {
    let t0 = time::now_ns();
    let e = user::run(PROGRAM, &[PROGRAM], &["VICEBOOT_TEST=1"]).unwrap();
    let want = transcript(adapter);
    if e.code != 0 || e.output != want {
        let (g, x): (Vec<&str>, Vec<&str>) = (e.output.lines().collect(), want.lines().collect());
        let i = g.iter().zip(&x).position(|(a, b)| a != b).unwrap_or(g.len().min(x.len()));
        panic!("{what}: exit {}, line {}: got {:?}, want {:?}\nstderr: {}", e.code, i + 1, g.get(i), x.get(i), e.errout);
    }
    kprintln!("iec: {what}: LOAD, SAVE, directory, commands and reset through /dev/iec0 ({} ms)", (time::now_ns() - t0) / 1_000_000);
}

#[test_case]
fn without_an_adapter_there_is_no_device_file() {
    iec::remove();
    assert!(!iec::present());
    assert!(fs::read_dir("/bin/iectests").is_ok(), "the test program is not in the image");
    let e = user::run(PROGRAM, &[PROGRAM], &["VICEBOOT_TEST=1"]).unwrap();
    assert_eq!((e.code, e.output.as_str()), (2, "no adapter: no USB adapter for drives\n"), "stderr: {}", e.errout);
    kprintln!("iec: no adapter: /dev/iec0 does not exist");
}

#[test_case]
fn a_zoomfloppy_through_the_opencbm_functions() {
    let x = Xum1541::open(XumDevice::new(bus())).ok().expect("open the simulated xum1541");
    iec::install(Box::new(x), "simulated xum1541");
    run_program("xum1541 (ZoomFloppy), simulated", "ZoomFloppy / xum1541 (VICEBOOT)");
    iec::remove();
}

#[test_case]
fn an_xu1541_through_the_opencbm_functions() {
    let mut device = XuDevice::new(bus());
    // Every result takes three questions, some of them unanswered.
    device.busy_polls = 3;
    let x = Xu1541::open(device).ok().expect("open the simulated XU1541");
    iec::install(Box::new(x), "simulated XU1541");
    run_program("XU1541, simulated", "XU1541 (VICEBOOT)");
    iec::remove();
}

/// A drive that holds the bus must cost a timeout and a bus reset, never a
/// hang, and the adapter must work afterwards.
#[test_case]
fn a_drive_that_never_answers_does_not_hang_the_kernel() {
    let mut stuck = bus();
    stuck.drive(8).stuck = true;
    let x = Xum1541::open(XumDevice::new(stuck)).ok().expect("open the simulated xum1541");
    iec::install(Box::new(x), "simulated xum1541, stuck drive");
    let r = iec::with(|b: &mut dyn Bridge| b.listen(8, 15)).unwrap();
    assert_eq!(r, Err(Error::Timeout));
    // The reset freed the drive.
    let r = iec::with(|b: &mut dyn Bridge| {
        b.talk(8, 15)?;
        let mut c = [0u8; 2];
        let n = b.read(&mut c)?;
        b.untalk()?;
        Ok::<_, Error>((n, c))
    })
    .unwrap();
    assert_eq!(r, Ok((2, *b"73")));
    iec::remove();
    kprintln!("iec: a stuck drive: timeout, bus reset, then the drive answers");
}
