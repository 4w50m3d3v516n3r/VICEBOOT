//! Interrupts for C64 programs: a table of raster interrupts per frame, the
//! CIA timers, NMIs, and the KERNAL's 60 Hz interrupt running along.
//!
//! ```ignore
//! extern "C" fn top() { vic::BORDER.write(Color::Red); }
//! extern "C" fn bottom() { vic::BORDER.write(Color::Blue); }
//! static TABLE: [Raster; 2] = [Raster::new(60, top), Raster::new(200, bottom)];
//!
//! c64_irq::install();
//! c64_irq::set_rasters(&TABLE);
//! ```
//!
//! Works with the KERNAL in (through its vector $0314, keyboard and jiffy
//! clock go on) and without it ([`c64_mem::prepare!`], through $FFFE).
//!
//! **Timing.** A handler starts about 280 cycles (4–5 lines) after its line
//! begins: the entry saves what compiled Rust uses (assembly, cycle counts in
//! `asm/entry.s`). The start varies by the up to 7 cycles of the interrupted
//! instruction, more where the VIC takes cycles, and by however long another
//! handler is still running. [`Raster::stable`] removes all of that: its
//! handler starts on the same cycle in every frame.
//!
//! **Rules for handlers.** They run with IRQs blocked and on their own
//! 256-byte stack ([`irq_stack_used`]). Values shared with the main program:
//! single bytes written volatile, or [`critical`] around the main program's
//! access. Change $D011 only with [`modify_control1`]. No KERNAL calls, no
//! heap.

#![no_std]

use c64_mem::{Area, ZeroPage, current, without_irqs};
use c64_sys::cia::{CIA1, CIA2, Cia, CiaInterrupts, ControlA, ControlB};
use c64_sys::map;
use c64_sys::vic::{self, Control1, Interrupts};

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

/// The smallest distance between two lines of a raster table: the entry code
/// needs up to 3 lines (with a bad line) to program the next one.
pub const MIN_DISTANCE: u16 = 4;

/// Lines between the interrupt of a [`Raster::stable`] entry and its handler
/// (`asm/entry.s`).
const STABLE_LEAD: u16 = 7;

/// One raster interrupt: the line and the function to call there.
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
    /// Calls `handler` when the raster beam reaches `line` (PAL 0–311, NTSC
    /// 0–262; a line the VIC doesn't have never comes, and nothing after it).
    ///
    /// ```ignore
    /// static TABLE: [Raster; 1] = [Raster::new(250, bottom_border)];
    /// ```
    pub const fn new(line: u16, handler: extern "C" fn()) -> Raster {
        assert!(line < 312, "no such raster line");
        Raster { line: line as u8, flags: ((line >> 8) as u8) << 7, handler }
    }

    /// Calls `handler` on the same cycle in every frame: its first
    /// instruction starts 3 cycles before $D012 shows `line`, whatever the
    /// program was doing. Needs [`start_stable_timer`]. `line`: 7–256 or
    /// 263–311 (PAL only).
    ///
    /// The interrupt comes 7 lines earlier; the CPU is busy from there on.
    /// The handler itself must take the same time in every frame for what it
    /// does to be stable (no branches that depend on changing data): write
    /// it in assembly, or check the compiled code.
    ///
    /// The start moves by the cycles the VIC takes in the line before `line`
    /// (bad line, sprites), the same in every frame. If another handler or
    /// sprites on all 7 lines make it late, it starts on the right cycle of a
    /// later line. An NMI in the last line before it moves that one start.
    ///
    /// ```ignore
    /// static TABLE: [Raster; 1] = [Raster::stable(100, split)];
    /// ```
    pub const fn stable(line: u16, handler: extern "C" fn()) -> Raster {
        assert!(line < 312, "no such raster line");
        assert!(line >= STABLE_LEAD && (line - STABLE_LEAD) >> 8 == (line - 1) >> 8, "no stable start on this line");
        let mut r = Raster::new(line - STABLE_LEAD, handler);
        r.flags |= 1;
        r
    }

    /// The line.
    ///
    /// ```ignore
    /// assert_eq!(TABLE[0].line(), 250);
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

/// Runs `f` with IRQs blocked: for values shared with a handler that are
/// longer than a byte; access them volatile ([`c64_mem::ZeroPage`]). NMIs
/// still come.
///
/// ```ignore
/// let score = c64_irq::critical(|| SCORE.get());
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

/// Takes over the IRQ vector: $0314 while the KERNAL is in, $FFFE while it is
/// out (after [`c64_mem::prepare!`]). With the KERNAL its 60 Hz interrupt
/// goes on (see [`set_kernal_tick`]). Raster table and handlers start empty.
/// Panics if already installed. Don't switch the KERNAL in or out for good
/// while installed; [`c64_mem::with`] is fine.
///
/// ```ignore
/// c64_irq::install();
/// ```
pub fn install() {
    critical(|| {
        // SAFETY: IRQs are blocked, nothing else uses the state.
        unsafe {
            assert!(VECTOR.get() == 0, "c64_irq::install: already installed");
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

/// Gives the vectors back, as [`install`] and [`set_nmi_handler`] found them,
/// and switches the VIC's interrupts and the stable timer off. Call it before
/// the program ends: returning to BASIC with a raster table running crashes
/// sooner or later.
/// CIA timers of the program's own must be stopped first.
///
/// ```ignore
/// c64_irq::uninstall();
/// ```
pub fn uninstall() {
    set_nmi_handler(None);
    critical(|| {
        // SAFETY: IRQs are blocked.
        unsafe {
            if VECTOR.get() != 0 {
                vic::IRQ_ENABLE.write(Interrupts::empty());
                vic::acknowledge(Interrupts::all());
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

/// Starts a table of raster interrupts, called in order in every frame, or
/// stops them (empty table). Takes effect at once, also from a handler; the
/// first call is the entry whose line comes next.
///
/// Panics if not installed, if the table has more than 255 entries, or if
/// the lines don't ascend by at least [`MIN_DISTANCE`] (also from the last
/// line around to the first; a [`Raster::stable`] entry counts 7 lines
/// earlier).
///
/// A handler that runs past the next line delays that line's handler, but
/// none is lost unless a whole frame passes.
///
/// ```ignore
/// c64_irq::set_rasters(&TABLE);
/// c64_irq::set_rasters(&[]); // off
/// ```
pub fn set_rasters(table: &'static [Raster]) {
    assert!(table.len() < 256, "raster table too long");
    for w in table.windows(2) {
        assert!(w[1].compare() >= w[0].compare() + MIN_DISTANCE, "raster lines must ascend by 4 or more");
    }
    assert!(CYCLES_PER_LINE.get() != 0 || table.iter().all(|r| r.flags & 1 == 0), "c64_irq::start_stable_timer first");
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
            assert!(table.len() == 1 || table[0].compare() + 262 >= last.compare() + MIN_DISTANCE, "raster table wraps too closely");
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

/// Starts what [`Raster::stable`] needs: CIA 2's timer B, counting exactly
/// one raster line, aligned to the beam. Returns the CPU cycles per line of
/// this C64, measured: 63 (PAL), 65 (NTSC, and PAL-N) or 64 (the oldest
/// NTSC VIC).
///
/// Takes about 5 frames with IRQs blocked and sprites off. Panics if it doesn't
/// succeed: an NMI source must not run meanwhile. [`Timer::B2`] is taken from
/// then on until [`uninstall`].
///
/// ```ignore
/// c64_irq::start_stable_timer();
/// ```
pub fn start_stable_timer() -> u8 {
    critical(|| {
        CIA2.disable_interrupts(CiaInterrupts::TIMER_B);
        let sprites = vic::SPRITE_ENABLE.read();
        vic::SPRITE_ENABLE.write(c64_sys::vic::Sprites::empty());
        // Sprites being drawn now end before the next upper border.
        upper_border();
        // SAFETY: assembly; uses CIA 2 timer B.
        let cycles = ((unsafe { c64_stable_measure() } + 64) >> 7) as u8;
        assert!((63..=65).contains(&cycles), "odd raster line length");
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
        assert!(seen == phase, "stable timer not aligned (NMIs running?)");
        vic::SPRITE_ENABLE.write(sprites);
        CYCLES_PER_LINE.set(cycles);
        cycles
    })
}

/// Changes $D011 (screen on/off, text or bitmap, vertical scroll) while
/// raster interrupts run, from the main program or a handler.
///
/// Bit 7 of $D011 is two things: read, it is the beam's line bit 8; written,
/// the compare line's bit 8. A plain read-modify-write (also
/// [`vic::set_scroll_y`]) therefore moves the next raster interrupt to a
/// wrong line now and then.
///
/// ```ignore
/// c64_irq::modify_control1(|c| c - Control1::DISPLAY_ON); // screen off
/// ```
pub fn modify_control1(f: impl FnOnce(Control1) -> Control1) {
    critical(|| {
        // SAFETY: a byte the entry code writes; IRQs are blocked.
        let bit8 = Control1::from_bits_retain(unsafe { core::ptr::addr_of!(c64_irq_compare8).read_volatile() } & 0x80);
        vic::CONTROL1.modify(|c| (f(c) - Control1::RASTER8) | bit8);
    })
}

/// Whether the KERNAL's 60 Hz interrupt goes on (keyboard, jiffy clock,
/// cursor): on after [`install`], without effect while the KERNAL is out. It
/// runs with IRQs allowed, so raster interrupts aren't delayed by it.
///
/// ```ignore
/// c64_irq::set_kernal_tick(false); // the whole CPU for us; KERNAL in, keyboard dead
/// ```
pub fn set_kernal_tick(on: bool) {
    let on = on && VECTOR.get() == map::VECTORS;
    // SAFETY: a single byte the entry code reads.
    unsafe { core::ptr::addr_of_mut!(c64_irq_tick).write_volatile(on as u8) }
}

/// The handler for CIA 1's interrupts, called with the sources that fired
/// since the last interrupt (a CIA also reports sources that are switched
/// off: test for the ones you use).
/// Timer A belongs to the KERNAL while it is in, and doesn't call the
/// handler. Switch sources on with [`Timer::start`] or
/// [`Cia::enable_interrupts`].
///
/// ```ignore
/// c64_irq::set_cia1_handler(Some(tick));
/// Timer::B1.start(985, true); // 1000 times per second (PAL)
/// ```
pub fn set_cia1_handler(h: Option<extern "C" fn(CiaInterrupts)>) {
    critical(|| CIA1_HANDLER.set(h))
}

/// The handler for the VIC's other interrupts (sprite collisions, light
/// pen), called with the sources that fired; switches those sources on that
/// `which` names and the others off. The raster stays as it is.
///
/// ```ignore
/// c64_irq::set_vic_handler(Interrupts::SPRITE_SPRITE, Some(crash));
/// ```
pub fn set_vic_handler(which: Interrupts, h: Option<extern "C" fn(Interrupts)>) {
    critical(|| {
        let keep = vic::IRQ_ENABLE.read() & Interrupts::RASTER;
        VIC_HANDLER.set(h);
        let which = if h.is_some() { which & (Interrupts::all() - Interrupts::IRQ - Interrupts::RASTER) } else { Interrupts::empty() };
        vic::acknowledge(which);
        vic::IRQ_ENABLE.write(which | keep);
    })
}

/// The handler for NMIs, or None to give the vector back. Called with CIA 2's
/// sources that fired; none of them means the RESTORE key. NMIs can't be
/// blocked: the handler can interrupt anything, also IRQ handlers and
/// [`critical`] sections. It has a 128-byte stack of its own. An NMI that
/// comes while it runs is counted in [`nmi_missed`], not handled.
///
/// With the KERNAL in (vector $0318), NMIs inside [`c64_mem::with`] that
/// switches the KERNAL out are acknowledged, but don't reach the handler.
/// RS232 and RUN/STOP+RESTORE don't work while it is installed.
///
/// ```ignore
/// c64_irq::set_nmi_handler(Some(on_nmi));
/// Timer::A2.start(1000, true);
/// ```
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

/// How many NMIs came while the handler was still running, since
/// [`set_nmi_handler`] (counts modulo 256).
///
/// ```ignore
/// assert_eq!(c64_irq::nmi_missed(), 0);
/// ```
pub fn nmi_missed() -> u8 {
    // SAFETY: a byte the entry code writes.
    unsafe { core::ptr::addr_of!(c64_nmi_missed).read_volatile() }
}

const PAINT: u8 = 0xA5;

/// The most bytes of the IRQ handlers' 256-byte stack in use at any time
/// since [`install`]. 256 means it overflowed or was about to.
///
/// ```ignore
/// assert!(c64_irq::irq_stack_used() < 200);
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

/// CPU cycles per second, PAL.
pub const PAL_HZ: u32 = 985_248;
/// CPU cycles per second, NTSC.
pub const NTSC_HZ: u32 = 1_022_727;

/// One of the four CIA timers as a source of interrupts. CIA 1's raise IRQs
/// ([`set_cia1_handler`]), CIA 2's NMIs ([`set_nmi_handler`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    /// CIA 1 timer A: the KERNAL's 60 Hz interrupt while the KERNAL is in.
    A1,
    /// CIA 1 timer B: free, except during tape and serial bus transfers.
    B1,
    /// CIA 2 timer A (NMI): free without RS232.
    A2,
    /// CIA 2 timer B (NMI): free without RS232 and [`start_stable_timer`].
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

    /// Starts the timer: an interrupt every `cycles` CPU cycles (2–65536),
    /// or once. The entry and exit code alone take about 450 cycles.
    ///
    /// ```ignore
    /// Timer::B1.start(PAL_HZ / 200, true); // 200 Hz
    /// ```
    pub fn start(self, cycles: u32, repeat: bool) {
        assert!(cycles >= 2 && cycles <= 0x1_0000, "timer period out of range");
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

    /// Stops the timer and switches its interrupt off.
    ///
    /// ```ignore
    /// Timer::B1.stop();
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
