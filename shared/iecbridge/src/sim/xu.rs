//! The device side of the XU1541, after `xu1541/firmware/main.c` and `xu1541.c`.

use super::Bus;
use crate::xu1541::*;
use crate::{Usb, UsbError, atn};
use alloc::vec::Vec;

const IO_IDLE: u8 = 0;
const IO_ASYNC: u8 = 7;

/// A simulated XU1541 on a simulated bus.
pub struct XuDevice {
    pub bus: Bus,
    /// The firmware version it reports.
    pub version: (u8, u8),
    pub capabilities: u16,
    /// Pulled out: every transfer fails.
    pub gone: bool,
    /// How many questions for a result find the adapter still at work: every
    /// other one fails, as the real one is deaf while it moves a byte.
    pub busy_polls: u8,
    busy_left: u8,
    /// Waiting for a drive that never moves; only `RESET` ends that.
    hung: bool,
    state: u8,
    result: u8,
    buffer: Vec<u8>,
    eoi: bool,
}

impl XuDevice {
    pub fn new(bus: Bus) -> Self {
        XuDevice { bus, version: (1, 0x18), capabilities: 0x00f7, gone: false, busy_polls: 0, busy_left: 0, hung: false, state: IO_IDLE, result: 0, buffer: Vec::new(), eoi: false }
    }

    fn done(&mut self, state: u8, result: u8) {
        self.state = state;
        self.result = result;
        self.busy_left = self.busy_polls;
    }

    /// Bytes under ATN; the result is 0 when all were acknowledged.
    fn address(&mut self, bytes: &[u8]) {
        self.eoi = false;
        match self.bus.atn(bytes) {
            Ok(n) => self.done(IO_RESULT, (n != bytes.len()) as u8),
            Err(_) => self.hung = true,
        }
    }
}

impl Usb for XuDevice {
    fn control_in(&mut self, request: u8, value: u16, _index: u16, buf: &mut [u8], _ms: u32) -> Result<usize, UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        let (device, secondary) = (value as u8, (value >> 8) as u8);
        let mut answer = Vec::new();
        match request {
            INFO => {
                answer.extend_from_slice(&[self.version.0, self.version.1, self.capabilities as u8, (self.capabilities >> 8) as u8, 1, 0]);
            }
            RESET => {
                self.bus.reset();
                self.hung = false;
                self.state = IO_IDLE;
                self.busy_left = 0;
            }
            GET_RESULT => {
                if self.hung {
                    return Err(UsbError::Other);
                }
                if self.busy_left > 0 {
                    self.busy_left -= 1;
                    if self.busy_left % 2 == 0 {
                        return Err(UsbError::Other);
                    }
                    answer.extend_from_slice(&[IO_ASYNC, 0]);
                } else {
                    answer.extend_from_slice(&[self.state, self.result]);
                }
            }
            _ if self.hung => return Err(UsbError::Other),
            LISTEN => self.address(&[atn::LISTEN | device, atn::DATA | secondary]),
            TALK => self.address(&[atn::TALK | device, atn::DATA | secondary]),
            OPEN => self.address(&[atn::LISTEN | device, atn::OPEN | secondary]),
            CLOSE => self.address(&[atn::LISTEN | device, atn::CLOSE | secondary]),
            UNLISTEN => self.address(&[atn::UNLISTEN]),
            UNTALK => self.address(&[atn::UNTALK]),
            GET_EOI => answer.push(self.eoi as u8),
            CLEAR_EOI => self.eoi = false,
            REQUEST_READ => {
                let want = (value as usize).min(MAX_TRANSFER);
                if self.eoi {
                    self.buffer.clear();
                    self.done(IO_READ_DONE, 0);
                } else {
                    match self.bus.read(want) {
                        Ok((bytes, eoi)) => {
                            self.eoi = eoi;
                            self.buffer = bytes;
                            self.done(IO_READ_DONE, 0);
                        }
                        Err(_) => self.hung = true,
                    }
                }
            }
            READ if self.state == IO_READ_DONE && self.busy_left == 0 => {
                let n = (value as usize).min(self.buffer.len());
                answer.extend(self.buffer.drain(..n));
                if self.buffer.is_empty() {
                    self.state = IO_IDLE;
                }
            }
            _ => {}
        }
        let n = answer.len().min(buf.len());
        buf[..n].copy_from_slice(&answer[..n]);
        Ok(n)
    }

    fn control_out(&mut self, request: u8, value: u16, _index: u16, data: &[u8], _ms: u32) -> Result<(), UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        if self.hung {
            return Err(UsbError::Other);
        }
        if request == WRITE {
            assert_eq!(value as usize, data.len(), "the data of a WRITE has another length than announced");
            assert!(data.len() <= MAX_TRANSFER, "more than the adapter's buffer holds");
            self.eoi = false;
            match self.bus.write(data) {
                Ok(n) => self.done(IO_RESULT, n as u8),
                Err(_) => self.hung = true,
            }
        }
        Ok(())
    }

    fn bulk_out(&mut self, _data: &[u8], _ms: u32) -> Result<(), UsbError> {
        Err(UsbError::Other)
    }
    fn bulk_in(&mut self, _buf: &mut [u8], _ms: u32) -> Result<usize, UsbError> {
        Err(UsbError::Other)
    }
    fn clear_halt(&mut self) -> Result<(), UsbError> {
        Ok(())
    }
    fn sleep_ms(&mut self, _ms: u32) {}
}
