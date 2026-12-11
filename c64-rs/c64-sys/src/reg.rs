//! Typed volatile registers at fixed addresses.
//!
//! A register is a small `Copy` value that holds its address; every access
//! is one volatile load or store. The register constants in this crate are
//! `const`, so after inlining the address is a constant and
//! `vic::BORDER.write(Color::Red)` compiles to `lda #2 / sta $d020`.
//!
//! No `&` reference to I/O memory is ever made: LLVM may read through a
//! reference whenever it likes, and on the C64 a read can have an effect
//! (it acknowledges CIA interrupts, clears VIC collision latches).
//!
//! Creating a register for an arbitrary address is `unsafe` (it could point
//! at the CPU port or at the program itself); the registers this crate
//! defines are safe to use.

use core::marker::PhantomData;
use core::ptr::{read_volatile, write_volatile};

/// A value that fits in one 8-bit register.
pub trait Value: Copy {
    /// The byte written to the register.
    fn to_byte(self) -> u8;
    /// The value for a byte read from the register. Must accept every byte
    /// (unused bits of C64 registers read as 1 or as noise).
    fn from_byte(b: u8) -> Self;
}

impl Value for u8 {
    #[inline(always)]
    fn to_byte(self) -> u8 {
        self
    }
    #[inline(always)]
    fn from_byte(b: u8) -> Self {
        b
    }
}

/// Implements [`Value`] for a `bitflags` type (unknown bits are kept).
#[macro_export]
#[doc(hidden)]
macro_rules! flags_value {
    ($($t:ty),*) => {$(
        impl $crate::reg::Value for $t {
            #[inline(always)]
            fn to_byte(self) -> u8 { self.bits() }
            #[inline(always)]
            fn from_byte(b: u8) -> Self { Self::from_bits_retain(b) }
        }
    )*};
}

/// A read-write register.
#[derive(Clone, Copy)]
pub struct RW<T> {
    addr: u16,
    _t: PhantomData<T>,
}

/// A read-only register. Reading may have an effect; the type documents it.
#[derive(Clone, Copy)]
pub struct RO<T> {
    addr: u16,
    _t: PhantomData<T>,
}

/// A write-only register (reading it gives no useful value, e.g. the SID's).
#[derive(Clone, Copy)]
pub struct WO<T> {
    addr: u16,
    _t: PhantomData<T>,
}

macro_rules! common {
    ($r:ident) => {
        impl<T: Value> $r<T> {
            /// The register at `addr`.
            ///
            /// # Safety
            /// `addr` must be an I/O register (or memory) that may be
            /// accessed with type `T` without breaking the running program.
            #[inline(always)]
            pub const unsafe fn at(addr: u16) -> Self {
                Self { addr, _t: PhantomData }
            }

            /// The register's address.
            ///
            /// ```ignore
            /// assert_eq!(c64_sys::vic::BORDER.addr(), 0xD020);
            /// ```
            #[inline(always)]
            pub const fn addr(self) -> u16 {
                self.addr
            }
        }
    };
}
common!(RW);
common!(RO);
common!(WO);

macro_rules! readable {
    ($r:ident) => {
        impl<T: Value> $r<T> {
            /// One volatile read.
            ///
            /// ```ignore
            /// let line = c64_sys::vic::RASTER.read();
            /// ```
            #[inline(always)]
            pub fn read(self) -> T {
                // SAFETY: `at` promised the address may be read as T.
                T::from_byte(unsafe { read_volatile(self.addr as *const u8) })
            }
        }
    };
}
readable!(RW);
readable!(RO);

macro_rules! writable {
    ($r:ident) => {
        impl<T: Value> $r<T> {
            /// One volatile write.
            ///
            /// ```ignore
            /// c64_sys::vic::BORDER.write(c64_sys::vic::Color::Black);
            /// ```
            #[inline(always)]
            pub fn write(self, v: T) {
                // SAFETY: `at` promised the address may be written as T.
                unsafe { write_volatile(self.addr as *mut u8, v.to_byte()) }
            }
        }
    };
}
writable!(RW);
writable!(WO);

impl<T: Value> RW<T> {
    /// Read, change, write back (two accesses; an interrupt in between that
    /// writes the same register loses its change).
    ///
    /// ```ignore
    /// use c64_sys::vic::{CONTROL1, Control1};
    /// CONTROL1.modify(|c| c - Control1::DISPLAY_ON); // blank the screen
    /// ```
    #[inline(always)]
    pub fn modify(self, f: impl FnOnce(T) -> T) {
        self.write(f(self.read()))
    }
}

/// An index into a group of equal registers (sprites 0–7, SID voices 1–3).
/// Every value is in range, so indexing needs no check.
pub trait Index: Copy {
    /// 0-based position in the group.
    fn index(self) -> u8;
}

/// A group of read-write registers: register `i` is at `base + i * stride`.
#[derive(Clone, Copy)]
pub struct RWArray<T, I> {
    base: u16,
    stride: u8,
    _t: PhantomData<(T, I)>,
}

/// A group of write-only registers: register `i` is at `base + i * stride`.
#[derive(Clone, Copy)]
pub struct WOArray<T, I> {
    base: u16,
    stride: u8,
    _t: PhantomData<(T, I)>,
}

impl<T: Value, I: Index> RWArray<T, I> {
    /// The group at `base`, registers `stride` bytes apart.
    ///
    /// # Safety
    /// As [`RW::at`], for every register of the group.
    #[inline(always)]
    pub const unsafe fn at(base: u16, stride: u8) -> Self {
        Self { base, stride, _t: PhantomData }
    }

    /// Register `i` of the group.
    ///
    /// ```ignore
    /// use c64_sys::vic::{SPRITE_COLOR, Sprite, Color};
    /// SPRITE_COLOR.get(Sprite::S3).write(Color::Yellow);
    /// ```
    #[inline(always)]
    pub fn get(self, i: I) -> RW<T> {
        // SAFETY: `at` promised every register of the group.
        unsafe { RW::at(self.base + (i.index() as u16) * (self.stride as u16)) }
    }
}

impl<T: Value, I: Index> WOArray<T, I> {
    /// The group at `base`, registers `stride` bytes apart.
    ///
    /// # Safety
    /// As [`WO::at`], for every register of the group.
    #[inline(always)]
    pub const unsafe fn at(base: u16, stride: u8) -> Self {
        Self { base, stride, _t: PhantomData }
    }

    /// Register `i` of the group.
    ///
    /// ```ignore
    /// use c64_sys::sid::{VOICE_AD, Voice};
    /// VOICE_AD.get(Voice::V1).write(0x09);
    /// ```
    #[inline(always)]
    pub fn get(self, i: I) -> WO<T> {
        // SAFETY: `at` promised every register of the group.
        unsafe { WO::at(self.base + (i.index() as u16) * (self.stride as u16)) }
    }
}
