//! A USB side that expects an exact list of transfers, for the tests of the
//! bytes on the wire.

use crate::{Usb, UsbError};
use alloc::vec::Vec;

#[derive(Debug)]
pub enum Step {
    /// request, value, index, the answer
    ControlIn(u8, u16, u16, &'static [u8]),
    ControlInFails(u8, UsbError),
    /// request, value, index, the data expected
    ControlOut(u8, u16, u16, &'static [u8]),
    BulkOut(&'static [u8]),
    BulkOutFails(UsbError),
    BulkIn(&'static [u8]),
    BulkInFails(UsbError),
    ClearHalt,
}

pub struct Script {
    steps: Vec<Step>,
    at: usize,
    /// The waits asked for, added up.
    pub slept_ms: u32,
}

impl Script {
    pub fn new(steps: Vec<Step>) -> Self {
        Script { steps, at: 0, slept_ms: 0 }
    }
    fn next(&mut self, what: &str) -> &Step {
        let s = self.steps.get(self.at).unwrap_or_else(|| panic!("step {}: {what}, but the script is over", self.at));
        self.at += 1;
        s
    }
    /// Every step must have happened.
    pub fn finish(self) {
        assert_eq!(self.at, self.steps.len(), "the script has steps left: {:?}", &self.steps[self.at..]);
    }
}

impl Usb for Script {
    fn control_in(&mut self, request: u8, value: u16, index: u16, buf: &mut [u8], _ms: u32) -> Result<usize, UsbError> {
        let at = self.at;
        match self.next("control in") {
            Step::ControlIn(r, v, i, answer) => {
                assert_eq!((request, value, index), (*r, *v, *i), "step {at}");
                let n = answer.len().min(buf.len());
                buf[..n].copy_from_slice(&answer[..n]);
                Ok(n)
            }
            Step::ControlInFails(r, e) => {
                assert_eq!(request, *r, "step {at}");
                Err(*e)
            }
            s => panic!("step {at}: control in {request}, expected {s:?}"),
        }
    }
    fn control_out(&mut self, request: u8, value: u16, index: u16, data: &[u8], _ms: u32) -> Result<(), UsbError> {
        let at = self.at;
        match self.next("control out") {
            Step::ControlOut(r, v, i, d) => {
                assert_eq!((request, value, index, data), (*r, *v, *i, *d), "step {at}");
                Ok(())
            }
            s => panic!("step {at}: control out {request}, expected {s:?}"),
        }
    }
    fn bulk_out(&mut self, data: &[u8], _ms: u32) -> Result<(), UsbError> {
        let at = self.at;
        match self.next("bulk out") {
            Step::BulkOut(d) => {
                assert_eq!(data, *d, "step {at}");
                Ok(())
            }
            Step::BulkOutFails(e) => Err(*e),
            s => panic!("step {at}: bulk out {data:02x?}, expected {s:?}"),
        }
    }
    fn bulk_in(&mut self, buf: &mut [u8], _ms: u32) -> Result<usize, UsbError> {
        let at = self.at;
        match self.next("bulk in") {
            Step::BulkIn(d) => {
                assert!(d.len() <= buf.len(), "step {at}: the device sends more than was asked for");
                buf[..d.len()].copy_from_slice(d);
                Ok(d.len())
            }
            Step::BulkInFails(e) => Err(*e),
            s => panic!("step {at}: bulk in, expected {s:?}"),
        }
    }
    fn clear_halt(&mut self) -> Result<(), UsbError> {
        let at = self.at;
        match self.next("clear halt") {
            Step::ClearHalt => Ok(()),
            s => panic!("step {at}: clear halt, expected {s:?}"),
        }
    }
    fn now_ms(&self) -> u64 {
        self.slept_ms as u64
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.slept_ms += ms;
    }
}
