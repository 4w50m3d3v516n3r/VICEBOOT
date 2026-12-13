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
//! the first of the screen, 250 the last; the border is above and below.
//!
//! # Many times per second
//!
//! - In every frame, 50 or 60 times per second: a table with one entry, for example in
//!   line 251. That is the place for music and for moving things.
//! - At any other speed: a [`Timer`] and [`set_cia1_handler`]. The example `stopwatch`
//!   shows it.
//!
//! # Rules for handlers
//!
//! 1. **Write `extern "C" fn name()`.** The interrupt code is assembly and calls
//!    functions the way C does.
//! 2. **Be quick.** A frame has about 19,000 clock cycles, for everything. While a
//!    handler runs, the main program stands still and other interrupts wait.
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
//! About 280 cycles after its line begins, 4 to 5 lines later, and not always after the
//! same time: it varies by about a line. To change a colour exactly between two
//! characters, or to open the border, use [`Raster::stable`]: its handler starts on the
//! same clock cycle in every frame. The example `stable_split` shows the difference.
//!
//! # For experts
//!
//! - Works with the KERNAL in (vector $0314; its 60 Hz interrupt goes on, so keyboard
//!   and clock work) and without it (after `c64_mem::prepare!`, vector $FFFE).
//! - Handlers run with IRQs blocked, on their own 256-byte stack ([`irq_stack_used`]).
//!   The entry code is assembly and saves what compiled Rust uses; cycle counts are in
//!   `asm/entry.s`. It programs the next line before it calls the handler, so a slow
//!   handler delays the next one but loses none.
//! - No KERNAL calls in handlers.
//! - NMIs: [`set_nmi_handler`].

#![no_std]
#![warn(missing_docs)]

use c64_mem::{Area, ZeroPage, current, without_irqs};
use c64_sys::cia::{CIA1, CIA2, Cia, CiaInterrupts, ControlA, ControlB};
use c64_sys::map;
use c64_sys::vic::{self, Control1, Control2, Interrupts, Mode};

unsafe extern "C" {
    fn c64_irq_entry_ram();
    fn c64_irq_entry_kernal();
    fn c64_nmi_entry();
    static mut c64_irq_ptr: *const Raster;
    static mut c64_irq_first: *const Raster;
    static mut c64_irq_count: u8;
    static mut c64_irq_left: u8;
    static mut c64_irq_chain: u8;
    static mut c64_irq_old: u16;
    static mut c64_irq_compare8: u8;
    static mut c64_irq_cia: u8;
    static mut c64_irq_tick: u8;
    static mut c64_irq_other_vec: extern "C" fn();
    static mut c64_irq_stack: [u8; 256];
    fn c64_stable_measure() -> u16;
    fn c64_stable_sample(n: u8) -> u8;
    fn c64_stable_shift(once: u8, latch: u8);
    static mut c64_nmi_vec: extern "C" fn(CiaInterrupts);
    static mut c64_nmi_config: u8;
    static mut c64_nmi_missed: u8;
}

/// The smallest distance between two lines of a raster table: preparing the next
/// interrupt takes up to 3 lines.
///
/// ```ignore
/// extern "C" fn white() {
///     vic::BORDER.write(Color::White);
/// }
/// extern "C" fn black() {
///     vic::BORDER.write(Color::Black);
/// }
/// // The narrowest bar you can make with two entries.
/// static BAR: [Raster; 2] = [Raster::new(100, white), Raster::new(100 + irq::MIN_DISTANCE, black)];
/// irq::set_rasters(&BAR);
/// ```
pub const MIN_DISTANCE: u16 = 4;

/// Lines between the interrupt of a [`Raster::stable`] entry and its handler
/// (`asm/entry.s`).
const STABLE_LEAD: u16 = 7;

/// One entry of a raster table: a line of the picture and the function to call there.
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
    /// Bit 7: bit 8 of the compare line. Bit 0: stable.
    flags: u8,
    handler: extern "C" fn(),
}

impl Raster {
    /// An entry that calls `handler` when the VIC reaches `line`. The handler starts 4 to 5
    /// lines later; for an exact start see [`Raster::stable`].
    ///
    /// Lines: 51 is the first one of the screen, 250 the last. All of them: 0 to 311 on a PAL
    /// C64, 0 to 262 on an NTSC one. Stay below 262 for a program that runs on both: a line
    /// that doesn't exist never comes, and the entries after it don't either.
    ///
    /// ```ignore
    /// extern "C" fn move_everything() {}
    /// static TABLE: [Raster; 1] = [Raster::new(251, move_everything)];
    /// irq::set_rasters(&TABLE);
    /// ```
    pub const fn new(line: u16, handler: extern "C" fn()) -> Raster {
        assert!(line < 312, "Raster::new: the C64 has raster lines 0 to 311 (NTSC: 262)");
        Raster { line: line as u8, flags: ((line >> 8) as u8) << 7, handler }
    }

    /// An entry whose handler starts on exactly the same clock cycle in every frame, so
    /// that a change in the middle of a line doesn't tremble. Call
    /// [`start_stable_timer`] once before [`set_rasters`].
    ///
    /// `line` is 7 to 256, or 263 to 311 on a PAL C64. It costs 7 lines of computing
    /// time: that is how long the code waits for the right moment. The example
    /// `stable_split` is a complete program.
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
    /// depend on changing data; write it in assembly, or check the compiled code. The
    /// start moves by the cycles the VIC takes in the line before `line` (bad line,
    /// sprites), the same in every frame. If another handler or sprites on all 7 lines
    /// make it late, it starts on the right cycle of a later line. An NMI in the last
    /// line before it moves that one start.
    pub const fn stable(line: u16, handler: extern "C" fn()) -> Raster {
        assert!(line < 312, "Raster::stable: the C64 has raster lines 0 to 311 (NTSC: 262)");
        assert!(line >= STABLE_LEAD && (line - STABLE_LEAD) >> 8 == (line - 1) >> 8, "Raster::stable: the line must be 7 to 256, or 263 to 311");
        let mut r = Raster::new(line - STABLE_LEAD, handler);
        r.flags |= 1;
        r
    }

    /// The line this entry is for.
    ///
    /// ```ignore
    /// extern "C" fn music() {}
    /// assert_eq!(Raster::new(250, music).line(), 250);
    /// ```
    pub const fn line(&self) -> u16 {
        self.compare() + if self.flags & 1 != 0 { STABLE_LEAD } else { 0 }
    }

    /// The line of the interrupt.
    const fn compare(&self) -> u16 {
        self.line as u16 | ((self.flags as u16 & 0x80) << 1)
    }
}

/// Handlers for the sources other than the raster
/// (volatile, see [`without_irqs`]).
static CIA1_HANDLER: ZeroPage<Option<extern "C" fn(CiaInterrupts)>> = ZeroPage::new(None);
static VIC_HANDLER: ZeroPage<Option<extern "C" fn(Interrupts)>> = ZeroPage::new(None);
/// The vector in use: 0 = not installed, else its address ($0314 or $FFFE).
static VECTOR: ZeroPage<u16> = ZeroPage::new(0);
static mut OLD_NMI: u16 = 0;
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
/// and the second from after its change. Values of one byte don't need it. Keep `f`
/// short. (The same as [`c64_mem::without_irqs`]; NMIs still come.)
///
/// ```ignore
/// zero_page! { static SCORE: u16 = 0; } // a handler adds points
/// let score = irq::critical(|| SCORE.get());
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
/// it is out. With the KERNAL, its 60 Hz interrupt goes on (see [`set_kernal_tick`]).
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
                (map::IRQ_VECTOR, c64_irq_entry_ram as usize as u16)
            } else {
                (map::VECTORS, c64_irq_entry_kernal as usize as u16)
            };
            c64_irq_old = read16(vector);
            write16(vector, entry);
            VECTOR.set(vector);
            set_kernal_tick(true);
        }
    })
}

/// Switches all interrupts of this crate off: raster table, timers, handlers.
/// Everything is as before [`install`].
///
/// In a program with `c64::main!` this happens by itself when the program ends.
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
/// The lines must go up, with at least 4 from one to the next ([`MIN_DISTANCE`]).
/// [`Raster::stable`] entries begin 7 lines before their line; that counts here. Panics
/// if the table breaks these rules, or if it has stable entries and
/// [`start_stable_timer`] wasn't called.
///
/// You can change the table at any time, also from a handler.
///
/// A handler that runs past the next line delays that line's handler, but
/// none is lost unless a whole frame passes.
///
/// ```ignore
/// extern "C" fn music() {}
/// static TABLE: [Raster; 1] = [Raster::new(251, music)];
/// irq::set_rasters(&TABLE);
/// irq::set_rasters(&[]); // off
/// ```
pub fn set_rasters(table: &'static [Raster]) {
    install();
    assert!(table.len() < 256, "irq::set_rasters: a table can have 255 entries at most");
    for w in table.windows(2) {
        assert!(w[1].compare() >= w[0].compare() + MIN_DISTANCE, "irq::set_rasters: the lines must go up, with at least 4 from one to the next (a stable entry begins 7 lines before its line)");
    }
    assert!(CYCLES_PER_LINE.get() != 0 || table.iter().all(|r| r.flags & 1 == 0), "irq::set_rasters: the table has a Raster::stable entry. Call irq::start_stable_timer() before");
    critical(|| {
        // SAFETY: IRQs are blocked.
        unsafe {
            assert!(VECTOR.get() != 0, "c64_irq::install first");
            let enabled = vic::IRQ_ENABLE.read() & (Interrupts::all() - Interrupts::IRQ - Interrupts::RASTER);
            let Some(last) = table.last() else {
                vic::IRQ_ENABLE.write(enabled);
                vic::acknowledge(Interrupts::RASTER);
                return;
            };
            // 262 lines: the shortest frame (the oldest NTSC VIC).
            assert!(table.len() == 1 || table[0].compare() + 262 >= last.compare() + MIN_DISTANCE, "irq::set_rasters: the last line is too close to the first one of the next frame");
            // The first entry at least 4 lines ahead, else the table's first.
            let now = vic::raster_line() + MIN_DISTANCE;
            let i = table.iter().position(|r| r.compare() >= now).unwrap_or(0);
            c64_irq_first = table.as_ptr();
            c64_irq_count = table.len() as u8;
            c64_irq_ptr = table.as_ptr().add(i);
            c64_irq_left = (table.len() - i) as u8;
            c64_irq_compare8 = table[i].flags & 0x80;
            vic::set_raster_compare(table[i].compare());
            vic::acknowledge(Interrupts::RASTER);
            vic::IRQ_ENABLE.write(enabled | Interrupts::RASTER);
        }
    })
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
/// Takes about 5 frames; interrupts wait and sprites are hidden meanwhile. From then on
/// [`Timer::B2`] is in use. Panics if the measuring goes wrong, which happens when an
/// [NMI handler](set_nmi_handler) is active: start that one later.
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
        cycles
    })
}

/// Changes the VIC's register [`CONTROL1`](vic::CONTROL1) (screen on or off, text or
/// bitmap, vertical scrolling) while raster interrupts run. From the main program or
/// from a handler.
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
/// and then. [`vic::set_scroll_y`] has the same problem.
pub fn modify_control1(f: impl FnOnce(Control1) -> Control1) {
    critical(|| {
        // SAFETY: a byte the entry code writes; IRQs are blocked.
        let bit8 = Control1::from_bits_retain(unsafe { core::ptr::addr_of!(c64_irq_compare8).read_volatile() } & 0x80);
        vic::CONTROL1.modify(|c| (f(c) - Control1::RASTER8) | bit8);
    })
}

/// [`vic::set_mode`] for programs with raster interrupts, and for the functions they call.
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
/// time, but the keyboard is dead.
///
/// No effect in a program without the KERNAL. (The KERNAL's part runs with interrupts
/// allowed, so it doesn't delay raster interrupts.)
///
/// ```ignore
/// irq::set_kernal_tick(false);
/// ```
pub fn set_kernal_tick(on: bool) {
    let on = on && VECTOR.get() == map::VECTORS;
    // SAFETY: a single byte the entry code reads.
    unsafe { core::ptr::addr_of_mut!(c64_irq_tick).write_volatile(on as u8) }
}

/// The function to call when [`Timer::B1`] (or [`Timer::A1`]) has run down: for
/// something that happens many times per second, at a speed you choose. `None` takes it
/// away again.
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
                    write16(vector, c64_nmi_entry as usize as u16);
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
/// [`set_nmi_handler`]. If this isn't 0, the handler is too slow or the timer too fast.
/// (After 255 it starts again at 0.)
///
/// ```ignore
/// assert_eq!(irq::nmi_missed(), 0);
/// ```
pub fn nmi_missed() -> u8 {
    // SAFETY: a byte the entry code writes.
    unsafe { core::ptr::addr_of!(c64_nmi_missed).read_volatile() }
}

const PAINT: u8 = 0xA5;

/// How much of their 256 bytes of stack the interrupt handlers have needed at most. If it
/// comes close to 256, use smaller local variables in the handlers: what goes beyond
/// destroys other variables.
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
    /// programs without the KERNAL. Calls the function of [`set_cia1_handler`].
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
    /// 65536 cycles are 1/15 of a second; for something slower, count in the handler. Don't
    /// go far below 1000: an interrupt costs about 450 cycles even if the handler does
    /// nothing. Panics if `cycles` is out of range.
    ///
    /// ```ignore
    /// use c64::irq::Timer;
    /// Timer::B1.start(PAL_HZ / 200, true); // 200 times per second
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

    /// Stops the timer: the handler isn't called any more.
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
