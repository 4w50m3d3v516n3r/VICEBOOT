//! c64-irq with the KERNAL in: a raster table, the KERNAL's 60 Hz interrupt
//! going on, $D011 changes, CIA 1 and VIC handlers, install/uninstall.
#![no_std]
#![no_main]

use c64_irq::*;
use c64_mem::{Config, VideoLayout, ZeroPage, with, zero_page};
use c64_sys::cia::CiaInterrupts;
use c64_sys::vic::{self, Control1, Interrupts, Sprite, Sprites};
use c64_test::{log, wait_frames};

zero_page! {
    static ORDER: u8 = 0;
    static WRONG_ORDER: u8 = 0;
    static TICKS: u8 = 0;
    static CRASHES: u8 = 0;
}
/// Per table entry: calls, and the earliest and latest line seen minus the
/// entry's line. Single bytes, so that the handlers stay short: they must not
/// fill the lines past 255, or the main program never sees a frame end.
type Bytes = [ZeroPage<u8>; 4];
static CALLS: Bytes = [const { ZeroPage::new(0) }; 4];
static EARLY: Bytes = [const { ZeroPage::new(255) }; 4];
static LATE: Bytes = [const { ZeroPage::new(0) }; 4];

/// All four bytes, read with IRQs blocked.
fn all(b: &Bytes) -> [u8; 4] {
    critical(|| core::array::from_fn(|i| b[i].get()))
}

fn peek(a: u16) -> u8 {
    // SAFETY: plain reads at addresses the tests choose.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn word(a: u16) -> u16 {
    peek(a) as u16 | (peek(a + 1) as u16) << 8
}

fn note(i: usize) {
    let late = vic::raster_line().wrapping_sub(TABLE[i].line()).min(255) as u8;
    if ORDER.get() != i as u8 {
        WRONG_ORDER.set(WRONG_ORDER.get().saturating_add(1));
    }
    ORDER.set((i as u8 + 1) & 3);
    // Wraps while nobody looks; the tests clear it first.
    CALLS[i].set(CALLS[i].get().wrapping_add(1));
    if late < EARLY[i].get() {
        EARLY[i].set(late);
    }
    if late > LATE[i].get() {
        LATE[i].set(late);
    }
}

extern "C" fn h0() {
    note(0)
}
extern "C" fn h1() {
    note(1)
}
extern "C" fn h2() {
    note(2)
}
extern "C" fn h3() {
    note(3)
}

/// Lines across the 8-bit limit, one next to it.
static TABLE: [Raster; 4] = [Raster::new(40, h0), Raster::new(120, h1), Raster::new(255, h2), Raster::new(290, h3)];

fn clear() {
    critical(|| {
        for i in 0..4 {
            CALLS[i].set(0);
            EARLY[i].set(255);
            LATE[i].set(0);
        }
        WRONG_ORDER.set(0);
    })
}

/// Starts counting at the top of a frame, for `n` frames.
fn count_frames(n: u16) {
    wait_frames(1);
    critical(|| ORDER.set(0));
    clear();
    wait_frames(n);
}

/// `jmp (vector)` with the vector at $xxFF takes the high byte from $xx00: an even
/// address can't be one. It depends on the program's size whether it goes wrong,
/// so running isn't enough.
fn vectors_are_even() {
    unsafe extern "C" {
        static c64_irq_old: u16;
        static c64_irq_vec: u16;
        static c64_nmi_vec: u16;
    }
    for a in [&raw const c64_irq_old, &raw const c64_irq_vec, &raw const c64_nmi_vec] {
        assert!(a as u16 & 1 == 0, "vector at ${:x}", a as u16);
    }
}

fn installs() {
    assert_eq!(word(0x0314), 0xEA31);
    set_rasters(&[]); // installs by itself
    let vector = word(0x0314);
    assert!(vector < c64_mem::program_end());
    install(); // a second time: nothing happens
    assert_eq!(word(0x0314), vector);
    uninstall();
    assert_eq!(word(0x0314), 0xEA31);
    install();
    assert_eq!(word(0x0314), vector);
}

/// What `c64::main!` does when a program ends.
fn exit_hook_uninstalls() {
    extern "C" fn tick(_: CiaInterrupts) {
        CALLS[0].set(CALLS[0].get() + 1);
    }
    assert_eq!(word(0x0314), 0xEA31);
    set_cia1_handler(Some(tick)); // installs by itself
    assert!(word(0x0314) != 0xEA31);
    Timer::B1.start(5000, true);
    wait_frames(2);
    c64_mem::run_exit_hook();
    assert_eq!(word(0x0314), 0xEA31);
    clear();
    wait_frames(2);
    assert_eq!(all(&CALLS), [0; 4], "the timer's interrupt is still on");
    Timer::B1.stop();
}

fn table_runs_every_frame() {
    assert_eq!(TABLE.map(|r| r.line()), [40, 120, 255, 290]);
    set_rasters(&TABLE);
    // 80 frames: the 60 Hz interrupt comes near every line sooner or later.
    count_frames(80);
    let (c, e, l, w) = (all(&CALLS), all(&EARLY), all(&LATE), WRONG_ORDER.get());
    log!("calls {:?}, lines late {:?} to {:?}, irq stack {} bytes\n", c, e, l, irq_stack_used());
    assert_eq!(c, [80; 4]);
    assert_eq!(w, 0, "wrong order");
    // ~280 cycles of entry plus the handler's reading; never early, and the
    // KERNAL's interrupt right before a line costs 2 lines at most.
    for i in 0..4 {
        assert!(e[i] >= 3 && l[i] <= 7, "entry {}", i);
    }
    assert!(irq_stack_used() < 200);
}

fn kernal_goes_on() {
    // 50 PAL frames are one second: the jiffy clock counts 60.
    let j = peek(0xA2);
    clear();
    wait_frames(50);
    let n = peek(0xA2).wrapping_sub(j);
    let c = all(&CALLS);
    log!("{} jiffies in 50 frames\n", n);
    assert!((59..=61).contains(&n));
    assert!(c.iter().all(|&c| (49..=51).contains(&c)), "{:?}", c);
    set_kernal_tick(false);
    let j = peek(0xA2);
    wait_frames(10);
    assert_eq!(peek(0xA2), j, "tick switched off");
    set_kernal_tick(true);
    wait_frames(5);
    assert!(peek(0xA2) != j);
}

fn d011_changes_keep_the_lines() {
    // The main program changes $D011 all the time, also while the compare
    // line or the beam is past 255.
    count_frames(0);
    for i in 0..3000u16 {
        modify_control1(|c| (c - Control1::YSCROLL) | Control1::from_bits_retain(i as u8 & 7));
    }
    // So does changing the mode.
    for i in 0..1000u16 {
        c64_irq::set_mode(if i & 1 == 0 { vic::Mode::ExtendedColorText } else { vic::Mode::Text });
    }
    // And once per frame below line 255, after the last entry: a plain
    // read-modify-write would leave the compare line for entry 0 at 40 + 256.
    for i in 0..10u8 {
        vic::wait_line(300);
        modify_control1(|c| (c - Control1::YSCROLL) | Control1::from_bits_retain(i & 7));
        vic::wait_line(10);
        vic::wait_line(300);
        c64_irq::set_mode(vic::Mode::Text);
        vic::wait_line(10);
    }
    modify_control1(|c| (c - Control1::YSCROLL) | Control1::from_bits_retain(3));
    let (c, l, w) = (all(&CALLS), all(&LATE), WRONG_ORDER.get());
    log!("calls {:?}, at most {:?} lines late\n", c, l);
    assert!(c[0] > 5 && w == 0);
    assert!(c.iter().all(|&n| n.abs_diff(c[0]) <= 1), "interrupts lost");
    assert!(l.iter().all(|&l| l <= 10), "an interrupt on a wrong line");
}

fn with_and_rasters() {
    // Switching the KERNAL out for a moment blocks IRQs, loses none.
    count_frames(0);
    let mut sum = 0u8;
    while CALLS[0].get() < 10 {
        sum = sum.wrapping_add(with(Config::AllRam, || peek(0xE000)));
    }
    core::hint::black_box(sum);
    let (c, w) = (all(&CALLS), WRONG_ORDER.get());
    assert_eq!(w, 0);
    assert!(c.iter().all(|&n| n.abs_diff(c[0]) <= 1), "{:?}", c);
    assert_eq!(word(0x0314) < c64_mem::program_end(), true);
}

extern "C" fn tick(which: CiaInterrupts) {
    if which.contains(CiaInterrupts::TIMER_B) {
        TICKS.set(TICKS.get() + 1);
    }
}

fn cia1_timer_b() {
    set_cia1_handler(Some(tick));
    wait_frames(1);
    TICKS.set(0);
    // 10 PAL frames of 312 * 63 cycles, a tick every 5000: 39.
    Timer::B1.start(5000, true);
    wait_frames(10);
    Timer::B1.stop();
    let n = TICKS.get();
    log!("{} ticks\n", n);
    assert!((38..=40).contains(&n));
    wait_frames(2);
    assert_eq!(TICKS.get(), n, "stopped");
    // Once.
    Timer::B1.start(PAL_HZ / 1000, false);
    wait_frames(2);
    assert_eq!(TICKS.get(), n + 1);
    set_cia1_handler(None);
    assert_eq!(NTSC_HZ / PAL_HZ, 1);
}

extern "C" fn crash(which: Interrupts) {
    if which == Interrupts::SPRITE_SPRITE {
        CRASHES.set(CRASHES.get() + 1);
        // One interrupt per reading of the collision register.
        let _ = vic::SPRITE_SPRITE_COLLISION.read();
    }
}

fn sprite_collision() {
    // Two solid sprites on the same spot, data in the cassette buffer.
    for i in 0..63 {
        c64_mem::ram_write(0x0340 + i, 0xFF);
    }
    for s in [Sprite::S0, Sprite::S1] {
        VideoLayout::START.set_sprite_data(s, 0x0340);
        vic::set_sprite_pos(s, 100, 150);
    }
    let _ = vic::SPRITE_SPRITE_COLLISION.read();
    set_vic_handler(Interrupts::SPRITE_SPRITE, Some(crash));
    count_frames(0);
    assert_eq!(CRASHES.get(), 0);
    vic::SPRITE_ENABLE.write(Sprites::S0 | Sprites::S1);
    wait_frames(5);
    vic::SPRITE_ENABLE.write(Sprites::empty());
    let n = CRASHES.get();
    log!("{} collision interrupts in 5 frames\n", n);
    assert!(n >= 4, "collision interrupts missing");
    set_vic_handler(Interrupts::SPRITE_SPRITE, None);
    assert!(!vic::IRQ_ENABLE.read().contains(Interrupts::SPRITE_SPRITE));
    // The raster table went on.
    assert_eq!(WRONG_ORDER.get(), 0);
    assert!(CALLS[3].get() >= 4);
}

fn table_off_and_uninstall() {
    set_rasters(&[]);
    clear();
    wait_frames(3);
    assert_eq!(all(&CALLS), [0; 4]);
    set_rasters(&TABLE);
    wait_frames(2);
    uninstall();
    assert_eq!(word(0x0314), 0xEA31);
    clear();
    let j = peek(0xA2);
    wait_frames(5);
    assert_eq!(all(&CALLS), [0; 4]);
    assert!(peek(0xA2) != j, "KERNAL interrupt not back");
}

c64_test::tests!(
    vectors_are_even,
    installs,
    table_runs_every_frame,
    kernal_goes_on,
    d011_changes_keep_the_lines,
    with_and_rasters,
    cia1_timer_b,
    sprite_collision,
    table_off_and_uninstall,
    exit_hook_uninstalls,
);
