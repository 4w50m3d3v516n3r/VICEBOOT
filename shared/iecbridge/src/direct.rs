//! A real drive used as a C64 uses it: call by call, byte by byte (ADR 0086).
//!
//! VICE hands on what the C64's KERNAL does on the serial bus: LISTEN, a byte, a byte,
//! UNLISTEN; TALK, a byte, is that the last one?, a byte. On a real C64 each of these takes
//! a millisecond or two. Through an XU1541 each one is several USB requests with pauses in
//! which nothing may be asked, 30 ms and more for a single byte, and every byte sent alone
//! goes out marked as the last one (EOI), because the adapter's firmware marks the last byte
//! of every request. [`Direct`] stands between the two and keeps the drive's own pace:
//!
//! - **Bytes for the drive are collected** and go out when the computer says UNLISTEN, in
//!   as few requests as possible. Only the true last byte carries EOI (as long as no more
//!   than 128 bytes are sent between a LISTEN and its UNLISTEN: the adapter's buffer; a
//!   record of a relative file longer than that is the one thing that would notice).
//! - **Bytes from the drive are fetched ahead**, half a block at a time, and handed out one
//!   by one. An UNTALK in between costs nothing: the bytes wait here, the drive is only
//!   talked to again when they run out. What is fetched ahead is thrown away when the
//!   computer does something that changes what the drive would send next (see
//!   [`Direct::unlisten`]).
//! - **Is anybody listening?** is answered by a look at the DATA line after each LISTEN: an
//!   addressed drive holds it until bytes come, and lets go at once when the channel is not
//!   open for writing (`listen`, `ilerr` in the 1541's `ser.listn.s`). So the first byte
//!   already gets "device not present", as on a C64, though nothing has gone out yet. A
//!   TALK is only sent to a drive that was seen this way: one to a drive that isn't there
//!   hangs an XU1541 for good.
//!
//! ## Where a 1541 stops while it talks, and why that decides the size of a piece
//!
//! The adapter must not be asked anything while bytes move ([`xu1541`](crate::xu1541)), so
//! a piece is asked for, waited for in silence, and fetched. The silence must be long enough,
//! and a 1541 does not send evenly:
//!
//! - **A file.** The drive sends a byte with its interrupts off and lets them in while it
//!   gets the next one (`cli`, `jsr get`, `sei` in `ser.talk.s`). When it starts on a new
//!   block it queues the reading of the block after it (`dblbuf`), and that job runs inside
//!   the timer interrupt: within the first few bytes of every block the drive stops for as
//!   long as the block takes to come round, 20 to 220 ms. So a piece never crosses a block
//!   (254 bytes; two pieces of 127), and the first piece of a block gets [`STALL_MS`] more
//!   silence.
//! - **The directory.** The drive reads the next directory block when it needs the next
//!   entry, before the first byte of a line, and a line is 32 bytes. Pieces of 32 bytes:
//!   the adapter waits for the talker's CLK line before it asks for a piece, so a stop at the
//!   start of one costs nothing.
//! - **A direct-access channel (`#`), the drive's message, its memory:** from the drive's
//!   RAM, no stops.
//! - **A relative file:** records lie anywhere in their blocks, so every piece gets the
//!   longer silence. It is known as one by `,L,` in its name or by a `P` command.
//!
//! If bytes are lost all the same (a piece ends early without EOI), a file that is only being
//! read is **opened again and read up to where it was**, twice at most: slower, but the C64
//! sees no error. Everything else passes the error on.
//!
//! An adapter that cannot show its lines (the xum1541's driver here) gets every call as it
//! comes, as before: its firmware has none of these troubles.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

use crate::{Bridge, Error, blocks, line};

/// A block of a file holds this many of its bytes.
pub const BLOCK: usize = 254;
/// A piece fetched ahead: half a block.
pub const CHUNK: usize = BLOCK / 2;
/// A line of a 1541's directory, and a piece of one.
pub const DIR_CHUNK: usize = 32;
/// The most bytes one request to the adapter sends: more are sent on before the UNLISTEN.
pub const OUT_CHUNK: usize = 128;
/// How long a 1541 may stop within a piece: one turn of the disk (200 ms), the block itself
/// and the head's steps to the next track.
pub const STALL_MS: u32 = 300;
/// How long after a LISTEN the DATA line is looked at, in milliseconds.
pub const LOOK_MS: u32 = 2;
/// How often a file is opened again after bytes were lost.
pub const AGAIN: u8 = 2;
/// How much of a name or command is kept.
const HEAD: usize = 64;

/// What was done, for the log and the tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// TALKs that went to the drive, and TALKs answered from what was fetched ahead.
    pub talks: u32,
    pub talks_saved: u32,
    /// Bytes fetched from drives and bytes handed to the computer.
    pub fetched: u64,
    pub given: u64,
    /// Bytes taken from the computer and bytes drives took.
    pub taken: u64,
    pub sent: u64,
    /// Requests that sent bytes.
    pub sends: u32,
    /// Bytes fetched ahead that were thrown away.
    pub dropped: u64,
    /// Files opened again after bytes were lost, and reads that failed for good.
    pub again: u32,
    pub lost: u32,
    /// Writes a drive did not take (after it had said it listens).
    pub refused: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A file read from its start: a stop at the start of each block.
    File,
    /// Lines of 32 bytes, a stop before one.
    Directory,
    /// From the drive's memory: `#`, channel 15.
    Memory,
    /// A relative file: stops anywhere.
    Records,
}

struct Channel {
    device: u8,
    secondary: u8,
    kind: Kind,
    /// The name it was opened with.
    name: Vec<u8>,
    /// Bytes from the drive the computer has not had yet.
    ahead: VecDeque<u8>,
    /// The last of them came with EOI.
    ends: bool,
    /// Bytes fetched since it was opened.
    fetched: usize,
    /// Reading it again from the start would not give the same bytes: written to, positioned,
    /// or opened by nobody here.
    once: bool,
    again: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    Data,
    Open,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    /// `there`: a drive holds DATA, bytes will be taken. `failed`: one was not.
    Listen { device: u8, secondary: u8, to: To, there: bool, failed: bool },
    /// `real`: the drive was told and has the bus.
    Talk { device: u8, secondary: u8, real: bool },
}

/// The bus between one computer and one adapter. Every method takes the adapter.
pub struct Direct {
    state: State,
    channels: Vec<Channel>,
    /// Bytes for the listener that have not gone out, and the start of all it got.
    out: Vec<u8>,
    head: Vec<u8>,
    wrote: bool,
    eoi: bool,
    /// None: not looked yet. False: the adapter shows no lines, every call goes on as it is.
    lines: Option<bool>,
    /// A look at the lines has shown a listener at least once: "nobody" is believed.
    proven: bool,
    /// Drives that were seen to listen.
    seen: [bool; 32],
    pub stats: Stats,
}

impl Default for Direct {
    fn default() -> Self {
        Self::new()
    }
}

impl Direct {
    pub const fn new() -> Self {
        Direct {
            state: State::Idle,
            channels: Vec::new(),
            out: Vec::new(),
            head: Vec::new(),
            wrote: false,
            eoi: false,
            lines: None,
            proven: false,
            seen: [false; 32],
            stats: Stats {
                talks: 0,
                talks_saved: 0,
                fetched: 0,
                given: 0,
                taken: 0,
                sent: 0,
                sends: 0,
                dropped: 0,
                again: 0,
                lost: 0,
                refused: 0,
            },
        }
    }

    /// Does it collect and fetch ahead with this adapter? Looks once.
    pub fn buffers(&mut self, b: &mut dyn Bridge) -> bool {
        if self.lines.is_none() {
            self.lines = Some(b.lines().is_ok());
        }
        self.lines == Some(true)
    }

    /// In a line for the log. Empty: nothing was done.
    pub fn report(&self) -> String {
        let s = &self.stats;
        if s.taken == 0 && s.given == 0 {
            return String::new();
        }
        alloc::format!(
            "{} bytes to drives in {} requests ({} refused), {} bytes from drives ({} fetched, {} thrown away), {} TALKs ({} more answered from memory), {} files opened again after lost bytes, {} reads lost{}",
            s.sent,
            s.sends,
            s.refused,
            s.given,
            s.fetched,
            s.dropped,
            s.talks,
            s.talks_saved,
            s.again,
            s.lost,
            if self.lines == Some(true) && !self.proven && s.taken > 0 { "; the DATA line never showed a listener" } else { "" }
        )
    }

    /// Forgets everything: the adapter is new, or the bus was reset.
    pub fn forget(&mut self) {
        let dropped: usize = self.channels.iter().map(|c| c.ahead.len()).sum();
        self.stats.dropped += dropped as u64;
        self.channels.clear();
        self.out.clear();
        self.state = State::Idle;
        self.seen = [false; 32];
        self.eoi = false;
    }

    /// Someone else has spoken on the bus through the same adapter (the kernel asked whether a
    /// drive is there): no drive talks or listens any more. What the drives have open is as it
    /// was, and so is what was fetched: a drive that is told to talk again goes on with the
    /// next byte. Bytes collected for a listener can no longer reach it: that write fails,
    /// where the computer sees it.
    pub fn interrupted(&mut self) {
        match self.state {
            State::Talk { device, secondary, real: true } => self.state = State::Talk { device, secondary, real: false },
            State::Listen { device, secondary, to, there: true, failed: false } => {
                self.out.clear();
                self.stats.refused += 1;
                self.state = State::Listen { device, secondary, to, there: true, failed: true };
            }
            _ => {}
        }
    }

    fn channel(&mut self, device: u8, secondary: u8) -> usize {
        if let Some(i) = self.channels.iter().position(|c| c.device == device && c.secondary == secondary) {
            return i;
        }
        // Not opened here: the message channel, or one opened before we were asked.
        self.channels.push(Channel {
            device,
            secondary,
            kind: if secondary == 15 { Kind::Memory } else { Kind::Records },
            name: Vec::new(),
            ahead: VecDeque::new(),
            ends: false,
            fetched: 0,
            once: true,
            again: 0,
        });
        self.channels.len() - 1
    }

    fn drop_ahead(&mut self, keep: impl Fn(&Channel) -> bool) {
        for c in self.channels.iter_mut().filter(|c| !keep(c)) {
            self.stats.dropped += c.ahead.len() as u64;
            c.ahead.clear();
            c.ends = false;
        }
    }

    fn forget_channels(&mut self, gone: impl Fn(&Channel) -> bool) {
        self.drop_ahead(|c| !gone(c));
        self.channels.retain(|c| !gone(c));
    }

    /// After a LISTEN: does a drive hold DATA?
    fn look(&mut self, b: &mut dyn Bridge, device: u8) -> Result<bool, Error> {
        b.sleep_ms(LOOK_MS);
        let there = b.lines()? & line::DATA != 0;
        if there {
            self.proven = true;
            self.seen[device as usize & 31] = true;
        }
        // Until the line has shown a listener once, "nobody" may be the line's fault.
        Ok(there || !self.proven)
    }

    /// Is the drive there and done with what it was doing? A LISTEN waits for a drive at work
    /// (a TALK must never: it hangs the adapter), and the DATA line then shows it.
    fn ready(&mut self, b: &mut dyn Bridge, device: u8) -> Result<bool, Error> {
        b.listen(device, 15)?;
        let looked = self.look(b, device);
        b.unlisten()?;
        looked?;
        if !self.seen[device as usize & 31] && !self.proven {
            // The lines tell nothing here: a command the drive takes tells (it costs the
            // drive's message, once).
            self.seen[device as usize & 31] = blocks::present(b, device)?;
        }
        Ok(self.seen[device as usize & 31])
    }

    fn begin(&mut self, b: &mut dyn Bridge, device: u8, secondary: u8, to: To) -> Result<(), Error> {
        if !self.buffers(b) {
            return match to {
                To::Data => b.listen(device, secondary),
                To::Open => b.open(device, secondary),
                To::Close => b.close(device, secondary),
            };
        }
        self.settle(b)?;
        self.out.clear();
        self.head.clear();
        self.wrote = false;
        self.state = State::Listen { device, secondary, to, there: false, failed: false };
        let there = match to {
            To::Data => {
                b.listen(device, secondary)?;
                self.look(b, device)?
            }
            To::Open => {
                self.forget_channels(|c| c.device == device && c.secondary == secondary);
                b.open(device, secondary)?;
                self.look(b, device)?
            }
            To::Close => {
                // Closing the message channel closes every file of the drive.
                self.forget_channels(|c| c.device == device && (c.secondary == secondary || secondary == 15));
                b.close(device, secondary)?;
                false
            }
        };
        self.state = State::Listen { device, secondary, to, there, failed: false };
        Ok(())
    }

    /// Ends what the computer left unfinished (it never does; a program that was stopped may).
    fn settle(&mut self, b: &mut dyn Bridge) -> Result<(), Error> {
        match self.state {
            State::Idle => Ok(()),
            State::Listen { .. } => self.unlisten(b),
            State::Talk { .. } => self.untalk(b),
        }
    }

    /// LISTEN `device`, bytes for channel `secondary` follow.
    pub fn listen(&mut self, b: &mut dyn Bridge, device: u8, secondary: u8) -> Result<(), Error> {
        self.begin(b, device, secondary, To::Data)
    }

    /// LISTEN `device` and OPEN channel `secondary`; the name follows.
    pub fn open(&mut self, b: &mut dyn Bridge, device: u8, secondary: u8) -> Result<(), Error> {
        self.begin(b, device, secondary, To::Open)
    }

    /// LISTEN `device` and CLOSE channel `secondary`.
    pub fn close(&mut self, b: &mut dyn Bridge, device: u8, secondary: u8) -> Result<(), Error> {
        self.begin(b, device, secondary, To::Close)
    }

    /// Sends what is collected: all of it (`last`, before the UNLISTEN), or full requests only.
    fn flush(&mut self, b: &mut dyn Bridge, last: bool) -> Result<(), Error> {
        let State::Listen { device, secondary, to, there, failed } = self.state else { return Ok(()) };
        while !failed && there && (self.out.len() > OUT_CHUNK || (last && !self.out.is_empty())) {
            let n = self.out.len().min(OUT_CHUNK);
            self.stats.sends += 1;
            let took = b.write(&self.out[..n]);
            let took = match took {
                Ok(t) => t,
                Err(e) => {
                    self.out.clear();
                    self.stats.refused += 1;
                    self.state = State::Listen { device, secondary, to, there, failed: true };
                    return Err(e);
                }
            };
            self.stats.sent += took as u64;
            if took > 0 {
                self.seen[device as usize & 31] = true;
            }
            if took < n {
                self.out.clear();
                self.stats.refused += 1;
                self.state = State::Listen { device, secondary, to, there, failed: true };
                return Ok(());
            }
            self.out.drain(..n);
        }
        Ok(())
    }

    /// Bytes for the listener. Returns how many are taken: all, or none when nobody listens.
    pub fn write(&mut self, b: &mut dyn Bridge, data: &[u8]) -> Result<usize, Error> {
        if !self.buffers(b) {
            return b.write(data);
        }
        let State::Listen { there, failed, .. } = self.state else { return Ok(0) };
        if !there || failed {
            return Ok(0);
        }
        self.out.extend_from_slice(data);
        let room = HEAD - self.head.len().min(HEAD);
        self.head.extend_from_slice(&data[..data.len().min(room)]);
        self.wrote |= !data.is_empty();
        self.stats.taken += data.len() as u64;
        self.flush(b, false)?;
        match self.state {
            State::Listen { failed: true, .. } => Ok(0),
            _ => Ok(data.len()),
        }
    }

    /// UNLISTEN: what was collected goes out, its last byte with EOI.
    ///
    /// **What is fetched ahead and no longer true is thrown away here:**
    /// - anything written to a channel: what was fetched from that channel;
    /// - any command: the rest of the drive's last message;
    /// - `P` (a record of a relative file): what was fetched from the channel it names, which
    ///   is a relative file from now on;
    /// - `U1`/`UA`, `U2`/`UB`, `B-…`, `M-W`, `M-E`, `U3` to `U8`: what was fetched from the
    ///   drive's direct-access channels (their buffers or pointers have changed);
    /// - `UI`, `UJ`, `U9`, `U:` (the drive starts again): everything of that drive.
    ///
    /// A file being read keeps its bytes through every other command: the drive would send
    /// the same ones.
    pub fn unlisten(&mut self, b: &mut dyn Bridge) -> Result<(), Error> {
        if !self.buffers(b) {
            return b.unlisten();
        }
        let State::Listen { device, secondary, to, there, .. } = self.state else {
            return b.unlisten();
        };
        let sent = self.flush(b, true);
        let failed = matches!(self.state, State::Listen { failed: true, .. });
        self.state = State::Idle;
        self.out.clear();
        let unlistened = b.unlisten();
        let head = core::mem::take(&mut self.head);
        let command = secondary == 15 && self.wrote && to != To::Close;
        if to == To::Open && there && !failed && secondary != 15 {
            let kind = match head.first() {
                Some(b'#') => Kind::Memory,
                Some(b'$') => Kind::Directory,
                _ if head.windows(3).any(|w| w == b",L,") => Kind::Records,
                _ => Kind::File,
            };
            // A name that names its mode: read (or none, which is read), or anything else.
            let mode = head.split(|&c| c == b',').nth(2).and_then(|m| m.first().copied());
            let once = kind == Kind::Records || kind == Kind::Memory || head.len() >= HEAD || secondary == 1 || !matches!(mode, None | Some(b'R'));
            self.channels.push(Channel { device, secondary, kind, name: head.clone(), ahead: VecDeque::new(), ends: false, fetched: 0, once, again: 0 });
        }
        if to == To::Data && secondary != 15 && self.wrote {
            let c = self.channel(device, secondary);
            self.channels[c].once = true;
            self.drop_ahead(|c| !(c.device == device && c.secondary == secondary));
        }
        if command {
            self.drop_ahead(|c| !(c.device == device && c.secondary == 15));
            let two = (head.first().copied().unwrap_or(0), head.get(1).copied().unwrap_or(0));
            match two {
                (b'P', channel) => {
                    let secondary = channel & 0x0f;
                    let c = self.channel(device, secondary);
                    self.channels[c].kind = Kind::Records;
                    self.channels[c].once = true;
                    self.drop_ahead(|c| !(c.device == device && c.secondary == secondary));
                }
                (b'U', b'I' | b'J' | b'9' | b':') => self.forget_channels(|c| c.device == device),
                (b'U', _) | (b'B', _) | (b'M', _) => self.drop_ahead(|c| !(c.device == device && c.kind == Kind::Memory)),
                _ => {}
            }
        }
        sent?;
        unlistened
    }

    /// TALK `device` on channel `secondary`. The drive hears of it when bytes are needed.
    pub fn talk(&mut self, b: &mut dyn Bridge, device: u8, secondary: u8) -> Result<(), Error> {
        if !self.buffers(b) {
            return b.talk(device, secondary);
        }
        self.settle(b)?;
        self.eoi = false;
        self.state = State::Talk { device, secondary, real: false };
        Ok(())
    }

    /// UNTALK. What was fetched ahead stays for the next TALK.
    pub fn untalk(&mut self, b: &mut dyn Bridge) -> Result<(), Error> {
        if !self.buffers(b) {
            return b.untalk();
        }
        let was = core::mem::replace(&mut self.state, State::Idle);
        match was {
            State::Talk { real: true, .. } => b.untalk(),
            State::Talk { real: false, .. } => {
                self.stats.talks_saved += 1;
                Ok(())
            }
            _ => b.untalk(),
        }
    }

    /// How big the next piece is, and how much longer a drive may take for it.
    fn piece(c: &Channel) -> (usize, u32) {
        match c.kind {
            Kind::File => {
                let at = c.fetched % BLOCK;
                (if at < CHUNK { CHUNK - at } else { BLOCK - at }, if at == 0 { STALL_MS } else { 0 })
            }
            Kind::Directory => (DIR_CHUNK - c.fetched % DIR_CHUNK, 0),
            Kind::Memory => (CHUNK, 0),
            Kind::Records => (CHUNK, STALL_MS),
        }
    }

    /// Fetches a piece from the drive. False: nothing came.
    fn fetch(&mut self, b: &mut dyn Bridge, c: usize) -> Result<bool, Error> {
        let State::Talk { device, secondary, real } = self.state else { return Ok(false) };
        if !real {
            if !self.ready(b, device)? {
                return Ok(false);
            }
            b.talk(device, secondary)?;
            self.stats.talks += 1;
            self.state = State::Talk { device, secondary, real: true };
        }
        let (want, stall) = Self::piece(&self.channels[c]);
        let mut piece = [0u8; CHUNK];
        match b.read_stalling(&mut piece[..want], stall) {
            Ok(n) => {
                let eoi = b.eoi()?;
                let ch = &mut self.channels[c];
                ch.ahead.extend(&piece[..n]);
                ch.fetched += n;
                ch.ends = eoi && n > 0;
                self.stats.fetched += n as u64;
                if n == 0 {
                    // Nothing to send: the C64 sees a timeout, with EOI when the drive let
                    // go of the bus (a file that was not found).
                    self.eoi = eoi;
                }
                Ok(n > 0)
            }
            Err(Error::Protocol) if !self.channels[c].once && self.channels[c].again < AGAIN => {
                self.channels[c].again += 1;
                self.stats.again += 1;
                match self.again(b, c) {
                    Ok(()) => Ok(true),
                    Err(e) => {
                        self.stats.lost += 1;
                        Err(e)
                    }
                }
            }
            Err(e) => {
                self.stats.lost += 1;
                Err(e)
            }
        }
    }

    /// Bytes were lost on the way: closes the file, opens it again and reads up to where it
    /// was. The drive talks again afterwards.
    fn again(&mut self, b: &mut dyn Bridge, c: usize) -> Result<(), Error> {
        let (device, secondary, name, mut left) = {
            let ch = &self.channels[c];
            (ch.device, ch.secondary, ch.name.clone(), ch.fetched)
        };
        let _ = b.untalk();
        self.state = State::Talk { device, secondary, real: false };
        b.close(device, secondary)?;
        b.unlisten()?;
        b.open(device, secondary)?;
        let took = b.write(&name)?;
        b.unlisten()?;
        if took != name.len() || !self.ready(b, device)? {
            return Err(Error::Protocol);
        }
        b.talk(device, secondary)?;
        self.stats.talks += 1;
        self.state = State::Talk { device, secondary, real: true };
        self.channels[c].fetched = 0;
        let mut piece = [0u8; CHUNK];
        while left > 0 {
            let (want, stall) = Self::piece(&self.channels[c]);
            let want = want.min(left);
            let n = b.read_stalling(&mut piece[..want], stall)?;
            if n < want {
                return Err(Error::Protocol);
            }
            self.channels[c].fetched += n;
            left -= n;
        }
        Ok(())
    }

    /// Bytes from the talker: as many as asked for, fewer when the drive's last byte came (EOI,
    /// [`eoi`](Self::eoi) tells) or when it sends nothing.
    pub fn read(&mut self, b: &mut dyn Bridge, buf: &mut [u8]) -> Result<usize, Error> {
        if !self.buffers(b) {
            return b.read(buf);
        }
        let State::Talk { device, secondary, .. } = self.state else { return Ok(0) };
        self.eoi = false;
        let c = self.channel(device, secondary);
        let mut n = 0;
        while n < buf.len() {
            let ch = &mut self.channels[c];
            if let Some(byte) = ch.ahead.pop_front() {
                buf[n] = byte;
                n += 1;
                if ch.ahead.is_empty() && ch.ends {
                    ch.ends = false;
                    self.eoi = true;
                    break;
                }
            } else if !self.fetch(b, c)? {
                break;
            }
        }
        self.stats.given += n as u64;
        Ok(n)
    }

    /// Whether the last byte read came with EOI.
    pub fn eoi(&mut self, b: &mut dyn Bridge) -> Result<bool, Error> {
        if self.buffers(b) { Ok(self.eoi) } else { b.eoi() }
    }

    /// Pulls the bus's RESET line: every drive starts again, nothing is open any more.
    pub fn reset(&mut self, b: &mut dyn Bridge) -> Result<(), Error> {
        self.forget();
        b.reset()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::testdisk::{bus, program};
    use crate::sim::{XuDevice, XumDevice};
    use crate::xu1541::Xu1541;
    use crate::xum1541::Xum1541;

    /// A simulated XU1541 with a 1541 that behaves as the real one: it is slow to start a job,
    /// and it stops for a block read ahead and for a directory block.
    fn xu() -> Xu1541<XuDevice> {
        let mut device = XuDevice::new(bus());
        let d = device.bus.drive(8);
        d.job_ms = 250;
        d.ahead_ms = 150;
        d.dir_ms = 120;
        Xu1541::open(device).ok().unwrap()
    }

    /// The rule of `xu1541.rs` held, and the adapter still answers.
    fn undisturbed(x: &mut Xu1541<XuDevice>) {
        let d = x.usb_mut();
        assert_eq!((d.disturbed, d.disturbed_atn, d.wedged), (0, 0, false));
    }

    // What VICE does for the C64 (`serial/realdevice.c`): every byte its own call.

    fn name(d: &mut Direct, b: &mut dyn Bridge, device: u8, secondary: u8, name: &[u8]) -> Result<usize, Error> {
        d.open(b, device, secondary)?;
        let mut took = 0;
        for byte in name {
            took += d.write(b, &[*byte])?;
        }
        d.unlisten(b)?;
        Ok(took)
    }

    fn close(d: &mut Direct, b: &mut dyn Bridge, device: u8, secondary: u8) {
        d.close(b, device, secondary).unwrap();
        d.unlisten(b).unwrap();
    }

    /// Reads to the end as the KERNAL's LOAD does. The status byte of the last read: 0, $40
    /// (the end), 2 (nothing came), $42.
    fn bytes(d: &mut Direct, b: &mut dyn Bridge, device: u8, secondary: u8, at_most: usize) -> (Vec<u8>, u8) {
        d.talk(b, device, secondary).unwrap();
        let mut out = Vec::new();
        let mut st = 0;
        while st == 0 && out.len() < at_most {
            let mut c = [0u8];
            let n = d.read(b, &mut c).unwrap();
            st = if n == 1 { 0 } else { 2 } | if d.eoi(b).unwrap() { 0x40 } else { 0 };
            if n == 1 {
                out.push(c[0]);
            }
        }
        d.untalk(b).unwrap();
        (out, st)
    }

    fn load(d: &mut Direct, b: &mut dyn Bridge, device: u8, file: &[u8]) -> (Vec<u8>, u8) {
        assert_eq!(name(d, b, device, 0, file), Ok(file.len()));
        let r = bytes(d, b, device, 0, usize::MAX);
        close(d, b, device, 0);
        r
    }

    fn command(d: &mut Direct, b: &mut dyn Bridge, device: u8, text: &[u8]) -> usize {
        d.listen(b, device, 15).unwrap();
        let took = text.iter().map(|c| d.write(b, &[*c]).unwrap()).sum();
        d.unlisten(b).unwrap();
        took
    }

    fn message(d: &mut Direct, b: &mut dyn Bridge, device: u8) -> Vec<u8> {
        bytes(d, b, device, 15, usize::MAX).0
    }

    fn big() -> Vec<u8> {
        let mut p = alloc::vec![0x01, 0x08];
        p.extend((0..5000u32).map(|i| (i * 13 + i / 254) as u8));
        p
    }

    /// The simulated drive's stops are real trouble: read in the adapter's largest pieces, as
    /// before, a file comes with lost bytes.
    #[test]
    fn the_simulated_drive_stops_where_a_1541_does() {
        let mut x = xu();
        x.usb_mut().bus.drive(8).add(b"BIG", b'P', &big());
        x.open(8, 0).unwrap();
        x.write(b"BIG").unwrap();
        x.unlisten().unwrap();
        x.talk(8, 0).unwrap();
        let mut all = alloc::vec![0u8; 5002];
        assert_eq!(x.read(&mut all), Err(Error::Protocol));
        assert!(x.usb_mut().disturbed > 0);
    }

    /// A program is loaded as the C64 loads it, byte by byte: every byte right, nothing asked
    /// of the adapter while bytes moved, and about as fast as the drive sends.
    #[test]
    fn a_program_loads_byte_by_byte() {
        let mut x = xu();
        x.usb_mut().bus.drive(8).add(b"BIG", b'P', &big());
        let mut d = Direct::new();
        let t0 = x.usb_mut().now_ms();
        let (data, st) = load(&mut d, &mut x, 8, b"BIG");
        let ms = x.usb_mut().now_ms() - t0;
        assert!(data == big(), "{} bytes", data.len());
        assert_eq!(st, 0x40);
        undisturbed(&mut x);
        // 20 blocks: two pieces each, one TALK for all of them, the name in one request.
        assert_eq!((d.stats.talks, d.stats.sends, d.stats.again, d.stats.lost), (1, 1, 0, 0));
        assert_eq!((d.stats.fetched, d.stats.given, d.stats.dropped), (5002, 5002, 0));
        let blocks = 5002u64.div_ceil(254);
        std::println!("direct: a program of {blocks} blocks in {ms} ms, {} ms a block (the simulated drive: 2 ms a byte, 150 ms a block read ahead)", ms / blocks);
        assert!(ms / blocks < 1150, "{} ms a block", ms / blocks);
        // The small one of the test disk, and one that is not there: no byte, the end at once.
        assert_eq!(load(&mut d, &mut x, 8, b"TEST"), (program(), 0x40));
        assert_eq!(load(&mut d, &mut x, 8, b"NOPE"), (Vec::new(), 0x42));
        assert_eq!(message(&mut d, &mut x, 8), b"62,FILE NOT FOUND,00,00\r");
        undisturbed(&mut x);
    }

    /// In the middle of a LOAD the user opens the menu, and the kernel asks the drive whether
    /// it is there: a LISTEN and an UNLISTEN, after which the drive talks no more. Told about
    /// it, the layer sends the TALK again and the drive goes on with the next byte. Not told,
    /// the load would come to nothing (the control).
    #[test]
    fn the_bus_is_used_by_someone_else_in_between() {
        for told in [false, true] {
            let mut x = xu();
            x.usb_mut().bus.drive(8).add(b"BIG", b'P', &big());
            let mut d = Direct::new();
            assert_eq!(name(&mut d, &mut x, 8, 0, b"BIG"), Ok(3));
            // 300 bytes, and the drive is still the talker: the computer is in the middle of its loop.
            d.talk(&mut x, 8, 0).unwrap();
            let mut c = [0u8];
            let mut first = Vec::new();
            for _ in 0..300 {
                assert_eq!(d.read(&mut x, &mut c), Ok(1));
                assert_eq!(d.eoi(&mut x), Ok(false));
                first.push(c[0]);
            }
            assert_eq!(crate::blocks::present(&mut x, 8), Ok(true));
            if told {
                d.interrupted();
            }
            let mut rest = Vec::new();
            let mut failed = false;
            loop {
                match d.read(&mut x, &mut c) {
                    Ok(1) => rest.push(c[0]),
                    Ok(_) => break,
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
                if d.eoi(&mut x).unwrap() {
                    break;
                }
            }
            let whole = [first, rest].concat();
            if told {
                assert!(!failed && whole == big(), "{} of {} bytes, failed: {failed}", whole.len(), big().len());
                assert_eq!((d.stats.talks, d.stats.again, d.stats.lost), (2, 0, 0));
                undisturbed(&mut x);
            } else {
                // Not told: the drive is asked for bytes it no longer sends. The file is read again
                // from its start (it can be), or the load fails.
                std::println!("direct: the bus used in between, not told: {:?}, failed: {failed}, {} bytes", d.stats, whole.len());
                assert!(failed || whole != big() || d.stats.again > 0, "the control shows nothing: {:?}", d.stats);
            }
        }
    }

    /// The directory of a full disk: the drive stops before every eighth entry.
    #[test]
    fn a_long_directory() {
        let mut x = xu();
        for i in 0..40u8 {
            x.usb_mut().bus.drive(8).add(&[b'F', b'0' + i / 10, b'0' + i % 10], b'S', b"X");
        }
        let mut d = Direct::new();
        let (listing, st) = load(&mut d, &mut x, 8, b"$");
        assert_eq!(st, 0x40);
        assert!(listing.len() > 1200 && listing.windows(12).any(|w| w == b"BLOCKS FREE."));
        assert!(listing.windows(5).any(|w| w == b"\"F39\""));
        assert!(x.stats.waits > 0, "the talker's CLK was never waited for");
        undisturbed(&mut x);
    }

    /// `GET#` in BASIC: TALK, one byte, UNTALK, again and again. The drive is talked to once.
    #[test]
    fn byte_by_byte_with_an_untalk_after_each() {
        let mut x = xu();
        let mut d = Direct::new();
        assert_eq!(name(&mut d, &mut x, 8, 2, b"TEST,P,R"), Ok(8));
        let mut data = Vec::new();
        loop {
            let (one, st) = bytes(&mut d, &mut x, 8, 2, 1);
            data.extend(one);
            if st != 0 {
                assert_eq!(st, 0x40);
                break;
            }
        }
        assert!(data == program());
        // Eight pieces for four blocks: a TALK for each (the UNTALK after the piece's first byte
        // went to the drive), none for the other 994 bytes.
        assert_eq!((d.stats.talks, d.stats.talks_saved), (8, 994));
        // A command in between does not cost the file's bytes; closing it does.
        assert_eq!(name(&mut d, &mut x, 8, 3, b"TEST"), Ok(4));
        assert_eq!(bytes(&mut d, &mut x, 8, 3, 3).0, program()[..3]);
        assert_eq!(command(&mut d, &mut x, 8, b"I"), 1);
        assert_eq!(bytes(&mut d, &mut x, 8, 3, 3).0, program()[3..6]);
        let dropped = d.stats.dropped;
        close(&mut d, &mut x, 8, 3);
        assert_eq!(d.stats.dropped, dropped + 121);
        close(&mut d, &mut x, 8, 2);
        undisturbed(&mut x);
    }

    /// A program is saved byte by byte: it goes out in three requests, not in 300.
    #[test]
    fn a_program_is_saved() {
        let mut x = xu();
        let mut d = Direct::new();
        let data: Vec<u8> = (0..300u32).map(|i| (i * 3) as u8).collect();
        assert_eq!(name(&mut d, &mut x, 8, 1, b"NEW"), Ok(3));
        d.listen(&mut x, 8, 1).unwrap();
        for byte in &data {
            assert_eq!(d.write(&mut x, &[*byte]), Ok(1));
        }
        d.unlisten(&mut x).unwrap();
        close(&mut d, &mut x, 8, 1);
        assert_eq!(x.usb_mut().bus.drive(8).file(b"NEW").map(|f| f.data.clone()), Some(data.clone()));
        assert_eq!((d.stats.sends, d.stats.sent, d.stats.refused), (4, 303, 0));
        assert_eq!(message(&mut d, &mut x, 8), b"00, OK,00,00\r");
        // Saved again under the same name: the drive does not open the file, and nobody
        // listens. The first byte says so, as on a C64.
        assert_eq!(name(&mut d, &mut x, 8, 1, b"NEW"), Ok(3));
        d.listen(&mut x, 8, 1).unwrap();
        assert_eq!(d.write(&mut x, &[1]), Ok(0));
        d.unlisten(&mut x).unwrap();
        close(&mut d, &mut x, 8, 1);
        assert_eq!(message(&mut d, &mut x, 8), b"63,FILE EXISTS,00,00\r");
        assert_eq!(load(&mut d, &mut x, 8, b"NEW"), (data, 0x40));
        undisturbed(&mut x);
    }

    /// A drive number nobody has: the first byte is not taken, and a TALK never reaches the
    /// adapter, which would wait for that drive for ever.
    #[test]
    fn a_drive_that_isnt_there() {
        let mut x = xu();
        let mut d = Direct::new();
        // Drive 8 must have been seen to listen before "nobody" is believed.
        assert_eq!(message(&mut d, &mut x, 8), b"73,CBM DOS V2.6 1541,00,00\r");
        assert_eq!(name(&mut d, &mut x, 9, 0, b"TEST"), Ok(0));
        assert_eq!(command(&mut d, &mut x, 9, b"I"), 0);
        let talks = d.stats.talks;
        assert_eq!(bytes(&mut d, &mut x, 9, 15, usize::MAX), (Vec::new(), 2));
        assert_eq!(d.stats.talks, talks);
        undisturbed(&mut x);
        // Asked first of all, before any drive was seen: the same.
        let mut x = xu();
        let mut d = Direct::new();
        assert_eq!(bytes(&mut d, &mut x, 9, 15, usize::MAX), (Vec::new(), 2));
        assert_eq!(message(&mut d, &mut x, 8), b"73,CBM DOS V2.6 1541,00,00\r");
        undisturbed(&mut x);
    }

    /// The drive's message is fetched whole; a command makes a new one, and the rest of the
    /// old one is gone, as in the drive.
    #[test]
    fn the_message_and_commands() {
        let mut x = xu();
        let mut d = Direct::new();
        assert_eq!(bytes(&mut d, &mut x, 8, 15, 2).0, b"73");
        assert_eq!(bytes(&mut d, &mut x, 8, 15, 5).0, b",CBM ");
        assert_eq!(command(&mut d, &mut x, 8, b"S0:NOTES"), 8);
        assert_eq!(message(&mut d, &mut x, 8), b"01,FILES SCRATCHED,01,00\r");
        assert_eq!(message(&mut d, &mut x, 8), b"00, OK,00,00\r");
        assert_eq!(command(&mut d, &mut x, 8, b"R0:PROG=TEST"), 12);
        assert_eq!(load(&mut d, &mut x, 8, b"PROG"), (program(), 0x40));
        // A command sent with the OPEN, as `OPEN 15,8,15,"..."` does.
        assert_eq!(name(&mut d, &mut x, 8, 15, b"XYZ"), Ok(3));
        assert_eq!(message(&mut d, &mut x, 8), b"31,SYNTAX ERROR,00,00\r");
        close(&mut d, &mut x, 8, 15);
        undisturbed(&mut x);
    }

    /// Blocks through a direct-access channel: what was fetched of one block is not handed
    /// out after the next `U1`.
    #[test]
    fn blocks_through_a_buffer() {
        let mut device = XuDevice::new(bus());
        let image: Vec<u8> = (0..crate::blocks::D64_SIZE as u32).map(|i| (i / 256 * 7 + i % 256) as u8).collect();
        device.bus.drive(8).image = Some(image.clone());
        device.bus.drive(8).job_ms = 200;
        let mut x = Xu1541::open(device).ok().unwrap();
        let mut d = Direct::new();
        assert_eq!(name(&mut d, &mut x, 8, 2, b"#"), Ok(1));
        assert_eq!(command(&mut d, &mut x, 8, b"U1 2 0 1 0"), 10);
        assert_eq!(bytes(&mut d, &mut x, 8, 2, 10).0, image[..10]);
        assert_eq!(command(&mut d, &mut x, 8, b"U1 2 0 1 5"), 10);
        let (block, st) = bytes(&mut d, &mut x, 8, 2, usize::MAX);
        assert_eq!(st, 0x40);
        assert!(block == image[5 * 256..6 * 256]);
        assert_eq!(d.stats.dropped, 117);
        close(&mut d, &mut x, 8, 2);
        undisturbed(&mut x);
    }

    /// Formatting takes a minute and a half. The C64 waits at its next call, however long;
    /// the bus is not reset under the drive.
    #[test]
    fn formatting_is_waited_for() {
        let mut x = xu();
        x.usb_mut().bus.drive(8).format_ms = 90_000;
        x.patience(12);
        let mut d = Direct::new();
        assert_eq!(name(&mut d, &mut x, 8, 15, b"N0:FRESH,AB"), Ok(11));
        let t0 = x.usb_mut().now_ms();
        close(&mut d, &mut x, 8, 15);
        let ms = x.usb_mut().now_ms() - t0;
        assert!((90_000..100_000).contains(&ms), "{ms} ms");
        assert_eq!((x.stats.resets, x.stats.rounds), (0, 4));
        assert_eq!(message(&mut d, &mut x, 8), b"00, OK,00,00\r");
        let (listing, _) = load(&mut d, &mut x, 8, b"$");
        assert!(listing.windows(5).any(|w| w == b"FRESH") && !listing.windows(4).any(|w| w == b"TEST"));
        // (A question that comes at the very moment the drive is done costs that LISTEN; it is
        // sent again. That is counted, and it is all that may have happened.)
        assert_eq!((x.usb_mut().disturbed, x.usb_mut().wedged), (0, false));
        // Without that patience the adapter's own 20 s are all a drive gets (for blocks).
        let mut x = xu();
        x.usb_mut().bus.drive(8).format_ms = 90_000;
        let mut d = Direct::new();
        assert_eq!(name(&mut d, &mut x, 8, 15, b"N0:FRESH,AB"), Ok(11));
        assert_eq!(d.close(&mut x, 8, 15), Err(Error::Timeout));
        assert_eq!(x.stats.resets, 1);
    }

    /// A block that the drive had to try again: it stops for longer than is waited in silence,
    /// the question comes while bytes move, bytes are lost. The file is opened again and read
    /// up to there; the C64 gets every byte, a little later.
    #[test]
    fn lost_bytes_cost_time_not_the_load() {
        let mut x = xu();
        x.usb_mut().bus.drive(8).add(b"BIG", b'P', &big());
        let mut d = Direct::new();
        assert_eq!(name(&mut d, &mut x, 8, 0, b"BIG"), Ok(3));
        d.talk(&mut x, 8, 0).unwrap();
        let mut data = Vec::new();
        let mut st = 0;
        while st == 0 {
            if data.len() == 2000 {
                x.usb_mut().bus.drive(8).hiccup_ms = 2000;
            }
            let mut c = [0u8];
            assert_eq!(d.read(&mut x, &mut c), Ok(1));
            data.push(c[0]);
            st = if d.eoi(&mut x).unwrap() { 0x40 } else { 0 };
        }
        d.untalk(&mut x).unwrap();
        close(&mut d, &mut x, 8, 0);
        let first = data.iter().zip(big().iter()).position(|(a, b)| a != b);
        assert!(data == big(), "{} bytes, the first wrong one at {first:?}; {:?}", data.len(), d.stats);
        assert_eq!((d.stats.again, d.stats.lost), (1, 0));
        assert!(x.usb_mut().disturbed > 0 && !x.usb_mut().wedged);
        // A file that is written to cannot be read again from its start: there the error shows.
        let mut x = xu();
        x.usb_mut().bus.drive(8).add(b"BIG", b'P', &big());
        let mut d = Direct::new();
        assert_eq!(name(&mut d, &mut x, 8, 2, b"BIG,P,M"), Ok(7));
        d.talk(&mut x, 8, 2).unwrap();
        x.usb_mut().bus.drive(8).hiccup_ms = 2000;
        let mut all = alloc::vec![0u8; 5002];
        assert_eq!(d.read(&mut x, &mut all), Err(Error::Protocol));
        assert_eq!((d.stats.again, d.stats.lost), (0, 1));
    }

    /// A ZoomFloppy's driver shows no lines: every call goes to it as it comes.
    #[test]
    fn an_adapter_without_lines_gets_every_call() {
        let mut z = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        let mut d = Direct::new();
        assert!(!d.buffers(&mut z));
        assert_eq!(load(&mut d, &mut z, 8, b"TEST"), (program(), 0x40));
        assert_eq!(load(&mut d, &mut z, 8, b"NOPE").0, Vec::new());
        assert_eq!(message(&mut d, &mut z, 8), b"62,FILE NOT FOUND,00,00\r");
        assert_eq!(name(&mut d, &mut z, 9, 0, b"TEST"), Ok(0));
        assert_eq!(d.stats, Stats::default());
        assert_eq!(d.report(), "");
    }
}
