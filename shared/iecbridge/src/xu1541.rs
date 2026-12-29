//! The XU1541 protocol, host side.
//!
//! The XU1541 is a low-speed USB device whose USB is done in software by the same small
//! processor (an ATmega8) that works the serial bus. It has only the control endpoint.
//! Everything that touches the bus is asked for with one request and carried out *after* it,
//! in the firmware's main loop; the result is fetched with `GET_RESULT`.
//!
//! ```text
//! listen:        IN  req 4, value (secondary << 8) | device     then GET_RESULT until [6, 0 = fine]
//! write n ≤ 128: OUT req 2, value n, data                       then GET_RESULT until [6, taken]
//! read n ≤ 128:  IN  req 12, value n                            then GET_RESULT until [2, _]
//!                IN  req 1, value n -> the bytes
//! ```
//!
//! **Leave it alone while it works.** This is the rule everything below follows, learnt on a
//! real one (docs/c64-notes.md, "The XU1541 on real hardware"):
//!
//! - Every USB packet for the adapter runs an interrupt routine on its processor, also when
//!   the answer is only "not yet" (NAK). A host controller repeats a request answered NAK at
//!   once, again and again. The bytes on the serial bus are timed by the same processor: a
//!   drive's bit is valid for some 60 µs, and the firmware protects only the eight bits of a
//!   byte it reads, not the moments before and after. Asking while bytes move therefore loses
//!   bytes.
//! - A request the host gives up on stays in the adapter's one receive buffer until its main
//!   loop is back, and until then the adapter refuses every new request (its USB code answers
//!   NAK to the SETUP packet, which a host controller reports as a transaction error). Short
//!   time limits and many tries, the usual cure for a device that is slow, make it worse.
//!
//! So: after a request, **wait in silence** for as long as the bus work takes (the bytes are
//! counted, a drive's pace is known), and only then ask for the result. An adapter that is
//! still at work then (a drive that seeks, a slow one) is asked again after a long pause.
//! OpenCBM, made for the USB 1.1 controllers of its time, asks at once and lets the request
//! wait; those controllers asked once a millisecond.
//!
//! **A TALK must never wait for the drive.** When a byte under ATN fails, the firmware still
//! runs a TALK's turnaround and waits there for the drive to take the bus, with no time limit
//! and without ever looking at USB again (`cbm_raw_write`): the adapter is dead until the
//! drive is switched off or the plug pulled. A byte fails when the drive, at the moment it
//! becomes ready, is kept waiting more than 255 µs for the byte to begin (it then takes that
//! for the end of a message), and one of our questions costs the adapter's processor more than
//! that. The moment a busy drive becomes ready is when its job ends, so a TALK sent to a drive
//! at a job is a lottery with every question; the owner's adapter hung once in 146 of them.
//! So: [`blocks::wait_ready`](crate::blocks::wait_ready) waits for a job with a LISTEN, which
//! is tried again here when it fails after a wait, and a TALK gets [`TALK_MS`] of silence.
//!
//! **The fast way** needs no such care: single lines ([`Bridge::lines`]) are read and set
//! inside the request, and the `s2` transfer ([`Bridge::s2_read`]) moves its bytes inside the
//! data stage of one request, each pair of bits confirmed by the drive, at whatever pace USB
//! leaves it ([`crate::turbo`]).

use crate::{Bridge, Error, Info, Kind, Usb, UsbError, line};
use alloc::string::String;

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
/// `XU1541_IEC_POLL`: one byte, the lines that are low.
pub const IEC_POLL: u8 = 16;
/// `XU1541_IEC_SETRELEASE`: value = lines to pull | lines to let go << 8.
pub const IEC_SETRELEASE: u8 = 18;
/// `XU1541_S2`: the `s2` transfer; value [`READ`] or [`WRITE`], index the number of bytes.
pub const S2: u8 = 33;
/// Capability bits of `INFO`: single lines, the `s2` transfer.
pub const CAP_LINES: u16 = 0x0002;
pub const CAP_S2: u16 = 0x0020;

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

/// Time for one control request to an adapter that is not at work.
pub const CONTROL_MS: u32 = 1000;
/// Time for `RESET`: the firmware holds the line for 20 ms and then waits inside the request
/// until the drive answers again, up to 2.6 s (`wait_for_free_bus`).
pub const RESET_MS: u32 = 4000;
/// Time for one question for the result. An adapter that is done answers within two or three
/// milliseconds; one still at work makes the question wait, and it is taken back after this.
pub const ASK_MS: u32 = 6;
/// Pause after the adapter was still at work (OpenCBM's `TIMEOUT_DELAY`).
pub const PAUSE_MS: u32 = 25;
/// Silence after an address command: one or two bytes under ATN, about 1.2 ms each.
pub const ATN_MS: u32 = 5;
/// The same for a TALK, with room to spare: a question that reaches the adapter during a
/// TALK's bytes can hang it for good (see the module text). Measured: an address takes less
/// than 5 ms on an idle 1541.
pub const TALK_MS: u32 = 12;
/// How often a LISTEN is sent when it fails after the adapter had to wait for the drive.
pub const LISTEN_TRIES: u32 = 3;
/// Time limit of one `s2` request: the drive may have to start its motor, move its head and
/// try a bad block several times before the first byte comes.
pub const S2_MS: u32 = 30_000;
/// Silence after a request that moves data, on top of the bytes' time.
pub const SETTLE_MS: u32 = 3;
/// What a byte takes at first, in microseconds. Sending: a real 1541 was still taking the
/// bytes of a block 422 ms after 128 of them were begun (3.3 ms each, try 6 on real hardware),
/// and a question that came then cost the write; 5.5 ms is what the pace had grown to when
/// writes went through. Receiving: a 1541 sends about 500 bytes a second to a listener that
/// is always ready; 679 blocks came without a mistake at 3 ms. A drive found to be slower
/// gets more ([`Xu1541::pace`]); nothing here finds out that one is faster.
pub const SEND_US: u32 = 5500;
pub const RECEIVE_US: u32 = 3000;
/// How long a talker is waited for by looking at its CLK line, before a read is asked for all
/// the same (the firmware then waits itself, a second at a time), and the pause between two
/// looks.
pub const READY_MS: u32 = 3000;
pub const READY_PAUSE_MS: u32 = 4;
/// The most a byte's time grows to.
pub const PACE_MAX_US: u32 = 6000;
/// Time until a result must be there. The firmware itself gives up on a drive
/// after 20 s (`XU1541_W4L_TIMEOUT`).
pub const DRIVE_MS: u32 = 25_000;
pub const PATIENCE_MS: u32 = 20_000;
/// How long the firmware waits for a talker before it ends a read with no
/// bytes (`xu1541_handle`: 50000 times 20 µs).
pub const TALKER_MS: u32 = 1000;

/// What the adapter was asked and how it went, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Requests that worked the bus.
    pub operations: u32,
    /// Questions for a result.
    pub questions: u32,
    /// Operations whose first question found the adapter still at work.
    pub early: u32,
    /// Questions the adapter refused or did not hear.
    pub refused: u32,
    /// Resets of the bus.
    pub resets: u32,
    /// LISTENs sent again because the first failed after a wait.
    pub listens_again: u32,
    /// Bytes moved with the `s2` transfer.
    pub fast_bytes: u32,
    /// Looks at the lines that found the talker not ready yet.
    pub waits: u32,
    /// LISTENs sent again because the drive held the bus for all of the firmware's patience.
    pub rounds: u32,
}

/// The answer to an operation: the result byte, how long it took, and whether the first
/// question came too early.
struct Answer {
    value: u8,
    waited_ms: u32,
    early: bool,
}

/// An opened XU1541.
pub struct Xu1541<U: Usb> {
    usb: U,
    info: Info,
    /// The version of its boot loader, which holds the USB code: an odd first number is
    /// AVR-USB, an even one USBtiny (`xu1541/bootloader/readme.txt`). (0, 0): not told.
    pub loader: (u8, u8),
    /// What it can do: bits of `INFO` ([`CAP_LINES`], [`CAP_S2`]).
    pub capabilities: u16,
    /// Time until a result must be there.
    pub drive_ms: u32,
    /// The firmware's own time limit for a drive that holds the bus.
    pub patience_ms: u32,
    send_us: u32,
    receive_us: u32,
    /// How often a LISTEN waits out the firmware's patience ([`Bridge::patience`]).
    rounds: u32,
    pub stats: Stats,
}

impl<U: Usb> Xu1541<U> {
    /// Opens the adapter: reads its version and capabilities.
    pub fn open(mut usb: U) -> Result<Self, (Error, U)> {
        let mut b = [0u8; 6];
        let n = match usb.control_in(INFO, 0, 0, &mut b, CONTROL_MS) {
            Ok(n) => n,
            Err(e) => return Err((e.into(), usb)),
        };
        if n < 4 {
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
        let loader = if n >= 6 { (b[4], b[5]) } else { (0, 0) };
        let capabilities = u16::from_le_bytes([b[2], b[3]]);
        Ok(Xu1541 { usb, info, loader, capabilities, drive_ms: DRIVE_MS, patience_ms: PATIENCE_MS, send_us: SEND_US, receive_us: RECEIVE_US, rounds: 1, stats: Stats::default() })
    }

    /// What a byte is given, in microseconds: sent and received.
    pub fn pace(&self) -> (u32, u32) {
        (self.send_us, self.receive_us)
    }

    /// Waits `quiet_ms` in silence, then asks for the result until the adapter is in state
    /// `want` (see the module text).
    fn result(&mut self, want: u8, quiet_ms: u32) -> Result<Answer, Error> {
        self.stats.operations += 1;
        self.usb.sleep_ms(quiet_ms);
        let mut waited_ms = quiet_ms;
        let mut early = false;
        loop {
            let mut r = [0u8; 2];
            self.stats.questions += 1;
            match self.usb.control_in(GET_RESULT, 0, 0, &mut r, ASK_MS) {
                Ok(2) if r[0] == want => return Ok(Answer { value: r[1], waited_ms, early }),
                Err(UsbError::Gone) => return Err(Error::Gone),
                // At work: it answered "not yet", ...
                Ok(_) => {}
                // ... made the question wait, ...
                Err(UsbError::Timeout) => waited_ms += ASK_MS,
                // ... or refused it: an earlier question is still in its buffer, or it was
                // reading a byte with its interrupts off.
                Err(_) => self.stats.refused += 1,
            }
            if !early {
                early = true;
                self.stats.early += 1;
            }
            waited_ms += PAUSE_MS;
            if waited_ms >= self.drive_ms {
                // It may hear this if it came back just now; an adapter that hangs does not.
                let _ = self.reset();
                return Err(Error::Timeout);
            }
            self.usb.sleep_ms(PAUSE_MS);
        }
    }

    /// The firmware says the drive did not take part. At once: there is none. After most of
    /// its 20 s of patience: the drive held the bus and never moved; a reset frees it.
    fn refused(&mut self, a: &Answer, quick: Error) -> Error {
        if a.waited_ms >= self.patience_ms / 2 {
            let _ = self.reset();
            Error::Timeout
        } else {
            quick
        }
    }

    /// A first question that came too early, though the adapter was done soon after: the
    /// drive is slower than assumed. The time it really took (known to a pause or so) plus a
    /// tenth is what its bytes get from now on, at most half as much again in one step. A long
    /// wait tells nothing: the drive was busy with something else first.
    fn learn(pace: &mut u32, bytes: usize, quiet_ms: u32, a: &Answer) {
        if a.early && bytes >= 16 && a.waited_ms <= quiet_ms + quiet_ms / 2 + ASK_MS + PAUSE_MS {
            let took_us = a.waited_ms * 1000 / bytes as u32;
            *pace = (took_us + took_us / 10).clamp(*pace, (*pace + *pace / 2).min(PACE_MAX_US));
        }
    }

    /// One of the six address commands: one or two bytes under ATN.
    fn address(&mut self, cmd: u8, device: u8, secondary: u8) -> Result<(), Error> {
        // LISTEN, and OPEN and CLOSE, which begin with one: sent again, nothing is done twice.
        let listens = matches!(cmd, LISTEN | OPEN | CLOSE);
        let mut tries = if listens { LISTEN_TRIES } else { 1 };
        let mut rounds = if listens { self.rounds } else { 1 };
        loop {
            self.usb.control_in(cmd, (secondary as u16) << 8 | device as u16, 0, &mut [], CONTROL_MS)?;
            let a = self.result(IO_RESULT, if cmd == TALK { TALK_MS } else { ATN_MS })?;
            if a.value == 0 {
                return Ok(());
            }
            // The drive held the bus for all of the firmware's 20 s, and no byte went out: it
            // is at a long job (formatting a disk takes a minute and a half), or stuck.
            if a.waited_ms >= self.patience_ms / 2 && rounds > 1 {
                rounds -= 1;
                self.stats.rounds += 1;
                continue;
            }
            tries -= 1;
            // It waited for a drive at work, and the byte that ended the wait failed: most
            // likely through a question of ours at that very moment. The drive is ready now.
            if a.early && tries > 0 && a.waited_ms < self.patience_ms / 2 {
                self.stats.listens_again += 1;
                continue;
            }
            return Err(self.refused(&a, Error::NoDevice));
        }
    }

    /// Waits until the talker has its next byte: it holds CLK until then. Returns how long that
    /// took, in milliseconds.
    ///
    /// Looking at the lines disturbs nothing, because no bytes move. A read that has to wait for
    /// the talker inside the adapter takes a time nobody knows; the question for its result
    /// then comes while the bytes move after all, and that costs them (the module text).
    fn talker_ready(&mut self) -> Result<u32, Error> {
        let mut waited = 0;
        while self.capabilities & CAP_LINES != 0 && waited < READY_MS && self.lines()? & line::CLOCK != 0 {
            self.stats.waits += 1;
            self.usb.sleep_ms(READY_PAUSE_MS);
            waited += READY_PAUSE_MS;
        }
        Ok(waited)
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
            let quiet_ms = SETTLE_MS + (chunk.len() as u32 * self.send_us).div_ceil(1000);
            let a = self.result(IO_RESULT, quiet_ms)?;
            Self::learn(&mut self.send_us, chunk.len(), quiet_ms, &a);
            // The result is the number of bytes the drive took: all or none. (OpenCBM counts
            // the whole chunk even when the drive took none.)
            let taken = a.value as usize;
            done += taken.min(chunk.len());
            if taken < chunk.len() {
                if a.waited_ms >= self.patience_ms / 2 {
                    return Err(self.refused(&a, Error::Timeout));
                }
                break;
            }
        }
        Ok(done)
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.read_stalling(buf, 0)
    }
    fn read_stalling(&mut self, buf: &mut [u8], stall_ms: u32) -> Result<usize, Error> {
        let mut done = 0;
        let mut waited_ms = 0;
        while done < buf.len() {
            let want = (buf.len() - done).min(MAX_TRANSFER);
            let looked_ms = self.talker_ready()?;
            // The talker was seen to have its byte: this read does not wait for it.
            let ready = self.capabilities & CAP_LINES != 0 && looked_ms < READY_MS;
            waited_ms += looked_ms;
            self.usb.control_in(REQUEST_READ, want as u16, 0, &mut [], CONTROL_MS)?;
            // The drive's stop comes once, in the first bytes of a block.
            let stall_ms = if done == 0 { stall_ms } else { 0 };
            let quiet_ms = SETTLE_MS + (want as u32 * self.receive_us).div_ceil(1000) + stall_ms;
            let a = self.result(IO_READ_DONE, quiet_ms)?;
            let n = self.usb.control_in(READ, want as u16, 0, &mut buf[done..done + want], CONTROL_MS)?;
            done += n;
            // (A stop that outlasted its allowance says nothing about the drive's pace.)
            if stall_ms == 0 {
                Self::learn(&mut self.receive_us, want, quiet_ms, &a);
            }
            if n == want {
                continue;
            }
            // Fewer bytes. The talker's last one came with EOI:
            if self.eoi()? {
                break;
            }
            // Or the firmware missed a bit and ended the read (`xu1541_handle`, "read io
            // err"): the drive has sent a byte nobody took, and what follows is out of step.
            // With no byte at all that looks like a talker that never came, unless the talker
            // was seen to be ready: asking again there would hand out the bytes after the
            // lost ones as if nothing were missing.
            if n > 0 || ready {
                // The likeliest cause is a question of ours that came while the last bytes
                // moved and was answered all the same: more silence from now on.
                if !a.early {
                    self.receive_us = (self.receive_us + self.receive_us / 4).min(PACE_MAX_US);
                }
                return Err(Error::Protocol);
            }
            // Or it stopped waiting for the talker after 1 s. A 1541 that reads the next
            // block of a file can take longer; a C64 would wait on. So does this, up to the
            // drive's time limit.
            waited_ms += a.waited_ms.max(TALKER_MS);
            if waited_ms >= self.drive_ms {
                return Err(Error::Timeout);
            }
        }
        Ok(done)
    }
    fn eoi(&mut self) -> Result<bool, Error> {
        let mut b = [0u8; 1];
        let n = self.usb.control_in(GET_EOI, 0, 0, &mut b, CONTROL_MS)?;
        Ok(n == 1 && b[0] != 0)
    }
    fn patience(&mut self, rounds: u32) {
        self.rounds = rounds.max(1);
    }
    fn reset(&mut self) -> Result<(), Error> {
        // The adapter answers when the bus is free again.
        self.stats.resets += 1;
        self.usb.control_in(RESET, 0, 0, &mut [], RESET_MS)?;
        Ok(())
    }
    fn shutdown(&mut self) {}
    fn report(&self) -> String {
        let s = &self.stats;
        alloc::format!(
            "{} bus operations, {} questions for results ({} came too early, {} refused), {} resets, {} LISTENs sent again; a byte gets {} us to send, {} us to receive; {} bytes the fast way",
            s.operations,
            s.questions,
            s.early,
            s.refused,
            s.resets,
            s.listens_again,
            self.send_us,
            self.receive_us,
            s.fast_bytes
        )
    }

    fn fast(&self) -> bool {
        self.capabilities & (CAP_LINES | CAP_S2) == CAP_LINES | CAP_S2
    }
    fn lines(&mut self) -> Result<u8, Error> {
        let mut b = [0u8; 1];
        match self.usb.control_in(IEC_POLL, 0, 0, &mut b, CONTROL_MS)? {
            1 => Ok(b[0]),
            _ => Err(Error::Protocol),
        }
    }
    fn set_lines(&mut self, set: u8, release: u8) -> Result<(), Error> {
        self.usb.control_in(IEC_SETRELEASE, set as u16 | (release as u16) << 8, 0, &mut [], CONTROL_MS)?;
        Ok(())
    }
    fn s2_write(&mut self, data: &[u8]) -> Result<(), Error> {
        for chunk in data.chunks(MAX_TRANSFER) {
            self.usb.control_out(S2, WRITE as u16, chunk.len() as u16, chunk, S2_MS)?;
            self.stats.fast_bytes += chunk.len() as u32;
        }
        Ok(())
    }
    fn s2_read(&mut self, buf: &mut [u8]) -> Result<(), Error> {
        for chunk in buf.chunks_mut(MAX_TRANSFER) {
            let want = chunk.len();
            if self.usb.control_in(S2, READ as u16, want as u16, chunk, S2_MS)? != want {
                return Err(Error::Protocol);
            }
            self.stats.fast_bytes += want as u32;
        }
        Ok(())
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.usb.sleep_ms(ms);
    }
    fn now_ms(&self) -> u64 {
        self.usb.now_ms()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::script::{Script, Step::*};

    fn opened(mut steps: alloc::vec::Vec<crate::sim::script::Step>) -> Xu1541<Script> {
        steps.insert(0, ControlIn(INFO, 0, 0, &[1, 0x18, 0xf7, 0x00, 1, 5]));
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
        assert_eq!(x.loader, (1, 5));
        x.listen(8, 15).unwrap();
        x.talk(9, 2).unwrap();
        x.open(8, 1).unwrap();
        x.close(8, 1).unwrap();
        x.unlisten().unwrap();
        x.untalk().unwrap();
        // Silence before each question (more for the TALK), and no pause: every first question
        // was answered.
        assert_eq!(x.usb_mut().slept_ms, 5 * ATN_MS + TALK_MS);
        assert_eq!(x.stats, Stats { operations: 6, questions: 6, early: 0, refused: 0, resets: 0, ..Stats::default() });
        x.into_usb().finish();
    }

    #[test]
    fn the_result_is_asked_for_until_it_is_there() {
        let mut x = opened(alloc::vec![
            ControlIn(LISTEN, 0x0f08, 0, &[]),
            ControlInFails(GET_RESULT, UsbError::Timeout), // at work: the question waited
            ControlInFails(GET_RESULT, UsbError::Other),   // refused: that question is still in its buffer
            ControlIn(GET_RESULT, 0, 0, &[7, 0]),          // still at it
            ControlIn(GET_RESULT, 0, 0, &[6, 1]),          // done: the byte failed
            // After a wait that may have been our own doing (a question at the moment the drive
            // became ready): the LISTEN once more. This time the answer is there at once.
            ControlIn(LISTEN, 0x0f08, 0, &[]),
            ControlIn(GET_RESULT, 0, 0, &[6, 1]),          // nobody answers: no drive
        ]);
        assert_eq!(x.listen(8, 15), Err(Error::NoDevice));
        assert_eq!(x.usb_mut().slept_ms, ATN_MS + 3 * PAUSE_MS + ATN_MS);
        assert_eq!(x.stats, Stats { operations: 2, questions: 5, early: 1, refused: 1, listens_again: 1, ..Stats::default() });
        x.into_usb().finish();
    }

    #[test]
    fn data_on_the_wire() {
        let mut x = opened(alloc::vec![
            ControlOut(WRITE, 3, 0, b"I0\r"), ControlIn(GET_RESULT, 0, 0, &[4, 0]), ControlIn(GET_RESULT, 0, 0, &[6, 3]),
            ControlIn(IEC_POLL, 0, 0, &[line::DATA]), ControlIn(REQUEST_READ, 5, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[1, 0]), ControlIn(GET_RESULT, 0, 0, &[2, 0]),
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

    /// The silence is the bytes' time: nothing is asked while they move.
    #[test]
    fn the_wait_before_the_first_question_is_the_bytes_time() {
        let mut x = opened(alloc::vec![
            ControlOut(WRITE, 100, 0, &[7; 100]), ControlIn(GET_RESULT, 0, 0, &[6, 100]),
            ControlIn(IEC_POLL, 0, 0, &[line::DATA]), ControlIn(REQUEST_READ, 128, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[2, 0]),
            ControlIn(READ, 128, 0, &[9; 128]),
        ]);
        assert_eq!(x.write(&[7; 100]), Ok(100));
        assert_eq!(x.usb_mut().slept_ms, SETTLE_MS + 100 * SEND_US / 1000);
        let mut b = [0u8; 128];
        assert_eq!(x.read(&mut b), Ok(128));
        assert_eq!(x.usb_mut().slept_ms, 2 * SETTLE_MS + 100 * SEND_US / 1000 + 128 * RECEIVE_US / 1000);
        x.into_usb().finish();
    }

    /// The firmware ends a read early without EOI when it missed a bit; the bytes after that
    /// would be out of step, so the read fails.
    #[test]
    fn a_read_cut_short_without_eoi_is_an_error() {
        let mut x = opened(alloc::vec![
            ControlIn(IEC_POLL, 0, 0, &[line::DATA]), ControlIn(REQUEST_READ, 8, 0, &[]), ControlIn(GET_RESULT, 0, 0, &[2, 0]),
            ControlIn(READ, 8, 0, b"abc"),
            ControlIn(GET_EOI, 0, 0, &[0]),
        ]);
        let mut b = [0u8; 8];
        assert_eq!(x.read(&mut b), Err(Error::Protocol));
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
        // The silence, then three questions that each waited.
        x.drive_ms = ATN_MS + 3 * (ASK_MS + PAUSE_MS);
        assert_eq!(x.listen(8, 15), Err(Error::Timeout));
        assert_eq!(x.stats.resets, 1);
        x.into_usb().finish();
    }

    #[test]
    fn an_unplugged_adapter_is_gone() {
        let mut x = opened(alloc::vec![ControlIn(LISTEN, 0x0f08, 0, &[]), ControlInFails(GET_RESULT, UsbError::Gone)]);
        assert_eq!(x.listen(8, 15), Err(Error::Gone));
        x.into_usb().finish();
    }
}
