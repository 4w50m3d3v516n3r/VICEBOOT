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
///
/// ```ignore
/// use c64::sys::reg::{RW, Value};
///
/// // The eight lights of a cartridge you have built: one bit for each.
/// #[derive(Clone, Copy)]
/// struct Lights(u8);
///
/// impl Value for Lights {
///     fn to_byte(self) -> u8 {
///         self.0
///     }
///     fn from_byte(b: u8) -> Self {
///         Lights(b)
///     }
/// }
///
/// // SAFETY: the cartridge has its register at $DE00.
/// const LIGHTS: RW<Lights> = unsafe { RW::at(0xDE00) };
/// LIGHTS.write(Lights(0b0000_0101));
/// ```
pub trait Value: Copy {
    /// The byte for the register: [`RW::write`] and [`WO::write`] store exactly this.
    ///
    /// ```ignore
    /// use c64::sys::reg::Value;
    /// assert_eq!(Color::Yellow.to_byte(), 7);
    /// ```
    fn to_byte(self) -> u8;
    /// The value for a byte read from the register. Must accept every byte
    /// (unused bits of C64 registers read as 1 or as noise).
    ///
    /// ```ignore
    /// use c64::sys::reg::Value;
    /// // Colour registers have 4 bits. The others read as 1, and don't count.
    /// assert_eq!(Color::from_byte(0xF7), Color::Yellow);
    /// ```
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

/// A read-write register: [`read`](RW::read), [`write`](RW::write), and [`modify`](RW::modify)
/// for a part of it. Most of the VIC's and the CIAs' registers are of this type; what reading
/// gives and what writing does is on each register's page (for some, they mean different things).
///
/// ```ignore
/// use c64::sys::reg::RW;
///
/// // Works with every colour register.
/// fn blink(register: RW<Color>) {
///     let before = register.read();
///     register.write(Color::White);
///     vic::wait_frames(5);
///     register.write(before);
/// }
/// blink(vic::BORDER);
/// blink(vic::BACKGROUND0);
/// ```
#[derive(Clone, Copy)]
pub struct RW<T> {
    addr: u16,
    _t: PhantomData<T>,
}

/// A read-only register. Reading may have an effect; the register's own documentation says which.
///
/// ```ignore
/// use c64::sys::reg::RO;
///
/// fn in_the_lower_half(paddle: RO<u8>) -> bool {
///     paddle.read() < 128
/// }
/// let first = in_the_lower_half(sid::POTX);
/// let second = in_the_lower_half(sid::POTY);
/// ```
#[derive(Clone, Copy)]
pub struct RO<T> {
    addr: u16,
    _t: PhantomData<T>,
}

/// A write-only register (reading it gives no useful value, e.g. the SID's).
///
/// ```ignore
/// use c64::sys::reg::WO;
///
/// // The program remembers what can't be read back.
/// struct Remembered {
///     register: WO<u8>,
///     value: u8,
/// }
/// let mut volume = Remembered { register: sid::MODE_VOLUME, value: 15 };
/// volume.value -= 1; // a little softer
/// volume.register.write(volume.value);
/// ```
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
            ///
            /// ```ignore
            /// use c64::sys::reg::{RO, RW, WO};
            /// // SAFETY: a cartridge of yours has these registers.
            /// const COMMAND: WO<u8> = unsafe { WO::at(0xDE00) };
            /// const STATUS: RO<u8> = unsafe { RO::at(0xDE01) };
            /// const DATA: RW<u8> = unsafe { RW::at(0xDE02) };
            ///
            /// COMMAND.write(1);
            /// while STATUS.read() & 0x80 == 0 {}
            /// let answer = DATA.read();
            /// ```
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
            /// Reads the register: one load from its address. It is volatile: the compiler
            /// keeps every read, in order, and never reads on its own. Some registers change
            /// when read (the VIC's collision registers and the CIAs' interrupt registers clear
            /// themselves); their pages say so.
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
            /// Writes the register: one store to its address. It is volatile: the compiler keeps
            /// every write, in order, also two of the same value.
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
///
/// ```ignore
/// use c64::sys::reg::{Index, RWArray};
///
/// // A cartridge with four motors. Their speeds are at $DE00, $DE02, $DE04 and $DE06.
/// #[derive(Clone, Copy)]
/// enum Motor {
///     Left,
///     Right,
///     Arm,
///     Hand,
/// }
///
/// impl Index for Motor {
///     fn index(self) -> u8 {
///         self as u8
///     }
/// }
///
/// // SAFETY: the cartridge's registers.
/// const SPEED: RWArray<u8, Motor> = unsafe { RWArray::at(0xDE00, 2) };
/// SPEED.get(Motor::Arm).write(100);
/// ```
pub trait Index: Copy {
    /// 0-based position in the group.
    ///
    /// ```ignore
    /// use c64::sys::reg::Index;
    /// assert_eq!(Sprite::S3.index(), 3);
    /// assert_eq!(Voice::V1.index(), 0); // counted from 0
    /// ```
    fn index(self) -> u8;
}

/// A group of read-write registers: register `i` is at `base + i * stride`.
///
/// ```ignore
/// use c64::sys::reg::RWArray;
///
/// // The same for X and Y: every sprite one step further.
/// fn step(positions: RWArray<u8, Sprite>) {
///     for s in Sprite::ALL {
///         positions.get(s).modify(|p| p.wrapping_add(1));
///     }
/// }
/// step(vic::SPRITE_X);
/// step(vic::SPRITE_Y);
/// ```
#[derive(Clone, Copy)]
pub struct RWArray<T, I> {
    base: u16,
    stride: u8,
    _t: PhantomData<(T, I)>,
}

/// A group of write-only registers: register `i` is at `base + i * stride`.
///
/// ```ignore
/// use c64::sys::reg::WOArray;
///
/// fn all_voices(register: WOArray<u8, Voice>, value: u8) {
///     for v in Voice::ALL {
///         register.get(v).write(value);
///     }
/// }
/// all_voices(sid::VOICE_AD, 0x09);
/// all_voices(sid::VOICE_SR, 0x48);
/// ```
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
    ///
    /// ```ignore
    /// use c64::sys::reg::RWArray;
    /// // SAFETY: the sprites' Y positions, at every second address from $D001 on.
    /// const Y: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD001, 2) };
    /// Y.get(Sprite::S2).write(100);
    /// ```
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
    ///
    /// ```ignore
    /// use c64::sys::reg::WOArray;
    /// // SAFETY: the voices' attack and decay. Each voice has 7 registers, one after the other.
    /// const ATTACK_DECAY: WOArray<u8, Voice> = unsafe { WOArray::at(0xD405, 7) };
    /// ATTACK_DECAY.get(Voice::V2).write(0x09);
    /// ```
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
