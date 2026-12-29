//! The XU1541 protocol, host side.
//!
//! The XU1541 is a low-speed USB device whose USB is done in software, so it
//! has only the control endpoint, and while it moves a byte over the serial
//! bus it cannot answer USB at all. Everything that touches the bus is
//! therefore asked for, then waited for by asking `GET_RESULT` again and
//! again; transfers that fail in between are expected.
//!
//! **Ask gently.** Its USB is an interrupt routine (usbtiny) that runs for
//! every packet sent to it and answers NAK while the firmware works the bus.
//! An xHCI controller repeats a NAKed request at once, again and again (the
//! USB 1.1 controllers the XU1541 was made with waited for the next frame), so
//! a question that waits keeps the AVR in that routine, and only the bit reads
//! are protected (`cli`). Sending a byte, and the turnaround after it that the
//! firmware itself calls timing-critical, are not: a drive then sees a false
//! EOI and a command arrives cut short. So: first wait as long as the bus work
//! takes, then ask in short windows with pauses in between.
//!
//! ```text
//! listen:        IN  req 4, value (secondary << 8) | device     then GET_RESULT until [6, 0 = fine]
//! write n ≤ 128: OUT req 2, value n, data                       then GET_RESULT until [6, taken]
//! read n ≤ 128:  IN  req 12, value n                            then GET_RESULT until [2, _]
//!                IN  req 1, value n -> the bytes
//! ```

use crate::{Bridge, Error, Info, Kind, Usb, UsbError};

/// Requests (`XU1541_INFO` ..).
pub const INFO: u8 = 0;
pub const READ: u8 = 1;
pub const WRITE: u8 = 2;
pub const TALK: u8 = 3;
pub const LISTEN: u8 = 4;
pub const UNTALK: u8 = 5;
pub const UNLISTEN: u8 = 6;
pub const OPEN: u8 = 7;
pub const CLOSE: u8 = 8;
pub const RESET: u8 = 9;
pub const GET_EOI: u8 = 10;
pub const CLEAR_EOI: u8 = 11;
pub const REQUEST_READ: u8 = 12;
pub const GET_RESULT: u8 = 13;

/// `GET_RESULT`, first byte: what the adapter is doing.
pub const IO_READ_DONE: u8 = 2;
pub const IO_RESULT: u8 = 6;

/// `INFO`, bytes 2 and 3: capabilities.
pub const CAP_CBM: u16 = 0x0001;
pub const CAP_BOOTLOADER: u16 = 0x4000;

/// The oldest firmware: "x.08", as OpenCBM asks (version x.06 changed everything).
pub const MIN_FIRMWARE_MINOR: u8 = 8;

/// The adapter's buffer (`XU1541_IO_BUFFER_SIZE`).
pub const MAX_TRANSFER: usize = 128;

/// Time for one control request.
pub const CONTROL_MS: u32 = 1000;
/// Time for one question for the result: an idle XU1541 answers within a
/// millisecond or two; one that is still at work makes the request wait, and
/// it is taken back after this.
pub const ASK_MS: u32 = 8;
/// Pause after the adapter was still at work.
pub const PAUSE_MS: u32 = 15;
/// What a byte on the bus takes, in microseconds, to wait before the first
/// question: sending (8 bits of 90 µs, the drive's handshake, 100 µs after)
/// and receiving (the drive's own pace).
pub const SEND_US: u32 = 1500;
pub const RECEIVE_US: u32 = 1200;
/// Time until a result must be there. The firmware itself gives up on a drive
/// after 20 s (`XU1541_W4L_TIMEOUT`).
pub const DRIVE_MS: u32 = 25_000;
/// How long the firmware waits for a talker before it ends a read with no
/// bytes (`xu1541_handle`: 50000 times 20 µs).
pub const TALKER_MS: u32 = 1000;
/// Pause between two questions for the result. OpenCBM waits 25 ms; the
/// adapter is done with one byte far sooner, and VICE asks byte by byte.
pub const POLL_MS: u32 = 2;

/// An opened XU1541.
pub struct Xu1541<U: Usb> {
    usb: U,
    info: Info,
    /// Time until a result must be there.
    pub drive_ms: u32,
}

impl<U: Usb> Xu1541<U> {
    /// Opens the adapter: reads its version and capabilities.
    pub fn open(mut usb: U) -> Result<Self, (Error, U)> {
        let mut b = [0u8; 4];
        let n = match usb.control_in(INFO, 0, 0, &mut b, CONTROL_MS) {
            Ok(n) => n,
            Err(e) => return Err((e.into(), usb)),
        };
        if n != 4 {
            return Err((Error::Protocol, usb));
        }
        let caps = u16::from_le_bytes([b[2], b[3]]);
        if caps & CAP_BOOTLOADER != 0 || caps & CAP_CBM == 0 {
            return Err((Error::Mode, usb));
        }
        if b[1] < MIN_FIRMWARE_MINOR {
            return Err((Error::Firmware(b[0], b[1]), usb));
        }
        let info = Info { kind: Kind::Xu1541, firmware: (b[0], b[1]), drive_seen: true };
        Ok(Xu1541 { usb, info, drive_ms: DRIVE_MS })
    }

    /// Asks for the result until the adapter is in state `want`, after waiting
    /// `bytes` bytes' worth of `us_each` (see the module text). Returns the
    /// result byte.
    fn result(&mut self, want: u8, bytes: usize, us_each: u32) -> Result<u8, Error> {
        let first = ((bytes as u32 * us_each).div_ceil(1000)).max(POLL_MS);
        self.usb.sleep_ms(first);
        let mut waited = first;
        loop {
            let mut r = [0u8; 2];
            let pause = match self.usb.control_in(GET_RESULT, 0, 0, &mut r, ASK_MS) {
                Ok(2) if r[0] == want => return Ok(r[1]),
                Err(UsbError::Gone) => return Err(Error::Gone),
                // At work: it answered "not yet", made the question wait, or was
                // deaf while it read a byte.
                Ok(_) => PAUSE_MS,
                Err(UsbError::Timeout) => {
                    waited += ASK_MS;
                    PAUSE_MS
                }
                Err(_) => PAUSE_MS,
            };
            waited += pause;
            if waited >= self.drive_ms {
                // Free the bus for the next try; the adapter has no "give up".
                let _ = self.usb.control_in(RESET, 0, 0, &mut [], CONTROL_MS);
                return Err(Error::Timeout);
            }
            self.usb.sleep_ms(pause);
        }
    }

    /// One of the six address commands: one or two bytes under ATN.
    fn address(&mut self, cmd: u8, device: u8, secondary: u8) -> Result<(), Error> {
        self.usb.control_in(cmd, (secondary as u16) << 8 | device as u16, 0, &mut [], CONTROL_MS)?;
        if self.result(IO_RESULT, 2, SEND_US)? == 0 { Ok(()) } else { Err(Error::NoDevice) }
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

impl<U: Usb> Bridge for Xu1541<U> {
    fn info(&self) -> Info {
        self.info
    }
    fn listen(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(LISTEN, device, secondary)
    }
    fn talk(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(TALK, device, secondary)
    }
    fn open(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(OPEN, device, secondary)
    }
    fn close(&mut self, device: u8, secondary: u8) -> Result<(), Error> {
        self.address(CLOSE, device, secondary)
    }
    fn unlisten(&mut self) -> Result<(), Error> {
        self.address(UNLISTEN, 0, 0)
    }
    fn untalk(&mut self) -> Result<(), Error> {
        self.address(UNTALK, 0, 0)
    }
    fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        let mut done = 0;
        for chunk in data.chunks(MAX_TRANSFER) {
            self.usb.control_out(WRITE, chunk.len() as u16, 0, chunk, CONTROL_MS)?;
            // The result is the number of bytes the drive took. (OpenCBM counts
            // the whole chunk even when the drive took none.)
            let taken = self.result(IO_RESULT, chunk.len(), SEND_US)? as usize;
            done += taken.min(chunk.len());
            if taken < chunk.len() {
                break;
            }
        }
        Ok(done)
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let mut done = 0;
        let mut waited = 0;
        while done < buf.len() {
            let want = (buf.len() - done).min(MAX_TRANSFER);
            self.usb.control_in(REQUEST_READ, want as u16, 0, &mut [], CONTROL_MS)?;
            self.result(IO_READ_DONE, want, RECEIVE_US)?;
            let n = self.usb.control_in(READ, want as u16, 0, &mut buf[done..done + want], CONTROL_MS)?;
            done += n;
            if n < want {
                // Fewer bytes: the talker's last one came with EOI, or the
                // firmware stopped waiting for the talker after 1 s. A 1541
                // after `U1` (motor, seek, the block) or between two blocks of
                // a file can take longer; a C64 would wait on. So does this,
                // up to the drive's time limit.
                if self.eoi()? {
                    break;
                }
                if n == 0 {
                    waited += TALKER_MS;
                    if waited >= self.drive_ms {
                        return Err(Error::Timeout);
                    }
                }
            }
        }
        Ok(done)
    }
    fn eoi(&mut self) -> Result<bool, Error> {
        let mut b = [0u8; 1];
        let n = self.usb.control_in(GET_EOI, 0, 0, &mut b, CONTROL_MS)?;
        Ok(n == 1 && b[0] != 0)
    }
    fn reset(&mut self) -> Result<(), Error> {
        // The adapter answers when the bus is free again.
        self.usb.control_in(RESET, 0, 0, &mut [], 3 * CONTROL_MS)?;
        Ok(())
    }
    fn shutdown(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::script::{Script, Step::*};

    fn opened(mut steps: alloc::vec::Vec<crate::sim::script::Step>) -> Xu1541<Script> {
        steps.insert(0, ControlIn(INFO, 0, 0, &[1, 0x18, 0xf7, 0x00]));
        Xu1541::open(Script::new(steps)).ok().unwrap()
    }

    // The requests below are what OpenCBM's plugin sends (plugin/xu1541/xu1541.c).

    #[test]
    fn address_commands_on_the_wire() {
        let mut x = opened(alloc::vec![
            ControlIn(LISTEN, 0x0f08, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
            ControlIn(TALK, 0x0209, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
            ControlIn(OPEN, 0x0108, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
            ControlIn(CLOSE, 0x0108, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
            ControlIn(UNLISTEN, 0, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
            ControlIn(UNTALK, 0, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
        ]);
        assert_eq!(x.info(), Info { kind: Kind::Xu1541, firmware: (1, 0x18), drive_seen: true });
        x.listen(8, 15).unwrap();
        x.talk(9, 2).unwrap();
        x.open(8, 1).unwrap();
        x.close(8, 1).unwrap();
        x.unlisten().unwrap();
        x.untalk().unwrap();
        x.into_usb().finish();
    }

    #[test]
    fn the_result_is_asked_for_until_it_is_there() {
        let mut x = opened(alloc::vec![
            ControlIn(LISTEN, 0x0f08, 0, &[]),
            ControlInFails(GET_RESULT, UsbError::Other), // deaf: moving a byte
            ControlIn(GET_RESULT, 0, 0, &[7, 0]),        // still at it
            ControlIn(GET_RESULT, 0, 0, &[6, 1]),        // done: nobody answered
        ]);
        assert_eq!(x.listen(8, 15), Err(Error::NoDevice));
        x.into_usb().finish();
    }

    #[test]
    fn data_on_the_wire() {
        let mut x = opened(alloc::vec![
            ControlOut(WRITE, 3, 0, b"I0\r"), ControlIn(GET_RESULT, 0, 0, &[4, 0]), ControlIn(GET_RESULT, 0, 0, &[6, 3]),
            ControlIn(REQUEST_READ, 5, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[1, 0]), ControlIn(GET_RESULT, 0, 0, &[2, 0]),
            ControlIn(READ, 5, 0, b"00,"),
            ControlIn(GET_EOI, 0, 0, &[1]),
            ControlIn(GET_EOI, 0, 0, &[1]),
            ControlOut(WRITE, 1, 0, b"A"), ControlIn(GET_RESULT, 0, 0, &[6, 0]),
        ]);
        assert_eq!(x.write(b"I0\r"), Ok(3));
        let mut b = [0u8; 5];
        assert_eq!(x.read(&mut b), Ok(3));
        assert_eq!(&b[..3], b"00,");
        assert_eq!(x.eoi(), Ok(true));
        // A byte the drive did not take is not counted.
        assert_eq!(x.write(b"A"), Ok(0));
        x.into_usb().finish();
    }

    #[test]
    fn long_data_goes_in_pieces_of_128() {
        let data = [0x55u8; 130];
        let mut x = opened(alloc::vec![
            ControlOut(WRITE, 128, 0, &[0x55; 128]), ControlIn(GET_RESULT, 0, 0, &[6, 128]),
            ControlOut(WRITE, 2, 0, &[0x55; 2]), ControlIn(GET_RESULT, 0, 0, &[6, 2]),
        ]);
        assert_eq!(x.write(&data), Ok(130));
        x.into_usb().finish();
    }

    #[test]
    fn old_firmware_and_the_boot_loader_are_refused() {
        let s = Script::new(alloc::vec![ControlIn(INFO, 0, 0, &[1, 7, 0xf7, 0])]);
        assert_eq!(Xu1541::open(s).err().map(|e| e.0), Some(Error::Firmware(1, 7)));
        let s = Script::new(alloc::vec![ControlIn(INFO, 0, 0, &[1, 0x18, 0x00, 0x40])]);
        assert_eq!(Xu1541::open(s).err().map(|e| e.0), Some(Error::Mode));
    }

    #[test]
    fn a_result_that_never_comes_ends_in_a_reset() {
        let mut steps = alloc::vec![ControlIn(LISTEN, 0x0f08, 0, &[])];
        for _ in 0..3 {
            steps.push(ControlInFails(GET_RESULT, UsbError::Timeout));
        }
        steps.push(ControlIn(RESET, 0, 0, &[]));
        let mut x = opened(steps);
        // The first wait (two bytes under ATN), then three questions that each waited.
        x.drive_ms = (2 * SEND_US).div_ceil(1000).max(POLL_MS) + 3 * (ASK_MS + PAUSE_MS);
        assert_eq!(x.listen(8, 15), Err(Error::Timeout));
        x.into_usb().finish();
    }

    #[test]
    fn an_unplugged_adapter_is_gone() {
        let mut x = opened(alloc::vec![ControlIn(LISTEN, 0x0f08, 0, &[]), ControlInFails(GET_RESULT, UsbError::Gone)]);
        assert_eq!(x.listen(8, 15), Err(Error::Gone));
        x.into_usb().finish();
    }
}
