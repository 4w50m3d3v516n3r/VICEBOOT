//! What a register is in Rust: [`RW`], [`RO`], [`WO`] and groups of them.
//!
//! You normally don't need this module: the registers are ready to use in
//! [`vic`](crate::vic), [`sid`](crate::sid) and [`cia`](crate::cia). It explains
//! their types:
//!
//! - [`RW`]: can be read and written, e.g. `vic::BORDER`;
//! - [`RO`]: only read, e.g. `vic::SPRITE_SPRITE_COLLISION`;
//! - [`WO`]: only written, e.g. all the SID's sound registers;
//! - [`RWArray`], [`WOArray`]: one register per sprite or voice:
//!   `vic::SPRITE_COLOR.get(Sprite::S3)`.
//!
//! # For experts
//!
//! A register is a small `Copy` value that holds its address; every access is
//! one volatile load or store. The registers are `const`, so after inlining
//! `vic::BORDER.write(Color::Red)` is `lda #2 / sta $d020`.
//!
//! There is never a `&` reference to I/O memory: LLVM may read through a
//! reference whenever it likes, and on the C64 a read can have an effect (it
//! acknowledges CIA interrupts and clears the VIC's collision registers).
//!
//! Making a register for an address of your own is `unsafe`: it could be the
//! memory switch or the program itself.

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
            /// assert_eq!(vic::BORDER.addr(), 0xD020);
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
            /// Reads the register (one volatile read).
            ///
            /// ```ignore
            /// let color = vic::BORDER.read();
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
            /// Writes the register (one volatile write).
            ///
            /// ```ignore
            /// vic::BORDER.write(Color::Black);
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
    /// Changes a part of the register and keeps the rest: reads it, lets your
    /// function make the new value from the old one, and writes that.
    ///
    /// If an interrupt handler changes the same register in between, its
    /// change is lost.
    ///
    /// ```ignore
    /// // Switch sprite 3 on, leave the others as they are.
    /// vic::SPRITE_ENABLE.modify(|on| on | vic::Sprites::S3);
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
    /// vic::SPRITE_COLOR.get(Sprite::S3).write(Color::Yellow);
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
    /// sid::VOICE_AD.get(Voice::V1).write(0x09);
    /// ```
    #[inline(always)]
    pub fn get(self, i: I) -> WO<T> {
        // SAFETY: `at` promised every register of the group.
        unsafe { WO::at(self.base + (i.index() as u16) * (self.stride as u16)) }
    }
}
