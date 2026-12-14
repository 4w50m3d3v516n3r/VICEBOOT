//! Card indexes on disk: relative files.

use c64_kernal::disk::{Error, check_name, error_of, numbers, selected, send_bytes, status_of};
use c64_kernal::file::{File, open_in};

use crate::channel::{receive, send};

/// A card index on disk: cards of the same size, with numbers from 1 on. Read or write any of them, without touching
/// the others.
///
/// An address list, a stock, high scores: in a normal [`File`] you would have to read everything from the beginning
/// to get at the last entry, and write everything anew to change one. Here the drive goes to card 250 directly. The C64
/// calls this a **relative file**, REL in the directory.
///
/// ```ignore
/// // 30 bytes per card. Makes the file if there is none.
/// let mut friends = drive::Records::open("friends", 30)?;
/// friends.write(7, b"Ada, London")?;
///
/// let mut card = [0; 30];
/// if friends.read(7, &mut card)? {
///     println!("{}", core::str::from_utf8(&card).unwrap_or("?"));
/// } else {
///     println!("Card 7 is empty");
/// }
/// friends.close()?;
/// # Ok::<(), disk::Error>(())
/// ```
///
/// # Good to know
///
/// - **Number 1 is the first one.** A 1541 can have 720 blocks in such a file, so the whole disk: 5,500 cards of 30 bytes.
/// - **Write the last card first** if you know how many there will be. The drive makes all cards up to it at once; that takes
///   a while, but then the room is yours, and each new card is fast.
/// - **The file grows only while nothing else is open** in the same drive. Otherwise `write` gives
///   [`Error::TooManyFiles`] for a card behind the last one, and changes nothing.
/// - **Open it first**, before any other file in the same drive: it needs three of a 1541's four buffers. Otherwise you
///   get [`Error::TooManyFiles`]. One normal file, a [`Directory`](crate::Directory) or [`Sectors`](crate::Sectors) fit
///   beside it, a second card index doesn't. With two drives, each can have its own.
/// - **A card that begins with the byte 255** (`$FF`) and has only zeros behind it counts as empty: so the drive
///   marks new ones. If you read only one byte of each card, all that begin with 255 look empty.
#[derive(Debug)]
pub struct Records {
    file: File,
    size: u8,
    /// The card of the last read or write, 0: none yet.
    last: u16,
    /// Something was written, and the drive may still have it only in its memory.
    written: bool,
    /// The last card was read or written to its end.
    ended: bool,
}

impl Records {
    /// Opens the card index with this name, or makes a new one. `size`: the bytes on a card, 1 to 254, but not 42, 58 or 63:
    /// as characters these are `*`, `:` and `?`, and a 1541 takes them for a part of the name.
    ///
    /// [`Error::RecordSize`]: there is a file with this name, but its cards have another size.
    /// [`Error::WrongType`]: it isn't a card index.
    /// [`Error::TooManyFiles`]: something is open in this drive already.
    ///
    /// ```ignore
    /// let mut stock = drive::Records::open("stock", 64)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn open(name: &str, size: u8) -> Result<Records, Error> {
        assert!(size >= 1 && size <= 254, "Records::open: a card can have 1 to 254 bytes");
        assert!(!matches!(size, 42 | 58 | 63), "Records::open: a 1541 can't make cards of 42, 58 or 63 bytes. Take one byte more");
        check_name(name, false)?;
        // A 1541 that runs out of buffers in the middle of this hangs later, at the next directory.
        if open_in(selected()) != 0 {
            return Err(Error::TooManyFiles);
        }
        match File::special(b"", name, &[b',', b'L', b',', size]) {
            Ok(file) => Ok(Records { file, size, last: 0, written: false, ended: false }),
            // "Record not present": so the 1541 says that it has compared the sizes.
            Err(Error::Drive(50)) => Err(Error::RecordSize),
            Err(e) => Err(e),
        }
    }

    /// Reads card `number` into `buffer`. `false`: nobody has written it yet; then the buffer has only zeros.
    ///
    /// What is missing at the end of a card is filled with zeros. If the buffer is smaller than the card, you get its
    /// beginning.
    ///
    /// ```ignore
    /// let mut scores = drive::Records::open("scores", 4)?;
    /// let mut score = [0; 4];
    /// for number in 1..=10 {
    ///     if scores.read(number, &mut score)? {
    ///         println!("{number}: {}", u32::from_le_bytes(score));
    ///     }
    /// }
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn read(&mut self, number: u16, buffer: &mut [u8]) -> Result<bool, Error> {
        let (device, channel) = self.file.place();
        let mut n = 0;
        if !buffer.is_empty() && self.go_to(number)? {
            let most = buffer.len().min(self.size as usize);
            n = match receive(device, channel, buffer.get_mut(..most).unwrap_or(&mut [])) {
                Ok(n) => n,
                Err(e) => return Err(status_of(device).err().unwrap_or(e)),
            };
            self.ended = n < most || n == self.size as usize;
            if n == 1 && buffer.first() == Some(&0xFF) {
                n = 0;
            }
        }
        for b in buffer.iter_mut().skip(n) {
            *b = 0;
        }
        Ok(n != 0)
    }

    /// Writes card `number`. If it is the first with such a high number, the file grows.
    ///
    /// `data` can be shorter than a card: the rest becomes zeros. Longer: the program stops.
    ///
    /// [`Error::DiskFull`]: there is no room for this number; everything else is as before.
    /// [`Error::TooManyFiles`]: the file has to grow for this number, and something else is open in this drive.
    ///
    /// ```ignore
    /// let mut scores = drive::Records::open("scores", 4)?;
    /// scores.write(1, &1000u32.to_le_bytes())?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn write(&mut self, number: u16, data: &[u8]) -> Result<(), Error> {
        assert!(data.len() <= self.size as usize, "Records::write: this is longer than a card. Open the file with bigger ones");
        let (device, channel) = self.file.place();
        // Behind the last card: the drive says so, and makes it when the data comes. With another file open, a 1541 has too
        // few buffers for that: it damages the file or reports strange errors.
        if !self.go_to(number)? && open_in(device) > 1 {
            return Err(Error::TooManyFiles);
        }
        (self.written, self.ended) = (true, true);
        send(device, channel, if data.is_empty() { &[0] } else { data });
        match numbers(device)?[0] {
            // "File too large": for what is free on the disk.
            52 => Err(Error::DiskFull),
            n => error_of(n),
        }
    }

    /// For how many cards the file has room now. That can be a few more than the highest number written, because the file
    /// consists of whole blocks.
    ///
    /// The drive doesn't know it, so this function tries numbers, for some seconds (4.5 with 150 cards). Better write the number of your
    /// cards onto card 1.
    ///
    /// ```ignore
    /// let mut friends = drive::Records::open("friends", 30)?;
    /// println!("room for {}", friends.room()?);
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn room(&mut self) -> Result<u16, Error> {
        // `low` is there, or 0; `high` isn't.
        let (mut low, mut high) = (0, 1u16);
        while high < 0x8000 && self.go_to(high)? {
            low = high;
            high *= 2;
        }
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            if self.go_to(middle)? { low = middle } else { high = middle }
        }
        Ok(low)
    }

    /// The bytes on a card.
    ///
    /// ```ignore
    /// let friends = drive::Records::open("friends", 30)?;
    /// println!("{} bytes", friends.size()); // 30
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn size(&self) -> u8 {
        self.size
    }

    /// Closes the file and says whether everything is on the disk.
    ///
    /// ```ignore
    /// let mut friends = drive::Records::open("friends", 30)?;
    /// friends.write(1, b"Grace, New York")?;
    /// friends.close()?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn close(self) -> Result<(), Error> {
        self.file.close()
    }

    /// For `c64-data`: goes to a card without reading it. If it is in another block, the drive writes what it has in its
    /// memory. `false`: there is no such card yet.
    #[doc(hidden)]
    pub fn turn_to(&mut self, number: u16) -> Result<bool, Error> {
        self.go_to(number)
    }

    /// `false`: there is no such card yet.
    fn go_to(&mut self, number: u16) -> Result<bool, Error> {
        assert!(number >= 1, "Records: the first card has the number 1");
        // The bug for which relative files are known (docs/c64-notes.md). The drive has two blocks in its memory, and
        // thinks that the second one follows the first. That is wrong when it has gone from a changed block to the next: then
        // it gives and changes wrong cards. Going back to the last card makes it load both again.
        if self.written && self.at_border() {
            if self.size == 254 {
                // Each card is a block. Then going to the new one twice is enough, and saves reading two blocks. On the last card
                // and the next one, the drive doesn't load anything.
                self.send_number(number);
                self.written = number.wrapping_sub(self.last) <= 1;
            } else {
                self.send_number(self.last);
                // If the last card wasn't read to its end, the drive may still be in the same block, and loads nothing.
                self.written = !self.ended;
            }
        }
        (self.last, self.ended) = (number, false);
        self.send_number(number);
        match numbers(self.file.place().0)?[0] {
            50 => Ok(false),
            n => error_of(n).map(|()| true),
        }
    }

    fn send_number(&self, number: u16) {
        let (device, channel) = self.file.place();
        let [low, high] = number.to_le_bytes();
        send_bytes(device, &[b'P', 0x60 | channel, low, high, 1]);
    }

    /// Does the last card reach the end of its block? A block has 254 bytes.
    fn at_border(&self) -> bool {
        // 254 cards are whole blocks, and 253 * 254 fits into 16 bits.
        let start = self.last.wrapping_sub(1) % 254 * self.size as u16 % 254;
        start + self.size as u16 >= 254
    }
}
