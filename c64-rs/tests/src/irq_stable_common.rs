// The stable raster tests, for a program with the KERNAL (bin/irq_stable.rs)
// and one without (bin/irq_stable_ram.rs).
//
// CIA 2 timer A runs with the period of one frame. A handler that starts on
// the same cycle in every frame reads the same value every time; one cycle
// earlier or later shows.

use c64_irq::*;
use c64_mem::ZeroPage;
use c64_sys::cia::CIA2;
use c64_sys::vic;
use c64_test::log;

const N: usize = 7;
type Bytes = [ZeroPage<u8>; N];
const fn bytes(v: u8) -> Bytes {
    let mut b = [const { ZeroPage::new(0) }; N];
    let mut i = 0;
    while i < N {
        b[i] = ZeroPage::new(v);
        i += 1;
    }
    b
}
/// Per table entry: the timer values since the last clearing, as the first
/// one, and the lowest and highest difference to it (signed, mod 256); the
/// line the handler saw.
static FIRST: Bytes = bytes(0);
static LOW: Bytes = bytes(0);
static HIGH: Bytes = bytes(0);
static LINE: Bytes = bytes(0);
static FRAMES: Bytes = bytes(0);

fn note(i: usize, t: u8) {
    LINE[i].set(vic::RASTER.read());
    let n = FRAMES[i].get();
    if n == 0 {
        FIRST[i].set(t);
    }
    let d = t.wrapping_sub(FIRST[i].get()) as i8;
    if d < LOW[i].get() as i8 {
        LOW[i].set(d as u8);
    }
    if d > HIGH[i].get() as i8 {
        HIGH[i].set(d as u8);
    }
    FRAMES[i].set(n.saturating_add(1));
}

/// The low byte of a CIA 2 timer ($DD04: A, $DD06: B), one `lda`.
#[inline(always)]
fn timer(a: u16) -> u8 {
    // SAFETY: a CIA 2 timer register.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

macro_rules! handlers {
    ($($name:ident $i:literal $reg:literal;)+) => {
        $(extern "C" fn $name() {
            let t = timer($reg);
            note($i, t);
        })+
    };
}
handlers! {
    top 0 0xDD04;
    plain 1 0xDD04;
    // Timer B: the cycle in the line.
    cycle 2 0xDD06;
    screen 3 0xDD04;
    after_bad_line 4 0xDD04;
    last 5 0xDD04;
    below 6 0xDD04;
}

/// All over the frame: top border; an ordinary entry (the control); screen
/// lines away from and right after a bad line (line 131 = 51 + 80 is one);
/// the last line before and one behind the 8-bit limit.
static TABLE: [Raster; N] = [
    Raster::stable(20, top),
    Raster::new(40, plain),
    Raster::stable(73, cycle),
    Raster::stable(103, screen),
    Raster::stable(132, after_bad_line),
    Raster::stable(256, last),
    Raster::new(261, below),
];

/// A main program with instructions of every length (2 to 7 cycles), calls
/// and memory accesses: work that differs from frame to frame.
fn work(frames: u8) {
    for i in 0..N {
        critical(|| {
            FRAMES[i].set(0);
            LOW[i].set(0);
            HIGH[i].set(0);
        });
    }
    let mut x = 0xACE1u16;
    let mut a = [0u8; 16];
    while FRAMES[0].get() < frames {
        x = (x >> 1) ^ if x & 1 != 0 { 0xB400 } else { 0 };
        let i = (x & 15) as usize;
        a[i] = a[i].wrapping_mul(x as u8 | 1).wrapping_add(i as u8);
        core::hint::black_box(&mut a);
    }
}

/// Returns the cycles per line.
fn start() -> u8 {
    install();
    let cycles = start_stable_timer();
    // Raster lines per frame of the three machines the test runs on. If this
    // were wrong, timer A would drift against the frame and every entry fail.
    let lines: u16 = match cycles {
        63 => 312,
        65 => 263,
        _ => 262,
    };
    log!("{} cycles per line, {} lines\n", cycles, lines);
    Timer::A2.start(cycles as u32 * lines as u32, true);
    // No NMIs: only the count is wanted.
    CIA2.disable_interrupts(c64_sys::cia::CiaInterrupts::all());
    set_rasters(&TABLE);
    cycles
}

fn same_cycle_every_frame() {
    let cycles = start();
    work(120);
    let spread: [u8; N] = core::array::from_fn(|i| HIGH[i].get().wrapping_sub(LOW[i].get()));
    let line: [u8; N] = core::array::from_fn(|i| LINE[i].get());
    log!("spread in cycles {:?}, lines {:?}, frames {}\n", spread, line, FRAMES[4].get());
    for (i, r) in TABLE.iter().enumerate() {
        if i == 1 || i == 6 {
            // Control: ordinary entries do move.
            assert!(spread[i] >= 4, "entry {}: the test sees no jitter", i);
        } else {
            // With `--small` the handlers before it can take longer than there is time: then it comes a line later, on
            // the same cycle (`late_means_a_later_line`).
            let late = c64_test::SMALL && spread[i] == cycles;
            assert!(spread[i] == 0 || late, "entry {} is not stable: {}", i, spread[i]);
            // The handler's first instruction starts 3 cycles before the
            // line, so a few instructions later the beam is in it. Entry 4
            // comes right after a bad line: one line later, on the same cycle.
            let want = r.line() as u8 + (i == 4) as u8;
            assert_eq!(line[i], want, "entry {}", i);
        }
        assert!(FRAMES[i].get() >= 119, "entry {}: calls missing", i);
    }
    // The exact cycle: `lda $dd06` reads 3 cycles after the handler starts,
    // on the line's first cycle, 6 before timer B shows cycles - 24.
    assert_eq!(FIRST[2].get(), cycles - 18);
}

fn again_after_a_restart() {
    // 20 new alignments from different phases of timer and beam: always the
    // same cycle, so it doesn't depend on chance.
    for n in 0..20u8 {
        uninstall();
        // 5-cycle steps and the program's own timing: another phase.
        for i in 0..n * 5 + 1 {
            core::hint::black_box(i);
        }
        install();
        let cycles = start_stable_timer();
        set_rasters(&TABLE);
        work(3);
        assert_eq!(FIRST[2].get(), cycles - 18, "restart {}", n);
        assert_eq!(HIGH[2].get(), LOW[2].get());
    }
    uninstall();
}

/// Keeps the CPU for 12 lines and a bit more each frame: the stable entry
/// behind it comes too late, by every number of cycles.
extern "C" fn slow() {
    for _ in 0..12 {
        let l = vic::RASTER.read();
        while vic::RASTER.read() == l {}
    }
    for i in 0..FRAMES[2].get() & 63 {
        core::hint::black_box(i);
    }
}
/// Late across $D012's change from 255 to 0.
static LATE_256: [Raster; 2] = [Raster::new(244, slow), Raster::stable(256, cycle)];
/// Late across the end of the PAL frame.
static LATE_311: [Raster; 2] = [Raster::new(299, slow), Raster::stable(311, cycle)];

fn late_means_a_later_line() {
    let cycles = start();
    for table in [&LATE_256, &LATE_311] {
        if table[1].line() == 311 && cycles != 63 {
            continue; // No such line on NTSC.
        }
        set_rasters(&[]);
        for a in [&FRAMES, &LOW, &HIGH] {
            a[2].set(0);
        }
        set_rasters(table);
        while FRAMES[2].get() < 200 {}
        set_rasters(&[]);
        let spread = HIGH[2].get().wrapping_sub(LOW[2].get());
        log!("line {}: handler saw {}, spread {}\n", table[1].line(), LINE[2].get(), spread);
        // The right cycle every time, some lines late (both $D012 ranges
        // restart at 0). 0 for line 256 would be a whole frame late, on the
        // next line 256.
        assert_eq!((FIRST[2].get(), spread), (cycles - 18, 0));
        assert!((1..40).contains(&LINE[2].get()), "waited far too long");
    }
    uninstall();
}
