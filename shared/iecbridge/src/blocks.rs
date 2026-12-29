//! Single blocks of a real disk, with the drive's own commands (Phase 11.1f, ADR 0084).
//!
//! This is what lets VICE's emulated 1541 work on a real floppy: the emulated drive runs
//! the DOS and every fast loader; only its disk comes from here, block by block.
//!
//! A 1541 reads and writes single blocks through a **direct-access channel**, a channel
//! opened with the name `#` (`OPEN 2,8,2,"#"` in BASIC). It gets one of the drive's
//! buffers, and two "user" commands on the command channel move blocks between the
//! buffer and the disk (`1541-rom-src/block.s`):
//!
//! - `U1:2,0,t,s` (`ublkrd`) reads block `t`/`s` into the buffer of channel 2 and sets the
//!   buffer's pointer to 0 with the last byte at 255: reading the channel then gives all
//!   256 bytes, the last with EOI. (`B-R`, the older command, takes byte 0 as a length.)
//! - `B-P:2,0` (`blkptr`) sets the pointer to 0; the 256 bytes written to the channel
//!   fill the buffer; `U2:2,0,t,s` (`ublkwt`) writes it to the disk as it is.
//!
//! After each command the drive's message on channel 15 says whether it worked:
//! `00, OK,00,00`, or for instance `21,READ ERROR,18,03`.

use crate::{Bridge, Error};
use alloc::vec::Vec;

/// Tracks of a 1541 disk, as a D64 file holds them.
pub const TRACKS: u8 = 35;
/// Blocks on a disk.
pub const BLOCKS: usize = 683;
/// Bytes of a D64 file without its error bytes: 683 × 256.
pub const D64_SIZE: u64 = BLOCKS as u64 * 256;
/// The channel (secondary address) used for the blocks.
pub const CHANNEL: u8 = 2;

/// Blocks on a track: the outer tracks are longer and hold more.
pub const fn sectors(track: u8) -> u8 {
    match track {
        1..=17 => 21,
        18..=24 => 19,
        25..=30 => 18,
        _ => 17,
    }
}

/// The number of a block in the D64 file (0 to 682), if `track`/`sector` is on the disk.
pub fn index(track: u8, sector: u8) -> Option<usize> {
    if !(1..=TRACKS).contains(&track) || sector >= sectors(track) {
        return None;
    }
    Some((1..track).map(|t| sectors(t) as usize).sum::<usize>() + sector as usize)
}

/// Track and sector of block number `index` of the D64 file.
pub fn place(index: usize) -> Option<(u8, u8)> {
    let mut left = index;
    for t in 1..=TRACKS {
        let n = sectors(t) as usize;
        if left < n {
            return Some((t, left as u8));
        }
        left -= n;
    }
    None
}

/// The drive's message: its number and where it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// 0 is OK, 1 "files scratched"; 20 to 29 are read and write errors, 26 is
    /// "write protect on", 66 "illegal track or sector", 70 "no channel", 74 "drive not ready".
    pub code: u8,
    pub track: u8,
    pub sector: u8,
    /// The whole message as the drive sent it, without the RETURN.
    pub text: Vec<u8>,
}

impl Status {
    pub fn ok(&self) -> bool {
        self.code < 20
    }

    /// Reads `NN,TEXT,TT,SS`; numbers that are missing count as 0.
    pub fn parse(text: &[u8]) -> Option<Status> {
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        let mut parts = text.split(|&c| c == b',');
        let num = |p: Option<&[u8]>| -> Option<u8> {
            let p = p?;
            let p: &[u8] = p.trim_ascii();
            if p.is_empty() || p.len() > 3 || !p.iter().all(u8::is_ascii_digit) {
                return None;
            }
            p.iter().try_fold(0u8, |n, d| n.checked_mul(10)?.checked_add(d - b'0'))
        };
        let code = num(parts.next())?;
        parts.next();
        let track = num(parts.next()).unwrap_or(0);
        let sector = num(parts.next()).unwrap_or(0);
        Some(Status { code, track, sector, text: text.to_vec() })
    }
}

/// Sends a command to channel 15. The drive carries it out when the bus is let go.
pub fn command(b: &mut dyn Bridge, device: u8, text: &[u8]) -> Result<(), Error> {
    b.listen(device, 15)?;
    let n = b.write(text);
    b.unlisten()?;
    match n? {
        // Nobody took the first byte: no drive has this number. (The LISTEN before it can't
        // tell: every drive that is on acknowledges what comes under ATN.)
        0 if !text.is_empty() => Err(Error::NoDevice),
        n if n != text.len() => Err(Error::Protocol),
        _ => Ok(()),
    }
}

/// Reads the drive's message from channel 15, up to its RETURN (a message read only in
/// part would give its rest to the next reader).
pub fn status(b: &mut dyn Bridge, device: u8) -> Result<Status, Error> {
    let text = message(b, device)?;
    Status::parse(&text).ok_or(Error::Protocol)
}

/// What channel 15 gives, up to its RETURN.
fn message(b: &mut dyn Bridge, device: u8) -> Result<Vec<u8>, Error> {
    b.talk(device, 15)?;
    let mut text = Vec::new();
    let r = loop {
        // In pieces of 16: `00, OK,00,00` with its RETURN is 13 bytes, and an XU1541 is left
        // alone for the time all the bytes asked for would take.
        let mut buf = [0u8; 16];
        let n = match b.read(&mut buf) {
            Ok(n) => n,
            Err(e) => break Err(e),
        };
        text.extend_from_slice(&buf[..n]);
        if n == 0 || text.last() == Some(&b'\r') || text.len() > 120 {
            break Ok(());
        }
    };
    b.untalk()?;
    r?;
    Ok(text)
}

/// Reads `n` bytes (1 to 255) of the drive's memory with `M-R`. They come on channel 15, where the
/// drive's message would, and a RETURN follows them as it follows every message there: `memrd`
/// leaves the channel at the end of its buffer (`ge15`), and `geterc` sends RETURN with EOI and sets
/// the message back to 00, OK (1541-rom-src/tst4.s; OpenCBM's `cbm_download` "skip the trailing
/// CR"). That RETURN is read here too, or the next message would be only that.
pub fn read_memory(b: &mut dyn Bridge, device: u8, address: u16, n: u8) -> Result<Vec<u8>, Error> {
    let [lo, hi] = address.to_le_bytes();
    command(b, device, &[b'M', b'-', b'R', lo, hi, n])?;
    b.talk(device, 15)?;
    let n = n as usize;
    let mut buf = alloc::vec![0u8; n + 1];
    let got = b.read(&mut buf);
    b.untalk()?;
    let got = got?;
    if got < n {
        return Err(Error::Protocol);
    }
    if got == n {
        // The last byte came with EOI and the RETURN on its own.
        message(b, device)?;
    }
    buf.truncate(n);
    Ok(buf)
}

/// Writes `data` into the drive's memory with `M-W`, 32 bytes a command (the drive's command
/// buffer holds 42; OpenCBM's `cbm_upload` takes 32 too).
pub fn write_memory(b: &mut dyn Bridge, device: u8, address: u16, data: &[u8]) -> Result<(), Error> {
    for (i, piece) in data.chunks(32).enumerate() {
        let [lo, hi] = (address + i as u16 * 32).to_le_bytes();
        let mut c = alloc::vec![b'M', b'-', b'W', lo, hi, piece.len() as u8];
        c.extend_from_slice(piece);
        command(b, device, &c)?;
    }
    Ok(())
}

/// Waits until the drive has done what the last command asked (a block read or written: the
/// motor, the head, the block), with a LISTEN that says nothing.
///
/// A 1541 at a job answers ATN only when it is done, so the LISTEN takes that long. A TALK
/// would wait as well, but **a TALK that goes wrong hangs an XU1541 for good**: its firmware
/// then waits for the drive to take the bus, without a time limit (`cbm_raw_write`, the
/// turnaround). And the moment a waiting byte goes wrong is the moment the drive becomes ready
/// (docs/c64-notes.md, "Fifth try"). A LISTEN that goes wrong is an error like any other. The
/// drive's code does nothing for a LISTEN without bytes (`cmdwat` is only set by a byte with
/// EOI, 1541-rom-src/tst2.s).
pub fn wait_ready(b: &mut dyn Bridge, device: u8) -> Result<(), Error> {
    b.listen(device, 15)?;
    b.unlisten()
}

/// Is drive `device` there? Only data can tell: every drive that is on acknowledges every byte under
/// ATN, whichever number it is for, and a TALK to a drive that isn't there waits for it forever (an
/// XU1541 then answers nothing until it is unplugged). So the drive must first take an `M-R`
/// command, as in OpenCBM's `cbm_identify`; only then is it asked to talk.
pub fn present(b: &mut dyn Bridge, device: u8) -> Result<bool, Error> {
    match read_memory(b, device, 0xff40, 2) {
        Ok(_) => Ok(true),
        Err(Error::NoDevice) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Is the disk write-protected (its notch covered)? Bit 4 of `$1C00`, port B of the drive's
/// second VIA, is 0 then: the drive's own test before it writes (`lcc.wrt.s`).
pub fn write_protected(b: &mut dyn Bridge, device: u8) -> Result<bool, Error> {
    Ok(read_memory(b, device, 0x1c00, 1)?[0] & 0x10 == 0)
}

/// `U1:2,0,18,3` and the like.
fn block_command(name: &[u8], track: u8, sector: u8) -> Vec<u8> {
    let mut c = name.to_vec();
    for (i, n) in [CHANNEL, 0, track, sector].into_iter().enumerate() {
        c.push(if i == 0 { b':' } else { b',' });
        if n >= 10 {
            c.push(b'0' + n / 10);
        }
        c.push(b'0' + n % 10);
    }
    c
}

/// A direct-access channel to one drive. Open it once, then read and write blocks.
pub struct Blocks {
    pub device: u8,
}

impl Blocks {
    /// Opens channel [`CHANNEL`] with the name `#`. The drive answers with its message:
    /// `70, NO CHANNEL` when its buffers are taken.
    ///
    /// First the command channel is closed, which closes every channel of a 1541 (`close.s`,
    /// `clsall`): a channel left open by whoever used the drive before (a C64 program, this
    /// code before a restart) would keep one of its few buffers, or the number 2 itself.
    pub fn open(b: &mut dyn Bridge, device: u8) -> Result<(Blocks, Status), Error> {
        b.close(device, 15)?;
        b.unlisten()?;
        b.open(device, CHANNEL)?;
        let n = b.write(b"#");
        b.unlisten()?;
        if n? != 1 {
            return Err(Error::Protocol);
        }
        let s = status(b, device)?;
        Ok((Blocks { device }, s))
    }

    /// Reads a block. When the drive reports an error, `buf` is all zeros: the drive left
    /// `U1` through its error routine (`cmderr`) before it set the buffer's pointer, so what
    /// the channel would give, and where its EOI comes, is undefined.
    pub fn read(&self, b: &mut dyn Bridge, track: u8, sector: u8, buf: &mut [u8; 256]) -> Result<Status, Error> {
        command(b, self.device, &block_command(b"U1", track, sector))?;
        wait_ready(b, self.device)?;
        let s = status(b, self.device)?;
        if !s.ok() {
            buf.fill(0);
            return Ok(s);
        }
        b.talk(self.device, CHANNEL)?;
        let n = b.read(buf);
        b.untalk()?;
        if n? != 256 {
            return Err(Error::Protocol);
        }
        Ok(s)
    }

    /// Writes a block.
    pub fn write(&self, b: &mut dyn Bridge, track: u8, sector: u8, data: &[u8; 256]) -> Result<Status, Error> {
        command(b, self.device, b"B-P:2,0")?;
        b.listen(self.device, CHANNEL)?;
        let n = b.write(data);
        b.unlisten()?;
        if n? != 256 {
            return Err(Error::Protocol);
        }
        command(b, self.device, &block_command(b"U2", track, sector))?;
        wait_ready(b, self.device)?;
        status(b, self.device)
    }

    pub fn close(self, b: &mut dyn Bridge) -> Result<(), Error> {
        b.close(self.device, CHANNEL)?;
        b.unlisten()
    }

    /// After a block failed on the way (not with a message of the drive): ends whatever the
    /// bus was in the middle of and opens the channel anew. The drive may still be talker, or
    /// have a half command; UNTALK and UNLISTEN end both. If the bus itself does not answer,
    /// it is reset first, which starts every drive again.
    pub fn recover(&self, b: &mut dyn Bridge) -> Result<Status, Error> {
        let calm = b.untalk().and_then(|()| b.unlisten());
        match calm {
            Ok(()) | Err(Error::NoDevice) => {}
            Err(Error::Gone) => return Err(Error::Gone),
            Err(_) => b.reset()?,
        }
        Blocks::open(b, self.device).map(|(_, s)| s)
    }
}

/// A file of a D64's directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Without the shifted spaces ($A0) that fill it to 16.
    pub name: Vec<u8>,
    /// The type byte: $81 SEQ, $82 PRG, $83 USR; bit 7 clear: not closed properly.
    pub kind: u8,
    /// Track and sector of its first block.
    pub start: (u8, u8),
    /// Blocks it says it has.
    pub blocks: u16,
}

/// Block `t`/`s` of a D64 image.
pub fn block_in(image: &[u8], track: u8, sector: u8) -> Option<&[u8]> {
    image.get(index(track, sector)? * 256..)?.get(..256)
}

/// The files of a D64 (the directory chain from 18/1), without the scratched ones.
pub fn directory(image: &[u8]) -> Vec<Entry> {
    let mut out = Vec::new();
    let (mut t, mut s) = (18, 1);
    for _ in 0..BLOCKS {
        let Some(b) = block_in(image, t, s) else { break };
        for e in b.chunks(32) {
            if e[2] == 0 {
                continue;
            }
            let name = &e[5..21];
            let len = name.iter().rposition(|&c| c != 0xa0).map_or(0, |i| i + 1);
            out.push(Entry { name: name[..len].to_vec(), kind: e[2], start: (e[3], e[4]), blocks: u16::from_le_bytes([e[30], e[31]]) });
        }
        if b[0] == 0 {
            break;
        }
        (t, s) = (b[0], b[1]);
    }
    out
}

/// The bytes of a file: its chain of blocks, 254 bytes each, the last as long as its link says.
pub fn file(image: &[u8], name: &[u8]) -> Option<Vec<u8>> {
    let e = directory(image).into_iter().find(|e| e.name == name)?;
    let mut out = Vec::new();
    let (mut t, mut s) = e.start;
    for _ in 0..BLOCKS {
        let b = block_in(image, t, s)?;
        if b[0] == 0 {
            out.extend_from_slice(b.get(2..=b[1] as usize)?);
            return Some(out);
        }
        out.extend_from_slice(&b[2..]);
        (t, s) = (b[0], b[1]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocks_of_a_disk_in_order() {
        assert_eq!(index(1, 0), Some(0));
        assert_eq!(index(18, 0), Some(357));
        assert_eq!(index(35, 16), Some(682));
        assert_eq!(index(35, 17), None);
        assert_eq!(index(0, 0), None);
        assert_eq!(index(36, 0), None);
        assert_eq!(index(18, 19), None);
        for i in 0..BLOCKS {
            let (t, s) = place(i).unwrap();
            assert_eq!(index(t, s), Some(i));
        }
        assert_eq!(place(BLOCKS), None);
        assert_eq!(D64_SIZE, 174_848);
    }

    #[test]
    fn the_commands_as_the_drive_reads_them() {
        assert_eq!(block_command(b"U1", 18, 3), b"U1:2,0,18,3");
        assert_eq!(block_command(b"U2", 1, 20), b"U2:2,0,1,20");
    }

    /// A disk with the directory in 18/1 and 18/4, and a file over two blocks.
    #[test]
    fn a_directory_and_a_file() {
        let mut img = alloc::vec![0u8; D64_SIZE as usize];
        let at = |t, s| index(t, s).unwrap() * 256;
        let mut entry = |t: u8, s: u8, slot: usize, name: &[u8], kind: u8, start: (u8, u8), blocks: u16| {
            let e = at(t, s) + slot * 32;
            img[e + 2] = kind;
            img[e + 3..e + 5].copy_from_slice(&[start.0, start.1]);
            img[e + 5..e + 21].fill(0xa0);
            img[e + 5..e + 5 + name.len()].copy_from_slice(name);
            img[e + 30..e + 32].copy_from_slice(&blocks.to_le_bytes());
        };
        entry(18, 1, 0, b"FIRST", 0x82, (17, 0), 2);
        entry(18, 1, 1, b"GONE", 0x00, (17, 5), 1);
        entry(18, 4, 0, b"LAST", 0x81, (19, 0), 1);
        img[at(18, 1)..][..2].copy_from_slice(&[18, 4]);
        img[at(18, 4)..][..2].copy_from_slice(&[0, 0xff]);
        img[at(17, 0)..][..2].copy_from_slice(&[17, 10]);
        img[at(17, 0) + 2..][..254].fill(1);
        img[at(17, 10)..][..5].copy_from_slice(&[0, 4, 2, 3, 4]);
        img[at(19, 0)..][..3].copy_from_slice(&[0, 2, 9]);
        let d = directory(&img);
        assert_eq!(d.iter().map(|e| e.name.as_slice()).collect::<Vec<_>>(), [&b"FIRST"[..], b"LAST"]);
        assert_eq!((d[0].kind, d[0].start, d[0].blocks), (0x82, (17, 0), 2));
        let f = file(&img, b"FIRST").unwrap();
        assert_eq!(f.len(), 254 + 3);
        assert_eq!(&f[254..], &[2, 3, 4]);
        assert_eq!(file(&img, b"LAST").unwrap(), [9]);
        assert_eq!(file(&img, b"GONE"), None);
    }

    #[test]
    fn messages() {
        let s = Status::parse(b"21,READ ERROR,18,03\r").unwrap();
        assert_eq!((s.code, s.track, s.sector, s.ok()), (21, 18, 3, false));
        assert!(Status::parse(b"00, OK,00,00\r").unwrap().ok());
        assert_eq!(Status::parse(b"73,CBM DOS V2.6 1541,00,00\r").unwrap().code, 73);
        assert_eq!(Status::parse(b"01, FILES SCRATCHED,02,00").unwrap().track, 2);
        assert_eq!(Status::parse(b""), None);
        assert_eq!(Status::parse(b"XX,WHAT"), None);
    }
}
