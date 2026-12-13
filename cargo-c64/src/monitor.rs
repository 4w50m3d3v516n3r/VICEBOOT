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
    pub const JOYPORT_SET: u8 = 0xA2;
    pub const EXIT: u8 = 0xAA;
    pub const RESET: u8 = 0xCC;
    /// VICEBOOT's addition (`vice-port/patches/0004-binmon-autostart-image.patch`).
    pub const AUTOSTART_IMAGE: u8 = 0xDE;
}

/// Which memory: at many addresses the C64 has several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    /// What the processor sees at the moment.
    Cpu = 0,
    /// The RAM, also where a ROM or the chips are in front of it.
    Ram = 1,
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
                    return Ok(Monitor { stream, addr, timeout, next_id: 1, received: Vec::new(), events: VecDeque::new() });
                }
                Err(e) => why = e.to_string(),
            }
        }
        Err(format!("cannot reach VICE at {addr} ({why}). Is the machine on, is the address right (VICEBOOT shows it in the menu under Network), and is \"Binary monitor\" switched on there?"))
    }

    fn lost(&self, e: impl std::fmt::Display) -> String {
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
        self.command(cmd::EXIT, &[]).map(|_| ())
    }

    /// Switches the C64 off and on again. It runs then.
    pub fn power_cycle(&mut self) -> R<()> {
        self.command(cmd::RESET, &[1]).map(|_| ())
    }

    /// Stops the C64 when it comes to `address`. Gives the stop's number.
    pub fn stop_at(&mut self, address: u16) -> R<u32> {
        let a = address.to_le_bytes();
        // first, last, stop, switched on, for instructions (4), not only once
        let body = [a[0], a[1], a[0], a[1], 1, 1, 4, 0];
        let answers = self.ask(cmd::CHECKPOINT_SET, cmd::CHECKPOINT_INFO, &body)?.map_err(|e| format!("VICE can't stop at ${address:04X} (error ${e:02X})"))?;
        answers.last().and_then(|m| number(&m.body)).ok_or_else(|| "VICE gave the stop no number".into())
    }

    /// Takes all stops away, also those of somebody who was connected before.
    pub fn clear_stops(&mut self) -> R<()> {
        let list = self.ask(cmd::CHECKPOINT_LIST, cmd::CHECKPOINT_LIST, &[])?.map_err(|e| format!("VICE can't list its stops (error ${e:02X})"))?;
        for m in list.iter().filter(|m| m.kind == cmd::CHECKPOINT_INFO) {
            if let Some(n) = number(&m.body) {
                self.command(cmd::CHECKPOINT_DELETE, &n.to_le_bytes())?;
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
