//! Variables in the zero page ($00–$FF), placed by the linker.

use core::cell::UnsafeCell;

/// A variable in the zero page, defined with [`zero_page!`](crate::zero_page).
///
/// Read and change it with [`get`](ZeroPage::get) and [`set`](ZeroPage::set), from anywhere in
/// the program, without `unsafe`. Also the right kind of variable to share with an
/// interrupt handler: the compiler really reads and writes it every time.
///
/// A value of more than one byte isn't read in one go. If an interrupt handler changes
/// it, put [`without_irqs`](crate::without_irqs) around it in the main program.
///
/// (One `lda $zp` or `sta $zp` per byte: 3 cycles, 2 bytes of code.)
///
/// ```ignore
/// zero_page! { static LIVES: u8 = 3; }
///
/// LIVES.set(LIVES.get() - 1);
/// if LIVES.get() == 0 {
///     println!("Game over");
/// }
/// ```
#[repr(transparent)]
pub struct ZeroPage<T>(UnsafeCell<T>);

// SAFETY: one CPU; values are only copied in and out (volatile). An interrupt
// between the bytes of a wide value is the documented limit.
unsafe impl<T: Copy> Sync for ZeroPage<T> {}

impl<T: Copy> ZeroPage<T> {
    /// For [`zero_page!`](crate::zero_page), which puts the variable into the
    /// zero page. With `new` alone it works too, but in ordinary memory: a good
    /// choice for a variable that doesn't have to be fast.
    ///
    /// ```ignore
    /// static LIVES: mem::ZeroPage<u8> = mem::ZeroPage::new(3);
    /// LIVES.set(LIVES.get() - 1);
    /// ```
    pub const fn new(v: T) -> Self {
        ZeroPage(UnsafeCell::new(v))
    }

    /// The value, read from memory every time (the compiler can't keep an old copy of it).
    ///
    /// ```ignore
    /// zero_page! { static COUNTER: u8 = 0; }
    /// let n = COUNTER.get();
    /// ```
    #[inline(always)]
    pub fn get(&self) -> T {
        // SAFETY: always initialised; no references are handed out.
        unsafe { self.0.get().read_volatile() }
    }

    /// Sets the value: written to memory at once, so an interrupt handler that reads it
    /// next sees it.
    ///
    /// ```ignore
    /// zero_page! { static COUNTER: u8 = 0; }
    /// COUNTER.set(COUNTER.get() + 1);
    /// ```
    #[inline(always)]
    pub fn set(&self, v: T) {
        // SAFETY: as get.
        unsafe { self.0.get().write_volatile(v) }
    }

    /// The variable's zero-page address, for assembly code (`lda (ptr),y`).
    /// Panics if the variable isn't in the zero page: one made with
    /// [`ZeroPage::new`] alone lies in ordinary memory.
    ///
    /// ```ignore
    /// zero_page! { static COUNTER: u8 = 0; }
    /// assert!(COUNTER.addr() >= 0x22);
    /// ```
    #[inline(always)]
    pub fn addr(&self) -> u8 {
        let a = self.0.get() as usize;
        assert!(a < 0x100, "ZeroPage::addr: this variable isn't in the zero page; define it with zero_page!");
        a as u8
    }
}

/// Defines variables in the **zero page**, the first 256 bytes of memory. The
/// processor reaches them with shorter and faster instructions: good for what is
/// used all the time. They can be changed from everywhere, also from interrupt
/// handlers.
///
/// ```ignore
/// zero_page! {
///     /// Frames since the start.
///     pub static FRAMES: u8 = 0;
///     static SCORE: u16 = 0;
/// }
///
/// FRAMES.set(FRAMES.get().wrapping_add(1));
/// SCORE.set(SCORE.get() + 100);
/// ```
///
/// Each variable is a [`ZeroPage`]: read it with [`get`](ZeroPage::get), change it with
/// [`set`](ZeroPage::set). Its value is put there when the program starts.
///
/// There is room for about 100 bytes: single numbers, no tables. If it is full, the
/// program doesn't build: `section '.zp.data' will not fit in region 'zp': overflowed
/// by ... bytes`. Then use [`ZeroPage::new`](crate::ZeroPage::new) for the less
/// important ones.
///
/// (The linker places them in $22–$8F: BASIC's zero page after the compiler's own 32
/// bytes. The KERNAL's, $90–$FF, stays untouched.)
#[macro_export]
macro_rules! zero_page {
    ($($(#[$m:meta])* $v:vis static $name:ident: $t:ty = $init:expr;)+) => {
        $(
            $(#[$m])*
            #[unsafe(link_section = ".zp.data")]
            $v static $name: $crate::ZeroPage<$t> = $crate::ZeroPage::new($init);
        )+
    };
}
