//! VICE's binary monitor: the emulator's remote control over the network. The protocol is
//! in VICE's manual, chapter "Binary monitor"; its version 2.
//!
//! Any command stops the C64, until [`Monitor::resume`] lets it run on.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::R;

/// VICE's usual port, and VICEBOOT's. (Yes, the processor's number.)
pub const PORT: u16 = 6502;

const STX: u8 = 2;
const API: u8 = 2;
/// The number of messages VICE sends on its own.
const EVENT: u32 = u32::MAX;
/// VICE's error "I don't know this command".
const UNKNOWN_COMMAND: u8 = 0x83;

mod cmd {
    pub const MEM_GET: u8 = 0x01;
    pub const MEM_SET: u8 = 0x02;
    pub const CHECKPOINT_INFO: u8 = 0x11;
    pub const CHECKPOINT_SET: u8 = 0x12;
    pub const CHECKPOINT_DELETE: u8 = 0x13;
    pub const CHECKPOINT_LIST: u8 = 0x14;
    pub const REGISTERS_GET: u8 = 0x31;
    pub const JAM: u8 = 0x61;
    pub const STOPPED: u8 = 0x62;
    pub const ADVANCE: u8 = 0x71;
    pub const UNTIL_RETURN: u8 = 0x73;
    pub const PING: u8 = 0x81;
    pub const DISPLAY_GET: u8 = 0x84;
    pub const PALETTE_GET: u8 = 0x91;
    pub const REGISTERS_AVAILABLE: u8 = 0x83;
    pub const RESOURCE_SET: u8 = 0x52;
    pub const JOYPORT_SET: u8 = 0xA2;
    pub const EXIT: u8 = 0xAA;
    pub const RESET: u8 = 0xCC;
    /// VICEBOOT's addition (`vice-port/patches/0004-binmon-autostart-image.patch`).
    pub const AUTOSTART_IMAGE: u8 = 0xDE;
    /// VICEBOOT's addition (`vice-port/patches/0005-binmon-attach-image.patch`).
    pub const ATTACH_IMAGE: u8 = 0xDF;
}

/// Which memory: at many addresses the C64 has several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    /// What the processor sees at the moment.
    Cpu = 0,
    /// The RAM, also where a ROM or the chips are in front of it.
    Ram = 1,
}

/// What a stop waits for; the numbers are VICE's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Written = 2,
    Executed = 4,
}

/// What the C64 shows, with its borders: one byte for each dot, the number of its colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub width: usize,
    pub height: usize,
    /// Where the inner part (inside the borders, 320 x 200 dots) begins.
    pub x: usize,
    pub y: usize,
    pub dots: Vec<u8>,
}

impl Display {
    /// The 320 x 200 dots inside the borders, row by row.
    pub fn inner(&self) -> Vec<u8> {
        (0..200).flat_map(|row| self.dots[(self.y + row) * self.width + self.x..][..320].iter().copied()).collect()
    }
}

#[derive(Debug)]
struct Message {
    kind: u8,
    error: u8,
    id: u32,
    body: Vec<u8>,
}

pub struct Monitor {
    stream: TcpStream,
    addr: String,
    timeout: Duration,
    next_id: u32,
    received: Vec<u8>,
    events: VecDeque<Message>,
    /// Memory space, name and number of the registers, when they were asked for.
    registers: Vec<(u8, String, u8)>,
    lost: bool,
}

/// The first message in `b`, and how long it is. None: not all of it is there yet.
fn parse(b: &[u8]) -> R<Option<(Message, usize)>> {
    if b.first().is_some_and(|c| *c != STX) {
        return Err("the answer isn't from VICE's binary monitor".into());
    }
    let word = |o: usize| b.get(o..o + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let (Some(len), Some(id)) = (word(2), word(8)) else { return Ok(None) };
    let end = 12 + len as usize;
    Ok(b.get(12..end).map(|body| (Message { kind: b[6], error: b[7], id, body: body.to_vec() }, end)))
}

/// `192.168.1.20`, `c64.local` or with a port: `192.168.1.20:6510`.
fn with_port(target: &str) -> String {
    match target.rsplit_once(':') {
        Some((_, p)) if p.parse::<u16>().is_ok() => target.into(),
        _ => format!("{target}:{PORT}"),
    }
}

impl Monitor {
    /// `target`: name or IP address of the machine, with or without a port.
    pub fn connect(target: &str, timeout: Duration) -> R<Monitor> {
        let addr = with_port(target);
        let found = addr.to_socket_addrs().map_err(|_| format!("there is no machine called \"{target}\" in the network. Its IP address works, too: VICEBOOT shows it in the menu under Network"))?;
        let mut why = String::new();
        for a in found {
            match TcpStream::connect_timeout(&a, timeout) {
                Ok(stream) => {
                    let set = stream.set_nodelay(true).and_then(|()| stream.set_write_timeout(Some(timeout)));
                    set.map_err(|e| format!("{addr}: {e}"))?;
                    return Ok(Monitor { stream, addr, timeout, next_id: 1, received: Vec::new(), events: VecDeque::new(), registers: Vec::new(), lost: false });
                }
                Err(e) => why = e.to_string(),
            }
        }
        Err(format!("cannot reach VICE at {addr} ({why}). Is the machine on, is the address right (VICEBOOT shows it in the menu under Network), and is \"Binary monitor\" switched on there?"))
    }

    /// Has the connection ended?
    pub fn is_lost(&self) -> bool {
        self.lost
    }

    fn lost(&mut self, e: impl std::fmt::Display) -> String {
        self.lost = true;
        format!("the connection to {} is lost: {e}", self.addr)
    }

    /// The next message, or None when the time is over.
    fn receive(&mut self, until: Instant) -> R<Option<Message>> {
        loop {
            if let Some((m, n)) = parse(&self.received)? {
                self.received.drain(..n);
                return Ok(Some(m));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.stream.set_read_timeout(Some(left)).map_err(|e| self.lost(e))?;
            let mut part = [0; 4096];
            match self.stream.read(&mut part) {
                Ok(0) => return Err(self.lost("VICE has closed it")),
                Ok(n) => self.received.extend_from_slice(&part[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => return Err(self.lost(e)),
            }
        }
    }

    /// Sends a command. Gives the messages that answer it, the last one with type `answer`,
    /// or VICE's error number.
    fn ask(&mut self, command: u8, answer: u8, body: &[u8]) -> R<Result<Vec<Message>, u8>> {
        let id = self.next_id;
        self.next_id = self.next_id % (EVENT - 1) + 1;
        let mut m = vec![STX, API];
        m.extend((body.len() as u32).to_le_bytes());
        m.extend(id.to_le_bytes());
        m.push(command);
        m.extend(body);
        self.stream.write_all(&m).map_err(|e| self.lost(e))?;
        let until = Instant::now() + self.timeout;
        let mut answers = Vec::new();
        loop {
            let m = self.receive(until)?.ok_or_else(|| format!("VICE at {} doesn't answer", self.addr))?;
            if m.id == id {
                if m.error != 0 {
                    return Ok(Err(m.error));
                }
                let last = m.kind == answer;
                answers.push(m);
                if last {
                    return Ok(Ok(answers));
                }
            } else if m.id == EVENT {
                self.events.push_back(m);
            }
        }
    }

    fn command(&mut self, command: u8, body: &[u8]) -> R<Vec<u8>> {
        let answers = self.ask(command, command, body)?.map_err(|e| format!("VICE refused the command ${command:02X} (error ${e:02X})"))?;
        Ok(answers.into_iter().next_back().map(|m| m.body).unwrap_or_default())
    }

    /// Reads from `first` to `last`, both included. Nothing happens to the chips by it.
    pub fn read(&mut self, bank: Bank, first: u16, last: u16) -> R<Vec<u8>> {
        let body = [&[0], &first.to_le_bytes()[..], &last.to_le_bytes(), &[0, bank as u8, 0]].concat();
        let r = self.command(cmd::MEM_GET, &body)?;
        let want = last as usize + 1 - first as usize;
        // The length has 16 bits: 0 for all 64 KB.
        r.get(2..).filter(|d| d.len() == want).map(<[u8]>::to_vec).ok_or_else(|| "VICE sent less memory than it should".into())
    }

    /// Reads drive 8's memory from `first` to `last`, both included, as its processor sees it.
    pub fn drive_read(&mut self, first: u16, last: u16) -> R<Vec<u8>> {
        let body = [&[0], &first.to_le_bytes()[..], &last.to_le_bytes(), &[1, 0, 0]].concat();
        let r = self.command(cmd::MEM_GET, &body)?;
        let want = last as usize + 1 - first as usize;
        r.get(2..).filter(|d| d.len() == want).map(<[u8]>::to_vec).ok_or_else(|| "VICE sent less of the drive's memory than it should".into())
    }

    pub fn write(&mut self, bank: Bank, first: u16, data: &[u8]) -> R<()> {
        if data.is_empty() {
            return Ok(());
        }
        let last = u16::try_from(first as usize + data.len() - 1).map_err(|_| "this doesn't fit into the C64's memory")?;
        let body = [&[0], &first.to_le_bytes()[..], &last.to_le_bytes(), &[0, bank as u8, 0], data].concat();
        self.command(cmd::MEM_SET, &body).map(|_| ())
    }

    /// Lets the C64 run on.
    pub fn resume(&mut self) -> R<()> {
        self.go(cmd::EXIT, &[])
    }

    /// For the commands after which the C64 runs: what was reported before is of no interest
    /// any more.
    fn go(&mut self, command: u8, body: &[u8]) -> R<()> {
        self.events.clear();
        self.command(command, body).map(|_| ())
    }

    /// Stops the C64.
    pub fn halt(&mut self) -> R<()> {
        self.command(cmd::PING, &[]).map(|_| ())
    }

    /// Runs `n` instructions. `over`: a called function counts as one.
    pub fn step(&mut self, n: u16, over: bool) -> R<()> {
        let n = n.to_le_bytes();
        self.go(cmd::ADVANCE, &[over as u8, n[0], n[1]])
    }

    /// Runs until the function the C64 is in returns.
    pub fn run_to_return(&mut self) -> R<()> {
        self.go(cmd::UNTIL_RETURN, &[])
    }

    /// Waits up to `time` for the C64 to stop after [`resume`](Monitor::resume) and the like.
    /// `Some(number)` with the stop that was the reason, if it was one.
    pub fn stopped(&mut self, time: Duration) -> R<Option<Option<u32>>> {
        let until = Instant::now() + time;
        loop {
            let m = match self.events.iter().position(|m| matches!(m.kind, cmd::STOPPED | cmd::JAM)) {
                Some(_) => {
                    let hit = self.events.iter().find(|m| m.kind == cmd::CHECKPOINT_INFO && m.body.get(4) == Some(&1)).and_then(|m| number(&m.body));
                    self.events.clear();
                    return Ok(Some(hit));
                }
                None => self.receive(until)?,
            };
            match m {
                Some(m) if m.id == EVENT => self.events.push_back(m),
                Some(_) => {}
                None => return Ok(None),
            }
        }
    }

    /// A register by VICE's name: PC, A, X, Y, SP, FL (the flags), LIN (the raster line).
    pub fn register(&mut self, name: &str) -> R<u16> {
        self.register_in(0, name)
    }

    /// A register of drive 8's processor: PC, A, X, Y, SP, FL.
    pub fn drive_register(&mut self, name: &str) -> R<u16> {
        self.register_in(1, name)
    }

    /// `space`: VICE's memory space, 0 the C64, 1 drive 8.
    fn register_in(&mut self, space: u8, name: &str) -> R<u16> {
        // Each entry has its length first.
        fn entries(b: &[u8]) -> Vec<&[u8]> {
            let (mut v, mut rest) = (Vec::new(), b.get(2..).unwrap_or(&[]));
            while let Some((n, r)) = rest.split_first() {
                let Some((e, r)) = r.split_at_checked(*n as usize) else { break };
                v.push(e);
                rest = r;
            }
            v
        }
        if !self.registers.iter().any(|(s, ..)| *s == space) {
            let b = self.command(cmd::REGISTERS_AVAILABLE, &[space])?;
            // number, size in bits, length of the name, the name
            let found: Vec<_> = entries(&b).iter().filter_map(|e| Some((space, String::from_utf8_lossy(e.get(3..)?).into_owned(), e[0]))).collect();
            self.registers.extend(found);
        }
        let id = self.registers.iter().find(|(s, n, _)| *s == space && n == name).map(|(.., i)| *i).ok_or_else(|| format!("VICE has no register {name}"))?;
        let b = self.command(cmd::REGISTERS_GET, &[space])?;
        entries(&b).iter().find(|e| e.first() == Some(&id)).and_then(|e| Some(u16::from_le_bytes([*e.get(1)?, *e.get(2)?]))).ok_or_else(|| format!("VICE didn't tell the register {name}"))
    }

    /// Switches the C64 off and on again. It runs then.
    pub fn power_cycle(&mut self) -> R<()> {
        self.command(cmd::RESET, &[1]).map(|_| ())
    }

    /// Stops the C64 when something between `address` and `last` (included) is executed or
    /// written to. Gives the stop's number.
    pub fn stop_at(&mut self, address: u16, last: u16, when: When) -> R<u32> {
        let (a, b) = (address.to_le_bytes(), last.to_le_bytes());
        // first, last, stop, switched on, for what, not only once
        let body = [a[0], a[1], b[0], b[1], 1, 1, when as u8, 0];
        let answers = self.ask(cmd::CHECKPOINT_SET, cmd::CHECKPOINT_INFO, &body)?.map_err(|e| format!("VICE can't stop at ${address:04X} (error ${e:02X})"))?;
        answers.last().and_then(|m| number(&m.body)).ok_or_else(|| "VICE gave the stop no number".into())
    }

    pub fn clear_stop(&mut self, number: u32) -> R<()> {
        self.command(cmd::CHECKPOINT_DELETE, &number.to_le_bytes()).map(|_| ())
    }

    /// Takes all stops away, also those of somebody who was connected before.
    pub fn clear_stops(&mut self) -> R<()> {
        let list = self.ask(cmd::CHECKPOINT_LIST, cmd::CHECKPOINT_LIST, &[])?.map_err(|e| format!("VICE can't list its stops (error ${e:02X})"))?;
        for m in list.iter().filter(|m| m.kind == cmd::CHECKPOINT_INFO) {
            if let Some(n) = number(&m.body) {
                self.clear_stop(n)?;
            }
        }
        Ok(())
    }

    /// Closes the switches of the stick in port 1 or 2: bits 0 to 4 are up, down, left, right,
    /// fire. VICE moves no real or normal joystick this way: "I/O simulation" must be plugged
    /// into the port (`-controlport2device 37`). That one begins with all switches closed.
    pub fn joystick(&mut self, port: u8, switches: u8) -> R<()> {
        self.command(cmd::JOYPORT_SET, &[port - 1, 0, !switches, 0]).map(|_| ())
    }

    /// Changes one of VICE's settings that are numbers, as `-<name> <value>` on its command
    /// line would; for example `JoyPort2Device`.
    pub fn set_resource(&mut self, name: &str, value: u32) -> R<()> {
        // A number, its name, its value in 4 bytes.
        let body = [&[1, name.len() as u8], name.as_bytes(), &[4], &value.to_le_bytes()].concat();
        self.command(cmd::RESOURCE_SET, &body).map(|_| ())
    }

    /// What the C64 shows at the moment.
    pub fn display(&mut self) -> R<Display> {
        // From the VIC (no matter here: a C128's 80 columns), one byte for each dot.
        let r = self.command(cmd::DISPLAY_GET, &[1, 0])?;
        let short = || "VICE sent a picture that is too short".to_string();
        let u16_at = |i: usize| r.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or_else(short);
        let info = number(&r).ok_or_else(short)? as usize;
        let (width, height, x, y) = (u16_at(4)?, u16_at(6)?, u16_at(8)?, u16_at(10)?);
        let mut dots = r.get(4 + info + 4..).ok_or_else(short)?.to_vec();
        // VICE 3.10 and older leave the last 4 dots out (vice-port/patches/0006): border.
        if (width * height).checked_sub(dots.len()).is_some_and(|n| n <= 4) {
            dots.resize(width * height, dots.last().copied().unwrap_or(0));
        }
        if dots.len() != width * height || x + 320 > width || y + 200 > height {
            return Err(format!("VICE sent a picture that doesn't fit: {} bytes for {width} x {height} dots, the inner part at {x}, {y}", dots.len()));
        }
        Ok(Display { width, height, x, y, dots })
    }

    /// The colours of the dots of [`display`](Monitor::display): red, green, blue.
    pub fn palette(&mut self) -> R<Vec<[u8; 3]>> {
        let r = self.command(cmd::PALETTE_GET, &[1])?;
        let n = r.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).unwrap_or(0);
        // Each: its size (3), red, green, blue.
        r.get(2..2 + 4 * n).map(|e| e.chunks(4).map(|c| [c[1], c[2], c[3]]).collect()).ok_or_else(|| "VICE sent a palette that is too short".into())
    }

    /// Switches drive `unit` (8 to 11) on as a 1541 and puts a disk into it.
    pub fn insert_disk(&mut self, unit: u8, image: &[u8]) -> R<()> {
        self.set_resource(&format!("Drive{unit}Type"), 1541)?;
        match self.ask(cmd::ATTACH_IMAGE, cmd::ATTACH_IMAGE, &[&[unit], image].concat())? {
            Ok(_) => Ok(()),
            Err(UNKNOWN_COMMAND) => Err(format!("the VICE at {} can't receive disks for drive {unit}; VICEBOOT can, from the version after v0.1.0 on", self.addr)),
            Err(e) => Err(format!("the VICE at {} could not put the disk into drive {unit} (error ${e:02X})", self.addr)),
        }
    }

    /// Puts a disk into drive 8, and loads and starts its first program. The C64 runs then.
    pub fn start_disk(&mut self, image: &[u8]) -> R<()> {
        let body = [&[1, 0, 0], image].concat();
        match self.ask(cmd::AUTOSTART_IMAGE, cmd::AUTOSTART_IMAGE, &body)? {
            Ok(_) => Ok(()),
            Err(UNKNOWN_COMMAND) => Err(format!("the VICE at {} can't receive disks; VICEBOOT can, from the version after v0.1.0 on. Programs without files work: --prg", self.addr)),
            Err(e) => Err(format!("the VICE at {} could not start the disk (error ${e:02X})", self.addr)),
        }
    }
}

fn number(b: &[u8]) -> Option<u32> {
    b.get(..4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(with_port("192.168.1.20"), "192.168.1.20:6502");
        assert_eq!(with_port("c64.local:6510"), "c64.local:6510");
    }

    #[test]
    fn messages_in_pieces() {
        let whole = [2, 2, 3, 0, 0, 0, 0x81, 0, 7, 0, 0, 0, b'a', b'b', b'c', 2];
        for n in 0..15 {
            assert!(parse(&whole[..n]).unwrap().is_none(), "{n}");
        }
        let (m, n) = parse(&whole).unwrap().unwrap();
        assert_eq!((m.kind, m.error, m.id, &m.body[..], n), (0x81, 0, 7, &b"abc"[..], 15));
        assert!(parse(b"HTTP/1.1").unwrap_err().contains("isn't from VICE"));
    }
}
