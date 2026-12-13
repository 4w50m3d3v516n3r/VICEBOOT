//! c64::gfx::Canvas under the KERNAL while raster interrupts and a fast NMI timer run. For each dot the
//! KERNAL is out for a moment: an interrupt in there must neither crash nor spoil the picture.
#![no_std]
#![no_main]

use c64::gfx::PLACE;
use c64::irq::{Raster, Timer};
use c64::prelude::*;

zero_page! {
    static LINES: u16 = 0;
    static NMIS: u8 = 0;
    static LATE: u8 = 0;
}

extern "C" fn line() {
    LINES.set(LINES.get().wrapping_add(1));
    // How many lines after its own: all are 40 apart.
    let late = (vic::raster_line() as u8 - 20) % 40;
    if late > LATE.get() {
        LATE.set(late);
    }
}

static TABLE: [Raster; 6] = [Raster::new(20, line), Raster::new(60, line), Raster::new(100, line), Raster::new(140, line), Raster::new(180, line), Raster::new(220, line)];

extern "C" fn on_nmi(_: cia::CiaInterrupts) {
    NMIS.set(NMIS.get().wrapping_add(1));
}

fn empty() -> bool {
    let mut part = [0u8; 100];
    (0..8000).step_by(100).all(|at| {
        mem::ram_copy_out(PLACE.chars() + at, &mut part);
        part == [0; 100]
    })
}

/// Starts counting the clock cycles, independently of all interrupts.
fn start_cycles() {
    use c64::cia::{CIA2, ControlA, ControlB};
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
}

fn cycles() -> u32 {
    use c64::cia::{CIA2, ControlA};
    CIA2.control_a().write(ControlA::empty());
    (0xFFFF - CIA2.timer_b()) as u32 * 65536 + (0xFFFF - CIA2.timer_a()) as u32
}

/// Draws a lot, everything twice, so that it must be gone again. With `count` it checks that each picture had its six
/// interrupts: a lost one makes the table wait for a whole picture, so always six are missing, and only
/// a clock shows that. Gives the most lines one was late.
fn draw(text: bool, count: bool) -> u8 {
    let mut canvas = Canvas::hires(Color::White, Color::Black);
    canvas.set_pen(Pen::Invert);
    irq::set_rasters(&TABLE);
    vic::wait_line(251);
    LATE.set(0);
    let before = irq::critical(|| LINES.get());
    if count {
        start_cycles();
    }
    for _ in 0..2 {
        for i in 0..20 {
            canvas.line(i * 16, 0, 319 - i * 16, 199);
            canvas.line(0, i * 10, 319, 199 - i * 10);
        }
        canvas.disc(160, 100, 70);
        canvas.circle(10, 100, 70);
        if text {
            canvas.text(37, 90, "Interrupted!");
        }
    }
    vic::wait_line(251);
    let drawn = irq::critical(|| LINES.get()) - before;
    if count {
        // 19656 cycles are a picture on a PAL C64, where this test runs.
        let pictures = (cycles() + 19656 / 2) / 19656;
        assert!(drawn as u32 == pictures * 6, "{} interrupts in {} pictures", drawn, pictures);
    }
    irq::uninstall();
    assert!(drawn > 500, "{} interrupts", drawn);
    assert!(empty());
    c64_test::log!("{} interrupts, {} lines late ... ", drawn, LATE.get());
    LATE.get()
}

fn raster_interrupts() {
    vic::wait_line(251);
    irq::set_rasters(&TABLE);
    LATE.set(0);
    vic::wait_frames(5);
    let alone = LATE.get();
    c64_test::log!("alone {} ... ", alone);
    // At most one line more than without any drawing.
    assert!(draw(false, true) <= alone + 1);
    draw(true, true);
}

fn timer_interrupts_too() {
    irq::set_nmi_handler(Some(on_nmi));
    let before = NMIS.get();
    // No divisor of a picture's cycles, so that it meets each place of the program sometime.
    Timer::A2.start(1009, true);
    draw(true, false);
    Timer::A2.stop();
    irq::set_nmi_handler(None);
    assert!(NMIS.get() != before);
}

c64_test::tests!(raster_interrupts, timer_interrupts_too);
