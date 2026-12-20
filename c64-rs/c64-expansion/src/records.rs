//! Many values of one type in a region, by number: [`Records`].

use core::marker::PhantomData;
use core::mem::{MaybeUninit, size_of};

use crate::Region;

/// A list of values of one type in an expansion: appended, read and changed by their number, 0 on. Thousands of rows
/// for a list, the entries of a high-score table, the words of a dictionary: none of them takes the C64's own memory.
///
/// ```ignore
/// #[derive(Clone, Copy)]
/// struct Score {
///     name: [u8; 8],
///     points: u32,
/// }
///
/// let mut found = expansion::find().expect("an expansion");
/// let mut scores: expansion::Records<Score> = expansion::Records::new(found.claim("scores", 64 * 1024)?);
/// scores.push(&Score { name: *b"HAL     ", points: 9000 });
/// let best = scores.get(0);
/// # Ok::<(), expansion::Error>(())
/// ```
///
/// A record is the value's bytes, `size_of::<T>()` of them, one after the other in the region: record `n` lies at
/// `n * size_of::<T>()`. So reading one is a single copy: with an REU about 720 cycles plus one a byte, with a GeoRAM
/// 1,460 plus 16 a byte ([how long it takes](Region#how-long-it-takes)).
///
/// **The list starts empty in each program**, also if the region still holds records from before a reset: those could
/// be of another type, and Rust must never see a value made of bytes that aren't one. For data that outlives the
/// program, write it to a disk (or the RAM disk).
///
/// `T` is plain data: numbers, arrays, `Copy` structures of them. A reference or a pointer in it would come back as
/// the same address, which is only right while the program runs.
pub struct Records<T: Copy> {
    region: Region,
    len: u32,
    of: PhantomData<T>,
}

impl<T: Copy> Records<T> {
    /// An empty list in `region`, with room for `region.len() / size_of::<T>()` records.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let words: expansion::Records<[u8; 16]> = expansion::Records::new(found.claim("words", 256 * 1024)?);
    /// assert_eq!(words.room(), 16384);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics if `T` has no bytes, or more than 65,535.
    pub fn new(region: Region) -> Records<T> {
        assert!(size_of::<T>() > 0 && size_of::<T>() <= 0xFFFF, "expansion::Records: a record of 1 to 65,535 bytes");
        Records { region, len: 0, of: PhantomData }
    }

    /// How many records there are.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// numbers.push(&64);
    /// assert_eq!(numbers.len(), 1);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn len(&self) -> u32 {
        self.len
    }

    /// Whether there are none.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// assert!(numbers.is_empty());
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// How many records the region holds.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// assert_eq!(numbers.room(), 512);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn room(&self) -> u32 {
        self.region.len() / size_of::<T>() as u32
    }

    /// Adds a record at the end, and gives its number. `None` if the region is full.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// assert_eq!(numbers.push(&1541), Some(0));
    /// assert_eq!(numbers.push(&1571), Some(1));
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn push(&mut self, value: &T) -> Option<u32> {
        let n = self.len;
        if n >= self.room() {
            return None;
        }
        self.put(n, value);
        self.len = n + 1;
        Some(n)
    }

    /// Record `n`; `None` if there is none of that number.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// numbers.push(&1541);
    /// assert_eq!(numbers.get(0), Some(1541));
    /// assert_eq!(numbers.get(1), None);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn get(&self, n: u32) -> Option<T> {
        if n >= self.len {
            return None;
        }
        // Zeroed first: then all of its bytes, also those between the fields, are bytes Rust may write through a slice.
        let mut value = MaybeUninit::<T>::zeroed();
        // SAFETY: `value` has `size_of::<T>()` bytes, all of them written (zeroed).
        let bytes = unsafe { core::slice::from_raw_parts_mut(value.as_mut_ptr() as *mut u8, size_of::<T>()) };
        self.region.read(self.at(n), bytes);
        // SAFETY: record `n` holds the bytes of a `T` that this program wrote (`push`, `set`): the list starts empty
        // in each program, and only those two write.
        Some(unsafe { value.assume_init() })
    }

    /// Changes record `n`. `false` if there is none of that number.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// numbers.push(&1540);
    /// numbers.set(0, &1541);
    /// assert_eq!(numbers.get(0), Some(1541));
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn set(&mut self, n: u32, value: &T) -> bool {
        if n >= self.len {
            return false;
        }
        self.put(n, value);
        true
    }

    /// Forgets all records: the list is empty again.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
    /// numbers.push(&64);
    /// numbers.clear();
    /// assert!(numbers.is_empty());
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn clear(&mut self) {
        self.len = 0;
    }

    fn at(&self, n: u32) -> u32 {
        n * size_of::<T>() as u32
    }

    /// Through `stash` from the value's address: a slice of its bytes could include the unwritten ones between fields.
    fn put(&self, n: u32, value: &T) {
        self.region.stash(self.at(n), value as *const T as u16, size_of::<T>() as u16);
    }
}
