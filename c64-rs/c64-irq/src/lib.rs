//! Functions that the C64 calls by itself: at an exact line of the picture, or many
//! times per second.
//!
//! # What an interrupt is
//!
//! Your program runs from top to bottom. An **interrupt** stops it for a moment, calls
//! a function (the **handler**), and lets it go on as if nothing had happened. Music
//! that plays on while the game runs, two background colours on one screen, more than
//! eight sprites: all of this is done with interrupts.
//!
//! # Two colours on one screen
//!
//! The VIC draws the picture line by line. A **raster interrupt** comes when it
//! reaches a certain line: change the colour there, and the rest of the picture has
//! the new one. This is a complete program:
//!
//! ```ignore
#![doc = include_str!("../examples/two_colors.rs")]
//! ```
//!
//! [`Raster::new`] makes an entry of the table, [`set_rasters`] starts it. Line 51 is
//! the first of the screen, 250 the last ([`vic::FIRST_LINE`], [`vic::LAST_LINE`]); the
//! border is above and below. The guide's page "Interrupts and the raster beam" tells the
//! whole story, with pictures.
//!
//! # Many times per second
//!
//! - In every picture, 50 times per second (60 on NTSC): a table with one entry, for
//!   example in line 251, below the screen. That is the place for music and for moving
//!   things.
//! - At any other speed: a [`Timer`] and [`set_cia1_handler`]. The example `stopwatch`
//!   shows it.
//! - For [`frames`], [`critical`] and the other functions there is nothing to set up:
//!   [`install`] happens by itself.
//!
//! # Rules for handlers
//!
//! 1. **Write `extern "C" fn name()`.** The interrupt code is assembly and calls
//!    functions the way C does.
//! 2. **Be quick.** A picture has 19,656 clock cycles on a PAL C64 (312 lines of 63),
//!    17,095 on an NTSC one (263 of 65), for everything. While a handler runs, the main
//!    program stands still and other interrupts wait.
//! 3. **Share variables with [`zero_page!`](c64_mem::zero_page)** or
//!    [`ZeroPage`]. If a shared value has more than one byte, the main program reads
//!    and writes it inside [`critical`].
//! 4. **Don't print** and don't allocate memory in a handler: the main program could be
//!    in the middle of the same thing.
//! 5. **Change `$D011`** (screen on/off, vertical scrolling) **with
//!    [`modify_control1`]** while raster interrupts run, also in the main program.
//!
//! If the screen flickers or the program hangs, a handler usually takes too long.
//!
//! # When exactly does a handler start?
//!
//! 4 to 5 lines after its line begins (the entry code alone takes about 300 cycles before
//! it calls the handler), and not always after the same time: it varies by about a line.
//! To change a colour exactly between two characters, or to open the border, use
//! [`Raster::stable`]: its handler starts on the same clock cycle in every picture. The
//! example `stable_split` shows the difference.
//!
//! # For experts
//!
//! - Works with the KERNAL in (vector $0314; its 60 Hz interrupt goes on, so keyboard
//!   and clock work) and without it (after [`c64_mem::prepare!`], vector $FFFE).
//! - Handlers run with IRQs blocked, on their own 256-byte stack ([`irq_stack_used`]).
//!   The entry code is assembly and saves what compiled Rust uses (A, X, Y and 20 bytes
//!   of the compiler's registers); cycle counts are in `asm/entry.s`. An interrupt costs
//!   about 400 to 500 cycles even if its handler does nothing. The entry code programs the next
//!   line before it calls the handler, so a slow handler delays the next one but loses
//!   none.
//! - No KERNAL calls in handlers.
//! - NMIs: [`set_nmi_handler`].

#![no_std]
#![warn(missing_docs)]

use c64_mem::{Area, ZeroPage, current, without_irqs};
use c64_sys::cia::{CIA1, CIA2, Cia, CiaInterrupts, ControlA, ControlB};
use c64_sys::map;
use c64_sys::vic::{self, Control1, Control2, Interrupts, Mode};

unsafe extern "C" {
    fn c64_irq_again_off();
    fn c64_irq_entry_ram();
    fn c64_irq_entry_kernal();
    fn c64_nmi_entry();
    static mut c64_irq_ptr: *const Raster;
    static mut c64_irq_first: *const Raster;
    static mut c64_irq_count: u8;
    static mut c64_irq_left: u8;
    static mut c64_irq_chain: u8;
    static mut c64_irq_frames: u16;
    static mut c64_irq_old: u16;
    static mut c64_irq_tick_vec: u16;
    static mut c64_background_vec: unsafe extern "C" fn();
    static mut c64_background_next: u16;
    static mut c64_background_busy: u8;
    fn c64_background_entry();
    fn c64_irq_exit();
    static mut c64_irq_compare8: u8;
    static mut c64_irq_cia: u8;
    static mut c64_irq_tick: u8;
    static mut c64_irq_other_vec: extern "C" fn();
    static mut c64_irq_stack: [u8; 256];
    fn c64_stable_measure() -> u16;
    fn c64_stable_sample(n: u8) -> u8;
    fn c64_stable_shift(once: u8, latch: u8);
    static mut c64_beam_good: u8;
    static mut c64_beam_bad: u8;
    static mut c64_beam_cycles: u8;
    static c64_beam_slide: u8;
    fn c64_irq_replace(index: u8, last: u8, at: *mut Raster, entry: *const Raster) -> u8;
    static mut c64_nmi_vec: extern "C" fn(CiaInterrupts);
    static mut c64_nmi_config: u8;
    static mut c64_nmi_missed: u8;
}

/// The smallest distance between two lines of a raster table, 4 lines: when an entry's
/// interrupt comes, up to 3 lines pass before the entry code has told the VIC the next
/// entry's line: the processor finishes what it does, the KERNAL's 60 Hz interrupt may
/// come first, and the entry code itself takes about 150 cycles to get there (166 with
/// the KERNAL in; `asm/entry.s`). A line that close would already be over.
///
/// [`set_rasters`] panics if two entries are closer. A [`Raster::stable`] entry's
/// interrupt comes 8 lines before its line: count from there.
///
/// ```ignore
/// extern "C" fn white() {
///     vic::BORDER.write(Color::White);
/// }
/// extern "C" fn black() {
///     vic::BORDER.write(Color::Black);
/// }
/// // The narrowest bar you can make with two entries. Its edges tremble by about
/// // a line: Raster::stable makes them exact.
/// static BAR: [Raster; 2] = [Raster::new(100, white), Raster::new(100 + irq::MIN_DISTANCE, black)];
/// irq::set_rasters(&BAR);
/// ```
pub const MIN_DISTANCE: u16 = 4;

/// Lines between the interrupt of a [`Raster::stable`] entry and its handler
/// (`asm/entry.s`).
const STABLE_LEAD: u16 = 8;

/// One entry of a raster table: a line of the picture and the function to call there.
///
/// Make entries with [`Raster::new`] (the handler starts 4 to 5 lines after the line) or
/// [`Raster::stable`] (on the same clock cycle in every picture), put them into a `static`
/// array, lines going up, and start it with [`set_rasters`]. Both are `const fn`: a line
/// that doesn't exist is an error when you build the program. Each entry has 8 bytes.
///
/// ```ignore
/// extern "C" fn sky() {
///     vic::BACKGROUND0.write(Color::LightBlue);
/// }
/// extern "C" fn ground() {
///     vic::BACKGROUND0.write(Color::Green);
/// }
/// static TABLE: [Raster; 2] = [Raster::new(40, sky), Raster::new(180, ground)];
/// irq::set_rasters(&TABLE);
/// ```
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Raster {
    /// The compare line, bits 0-7.
    line: u8,
    /// Bit 7: bit 8 of the compare line. [`STABLE`], [`DIRECT`], [`PATIENT`], and from [`LEAD`] on the lines
    /// between the interrupt and the entry's line.
    flags: u8,
    handler: extern "C" fn(),
    /// For the routine of a direct entry.
    arg: Arg,
    /// From the compare line on so many lines must be free until the next entry's.
    span: u8,
}

const STABLE: u8 = 1;
const DIRECT: u8 = 2;
/// A direct entry that can begin a line later than its interrupt would, if it follows another one.
const PATIENT: u8 = 4;
const LEAD: u8 = 8;

/// What a direct entry's routine gets: three bytes, or a list and its length.
#[doc(hidden)]
#[repr(C)]
#[derive(Clone, Copy)]
pub union Arg {
    bytes: [u8; 3],
    list: List,
}

#[doc(hidden)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct List {
    at: *const u8,
    len: u8,
}

// SAFETY: the pointer comes from a `&'static [u8]` and is only read.
unsafe impl Sync for Raster {}
// SAFETY: the same.
unsafe impl Send for Raster {}

#[cfg(target_pointer_width = "16")] // rustdoc runs for the PC
const _: () = assert!(size_of::<Raster>() == 8, "asm/entry.s: the size of an entry");

impl Raster {
    /// An entry that calls `handler` when the VIC reaches `line`: for a colour that
    /// changes there, music, or moving things once per picture. For a change in the middle
    /// of a line that must not tremble take [`Raster::stable`].
    ///
    /// How it works: the VIC compares the line it is drawing with a number in its
    /// registers ($D012, and bit 7 of $D011 for lines from 256 on) and interrupts the
    /// processor when they are equal. The handler starts 4 to 5 lines later, after the
    /// entry code has saved the registers (`asm/entry.s`). That time varies by about a line
    /// from picture to picture: the processor first finishes the instruction it is in, and
    /// the VIC may be reading a *bad line*, where it stops the processor for about 40
    /// cycles to fetch the next row of text.
    ///
    /// Lines: 51 is the first one of the screen, 250 the last. All of them: 0 to 311 on a PAL
    /// C64, 0 to 262 on an NTSC one. Stay below 262 for a program that runs on both: a line
    /// that doesn't exist never comes, and the entries after it don't either.
    ///
    /// Panics if `line` is 312 or more; in a `static`, as here, the program then doesn't
    /// compile.
    ///
    /// ```ignore
    /// extern "C" fn move_everything() {}
    /// static TABLE: [Raster; 1] = [Raster::new(251, move_everything)];
    /// irq::set_rasters(&TABLE);
    /// ```
    ///
    /// See also [`MIN_DISTANCE`], the smallest step from one entry's line to the next.
    pub const fn new(line: u16, handler: extern "C" fn()) -> Raster {
        assert!(line < 312, "Raster::new: the C64 has raster lines 0 to 311 (NTSC: 262)");
        Raster { line: line as u8, flags: ((line >> 8) as u8) << 7, handler, arg: Arg { bytes: [0; 3] }, span: MIN_DISTANCE as u8 }
    }

    /// An entry whose handler starts on exactly the same clock cycle in every frame, so
    /// that a change in the middle of a line doesn't tremble. Call
    /// [`start_stable_timer`] once before [`set_rasters`].
    ///
    /// `line` is 8 to 256, or 264 to 311 on a PAL C64. It costs 8 lines of computing
    /// time: its interrupt comes 8 lines before `line`, and the entry code waits for the
    /// right moment. The example `stable_split` is a complete program.
    ///
    /// How it works: [`start_stable_timer`] has set up a timer of CIA 2 that counts the
    /// cycles of each line in step with the raster beam. The entry code reads it and waits
    /// the rest of the line, cycle by cycle (`asm/stable.s`).
    ///
    /// Panics if `line` is below 8, 257 to 263, or 312 and more; in a `static`, as here,
    /// the program then doesn't compile. [`set_rasters`] panics if [`start_stable_timer`]
    /// wasn't called.
    ///
    /// ```ignore
    /// extern "C" fn split() {
    ///     vic::BACKGROUND0.write(Color::Red);
    /// }
    /// static TABLE: [Raster; 1] = [Raster::stable(100, split)];
    /// irq::start_stable_timer();
    /// irq::set_rasters(&TABLE);
    /// ```
    ///
    /// For experts: the handler's first instruction starts 3 cycles before $D012 shows
    /// `line`. What the handler does is only as stable as its own code: no branches that
    /// depend on changing data; write it in assembly, or check the compiled code.
    ///
    /// Right after a bad line (the first line of a row of text, 51, 59, ... 243) the handler
    /// starts **one line later**, on the same cycle, in every frame: for `line` 52, 60, ... 244.
    /// The entries of `c64::copper` are exact there, too. Sprites in the line before `line` can move
    /// the start, the same in every frame. If another handler or sprites on all 8 lines make it late,
    /// it starts on the right cycle of a later line. An NMI in the last line before it moves
    /// that one start.
    pub const fn stable(line: u16, handler: extern "C" fn()) -> Raster {
        assert!(line < 312, "Raster::stable: the C64 has raster lines 0 to 311 (NTSC: 262)");
        assert!(line >= STABLE_LEAD && (line - STABLE_LEAD) >> 8 == (line - 1) >> 8, "Raster::stable: the line must be 8 to 256, or 264 to 311");
        let mut r = Raster::new(line - STABLE_LEAD, handler);
        r.flags |= STABLE + STABLE_LEAD as u8 * LEAD;
        r
    }

    /// An entry that an assembly routine handles without saving registers: for `c64::copper`.
    /// `lead` lines before `line` (8 to 15) comes the interrupt. The rules are in `asm/beam.s`.
    ///
    /// # Safety
    /// `routine` must be one of those.
    #[doc(hidden)]
    #[inline(always)]
    pub const unsafe fn direct(line: u16, lead: u8, routine: extern "C" fn(), bytes: [u8; 2]) -> Raster {
        // asm/beam.s: how to see that the line before is a bad one, 48 to 247.
        let before = line.wrapping_sub(1);
        let bad = if before.wrapping_sub(48) < 200 { 0x10 | before as u8 & 7 } else { 0xFF };
        Raster::placed(line, lead, routine, Arg { bytes: [bytes[0], bytes[1], bad] }, 0)
    }

    /// A [`direct`](Raster::direct) entry whose routine works on `lines` lines from `line` on: the next entry of the
    /// table must come after them (`c64::fx`).
    ///
    /// # Safety
    /// The same.
    #[doc(hidden)]
    #[inline(always)]
    pub const unsafe fn direct_lines(line: u16, lead: u8, routine: extern "C" fn(), bytes: [u8; 2], lines: u8) -> Raster {
        assert!(lead as u16 + 1 + lines as u16 <= 255, "irq: an entry can take 240 lines at most");
        let before = line.wrapping_sub(1);
        let bad = if before.wrapping_sub(48) < 200 { 0x10 | before as u8 & 7 } else { 0xFF };
        Raster::placed(line, lead, routine, Arg { bytes: [bytes[0], bytes[1], bad] }, lines)
    }

    /// The entry with everything in it, built in one go: programs call this while they run, and copying
    /// the 8 bytes from function to function took more time than the rest.
    #[inline(always)]
    const fn placed(line: u16, lead: u8, routine: extern "C" fn(), arg: Arg, lines: u8) -> Raster {
        assert!(line < 312, "copper: the C64 has raster lines 0 to 311 (NTSC: 262)");
        assert!(line >= 16, "copper: the line must be at least 16; nobody can see the lines before");
        let compare = line - lead as u16;
        let kind = DIRECT + lead * LEAD + if lead > 8 { PATIENT } else { 0 };
        let high = if compare >= 256 { 0x80 } else { 0 };
        Raster { line: compare as u8, flags: kind | high, handler: routine, arg, span: lead + 1 + lines }
    }

    /// A [`direct`](Raster::direct) entry with a byte for each of the lines from `line` on.
    ///
    /// # Safety
    /// The same.
    #[doc(hidden)]
    #[inline(always)]
    pub const unsafe fn direct_list(line: u16, lead: u8, routine: extern "C" fn(), list: &'static [u8]) -> Raster {
        assert!(!list.is_empty() && list.len() <= 240, "copper: a list must have 1 to 240 entries, one for each line");
        assert!(line + list.len() as u16 <= 312, "copper: the list goes beyond the last line of the picture");
        let len = list.len() as u8;
        Raster::placed(line, lead, routine, Arg { list: List { at: list.as_ptr(), len } }, len)
    }

    /// The line this entry is for: the `line` given to [`Raster::new`] or
    /// [`Raster::stable`]. (A stable entry's interrupt comes 8 lines earlier; this is still
    /// the line where its handler starts.)
    ///
    /// ```ignore
    /// extern "C" fn music() {}
    /// assert_eq!(Raster::new(250, music).line(), 250);
    /// assert_eq!(Raster::stable(100, music).line(), 100);
    /// ```
    pub const fn line(&self) -> u16 {
        self.compare() + (self.flags as u16 & 0x78) / LEAD as u16
    }

    /// The line of the interrupt.
    const fn compare(&self) -> u16 {
        self.line as u16 | ((self.flags as u16 & 0x80) << 1)
    }

    /// Whether the entry `b` is far enough below this one. (The same in `asm/replace.s`.)
    const fn fits(&self, b: &Raster) -> bool {
        // One direct entry after the other: c64_irq_next in asm/entry.s.
        let early = if self.flags & DIRECT == 0 || b.flags & DIRECT == 0 {
            0
        } else if b.flags & PATIENT == 0 {
            1
        } else {
            2
        };
        b.compare() + early >= self.compare() + self.span as u16
    }
}

/// Panics if the entries of a table don't fit one after the other.
#[doc(hidden)]
pub const fn check(table: &[Raster]) {
    assert!(table.len() < 256, "irq::set_rasters: a table can have 255 entries at most");
    let mut i = 1;
    while i < table.len() {
        let (a, b) = (&table[i - 1], &table[i]);
        if a.flags & DIRECT == 0 {
            assert!(a.fits(b), "irq::set_rasters: the lines must go up, with at least 4 from one to the next (a stable entry begins 8 lines before its line)");
        } else {
            assert!(a.fits(b), "copper: the lines must go up, with at least 8 from one entry to the next, 10 before a bar or wave; after one of those count from its end");
        }
        i += 1;
    }
    if let Some(last) = table.last() {
        // 262 lines: the shortest frame (the oldest NTSC VIC).
        assert!(table.len() == 1 || table[0].compare() + 262 >= last.compare() + last.span as u16, "irq::set_rasters: the last line is too close to the first one of the next frame");
    }
}

/// Handlers for the sources other than the raster
/// (volatile, see [`without_irqs`]).
static CIA1_HANDLER: ZeroPage<Option<extern "C" fn(CiaInterrupts)>> = ZeroPage::new(None);
static VIC_HANDLER: ZeroPage<Option<extern "C" fn(Interrupts)>> = ZeroPage::new(None);
/// The vector in use: 0 = not installed, else its address ($0314 or $FFFE).
static VECTOR: ZeroPage<u16> = ZeroPage::new(0);
static mut OLD_NMI: u16 = 0;
/// Whether the KERNAL's handler gets timer A's interrupts (if the KERNAL is in).
static mut KERNAL_TICK: bool = false;
/// What to call when the background function is switched off; `None`: there is none.
static mut BACKGROUND_END: Option<fn()> = None;
static mut NMI_INSTALLED: bool = false;

/// Called by the entry code for every interrupt that isn't the raster's.
extern "C" fn other() {
    // SAFETY: the main program changes these only with IRQs blocked.
    unsafe {
        let v = vic::IRQ_STATUS.read() & vic::IRQ_ENABLE.read() & Interrupts::all() - Interrupts::IRQ - Interrupts::RASTER;
        if !v.is_empty() {
            vic::acknowledge(v);
            if let Some(h) = VIC_HANDLER.get() {
                h(v);
            }
        }
        // The entry code has read (and so acknowledged) CIA 1.
        let c = CiaInterrupts::from_bits_retain(core::ptr::addr_of!(c64_irq_cia).read_volatile());
        if c.contains(CiaInterrupts::TIMER_A) && core::ptr::addr_of!(c64_irq_tick).read_volatile() != 0 {
            c64_irq_chain = 1;
        }
        if let (Some(h), true) = (CIA1_HANDLER.get(), c.contains(CiaInterrupts::IRQ)) {
            h(c);
        }
    }
}

/// Runs `f` without being interrupted: for reading or changing a value of more than one
/// byte that a handler uses, too.
///
/// Without it the handler could come in between, and you get the first byte from before
/// and the second from after its change. Values of one byte don't need it.
///
/// It sets the processor's interrupt flag (`sei`) and afterwards puts it back as it was,
/// so calls can be nested. Interrupts that come meanwhile aren't lost, they wait: keep
/// `f` short, or a raster handler starts late and the picture shows it. NMIs
/// ([`set_nmi_handler`]) still come. The same as [`c64_mem::without_irqs`].
///
/// ```ignore
/// zero_page! { static SCORE: u16 = 0; } // a handler adds points
/// let score = irq::critical(|| SCORE.get());
/// irq::critical(|| SCORE.set(0)); // a new game
/// ```
#[inline]
pub fn critical<R>(f: impl FnOnce() -> R) -> R {
    without_irqs(f)
}

fn read16(a: u16) -> u16 {
    let p = a as *const u8;
    // SAFETY: the vectors, plain RAM (or ROM) reads.
    unsafe { p.read_volatile() as u16 | (p.add(1).read_volatile() as u16) << 8 }
}

fn write16(a: u16, v: u16) {
    let p = a as *mut u8;
    // SAFETY: the vectors are RAM, nothing else lives there.
    unsafe {
        p.write_volatile(v as u8);
        p.add(1).write_volatile((v >> 8) as u8);
    }
}

/// Prepares the C64 for the interrupts of this crate. You don't have to call it:
/// [`set_rasters`], [`set_cia1_handler`] and [`set_vic_handler`] do it when needed. A
/// second call does nothing.
///
/// Choose the memory configuration before (`c64_mem::prepare!`), and don't switch the
/// KERNAL in or out for good afterwards; [`c64_mem::with`] is fine.
///
/// ```ignore
/// irq::install();
/// ```
///
/// For experts: takes over the IRQ vector, $0314 while the KERNAL is in, $FFFE while
/// it is out, and remembers the old one for [`uninstall`]. Switches the VIC's interrupts
/// off ($D01A) and fills the handlers' stack with a pattern for [`irq_stack_used`]. With
/// the KERNAL, its 60 Hz interrupt goes on (see [`set_kernal_tick`]). In a program with
/// `c64::main!`, [`uninstall`] runs by itself at the end.
pub fn install() {
    critical(|| {
        if VECTOR.get() != 0 {
            return;
        }
        c64_mem::set_exit_hook(uninstall);
        // SAFETY: IRQs are blocked, nothing else uses the state.
        unsafe {
            c64_irq_chain = 0;
            core::ptr::addr_of_mut!(c64_irq_other_vec).write(other);
            CIA1_HANDLER.set(None);
            VIC_HANDLER.set(None);
            for b in (*core::ptr::addr_of_mut!(c64_irq_stack)).iter_mut() {
                *b = PAINT;
            }
            vic::IRQ_ENABLE.write(Interrupts::empty());
            vic::acknowledge(Interrupts::all());
            let (vector, entry) = if current().e000() == Area::Ram {
                (map::IRQ_VECTOR, c64_irq_entry_ram as *const () as usize as u16)
            } else {
                (map::VECTORS, c64_irq_entry_kernal as *const () as usize as u16)
            };
            c64_irq_old = read16(vector);
            write16(vector, entry);
            VECTOR.set(vector);
            BACKGROUND_END = None;
            set_kernal_tick(true);
        }
    })
}

/// Switches all interrupts of this crate off: raster table, timers, handlers.
/// Everything is as before [`install`].
///
/// In a program with `c64::main!` this happens by itself when the program ends.
///
/// It switches off the VIC's interrupts and CIA 1's, except timer A, which belongs to
/// the KERNAL; stops [`Timer::B2`] if [`start_stable_timer`] used it; takes the NMI
/// handler away ([`set_nmi_handler`]); and puts the old IRQ vector back. A later
/// [`set_rasters`] or `set_..._handler` installs everything again.
///
/// ```ignore
/// irq::uninstall();
/// ```
pub fn uninstall() {
    set_nmi_handler(None);
    critical(|| {
        // SAFETY: IRQs are blocked.
        unsafe {
            if VECTOR.get() != 0 {
                vic::IRQ_ENABLE.write(Interrupts::empty());
                vic::acknowledge(Interrupts::all());
                // Timer A stays: it is the KERNAL's.
                CIA1.disable_interrupts(CiaInterrupts::all() - CiaInterrupts::TIMER_A);
                if let Some(end) = BACKGROUND_END {
                    BACKGROUND_END = None;
                    end();
                    if VECTOR.get() == map::IRQ_VECTOR {
                        CIA1.disable_interrupts(CiaInterrupts::TIMER_A);
                    }
                }
                write16(VECTOR.get(), c64_irq_old);
                VECTOR.set(0);
                if CYCLES_PER_LINE.get() != 0 {
                    CYCLES_PER_LINE.set(0);
                    Timer::B2.stop();
                }
            }
        }
    })
}

/// Starts a table of raster interrupts: from now on each entry's function is called in
/// every frame, when the picture reaches its line. An empty table stops them.
///
/// The rules, checked here:
///
/// - The lines go up, with at least 4 from one to the next ([`MIN_DISTANCE`]).
///   [`Raster::stable`] entries begin 8 lines before their line; that counts here.
/// - The table's first entry in the next picture must also be 4 lines after its last,
///   counting the picture as 262 lines, the shortest there is (the first NTSC C64s):
///   with the first entry at line 10, the last can be at line 268 at most.
/// - 255 entries at most.
///
/// Panics if the table breaks one of them, or if it has stable entries and
/// [`start_stable_timer`] wasn't called.
///
/// How it works: it tells the VIC the line of the first entry that is at least 4 lines
/// below the beam now (or the table's first) and switches on its raster interrupt
/// ($D012, $D01A). From then on the entry code (`asm/entry.s`) tells the VIC the next
/// entry's line each time, before it calls the handler. Each entry costs about 500
/// cycles of entry code around its handler: 492 counted in `asm/entry.s`, 16 more with
/// the KERNAL in.
///
/// You can change the table at any time, also from a handler. The table must be
/// `'static`: the entry code reads it in every picture.
///
/// A handler that runs past the next line delays that line's handler, but
/// none is lost unless a whole picture passes.
///
/// ```ignore
/// extern "C" fn music() {}
/// static TABLE: [Raster; 1] = [Raster::new(251, music)];
/// irq::set_rasters(&TABLE);
/// irq::set_rasters(&[]); // off
/// ```
pub fn set_rasters(table: &'static [Raster]) {
    check(table);
    // SAFETY: the table is static.
    unsafe { start_table(table.as_ptr(), table.len() as u8) }
}

/// [`set_rasters`] without the check of the lines, for a table that can change while it runs.
///
/// # Safety
/// `first` must point to `count` entries as long as the table runs, and they may only change with
/// IRQs blocked.
#[doc(hidden)]
pub unsafe fn start_table(first: *const Raster, count: u8) {
    install();
    critical(|| {
        // SAFETY: IRQs are blocked; the entries: the caller's.
        unsafe {
            let entry = |i: u8| first.add(i as usize).read();
            assert!(CYCLES_PER_LINE.get() != 0 || (0..count).all(|i| entry(i).flags & (STABLE | DIRECT) == 0), "irq::set_rasters: the table has a Raster::stable or a copper entry. Call irq::start_stable_timer() before");
            assert!(VECTOR.get() != 0, "c64_irq::install first");
            let enabled = vic::IRQ_ENABLE.read() & (Interrupts::all() - Interrupts::IRQ - Interrupts::RASTER);
            // A routine of the old table may have waited for its line (asm/entry.s, c64_irq_again).
            c64_irq_again_off();
            if count == 0 {
                vic::IRQ_ENABLE.write(enabled);
                vic::acknowledge(Interrupts::RASTER);
                return;
            }
            // The first entry at least 4 lines ahead, else the table's first.
            let now = vic::raster_line() + MIN_DISTANCE;
            let i = (0..count).find(|&i| entry(i).compare() >= now).unwrap_or(0);
            c64_irq_first = first;
            c64_irq_count = count;
            c64_irq_ptr = first.add(i as usize);
            c64_irq_left = count - i;
            c64_irq_compare8 = entry(i).flags & 0x80;
            vic::set_raster_compare(entry(i).compare());
            vic::acknowledge(Interrupts::RASTER);
            vic::IRQ_ENABLE.write(enabled | Interrupts::RASTER);
        }
    })
}

/// Replaces the entry `index` of a table of `count` entries that runs, or doesn't run. Returns
/// false if it doesn't fit between the others; then nothing has changed.
///
/// # Safety
/// `first` must point to a table for [`start_table`], and `index` be smaller than `count`.
#[doc(hidden)]
pub unsafe fn replace_entry(first: *mut Raster, count: u8, index: u8, entry: Raster) -> bool {
    // SAFETY: the caller's.
    unsafe {
        match c64_irq_replace(index, count - 1, first.add(index as usize), &entry) {
            0 => return false,
            1 => {}
            // Its line is above the beam now: on with the next one.
            _ => start_table(first, count),
        }
    }
    true
}

/// Whether [`start_stable_timer`] was called.
#[doc(hidden)]
pub fn stable_timer_runs() -> bool {
    CYCLES_PER_LINE.get() != 0
}

/// CPU cycles per raster line; 0 = the stable timer doesn't run.
static CYCLES_PER_LINE: ZeroPage<u8> = ZeroPage::new(0);

/// Waits for line 8 in the upper border: 40 lines without bad lines ahead on
/// every VIC, and not the line 311 (262, 261) to 0 change, which $D012 shows
/// one cycle later than the others.
fn upper_border() {
    while vic::raster_line() < 48 {}
    while vic::raster_line() >= 48 {}
    vic::wait_line(8);
}

/// Prepares [`Raster::stable`]. Call it once, before [`set_rasters`].
///
/// It measures this C64 and returns the clock cycles per raster line: 63 on a PAL C64,
/// 65 on an NTSC one (64 on the very first NTSC C64s). So it works on all of them.
///
/// Takes about 5 pictures; interrupts wait and sprites are hidden meanwhile. From then on
/// [`Timer::B2`] is in use, until [`uninstall`]. Panics if the measuring goes wrong, which
/// happens when an [NMI handler](set_nmi_handler) is active: start that one later.
///
/// ```ignore
/// let cycles = irq::start_stable_timer();
/// println!("{}", if cycles == 63 { "PAL" } else { "NTSC" });
/// ```
///
/// For experts: CIA 2's timer B counts exactly one raster line, aligned to the beam
/// (ADR 0041).
pub fn start_stable_timer() -> u8 {
    critical(|| {
        CIA2.disable_interrupts(CiaInterrupts::TIMER_B);
        let sprites = vic::SPRITE_ENABLE.read();
        vic::SPRITE_ENABLE.write(c64_sys::vic::Sprites::empty());
        // Sprites being drawn now end before the next upper border.
        upper_border();
        // SAFETY: assembly; uses CIA 2 timer B.
        let cycles = ((unsafe { c64_stable_measure() } + 64) >> 7) as u8;
        assert!((63..=65).contains(&cycles), "irq::start_stable_timer: can't measure the raster lines. Is an NMI handler active?");
        CIA2.set_timer_b(cycles as u16 - 1);
        CIA2.control_b().write(ControlB::LOAD | ControlB::START);
        // What the timer must show when a new line is seen at once.
        let phase = cycles - 24;
        let mut seen = 0;
        // Coarse (one sample can be 6 cycles late), exact, check.
        for n in [1, 7, 7] {
            upper_border();
            // SAFETY: assembly; only reads.
            seen = unsafe { c64_stable_sample(n) };
            if seen != phase {
                let later = (phase + cycles - seen % cycles) % cycles;
                // SAFETY: assembly; changes CIA 2 timer B.
                unsafe { c64_stable_shift(cycles - 1 + later, cycles - 1) };
            }
        }
        assert!(seen == phase, "irq::start_stable_timer: can't align the timer. Is an NMI handler active?");
        vic::SPRITE_ENABLE.write(sprites);
        CYCLES_PER_LINE.set(cycles);
        // asm/beam.s: the slide has 60 bytes and takes one cycle more than the bytes it
        // runs through. With the way there (7 cycles more than without) it must take a line.
        // SAFETY: IRQs are blocked; the slide lies in one page.
        unsafe {
            c64_beam_good = core::ptr::addr_of!(c64_beam_slide) as usize as u8 + (68 - cycles);
            c64_beam_bad = c64_beam_good + 43;
            c64_beam_cycles = cycles;
        }
        cycles
    })
}

/// Changes the VIC's register [`CONTROL1`](vic::CONTROL1) at $D011 (screen on or off,
/// text or bitmap, 24 or 25 rows, vertical scrolling) while raster interrupts run. From
/// the main program or from a handler. `f` gets the register as it is and returns the new
/// value, which is written at once.
///
/// ```ignore
/// use c64::vic::Control1;
/// irq::modify_control1(|c| c - Control1::DISPLAY_ON); // screen off
/// irq::modify_control1(|c| c | Control1::DISPLAY_ON); // and on again
/// ```
///
/// Why not `vic::CONTROL1.modify`? One bit of this register is two things: when you read
/// it, it belongs to the line being drawn now; when you write it, to the line of the next
/// raster interrupt. Writing back what you read sends the interrupt to a wrong line now
/// and then. [`vic::set_scroll_y`] is no better while a table runs: it always writes the bit as 0, which
/// moves an interrupt meant for line 256 or later 256 lines up. This function writes the bit of
/// the raster table's next line instead, with IRQs blocked ([`critical`]).
pub fn modify_control1(f: impl FnOnce(Control1) -> Control1) {
    critical(|| {
        // SAFETY: a byte the entry code writes; IRQs are blocked.
        let bit8 = Control1::from_bits_retain(unsafe { core::ptr::addr_of!(c64_irq_compare8).read_volatile() } & 0x80);
        vic::CONTROL1.modify(|c| (f(c) - Control1::RASTER8) | bit8);
    })
}

/// [`vic::set_mode`] for programs with raster interrupts, and for the functions they call.
///
/// The mode (text, bitmap, multicolour, extended background colours) lives in two VIC
/// registers, $D011 and $D016. `vic::set_mode` reads and writes $D011 back, which can send
/// the next raster interrupt to a wrong line; this one changes it through
/// [`modify_control1`]. Both registers are written at once: called from a handler, the
/// mode changes at that handler's line.
///
/// Half picture, half text: the example `picture_and_text` is a complete program.
///
/// ```ignore
/// extern "C" fn picture() {
///     irq::set_mode(vic::Mode::Bitmap);
/// }
/// extern "C" fn text() {
///     irq::set_mode(vic::Mode::Text);
/// }
/// static TABLE: [Raster; 2] = [Raster::new(20, picture), Raster::new(150, text)];
/// irq::set_rasters(&TABLE);
/// ```
pub fn set_mode(mode: Mode) {
    critical(|| {
        vic::CONTROL2.modify(|c| (c - Control2::MULTICOLOR) | mode.control2());
        modify_control1(|c| (c - Control1::EXTENDED_COLOR - Control1::BITMAP) | mode.control1());
    })
}

/// Whether the KERNAL goes on reading the keyboard and counting its clock, 60 times per
/// second. At first it does. Switched off, your program has a few percent more computing
/// time (the KERNAL's part takes a thousand cycles and more each time), but the keyboard
/// is dead and the KERNAL's clock (TI, the "jiffies" at $A0–$A2) stands still.
///
/// No effect in a program without the KERNAL. (The KERNAL's part runs with interrupts
/// allowed, so it doesn't delay raster interrupts.)
///
/// ```ignore
/// irq::set_kernal_tick(false);
/// ```
pub fn set_kernal_tick(on: bool) {
    critical(|| {
        // SAFETY: IRQs are blocked, and handlers don't read it.
        unsafe { KERNAL_TICK = on };
        route_timer_a();
    })
}

/// Tells the entry code where timer A's interrupts go: to the background function, the KERNAL, both or
/// nowhere. IRQs are blocked.
fn route_timer_a() {
    // SAFETY: IRQs are blocked, only the entry code reads these.
    unsafe {
        let kernal = KERNAL_TICK && VECTOR.get() == map::VECTORS;
        let background = matches!(BACKGROUND_END, Some(_));
        c64_background_next = if kernal { c64_irq_old } else { c64_irq_exit as *const () as usize as u16 };
        c64_irq_tick_vec = if background { c64_background_entry as *const () as usize as u16 } else { c64_irq_old };
        core::ptr::addr_of_mut!(c64_irq_tick).write_volatile((kernal || background) as u8);
    }
}

/// For `c64-sound`: calls `f` 60 times per second, on PAL and NTSC, with interrupts allowed: it delays no raster
/// interrupt. `f` is assembly: A, X and Y are free, everything else it uses it must save itself. With
/// carry set at its end the KERNAL has its turn, too. `end` is called when that
/// stops, with interrupts blocked: in [`uninstall`], so also at the end of the program.
///
/// # Safety
///
/// `f` must do that: compiled Rust doesn't.
#[doc(hidden)]
pub unsafe fn set_background(f: unsafe extern "C" fn(), end: fn()) {
    install();
    critical(|| {
        // SAFETY: IRQs are blocked.
        unsafe {
            c64_background_vec = f;
            c64_background_busy = 0;
            BACKGROUND_END = Some(end);
        }
        route_timer_a();
        // Without the KERNAL its timer still runs at 60 Hz, but nobody wanted to know (`c64_mem::prepare!`).
        CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    })
}

/// For `c64-sound`: is there a background function?
#[doc(hidden)]
#[inline]
pub fn has_background() -> bool {
    // SAFETY: IRQs are blocked while it is read.
    VECTOR.get() != 0 && critical(|| unsafe { matches!(BACKGROUND_END, Some(_)) })
}

/// The function to call when [`Timer::B1`] (or [`Timer::A1`]) has run down: for
/// something that happens many times per second, at a speed you choose. `None` takes it
/// away again. It replaces the function set before; the timer itself is started with
/// [`Timer::start`].
///
/// CIA 1, the chip at $DC00 that also reads keyboard and joysticks, has two timers that
/// count clock cycles down; at 0 they interrupt the processor (an IRQ, like the raster
/// interrupts), and this function is called. It runs with IRQs blocked, like every
/// handler of this crate.
///
/// ```ignore
/// use c64::cia::CiaInterrupts;
/// use c64::irq::Timer;
///
/// zero_page! { static TICKS: u8 = 0; }
/// extern "C" fn tick(_why: CiaInterrupts) {
///     TICKS.set(TICKS.get().wrapping_add(1));
/// }
/// irq::set_cia1_handler(Some(tick));
/// Timer::B1.start(PAL_HZ / 100, true); // 100 times per second
/// ```
///
/// For experts: the argument has the sources that fired since the last interrupt. A CIA
/// also reports sources that are switched off, so test for the ones you use. Timer A
/// belongs to the KERNAL while it is in, and doesn't call the handler then. Other sources
/// are switched on with [`Cia::enable_interrupts`].
pub fn set_cia1_handler(h: Option<extern "C" fn(CiaInterrupts)>) {
    install();
    critical(|| CIA1_HANDLER.set(h))
}

/// The function to call when sprites touch each other or the picture, or when a light pen
/// sees the beam. `which` says what you want to know; `None` takes the handler away.
///
/// The VIC notices it while it draws: a sprite's dot on another sprite's dot, or on a
/// dot of the text or bitmap. Then it interrupts the processor, and the handler runs with
/// IRQs blocked. The raster interrupt is the VIC's, too, but it stays with
/// [`set_rasters`].
///
/// ```ignore
/// use c64::vic::Interrupts;
///
/// extern "C" fn crash(_why: Interrupts) {
///     vic::BORDER.write(Color::Red);
///     let _who = vic::SPRITE_SPRITE_COLLISION.read(); // reading clears it
/// }
/// irq::set_vic_handler(Interrupts::SPRITE_SPRITE, Some(crash));
/// ```
///
/// Read the collision register in the handler, as here: until then the VIC doesn't report
/// another one. Often it is simpler to read it once per frame and do without a handler.
///
/// (The argument has the sources that fired. Those not in `which` are switched off; the
/// raster table isn't affected.)
pub fn set_vic_handler(which: Interrupts, h: Option<extern "C" fn(Interrupts)>) {
    install();
    critical(|| {
        let keep = vic::IRQ_ENABLE.read() & Interrupts::RASTER;
        VIC_HANDLER.set(h);
        let which = if h.is_some() { which & (Interrupts::all() - Interrupts::IRQ - Interrupts::RASTER) } else { Interrupts::empty() };
        vic::acknowledge(which);
        vic::IRQ_ENABLE.write(which | keep);
    })
}

/// The function to call for **NMIs**, interrupts that nothing can hold back: the timers
/// [`Timer::A2`] and [`Timer::B2`], and the RESTORE key. `None` takes it away again.
///
/// It can come at any moment, also in the middle of another handler and inside
/// [`critical`]. That makes it exact, good for playing recorded sound, and difficult: share
/// only values of one byte with it. If you don't need that, take [`set_cia1_handler`].
/// Start the timers with [`Timer::start`] after this call: it switches CIA 2's interrupts
/// off first.
///
/// Its cost: the entry code takes about 400 cycles around the handler, even if it does
/// nothing (`asm/entry.s`).
///
/// ```ignore
/// use c64::cia::CiaInterrupts;
/// use c64::irq::Timer;
///
/// zero_page! { static COUNT: u8 = 0; }
/// extern "C" fn on_nmi(why: CiaInterrupts) {
///     if why.contains(CiaInterrupts::TIMER_A) {
///         COUNT.set(COUNT.get().wrapping_add(1));
///     }
/// }
/// irq::set_nmi_handler(Some(on_nmi));
/// Timer::A2.start(2000, true); // every 2000 clock cycles
/// ```
///
/// **Stop the timer before you use a disk drive.** The drive sends its bits at its own speed.
/// While your function runs, some get lost, and the KERNAL waits for them forever.
///
/// For experts: the argument has CIA 2's sources that fired; none of them means the
/// RESTORE key. The handler has a 128-byte stack of its own. An NMI that comes while it
/// runs is counted in [`nmi_missed`], not handled. With the KERNAL in (vector $0318), NMIs
/// inside a [`c64_mem::with`] that switches the KERNAL out are acknowledged, but don't
/// reach the handler. RS232 and RUN/STOP+RESTORE don't work while it is installed.
pub fn set_nmi_handler(h: Option<extern "C" fn(CiaInterrupts)>) {
    // NMIs can come in between: silence CIA 2 first. RESTORE can still hit
    // between the two bytes of the vector; nothing can prevent that.
    CIA2.disable_interrupts(CiaInterrupts::all());
    let _ = CIA2.interrupts();
    let ram = current().e000() == Area::Ram;
    let vector = if ram { map::NMI_VECTOR } else { map::VECTORS + 4 };
    // SAFETY: no CIA NMI can come; see above.
    unsafe {
        match h {
            Some(h) => {
                c64_mem::set_exit_hook(uninstall);
                core::ptr::addr_of_mut!(c64_nmi_vec).write_volatile(h);
                core::ptr::addr_of_mut!(c64_nmi_config).write_volatile(current().bits());
                core::ptr::addr_of_mut!(c64_nmi_missed).write_volatile(0);
                if !NMI_INSTALLED {
                    OLD_NMI = read16(vector);
                    NMI_INSTALLED = true;
                    write16(vector, c64_nmi_entry as *const () as usize as u16);
                }
            }
            None => {
                if NMI_INSTALLED {
                    write16(vector, OLD_NMI);
                    NMI_INSTALLED = false;
                }
            }
        }
    }
}

/// How many NMIs were lost because the handler was still busy with the one before, since
/// [`set_nmi_handler`]. If this isn't 0, the handler is too slow or the timer too fast:
/// let the timer run slower ([`Timer::start`]), or make the handler shorter. (After 255 it
/// starts again at 0.)
///
/// ```ignore
/// use c64::cia::CiaInterrupts;
/// use c64::irq::Timer;
///
/// extern "C" fn sample(_: CiaInterrupts) {}
/// irq::set_nmi_handler(Some(sample));
/// Timer::A2.start(2000, true);
/// vic::wait_frames(50); // a second on PAL
/// assert_eq!(irq::nmi_missed(), 0); // none lost meanwhile
/// ```
pub fn nmi_missed() -> u8 {
    // SAFETY: a byte the entry code writes.
    unsafe { core::ptr::addr_of!(c64_nmi_missed).read_volatile() }
}

/// Pictures since the program began, counted by the raster interrupts: one each time the
/// table of [`set_rasters`] begins its next round, 50 a second on PAL, 60 on NTSC. After 65,535 it
/// starts at 0 again, so compare with `wrapping_sub`. It stands still while no table runs.
///
/// Unlike a loop that waits for a line ([`vic::wait_frames`]), it misses no picture while the main
/// program is busy: what a demo needs to change its parts in time (`c64::demo`).
///
/// It is counted after the handler of the table's last entry, so it delays no entry. The cost, from
/// the cycles counted in `asm/entry.s`: 17 cycles after each entry's handler, 8 more after the last.
/// Reading it blocks no interrupt: if the counter changes between its two bytes, it reads again.
///
/// ```ignore
/// let start = irq::frames();
/// while irq::frames().wrapping_sub(start) < 100 {
///     // two seconds on PAL
/// }
/// ```
pub fn frames() -> u16 {
    let p = core::ptr::addr_of!(c64_irq_frames) as *const u8;
    // Without blocking interrupts, which would delay raster entries in a loop that asks again and again:
    // if the high byte has changed meanwhile, the low one is read again.
    loop {
        // SAFETY: plain reads of the two bytes the entry code counts.
        let (h, l, h2) = unsafe { (p.add(1).read_volatile(), p.read_volatile(), p.add(1).read_volatile()) };
        if h == h2 {
            return u16::from_le_bytes([l, h]);
        }
    }
}

const PAINT: u8 = 0xA5;

/// How much of their 256 bytes of stack the interrupt handlers have needed at most. If it
/// comes close to 256, use smaller local variables in the handlers: what goes beyond
/// destroys other variables.
///
/// The IRQ handlers (raster, CIA 1, VIC) share a stack of their own, apart from the main
/// program's. [`install`] fills it with a pattern, and this function counts the bytes
/// that no longer have it (a loop over up to 256 bytes). The NMI handler has another
/// stack, of 128 bytes, which isn't counted here.
///
/// ```ignore
/// assert!(irq::irq_stack_used() < 200);
/// ```
pub fn irq_stack_used() -> u16 {
    let p = core::ptr::addr_of!(c64_irq_stack) as *const u8;
    let mut i = 0;
    // SAFETY: inside the stack.
    while i < 256 && unsafe { p.add(i).read_volatile() } == PAINT {
        i += 1;
    }
    256 - i as u16
}

#[doc(no_inline)]
pub use c64_sys::cpu::{NTSC_HZ, PAL_HZ};

/// The four timers that can call a function of yours. **Take `B1`**, it is free in every
/// program, and give it a function with [`set_cia1_handler`].
///
/// A timer counts clock cycles: about a million per second ([`PAL_HZ`], [`NTSC_HZ`]).
/// `PAL_HZ / 100` cycles are a hundredth of a second.
///
/// Each of the C64's two CIA chips has two timers, A and B. Those of CIA 1 ($DC00) call
/// the function of [`set_cia1_handler`] with an IRQ, an interrupt that waits while
/// [`critical`] runs; those of CIA 2 ($DD00) call the one of [`set_nmi_handler`] with an
/// NMI, which nothing holds back. [`Timer::start`] and [`Timer::stop`] work for all four.
///
/// ```ignore
/// use c64::cia::CiaInterrupts;
/// use c64::irq::Timer;
///
/// static TICKS: mem::ZeroPage<u16> = mem::ZeroPage::new(0);
/// extern "C" fn tick(_: CiaInterrupts) {
///     TICKS.set(TICKS.get().wrapping_add(1));
/// }
///
/// irq::set_cia1_handler(Some(tick));
/// Timer::B1.start(PAL_HZ / 100, true); // 100 times per second
///
/// // The two timers of CIA 2 have a function of their own.
/// extern "C" fn flash(_: CiaInterrupts) {
///     vic::BORDER.modify(|c| Color::from_nibble(c as u8 + 1));
/// }
/// irq::set_nmi_handler(Some(flash));
/// Timer::A2.start(PAL_HZ / 50, true);
/// Timer::B2.start(PAL_HZ / 20, false); // once, in a 20th of a second
///
/// Timer::A1.stop(); // the KERNAL's: now it doesn't look at the keyboard any more
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    /// CIA 1 timer A: it belongs to the KERNAL, for reading the keyboard. Free only in
    /// programs without the KERNAL, and not while `c64::sound` plays: it counts the time for it, too. Calls the function
    /// of [`set_cia1_handler`].
    A1,
    /// CIA 1 timer B: free, except while a disk drive or the tape is working: the KERNAL
    /// uses it then, and it stands still afterwards. [`start`](Timer::start) it again. Calls
    /// the function of [`set_cia1_handler`].
    B1,
    /// CIA 2 timer A: free. Calls the function of [`set_nmi_handler`].
    A2,
    /// CIA 2 timer B: free, if you don't use [`start_stable_timer`]. Calls the function of
    /// [`set_nmi_handler`].
    B2,
}

impl Timer {
    const fn parts(self) -> (Cia, CiaInterrupts) {
        match self {
            Timer::A1 => (CIA1, CiaInterrupts::TIMER_A),
            Timer::B1 => (CIA1, CiaInterrupts::TIMER_B),
            Timer::A2 => (CIA2, CiaInterrupts::TIMER_A),
            Timer::B2 => (CIA2, CiaInterrupts::TIMER_B),
        }
    }

    /// Starts the timer. After `cycles` clock cycles (2 to 65536) it calls the handler:
    /// again and again with `repeat`, otherwise once.
    ///
    /// 65,536 cycles are about 1/15 of a second; for something slower, count in the
    /// handler. Don't go far below 1,000: an interrupt costs about 400 cycles and more even
    /// if the handler does nothing (`asm/entry.s`). Panics if `cycles` is out of range.
    ///
    /// It stops the timer, loads it with `cycles - 1` (the CIA counts down to 0 and starts
    /// again one cycle later), switches its interrupt on and starts it. The timer counts the
    /// processor's cycles, which run a little faster on NTSC: for the same speed on both,
    /// count from [`PAL_HZ`] on a PAL C64 and from [`NTSC_HZ`] on an NTSC one.
    ///
    /// ```ignore
    /// use c64::irq::Timer;
    /// Timer::B1.start(PAL_HZ / 200, true); // 200 times per second (on PAL)
    /// ```
    pub fn start(self, cycles: u32, repeat: bool) {
        assert!(cycles >= 2 && cycles <= 0x1_0000, "Timer::start: cycles must be 2 to 65536. For something slower, count in the handler");
        // The timer counts down to 0 and reloads one cycle later.
        let latch = (cycles - 1) as u16;
        self.stop();
        let (cia, source) = self.parts();
        match self {
            Timer::A1 | Timer::A2 => {
                cia.set_timer_a(latch);
                let once = if repeat { ControlA::empty() } else { ControlA::ONE_SHOT };
                cia.enable_interrupts(source);
                cia.control_a().modify(|c| (c & (ControlA::TOD_50HZ | ControlA::SERIAL_OUT)) | once | ControlA::LOAD | ControlA::START);
            }
            Timer::B1 | Timer::B2 => {
                cia.set_timer_b(latch);
                let once = if repeat { ControlB::empty() } else { ControlB::ONE_SHOT };
                cia.enable_interrupts(source);
                cia.control_b().modify(|c| (c & ControlB::ALARM) | once | ControlB::LOAD | ControlB::START);
            }
        }
    }

    /// Stops the timer: the handler isn't called any more for it. Its interrupt is switched
    /// off in the CIA, and it stops counting. [`start`](Timer::start) starts it again.
    ///
    /// ```ignore
    /// irq::Timer::B1.stop();
    /// ```
    pub fn stop(self) {
        let (cia, source) = self.parts();
        cia.disable_interrupts(source);
        match self {
            Timer::A1 | Timer::A2 => cia.control_a().modify(|c| c - ControlA::START - ControlA::LOAD),
            Timer::B1 | Timer::B2 => cia.control_b().modify(|c| c - ControlB::START - ControlB::LOAD),
        }
    }
}
