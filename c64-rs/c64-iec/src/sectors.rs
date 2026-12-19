//! Single blocks of a disk.

use c64_kernal::disk::{Error, error_of, numbers, send_bytes, status_of};
use c64_kernal::file::File;

use crate::channel::{receive, send};
use crate::{Kind, kind};

/// The blocks of a disk, without files: for disk tools, and for programs with an order of their own.
///
/// A disk has rings, the **tracks**, and each one has **sectors** of 256 bytes. On a 1541 there are 35 tracks, from 1 on,
/// with 21 sectors outside and 17 inside, from 0 on. Track 18 has the directory.
///
/// ```ignore
/// // The disk's name stands in track 18, sector 0, from byte 144 on.
/// let mut block = [0; 256];
/// drive::Sectors::open()?.read(18, 0, &mut block)?;
/// # Ok::<(), disk::Error>(())
/// ```
///
/// **Careful:** [`write`](Self::write) asks nobody. If a file is there, it is damaged. Take blocks with
/// [`allocate`](Self::allocate) first, or use a disk of your own.
///
/// While it is open, it needs one of the drive's few buffers: two files or a [`Records`](crate::Records) fit beside it.
///
/// It works with the drive's commands for single blocks: `U1` reads a block into the drive's buffer, `U2` writes it,
/// `B-A` and `B-F` take and give back a block in the disk's list of free blocks (the BAM, on the directory's track).
#[derive(Debug)]
pub struct Sectors {
    file: File,
    directory: u8,
}

/// A command with up to four numbers.
struct Command {
    text: [u8; 20],
    n: usize,
}

impl Command {
    fn new(name: &[u8], numbers: &[u8]) -> Command {
        let mut c = Command { text: [0; 20], n: 0 };
        for b in name {
            c.push(*b);
        }
        for n in numbers {
            c.push(b' ');
            if *n >= 100 {
                c.push(b'0' + n / 100);
            }
            c.push(b'0' + n / 10 % 10);
            c.push(b'0' + n % 10);
        }
        c
    }

    fn push(&mut self, b: u8) {
        if let Some(to) = self.text.get_mut(self.n) {
            *to = b;
            self.n += 1;
        }
    }

    #[inline(never)]
    fn send(&self, device: u8) {
        send_bytes(device, self.text.get(..self.n).unwrap_or(&[]));
    }
}

impl Sectors {
    /// Gets ready to work with the blocks of the disk in the [selected](c64_kernal::disk::select) drive: it opens a
    /// buffer in the drive (the file `#`), and finds out with [`kind`](crate::kind) which track has the directory (18,
    /// on a 1581 40), a quarter of a second.
    ///
    /// [`Error::TooManyFiles`] if the drive has no buffer left, [`Error::NoDrive`] if it isn't there.
    ///
    /// ```ignore
    /// let mut sectors = drive::Sectors::open()?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn open() -> Result<Sectors, Error> {
        let file = File::special(b"#", "", b"")?;
        let directory = if kind(file.place().0)? == Kind::C1581 { 40 } else { 18 };
        Ok(Sectors { file, directory })
    }

    /// Reads a block, in about a second: the drive reads it into its buffer, then sends the 256 bytes.
    /// [`Error::NoSuchBlock`]: the disk has no such track or sector. [`Error::ReadError`]: the block can't be read.
    ///
    /// ```ignore
    /// let mut sectors = drive::Sectors::open()?;
    /// let mut block = [0; 256];
    /// sectors.read(1, 0, &mut block)?;
    /// println!("begins with {:?}", &block[..4]);
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn read(&mut self, track: u8, sector: u8, block: &mut [u8; 256]) -> Result<(), Error> {
        let (device, channel) = self.file.place();
        Command::new(b"U1", &[channel, 0, track, sector]).send(device);
        self.result()?;
        match receive(device, channel, block) {
            Ok(256) => Ok(()),
            _ => Err(status_of(device).err().unwrap_or(Error::ReadError)),
        }
    }

    /// Writes a block, whatever was there: the 256 bytes go into the drive's buffer, then the drive writes it to the
    /// disk. It doesn't mark the block as used: [`allocate`](Self::allocate) does.
    ///
    /// [`Error::NoSuchBlock`]: the disk has no such track or sector. [`Error::WriteProtected`]: the disk is
    /// write-protected.
    ///
    /// ```ignore
    /// let mut sectors = drive::Sectors::open()?;
    /// let (track, sector) = sectors.allocate(1, 0)?;
    /// sectors.write(track, sector, &[0x55; 256])?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn write(&mut self, track: u8, sector: u8, block: &[u8; 256]) -> Result<(), Error> {
        let (device, channel) = self.file.place();
        Command::new(b"B-P", &[channel, 0]).send(device);
        status_of(device)?;
        send(device, channel, block);
        Command::new(b"U2", &[channel, 0, track, sector]).send(device);
        self.result()
    }

    /// Takes this block, or the next free one behind it, so that no file will be put there. Gives track and
    /// sector of the one you got.
    ///
    /// [`Error::DiskFull`]: none is free from there on. The track with the directory is left out.
    ///
    /// `disk::command("v")` ("validate") gives all blocks back that belong to no file: tell people not to
    /// use it on your disk.
    ///
    /// ```ignore
    /// let mut sectors = drive::Sectors::open()?;
    /// let (track, sector) = sectors.allocate(1, 0)?; // from the beginning of the disk
    /// println!("mine: {track}, {sector}");
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn allocate(&mut self, track: u8, sector: u8) -> Result<(u8, u8), Error> {
        let device = self.file.place().0;
        let (mut track, mut sector) = (track, sector);
        loop {
            if track == self.directory {
                (track, sector) = (track + 1, 0);
            }
            Command::new(b"B-A", &[0, track, sector]).send(device);
            match numbers(device)? {
                // "No block", and the next one that is free; 0: none.
                [65, 0, _] => return Err(Error::DiskFull),
                [65, t, s] => (track, sector) = (t, s),
                [66, ..] => return Err(Error::NoSuchBlock),
                [n, ..] => return error_of(n).map(|()| (track, sector)),
            }
        }
    }

    /// Gives a block back, from [`allocate`](Self::allocate).
    ///
    /// ```ignore
    /// let mut sectors = drive::Sectors::open()?;
    /// let (track, sector) = sectors.allocate(1, 0)?;
    /// sectors.free(track, sector)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn free(&mut self, track: u8, sector: u8) -> Result<(), Error> {
        Command::new(b"B-F", &[0, track, sector]).send(self.file.place().0);
        self.result()
    }

    /// Ends the work. Only then, the list of free blocks is on the disk, with the changes of
    /// [`allocate`](Self::allocate) and [`free`](Self::free). Without `close`, it is closed when the variable goes away,
    /// and an error is lost.
    ///
    /// ```ignore
    /// let mut sectors = drive::Sectors::open()?;
    /// sectors.allocate(1, 0)?;
    /// sectors.close()?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn close(self) -> Result<(), Error> {
        self.file.close()
    }

    fn result(&self) -> Result<(), Error> {
        match numbers(self.file.place().0)?[0] {
            66 | 67 => Err(Error::NoSuchBlock),
            n => error_of(n),
        }
    }
}
