//! Real Commodore disk drives over USB (ADR 0031).
//!
//! Two families of adapters put a PC on the serial bus of a 1541:
//!
//! - the **xum1541**, sold ready-made as the **ZoomFloppy** (the same firmware
//!   on a board with a case): [`xum1541::Xum1541`];
//! - the older **XU1541**, built by hobbyists around an ATmega8:
//!   [`xu1541::Xu1541`].
//!
//! Both speak the bus at the level of the C64's KERNAL: LISTEN, TALK, OPEN,
//! CLOSE and bytes with EOI. The adapter's processor does the bit timing, so
//! nothing here is cycle-exact and fast loaders cannot work.
//!
//! This crate holds the host side of both protocols behind one trait,
//! [`Bridge`], over a small USB interface, [`Usb`]. It knows no USB controller:
//! the kernel gives it one, the tests give it [`sim`], simulated adapters with
//! a simulated drive.
//!
//! The protocol facts come from OpenCBM (GPL-2.0-or-later), read at
//! <https://github.com/zeldin/OpenCBM>: `xum1541/xum1541_types.h`,
//! `xum1541/commands.c`, `xum1541/iec.c`, `xu1541/include/xu1541_types.h`,
//! `xu1541/firmware/{main,xu1541}.c` and `opencbm/lib/plugin/{xum1541,xu1541}/`.
#![no_std]

extern crate alloc;
// For the tests' own lines of output (what something measured).
#[cfg(test)]
extern crate std;

pub mod blocks;
pub mod direct;
pub mod drivecode;
pub mod sim;
pub mod turbo;
pub mod xu1541;
pub mod xum1541;

/// What a USB transfer can fail with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbError {
    /// No answer within the time given.
    Timeout,
    /// The endpoint is stalled.
    Stall,
    /// The device is no longer there.
    Gone,
    /// Anything else.
    Other,
}

/// The USB side an adapter needs. All requests are class requests to the
/// device (`bmRequestType` 0x20 out, 0xA0 in), as both firmwares expect.
pub trait Usb {
    /// A control request that reads. Returns the number of bytes the device sent.
    fn control_in(&mut self, request: u8, value: u16, index: u16, buf: &mut [u8], timeout_ms: u32) -> Result<usize, UsbError>;
    /// A control request that writes `data` (which may be empty).
    fn control_out(&mut self, request: u8, value: u16, index: u16, data: &[u8], timeout_ms: u32) -> Result<(), UsbError>;
    /// One transfer to the bulk OUT endpoint.
    fn bulk_out(&mut self, data: &[u8], timeout_ms: u32) -> Result<(), UsbError>;
    /// One transfer from the bulk IN endpoint: ends when `buf` is full or with
    /// a short packet. Returns the number of bytes.
    fn bulk_in(&mut self, buf: &mut [u8], timeout_ms: u32) -> Result<usize, UsbError>;
    /// Clears a stall on both bulk endpoints.
    fn clear_halt(&mut self) -> Result<(), UsbError>;
    /// Waits.
    fn sleep_ms(&mut self, ms: u32);
    /// A clock, in milliseconds from anywhen.
    fn now_ms(&self) -> u64;
}

/// What an operation on the bridge can fail with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No drive answered on the serial bus (none with that number, or it is off).
    NoDevice,
    /// The drive, or the adapter, did not finish in time. The bus was reset.
    Timeout,
    /// The adapter is no longer plugged in.
    Gone,
    /// A USB transfer failed.
    Usb,
    /// The adapter answered something the protocol does not allow.
    Protocol,
    /// The adapter's firmware is too old; the version it reported.
    Firmware(u8, u8),
    /// The adapter sits in another mode (a tape drive is connected, or its
    /// boot loader runs).
    Mode,
    /// The adapter, or this driver for it, cannot do that (single lines and the `s2` transfer of
    /// [`turbo`]).
    Unsupported,
}

impl From<UsbError> for Error {
    fn from(e: UsbError) -> Self {
        match e {
            UsbError::Timeout => Error::Timeout,
            UsbError::Gone => Error::Gone,
            UsbError::Stall | UsbError::Other => Error::Usb,
        }
    }
}

/// Which adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// xum1541 firmware: ZoomFloppy and the other boards that run it.
    Xum1541,
    /// XU1541.
    Xu1541,
}

/// USB vendor and product number of the xum1541 (`XUM1541_VID`, `XUM1541_PID`).
pub const XUM1541_ID: (u16, u16) = (0x16d0, 0x0504);
/// USB vendor and product number of the XU1541 (`XU1541_VID`, `XU1541_PID`).
pub const XU1541_ID: (u16, u16) = (0x0403, 0xc632);

/// Tells the adapter from a device's USB numbers and product text.
///
/// OpenCBM asks for the text as well as the numbers: the xum1541's must
/// contain "xum1541", the XU1541's must be "xu1541" (its numbers belong to a
/// maker of USB chips and say little).
pub fn identify(vendor: u16, product: u16, text: &str) -> Option<Kind> {
    if (vendor, product) == XUM1541_ID && text.contains("xum1541") {
        Some(Kind::Xum1541)
    } else if (vendor, product) == XU1541_ID && text == "xu1541" {
        Some(Kind::Xu1541)
    } else {
        None
    }
}

/// What the adapter told about itself when it was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub kind: Kind,
    /// Firmware version: `(0, n)` for the xum1541, `(major, minor)` for the XU1541.
    pub firmware: (u8, u8),
    /// False when the xum1541 saw no drive on the bus yet (`XUM1541_NO_DEVICE`).
    pub drive_seen: bool,
}

/// A serial bus behind an adapter, as the C64's KERNAL sees it.
///
/// The address commands return `Err(Error::NoDevice)` when no drive answers.
pub trait Bridge {
    fn info(&self) -> Info;
    /// LISTEN `device`, with the secondary address for data (`$60 | secondary`).
    fn listen(&mut self, device: u8, secondary: u8) -> Result<(), Error>;
    /// TALK `device`, with the secondary address for data.
    fn talk(&mut self, device: u8, secondary: u8) -> Result<(), Error>;
    /// LISTEN `device` and OPEN channel `secondary` (`$F0 | secondary`); the
    /// file name follows with [`write`](Self::write), then [`unlisten`](Self::unlisten).
    fn open(&mut self, device: u8, secondary: u8) -> Result<(), Error>;
    /// LISTEN `device` and CLOSE channel `secondary` (`$E0 | secondary`).
    fn close(&mut self, device: u8, secondary: u8) -> Result<(), Error>;
    fn unlisten(&mut self) -> Result<(), Error>;
    fn untalk(&mut self) -> Result<(), Error>;
    /// Sends bytes to the listener, the last one with EOI. Returns how many the
    /// drive took.
    fn write(&mut self, data: &[u8]) -> Result<usize, Error>;
    /// Reads bytes from the talker. Fewer than asked for: the drive signalled
    /// EOI with the last one ([`eoi`](Self::eoi) tells) or stopped sending.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error>;
    /// [`read`](Self::read) for a talker that may stop for up to `stall_ms` somewhere in these
    /// bytes: a 1541 reads the next block of a file from the disk between two bytes
    /// ([`direct`]). An adapter that must not be asked anything while bytes move waits that
    /// much longer before it asks for the result.
    fn read_stalling(&mut self, buf: &mut [u8], _stall_ms: u32) -> Result<usize, Error> {
        self.read(buf)
    }
    /// Whether the last byte read came with EOI.
    fn eoi(&mut self) -> Result<bool, Error>;
    /// How often a LISTEN is sent again to a drive that holds the bus for as long as the
    /// adapter waits, before the bus is reset. 1: once and no more, for a drive that should
    /// answer. A C64 waits for a drive that formats a disk for as long as it takes.
    fn patience(&mut self, _rounds: u32) {}
    /// Pulls the bus's RESET line: every drive starts again. Takes over a second.
    fn reset(&mut self) -> Result<(), Error>;
    /// Tells the adapter that we are done (its light changes).
    fn shutdown(&mut self);
    /// What the adapter was asked and how it went, in a line for the log. Empty: nothing to tell.
    fn report(&self) -> alloc::string::String {
        alloc::string::String::new()
    }

    /// Can it set single lines and move bytes with the `s2` transfer? Then [`turbo`] can read
    /// blocks with code of its own in the drive.
    fn fast(&self) -> bool {
        false
    }
    /// The lines that are pulled low right now, by anyone: bits of [`line`].
    fn lines(&mut self) -> Result<u8, Error> {
        Err(Error::Unsupported)
    }
    /// Pulls the lines of `set` low and lets go of those of `release` (bits of [`line`]).
    fn set_lines(&mut self, _set: u8, _release: u8) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Sends bytes with the `s2` transfer: two bits at a time, each pair confirmed by the
    /// drive's code. Waits for the drive as long as it takes, up to the adapter's time limit.
    fn s2_write(&mut self, _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Receives exactly `buf.len()` bytes with the `s2` transfer.
    fn s2_read(&mut self, _buf: &mut [u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Waits without touching the adapter.
    fn sleep_ms(&mut self, _ms: u32) {}
    /// A clock, in milliseconds from anywhen. 0: it has none.
    fn now_ms(&self) -> u64 {
        0
    }
}

/// The lines of the serial bus as bits (OpenCBM's `IEC_DATA`, `IEC_CLOCK`, `IEC_ATN`).
pub mod line {
    pub const DATA: u8 = 0x01;
    pub const CLOCK: u8 = 0x02;
    pub const ATN: u8 = 0x04;
}

/// The bytes sent under ATN.
pub mod atn {
    pub const LISTEN: u8 = 0x20;
    pub const UNLISTEN: u8 = 0x3f;
    pub const TALK: u8 = 0x40;
    pub const UNTALK: u8 = 0x5f;
    /// Secondary address for data.
    pub const DATA: u8 = 0x60;
    pub const CLOSE: u8 = 0xe0;
    pub const OPEN: u8 = 0xf0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify_needs_numbers_and_text() {
        assert_eq!(identify(0x16d0, 0x0504, "xum1541 floppy adapter (ZOOMFLOPPY)"), Some(Kind::Xum1541));
        assert_eq!(identify(0x16d0, 0x0504, "something else"), None);
        assert_eq!(identify(0x0403, 0xc632, "xu1541"), Some(Kind::Xu1541));
        assert_eq!(identify(0x0403, 0xc632, "USB serial"), None);
        assert_eq!(identify(0x0403, 0x6001, "xu1541"), None);
    }
}
