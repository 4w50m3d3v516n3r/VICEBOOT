//! Simulated adapters with a simulated drive, for tests without hardware.
//!
//! [`Bus`] is a serial bus at the level of the KERNAL with [`Drive`]s on it: a
//! 1541 as far as its commands go (files, directory, command channel, drive
//! memory), with no disk format behind them. Only the block commands (`#`
//! channels, `U1`, `U2`, `B-P`) work on a disk with a format: a D64 in
//! [`Drive::image`]. [`XumDevice`] and [`XuDevice`] are
//! the USB side of the two adapters, written from their firmware's sources;
//! they implement [`Usb`](crate::Usb), so the real host code talks to them.

pub mod testdisk;
mod xu;
mod xum;
pub use xu::XuDevice;
pub use xum::XumDevice;

#[cfg(test)]
pub mod script;

use crate::atn;
use crate::blocks;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// The drive holds the bus and will not move until it is reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stuck;

/// A file on the simulated disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// In PETSCII, at most 16 characters.
    pub name: Vec<u8>,
    /// `b'P'` for PRG, `b'S'` for SEQ, `b'U'` for USR.
    pub kind: u8,
    pub data: Vec<u8>,
}

enum Chan {
    Closed,
    Read { data: Vec<u8>, at: usize },
    Write { name: Vec<u8>, kind: u8, data: Vec<u8> },
    /// A direct-access channel (`#`): a buffer and its pointer.
    Buffer { data: Box<[u8; 256]>, at: u8 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    /// After OPEN: the bytes are the file name.
    Name(u8),
    /// Listening on a channel.
    Data(u8),
    /// Talking on a channel.
    Talk(u8),
}

/// A simulated 1541.
pub struct Drive {
    pub number: u8,
    /// Switched on?
    pub powered: bool,
    /// Answers under ATN, then never takes or gives a byte (as a drive that is
    /// busy for longer than anyone waits). A reset ends it.
    pub stuck: bool,
    pub disk_name: Vec<u8>,
    pub files: Vec<File>,
    /// The drive's memory, as far as `M-W` wrote it.
    pub memory: BTreeMap<u16, u8>,
    /// The disk for the block commands, as a D64 (683 blocks). None: no disk in the
    /// drive, every block gives `21,READ ERROR`.
    pub image: Option<Vec<u8>>,
    /// Blocks that can't be read, by track and sector, with the error they give (20
    /// to 29). Writing cures them, except 20, 21 and 27 (no header, no sync, a wrong
    /// header checksum: the drive can't find the block to write it).
    pub bad: BTreeMap<(u8, u8), u8>,
    /// The notch of the disk is covered: `U2` gives `26,WRITE PROTECT ON`.
    pub write_protect: bool,
    /// How long a block command keeps the drive at work (motor, seek, the block), in
    /// milliseconds. It answers nothing under ATN until then; an adapter waits.
    pub job_ms: u32,
    busy_ms: u32,
    /// Blocks read with `U1` and written with `U2`, in order.
    pub block_reads: Vec<(u8, u8)>,
    pub block_writes: Vec<(u8, u8)>,
    status: Vec<u8>,
    status_at: usize,
    chans: [Chan; 15],
    mode: Mode,
    text: Vec<u8>,
}

const POWER_ON: &[u8] = b"73,CBM DOS V2.6 1541,00,00\r";
const OK: &[u8] = b"00, OK,00,00\r";
/// Blocks on an empty 1541 disk.
const BLOCKS: usize = 664;

fn blocks(len: usize) -> usize {
    len.div_ceil(254).max(1)
}

/// `*` and `?` as the 1541 matches them.
fn matches(pattern: &[u8], name: &[u8]) -> bool {
    for (i, &p) in pattern.iter().enumerate() {
        match p {
            b'*' => return true,
            b'?' if i < name.len() => {}
            _ if name.get(i) == Some(&p) => {}
            _ => return false,
        }
    }
    pattern.len() == name.len()
}

impl Drive {
    pub fn new(number: u8) -> Self {
        Drive {
            number,
            powered: true,
            stuck: false,
            disk_name: b"VICEBOOT".to_vec(),
            files: Vec::new(),
            memory: BTreeMap::new(),
            image: None,
            bad: BTreeMap::new(),
            write_protect: false,
            job_ms: 0,
            busy_ms: 0,
            block_reads: Vec::new(),
            block_writes: Vec::new(),
            status: POWER_ON.to_vec(),
            status_at: 0,
            chans: [const { Chan::Closed }; 15],
            mode: Mode::Idle,
            text: Vec::new(),
        }
    }

    /// Puts a file on the disk.
    pub fn add(&mut self, name: &[u8], kind: u8, data: &[u8]) {
        self.files.retain(|f| f.name != name);
        self.files.push(File { name: name.to_vec(), kind, data: data.to_vec() });
    }

    pub fn file(&self, name: &[u8]) -> Option<&File> {
        self.files.iter().find(|f| f.name == name)
    }

    fn reset(&mut self) {
        self.stuck = false;
        self.chans = [const { Chan::Closed }; 15];
        self.mode = Mode::Idle;
        self.text.clear();
        self.set_status(POWER_ON);
    }

    fn set_status(&mut self, s: &[u8]) {
        self.status = s.to_vec();
        self.status_at = 0;
    }

    fn status_fmt(&mut self, code: u8, text: &[u8], track: u8) {
        let mut s = Vec::new();
        s.extend_from_slice(&[b'0' + code / 10, b'0' + code % 10, b',']);
        s.extend_from_slice(text);
        s.extend_from_slice(&[b',', b'0' + track / 10, b'0' + track % 10, b',', b'0', b'0', b'\r']);
        self.status = s;
        self.status_at = 0;
    }

    /// A message with track and sector: `21,READ ERROR,18,03`.
    fn status_ts(&mut self, code: u8, text: &[u8], track: u8, sector: u8) {
        self.status_fmt(code, text, track);
        let n = self.status.len();
        self.status[n - 3..n - 1].copy_from_slice(&[b'0' + sector / 10, b'0' + sector % 10]);
    }

    /// The numbers of a block command: after the colon, or after the command's
    /// name, separated by spaces, commas or the cursor-right code 29 (`blkpar`).
    fn numbers(c: &[u8], name_len: usize) -> Vec<u8> {
        let start = c.iter().position(|&x| x == b':').map(|i| i + 1).unwrap_or(name_len);
        c[start..]
            .split(|&x| x == b' ' || x == b',' || x == 29)
            .filter(|p| !p.is_empty())
            .map(|p| p.iter().fold(0u8, |n, d| n.wrapping_mul(10).wrapping_add(d.wrapping_sub(b'0'))))
            .collect()
    }

    /// `U1` (read) or `U2` (write) with channel, drive, track and sector.
    fn block(&mut self, write: bool, c: &[u8]) {
        let n = Self::numbers(c, 2);
        let (Some(&sa), Some(&t), Some(&s)) = (n.first(), n.get(2), n.get(3)) else {
            return self.status_fmt(30, b"SYNTAX ERROR", 0);
        };
        if !matches!(self.chans.get(sa as usize), Some(Chan::Buffer { .. })) {
            return self.status_fmt(70, b"NO CHANNEL", 0);
        }
        let Some(i) = blocks::index(t, s) else {
            return self.status_ts(66, b"ILLEGAL TRACK OR SECTOR", t, s);
        };
        if write {
            self.block_writes.push((t, s));
        } else {
            self.block_reads.push((t, s));
        }
        self.busy_ms = self.job_ms;
        let bad = self.bad.get(&(t, s)).copied();
        let error: Option<(u8, &[u8])> = match (&mut self.image, &mut self.chans[sa as usize]) {
            (None, _) => Some((21, b"READ ERROR")),
            (_, _) if write && self.write_protect => Some((26, b"WRITE PROTECT ON")),
            (Some(image), Chan::Buffer { data, at }) => {
                let block = &mut image[i * 256..][..256];
                match bad {
                    Some(e @ (20 | 21 | 27)) if write => Some((e, b"READ ERROR")),
                    _ if write => {
                        block.copy_from_slice(&data[..]);
                        self.bad.remove(&(t, s));
                        None
                    }
                    Some(e) => Some((e, b"READ ERROR")),
                    None => {
                        data.copy_from_slice(block);
                        *at = 0;
                        None
                    }
                }
            }
            _ => unreachable!(),
        };
        if let Some((code, text)) = error {
            self.status_ts(code, text, t, s);
        }
    }

    /// The directory as the BASIC program that `LOAD"$",8` gets.
    fn directory(&self) -> Vec<u8> {
        let mut d = alloc::vec![0x01, 0x04];
        let mut line = |number: usize, text: &[u8]| {
            d.extend_from_slice(&[0x01, 0x01, number as u8, (number >> 8) as u8]);
            d.extend_from_slice(text);
            d.push(0);
        };
        let mut head = alloc::vec![0x12, b'"'];
        head.extend_from_slice(&self.disk_name);
        head.resize(2 + 16, b' ');
        head.extend_from_slice(b"\" VB 2A");
        line(0, &head);
        let mut used = 0;
        for f in &self.files {
            let n = blocks(f.data.len());
            used += n;
            let mut t = Vec::new();
            t.resize(if n < 10 { 3 } else if n < 100 { 2 } else { 1 }, b' ');
            t.push(b'"');
            t.extend_from_slice(&f.name);
            t.push(b'"');
            t.resize(t.len() + 17 - f.name.len(), b' ');
            t.extend_from_slice(match f.kind {
                b'S' => b"SEQ",
                b'U' => b"USR",
                _ => b"PRG",
            });
            line(n, &t);
        }
        line(BLOCKS.saturating_sub(used), b"BLOCKS FREE.");
        d.extend_from_slice(&[0, 0]);
        d
    }

    /// OPEN with the name collected.
    fn open(&mut self, sa: u8) {
        let text = core::mem::take(&mut self.text);
        if sa == 15 {
            self.text = text;
            return self.command();
        }
        self.set_status(OK);
        if text.first() == Some(&b'#') {
            self.chans[sa as usize] = Chan::Buffer { data: Box::new([0; 256]), at: 0 };
            return;
        }
        if text.first() == Some(&b'$') {
            self.chans[sa as usize] = Chan::Read { data: self.directory(), at: 0 };
            return;
        }
        let replace = text.first() == Some(&b'@');
        let rest = match text.iter().position(|&c| c == b':') {
            Some(i) => &text[i + 1..],
            None => &text[replace as usize..],
        };
        let mut parts = rest.split(|&c| c == b',');
        let name = parts.next().unwrap_or(&[]).to_vec();
        let kind = parts.next().and_then(|p| p.first().copied());
        let write = match parts.next().and_then(|p| p.first().copied()) {
            Some(b'W') => true,
            Some(_) => false,
            None => sa == 1,
        };
        if name.is_empty() || name.len() > 16 {
            return self.status_fmt(if name.is_empty() { 34 } else { 33 }, b"SYNTAX ERROR", 0);
        }
        if write {
            if !replace && self.file(&name).is_some() {
                return self.status_fmt(63, b"FILE EXISTS", 0);
            }
            self.chans[sa as usize] = Chan::Write { name, kind: kind.unwrap_or(if sa < 2 { b'P' } else { b'S' }), data: Vec::new() };
        } else {
            match self.files.iter().find(|f| matches(&name, &f.name) && kind.is_none_or(|k| k == f.kind)) {
                Some(f) => self.chans[sa as usize] = Chan::Read { data: f.data.clone(), at: 0 },
                None => self.status_fmt(62, b"FILE NOT FOUND", 0),
            }
        }
    }

    fn close(&mut self, sa: u8) {
        if sa == 15 {
            self.chans = [const { Chan::Closed }; 15];
            return;
        }
        if let Chan::Write { name, kind, data } = core::mem::replace(&mut self.chans[sa as usize], Chan::Closed) {
            self.add(&name, kind, &data);
        }
    }

    /// A command on channel 15.
    fn command(&mut self) {
        let mut c = core::mem::take(&mut self.text);
        if c.is_empty() {
            return;
        }
        let binary = c.starts_with(b"M-");
        if !binary && c.last() == Some(&b'\r') {
            c.pop();
        }
        let after_colon = |c: &[u8]| c.iter().position(|&x| x == b':').map(|i| c[i + 1..].to_vec());
        self.set_status(OK);
        if c.starts_with(b"M-R") && c.len() >= 5 {
            let at = u16::from_le_bytes([c[3], c[4]]);
            let n = c.get(5).copied().unwrap_or(1).max(1) as u16;
            // $1C00, port B of VIA 2: bit 4 is the write-protect sense, 1 for a writable disk.
            let wp = if self.write_protect { 0x00 } else { 0x10 };
            self.status = (0..n).map(|i| at.wrapping_add(i)).map(|a| if a == 0x1c00 { wp } else { self.memory.get(&a).copied().unwrap_or(0) }).collect();
            // Then a RETURN with EOI, as at the end of every message on channel 15: `memrd`
            // leaves the channel's pointer at the end of the error buffer (`ge15`), and `geterc`
            // sends RETURN there and sets the message back to 00, OK (tst4.s).
            self.status.push(b'\r');
            self.status_at = 0;
        } else if c.starts_with(b"M-W") && c.len() >= 6 {
            let at = u16::from_le_bytes([c[3], c[4]]);
            for (i, &b) in c[6..].iter().take(c[5] as usize).enumerate() {
                self.memory.insert(at.wrapping_add(i as u16), b);
            }
        } else if c.starts_with(b"U1") || c.starts_with(b"UA") || c.starts_with(b"U2") || c.starts_with(b"UB") {
            self.block(c[1] == b'2' || c[1] == b'B', &c);
        } else if c.starts_with(b"B-P") {
            let n = Self::numbers(&c, 3);
            match (n.first().and_then(|&sa| self.chans.get_mut(sa as usize)), n.get(1)) {
                (Some(Chan::Buffer { at, .. }), Some(&p)) => *at = p,
                _ => self.status_fmt(70, b"NO CHANNEL", 0),
            }
        } else if c.starts_with(b"UI") || c.starts_with(b"UJ") {
            self.reset();
        } else if c[0] == b'I' {
        } else if c[0] == b'S' {
            let Some(pattern) = after_colon(&c) else { return self.status_fmt(34, b"SYNTAX ERROR", 0) };
            let before = self.files.len();
            self.files.retain(|f| !matches(&pattern, &f.name));
            self.status_fmt(1, b"FILES SCRATCHED", (before - self.files.len()) as u8);
        } else if c[0] == b'N' {
            let Some(name) = after_colon(&c) else { return self.status_fmt(34, b"SYNTAX ERROR", 0) };
            self.disk_name = name.split(|&x| x == b',').next().unwrap_or(&[]).to_vec();
            self.disk_name.truncate(16);
            self.files.clear();
        } else if c[0] == b'R' {
            let names = after_colon(&c).unwrap_or_default();
            let mut names = names.split(|&x| x == b'=');
            let (Some(new), Some(old)) = (names.next(), names.next()) else { return self.status_fmt(34, b"SYNTAX ERROR", 0) };
            if self.file(new).is_some() {
                return self.status_fmt(63, b"FILE EXISTS", 0);
            }
            match self.files.iter_mut().find(|f| f.name == old) {
                Some(f) => f.name = new.to_vec(),
                None => self.status_fmt(62, b"FILE NOT FOUND", 0),
            }
        } else {
            self.status_fmt(31, b"SYNTAX ERROR", 0);
        }
    }

    fn unlisten(&mut self) {
        match self.mode {
            Mode::Name(sa) => self.open(sa),
            Mode::Data(15) => self.command(),
            _ => {}
        }
        self.mode = Mode::Idle;
    }

    /// One byte from the computer. False: not taken.
    fn take(&mut self, b: u8) -> bool {
        match self.mode {
            Mode::Name(_) | Mode::Data(15) => self.text.push(b),
            Mode::Data(sa) => match &mut self.chans[sa as usize] {
                Chan::Write { data, .. } => data.push(b),
                Chan::Buffer { data, at } => {
                    data[*at as usize] = b;
                    *at = at.wrapping_add(1);
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// One byte for the computer, and whether it is the last.
    fn give(&mut self) -> Option<(u8, bool)> {
        match self.mode {
            Mode::Talk(15) => {
                let b = self.status[self.status_at];
                self.status_at += 1;
                let last = self.status_at == self.status.len();
                if last {
                    self.set_status(OK);
                }
                Some((b, last))
            }
            Mode::Talk(sa) => match &mut self.chans[sa as usize] {
                Chan::Read { data, at } if *at < data.len() => {
                    *at += 1;
                    Some((data[*at - 1], *at == data.len()))
                }
                // After U1 the last byte is at 255 (`ublkrd` sets `lstchr` to $FF).
                Chan::Buffer { data, at } => {
                    let b = data[*at as usize];
                    let last = *at == 255;
                    *at = at.wrapping_add(1);
                    Some((b, last))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// A serial bus with drives, seen from the computer's end.
#[derive(Default)]
pub struct Bus {
    pub drives: Vec<Drive>,
    /// The drive addressed last, for the secondary address that follows.
    addressed: Option<usize>,
    /// How often the RESET line was pulled.
    pub resets: u32,
    /// The last ATN bytes made a drive talker that isn't there: every drive that is on
    /// acknowledged them all the same (docs/c64-notes.md, "Is a drive there?"), and the
    /// turnaround then waits for a CLK nobody pulls.
    pub nobody_talks: bool,
}

impl Bus {
    /// A bus with one drive, number 8.
    pub fn with_drive() -> Self {
        Bus { drives: alloc::vec![Drive::new(8)], addressed: None, resets: 0, nobody_talks: false }
    }

    pub fn drive(&mut self, number: u8) -> &mut Drive {
        self.drives.iter_mut().find(|d| d.number == number).expect("no such drive")
    }

    fn present(&self) -> bool {
        self.drives.iter().any(|d| d.powered)
    }

    /// How long the drives are still at a job, in milliseconds; asked once, by the adapter
    /// that then waits for them.
    pub fn take_busy_ms(&mut self) -> u32 {
        self.drives.iter_mut().map(|d| core::mem::take(&mut d.busy_ms)).max().unwrap_or(0)
    }

    fn check(&self) -> Result<(), Stuck> {
        if self.drives.iter().any(|d| d.powered && d.stuck) { Err(Stuck) } else { Ok(()) }
    }

    /// Pulls RESET.
    pub fn reset(&mut self) {
        self.resets += 1;
        self.addressed = None;
        for d in &mut self.drives {
            d.reset();
        }
    }

    /// Bytes under ATN. Returns how many were acknowledged: every drive that is
    /// switched on acknowledges an address, only the addressed one what follows.
    pub fn atn(&mut self, bytes: &[u8]) -> Result<usize, Stuck> {
        self.nobody_talks = false;
        for (i, &b) in bytes.iter().enumerate() {
            if !self.present() {
                return Ok(i);
            }
            match b {
                atn::UNLISTEN => {
                    self.drives.iter_mut().filter(|d| d.powered).for_each(|d| d.unlisten());
                    self.addressed = None;
                }
                atn::UNTALK => {
                    self.drives.iter_mut().filter(|d| d.powered).for_each(|d| d.mode = Mode::Idle);
                    self.addressed = None;
                }
                0x20..=0x5e => {
                    self.addressed = self.drives.iter().position(|d| d.powered && d.number == b & 0x1f);
                }
                _ => {
                    let talk = bytes[..i].iter().rev().find(|&&a| (0x20..0x60).contains(&a)).is_some_and(|&a| a & 0x40 != 0);
                    // Every drive that is on acknowledges what comes under ATN, for whichever
                    // number it is: a LISTEN to a missing drive looks fine until data comes.
                    let Some(d) = self.addressed else {
                        self.nobody_talks |= talk && b & 0xf0 == atn::DATA;
                        continue;
                    };
                    let d = &mut self.drives[d];
                    let sa = b & 0x0f;
                    d.mode = match b & 0xf0 {
                        atn::OPEN => {
                            d.text.clear();
                            Mode::Name(sa)
                        }
                        atn::CLOSE => {
                            d.close(sa);
                            Mode::Idle
                        }
                        _ if talk => Mode::Talk(sa),
                        _ => {
                            if sa == 15 {
                                d.text.clear();
                            }
                            Mode::Data(sa)
                        }
                    };
                }
            }
        }
        self.check()?;
        Ok(bytes.len())
    }

    /// Bytes to the listener. Returns how many it took.
    pub fn write(&mut self, data: &[u8]) -> Result<usize, Stuck> {
        self.check()?;
        let Some(d) = self.addressed else { return Ok(0) };
        let d = &mut self.drives[d];
        Ok(data.iter().take_while(|&&b| d.take(b)).count())
    }

    /// Up to `n` bytes from the talker, and whether the last came with EOI.
    pub fn read(&mut self, n: usize) -> Result<(Vec<u8>, bool), Stuck> {
        self.check()?;
        let mut out = Vec::new();
        let Some(d) = self.addressed else { return Ok((out, false)) };
        let d = &mut self.drives[d];
        while out.len() < n {
            match d.give() {
                Some((b, last)) => {
                    out.push(b);
                    if last {
                        return Ok((out, true));
                    }
                }
                None => break,
            }
        }
        Ok((out, false))
    }
}

/// The tests that both adapters must pass: the host code of each against its
/// simulated device and one simulated drive.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::xu1541::Xu1541;
    use crate::xum1541::Xum1541;
    use crate::{Bridge, Error, Usb};

    /// What the KERNAL does for `LOAD`: the whole file, read `step` bytes at a
    /// time (VICE reads byte by byte).
    fn load(b: &mut dyn Bridge, device: u8, name: &[u8], step: usize) -> Result<Vec<u8>, Error> {
        b.open(device, 0)?;
        assert_eq!(b.write(name)?, name.len());
        b.unlisten()?;
        b.talk(device, 0)?;
        let mut out = Vec::new();
        let r = loop {
            let mut buf = alloc::vec![0u8; step];
            let n = b.read(&mut buf)?;
            out.extend_from_slice(&buf[..n]);
            if out.is_empty() {
                break Err(Error::NoDevice); // nothing at all: the KERNAL's "?FILE NOT FOUND" (ST $42)
            }
            if b.eoi()? {
                break Ok(out);
            }
            if n < step {
                break Err(Error::NoDevice); // the KERNAL's "?FILE NOT FOUND"
            }
        };
        b.untalk()?;
        b.close(device, 0)?;
        b.unlisten()?;
        r
    }

    fn save(b: &mut dyn Bridge, device: u8, name: &[u8], data: &[u8], step: usize) -> Result<(), Error> {
        b.open(device, 1)?;
        b.write(name)?;
        b.unlisten()?;
        b.listen(device, 1)?;
        for chunk in data.chunks(step) {
            assert_eq!(b.write(chunk)?, chunk.len());
        }
        b.unlisten()?;
        b.close(device, 1)?;
        b.unlisten()
    }

    fn command(b: &mut dyn Bridge, device: u8, text: &[u8]) -> Result<(), Error> {
        b.listen(device, 15)?;
        assert_eq!(b.write(text)?, text.len());
        b.unlisten()
    }

    fn status(b: &mut dyn Bridge, device: u8) -> Result<Vec<u8>, Error> {
        b.talk(device, 15)?;
        let mut out = Vec::new();
        loop {
            let mut c = [0u8];
            if b.read(&mut c)? == 0 {
                break;
            }
            out.push(c[0]);
            if b.eoi()? {
                break;
            }
        }
        b.untalk()?;
        Ok(out)
    }

    fn bus() -> Bus {
        let mut bus = Bus::with_drive();
        let mut program = alloc::vec![0x01, 0x08];
        program.extend((0..1000u32).map(|i| (i * 7) as u8));
        bus.drive(8).add(b"TEST", b'P', &program);
        bus.drive(8).add(b"NOTES", b'S', b"HELLO");
        bus.drive(8).image = Some(pattern());
        bus
    }

    /// A D64 in which every block differs from every other.
    fn pattern() -> Vec<u8> {
        (0..blocks::D64_SIZE as usize).map(|i| ((i / 256) as u8).wrapping_mul(31) ^ (i as u8) ^ ((i >> 16) as u8)).collect()
    }

    fn block_of(image: &[u8], t: u8, s: u8) -> [u8; 256] {
        image[blocks::index(t, s).unwrap() * 256..][..256].try_into().unwrap()
    }

    #[test]
    fn every_block_of_a_disk_reads_and_one_writes() {
        let buses = both(|b| {
            let (disk, s) = blocks::Blocks::open(b, 8).unwrap();
            assert!(s.ok(), "{s:?}");
            let image = pattern();
            let mut buf = [0u8; 256];
            for i in 0..blocks::BLOCKS {
                let (t, s) = blocks::place(i).unwrap();
                let st = disk.read(b, t, s, &mut buf).unwrap();
                assert!(st.ok(), "{t}/{s}: {st:?}");
                assert_eq!(buf, block_of(&image, t, s), "{t}/{s}");
            }
            let new = [0xa5u8; 256];
            assert!(disk.write(b, 17, 20, &new).unwrap().ok());
            assert!(disk.read(b, 17, 20, &mut buf).unwrap().ok());
            assert_eq!(buf, new);
            disk.close(b).unwrap();
        });
        for bus in buses {
            let d = &bus.drives[0];
            assert_eq!(d.block_reads.len(), blocks::BLOCKS + 1);
            assert_eq!(d.block_writes, [(17, 20)]);
            assert_eq!(block_of(d.image.as_ref().unwrap(), 17, 20), [0xa5; 256]);
            assert_eq!(block_of(d.image.as_ref().unwrap(), 17, 19), block_of(&pattern(), 17, 19));
        }
    }

    #[test]
    fn a_block_that_cannot_be_read_and_a_covered_notch() {
        let mut bus = bus();
        bus.drive(8).bad.insert((18, 5), 23);
        bus.drive(8).bad.insert((1, 0), 21);
        let mut x = Xum1541::open(XumDevice::new(bus)).ok().unwrap();
        let b: &mut dyn Bridge = &mut x;
        assert_eq!(blocks::write_protected(b, 8), Ok(false));
        let (disk, _) = blocks::Blocks::open(b, 8).unwrap();
        let mut buf = [7u8; 256];
        let s = disk.read(b, 18, 5, &mut buf).unwrap();
        assert_eq!((s.code, s.track, s.sector), (23, 18, 5));
        assert_eq!(s.text, b"23,READ ERROR,18,05");
        assert_eq!(buf, [0; 256]);
        // The channel still works for the next block.
        assert!(disk.read(b, 18, 6, &mut buf).unwrap().ok());
        assert_eq!(buf, block_of(&pattern(), 18, 6));
        assert_eq!(disk.read(b, 36, 0, &mut buf).unwrap().code, 66);
        assert_eq!(disk.read(b, 18, 19, &mut buf).unwrap().code, 66);
        // Writing cures error 23, not 21 (no sync: the drive can't find the block).
        assert!(disk.write(b, 18, 5, &[1; 256]).unwrap().ok());
        assert!(disk.read(b, 18, 5, &mut buf).unwrap().ok());
        assert_eq!(buf, [1; 256]);
        assert_eq!(disk.write(b, 1, 0, &[1; 256]).unwrap().code, 21);
        x.usb_mut().bus.drive(8).write_protect = true;
        let b: &mut dyn Bridge = &mut x;
        assert_eq!(blocks::write_protected(b, 8), Ok(true));
        assert_eq!(disk.write(b, 2, 0, &[2; 256]).unwrap().code, 26);
        disk.close(b).unwrap();
        let bus = x.into_usb().bus;
        assert_eq!(block_of(bus.drives[0].image.as_ref().unwrap(), 2, 0), block_of(&pattern(), 2, 0));
    }

    /// A talker that takes longer than the firmware's 1 s wait: the read comes back empty, and
    /// reads must wait on. And a drive that is at its job (motor, seek, the block) when the
    /// next command comes: the adapter waits for it, and is asked again after a pause.
    #[test]
    fn a_drive_that_is_slow_to_talk() {
        let mut slow = XuDevice::new(bus());
        slow.late_talker = 3;
        slow.bus.drive(8).job_ms = 700;
        let mut x = Xu1541::open(slow).ok().unwrap();
        let (disk, s) = blocks::Blocks::open(&mut x, 8).unwrap();
        assert!(s.ok(), "{s:?}");
        let image = pattern();
        let mut buf = [0u8; 256];
        for (t, s) in [(18, 0), (1, 0), (35, 16)] {
            assert!(disk.read(&mut x, t, s, &mut buf).unwrap().ok());
            let i = blocks::index(t, s).unwrap();
            assert_eq!(buf[..], image[i * 256..i * 256 + 256], "block {t}/{s}");
        }
        assert_eq!(load(&mut x, 8, b"TEST", 254).unwrap().len(), 1002);
        assert!(x.stats.early >= 3, "{:?}", x.stats);
        assert_eq!(x.usb_mut().disturbed, 0);
    }

    /// The rule of `xu1541.rs`: nothing is asked while data bytes move. Here a whole track is
    /// read from a drive that takes 300 ms for each block; the simulated adapter counts every
    /// request that reaches it while bytes are on the bus.
    #[test]
    fn nothing_is_asked_while_bytes_move() {
        let mut device = XuDevice::new(bus());
        device.bus.drive(8).job_ms = 300;
        let mut x = Xu1541::open(device).ok().unwrap();
        let (disk, _) = blocks::Blocks::open(&mut x, 8).unwrap();
        let image = pattern();
        let mut buf = [0u8; 256];
        let t0 = x.usb_mut().now_ms();
        for s in 0..19 {
            assert!(disk.read(&mut x, 18, s, &mut buf).unwrap().ok());
            assert_eq!(buf, block_of(&image, 18, s));
        }
        let ms = x.usb_mut().now_ms() - t0;
        assert!(disk.write(&mut x, 18, 7, &[3; 256]).unwrap().ok());
        disk.close(&mut x).unwrap();
        assert_eq!(x.pace(), (crate::xu1541::SEND_US, crate::xu1541::RECEIVE_US));
        let d = x.usb_mut();
        assert_eq!(d.disturbed, 0);
        // Each block's job made one command wait: asked too early there, which is harmless.
        assert!(d.asked_at_work >= 19, "{}", d.asked_at_work);
        // What a track costs: the directory's, for LOAD"$". About 1.3 s a block with this drive.
        assert!((19 * 1000..19 * 1500).contains(&ms), "{ms} ms for a track");
    }

    /// A drive that sends more slowly than assumed: the first read is asked for too early and
    /// loses its place (a real adapter then misses a bit). The time it took is the next one's
    /// silence, and after a new start of the channel all is well.
    #[test]
    fn a_drive_slower_than_assumed_costs_a_try_or_two() {
        let mut device = XuDevice::new(bus());
        device.talk_us = 4000;
        let mut x = Xu1541::open(device).ok().unwrap();
        // The drive's message after opening the channel is the first thing read: its last
        // byte was still on the bus when the question came.
        assert_eq!(blocks::Blocks::open(&mut x, 8).err(), Some(Error::Protocol));
        assert_eq!(x.usb_mut().disturbed, 1);
        let disk = blocks::Blocks { device: 8 };
        assert!(disk.recover(&mut x).unwrap().ok());
        // A block's 128 bytes need more than the message's 13 did.
        let mut buf = [0u8; 256];
        assert_eq!(disk.read(&mut x, 18, 0, &mut buf), Err(Error::Protocol));
        assert!(x.pace().1 > 4000, "{:?}", x.pace());
        assert!(disk.recover(&mut x).unwrap().ok());
        let before = x.usb_mut().disturbed;
        for s in 0..5 {
            assert!(disk.read(&mut x, 18, s, &mut buf).unwrap().ok());
            assert_eq!(buf, block_of(&pattern(), 18, s));
        }
        assert_eq!(x.usb_mut().disturbed, before);
    }

    /// The simulated adapter itself, as the real one was found to be.
    #[test]
    fn the_simulated_xu1541_minds_being_asked_at_work() {
        use crate::xu1541::{GET_RESULT, IO_READ_DONE, LISTEN, READ, REQUEST_READ, TALK};
        let mut d = XuDevice::new(bus());
        let mut r = [0u8; 2];
        // A question that waits until the work is done is answered.
        d.control_in(LISTEN, 0x0f08, 0, &mut [], 1000).unwrap();
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 1000), Ok(2));
        assert_eq!((r, d.asked_at_work, d.refused), ([6, 0], 1, 0));
        // One that is taken back stays in the adapter's buffer: the next is refused.
        d.bus.drive(8).stuck = true;
        d.control_in(LISTEN, 0x0f08, 0, &mut [], 1000).unwrap();
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 6), Err(crate::UsbError::Timeout));
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 6), Err(crate::UsbError::Other));
        assert_eq!(d.control_in(crate::xu1541::RESET, 0, 0, &mut [], 4000), Err(crate::UsbError::Other));
        assert_eq!(d.refused, 2);
        // After the firmware's 20 s it is back, and says that the drive did not answer.
        d.sleep_ms(20_000);
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 6), Ok(2));
        assert_eq!(r, [6, 1]);
        d.control_in(crate::xu1541::RESET, 0, 0, &mut [], 4000).unwrap();
        // Asked while it reads: the bytes are spoilt.
        d.control_in(TALK, 0x0f08, 0, &mut [], 1000).unwrap();
        d.sleep_ms(5);
        d.control_in(REQUEST_READ, 20, 0, &mut [], 1000).unwrap();
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 1000), Ok(2));
        assert_eq!((r[0], d.disturbed), (IO_READ_DONE, 1));
        let mut text = [0u8; 20];
        let n = d.control_in(READ, 20, 0, &mut text, 1000).unwrap();
        assert!(n < 20 && b"73,CBM DOS V2.6 1541,00,00\r".starts_with(&text[..n]), "{n}");
    }

    #[test]
    fn a_talker_that_never_comes() {
        let mut never = XuDevice::new(bus());
        never.late_talker = u8::MAX;
        let mut x = Xu1541::open(never).ok().unwrap();
        x.drive_ms = 5 * crate::xu1541::TALKER_MS;
        x.talk(8, 15).unwrap();
        let mut buf = [0u8; 40];
        assert_eq!(x.read(&mut buf), Err(Error::Timeout));
    }

    #[test]
    fn no_disk_in_the_drive() {
        let mut bus = bus();
        bus.drive(8).image = None;
        let mut x = Xum1541::open(XumDevice::new(bus)).ok().unwrap();
        let (disk, _) = blocks::Blocks::open(&mut x, 8).unwrap();
        let mut buf = [0u8; 256];
        assert_eq!(disk.read(&mut x, 18, 0, &mut buf).unwrap().code, 21);
    }

    #[test]
    fn block_commands_without_a_direct_access_channel() {
        let mut x = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        let disk = blocks::Blocks { device: 8 };
        let mut buf = [0u8; 256];
        assert_eq!(disk.read(&mut x, 18, 0, &mut buf).unwrap().code, 70);
    }

    /// Runs `f` with both adapters, each on a fresh bus; `f` gets the bridge
    /// and gives it back so that the bus can be looked at afterwards.
    fn both(f: impl Fn(&mut dyn Bridge)) -> [Bus; 2] {
        let mut xum = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        f(&mut xum);
        let mut slow = XuDevice::new(bus());
        slow.bus.drive(8).job_ms = 250;
        let mut xu = Xu1541::open(slow).ok().unwrap();
        f(&mut xu);
        // The rule of `xu1541.rs`: nothing was asked while data bytes moved.
        assert_eq!(xu.usb_mut().disturbed, 0);
        [xum.into_usb().bus, xu.into_usb().bus]
    }

    #[test]
    fn a_program_loads_byte_by_byte_and_in_blocks() {
        both(|b| {
            let whole = load(b, 8, b"TEST", 1).unwrap();
            assert_eq!(whole.len(), 1002);
            assert_eq!(&whole[..4], &[0x01, 0x08, 0, 7]);
            assert_eq!(load(b, 8, b"TEST", 254).unwrap(), whole);
            assert_eq!(load(b, 8, b"TEST", 1002).unwrap(), whole);
            assert_eq!(load(b, 8, b"T*", 300).unwrap(), whole);
            assert_eq!(status(b, 8).unwrap(), b"00, OK,00,00\r");
        });
    }

    #[test]
    fn the_directory_is_a_basic_program() {
        both(|b| {
            let d = load(b, 8, b"$", 1).unwrap();
            assert_eq!(&d[..2], &[0x01, 0x04]);
            assert_eq!(d.len(), 111); // kernel/tests/iec.rs expects this number
            let text: Vec<u8> = d.iter().map(|&c| if (0x20..0x60).contains(&c) { c } else { b'.' }).collect();
            let text = core::str::from_utf8(&text).unwrap();
            assert!(text.contains("\"VICEBOOT        \" VB 2A"), "{text}");
            assert!(text.contains("   \"TEST\"             PRG"), "{text}");
            assert!(text.contains("   \"NOTES\"            SEQ"), "{text}");
            assert!(text.contains("BLOCKS FREE."), "{text}");
            // 4 blocks for 1002 bytes, 1 for 5: 664 - 5 = 659 = $0293
            let free = d.windows(12).position(|w| w == b"BLOCKS FREE.").unwrap();
            assert_eq!(&d[free - 2..free], &[0x93, 0x02]);
        });
    }

    #[test]
    fn a_missing_file_gives_no_byte_and_error_62() {
        both(|b| {
            assert_eq!(load(b, 8, b"NOPE", 1), Err(Error::NoDevice));
            assert_eq!(status(b, 8).unwrap(), b"62,FILE NOT FOUND,00,00\r");
            assert_eq!(status(b, 8).unwrap(), b"00, OK,00,00\r");
        });
    }

    #[test]
    fn a_program_is_saved() {
        let data: Vec<u8> = (0..700u32).map(|i| (i ^ 0x5a) as u8).collect();
        for mut bus in both(|b| {
            save(b, 8, b"NEW", &data, 1).unwrap();
            save(b, 8, b"BIG", &data, 300).unwrap();
            assert_eq!(load(b, 8, b"NEW", 100).unwrap(), data);
            // A name that exists: the drive opens nothing and takes no byte.
            b.open(8, 1).unwrap();
            b.write(b"NEW").unwrap();
            b.unlisten().unwrap();
            b.listen(8, 1).unwrap();
            assert_eq!(b.write(b"X"), Ok(0));
            b.unlisten().unwrap();
            assert_eq!(status(b, 8).unwrap(), b"63,FILE EXISTS,00,00\r");
        }) {
            assert_eq!(bus.drive(8).file(b"NEW").unwrap().data, data);
            assert_eq!(bus.drive(8).file(b"BIG").unwrap().data, data);
            assert_eq!(bus.drive(8).file(b"NEW").unwrap().kind, b'P');
        }
    }

    #[test]
    fn commands_and_the_drives_memory() {
        for mut bus in both(|b| {
            assert_eq!(status(b, 8).unwrap(), b"73,CBM DOS V2.6 1541,00,00\r");
            command(b, 8, b"I0\r").unwrap();
            assert_eq!(status(b, 8).unwrap(), b"00, OK,00,00\r");
            command(b, 8, b"S0:NOTES").unwrap();
            assert_eq!(status(b, 8).unwrap(), b"01,FILES SCRATCHED,01,00\r");
            command(b, 8, b"R0:PROGRAM=TEST").unwrap();
            command(b, 8, b"XYZ").unwrap();
            assert_eq!(status(b, 8).unwrap(), b"31,SYNTAX ERROR,00,00\r");
            command(b, 8, b"M-W\x00\x03\x03\xa9\x0d\x60").unwrap();
            command(b, 8, b"M-R\x00\x03\x03").unwrap();
            // The bytes, then the RETURN that ends every message on channel 15.
            assert_eq!(status(b, 8).unwrap(), [0xa9, 0x0d, 0x60, 0x0d]);
            assert_eq!(status(b, 8).unwrap(), b"00, OK,00,00\r");
            assert_eq!(blocks::read_memory(b, 8, 0x0300, 3).unwrap(), [0xa9, 0x0d, 0x60]);
            assert_eq!(status(b, 8).unwrap(), b"00, OK,00,00\r", "read_memory left the RETURN behind");
        }) {
            let names: Vec<&[u8]> = bus.drive(8).files.iter().map(|f| &f.name[..]).collect();
            assert_eq!(names, [b"PROGRAM"]);
        }
    }

    #[test]
    fn a_number_without_a_drive_and_a_drive_switched_off() {
        both(|b| {
            // Drive 8 acknowledges what comes under ATN for any number: only data tells.
            b.listen(9, 15).unwrap();
            assert_eq!(b.write(b"I"), Ok(0));
            b.unlisten().unwrap();
            b.open(9, 0).unwrap();
            assert_eq!(b.write(b"X"), Ok(0));
            b.unlisten().unwrap();
            assert_eq!(blocks::present(b, 9), Ok(false));
            assert_eq!(blocks::present(b, 8), Ok(true));
            // Drive 8 is still fine afterwards, and its message is its own.
            assert_eq!(status(b, 8).unwrap(), b"00, OK,00,00\r");
            assert_eq!(load(b, 8, b"NOTES", 1).unwrap(), b"HELLO");
        });
        let mut dark = bus();
        dark.drive(8).powered = false;
        let mut xum = Xum1541::open(XumDevice::new(dark)).ok().unwrap();
        assert!(!xum.info().drive_seen);
        assert_eq!(xum.listen(8, 15), Err(Error::NoDevice));
        assert_eq!(xum.unlisten(), Err(Error::NoDevice));
    }

    /// Why the probe never talks first: the XU1541's TALK turnaround waits for the drive without
    /// a time limit and stops answering USB meanwhile, `RESET` included. The xum1541 waits too,
    /// but its host can give up.
    #[test]
    fn a_talk_to_a_drive_that_isnt_there() {
        let mut x = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        x.drive_ms = 200;
        assert_eq!(x.talk(9, 15), Err(Error::Timeout));
        // What comes after is refused at once: nobody waits 25 s again.
        let t0 = x.usb_mut().now_ms();
        assert_eq!(x.listen(8, 15), Err(Error::Usb));
        assert!(x.usb_mut().now_ms() - t0 < 10);
        assert!(x.into_usb().wedged);
        let mut z = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        assert!(z.talk(9, 15).is_err());
        // A new user starts the adapter afresh (INIT), and drive 8 is there again.
        let mut z = Xum1541::open(z.into_usb()).ok().unwrap();
        assert_eq!(blocks::present(&mut z, 8), Ok(true));
    }

    #[test]
    fn two_drives_on_one_bus() {
        let mut two = bus();
        two.drives.push(Drive::new(9));
        two.drive(9).add(b"OTHER", b'P', b"\x01\x08NINE");
        let mut xum = Xum1541::open(XumDevice::new(two)).ok().unwrap();
        assert_eq!(load(&mut xum, 9, b"OTHER", 1).unwrap(), b"\x01\x08NINE");
        assert_eq!(load(&mut xum, 8, b"NOTES", 1).unwrap(), b"HELLO");
        assert_eq!(load(&mut xum, 8, b"OTHER", 1), Err(Error::NoDevice));
    }

    #[test]
    fn a_reset_reaches_every_drive() {
        for mut bus in both(|b| {
            command(b, 8, b"XYZ").unwrap();
            b.reset().unwrap();
            assert_eq!(status(b, 8).unwrap(), b"73,CBM DOS V2.6 1541,00,00\r");
        }) {
            assert_eq!(bus.resets, 1);
            assert!(bus.drive(8).powered);
        }
    }

    #[test]
    fn a_stuck_drive_costs_a_timeout_and_a_reset_then_all_is_well() {
        let mut xum = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        xum.listen(8, 15).unwrap();
        xum.usb_mut().bus.drive(8).stuck = true;
        assert_eq!(xum.write(b"I"), Err(Error::Timeout));
        assert_eq!(xum.usb_mut().bus.resets, 1);
        assert_eq!(load(&mut xum, 8, b"NOTES", 1).unwrap(), b"HELLO");

        // The XU1541 can't be told to give up: its firmware waits 20 s for the drive, then says
        // that it failed. That late "failed" is the stuck drive, and the bus is reset.
        let mut xu = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        xu.listen(8, 15).unwrap();
        xu.usb_mut().bus.drive(8).stuck = true;
        let t0 = xu.usb_mut().now_ms();
        assert_eq!(xu.write(b"I"), Err(Error::Timeout));
        assert!((20_000..23_000).contains(&(xu.usb_mut().now_ms() - t0)));
        assert_eq!(xu.usb_mut().bus.resets, 1);
        assert_eq!(load(&mut xu, 8, b"NOTES", 1).unwrap(), b"HELLO");
    }

    #[test]
    fn an_adapter_pulled_out_is_gone_for_good() {
        let mut xum = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        xum.usb_mut().gone = true;
        assert_eq!(xum.listen(8, 15), Err(Error::Gone));
        assert_eq!(xum.eoi(), Err(Error::Gone));
        assert_eq!(xum.reset(), Err(Error::Gone));
        let mut xu = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        xu.usb_mut().gone = true;
        assert_eq!(xu.listen(8, 15), Err(Error::Gone));
        let mut b = [0u8; 4];
        assert_eq!(xu.read(&mut b), Err(Error::Gone));
    }

    #[test]
    fn the_simulated_devices_refuse_what_the_firmware_refuses() {
        // Bulk traffic to an xum1541 that was not opened with INIT is still
        // answered; a stalled one is not.
        let mut d = XumDevice::new(bus());
        let mut info = [0u8; 8];
        assert_eq!(d.control_in(crate::xum1541::INIT, 0, 0, &mut info, 0), Ok(8));
        assert_eq!(info[2] & crate::xum1541::DOING_RESET, 0);
        // A second INIT without SHUTDOWN: the first user was cut off.
        assert_eq!(d.control_in(crate::xum1541::INIT, 0, 0, &mut info, 0), Ok(8));
        assert_ne!(info[2] & crate::xum1541::DOING_RESET, 0);
        assert_eq!(d.bulk_out(&[23, 0, 0, 0], 0), Err(crate::UsbError::Stall));
        d.clear_halt().unwrap();
        assert_eq!(d.bulk_out(&[23, 0, 0, 0], 0), Ok(()));
        // After SHUTDOWN, INIT finds a clean state.
        d.control_out(crate::xum1541::SHUTDOWN, 0, 0, &[], 0).unwrap();
        assert_eq!(d.control_in(crate::xum1541::INIT, 0, 0, &mut info, 0), Ok(8));
        assert_eq!(info[2] & crate::xum1541::DOING_RESET, 0);
    }
}
