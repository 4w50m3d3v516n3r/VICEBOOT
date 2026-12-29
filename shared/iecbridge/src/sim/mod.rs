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
use crate::drivecode::{S2, S2_AT, TURBO_READ, TURBO_READ_AT};
use crate::line;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;

/// One turn of the simulated disk, in microseconds.
pub const TURN_US: u64 = 200_000;

/// Where a simulated 1541 is with the block loop of [`crate::turbo`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turbo {
    /// At its commands, as always.
    Off,
    /// `U4` ran with both programs in memory: it waits for CLK to be let go.
    Started,
    /// It pulled CLK and waits for ATN.
    WaitsForAtn,
    /// In the loop: it waits for a track and a sector, or has a block to send.
    Ready,
    /// Track 0 came. The sector's four pairs of bits are still to come; `low`: it holds CLK.
    Leaving { pairs: u8, low: bool },
    /// `U4` ran without the programs, or the two sides lost step: it answers nothing until
    /// it is reset.
    Lost,
}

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
    /// `file`: a file's blocks, read one ahead; else the directory.
    Read { data: Vec<u8>, at: usize, file: bool },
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
    /// How long the drive stops sending while it reads a file's next block ahead, in
    /// milliseconds: after the first byte of every block that has a block after it (the job is
    /// done in the drive's interrupt, which gets its turn between two bytes; `ser.talk.s`,
    /// `dblbuf`).
    pub ahead_ms: u32,
    /// The same for the directory: before the first byte of every eighth entry it reads the
    /// next directory block. On a real 1541 that is a multiple of 32 bytes into the listing;
    /// here it is before byte 32 + 256 n.
    pub dir_ms: u32,
    /// The next stop for a block read ahead takes this much longer, once (the block had to be
    /// tried again): longer than anybody allows for.
    pub hiccup_ms: u32,
    /// The talker has its next byte then.
    talk_ready_us: u64,
    /// How long formatting a disk (`N:`) keeps the drive at work, in milliseconds: a minute
    /// and a half on a real one.
    pub format_ms: u32,
    /// Blocks read (with `U1` or by the block loop) and written with `U2`, in order.
    pub block_reads: Vec<(u8, u8)>,
    pub block_writes: Vec<(u8, u8)>,
    /// What two bytes at `$FF40` of its ROM are: `$AA $AA` on a 1541.
    pub rom_magic: [u8; 2],
    /// A byte written here with `M-W` arrives with a bit turned over.
    pub memory_fault: Option<u16>,
    /// The block loop takes the next block's place and is never heard of again.
    pub turbo_dies: bool,
    /// The block loop of [`crate::turbo`].
    pub turbo: Turbo,
    /// Blocks the loop read.
    pub fast_reads: u32,
    /// The loop was left with the last byte sent by the adapter's own `s2` routine, which on
    /// a real one can wait for ever for a CLK it missed (`Turbo::stop` says why).
    pub risky_exits: u32,
    turbo_in: Vec<u8>,
    turbo_out: VecDeque<u8>,
    turbo_ready_us: u64,
    /// Where the head is, and whether the motor has come up to speed.
    head: u8,
    spinning: bool,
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
            ahead_ms: 0,
            dir_ms: 0,
            hiccup_ms: 0,
            talk_ready_us: 0,
            format_ms: 0,
            block_reads: Vec::new(),
            block_writes: Vec::new(),
            rom_magic: [0xaa, 0xaa],
            memory_fault: None,
            turbo_dies: false,
            turbo: Turbo::Off,
            fast_reads: 0,
            risky_exits: 0,
            turbo_in: Vec::new(),
            turbo_out: VecDeque::new(),
            turbo_ready_us: 0,
            head: 18,
            spinning: false,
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
        self.turbo = Turbo::Off;
        self.turbo_in.clear();
        self.turbo_out.clear();
        self.spinning = false;
        self.memory.clear();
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
            self.chans[sa as usize] = Chan::Read { data: self.directory(), at: 0, file: false };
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
                Some(f) => self.chans[sa as usize] = Chan::Read { data: f.data.clone(), at: 0, file: true },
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
            let magic = self.rom_magic;
            self.status = (0..n)
                .map(|i| at.wrapping_add(i))
                .map(|a| match a {
                    0x1c00 => wp,
                    0xff40 | 0xff41 => magic[(a - 0xff40) as usize],
                    _ => self.memory.get(&a).copied().unwrap_or(0),
                })
                .collect();
            // Then a RETURN with EOI, as at the end of every message on channel 15: `memrd`
            // leaves the channel's pointer at the end of the error buffer (`ge15`), and `geterc`
            // sends RETURN there and sets the message back to 00, OK (tst4.s).
            self.status.push(b'\r');
            self.status_at = 0;
        } else if c.starts_with(b"M-W") && c.len() >= 6 {
            let at = u16::from_le_bytes([c[3], c[4]]);
            for (i, &b) in c[6..].iter().take(c[5] as usize).enumerate() {
                let a = at.wrapping_add(i as u16);
                self.memory.insert(a, if self.memory_fault == Some(a) { b ^ 0x04 } else { b });
            }
        } else if c.starts_with(b"U1") || c.starts_with(b"UA") || c.starts_with(b"U2") || c.starts_with(b"UB") {
            self.block(c[1] == b'2' || c[1] == b'B', &c);
        } else if c.starts_with(b"B-P") {
            let n = Self::numbers(&c, 3);
            match (n.first().and_then(|&sa| self.chans.get_mut(sa as usize)), n.get(1)) {
                (Some(Chan::Buffer { at, .. }), Some(&p)) => *at = p,
                _ => self.status_fmt(70, b"NO CHANNEL", 0),
            }
        } else if c.starts_with(b"U4") || c.starts_with(b"UD") {
            // A jump to $0503. With the two programs there, the block loop begins; with
            // anything else the drive's processor is somewhere nobody knows.
            let holds = |at: u16, code: &[u8]| code.iter().enumerate().all(|(i, b)| self.memory.get(&(at + i as u16)) == Some(b));
            self.turbo = if holds(S2_AT, &S2) && holds(TURBO_READ_AT, &TURBO_READ) { Turbo::Started } else { Turbo::Lost };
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
            self.busy_ms = self.format_ms;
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

    /// The lines the block loop pulls low. Between bytes it holds CLK; with a byte to send it
    /// lets go of it (the first bit is on DATA then).
    fn pulls(&self, now_us: u64) -> u8 {
        if self.turbo == Turbo::Off {
            return match self.mode {
                // A talker holds CLK between its bytes, until it has the next one.
                Mode::Talk(_) if now_us < self.talk_ready_us => line::CLOCK,
                // A listener holds DATA until bytes come; on a channel that is not open for
                // writing it lets go of the bus at once (`listen`, `ilerr` in `ser.listn.s`).
                Mode::Name(_) | Mode::Data(15) => line::DATA,
                Mode::Data(sa) if matches!(self.chans[sa as usize], Chan::Write { .. } | Chan::Buffer { .. }) => line::DATA,
                _ => 0,
            };
        }
        match self.turbo {
            Turbo::Ready if !self.turbo_out.is_empty() && now_us >= self.turbo_ready_us => 0,
            Turbo::WaitsForAtn | Turbo::Ready | Turbo::Leaving { low: true, .. } => line::CLOCK,
            _ => 0,
        }
    }

    /// The adapter changed the lines it pulls.
    fn host_lines(&mut self, now: u8) {
        self.turbo = match self.turbo {
            Turbo::Started if now & line::CLOCK == 0 => Turbo::WaitsForAtn,
            Turbo::WaitsForAtn if now & line::ATN != 0 => Turbo::Ready,
            // A pair of bits: ATN let go, the drive takes one and lets go of CLK; ATN pulled,
            // it takes the other and pulls CLK. After the fourth pair it leaves the loop.
            Turbo::Leaving { pairs, low: true } if now & line::ATN == 0 => Turbo::Leaving { pairs, low: false },
            Turbo::Leaving { pairs: 1, low: false } if now & line::ATN != 0 => Turbo::Off,
            Turbo::Leaving { pairs, low: false } if now & line::ATN != 0 => Turbo::Leaving { pairs: pairs - 1, low: true },
            t => t,
        };
    }

    /// Bytes from the adapter's `s2` routine. `Err`: the drive never confirms them.
    fn s2_put(&mut self, now_us: u64, data: &[u8]) -> Result<(), Stuck> {
        for &b in data {
            match self.turbo {
                Turbo::Ready if self.turbo_out.is_empty() => {
                    self.turbo_in.push(b);
                    if self.turbo_in[0] == 0 {
                        self.turbo_in.clear();
                        self.turbo = Turbo::Leaving { pairs: 4, low: true };
                    } else if self.turbo_in.len() == 2 {
                        let (t, s) = (self.turbo_in[0], self.turbo_in[1]);
                        self.turbo_in.clear();
                        if !self.turbo_dies {
                            self.turbo_job(now_us, t, s);
                        }
                    }
                }
                Turbo::Leaving { .. } => {
                    self.risky_exits += 1;
                    self.turbo = Turbo::Off;
                }
                _ => {
                    self.turbo = Turbo::Lost;
                    return Err(Stuck);
                }
            }
        }
        Ok(())
    }

    /// The loop reads a block: the motor, the head, then the block must come round.
    fn turbo_job(&mut self, now_us: u64, t: u8, s: u8) {
        let mut at = now_us;
        if !self.spinning {
            self.spinning = true;
            at += 400_000;
        }
        if t != self.head {
            at += t.abs_diff(self.head) as u64 * 12_000 + 20_000;
            self.head = t;
        }
        let mut data = [0u8; 256];
        let (status, done) = match (&self.image, blocks::index(t, s)) {
            (Some(image), Some(i)) => {
                self.block_reads.push((t, s));
                self.fast_reads += 1;
                let slot = TURN_US / blocks::sectors(t) as u64;
                let wait = (s as u64 * slot + TURN_US - at % TURN_US) % TURN_US;
                // The block itself, and the ROM routine turning it into bytes.
                let done = at + wait + slot + 15_000;
                match self.bad.get(&(t, s)) {
                    // Tried several times, the head bumped once.
                    Some(&e) => (e - 18, done + 2_000_000),
                    None => {
                        data.copy_from_slice(&image[i * 256..][..256]);
                        (0, done)
                    }
                }
            }
            // No disk (no sync mark ever comes), or a block that isn't on the disk (its
            // header never comes).
            (None, _) => (3, at + 2_500_000),
            (_, None) => (2, at + 2_500_000),
        };
        self.turbo_out.push_back(status);
        self.turbo_out.extend(data);
        self.turbo_ready_us = done;
    }

    /// Bytes for the adapter's `s2` routine, and when the first is ready. `Err`: none ever
    /// comes.
    fn s2_get(&mut self, n: usize) -> Result<(Vec<u8>, u64), Stuck> {
        if self.turbo != Turbo::Ready || self.turbo_out.len() < n {
            self.turbo = Turbo::Lost;
            return Err(Stuck);
        }
        Ok((self.turbo_out.drain(..n).collect(), self.turbo_ready_us))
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

    /// How long the drive stops before the byte it gives next, in milliseconds.
    fn pause_ms(&self) -> u32 {
        let Mode::Talk(sa) = self.mode else { return 0 };
        match self.chans.get(sa as usize) {
            Some(Chan::Read { data, at, file: true }) if at % 254 == 1 && data.len() > (at / 254 + 1) * 254 => self.ahead_ms,
            Some(Chan::Read { data, at, file: false }) if *at > 32 && (at - 32) % 256 == 0 && *at < data.len() => self.dir_ms,
            _ => 0,
        }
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
                Chan::Read { data, at, .. } if *at < data.len() => {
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

    /// The drives are at their job for this much longer: the adapter gave up waiting.
    pub fn still_busy_ms(&mut self, ms: u32) {
        self.drives.iter_mut().filter(|d| d.powered).for_each(|d| d.busy_ms = ms);
    }

    fn check(&self) -> Result<(), Stuck> {
        // A drive in the block loop hears no ATN.
        if self.drives.iter().any(|d| d.powered && (d.stuck || d.turbo != Turbo::Off)) { Err(Stuck) } else { Ok(()) }
    }

    /// The drive that runs the block loop. The `s2` transfer clocks with ATN, which every
    /// drive answers: with a second drive on the cable nothing works.
    fn turbo_drive(&mut self) -> Result<&mut Drive, Stuck> {
        if self.drives.iter().filter(|d| d.powered).count() != 1 {
            return Err(Stuck);
        }
        self.drives.iter_mut().find(|d| d.powered && d.turbo != Turbo::Off).ok_or(Stuck)
    }

    /// The lines the drives pull low.
    pub fn pulls(&self, now_us: u64) -> u8 {
        self.drives.iter().filter(|d| d.powered).fold(0, |l, d| l | d.pulls(now_us))
    }

    /// The adapter pulls these lines now.
    pub fn host_lines(&mut self, now: u8) {
        for d in self.drives.iter_mut().filter(|d| d.powered) {
            d.host_lines(now);
        }
    }

    /// The adapter's `s2` routine sends bytes. `Err`: nobody confirms them, and it waits for
    /// ever.
    pub fn s2_put(&mut self, now_us: u64, data: &[u8]) -> Result<(), Stuck> {
        self.turbo_drive()?.s2_put(now_us, data)
    }

    /// The adapter's `s2` routine wants `n` bytes: they, and when the first is ready.
    pub fn s2_get(&mut self, n: usize) -> Result<(Vec<u8>, u64), Stuck> {
        self.turbo_drive()?.s2_get(n)
    }

    /// The adapter took bytes nobody fetched: drive and PC are out of step.
    pub fn lose_turbo(&mut self) {
        for d in self.drives.iter_mut().filter(|d| d.turbo != Turbo::Off) {
            d.turbo = Turbo::Lost;
        }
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
        self.check()?;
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
        self.read_paced(n, 0, 0).map(|p| (p.bytes, p.eoi))
    }

    /// How long the talker still keeps its next byte back, in microseconds.
    pub fn talker_wait_us(&self, now_us: u64) -> u64 {
        self.addressed.map_or(0, |d| self.drives[d].talk_ready_us.saturating_sub(now_us))
    }

    /// [`read`](Self::read) with its times, for an adapter that has a clock: the read starts at
    /// `now_us`, a byte takes `byte_us`.
    pub fn read_paced(&mut self, n: usize, now_us: u64, byte_us: u64) -> Result<Paced, Stuck> {
        self.check()?;
        let mut p = Paced { bytes: Vec::new(), eoi: false, lead_us: 0, pause: None };
        let Some(d) = self.addressed else { return Ok(p) };
        let d = &mut self.drives[d];
        p.lead_us = d.talk_ready_us.saturating_sub(now_us);
        let mut paused = 0;
        while p.bytes.len() < n && !p.eoi {
            let mut stop = d.pause_ms() as u64 * 1000;
            if stop > 0 {
                stop += core::mem::take(&mut d.hiccup_ms) as u64 * 1000;
            }
            match d.give() {
                Some((b, last)) => {
                    if stop > 0 && !p.bytes.is_empty() {
                        p.pause = Some((p.pause.map_or(p.bytes.len(), |(at, _)| at), paused + stop));
                        paused += stop;
                    }
                    p.bytes.push(b);
                    p.eoi = last;
                }
                None => break,
            }
        }
        // The stop before the byte after these has begun.
        d.talk_ready_us = now_us + p.lead_us + p.bytes.len() as u64 * byte_us + paused + d.pause_ms() as u64 * 1000;
        Ok(p)
    }
}

/// What [`Bus::read_paced`] gives.
pub struct Paced {
    pub bytes: Vec<u8>,
    /// The last byte came with EOI.
    pub eoi: bool,
    /// How long the talker kept the first byte back.
    pub lead_us: u64,
    /// The drive stopped in the middle: before which byte, and for how long.
    pub pause: Option<(usize, u64)>,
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

    /// Reads the blocks of a track the fast way, in the order [`Turbo::next`] gives or in
    /// their own. Returns the simulated milliseconds it took.
    fn fast_track(x: &mut Xu1541<XuDevice>, turbo: &mut crate::turbo::Turbo, track: u8, ordered: bool) -> u64 {
        let image = pattern();
        let n = blocks::sectors(track) as usize;
        let mut wanted = alloc::vec![true; n];
        let t0 = x.usb_mut().now_ms();
        for i in 0..n {
            let s = if ordered { turbo.next(x, track, &wanted).unwrap() } else { i as u8 };
            let mut buf = [0u8; 256];
            assert_eq!(turbo.read(x, track, s, &mut buf), Ok(0), "block {track}/{s}");
            assert_eq!(buf, block_of(&image, track, s), "block {track}/{s}");
            wanted[s as usize] = false;
        }
        assert_eq!(turbo.next(x, track, &wanted), None);
        x.usb_mut().now_ms() - t0
    }

    /// The fast way: our programs in the drive, blocks with the `s2` transfer. A whole disk,
    /// every byte compared; then the drive is at its commands again.
    #[test]
    fn a_whole_disk_the_fast_way() {
        use crate::turbo::Turbo;
        let mut x = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        let t0 = x.usb_mut().now_ms();
        let mut turbo = Turbo::start(&mut x, 8).unwrap();
        let start_ms = x.usb_mut().now_ms() - t0;
        assert_eq!(x.usb_mut().bus.drive(8).turbo, super::Turbo::Ready);
        let t0 = x.usb_mut().now_ms();
        for track in 1..=blocks::TRACKS {
            fast_track(&mut x, &mut turbo, track, true);
        }
        let ms = x.usb_mut().now_ms() - t0;
        let turbo_missed = turbo.missed;
        turbo.stop(&mut x).unwrap();
        let d = x.usb_mut();
        assert!(!d.wedged);
        assert_eq!((d.disturbed, d.disturbed_atn), (0, 0));
        // The firmware never had to wait for the drive inside a request.
        assert_eq!(d.s2_waited, 0);
        let drive = d.bus.drive(8);
        assert_eq!((drive.turbo, drive.fast_reads, drive.risky_exits), (super::Turbo::Off, 683, 0));
        // The drive listens to commands again.
        assert_eq!(status(&mut x, 8).unwrap(), b"00, OK,00,00\r");
        // What it costs with this simulated drive: the start (two programs sent and read
        // back), and the disk. With `U1` the disk takes 683 x 1.05 s = 12 minutes on the
        // owner's drive.
        // (The start sends 338 bytes in pieces of 32, each given 5.5 ms a byte: `SEND_US`.)
        assert!((1500..5000).contains(&start_ms), "{start_ms} ms to start");
        assert!(ms < 683 * 250, "{ms} ms for the disk");
        std::println!("the fast way: {start_ms} ms to start, {ms} ms for 683 blocks ({} ms each), {} missed", ms / 683, turbo_missed);
    }

    /// The order of the blocks matters: asked for as 0, 1, 2 ..., each has just passed the head
    /// when its turn comes, and the drive waits a whole turn of the disk for it.
    #[test]
    fn blocks_are_asked_for_as_they_come_round() {
        use crate::turbo::Turbo;
        let mut x = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        let mut turbo = Turbo::start(&mut x, 8).unwrap();
        let mut buf = [0u8; 256];
        turbo.read(&mut x, 17, 0, &mut buf).unwrap(); // the motor, the head
        let in_order = fast_track(&mut x, &mut turbo, 17, false);
        let as_they_come = fast_track(&mut x, &mut turbo, 17, true);
        std::println!("a track of 21 blocks: {in_order} ms in their order, {as_they_come} ms as they come round");
        assert!(as_they_come * 5 < in_order * 4, "{as_they_come} ms against {in_order} ms");
        assert!(as_they_come < 21 * 200);
        // The first aim was short (this drive takes 15 ms from a block's end to its status):
        // that cost a turn or two and was learnt.
        assert!((1..=3).contains(&turbo.missed), "{} blocks missed, lead {}", turbo.missed, turbo.lead);
        let missed = turbo.missed;
        fast_track(&mut x, &mut turbo, 16, true);
        assert_eq!(turbo.missed, missed);
        turbo.stop(&mut x).unwrap();
    }

    /// A block the drive can't read costs its tries and comes with the error; the next one is
    /// fine. No disk: every block is an error. Neither loses the loop.
    #[test]
    fn errors_the_fast_way() {
        use crate::turbo::{Turbo, error_number};
        let mut b = bus();
        b.drive(8).bad.insert((18, 4), 23);
        let mut x = Xu1541::open(XuDevice::new(b)).ok().unwrap();
        let mut turbo = Turbo::start(&mut x, 8).unwrap();
        let mut buf = [0u8; 256];
        assert_eq!(turbo.read(&mut x, 18, 4, &mut buf).map(error_number), Ok(23));
        assert_eq!(turbo.read(&mut x, 18, 5, &mut buf), Ok(0));
        assert_eq!(buf, block_of(&pattern(), 18, 5));
        // A place that isn't on the disk: the drive looks for it and gives up.
        assert_eq!(turbo.read(&mut x, 18, 19, &mut buf).map(error_number), Ok(20));
        x.usb_mut().bus.drive(8).image = None;
        assert_eq!(turbo.read(&mut x, 18, 5, &mut buf).map(error_number), Ok(21));
        turbo.stop(&mut x).unwrap();
        assert!(!x.usb_mut().wedged);
        assert_eq!(x.usb_mut().bus.drive(8).turbo, super::Turbo::Off);
    }

    /// The drive is switched off while its disk is read the fast way. The adapter's `s2`
    /// routines would wait for it for ever; they are not called, because the bus shows that
    /// the drive is not there. After a reset and with the drive on again, all is as before.
    #[test]
    fn a_drive_switched_off_the_fast_way() {
        use crate::turbo::Turbo;
        let mut x = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        let mut turbo = Turbo::start(&mut x, 8).unwrap();
        let mut buf = [0u8; 256];
        assert_eq!(turbo.read(&mut x, 18, 0, &mut buf), Ok(0));
        x.usb_mut().bus.drive(8).powered = false;
        assert_eq!(turbo.read(&mut x, 18, 1, &mut buf), Err(Error::Protocol));
        assert!(!x.usb_mut().wedged);
        // Switched on again: it knows nothing of our programs.
        let d = x.usb_mut().bus.drive(8);
        d.powered = true;
        d.reset();
        x.reset().unwrap();
        let mut turbo = Turbo::start(&mut x, 8).unwrap();
        assert_eq!(turbo.read(&mut x, 18, 1, &mut buf), Ok(0));
        assert_eq!(buf, block_of(&pattern(), 18, 1));
        turbo.stop(&mut x).unwrap();
        // Switched off while it waits for the next block, and then the loop is to be ended (for
        // a block to write, say): nothing is sent to it.
        let turbo = Turbo::start(&mut x, 8).unwrap();
        x.usb_mut().bus.drive(8).powered = false;
        assert_eq!(turbo.stop(&mut x), Err(Error::Protocol));
        assert!(!x.usb_mut().wedged);
        assert_eq!(x.usb_mut().s2_waited, 0);
        // A drive whose program died with a block asked for: our own time limit, not the
        // firmware's endless wait.
        let mut x = Xu1541::open(XuDevice::new(bus())).ok().unwrap();
        let mut turbo = Turbo::start(&mut x, 8).unwrap();
        x.usb_mut().bus.drive(8).turbo_dies = true;
        let t0 = x.usb_mut().now_ms();
        assert_eq!(turbo.read(&mut x, 18, 0, &mut buf), Err(Error::Timeout));
        assert!(x.usb_mut().now_ms() - t0 >= crate::turbo::JOB_MS as u64);
        assert!(!x.usb_mut().wedged);
        assert_eq!(x.usb_mut().s2_waited, 0);
    }

    /// What the fast way refuses before it changes anything: an adapter that can't, a drive
    /// that isn't a 1541, a second drive on the cable. And a byte that arrived wrong in the
    /// drive's memory is found before the programs are started.
    #[test]
    fn the_fast_way_is_not_for_everything() {
        use crate::turbo::Turbo;
        let untouched = |x: &mut Xu1541<XuDevice>| {
            let d = x.usb_mut().bus.drive(8);
            assert_eq!(d.turbo, super::Turbo::Off);
            assert!(d.memory.is_empty(), "something was written into the drive");
        };
        // The xum1541's driver has no such functions (yet).
        let mut zoom = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        assert_eq!(Turbo::start(&mut zoom, 8).err(), Some(Error::Unsupported));
        // An XU1541 whose firmware says it can't.
        let mut device = XuDevice::new(bus());
        device.capabilities = 0x0001;
        let mut x = Xu1541::open(device).ok().unwrap();
        assert_eq!(Turbo::start(&mut x, 8).err(), Some(Error::Unsupported));
        untouched(&mut x);
        // A 1571: other ROM, other addresses.
        let mut device = XuDevice::new(bus());
        device.bus.drive(8).rom_magic = [0xac, 0x02];
        let mut x = Xu1541::open(device).ok().unwrap();
        assert_eq!(Turbo::unfit(&mut x, 8), Ok(Some(crate::turbo::Unfit::Drive([0xac, 0x02]))));
        assert_eq!(Turbo::start(&mut x, 8).err(), Some(Error::Unsupported));
        untouched(&mut x);
        // The drives that are a 1541 inside, by OpenCBM's list: a 1541-II and a 1541C among them.
        for magic in crate::turbo::MAGIC_1541 {
            let mut device = XuDevice::new(bus());
            device.bus.drive(8).rom_magic = magic;
            let mut x = Xu1541::open(device).ok().unwrap();
            assert_eq!(Turbo::unfit(&mut x, 8), Ok(None), "{magic:02x?}");
        }
        // Two drives.
        let mut two = bus();
        two.drives.push(Drive::new(9));
        let mut x = Xu1541::open(XuDevice::new(two)).ok().unwrap();
        assert_eq!(Turbo::unfit(&mut x, 8), Ok(Some(crate::turbo::Unfit::Second(9))));
        assert_eq!(Turbo::start(&mut x, 8).err(), Some(Error::Unsupported));
        untouched(&mut x);
        // One bit wrong in the drive's memory: not started.
        let mut device = XuDevice::new(bus());
        device.bus.drive(8).memory_fault = Some(0x0533);
        let mut x = Xu1541::open(device).ok().unwrap();
        assert_eq!(Turbo::start(&mut x, 8).err(), Some(Error::Protocol));
        assert_eq!(x.usb_mut().bus.drive(8).turbo, super::Turbo::Off);
        assert!(!x.usb_mut().wedged);
        // The simulated drive itself: started with a wrong byte, it is lost until a reset.
        let mut device = XuDevice::new(bus());
        device.bus.drive(8).memory.insert(0x0700, 0);
        let mut x = Xu1541::open(device).ok().unwrap();
        command(&mut x, 8, b"U4:").unwrap();
        assert_eq!(x.usb_mut().bus.drive(8).turbo, super::Turbo::Lost);
        x.reset().unwrap();
        assert_eq!(x.usb_mut().bus.drive(8).turbo, super::Turbo::Off);
    }

    /// The hang of the owner's adapter (2026-12-29). A TALK sent to a drive that is still at
    /// a job waits in the adapter, the driver asks for the result every 25 ms, and when a
    /// question falls on the moment the drive becomes ready, the TALK's byte fails and the
    /// firmware waits for ever. With jobs of 150 to 250 ms that happens for some of them.
    /// A block read waits for the job with a LISTEN instead ([`blocks::wait_ready`]): the same
    /// questions make some LISTENs fail, which are sent again, and no TALK ever waits.
    #[test]
    fn a_talk_never_waits_for_a_job() {
        let mut hung = 0;
        let (mut again, mut disturbed) = (0, 0);
        for job_ms in 150..=250 {
            // As it was: the command, then the TALK for the drive's message.
            let mut device = XuDevice::new(bus());
            device.bus.drive(8).job_ms = job_ms;
            let mut x = Xu1541::open(device).ok().unwrap();
            blocks::Blocks::open(&mut x, 8).unwrap();
            command(&mut x, 8, b"U1:2,0,18,0").unwrap();
            let _ = x.talk(8, 15);
            hung += x.usb_mut().wedged as u32;
            // As it is.
            let mut device = XuDevice::new(bus());
            device.bus.drive(8).job_ms = job_ms;
            let mut x = Xu1541::open(device).ok().unwrap();
            let (disk, _) = blocks::Blocks::open(&mut x, 8).unwrap();
            let mut buf = [0u8; 256];
            for s in 0..4 {
                assert!(disk.read(&mut x, 18, s, &mut buf).unwrap().ok(), "a job of {job_ms} ms");
                assert_eq!(buf, block_of(&pattern(), 18, s));
            }
            assert!(!x.usb_mut().wedged, "a job of {job_ms} ms");
            again += x.stats.listens_again;
            disturbed += x.usb_mut().disturbed_atn;
        }
        std::println!("jobs of 150 to 250 ms: {hung} of 101 TALKs hung the old way; the new way {again} LISTENs were sent again");
        assert!(hung > 0, "the simulated adapter never hung: this test shows nothing");
        assert!(again > 0 && again == disturbed, "{again} LISTENs again, {disturbed} disturbed");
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
        // A question that waits until the work is done is answered. But it kept the adapter's
        // processor busy while the bytes under ATN went: the LISTEN failed.
        d.control_in(LISTEN, 0x0f08, 0, &mut [], 1000).unwrap();
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 1000), Ok(2));
        assert_eq!((r, d.asked_at_work, d.refused, d.disturbed_atn), ([6, 1], 1, 0, 1));
        // Left alone for the bytes' time, it succeeds.
        d.control_in(LISTEN, 0x0f08, 0, &mut [], 1000).unwrap();
        d.sleep_ms(5);
        assert_eq!(d.control_in(GET_RESULT, 0, 0, &mut r, 1000), Ok(2));
        assert_eq!((r, d.asked_at_work, d.disturbed_atn), ([6, 0], 1, 1));
        // The same question during a TALK: the firmware waits in the turnaround for ever.
        let mut t = XuDevice::new(bus());
        t.control_in(TALK, 0x0f08, 0, &mut [], 1000).unwrap();
        assert_eq!(t.control_in(GET_RESULT, 0, 0, &mut r, 1000), Err(crate::UsbError::Timeout));
        assert!(t.wedged);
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
