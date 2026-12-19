//! The two CIAs: timers, a clock, and the lines to keyboard, joysticks, disk
//! drive and userport.
//!
//! Both chips are the same; what differs is what they are connected to:
//!
//! - [`CIA1`] (`$DC00`): keyboard and joysticks. Its timer A makes the KERNAL's
//!   interrupt 60 times per second, which reads the keyboard; stopping that timer
//!   stops the keyboard, changing it makes the KERNAL's clock go wrong.
//! - [`CIA2`] (`$DD00`): disk drive, userport, and which memory the VIC sees.
//!
//! # Measuring time
//!
//! A **timer** counts clock cycles down, about a million per second. CIA 2's are
//! free:
//!
//! ```ignore
//! use c64::cia::{CIA2, ControlA};
//! CIA2.set_timer_a(0xFFFF);
//! CIA2.control_a().write(ControlA::START | ControlA::LOAD | ControlA::ONE_SHOT);
//! print!("Hello"); // what we want to measure (at most 65535 cycles)
//! let cycles = 0xFFFF - CIA2.timer_a();
//! println!("{cycles} cycles");
//! ```
//!
//! To call a function many times per second, use the timers of the crate
//! `c64-irq`. To wait, use [`wait_frames`](crate::vic::wait_frames).
//!
//! # The clock
//!
//! Each CIA has a **time of day** clock with hours, minutes, seconds and tenths. It
//! doesn't know the real time: you set it ([`Cia::set_tod`]).
//!
//! # For experts
//!
//! MOS 6526 (and 8521), 16 registers each. CIA 1's interrupts go to the
//! processor's IRQ, CIA 2's to the NMI.
//!
//! | Register | Functions | What it holds |
//! |---|---|---|
//! | `$x0`, `$x1` | [`Cia::pra`], [`Cia::prb`] | ports A and B: 8 lines each |
//! | `$x2`, `$x3` | [`Cia::ddra`], [`Cia::ddrb`] | which lines are outputs |
//! | `$x4`, `$x5` | [`Cia::timer_a`], [`Cia::set_timer_a`] | timer A, low and high byte |
//! | `$x6`, `$x7` | [`Cia::timer_b`], [`Cia::set_timer_b`] | timer B, low and high byte |
//! | `$x8`–`$xB` | [`Cia::tod`], [`Cia::set_tod`], [`Cia::set_alarm`] | time of day: tenths, seconds, minutes, hours |
//! | `$xC` | [`Cia::sdr`] | the serial port's byte |
//! | `$xD` | [`Cia::interrupts`], [`Cia::enable_interrupts`], [`Cia::disable_interrupts`] | interrupts |
//! | `$xE`, `$xF` | [`Cia::control_a`], [`Cia::control_b`] | the timers' switches |

use bitflags::bitflags;

use crate::reg::{RW, Value};

/// One of the two CIAs: use [`CIA1`] or [`CIA2`]. Its methods name the 16 registers,
/// so one function can work with both chips.
///
/// ```ignore
/// use c64::cia::{CIA1, CIA2, Cia};
///
/// // A function for both of them.
/// fn print_time(cia: Cia) {
///     let t = cia.tod();
///     println!("{}:{:02}:{:02}", t.hours, t.minutes, t.seconds);
/// }
/// print_time(CIA1);
/// print_time(CIA2);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cia {
    base: u16,
}

/// CIA 1 at `$DC00`: keyboard and joysticks. Its interrupts go to the processor's IRQ.
///
/// - Port A, `$DC00`: the keyboard's 8 columns (outputs), and joystick 2 in bits 0–4: up,
///   down, left, right, fire, each 0 while pressed. Bits 6–7 choose the control port whose
///   paddles the SID measures ([`POTX`](crate::sid::POTX)).
/// - Port B, `$DC01`: the keyboard's 8 rows (inputs), and joystick 1 in bits 0–4, the same
///   way. Bit 4 is also the light pen's line.
/// - Timer A: the KERNAL's interrupt, 60 times per second, on PAL and NTSC.
///
/// The crate `c64` reads them for you: `joystick::port1()`, `joystick::port2()`, `keyboard`.
///
/// ```ignore
/// use c64::cia::CIA1;
/// // Joystick 2 pulls a line of port A to 0 (joystick::port2() is easier).
/// let fire = CIA1.pra().read() & 0b0001_0000 == 0;
/// ```
pub const CIA1: Cia = Cia { base: 0xDC00 };
/// CIA 2 at `$DD00`: the serial bus to the disk drives, the userport, and the VIC's bank.
/// Its interrupts go to the processor's NMI.
///
/// - Port A, `$DD00`: bits 0–1 the VIC's bank, inverted ([`vic::bank`](crate::vic::bank));
///   bit 2 the userport's PA2; bits 3–5 the serial bus's ATN, CLK and DATA, out; bits 6–7
///   CLK and DATA, in. The KERNAL makes bits 0–5 outputs (`$DD02` = `$3F`).
/// - Port B, `$DD01`: the userport's 8 lines.
/// - Timers A and B: the KERNAL uses them only for its RS-232 port.
///
/// ```ignore
/// use c64::cia::CIA2;
/// let vic_bank = 3 - (CIA2.pra().read() & 3); // what vic::bank() does
/// ```
pub const CIA2: Cia = Cia { base: 0xDD00 };

bitflags! {
    /// The interrupt control register (ICR, register $0D): what has happened, and what
    /// may interrupt the program.
    ///
    /// - Read ([`Cia::interrupts`]): bits 0–4 for each event since the last read, bit 7 if
    ///   one of them may interrupt. **Reading clears it.**
    /// - Written ([`Cia::enable_interrupts`], [`Cia::disable_interrupts`]): the 1 bits
    ///   are switched on if bit 7 is set, off if it is clear.
    ///
    /// ```ignore
    /// use c64::cia::{CIA2, CiaInterrupts};
    /// // Asking clears the answer: ask once, then look for everything.
    /// let what = CIA2.interrupts();
    /// if what.intersects(CiaInterrupts::TIMER_A | CiaInterrupts::TIMER_B) {
    ///     println!("A timer has reached 0");
    /// }
    /// if what.contains(CiaInterrupts::TOD_ALARM) {
    ///     println!("Time to get up!");
    /// }
    /// if what.contains(CiaInterrupts::SERIAL) {
    ///     println!("A byte has been sent or received (sdr)");
    /// }
    /// if what.contains(CiaInterrupts::FLAG) {
    ///     println!("A signal on the userport's FLAG2 line");
    /// }
    /// if what.contains(CiaInterrupts::IRQ) {
    ///     println!("One of them was allowed to interrupt (enable_interrupts)");
    /// }
    /// ```
    #[repr(transparent)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct CiaInterrupts: u8 {
        /// Bit 0: timer A has counted down past 0 ("underflow").
        const TIMER_A = 1 << 0;
        /// Bit 1: timer B has counted down past 0.
        const TIMER_B = 1 << 1;
        /// Bit 2: the time of day has reached the alarm ([`Cia::set_alarm`]).
        const TOD_ALARM = 1 << 2;
        /// Bit 3: the serial port has sent or received a whole byte ([`Cia::sdr`]).
        const SERIAL = 1 << 3;
        /// Bit 4: the FLAG pin went low (CIA 1: cassette read / serial SRQ; CIA 2: userport FLAG2).
        const FLAG = 1 << 4;
        /// Bit 7, read: one of the events that may interrupt has happened, and the chip holds
        /// its interrupt line low until the register is read.
        const IRQ = 1 << 7;
    }

    /// Control register A (register $0E): timer A's switches. Reading gives them as they
    /// are; `LOAD` always reads 0.
    ///
    /// ```ignore
    /// use c64::cia::{CIA2, ControlA};
    /// let a = CIA2.control_a();
    /// CIA2.set_timer_a(9_999);
    /// a.write(ControlA::LOAD | ControlA::START); // 10,000 cycles, again and again
    /// a.write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT); // only once
    /// a.write(ControlA::empty()); // stop
    ///
    /// // The timer shows itself on line PB6 of the userport: a square wave.
    /// a.write(ControlA::LOAD | ControlA::START | ControlA::PB6_ON | ControlA::TOGGLE);
    /// // It counts signals from outside, on the line CNT2, instead of clock cycles.
    /// a.write(ControlA::LOAD | ControlA::START | ControlA::COUNT_CNT);
    /// // It sets the pace for sending bytes (sdr).
    /// a.write(ControlA::LOAD | ControlA::START | ControlA::SERIAL_OUT);
    /// // The time of day is right in countries with 50 Hz mains.
    /// a.modify(|c| c | ControlA::TOD_50HZ);
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct ControlA: u8 {
        /// Bit 0: timer A runs. With `ONE_SHOT` the timer clears it when it reaches 0.
        const START = 1 << 0;
        /// Bit 1: timer A's underflows appear on port B bit 6.
        const PB6_ON = 1 << 1;
        /// Bit 2: PB6 toggles on underflow (clear: one-cycle pulse).
        const TOGGLE = 1 << 2;
        /// Bit 3: stop after one underflow (clear: start again from the latch and go on).
        const ONE_SHOT = 1 << 3;
        /// Bit 4, write: load the start value ([`Cia::set_timer_a`]) into the timer now
        /// (a strobe, reads 0).
        const LOAD = 1 << 4;
        /// Bit 5: count edges on the CNT pin (clear: count clock cycles).
        const COUNT_CNT = 1 << 5;
        /// Bit 6: the serial port sends (clear: receives).
        const SERIAL_OUT = 1 << 6;
        /// Bit 7: the time-of-day clock input is 50 Hz (clear: 60 Hz).
        const TOD_50HZ = 1 << 7;
    }

    /// Control register B (register $0F): timer B's switches, and whether the time of day
    /// registers set the clock or the alarm. Reading gives them as they are; `LOAD` always
    /// reads 0.
    ///
    /// ```ignore
    /// use c64::cia::{CIA2, ControlA, ControlB};
    /// let b = CIA2.control_b();
    /// // Both timers as one with 32 bits: B counts how often A has reached 0.
    /// CIA2.set_timer_a(0xFFFF);
    /// CIA2.set_timer_b(0xFFFF);
    /// b.write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    /// CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    ///
    /// b.write(ControlB::LOAD | ControlB::START | ControlB::ONE_SHOT); // alone, and only once
    /// b.write(ControlB::LOAD | ControlB::START | ControlB::PB7_ON | ControlB::TOGGLE); // a square wave on PB7
    /// b.write(ControlB::LOAD | ControlB::START | ControlB::COUNT_CNT); // signals on CNT2
    /// b.write(ControlB::ALARM); // set_alarm does this: the time written next is the alarm
    /// b.write(ControlB::empty()); // stop
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct ControlB: u8 {
        /// Bit 0: timer B runs. With `ONE_SHOT` the timer clears it when it reaches 0.
        const START = 1 << 0;
        /// Bit 1: timer B's underflows appear on port B bit 7.
        const PB7_ON = 1 << 1;
        /// Bit 2: PB7 toggles on underflow (clear: one-cycle pulse).
        const TOGGLE = 1 << 2;
        /// Bit 3: stop after one underflow.
        const ONE_SHOT = 1 << 3;
        /// Bit 4, write: load the start value ([`Cia::set_timer_b`]) into the timer now
        /// (a strobe, reads 0).
        const LOAD = 1 << 4;
        /// Bit 5: count edges on the CNT pin (with `COUNT_TIMER_A`: timer A's underflows
        /// while CNT is high). Neither: clock cycles.
        const COUNT_CNT = 1 << 5;
        /// Bit 6: count timer A's underflows.
        const COUNT_TIMER_A = 1 << 6;
        /// Bit 7: writes to the time-of-day registers set the alarm (clear: the clock).
        const ALARM = 1 << 7;
    }
}
crate::flags_value!(CiaInterrupts, ControlA, ControlB);

/// A time of day, as the CIA's time-of-day clock counts it: 12 hours and a flag for the
/// afternoon. [`Cia::tod`] reads it, [`Cia::set_tod`] and [`Cia::set_alarm`] write it;
/// they don't check the numbers, and numbers outside the ranges give a wrong time.
///
/// ```ignore
/// use c64::cia::{CIA1, Tod};
/// CIA1.set_tod(Tod { hours: 8, pm: true, minutes: 15, seconds: 0, tenths: 0 }); // a quarter past eight
/// let t = CIA1.tod();
/// println!("{}:{:02}:{:02}.{} {}", t.hours, t.minutes, t.seconds, t.tenths, if t.pm { "pm" } else { "am" });
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tod {
    /// The hour, 1 to 12; [`pm`](Tod::pm) says which half of the day.
    pub hours: u8,
    /// The afternoon half of the day (PM): bit 7 of the hours register.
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
    /// The CIA's base address: `$DC00` or `$DD00`. Its registers follow, 16 of them.
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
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

    /// Port A's data register, `$DC00` / `$DD00`: 8 lines, see [`CIA1`] and [`CIA2`] for
    /// what they are connected to.
    ///
    /// Writing sets the lines that are outputs ([`Cia::ddra`]). Reading gives the lines as
    /// they are, not what was written: an input that nothing pulls reads 1, a pressed key or
    /// joystick pulls its line to 0. So CIA 1's port A can't be saved and put back.
    ///
    /// ```ignore
    /// use c64::cia::CIA1;
    /// CIA1.pra().write(0x00); // select all keyboard columns
    /// ```
    #[inline(always)]
    pub const fn pra(self) -> RW<u8> {
        self.reg(0)
    }

    /// Port B's data register, `$DC01` / `$DD01`: 8 lines, as [`Cia::pra`]. On CIA 1 the
    /// keyboard's rows and joystick 1, on CIA 2 the userport.
    ///
    /// ```ignore
    /// use c64::cia::CIA1;
    /// let rows = CIA1.prb().read(); // $FF: no key in the selected columns
    /// ```
    #[inline(always)]
    pub const fn prb(self) -> RW<u8> {
        self.reg(1)
    }

    /// Port A's direction, `$DC02` / `$DD02`: each 1 bit makes that line of [`Cia::pra`] an
    /// output, each 0 an input. The KERNAL sets CIA 1's to `$FF` and CIA 2's to `$3F`.
    ///
    /// ```ignore
    /// use c64::cia::CIA1;
    /// assert_eq!(CIA1.ddra().read(), 0xFF);
    /// ```
    #[inline(always)]
    pub const fn ddra(self) -> RW<u8> {
        self.reg(2)
    }

    /// Port B's direction, `$DC03` / `$DD03`: each 1 bit makes that line of [`Cia::prb`] an
    /// output. CIA 1's is 0 while a program runs: all inputs, for the keyboard's rows.
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
    /// CIA2.ddrb().write(0xFF); // userport all outputs
    /// ```
    #[inline(always)]
    pub const fn ddrb(self) -> RW<u8> {
        self.reg(3)
    }

    /// Control register A, `$DC0E` / `$DD0E`: starts and stops timer A, and chooses what it
    /// counts. The bits are [`ControlA`].
    ///
    /// ```ignore
    /// use c64::cia::{CIA2, ControlA};
    /// CIA2.control_a().write(ControlA::START | ControlA::ONE_SHOT);
    /// ```
    #[inline(always)]
    pub const fn control_a(self) -> RW<ControlA> {
        self.reg(0x0E)
    }

    /// Control register B, `$DC0F` / `$DD0F`: starts and stops timer B, chooses what it
    /// counts, and whether the time of day is set or the alarm. The bits are [`ControlB`].
    ///
    /// ```ignore
    /// use c64::cia::{CIA2, ControlB};
    /// CIA2.control_b().write(ControlB::START | ControlB::COUNT_TIMER_A);
    /// ```
    #[inline(always)]
    pub const fn control_b(self) -> RW<ControlB> {
        self.reg(0x0F)
    }

    /// The serial port's data register, `$DC0C` / `$DD0C`: the byte to send, or the byte
    /// received, 8 bits one after the other on the SP line of the userport.
    ///
    /// To send, set [`ControlA::SERIAL_OUT`] with timer A running: it sets the pace. Then
    /// each write sends a byte, and [`CiaInterrupts::SERIAL`] says when it is out.
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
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

    /// Timer A's count now (`$DC04`/`$DC05`, `$DD04`/`$DD05`). It counts down, once per
    /// clock cycle (or as [`ControlA`] says), from the number of [`Cia::set_timer_a`] to 0,
    /// and then starts from that number again. It never shows 0: started with N, it shows N
    /// for two cycles and comes round every N + 1 cycles.
    ///
    /// (The 16 bits are in two registers. This reads the high byte, the low byte and the
    /// high byte again, and the low byte once more if the high byte has changed, so a
    /// change in between can't give a number 256 off.)
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
    /// let t = CIA2.timer_a();
    /// ```
    #[inline]
    pub fn timer_a(self) -> u16 {
        self.timer(4)
    }

    /// Sets the number timer A starts from, and starts from again each time it has
    /// reached 0. A timer that stands still takes it over at once; a running one at its
    /// next start, or at once with [`ControlA::LOAD`].
    ///
    /// It writes the low byte, then the high byte (`$DC04`/`$DC05`, `$DD04`/`$DD05`). With
    /// N, the timer reaches 0 every N + 1 cycles. What it starts from can't be read back:
    /// [`Cia::timer_a`] gives the count.
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
    /// CIA2.set_timer_a(19655); // one frame on PAL: 19656 cycles, one is for starting again
    /// ```
    #[inline]
    pub fn set_timer_a(self, latch: u16) {
        self.set_latch(4, latch)
    }

    /// Timer B's count now (`$DC06`/`$DC07`, `$DD06`/`$DD07`), like [`Cia::timer_a`]. Timer
    /// B can also count timer A's underflows ([`ControlB::COUNT_TIMER_A`]).
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
    /// let t = CIA2.timer_b();
    /// ```
    #[inline]
    pub fn timer_b(self) -> u16 {
        self.timer(6)
    }

    /// Sets the number timer B starts from (`$DC06`/`$DC07`, `$DD06`/`$DD07`), like
    /// [`Cia::set_timer_a`].
    ///
    /// ```ignore
    /// use c64::cia::CIA2;
    /// CIA2.set_timer_b(10);
    /// ```
    #[inline]
    pub fn set_timer_b(self, latch: u16) {
        self.set_latch(6, latch)
    }

    /// What has happened since the last time you asked: a timer reached 0, the
    /// alarm time came, ... **Asking clears it**, so keep the answer.
    ///
    /// It reads the interrupt control register (`$DC0D` / `$DD0D`, see [`CiaInterrupts`]).
    /// The read also lets go of the chip's interrupt line. The KERNAL's interrupt handler
    /// reads CIA 1's 60 times per second: while it runs, ask CIA 2.
    ///
    /// ```ignore
    /// use c64::cia::{CIA2, CiaInterrupts};
    /// if CIA2.interrupts().contains(CiaInterrupts::TIMER_A) {
    ///     println!("The timer has reached 0.");
    /// }
    /// ```
    #[inline(always)]
    pub fn interrupts(self) -> CiaInterrupts {
        self.reg::<CiaInterrupts>(0x0D).read()
    }

    /// Lets these events interrupt the program (CIA 1: IRQ, CIA 2: NMI); the
    /// others stay as they are. An interrupt without a function to handle it
    /// can stop the program: `c64-irq` sets up both together.
    ///
    /// It writes the bits with bit 7 set to the interrupt control register (`$DC0D` /
    /// `$DD0D`). CIA 2's NMI can't be blocked, and it comes only on a change: one that the
    /// handler doesn't acknowledge with [`Cia::interrupts`] blocks all later ones.
    ///
    /// ```ignore
    /// use c64::cia::{CIA1, CiaInterrupts};
    /// CIA1.enable_interrupts(CiaInterrupts::TIMER_A); // the KERNAL's jiffy IRQ
    /// ```
    #[inline(always)]
    pub fn enable_interrupts(self, which: CiaInterrupts) {
        self.reg::<u8>(0x0D).write(0x80 | (which.bits() & 0x1F));
    }

    /// These events no longer interrupt the program; the others stay as they are. The chip
    /// still notes them for [`Cia::interrupts`].
    ///
    /// It writes the bits with bit 7 clear to the interrupt control register (`$DC0D` /
    /// `$DD0D`). Switching off CIA 1's timer A stops the KERNAL's interrupt: no keyboard and
    /// no KERNAL clock until it is switched on again.
    ///
    /// ```ignore
    /// use c64::cia::{CIA1, CiaInterrupts};
    /// CIA1.disable_interrupts(CiaInterrupts::all()); // no KERNAL IRQ
    /// ```
    #[inline(always)]
    pub fn disable_interrupts(self, which: CiaInterrupts) {
        self.reg::<u8>(0x0D).write(which.bits() & 0x1F);
    }

    /// The time of day. (All four values are from the same moment.)
    ///
    /// It reads the hours (`$xB`), minutes, seconds and tenths (`$x8`). Reading the hours
    /// holds the other three as they were until the tenths are read; the clock goes on
    /// meanwhile. The registers count in decimal digits (BCD); this turns them into numbers.
    ///
    /// ```ignore
    /// use c64::cia::CIA1;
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

    /// Sets the time of day and starts the clock.
    ///
    /// The clock counts the waves of the mains power. Set
    /// [`ControlA::TOD_50HZ`] where that has 50 Hz (Europe), or it runs at the
    /// wrong speed. A peculiarity of the chip: writing 12 as the hour swaps
    /// morning and afternoon; use 1–11, or expect that.
    ///
    /// It clears [`ControlB::ALARM`], then writes hours, minutes, seconds and tenths. The
    /// clock stands still from the hours to the tenths, and runs from there.
    ///
    /// ```ignore
    /// use c64::cia::{CIA1, Tod};
    /// CIA1.set_tod(Tod { hours: 9, pm: false, minutes: 30, seconds: 0, tenths: 0 });
    /// ```
    #[inline]
    pub fn set_tod(self, t: Tod) {
        self.control_b().modify(|c| c - ControlB::ALARM - ControlB::LOAD);
        self.write_tod(t);
    }

    /// Sets the alarm: when the clock reaches this time, [`Cia::interrupts`]
    /// reports [`CiaInterrupts::TOD_ALARM`].
    ///
    /// It sets [`ControlB::ALARM`], writes the time to the same registers as
    /// [`Cia::set_tod`], and clears `ALARM` again. The clock goes on unchanged. The alarm
    /// can't be read back.
    ///
    /// ```ignore
    /// use c64::cia::{CIA1, Tod};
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
