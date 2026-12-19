//! What is on a disk.

use core::fmt;

use c64_kernal::disk::{Error, check_name};
use c64_kernal::file::File;
use c64_kernal::petscii;

/// The list of the files on a disk, one after the other: what `LOAD"$",8` shows in BASIC, as data for your program.
///
/// The drive sends the directory as if it were a BASIC program, a line for each file; `Directory` reads it a line at
/// a time with [`next`](Directory::next), 32 bytes at a time, so it needs the same small piece of your memory for any
/// number of files. It is an open file in the drive meanwhile: one of the three a 1541 has room for.
///
/// ```ignore
/// let mut directory = drive::Directory::open()?;
/// println!("On the disk \"{}\":", directory.title());
/// while let Some(file) = directory.next()? {
///     println!("{:3} {} {}", file.blocks, file.name, file.kind);
/// }
/// println!("{} blocks free", directory.free_blocks());
/// # Ok::<(), disk::Error>(())
/// ```
///
/// While it is open, don't open or delete files in the same drive: the disk's order can change under it. Let the list
/// end (or the variable go away), and then do what it was for.
pub struct Directory {
    file: File,
    buffer: [u8; 32],
    at: u8,
    n: u8,
    title: Name,
    free: u16,
    over: bool,
}

/// One file in a [`Directory`], from [`Directory::next`]: what its line in the directory says.
///
/// ```ignore
/// let mut directory = drive::Directory::open()?;
/// while let Some(file) = directory.next()? {
///     if file.kind == drive::FileKind::Seq && file.finished {
///         println!("A text: {}", file.name);
///     } else if file.blocks > 100 && !file.locked {
///         println!("{} is big, and can be deleted", file.name);
///     }
/// }
/// # Ok::<(), disk::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// What it is called. [`Name::as_str`] gives it to [`File::open`](c64_kernal::file::File::open) and the others.
    pub name: Name,
    /// What kind of file it is.
    pub kind: FileKind,
    /// Its size in blocks of 254 bytes, as the directory says.
    pub blocks: u16,
    /// `false`: it has a `*` in the directory, because it is open or was never closed. See
    /// [`Error::Unfinished`](c64_kernal::disk::Error::Unfinished).
    pub finished: bool,
    /// It has a `<` in the directory: the drive doesn't delete it.
    pub locked: bool,
}

/// The kind of a file in a [`Directory`]. It is only a name for what is inside; `Rel` is the one that the drive treats
/// differently. Print it with `{}` for the three letters the directory shows, such as `PRG`.
///
/// ```ignore
/// use c64::drive::FileKind;
/// let what = |kind| match kind {
///     FileKind::Prg => "a program",
///     FileKind::Seq => "a text or data",
///     FileKind::Rel => "a card index",
///     FileKind::Usr => "somebody's own",
///     FileKind::Del => "a line, only to look at",
///     FileKind::Other => "a folder perhaps",
/// };
/// println!("{}", what(FileKind::Prg));
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// `PRG`: programs, and what [`file::save`](c64_kernal::file::save) writes.
    Prg,
    /// `SEQ`: texts and data, from [`File::create`](c64_kernal::file::File::create).
    Seq,
    /// `REL`: records of the same size, a card index ([`Records`](crate::Records)).
    Rel,
    /// `USR`: whatever its program wants.
    Usr,
    /// `DEL`: nothing; people draw lines in directories with them.
    Del,
    /// Anything else: partitions of a 1581 (`CBM`), folders of an SD2IEC (`DIR`).
    Other,
}

impl fmt::Display for FileKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            FileKind::Prg => "PRG",
            FileKind::Seq => "SEQ",
            FileKind::Rel => "REL",
            FileKind::Usr => "USR",
            FileKind::Del => "DEL",
            FileKind::Other => "???",
        })
    }
}

/// The same text.
impl fmt::Debug for FileKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The name of a file or a disk, up to 16 characters, from a [`Directory`]. Print it, or give
/// [`as_str`](Self::as_str) to a function. `{:16}` fills it up with spaces, for columns.
///
/// It is kept in the `Name` itself, 17 bytes, so an [`Entry`] can live on after the directory is closed.
///
/// ```ignore
/// let mut directory = drive::Directory::matching("level*")?;
/// if let Some(first) = directory.next()? {
///     drop(directory);
///     let mut level = File::open(first.name.as_str())?;
/// }
/// # Ok::<(), disk::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    text: [u8; 16],
    len: u8,
}

impl Name {
    /// The name for functions such as [`File::open`](c64_kernal::file::File::open).
    ///
    /// Graphics characters have become `?`, and letters typed with SHIFT capitals; files with those can be
    /// listed, but not opened by this name.
    ///
    /// ```ignore
    /// let mut directory = drive::Directory::open()?;
    /// while let Some(file) = directory.next()? {
    ///     if file.name.as_str().starts_with("level") {
    ///         println!("{}", file.name);
    ///     }
    /// }
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn as_str(&self) -> &str {
        // SAFETY: only the characters from ' ' to '~' get in (`push`). Checking again would cost 1 KB.
        unsafe { core::str::from_utf8_unchecked(self.text.get(..self.len as usize).unwrap_or(&[])) }
    }

    fn push(&mut self, c: u8) {
        if let Some(to) = self.text.get_mut(self.len as usize) {
            *to = petscii::to_ascii(c).filter(|c| (b' '..=b'~').contains(c)).unwrap_or(b'?');
            self.len += 1;
        }
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())?;
        // `{:16}`. Rust's own `pad` counts characters, for 1 KB.
        for _ in self.len as usize..f.width().unwrap_or(0) {
            f.write_str(" ")?;
        }
        Ok(())
    }
}

/// The same text.
impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Directory {
    /// The whole directory of the disk in the [selected](c64_kernal::disk::select) drive. It opens it and reads its first
    /// line, the disk's [`title`](Directory::title); [`next`](Directory::next) gives the files.
    ///
    /// [`Error::NoDrive`] if the drive isn't there; others as for [`File::open`](c64_kernal::file::File::open), and
    /// [`Error::ReadError`] if there is no directory to read.
    ///
    /// ```ignore
    /// let mut directory = drive::Directory::open()?;
    /// let mut n = 0;
    /// while directory.next()?.is_some() {
    ///     n += 1;
    /// }
    /// println!("{n} files");
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn open() -> Result<Directory, Error> {
        Self::matching("*")
    }

    /// Only the files whose name begins like this: `"level*"`. The drive chooses, so this is faster than the whole
    /// list. Without `*`, only the file with exactly this name.
    ///
    /// [`Error::BadName`] for a name that isn't allowed (`?` is one of them); other errors as for
    /// [`open`](Directory::open).
    ///
    /// ```ignore
    /// let mut levels = drive::Directory::matching("level*")?;
    /// while let Some(level) = levels.next()? {
    ///     println!("{}", level.name);
    /// }
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn matching(name: &str) -> Result<Directory, Error> {
        check_name(name, true)?;
        let empty = Name { text: [0; 16], len: 0 };
        let mut d = Directory { file: File::directory(name)?, buffer: [0; 32], at: 0, n: 0, title: empty, free: 0, over: false };
        // It comes as a BASIC program: its address, then lines. The first one has the disk's name.
        d.byte()?;
        d.byte()?;
        match d.line()? {
            Some(mut e) => {
                // The drive fills it up to 16.
                while e.name.as_str().ends_with(' ') {
                    e.name.len -= 1;
                }
                d.title = e.name;
            }
            None => return Err(Error::ReadError),
        }
        Ok(d)
    }

    /// The next file, `None` at the end, and also after that. The files come in the order of the directory on the disk.
    ///
    /// Each call reads the next line from the drive, over the serial bus: interrupts stop again and again meanwhile (see
    /// "Good to know" in [`file`](c64_kernal::file)). [`Error::ReadError`] if the disk or the cable fails.
    ///
    /// ```ignore
    /// let mut directory = drive::Directory::open()?;
    /// while let Some(file) = directory.next()? {
    ///     println!("{}", file.name);
    /// }
    /// # Ok::<(), disk::Error>(())
    /// ```
    // Not an Iterator: `?` in the loop's head is shorter than a match inside.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<Entry>, Error> {
        if self.over {
            return Ok(None);
        }
        let e = self.line()?;
        self.over = e.is_none();
        Ok(e)
    }

    /// The disk's name, as its directory's first line shows it, without the spaces at its end.
    ///
    /// ```ignore
    /// println!("This is \"{}\"", drive::Directory::open()?.title());
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn title(&self) -> Name {
        self.title
    }

    /// How many blocks of 254 bytes are free. The drive says it at the end of the list: before, this is 0.
    /// [`disk::free_blocks`](c64_kernal::disk::free_blocks) is for those who want only this.
    ///
    /// ```ignore
    /// let mut directory = drive::Directory::open()?;
    /// while directory.next()?.is_some() {}
    /// println!("{} blocks free", directory.free_blocks());
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn free_blocks(&self) -> u16 {
        self.free
    }

    fn byte(&mut self) -> Result<Option<u8>, Error> {
        if self.at == self.n {
            self.at = 0;
            self.n = self.file.read(&mut self.buffer)? as u8;
            if self.n == 0 {
                return Ok(None);
            }
        }
        let b = self.buffer.get(self.at as usize).copied();
        self.at += 1;
        Ok(b)
    }

    /// Two bytes that aren't both 0, the number, `"NAME"  PRG`, 0. `None`: the last line, or the end.
    #[inline(never)]
    fn line(&mut self) -> Result<Option<Entry>, Error> {
        let mut head = [0; 4];
        for b in &mut head {
            match self.byte()? {
                Some(c) => *b = c,
                None => return Ok(None),
            }
        }
        let [_, link, low, high] = head;
        if link == 0 {
            return Ok(None);
        }
        let mut e = Entry {
            name: Name { text: [0; 16], len: 0 },
            kind: FileKind::Other,
            blocks: u16::from_le_bytes([low, high]),
            finished: true,
            locked: false,
        };
        // 0: before the name. 1: in it. 2: behind it. 3: after the kind's first letter.
        let mut part = 0;
        while let Some(c) = self.byte()?.filter(|c| *c != 0) {
            match part {
                0 | 1 if c == b'"' => part += 1,
                1 => e.name.push(c),
                2 if c == b'*' => e.finished = false,
                2 if c != b' ' => {
                    e.kind = match c {
                        b'P' => FileKind::Prg,
                        b'S' => FileKind::Seq,
                        b'R' => FileKind::Rel,
                        b'U' => FileKind::Usr,
                        b'D' => FileKind::Del,
                        _ => FileKind::Other,
                    };
                    part = 3;
                }
                3 => e.locked |= c == b'<',
                _ => {}
            }
        }
        if part == 0 {
            // "BLOCKS FREE."
            self.free = e.blocks;
            return Ok(None);
        }
        Ok(Some(e))
    }
}
