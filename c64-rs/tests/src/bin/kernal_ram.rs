//! c64-kernal in a program without the KERNAL ROM (c64_mem::prepare!): calls switch it in,
//! raster interrupts, timers and NMIs of the program go on meanwhile and see the program's
//! own memory.
#![no_std]
#![no_main]

use c64::cia::CiaInterrupts;
use c64::irq::Timer;
use c64::prelude::*;
use c64_kernal::vectors::{self, Vector};

mem::prepare!(mem::Config::Io);

const MARK: *mut u8 = 0xE123 as *mut u8;

mem::zero_page! {
    static RASTERS: u16 = 0;
    static TICKS: u16 = 0;
    static NMIS: u16 = 0;
    // Interrupts that didn't see the RAM under the KERNAL.
    static WRONG: u16 = 0;
    static WITH_KERNAL: u16 = 0;
}

fn count(c: &mem::ZeroPage<u16>) {
    c.set(c.get() + 1);
    // SAFETY: RAM in this program's configuration.
    if unsafe { MARK.read_volatile() } != 0x5A || mem::current() != mem::Config::Io {
        WRONG.set(WRONG.get() + 1);
    }
}

extern "C" fn raster() {
    count(&RASTERS);
}
extern "C" fn tick(_: CiaInterrupts) {
    count(&TICKS);
}
extern "C" fn nmi(_: CiaInterrupts) {
    count(&NMIS);
}

static TABLE: [Raster; 2] = [Raster::new(60, raster), Raster::new(180, raster)];

fn start_interrupts() {
    // SAFETY: free RAM under the KERNAL.
    unsafe { MARK.write_volatile(0x5A) };
    irq::set_rasters(&TABLE);
    irq::set_cia1_handler(Some(tick));
    Timer::B1.start(5_000, true);
    irq::set_nmi_handler(Some(nmi));
    Timer::A2.start(3_001, true);
}

fn stop_interrupts() {
    Timer::B1.stop();
    Timer::A2.stop();
    irq::uninstall();
}

#[track_caller]
fn nothing_wrong() {
    let w = WRONG.get();
    assert!(w == 0, "{w} interrupts saw the KERNAL's ROM");
    assert!(mem::current() == mem::Config::Io);
}

fn calls_switch_the_kernal_in() {
    // SAFETY: RAM.
    unsafe { (0xFF80 as *mut u8).write_volatile(0x99) };
    assert!(raw::revision() == 3);
    assert!(raw::screen() == (40, 25));
    assert!(mem::current() == mem::Config::Io);
    // SAFETY: as above.
    assert!(unsafe { (0xFF80 as *const u8).read_volatile() } == 0x99);
    // The vectors are as they were; inside, they lead to our two handlers.
    let (irq, nmi) = (vectors::get(Vector::Irq), vectors::get(Vector::Nmi));
    assert!(irq == 0xEA31 && nmi == 0xFE47, "{irq:#X} {nmi:#X}");
    kernal::with_kernal(|| {
        assert!(mem::current() == mem::Config::IoKernal);
        assert!(vectors::get(Vector::Irq) != irq && vectors::get(Vector::Nmi) != nmi);
        // Again inside: nothing happens twice.
        kernal::with_kernal(|| assert!(mem::current() == mem::Config::IoKernal));
        assert!(mem::current() == mem::Config::IoKernal);
    });
    assert!(vectors::get(Vector::Irq) == irq && vectors::get(Vector::Nmi) == nmi);
    raw::restor();
    assert!(vectors::get(Vector::Irq) == irq && vectors::get(Vector::Nmi) == nmi);
}

fn interrupts_go_on_in_long_calls() {
    start_interrupts();
    let (r, t, n) = (RASTERS.get(), TICKS.get(), NMIS.get());
    kernal::with_kernal(|| {
        vic::wait_frames(100);
        // SAFETY: ROM.
        WITH_KERNAL.set(unsafe { (0xFF80 as *const u8).read_volatile() } as u16);
    });
    let (r, t, n) = (RASTERS.get() - r, TICKS.get() - t, NMIS.get() - n);
    stop_interrupts();
    c64_test::log!("rasters {r} timer {t} nmis {n} ... ");
    assert!(WITH_KERNAL.get() == 3);
    nothing_wrong();
    // 100 frames: 200 raster interrupts, 1,965,600 cycles.
    assert!((198..=202).contains(&r) && (388..=398).contains(&t) && (645..=660).contains(&n));
}

fn many_short_calls() {
    start_interrupts();
    let (r, n) = (RASTERS.get(), NMIS.get());
    raw::chrout(0x93);
    for round in 0..20u8 {
        raw::set_plot(0, round);
        for c in 0..40 {
            raw::chrout(b'A' + (round + c) % 26);
        }
    }
    let (r, n) = (RASTERS.get() - r, NMIS.get() - n);
    stop_interrupts();
    c64_test::log!("rasters {r} nmis {n} ... ");
    nothing_wrong();
    assert!(r > 10 && n > 30);
    for round in 0..20u16 {
        for c in 0..40u16 {
            // SAFETY: the screen.
            let got = unsafe { ((0x0400 + round * 40 + c) as *const u8).read_volatile() };
            assert!(got as u16 == 1 + (round + c) % 26, "{round} {c}: {got}");
        }
    }
}

fn keys_without_the_kernals_interrupt() {
    use c64::sys::cia::CIA1;
    keyboard::clear();
    assert!(keyboard::key().is_none());
    // The key "1", see kernal_keyboard.
    let poke = |a: u16, v: u8| unsafe { (a as *mut u8).write_volatile(v) };
    for (i, b) in [0xA9, 56, 0x85, 0xCB, 0x4C, 0x48, 0xEB].into_iter().enumerate() {
        poke(0x0340 + i as u16, b);
    }
    poke(0x028F, 0x40);
    poke(0x0290, 0x03);
    CIA1.prb().write(0xFE);
    CIA1.ddrb().write(1);
    let k = keyboard::key();
    CIA1.ddrb().write(0);
    CIA1.prb().write(0xFF);
    poke(0x028F, 0x48);
    poke(0x0290, 0xEB);
    assert!(k == Some(Key::Char('1')), "{k:?}");
    assert!(keyboard::key().is_none());
    assert!(!keyboard::stop_pressed());
    // Asking for RUN/STOP doesn't move the clock (it went a tick ahead with each question once).
    let before = c64_kernal::clock::ticks();
    for _ in 0..100 {
        assert!(!keyboard::stop_pressed());
    }
    let moved = c64_kernal::clock::ticks().wrapping_sub(before);
    assert!(moved <= 2, "the clock moved {moved} ticks in 100 questions");
}

c64_test::tests!(calls_switch_the_kernal_in, interrupts_go_on_in_long_calls, many_short_calls, keys_without_the_kernals_interrupt);
