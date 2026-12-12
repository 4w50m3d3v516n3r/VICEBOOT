//! Variables in the zero page ($00–$FF), placed by the linker.

use core::cell::UnsafeCell;

/// A variable in the zero page, defined with [`zero_page!`](crate::zero_page).
///
/// Reads and writes are one `lda $zp` / `sta $zp` per byte (3 cycles, 2 bytes
/// of code). A value of more than one byte is not read or written in one go:
/// if an interrupt handler shares it, block interrupts around it.
#[repr(transparent)]
pub struct ZeroPage<T>(UnsafeCell<T>);

// SAFETY: one CPU; values are only copied in and out (volatile). An interrupt
// between the bytes of a wide value is the documented limit.
unsafe impl<T: Copy> Sync for ZeroPage<T> {}

impl<T: Copy> ZeroPage<T> {
    /// For [`zero_page!`](crate::zero_page), which puts the variable into the
    /// zero page; `new` alone doesn't.
    ///
    /// ```ignore
    /// static A: ZeroPage<u8> = ZeroPage::new(0); // ordinary RAM: use zero_page!
    /// ```
    pub const fn new(v: T) -> Self {
        ZeroPage(UnsafeCell::new(v))
    }

    /// The value.
    ///
    /// ```ignore
    /// let n = COUNTER.get();
    /// ```
    #[inline(always)]
    pub fn get(&self) -> T {
        // SAFETY: always initialised; no references are handed out.
        unsafe { self.0.get().read_volatile() }
    }

    /// Sets the value.
    ///
    /// ```ignore
    /// COUNTER.set(0);
    /// ```
    #[inline(always)]
    pub fn set(&self, v: T) {
        // SAFETY: as get.
        unsafe { self.0.get().write_volatile(v) }
    }

    /// The variable's zero-page address, for assembly code (`lda (ptr),y`).
    /// Panics if the variable isn't in the zero page.
    ///
    /// ```ignore
    /// assert!(COUNTER.addr() >= 0x22);
    /// ```
    #[inline(always)]
    pub fn addr(&self) -> u8 {
        let a = self.0.get() as usize;
        assert!(a < 0x100, "not a zero_page! variable");
        a as u8
    }
}

/// Defines variables in the zero page. The linker places them in $22–$8F
/// (BASIC's zero page after the compiler's own 32 bytes; the KERNAL's
/// $90–$FF stays untouched), next to what the compiler and its library put
/// there. If they don't fit, the **build** fails: `section '.zp.data' will
/// not fit in region 'zp': overflowed by … bytes`.
///
/// ```ignore
/// c64_mem::zero_page! {
///     /// Frames since the start.
///     pub static FRAMES: u8 = 0;
///     static TABLE: u16 = 0xC000;
/// }
/// FRAMES.set(FRAMES.get().wrapping_add(1));
/// ```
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
