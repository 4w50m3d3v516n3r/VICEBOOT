//! c64::demo: the order of the steps of three parts, each kind of `Until`, loading in `prepare` while the part
//! before still shows (the disk in drive 8: xtask `loader_disk`), `demo::Blank` and `demo::darker`; and the two
//! clocks it waits for, `irq::frames` and `sound::music_time`, against CIA 2's timers. On PAL and both NTSC machines.
#![no_std]
#![no_main]

use c64::cia::{CIA1, CIA2, ControlA, ControlB};
use c64::demo::{self, Part};
use c64::loader::Loader;
use c64::vic::Control1;
use c64::prelude::*;
use c64_test::{Log, log};

/// Raster entries in each frame, counted (`TICKS`); after `RELEASE` frames space is let go, after `PRESS` it is pressed.
static mut TICKS: u16 = 0;
static mut RELEASE: u16 = 0xFFFF;
static mut PRESS: u16 = 0xFFFF;

fn ticks() -> u16 {
    // SAFETY: two bytes changed by the handler: read with interrupts blocked.
    mem::without_irqs(|| unsafe { core::ptr::addr_of!(TICKS).read_volatile() })
}

/// Space as the keyboard would press it: CIA 1 drives line 4 of port B to 0 itself.
fn space(down: bool) {
    CIA1.prb().write(0xEF);
    CIA1.ddrb().write(if down { 0x10 } else { 0 });
}

extern "C" fn tick() {
    // SAFETY: only this handler writes TICKS; RELEASE and PRESS are set before the part starts.
    unsafe {
        let t = TICKS.wrapping_add(1);
        TICKS = t;
        if t == RELEASE {
            space(false);
        }
        if t == PRESS {
            space(true);
        }
    }
}

static TABLE: [Raster; 1] = [Raster::new(100, tick)];

/// What the parts did, one byte each: the part's number times 16 and the step.
static mut EVENTS: [u8; 24] = [0; 24];
static mut COUNT: usize = 0;
const PREPARE: u8 = 1;
const START: u8 = 2;
const FADE: u8 = 3;
const STOP: u8 = 4;

fn note(e: u8) {
    // SAFETY: only the main program writes them.
    unsafe {
        if COUNT < 24 {
            EVENTS[COUNT] = e;
            COUNT += 1;
        }
    }
}

fn events() -> &'static [u8] {
    // SAFETY: as above.
    unsafe { &*core::ptr::slice_from_raw_parts(core::ptr::addr_of!(EVENTS) as *const u8, COUNT) }
}

/// A part that writes down its steps: it runs its table, ends after `runs_left` calls of run if `runs`, and fades
/// in three calls.
struct Rec {
    id: u8,
    runs: bool,
    runs_left: u8,
    run_calls: u16,
    fades: u8,
    /// irq::frames and music_time at start and at the first fade.
    frames: [u16; 2],
    music: [u16; 2],
    ticks: u16,
}

impl Rec {
    const fn new(id: u8) -> Rec {
        Rec { id, runs: false, runs_left: 0, run_calls: 0, fades: 0, frames: [0; 2], music: [0; 2], ticks: 0 }
    }
}

impl Part for Rec {
    fn prepare(&mut self, loader: Option<&mut Loader>) {
        assert!(loader.is_none());
        note(self.id * 16 + PREPARE);
    }
    fn start(&mut self) {
        note(self.id * 16 + START);
        irq::set_rasters(&TABLE);
        // SAFETY: interrupts are blocked in start.
        unsafe { TICKS = 0 };
        self.frames[0] = irq::frames();
        self.music[0] = sound::music_time();
    }
    fn runs(&self) -> bool {
        self.runs
    }
    fn run(&mut self) -> bool {
        self.run_calls += 1;
        if self.runs && self.runs_left > 0 {
            self.runs_left -= 1;
            return self.runs_left == 0;
        }
        false
    }
    fn fade(&mut self) -> bool {
        if self.fades == 0 {
            note(self.id * 16 + FADE);
            self.frames[1] = irq::frames();
            self.music[1] = sound::music_time();
            self.ticks = ticks();
        }
        self.fades += 1;
        self.fades == 3
    }
    fn stop(&mut self) {
        note(self.id * 16 + STOP);
    }
}

fn clear_events() {
    // SAFETY: only the main program writes it.
    unsafe { COUNT = 0 };
}

/// Three parts: the next one prepared while a part without `run` shows, after the fade of one with it; each
/// fade called until it says true, `run` during the fade of a part that runs; `Until::Frames` and `Until::Done`.
fn order() {
    clear_events();
    let mut a = Rec::new(1);
    let mut b = Rec { runs: true, runs_left: 5, ..Rec::new(2) };
    let mut c = Rec::new(3);
    demo::run(&mut [demo::Step::new(&mut a, Until::Frames(10)), demo::Step::new(&mut b, Until::Done), demo::Step::new(&mut c, Until::Frames(2))], None);
    let want = [0x11, 0x12, 0x21, 0x13, 0x14, 0x22, 0x23, 0x31, 0x24, 0x32, 0x33, 0x34];
    if events() != want {
        log!("steps: ");
        events().iter().for_each(|e| Log::byte(*e));
        panic!("another order");
    }
    log!("steps in order; ");
    let lasted = a.frames[1].wrapping_sub(a.frames[0]);
    assert!(lasted == 10 || lasted == 11, "Until::Frames(10)");
    assert!(a.fades == 3 && b.fades == 3 && c.fades == 3, "fade until true");
    assert!(b.run_calls == 7, "run 5 times, then twice during the fade");
    assert!(c.run_calls >= 1, "run while it shows");
    log!("frames(10) lasted "); Log::number(lasted); log!(" ");
}

/// Frames counted by polling the raster line (a frame is over when the line goes down) against irq::frames; then
/// the main program busy without looking for as long as 7 frames.
fn frames() {
    start_clock();
    irq::set_rasters(&TABLE);
    // Bit 8 and the low byte, read so that they belong together: the low byte twice.
    let line = || loop {
        let (l, h, l2) = (vic::RASTER.read(), vic::CONTROL1.read().bits(), vic::RASTER.read());
        if l == l2 {
            return (h as u16 & 0x80) << 1 | l as u16;
        }
    };
    let wrap = || {
        let mut last = line();
        loop {
            let l = line();
            if l < last {
                return;
            }
            last = l;
        }
    };
    wrap();
    let (f0, c0) = (irq::frames(), clock());
    for _ in 0..50 {
        wrap();
    }
    let (f1, c1) = (irq::frames(), clock());
    log!("50 frames counted as "); Log::number(f1.wrapping_sub(f0));
    assert!(f1.wrapping_sub(f0) == 50, "50 frames");
    let frame = (c1 - c0) / 50;
    log!("; a frame: "); Log::number(frame as u16);
    let (f2, c2) = (irq::frames(), clock());
    let mut x = 0u16;
    while clock() - c2 < 7 * frame {
        x = x.wrapping_add(1);
    }
    let (f3, c3) = (irq::frames(), clock());
    let want = ((c3 - c2) / frame) as u16;
    let got = f3.wrapping_sub(f2);
    log!("; busy for "); Log::number(want); log!(" frames, counted "); Log::number(got); log!(" ");
    assert!(got == want || got == want + 1, "frames while the program is busy");
    irq::set_rasters(&[]);
}

/// CIA 2's timers as one clock of 32 bits, counting cycles up; started by `start_clock`. Read without blocking
/// interrupts: if B has changed meanwhile, once more.
fn start_clock() {
    CIA2.control_a().write(ControlA::empty());
    CIA2.control_b().write(ControlB::empty());
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
}

fn clock() -> u32 {
    loop {
        let (b, a, b2) = (CIA2.timer_b(), CIA2.timer_a(), CIA2.timer_b());
        if b == b2 {
            return (0xFFFF - b as u32) << 16 | (0xFFFF - a as u32);
        }
    }
}

/// A tune that does nothing, for $C000 (the program reaches beyond $A000): init and play are `rts`.
static FILE: [u8; 6] = [0x00, 0xC0, 0x60, 0x00, 0x00, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE);

/// music_time: 0 after play, 100 moments in 100 × 1/50 s of this C64's clock (from_prg: a PAL tune), and
/// `Until::Music` ends a part on its moment.
fn music() {
    start_clock();
    MUSIC.play();
    let t0 = sound::music_time();
    assert!(t0 <= 1, "music_time begins at 0");
    while sound::music_time() == t0 {}
    let c0 = clock();
    while sound::music_time() != t0 + 101 {}
    let c = clock() - c0;
    // The tune's period: 1/50 s, in cycles of this C64 (sound: 19,656 on PAL, 20,404 on NTSC).
    let period: u32 = if kernal::is_pal() { 19656 } else { 20404 };
    log!("100 moments: "); Log::number((c >> 5) as u16); log!(" x 32 cycles");
    assert!(c + period / 2 >= 100 * period && c <= 100 * period + period / 2, "50 moments a second");
    clear_events();
    let mut a = Rec::new(1);
    let at = sound::music_time() + 20;
    demo::run(&mut [demo::Step::new(&mut a, Until::Music(at))], None);
    let late = a.music[1].wrapping_sub(at);
    log!("; Until::Music late by "); Log::number(late); log!(" ");
    assert!(late <= 1, "Until::Music");
    MUSIC.play();
    assert!(sound::music_time() <= 1, "music_time begins at 0 again");
    sound::stop_tune();
}

/// Until::Space: held from before the part, let go after 10 frames, pressed after 20: the part ends then.
fn space_key() {
    space(true);
    // SAFETY: the handler doesn't run yet.
    unsafe {
        RELEASE = 10;
        PRESS = 20;
    }
    clear_events();
    let mut a = Rec::new(1);
    demo::run(&mut [demo::Step::new(&mut a, Until::Space)], None);
    irq::set_rasters(&[]);
    space(false);
    CIA1.prb().write(0xFF);
    // SAFETY: the handler doesn't run any more.
    unsafe {
        RELEASE = 0xFFFF;
        PRESS = 0xFFFF;
    }
    keyboard::clear();
    log!("space after "); Log::number(a.ticks); log!(" frames ");
    assert!(a.ticks == 20 || a.ticks == 21, "a key held from before counts after it was let go");
}

/// Byte `i` of a file of `len` bytes (xtask: `loader_data`).
fn data(len: usize, i: usize) -> u8 {
    i.wrapping_mul(31).wrapping_add(len.wrapping_mul(7)).wrapping_add(i >> 8) as u8
}

/// The file: "b507", two blocks and one byte.
const BIG: usize = 507;
static mut ROOM: [u8; BIG] = [0; BIG];

/// 1 while the first part shows, 2 when the second does.
static mut SHOWN: u8 = 0;

/// The first part: its table counts.
struct Show;

impl Part for Show {
    fn start(&mut self) {
        irq::set_rasters(&TABLE);
        // SAFETY: interrupts are blocked.
        unsafe { SHOWN = 1 };
    }
}

/// The second: loads "b507" in prepare, and notes what showed meanwhile.
struct Loads {
    length: usize,
    shown: u8,
    frames: u16,
}

impl Part for Loads {
    fn prepare(&mut self, loader: Option<&mut Loader>) {
        let f0 = irq::frames();
        // SAFETY: only this part uses ROOM.
        let room = unsafe { &mut *core::ptr::addr_of_mut!(ROOM) };
        self.length = loader.unwrap().load("b507", room).unwrap();
        self.frames = irq::frames().wrapping_sub(f0);
        // SAFETY: one byte.
        self.shown = unsafe { core::ptr::addr_of!(SHOWN).read_volatile() };
    }
    fn start(&mut self) {
        // SAFETY: interrupts are blocked.
        unsafe { SHOWN = 2 };
    }
}

/// The second part loads its file while the first part's interrupts go on; the file comes byte for byte.
fn loading() {
    let mut loader = Loader::install().unwrap();
    let mut show = Show;
    let mut loads = Loads { length: 0, shown: 0, frames: 0 };
    demo::run(&mut [demo::Step::new(&mut show, Until::Frames(1)), demo::Step::new(&mut loads, Until::Frames(1))], Some(&mut loader));
    irq::set_rasters(&[]);
    drop(loader);
    Log::number(loads.length as u16); log!(" bytes in "); Log::number(loads.frames); log!(" frames ");
    assert!(loads.shown == 1, "loaded while the part before showed");
    assert!(loads.frames >= 5, "its interrupts went on");
    assert!(loads.length == BIG, "the whole file");
    // SAFETY: nobody else uses ROOM.
    let room = unsafe { &*core::ptr::addr_of!(ROOM) };
    for (i, b) in room.iter().enumerate() {
        assert!(*b == data(BIG, i), "a wrong byte");
    }
}

/// The part after `Blank`, which looks at the screen in its prepare.
struct After {
    control: Control1,
    border: u8,
    frames: [u16; 2],
}

impl Part for After {
    fn prepare(&mut self, _: Option<&mut Loader>) {
        self.control = vic::CONTROL1.read();
        self.border = vic::BORDER.read() as u8;
        self.frames[0] = irq::frames();
    }
    fn start(&mut self) {
        self.frames[1] = irq::frames();
        irq::modify_control1(|c| c | Control1::DISPLAY_ON);
    }
}

/// Blank: screen off, the border in its colour, and frames go on.
fn blank() {
    let mut blank = demo::Blank::new(Color::Red);
    let mut after = After { control: Control1::empty(), border: 0, frames: [0; 2] };
    demo::run(&mut [demo::Step::new(&mut blank, Until::Frames(5)), demo::Step::new(&mut after, Until::Frames(0))], None);
    irq::set_rasters(&[]);
    vic::BORDER.write(Color::LightBlue);
    assert!(!after.control.contains(Control1::DISPLAY_ON), "the screen off");
    assert!(after.border == Color::Red as u8, "the border's colour");
    let lasted = after.frames[1].wrapping_sub(after.frames[0]);
    log!("blank for "); Log::number(lasted); log!(" frames ");
    assert!(lasted == 5 || lasted == 6, "Until::Frames counts in Blank");
}

/// darker: every colour reaches black in at most 4 steps, each one darker (the VIC's brightness of each colour,
/// as Pepto measured it).
fn colors() {
    const LIGHT: [u8; 16] = [0, 32, 10, 20, 12, 16, 8, 24, 12, 8, 16, 10, 15, 24, 15, 20];
    assert!(demo::darker(Color::Black) == Color::Black);
    for n in 1..16u8 {
        let mut c = Color::from_nibble(n);
        let mut steps = 0;
        while c != Color::Black {
            let d = demo::darker(c);
            assert!(LIGHT[d as usize] < LIGHT[c as usize], "a step that isn't darker");
            c = d;
            steps += 1;
        }
        assert!(steps <= 4, "more than 4 steps");
    }
    log!("all 15 colours in at most 4 steps ");
}

c64_test::tests_small!(order, frames, music, space_key, loading, blank, colors);
