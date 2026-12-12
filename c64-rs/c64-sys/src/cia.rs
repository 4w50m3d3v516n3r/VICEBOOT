//! The two MOS 6526 CIAs: CIA 1 at `$DC00` (keyboard, joysticks, IRQ) and
//! CIA 2 at `$DD00` (serial bus, userport, VIC bank, NMI). Both have the
//! same 16 registers.
//!
//! The KERNAL uses CIA 1 timer A for its 60 Hz interrupt (keyboard scan,
//! jiffy clock); changing it stops those. CIA 2 interrupts go to the NMI.

use bitflags::bitflags;

use crate::reg::{RW, Value};

/// One CIA, by its base address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cia {
    base: u16,
}

/// CIA 1 at $DC00: keyboard matrix (port A columns out, port B rows in),
/// joystick 2 on port A, joystick 1 on port B; interrupts go to the IRQ.
pub const CIA1: Cia = Cia { base: 0xDC00 };
/// CIA 2 at $DD00: VIC bank (port A bits 0–1), serial bus (port A bits
/// 3–7), userport (port B, PA2); interrupts go to the NMI.
pub const CIA2: Cia = Cia { base: 0xDD00 };

bitflags! {
    /// Interrupt control register (ICR, register $0D).
    #[repr(transparent)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct CiaInterrupts: u8 {
        /// Timer A underflow.
        const TIMER_A = 1 << 0;
        /// Timer B underflow.
        const TIMER_B = 1 << 1;
        /// Time of day = alarm.
        const TOD_ALARM = 1 << 2;
        /// The serial shift register finished a byte.
        const SERIAL = 1 << 3;
        /// FLAG pin went low (CIA 1: cassette read / serial SRQ; CIA 2: userport FLAG2).
        const FLAG = 1 << 4;
        /// Read: an enabled source fired (the interrupt line is low).
        const IRQ = 1 << 7;
    }

    /// Control register A (register $0E).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct ControlA: u8 {
        /// Timer A runs.
        const START = 1 << 0;
        /// Timer A underflows appear on port B bit 6.
        const PB6_ON = 1 << 1;
        /// PB6 toggles on underflow (clear: one-cycle pulse).
        const TOGGLE = 1 << 2;
        /// Stop after one underflow (clear: reload and go on).
        const ONE_SHOT = 1 << 3;
        /// Write: load the latch into the timer now (strobe, reads 0).
        const LOAD = 1 << 4;
        /// Count CNT pin edges (clear: count system clock cycles).
        const COUNT_CNT = 1 << 5;
        /// The serial port sends (clear: receives).
        const SERIAL_OUT = 1 << 6;
        /// The time-of-day clock input is 50 Hz (clear: 60 Hz).
        const TOD_50HZ = 1 << 7;
    }

    /// Control register B (register $0F).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct ControlB: u8 {
        /// Timer B runs.
        const START = 1 << 0;
        /// Timer B underflows appear on port B bit 7.
        const PB7_ON = 1 << 1;
        /// PB7 toggles on underflow (clear: one-cycle pulse).
        const TOGGLE = 1 << 2;
        /// Stop after one underflow.
        const ONE_SHOT = 1 << 3;
        /// Write: load the latch into the timer now (strobe, reads 0).
        const LOAD = 1 << 4;
        /// Count CNT pin edges (with COUNT_TIMER_A: timer A underflows
        /// while CNT is high). Neither: system clock cycles.
        const COUNT_CNT = 1 << 5;
        /// Count timer A underflows.
        const COUNT_TIMER_A = 1 << 6;
        /// Writes to the time-of-day registers set the alarm (clear: the clock).
        const ALARM = 1 << 7;
    }
}
crate::flags_value!(CiaInterrupts, ControlA, ControlB);

/// A time of day, as the CIA's time-of-day clock counts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tod {
    /// 1–12.
    pub hours: u8,
    /// Afternoon.
    pub pm: bool,
    /// 0–59.
    pub minutes: u8,
    /// 0–59.
    pub seconds: u8,
    /// 0–9.
    pub tenths: u8,
}

#[inline(always)]
const fn to_bcd(n: u8) -> u8 {
    ((n / 10) << 4) | (n % 10)
}

#[inline(always)]
const fn from_bcd(b: u8) -> u8 {
    (b >> 4) * 10 + (b & 0x0F)
}

impl Cia {
    /// The CIA's base address.
    ///
    /// ```ignore
    /// assert_eq!(CIA2.base(), 0xDD00);
    /// ```
    #[inline(always)]
    pub const fn base(self) -> u16 {
        self.base
    }

    #[inline(always)]
    const fn reg<T: Value>(self, n: u16) -> RW<T> {
        // SAFETY: one of the 16 registers of a CIA (base is $DC00 or $DD00).
        unsafe { RW::at(self.base + n) }
    }

    /// Port A data ($x00).
    ///
    /// ```ignore
    /// CIA1.pra().write(0x00); // all keyboard columns
    /// ```
    #[inline(always)]
    pub const fn pra(self) -> RW<u8> {
        self.reg(0)
    }

    /// Port B data ($x01).
    ///
    /// ```ignore
    /// let rows = CIA1.prb().read(); // $FF: no key in the selected columns
    /// ```
    #[inline(always)]
    pub const fn prb(self) -> RW<u8> {
        self.reg(1)
    }

    /// Port A direction ($x02): 1 bits are outputs.
    ///
    /// ```ignore
    /// assert_eq!(CIA1.ddra().read(), 0xFF);
    /// ```
    #[inline(always)]
    pub const fn ddra(self) -> RW<u8> {
        self.reg(2)
    }

    /// Port B direction ($x03): 1 bits are outputs.
    ///
    /// ```ignore
    /// CIA2.ddrb().write(0xFF); // userport all outputs
    /// ```
    #[inline(always)]
    pub const fn ddrb(self) -> RW<u8> {
        self.reg(3)
    }

    /// Control register A.
    ///
    /// ```ignore
    /// CIA2.control_a().write(ControlA::START | ControlA::ONE_SHOT);
    /// ```
    #[inline(always)]
    pub const fn control_a(self) -> RW<ControlA> {
        self.reg(0x0E)
    }

    /// Control register B.
    ///
    /// ```ignore
    /// CIA2.control_b().write(ControlB::START | ControlB::COUNT_TIMER_A);
    /// ```
    #[inline(always)]
    pub const fn control_b(self) -> RW<ControlB> {
        self.reg(0x0F)
    }

    /// Serial data register ($x0C): the byte to send / the byte received.
    ///
    /// ```ignore
    /// CIA2.sdr().write(0x5A); // starts sending when SERIAL_OUT and timer A run
    /// ```
    #[inline(always)]
    pub const fn sdr(self) -> RW<u8> {
        self.reg(0x0C)
    }

    #[inline(always)]
    fn timer(self, lo: u16) -> u16 {
        let l = self.reg::<u8>(lo);
        let h = self.reg::<u8>(lo + 1);
        let hi = h.read();
        let lo = l.read();
        let hi2 = h.read();
        if hi == hi2 {
            ((hi as u16) << 8) | lo as u16
        } else {
            // The low byte wrapped between the reads: read it again.
            ((hi2 as u16) << 8) | l.read() as u16
        }
    }

    #[inline(always)]
    fn set_latch(self, lo: u16, value: u16) {
        self.reg::<u8>(lo).write(value as u8);
        self.reg::<u8>(lo + 1).write((value >> 8) as u8);
    }

    /// Timer A's current count. Reads high, low, high again, so a carry
    /// between the two bytes gives no wrong value.
    ///
    /// ```ignore
    /// let t = CIA2.timer_a();
    /// ```
    #[inline]
    pub fn timer_a(self) -> u16 {
        self.timer(4)
    }

    /// Sets timer A's latch (the value it starts from and reloads). A
    /// stopped timer also takes it over when the high byte is written.
    ///
    /// ```ignore
    /// CIA2.set_timer_a(19656); // one PAL frame
    /// ```
    #[inline]
    pub fn set_timer_a(self, latch: u16) {
        self.set_latch(4, latch)
    }

    /// Timer B's current count (read like [`Cia::timer_a`]).
    ///
    /// ```ignore
    /// let t = CIA2.timer_b();
    /// ```
    #[inline]
    pub fn timer_b(self) -> u16 {
        self.timer(6)
    }

    /// Sets timer B's latch (like [`Cia::set_timer_a`]).
    ///
    /// ```ignore
    /// CIA2.set_timer_b(10);
    /// ```
    #[inline]
    pub fn set_timer_b(self, latch: u16) {
        self.set_latch(6, latch)
    }

    /// Reads the interrupt sources that fired since the last read and
    /// **acknowledges them** (reading the ICR clears it).
    ///
    /// ```ignore
    /// if CIA2.interrupts().contains(CiaInterrupts::TIMER_A) { /* underflow */ }
    /// ```
    #[inline(always)]
    pub fn interrupts(self) -> CiaInterrupts {
        self.reg::<CiaInterrupts>(0x0D).read()
    }

    /// Lets `which` pull the interrupt line (CIA 1: IRQ, CIA 2: NMI); the
    /// others stay as they are.
    ///
    /// ```ignore
    /// CIA1.enable_interrupts(CiaInterrupts::TIMER_A); // the KERNAL's jiffy IRQ
    /// ```
    #[inline(always)]
    pub fn enable_interrupts(self, which: CiaInterrupts) {
        self.reg::<u8>(0x0D).write(0x80 | (which.bits() & 0x1F));
    }

    /// Stops `which` from pulling the interrupt line; the others stay.
    ///
    /// ```ignore
    /// CIA1.disable_interrupts(CiaInterrupts::all()); // no KERNAL IRQ
    /// ```
    #[inline(always)]
    pub fn disable_interrupts(self, which: CiaInterrupts) {
        self.reg::<u8>(0x0D).write(which.bits() & 0x1F);
    }

    /// Reads the time-of-day clock. Reading the hours latches the clock
    /// until the tenths are read, so the four values belong together.
    ///
    /// ```ignore
    /// let now = CIA1.tod();
    /// ```
    #[inline]
    pub fn tod(self) -> Tod {
        let h = self.reg::<u8>(0x0B).read();
        let m = self.reg::<u8>(0x0A).read();
        let s = self.reg::<u8>(0x09).read();
        let t = self.reg::<u8>(0x08).read();
        Tod { hours: from_bcd(h & 0x1F), pm: h & 0x80 != 0, minutes: from_bcd(m & 0x7F), seconds: from_bcd(s & 0x7F), tenths: t & 0x0F }
    }

    #[inline]
    fn write_tod(self, t: Tod) {
        // Writing the hours stops the clock until the tenths are written.
        self.reg::<u8>(0x0B).write(to_bcd(t.hours) | if t.pm { 0x80 } else { 0 });
        self.reg::<u8>(0x0A).write(to_bcd(t.minutes));
        self.reg::<u8>(0x09).write(to_bcd(t.seconds));
        self.reg::<u8>(0x08).write(t.tenths);
    }

    /// Sets the time-of-day clock; it runs from the moment the tenths are
    /// written. Set [`ControlA::TOD_50HZ`] to match the mains frequency
    /// (PAL machines: 50 Hz) or the clock runs at the wrong speed.
    /// The 6526 flips AM/PM when 12 is written to the hours: use 1–11 and
    /// `pm`, or expect that.
    ///
    /// ```ignore
    /// CIA1.set_tod(Tod { hours: 9, pm: false, minutes: 30, seconds: 0, tenths: 0 });
    /// ```
    #[inline]
    pub fn set_tod(self, t: Tod) {
        self.control_b().modify(|c| c - ControlB::ALARM - ControlB::LOAD);
        self.write_tod(t);
    }

    /// Sets the alarm time; [`CiaInterrupts::TOD_ALARM`] fires when the
    /// clock reaches it.
    ///
    /// ```ignore
    /// CIA1.set_alarm(Tod { hours: 9, pm: false, minutes: 31, seconds: 0, tenths: 0 });
    /// ```
    #[inline]
    pub fn set_alarm(self, t: Tod) {
        let cb = self.control_b();
        cb.modify(|c| (c | ControlB::ALARM) - ControlB::LOAD);
        self.write_tod(t);
        cb.modify(|c| c - ControlB::ALARM - ControlB::LOAD);
    }
}
