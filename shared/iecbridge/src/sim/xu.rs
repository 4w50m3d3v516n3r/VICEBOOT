//! The device side of the XU1541, after `xu1541/firmware/main.c`, `xu1541.c` and the USB
//! code under it (`xu1541/bootloader/usbdrv`, AVR-USB).
//!
//! **It has a clock.** The real adapter works the serial bus in its main loop, after the
//! request that asked for it is over, and that takes as long as the drive takes. What USB
//! does meanwhile is what went wrong on the first real one (docs/c64-notes.md, "The XU1541 on
//! real hardware"), so it is modelled here:
//!
//! - A request that comes while the bus is worked is taken (its SETUP packet goes into the one
//!   receive buffer) and waits: the adapter answers NAK until the main loop is back. If the
//!   host gives up first, the packet stays in the buffer, and **every later request is refused
//!   at once** (the USB code answers NAK to a SETUP when its buffer is full, which a host
//!   controller reports as a transaction error) until the bus work is done.
//! - Every packet runs an interrupt routine on the adapter's processor. While data bytes move
//!   that costs it the drive's timing: [`XuDevice::fragile`] makes such a transfer lose its
//!   place, as the real one did.
//!
//! - Bytes under ATN are spoilt too when the adapter's processor is kept busy at the moment
//!   they go, which for a drive at a job is the moment the job ends. A LISTEN then fails. **A
//!   TALK hangs the adapter for good** ([`XuDevice::wedged`]): the firmware runs the
//!   turnaround even after a failed byte and waits for a drive that never takes the bus.
//! - Single lines and the `s2` transfer run inside their request. The transfer is confirmed
//!   bit pair by bit pair, so nothing spoils it; but with no drive at the other end that
//!   confirms, the firmware waits for ever.
//!
//! Time passes with [`Usb::sleep_ms`] and with every transfer; nothing really waits.

use super::Bus;
use crate::xu1541::*;
use crate::{Usb, UsbError, atn};
use alloc::vec::Vec;

const IO_IDLE: u8 = 0;

/// What one control transfer takes on a low-speed device, in microseconds.
const TRANSFER_US: u64 = 1500;
/// Bytes under ATN: about 1.2 ms each.
const ATN_US: u64 = 1200;
/// A reset of the bus: until the drive answers again.
const RESET_US: u64 = 1_200_000;
/// How long a refused request keeps the adapter's processor: three SETUPs with their data
/// packets, each an interrupt.
const BLACKOUT_US: u64 = 600;
/// A byte of the `s2` transfer, with its share of the USB packets.
const S2_US: u64 = 450;

/// A simulated XU1541 on a simulated bus.
pub struct XuDevice {
    pub bus: Bus,
    /// The firmware version it reports, and its boot loader's (odd: AVR-USB).
    pub version: (u8, u8),
    pub loader: (u8, u8),
    pub capabilities: u16,
    /// Pulled out: every transfer fails.
    pub gone: bool,
    /// The drive's pace, in microseconds: for a byte it sends and for one it takes.
    pub talk_us: u32,
    pub listen_us: u32,
    /// How many reads after each TALK find no talker yet: the firmware waits
    /// 1 s for the drive to release CLK and then ends the read with no bytes
    /// and no EOI (`xu1541_handle`, "typically times out during directory
    /// read").
    pub late_talker: u8,
    late_left: u8,
    /// How long the firmware waits for a drive that holds the bus (`XU1541_W4L_TIMEOUT`, 20 s).
    pub patience_ms: u32,
    /// USB traffic while data bytes move spoils them (see the module text).
    pub fragile: bool,
    /// Requests that came while the bus was worked; of these, while data bytes moved; and
    /// requests refused because an abandoned one was still in the buffer.
    pub asked_at_work: u32,
    pub disturbed: u32,
    pub refused: u32,
    /// Requests that kept the processor busy while bytes under ATN went.
    pub disturbed_atn: u32,
    /// Stuck for good: in the TALK turnaround for a drive that isn't there or that got a
    /// spoilt byte (the firmware waits for CLK without a time limit and never polls USB
    /// again, `cbm_raw_write`), or in the `s2` routine with nobody confirming. Nothing
    /// answers, `RESET` neither. Only pulling the plug ends it.
    pub wedged: bool,
    /// `s2` reads that came before the drive had a byte: the firmware waited inside the
    /// request, where it has no time limit.
    pub s2_waited: u32,
    /// The lines the adapter pulls low.
    host_lines: u8,
    /// Bytes under ATN are the work in progress; true: a TALK.
    atn: Option<bool>,
    now: u64,
    /// The bus work ends then; data bytes move from `data_from` to it.
    busy_until: u64,
    data_from: u64,
    /// The drive stops sending in between, from then to then.
    pause: Option<(u64, u64)>,
    /// An abandoned request sits in the receive buffer.
    stale: bool,
    /// What the work in progress will have done, and whether it moves data bytes.
    state: u8,
    result: u8,
    moving: bool,
    buffer: Vec<u8>,
    eoi: bool,
}

impl XuDevice {
    pub fn new(bus: Bus) -> Self {
        XuDevice {
            bus,
            version: (1, 0x18),
            loader: (1, 5),
            capabilities: 0x00f7,
            gone: false,
            talk_us: 2000,
            listen_us: 1500,
            late_talker: 0,
            late_left: 0,
            patience_ms: 20_000,
            fragile: true,
            asked_at_work: 0,
            disturbed: 0,
            refused: 0,
            disturbed_atn: 0,
            wedged: false,
            s2_waited: 0,
            host_lines: crate::line::CLOCK,
            atn: None,
            now: 0,
            busy_until: 0,
            data_from: 0,
            pause: None,
            stale: false,
            state: IO_IDLE,
            result: 0,
            moving: false,
            buffer: Vec::new(),
            eoi: false,
        }
    }

    /// The simulated time, in milliseconds.
    pub fn now_ms(&self) -> u64 {
        self.now / 1000
    }

    /// Starts bus work that waits `wait_us` (for the drive) and then moves bytes for `data_us`.
    /// `moving`: these are data bytes, which USB traffic spoils; bytes under ATN are not.
    fn work(&mut self, state: u8, result: u8, wait_us: u64, data_us: u64, moving: bool) {
        self.atn = None;
        self.state = state;
        self.result = result;
        self.moving = moving;
        self.pause = None;
        self.data_from = self.now + wait_us;
        self.busy_until = self.data_from + data_us;
    }

    /// Do data bytes move at some time from `a` to `b`? Not while the drive waits or stops.
    fn moves(&self, a: u64, b: u64) -> bool {
        let part = |from: u64, to: u64| a < to && b > from;
        self.moving
            && match self.pause {
                Some((stop, go)) => part(self.data_from, stop) || part(go, self.busy_until),
                None => part(self.data_from, self.busy_until),
            }
    }

    /// USB traffic reached the adapter's processor while data bytes moved.
    fn spoil(&mut self) {
        self.disturbed += 1;
        if !self.fragile {
            return;
        }
        if self.state == IO_READ_DONE {
            // A bit was missed: the firmware ends the read with what it has, without EOI.
            self.buffer.truncate(self.buffer.len() / 2);
            self.eoi = false;
        } else {
            // The drive saw a false EOI or lost a byte.
            self.result /= 2;
        }
    }

    /// A request arrives. `Ok`: the main loop takes it (after its bus work, if the host waits
    /// that long).
    fn arrive(&mut self, timeout_ms: u32) -> Result<(), UsbError> {
        if self.gone {
            return Err(UsbError::Gone);
        }
        if self.now >= self.busy_until && !self.wedged {
            self.stale = false;
            self.now += TRANSFER_US;
            return Ok(());
        }
        self.asked_at_work += 1;
        let in_data = self.moves(self.now, self.now + 1);
        let limit = self.now + timeout_ms as u64 * 1000;
        // Bytes under ATN go from `data_from` to `busy_until`. The processor is kept busy for
        // a refused request's three packets, or for as long as a request that was taken is
        // asked for again.
        let kept_until = if self.stale { self.now + BLACKOUT_US } else { limit.min(self.busy_until) };
        if let Some(talk) = self.atn
            && !self.wedged
            && self.busy_until > self.data_from
            && self.now < self.busy_until
            && kept_until >= self.data_from
        {
            self.disturbed_atn += 1;
            if self.fragile {
                if talk {
                    self.wedged = true;
                } else {
                    self.result = 1;
                }
            }
        }
        if self.stale {
            // Three SETUPs, each answered NAK by the interrupt routine.
            self.refused += 1;
            self.now += TRANSFER_US;
            if in_data {
                self.spoil();
            }
            return Err(UsbError::Other);
        }
        // Taken, and asked for again and again until the host gives up or the work is done.
        if self.moves(self.now, limit.min(self.busy_until)) {
            self.spoil();
        }
        if !self.wedged && self.busy_until <= limit {
            self.now = self.busy_until + TRANSFER_US;
            return Ok(());
        }
        self.now = limit;
        self.stale = true;
        Err(UsbError::Timeout)
    }

    /// Bytes under ATN; the result is 0 when all were acknowledged.
    fn address(&mut self, bytes: &[u8]) {
        self.eoi = false;
        // A drive that is at a job answers ATN only when it is done (`wait_for_listener`).
        let job_ms = self.bus.take_busy_ms();
        let talk = bytes[0] & 0xe0 == atn::TALK && bytes[0] != atn::UNTALK;
        if job_ms > self.patience_ms && !talk {
            // The firmware gives up after its 20 s and says "failed"; no byte went out.
            self.bus.still_busy_ms(job_ms - self.patience_ms);
            self.host_lines = 0;
            return self.work(IO_RESULT, 1, self.patience_ms as u64 * 1000, 0, false);
        }
        let job_us = job_ms as u64 * 1000;
        // After the turnaround the adapter holds DATA and the drive has CLK.
        self.host_lines = if talk { crate::line::DATA } else { crate::line::CLOCK };
        match self.bus.atn(bytes) {
            Ok(_) if self.bus.nobody_talks => self.wedged = true,
            Ok(n) => {
                self.work(IO_RESULT, (n != bytes.len()) as u8, job_us, n as u64 * ATN_US, false);
                self.atn = Some(talk);
            }
            // The drive holds the bus: the firmware gives up after its 20 s and says "failed".
            Err(_) => self.work(IO_RESULT, 1, self.patience_ms as u64 * 1000, 0, false),
        }
    }
}

impl Usb for XuDevice {
    fn control_in(&mut self, request: u8, value: u16, index: u16, buf: &mut [u8], ms: u32) -> Result<usize, UsbError> {
        self.arrive(ms)?;
        let (device, secondary) = (value as u8, (value >> 8) as u8);
        let mut answer = Vec::new();
        match request {
            INFO => {
                answer.extend_from_slice(&[self.version.0, self.version.1, self.capabilities as u8, (self.capabilities >> 8) as u8, self.loader.0, self.loader.1]);
            }
            RESET => {
                // `do_reset` runs inside the request: the line for 20 ms, then until the bus is
                // free again, which is when the drive has started anew.
                self.bus.reset();
                self.state = IO_IDLE;
                self.eoi = false;
                if (ms as u64) * 1000 < RESET_US {
                    self.work(IO_IDLE, 0, RESET_US, 0, false);
                    self.now += ms as u64 * 1000;
                    self.stale = true;
                    return Err(UsbError::Timeout);
                }
                self.now += RESET_US;
            }
            GET_RESULT => answer.extend_from_slice(&[self.state, self.result]),
            LISTEN => self.address(&[atn::LISTEN | device, atn::DATA | secondary]),
            TALK => {
                self.late_left = self.late_talker;
                self.address(&[atn::TALK | device, atn::DATA | secondary])
            }
            OPEN => self.address(&[atn::LISTEN | device, atn::OPEN | secondary]),
            CLOSE => self.address(&[atn::LISTEN | device, atn::CLOSE | secondary]),
            UNLISTEN => self.address(&[atn::UNLISTEN]),
            UNTALK => self.address(&[atn::UNTALK]),
            // (A talker that is late holds CLK until it comes.)
            IEC_POLL => answer.push(self.host_lines | self.bus.pulls(self.now) | if self.late_left > 0 { crate::line::CLOCK } else { 0 }),
            IEC_SETRELEASE => {
                self.host_lines = (self.host_lines | value as u8) & !((value >> 8) as u8);
                self.bus.host_lines(self.host_lines);
            }
            S2 if value == READ as u16 => {
                let n = index as usize;
                assert!(n <= MAX_TRANSFER && n == buf.len(), "an s2 read of {n} bytes into {}", buf.len());
                match self.bus.s2_get(n) {
                    Ok((bytes, ready)) => {
                        self.s2_waited += (ready > self.now) as u32;
                        let limit = self.now + ms as u64 * 1000;
                        if ready > limit {
                            // The host gives up. The firmware waits on, takes the bytes when
                            // they come, and nobody fetches them.
                            self.work(IO_IDLE, 0, ready - self.now, n as u64 * S2_US, false);
                            self.now = limit;
                            self.stale = true;
                            self.bus.lose_turbo();
                            return Err(UsbError::Timeout);
                        }
                        self.now = self.now.max(ready) + n as u64 * S2_US;
                        answer = bytes;
                    }
                    Err(_) => {
                        self.wedged = true;
                        self.now += ms as u64 * 1000;
                        self.stale = true;
                        return Err(UsbError::Timeout);
                    }
                }
            }
            GET_EOI => answer.push(self.eoi as u8),
            CLEAR_EOI => self.eoi = false,
            REQUEST_READ => {
                let want = (value as usize).min(MAX_TRANSFER);
                self.buffer.clear();
                if self.eoi {
                    self.work(IO_READ_DONE, 0, 0, 0, false);
                } else if self.late_left > 0 {
                    self.late_left -= 1;
                    self.work(IO_READ_DONE, 0, TALKER_MS as u64 * 1000, 0, false);
                } else if self.bus.talker_wait_us(self.now) > TALKER_MS as u64 * 1000 {
                    // The talker keeps CLK for longer than the firmware waits.
                    self.work(IO_READ_DONE, 0, TALKER_MS as u64 * 1000, 0, false);
                } else {
                    match self.bus.read_paced(want, self.now, self.talk_us as u64) {
                        Ok(p) => {
                            // A drive with nothing to send (a missing file) lets go of the
                            // bus: the firmware sees CLK free, takes the wait for the next
                            // edge as EOI, then gets no byte. The C64 gets ST $42 there.
                            self.eoi = p.eoi || p.bytes.is_empty();
                            let stopped = p.pause.map_or(0, |(_, us)| us);
                            let us = p.bytes.len() as u64 * self.talk_us as u64 + stopped;
                            self.buffer = p.bytes;
                            self.work(IO_READ_DONE, 0, p.lead_us, us, true);
                            self.pause = p.pause.map(|(at, us)| {
                                let stop = self.data_from + at as u64 * self.talk_us as u64;
                                (stop, stop + us)
                            });
                        }
                        // No talker: the firmware waits its second and has no byte.
                        Err(_) => self.work(IO_READ_DONE, 0, TALKER_MS as u64 * 1000, 0, false),
                    }
                }
            }
            READ if self.state == IO_READ_DONE => {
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

    fn control_out(&mut self, request: u8, value: u16, index: u16, data: &[u8], ms: u32) -> Result<(), UsbError> {
        self.arrive(ms)?;
        if request == S2 {
            assert_eq!((value, index as usize), (WRITE as u16, data.len()), "an s2 write announces its length in the index");
            if self.bus.s2_put(self.now, data).is_err() {
                self.wedged = true;
                self.now += ms as u64 * 1000;
                self.stale = true;
                return Err(UsbError::Timeout);
            }
            self.now += data.len() as u64 * S2_US;
            return Ok(());
        }
        if request == WRITE {
            assert_eq!(value as usize, data.len(), "the data of a WRITE has another length than announced");
            assert!(data.len() <= MAX_TRANSFER, "more than the adapter's buffer holds");
            self.eoi = false;
            self.now += data.len() as u64 / 8 * 500; // the data packets
            match self.bus.write(data) {
                Ok(n) => self.work(IO_RESULT, n as u8, 0, n as u64 * self.listen_us as u64, true),
                Err(_) => self.work(IO_RESULT, 0, self.patience_ms as u64 * 1000, 0, false),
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
    fn now_ms(&self) -> u64 {
        self.now / 1000
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.now += ms as u64 * 1000;
    }
}
