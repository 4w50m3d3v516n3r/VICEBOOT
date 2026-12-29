//! The xum1541 protocol, host side: ZoomFloppy and every other board with
//! this firmware.
//!
//! Three control requests manage the adapter (`INIT`, `RESET`, `SHUTDOWN`).
//! Everything else is a 4-byte command on the bulk OUT endpoint, followed by
//! data in one direction, followed for most commands by a 3-byte status on the
//! bulk IN endpoint: `[state, value low, value high]`.
//!
//! ```text
//! write n bytes:  OUT [9, $10|flags, n lo, n hi]   OUT data   IN [2, taken lo, taken hi]
//! read n bytes:   OUT [8, $10, n lo, n hi]         IN data (short packet = fewer)
//! was it EOI?:    OUT [23, 0, 0, 0]                IN [2, 0 or 1, 0]
//! ```
//!
//! A read has no status: fewer bytes than asked for is all the adapter says.

use crate::{Bridge, Error, Info, Kind, Usb, UsbError, atn};

/// Control requests (`XUM1541_INIT` ..).
pub const INIT: u8 = 1;
pub const RESET: u8 = 2;
pub const SHUTDOWN: u8 = 3;

/// Bulk commands.
pub const READ: u8 = 8;
pub const WRITE: u8 = 9;
pub const GET_EOI: u8 = 16 + 7;
pub const CLEAR_EOI: u8 = 16 + 8;

/// The plain serial protocol, for [`READ`] and [`WRITE`] (`XUM1541_CBM`).
pub const PROTO_CBM: u8 = 1 << 4;
/// [`WRITE`]: the bytes are a TALK address; the adapter turns the bus around after them.
pub const WRITE_TALK: u8 = 1 << 0;
/// [`WRITE`]: send the bytes under ATN.
pub const WRITE_ATN: u8 = 1 << 1;

/// Status states.
pub const IO_BUSY: u8 = 1;
pub const IO_READY: u8 = 2;
pub const IO_ERROR: u8 = 3;

/// `INIT` answer, byte 1: capabilities.
pub const CAP_CBM: u8 = 0x01;
/// `INIT` answer, byte 2: what the adapter found.
pub const DOING_RESET: u8 = 0x01;
pub const NO_DEVICE: u8 = 0x02;
pub const TAPE_PRESENT: u8 = 0x20;

/// The oldest firmware this code talks to. OpenCBM's plugin of 2020 takes
/// version 7 and nothing else, because it also uses the commands for copying
/// protected disks, which changed. The plain commands used here did not, so
/// newer firmware is accepted.
pub const MIN_FIRMWARE: u8 = 7;

/// Most bytes in one READ or WRITE (`XUM_MAX_XFER_SIZE`).
pub const MAX_TRANSFER: usize = 32768;

/// Time for a control request. `RESET` holds the line for 30 ms and then waits
/// until the drive is back, about 1.2 s (OpenCBM: 1.65 s).
pub const CONTROL_MS: u32 = 3000;
/// Time for the bulk command and for data to the adapter.
pub const COMMAND_MS: u32 = 1000;
/// Time for an answer that depends on the drive. The adapter waits without
/// limit for a drive that is busy; formatting a disk takes a 1541 about 80 s.
pub const DRIVE_MS: u32 = 120_000;

/// An opened xum1541.
pub struct Xum1541<U: Usb> {
    usb: U,
    info: Info,
    /// Time for answers that depend on the drive.
    pub drive_ms: u32,
}

impl<U: Usb> Xum1541<U> {
    /// Opens the adapter: reads its version and what it found on the bus.
    pub fn open(usb: U) -> Result<Self, (Error, U)> {
        let mut x = Xum1541 { usb, info: Info { kind: Kind::Xum1541, firmware: (0, 0), drive_seen: false }, drive_ms: DRIVE_MS };
        match x.init() {
            Ok(()) => Ok(x),
            Err(e) => Err((e, x.usb)),
        }
    }

    /// The `INIT` request. After a command that was cut off, the adapter
    /// resets the bus and stalls both endpoints; the stall is cleared here.
    fn init(&mut self) -> Result<(), Error> {
        let mut b = [0u8; 8];
        let n = self.usb.control_in(INIT, 0, 0, &mut b, CONTROL_MS)?;
        if n < 3 {
            return Err(Error::Protocol);
        }
        let (version, caps, state) = (b[0], b[1], b[2]);
        self.info.firmware = (0, version);
        if version < MIN_FIRMWARE {
            return Err(Error::Firmware(0, version));
        }
        if state & DOING_RESET != 0 {
            self.usb.clear_halt()?;
        }
        if caps & CAP_CBM == 0 || state & TAPE_PRESENT != 0 {
            return Err(Error::Mode);
        }
        self.info.drive_seen = state & NO_DEVICE == 0;
        Ok(())
    }

    /// After a timeout the adapter still waits for the drive. `INIT` is the
    /// one thing it listens to then: it resets the bus and gives up the command.
    fn recover(&mut self, e: UsbError) -> Error {
        if e == UsbError::Timeout || e == UsbError::Stall {
            let _ = self.init();
        }
        e.into()
    }

    /// Waits for the status of a command. Returns its value.
    fn status(&mut self) -> Result<u16, Error> {
        loop {
            let mut s = [0u8; 3];
            let n = match self.usb.bulk_in(&mut s, self.drive_ms) {
                Ok(n) => n,
                Err(e) => return Err(self.recover(e)),
            };
            if n != 3 {
                return Err(Error::Protocol);
            }
            match s[0] {
                IO_BUSY => continue,
                IO_READY => return Ok(u16::from_le_bytes([s[1], s[2]])),
                IO_ERROR => return Err(Error::Usb),
                _ => return Err(Error::Protocol),
            }
        }
    }

    fn command(&mut self, c: [u8; 4]) -> Result<(), Error> {
        self.usb.bulk_out(&c, COMMAND_MS).map_err(|e| self.recover(e))
    }

    /// A command without data.
    fn ioctl(&mut self, cmd: u8) -> Result<u16, Error> {
        self.command([cmd, 0, 0, 0])?;
        self.status()
    }

    /// WRITE with `flags`. Returns how many bytes went onto the bus.
    fn write_flags(&mut self, flags: u8, data: &[u8]) -> Result<usize, Error> {
        let mut done = 0;
        for chunk in data.chunks(MAX_TRANSFER) {
            let n = chunk.len() as u16;
            self.command([WRITE, PROTO_CBM | flags, n as u8, (n >> 8) as u8])?;
            if let Err(e) = self.usb.bulk_out(chunk, COMMAND_MS) {
                return Err(self.recover(e));
            }
            let taken = self.status()? as usize;
            done += taken;
            if taken < chunk.len() {
                break;
            }
        }
        Ok(done)
    }

    /// Bytes under ATN: all of them taken, or no drive is there.
    fn address(&mut self, flags: u8, bytes: &[u8]) -> Result<(), Error> {
        if self.write_flags(WRITE_ATN | flags, bytes)? == bytes.len() { Ok(()) } else { Err(Error::NoDevice) }
    }

    /// The USB side, for tests that change the simulated device.
    pub fn usb_mut(&mut self) -> &mut U {
        &mut self.usb
    }

    /// Gives the USB side back.
    pub fn into_usb(self) -> U {
        self.usb
    }
}

impl<U: Usb> Bridge for Xum1541<U> {
    fn info(&self) -> Info {
        self.info
    }
    fn listen(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(0, &[atn::LISTEN | device, atn::DATA | secondary])
    }
    fn talk(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(WRITE_TALK, &[atn::TALK | device, atn::DATA | secondary])
    }
    fn open(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(0, &[atn::LISTEN | device, atn::OPEN | secondary])
    }
    fn close(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(0, &[atn::LISTEN | device, atn::CLOSE | secondary])
    }
    fn unlisten(&mut self) -> Result<(), Error> {
        self.address(0, &[atn::UNLISTEN])
    }
    fn untalk(&mut self) -> Result<(), Error> {
        self.address(0, &[atn::UNTALK])
    }
    fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        self.write_flags(0, data)
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let mut done = 0;
        while done < buf.len() {
            let want = (buf.len() - done).min(MAX_TRANSFER);
            self.command([READ, PROTO_CBM, want as u8, (want >> 8) as u8])?;
            let ms = self.drive_ms;
            let n = match self.usb.bulk_in(&mut buf[done..done + want], ms) {
                Ok(n) => n,
                Err(e) => return Err(self.recover(e)),
            };
            done += n;
            if n < want {
                break;
            }
        }
        Ok(done)
    }
    fn eoi(&mut self) -> Result<bool, Error> {
        Ok(self.ioctl(GET_EOI)? != 0)
    }
    fn reset(&mut self) -> Result<(), Error> {
        self.usb.control_out(RESET, 0, 0, &[], CONTROL_MS)?;
        Ok(())
    }
    fn shutdown(&mut self) {
        let _ = self.usb.control_out(SHUTDOWN, 0, 0, &[], COMMAND_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::script::{Script, Step::*};

    fn opened(mut steps: alloc::vec::Vec<crate::sim::script::Step>) -> Xum1541<Script> {
        steps.insert(0, ControlIn(INIT, 0, 0, &[7, 0x13, 0, 0, 0, 0, 0, 0]));
        Xum1541::open(Script::new(steps)).ok().unwrap()
    }

    // The bytes below are what OpenCBM's plugin sends (xum1541.c, archlib.c).

    #[test]
    fn listen_talk_open_close_on_the_wire() {
        let mut x = opened(alloc::vec![
            BulkOut(&[9, 0x12, 2, 0]), BulkOut(&[0x28, 0x6f]), BulkIn(&[2, 2, 0]),
            BulkOut(&[9, 0x13, 2, 0]), BulkOut(&[0x49, 0x62]), BulkIn(&[2, 2, 0]),
            BulkOut(&[9, 0x12, 2, 0]), BulkOut(&[0x28, 0xf1]), BulkIn(&[2, 2, 0]),
            BulkOut(&[9, 0x12, 2, 0]), BulkOut(&[0x28, 0xe1]), BulkIn(&[2, 2, 0]),
            BulkOut(&[9, 0x12, 1, 0]), BulkOut(&[0x3f]), BulkIn(&[2, 1, 0]),
            BulkOut(&[9, 0x12, 1, 0]), BulkOut(&[0x5f]), BulkIn(&[2, 1, 0]),
        ]);
        assert_eq!(x.info(), Info { kind: Kind::Xum1541, firmware: (0, 7), drive_seen: true });
        x.listen(8, 15).unwrap();
        x.talk(9, 2).unwrap();
        x.open(8, 1).unwrap();
        x.close(8, 1).unwrap();
        x.unlisten().unwrap();
        x.untalk().unwrap();
        x.into_usb().finish();
    }

    #[test]
    fn no_drive_answers() {
        let mut x = opened(alloc::vec![BulkOut(&[9, 0x12, 2, 0]), BulkOut(&[0x2b, 0x6f]), BulkIn(&[2, 0, 0])]);
        assert_eq!(x.listen(11, 15), Err(Error::NoDevice));
        x.into_usb().finish();
    }

    #[test]
    fn data_and_eoi_on_the_wire() {
        let mut x = opened(alloc::vec![
            BulkOut(&[9, 0x10, 3, 0]), BulkOut(b"I0\r"), BulkIn(&[1, 0, 0]), BulkIn(&[2, 3, 0]),
            BulkOut(&[8, 0x10, 5, 0]), BulkIn(b"00,"),
            BulkOut(&[23, 0, 0, 0]), BulkIn(&[2, 1, 0]),
            BulkOut(&[8, 0x10, 1, 0]), BulkIn(b""),
            BulkOut(&[23, 0, 0, 0]), BulkIn(&[2, 0, 0]),
        ]);
        assert_eq!(x.write(b"I0\r"), Ok(3));
        let mut b = [0u8; 5];
        assert_eq!(x.read(&mut b), Ok(3));
        assert_eq!(&b[..3], b"00,");
        assert_eq!(x.eoi(), Ok(true));
        assert_eq!(x.read(&mut b[..1]), Ok(0));
        assert_eq!(x.eoi(), Ok(false));
        x.into_usb().finish();
    }

    #[test]
    fn reset_and_shutdown_are_control_requests() {
        let mut x = opened(alloc::vec![ControlOut(RESET, 0, 0, &[]), ControlOut(SHUTDOWN, 0, 0, &[])]);
        x.reset().unwrap();
        x.shutdown();
        x.into_usb().finish();
    }

    #[test]
    fn old_firmware_is_refused() {
        let s = Script::new(alloc::vec![ControlIn(INIT, 0, 0, &[6, 0x13, 0, 0, 0, 0, 0, 0])]);
        assert_eq!(Xum1541::open(s).err().map(|e| e.0), Some(Error::Firmware(0, 6)));
    }

    #[test]
    fn newer_firmware_is_taken() {
        let s = Script::new(alloc::vec![ControlIn(INIT, 0, 0, &[8, 0x13, NO_DEVICE, 0, 0, 0, 0, 0])]);
        let x = Xum1541::open(s).ok().unwrap();
        assert_eq!(x.info(), Info { kind: Kind::Xum1541, firmware: (0, 8), drive_seen: false });
    }

    #[test]
    fn a_tape_drive_on_the_adapter_is_another_mode() {
        let s = Script::new(alloc::vec![ControlIn(INIT, 0, 0, &[7, 0x13, TAPE_PRESENT, 0, 0, 0, 0, 0])]);
        assert_eq!(Xum1541::open(s).err().map(|e| e.0), Some(Error::Mode));
    }

    #[test]
    fn init_after_a_cut_off_command_clears_the_stall() {
        let s = Script::new(alloc::vec![ControlIn(INIT, 0, 0, &[7, 0x13, DOING_RESET, 0, 0, 0, 0, 0]), ClearHalt]);
        Xum1541::open(s).ok().unwrap().into_usb().finish();
    }

    #[test]
    fn a_drive_that_never_answers_ends_in_a_reset_not_a_hang() {
        let mut x = opened(alloc::vec![
            BulkOut(&[9, 0x10, 1, 0]), BulkOut(&[0x41]), BulkInFails(UsbError::Timeout),
            // recover(): INIT, the adapter says it reset the bus, the stall is cleared
            ControlIn(INIT, 0, 0, &[7, 0x13, DOING_RESET, 0, 0, 0, 0, 0]), ClearHalt,
            // and the next command works
            BulkOut(&[23, 0, 0, 0]), BulkIn(&[2, 0, 0]),
        ]);
        assert_eq!(x.write(&[0x41]), Err(Error::Timeout));
        assert_eq!(x.eoi(), Ok(false));
        x.into_usb().finish();
    }

    #[test]
    fn an_unplugged_adapter_is_gone() {
        let mut x = opened(alloc::vec![BulkOutFails(UsbError::Gone)]);
        assert_eq!(x.listen(8, 0), Err(Error::Gone));
        x.into_usb().finish();
    }

    #[test]
    fn a_wrong_status_is_a_protocol_error() {
        let mut x = opened(alloc::vec![BulkOut(&[23, 0, 0, 0]), BulkIn(&[2, 0]), BulkOut(&[23, 0, 0, 0]), BulkIn(&[9, 0, 0])]);
        assert_eq!(x.eoi(), Err(Error::Protocol));
        assert_eq!(x.eoi(), Err(Error::Protocol));
        x.into_usb().finish();
    }
}
