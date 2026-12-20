//! Bank switching: many parts of a region, one at a time in a window of the C64's memory.

use crate::Region;

/// Bank switching: a region cut into equal **banks**, and a **window** in the C64's memory that shows one of them.
///
/// The program works in the window as in any memory. [`switch`](Banks::switch) puts the window's bank back into the
/// expansion (if it was changed) and brings another one in. With an REU, a bank of 4 KB moves in about 5,000 cycles each
/// way, a quarter of a picture; with a GeoRAM in 66,000, three pictures: levels of a game, pages of a long text,
/// screens of a program.
///
/// ```ignore
/// let mut found = expansion::find().expect("an expansion");
/// let region = found.claim("levels", 16 * 4096)?;
/// // 16 levels of 4 KB, one at a time at $C000.
/// let mut levels = expansion::Banks::new(region, 0xC000, 4096);
/// levels.switch(3);
/// let first = unsafe { core::ptr::read_volatile(0xC000 as *const u8) };
/// # Ok::<(), expansion::Error>(())
/// ```
///
/// The window is the program's memory: the address must not lie in the program itself or its stack (`mem::claim`
/// gives free memory). Writing into the window doesn't tell `Banks` anything: call [`changed`](Banks::changed) after,
/// so that `switch` puts it back; without it the bank in the expansion stays as it was, which is faster for banks that
/// are only read.
pub struct Banks {
    region: Region,
    window: u16,
    size: u16,
    /// The bank in the window, `u16::MAX` for none.
    shown: u16,
    changed: bool,
}

impl Banks {
    /// Banks of `size` bytes in `region`, shown at `window` in the C64's memory. Nothing is in the window yet:
    /// [`switch`](Banks::switch) brings the first bank.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let pages = expansion::Banks::new(found.claim("text", 64 * 1024)?, 0x8000, 8192);
    /// assert_eq!(pages.count(), 8);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics if `size` is 0, if the region is shorter than one bank, or if the window runs past `$FFFF`, or lies in
    /// the program, its stack or the first 512 bytes.
    pub fn new(region: Region, window: u16, size: u16) -> Banks {
        assert!(size > 0 && region.len() >= size as u32, "expansion::Banks::new: the region must hold at least one bank, and a bank at least one byte");
        assert!(window as u32 + size as u32 <= 0x1_0000, "expansion::Banks::new: the window runs past the last address, $FFFF");
        c64_mem::check_target(window, size);
        Banks { region, window, size, shown: u16::MAX, changed: false }
    }

    /// How many banks the region holds (at most 65,535).
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let banks = expansion::Banks::new(found.claim("text", 64 * 1024)?, 0x8000, 4096);
    /// println!("{} banks", banks.count());
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn count(&self) -> u16 {
        (self.region.len() / self.size as u32).min(0xFFFF) as u16
    }

    /// Shows bank `n` in the window. The bank that was there goes back into the expansion first, if
    /// [`changed`](Banks::changed) was called for it. Switching to the bank that is shown does nothing.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let mut banks = expansion::Banks::new(found.claim("text", 64 * 1024)?, 0x8000, 4096);
    /// banks.switch(0);
    /// mem::ram_write(0x8000, b'A');
    /// banks.changed();
    /// banks.switch(1); // bank 0, with its 'A', goes back first
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics if `n` is not below [`count`](Banks::count).
    pub fn switch(&mut self, n: u16) {
        assert!(n < self.count(), "expansion::Banks::switch: there is no bank with that number");
        if n == self.shown {
            return;
        }
        self.keep();
        self.region.fetch(n as u32 * self.size as u32, self.window, self.size);
        self.shown = n;
    }

    /// The bank in the window, or `None` before the first [`switch`](Banks::switch).
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let mut banks = expansion::Banks::new(found.claim("text", 8192)?, 0x8000, 4096);
    /// banks.switch(1);
    /// assert_eq!(banks.shown(), Some(1));
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn shown(&self) -> Option<u16> {
        if self.shown == u16::MAX { None } else { Some(self.shown) }
    }

    /// Says that the program has written into the window: [`switch`](Banks::switch) and [`keep`](Banks::keep) put the
    /// bank back into the expansion.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let mut banks = expansion::Banks::new(found.claim("text", 8192)?, 0x8000, 4096);
    /// banks.switch(0);
    /// mem::ram_write(0x8001, 7);
    /// banks.changed();
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn changed(&mut self) {
        self.changed = true;
    }

    /// Puts the bank in the window back into the expansion now, if it was changed, and keeps showing it. Call it before
    /// the program ends, or before somebody else reads the region.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let mut banks = expansion::Banks::new(found.claim("text", 8192)?, 0x8000, 4096);
    /// banks.switch(0);
    /// mem::ram_write(0x8000, 1);
    /// banks.changed();
    /// banks.keep();
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn keep(&mut self) {
        if self.changed && self.shown != u16::MAX {
            self.region.stash(self.shown as u32 * self.size as u32, self.window, self.size);
        }
        self.changed = false;
    }
}
