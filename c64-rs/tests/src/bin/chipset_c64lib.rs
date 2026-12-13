//! What c64lib's `chipset` has labels, functions and macros for, with the cases it checks while
//! it assembles and those of its 64spec files (<https://github.com/c64lib/chipset>, MIT).
#![no_std]
#![no_main]

use c64::cia::{CIA1, CIA2, CiaInterrupts};
use c64::prelude::*;
use c64::sys::cpu::CpuPort;
use c64::sys::map;
use c64::vic::{Bank, Control1, Control2, Interrupts, MemoryPointers, Mode, Sprites};

/// The addresses of vic2.asm, in its order.
fn vic_addresses() {
    for (n, s) in Sprite::ALL.into_iter().enumerate() {
        let n = n as u16;
        assert_eq!([vic::SPRITE_X.get(s).addr(), vic::SPRITE_Y.get(s).addr()], [0xD000 + 2 * n, 0xD001 + 2 * n]);
        assert_eq!(vic::SPRITE_COLOR.get(s).addr(), 0xD027 + n);
        assert_eq!(s.bit().bits(), 1 << n);
    }
    let have = [
        vic::SPRITE_X_MSB.addr(),
        vic::CONTROL1.addr(),
        vic::RASTER.addr(),
        vic::LIGHTPEN_X.addr(),
        vic::LIGHTPEN_Y.addr(),
        vic::SPRITE_ENABLE.addr(),
        vic::CONTROL2.addr(),
        vic::SPRITE_EXPAND_Y.addr(),
        vic::MEMORY.addr(),
        vic::IRQ_STATUS.addr(),
        vic::IRQ_ENABLE.addr(),
        vic::SPRITE_PRIORITY.addr(),
        vic::SPRITE_MULTICOLOR.addr(),
        vic::SPRITE_EXPAND_X.addr(),
        vic::SPRITE_SPRITE_COLLISION.addr(),
        vic::SPRITE_BACKGROUND_COLLISION.addr(),
        vic::BORDER.addr(),
        vic::BACKGROUND0.addr(),
        vic::BACKGROUND1.addr(),
        vic::BACKGROUND2.addr(),
        vic::BACKGROUND3.addr(),
        vic::SPRITE_MULTICOLOR0.addr(),
        vic::SPRITE_MULTICOLOR1.addr(),
    ];
    for (a, want) in have.into_iter().zip(0xD010..) {
        assert_eq!(a, want);
    }
    assert!(map::VIC == 0xD000 && color_ram::BASE == 0xD800 && map::COLOR_RAM == 0xD800);
}

/// The bits: vic2.asm, mos6510.asm, cia.asm.
const _: () = {
    assert!(Control1::RASTER8.bits() == 0x80 && Control1::EXTENDED_COLOR.bits() == 0x40 && Control1::BITMAP.bits() == 0x20);
    assert!(Control1::DISPLAY_ON.bits() == 0x10 && Control1::ROWS25.bits() == 8);
    assert!(Control2::RES.bits() == 0x20 && Control2::MULTICOLOR.bits() == 0x10 && Control2::COLS40.bits() == 8);
    assert!(Interrupts::IRQ.bits() == 0x80 && Interrupts::LIGHTPEN.bits() == 8 && Interrupts::SPRITE_SPRITE.bits() == 4);
    assert!(Interrupts::SPRITE_BACKGROUND.bits() == 2 && Interrupts::RASTER.bits() == 1);
    assert!(CpuPort::CASSETTE_MOTOR_OFF.bits() == 0x20 && CpuPort::CASSETTE_SENSE.bits() == 0x10 && CpuPort::CASSETTE_OUT.bits() == 8);
    assert!(CpuPort::CHAREN.bits() == 4 && CpuPort::HIRAM.bits() == 2 && CpuPort::LORAM.bits() == 1);
    // RAM_RAM_RAM is %000, where ours is %100: the same for the processor.
    assert!(mem::Config::AllRam.bits() & 3 == 0 && mem::Config::Char.bits() == 1 && mem::Config::CharKernal.bits() == 2);
    assert!(mem::Config::BasicCharKernal.bits() == 3 && mem::Config::Io.bits() == 5);
    assert!(mem::Config::IoKernal.bits() == 6 && mem::Config::BasicIoKernal.bits() == 7);
    // getTextOffset
    assert!(screen::cell(0, 0) == 0 && screen::cell(39, 0) == 39 && screen::cell(0, 1) == 40);
    assert!(screen::cell(19, 12) == 499 && screen::cell(39, 24) == 999);
    // calculateControl1ForMode, calculateControl2ForMode
    assert!(Mode::Text.control1().bits() == 0 && Mode::Text.control2().bits() == 0);
    assert!(Mode::MulticolorText.control1().bits() == 0 && Mode::MulticolorText.control2().bits() == 0x10);
    assert!(Mode::Bitmap.control1().bits() == 0x20 && Mode::Bitmap.control2().bits() == 0);
    assert!(Mode::MulticolorBitmap.control1().bits() == 0x20 && Mode::MulticolorBitmap.control2().bits() == 0x10);
    assert!(Mode::ExtendedColorText.control1().bits() == 0x40 && Mode::ExtendedColorText.control2().bits() == 0);
};

fn cia_addresses() {
    for (c, base) in [(CIA1, 0xDC00), (CIA2, 0xDD00)] {
        assert_eq!([c.base(), c.pra().addr(), c.prb().addr(), c.ddra().addr()], [base, base, base + 1, base + 2]);
        assert_eq!([c.ddrb().addr(), c.sdr().addr(), c.control_a().addr(), c.control_b().addr()], [base + 3, base + 12, base + 14, base + 15]);
    }
}

/// getTextMemory, getBitmapMemory, configureTextMemory, configureBitmapMemory.
fn memory_control() {
    let start = vic::MEMORY.read();
    let peek = || unsafe { core::ptr::read_volatile(0xD018 as *const u8) } & 0xFE;
    for (screen, chars, want) in [(0, 0, 0), (15, 7, 0xFE), (4, 2, 0x44), (15, 4, 0xF8), (4, 4, 0x48)] {
        vic::MEMORY.write(MemoryPointers::new(screen * 0x400, chars * 0x800));
        assert_eq!(peek(), want);
    }
    vic::MEMORY.write(start);
}

/// setVICBank: the values of the bits in CIA 2's port.
fn banks() {
    for (b, bits) in [(Bank::B3, 0), (Bank::B2, 1), (Bank::B1, 2), (Bank::B0, 3)] {
        vic::set_bank(b);
        assert_eq!(CIA2.pra().read() & 3, bits);
        assert_eq!(vic::bank(), b);
    }
}

/// locateSprite. c64lib 0.5.0 leaves the sprite at 261 in the second case: it never clears
/// the ninth bit.
fn sprites() {
    vic::set_sprite_pos(Sprite::S3, 257, 5);
    assert_eq!((vic::sprite_x(Sprite::S3), vic::SPRITE_Y.get(Sprite::S3).read()), (257, 5));
    vic::set_sprite_x(Sprite::S3, 5);
    assert_eq!(vic::sprite_x(Sprite::S3), 5);
}

/// setRaster: the compare value can't be read back, so look when the VIC reports it.
fn raster_compare() {
    for line in [0u16, 100, 255, 256, 300] {
        vic::set_raster_compare(line);
        c64_test::wait_frames(1);
        vic::acknowledge(Interrupts::all());
        while !vic::IRQ_STATUS.read().contains(Interrupts::RASTER) {}
        let at = vic::raster_line();
        assert!(at >= line && at <= line + 2, "line {}: reported at {}", line, at);
    }
}

/// disableCIAInterrupts: the KERNAL's clock stands still.
fn cia_interrupts_off() {
    for c in [CIA1, CIA2] {
        c.disable_interrupts(CiaInterrupts::all());
        c.interrupts();
    }
    let t = clock::ticks();
    c64_test::wait_frames(5);
    assert_eq!(clock::ticks(), t);
    CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    c64_test::wait_frames(5);
    assert!(clock::ticks() != t);
}

/// disableNMI: a handler that does nothing (here it counts, to show that they come).
fn nmi_off() {
    static COUNT: mem::ZeroPage<u8> = mem::ZeroPage::new(0);
    extern "C" fn nothing(_: CiaInterrupts) {
        COUNT.set(COUNT.get().wrapping_add(1));
    }
    irq::set_nmi_handler(Some(nothing));
    irq::Timer::A2.start(10_000, true);
    c64_test::wait_frames(5);
    irq::Timer::A2.stop();
    irq::set_nmi_handler(None);
    // 5 * 19,656 cycles.
    assert!(COUNT.get() >= 8 && COUNT.get() <= 11);
}

c64_test::tests!(vic_addresses, cia_addresses, memory_control, banks, sprites, raster_compare, cia_interrupts_off, nmi_off);
