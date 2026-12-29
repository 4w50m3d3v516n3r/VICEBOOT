//! The device side of the xum1541, after `xum1541/commands.c` and `iec.c`.

use super::Bus;
use crate::xum1541::*;
use crate::{Usb, UsbError};
use alloc::collections::VecDeque;
use alloc::vec::Vec;

/// A simulated xum1541 (ZoomFloppy) on a simulated bus.
pub struct XumDevice {
    pub bus: Bus,
    /// The firmware version it reports.
    pub version: u8,
    /// A tape drive is connected instead of the serial bus.
    pub tape: bool,
    /// Pulled out: every transfer fails.
    pub gone: bool,
    /// Between `INIT` and `SHUTDOWN`.
    in_progress: bool,
    stalled: bool,
    /// Waiting for a drive that never moves; only `INIT` ends that.
    hung: bool,
    eoi: bool,
    /// A WRITE whose data has not come yet: flags and length.
    pending: Option<(u8, usize)>,
    /// What the bulk IN endpoint will send, transfer by transfer.
    answers: VecDeque<Vec<u8>>,
}

impl XumDevice {
    pub fn new(bus: Bus) -> Self {
        XumDevice { bus, version: 7, tape: false, gone: false, in_progress: false, stalled: false, hung: false, eoi: false, pending: None, answers: VecDeque::new() }
    }

    fn status(&mut self, value: usize) {
        self.answers.push_back(alloc::vec![IO_READY, value as u8, (value >> 8) as u8]);
    }

    fn ready(&self) -> Result<(), UsbError> {
        if self.gone {
            Err(UsbError::Gone)
        } else if self.hung {
            Err(UsbError::Timeout)
        } else if self.stalled {
            Err(UsbError::Stall)
        } else {
            Ok(())
        }
    }
}

impl Usb for XumDevice {
    fn control_in(&mut self, request: u8, _value: u16, _index: u16, buf: &mut [u8], _ms: u32) -> Result<usize, UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        if request != INIT {
            return Err(UsbError::Stall);
        }
        let mut state = 0;
        if self.tape {
            state |= TAPE_PRESENT;
        }
        if self.in_progress {
            // The last user never said SHUTDOWN: reset the bus, drop what was
            // going on, stall until the host clears it.
            state |= DOING_RESET;
            self.bus.reset();
            self.stalled = true;
            self.hung = false;
            self.pending = None;
            self.answers.clear();
        }
        self.in_progress = true;
        if !self.bus.drives.iter().any(|d| d.powered) {
            state |= NO_DEVICE;
        }
        let answer = [self.version, 0x13, state, 0, 0, 0, 0, 0];
        let n = buf.len().min(8);
        buf[..n].copy_from_slice(&answer[..n]);
        Ok(n)
    }

    fn control_out(&mut self, request: u8, _value: u16, _index: u16, _data: &[u8], _ms: u32) -> Result<(), UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        match request {
            RESET => self.bus.reset(),
            SHUTDOWN => self.in_progress = false,
            _ => return Err(UsbError::Stall),
        }
        Ok(())
    }

    fn bulk_out(&mut self, data: &[u8], _ms: u32) -> Result<(), UsbError> {
        self.ready()?;
        if let Some((flags, len)) = self.pending.take() {
            assert_eq!(data.len(), len, "the data of a WRITE has another length than announced");
            self.eoi = false;
            let taken = if flags & WRITE_ATN != 0 { self.bus.atn(data) } else { self.bus.write(data) };
            match taken {
                // The turnaround waits for a CLK nobody pulls ("Wait forever for device"); the
                // host gives up, and INIT ends it.
                Ok(_) if self.bus.nobody_talks => self.hung = true,
                Ok(n) => self.status(n),
                Err(_) => self.hung = true,
            }
            return Ok(());
        }
        assert_eq!(data.len(), 4, "a command has 4 bytes");
        let len = u16::from_le_bytes([data[2], data[3]]) as usize;
        match data[0] {
            READ => {
                assert_eq!(data[1] & 0xf0, PROTO_CBM, "only the plain protocol is simulated");
                if self.eoi {
                    // iec_raw_read: nothing after EOI until something is written
                    self.answers.push_back(Vec::new());
                } else {
                    match self.bus.read(len) {
                        Ok((bytes, eoi)) => {
                            self.eoi = eoi;
                            self.answers.push_back(bytes);
                        }
                        Err(_) => self.hung = true,
                    }
                }
            }
            WRITE => {
                assert_eq!(data[1] & 0xf0, PROTO_CBM, "only the plain protocol is simulated");
                if len == 0 { self.status(0) } else { self.pending = Some((data[1] & 0x0f, len)) }
            }
            GET_EOI => self.status(self.eoi as usize),
            CLEAR_EOI => {
                self.eoi = false;
                self.status(0);
            }
            _ => self.status(0),
        }
        Ok(())
    }

    fn bulk_in(&mut self, buf: &mut [u8], _ms: u32) -> Result<usize, UsbError> {
        self.ready()?;
        let Some(a) = self.answers.pop_front() else { return Err(UsbError::Timeout) };
        assert!(a.len() <= buf.len(), "the host asks for less than the device sends");
        buf[..a.len()].copy_from_slice(&a);
        Ok(a.len())
    }

    fn clear_halt(&mut self) -> Result<(), UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        self.stalled = false;
        Ok(())
    }

    fn sleep_ms(&mut self, _ms: u32) {}
    fn now_ms(&self) -> u64 {
        0
    }
}
