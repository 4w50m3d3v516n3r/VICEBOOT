//! c64-mem without the preparation step: the configuration table, `with`,
//! RAM under ROM and I/O. The program starts in the c64-rs start-up
//! configuration ($36: BASIC out).
#![no_std]
#![no_main]

use c64_mem::*;
use c64_sys::vic::{self, Sprite};
use c64_test::wait_frames;

fn peek(a: u16) -> u8 {
    // SAFETY: plain reads at addresses the tests choose.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn jiffy() -> u8 {
    peek(0xA2)
}

fn table() {
    use Area::*;
    // Mapping the Commodore 64, "6510 on-chip I/O port", bits 0-2.
    let want = [
        (7, Config::BasicIoKernal, BasicRom, Io, KernalRom, 8192 * 0),
        (6, Config::IoKernal, Ram, Io, KernalRom, 8192),
        (5, Config::Io, Ram, Io, Ram, 16384),
        (4, Config::AllRam, Ram, Ram, Ram, 20480),
        (3, Config::BasicCharKernal, BasicRom, CharRom, KernalRom, 0),
        (2, Config::CharKernal, Ram, CharRom, KernalRom, 8192),
        (1, Config::Char, Ram, CharRom, Ram, 16384),
    ];
    assert_eq!(Config::ALL.len(), 7);
    for (i, (bits, c, a, d, e, ram)) in want.iter().enumerate() {
        assert_eq!(Config::ALL[i], *c);
        assert_eq!(c.bits(), *bits);
        assert_eq!(Config::from_bits(0x30 | bits), *c);
        assert_eq!((c.a000(), c.d000(), c.e000()), (*a, *d, *e), "{:?}", c);
        assert_eq!(c.high_ram(), *ram as u16, "{:?}", c);
    }
    assert_eq!(Config::from_bits(0x30), Config::AllRam);
    assert_eq!(current(), Config::IoKernal);
}

fn with_char_rom() {
    let at = with(Config::CharKernal, || core::array::from_fn::<u8, 8, _>(|i| peek(0xD000 + i as u16)));
    assert_eq!(at, [0x3C, 0x66, 0x6E, 0x6E, 0x60, 0x62, 0x3C, 0x00], "character '@'");
    assert_eq!(current(), Config::IoKernal);
    // Back with I/O: the VIC answers again.
    vic::BORDER.write(vic::Color::Red);
    assert_eq!(vic::BORDER.read(), vic::Color::Red);
    vic::BORDER.write(vic::Color::LightBlue);
}

fn with_blocks_irqs_and_restores() {
    // The KERNAL's 60 Hz IRQ can't run inside `with` (both reads inside:
    // an IRQ just before `with` blocks them would be no error)...
    let (a, b) = with(Config::IoKernal, || {
        let a = jiffy();
        wait_frames(4);
        (a, jiffy())
    });
    assert_eq!(a, b, "jiffy clock ran inside with()");
    // The same without a switch; nested, they stay blocked to the end.
    let (a, b) = without_irqs(|| {
        let a = jiffy();
        without_irqs(|| ());
        wait_frames(4);
        (a, jiffy())
    });
    assert_eq!(a, b, "jiffy clock ran inside without_irqs()");
    let j = jiffy();
    // ...and runs again after it.
    wait_frames(4);
    assert!(jiffy() != j, "IRQs not back on after with()");
    // The return value comes through.
    assert_eq!(with(Config::Io, || 41 + 1), 42);
}

fn ram_under_io() {
    vic::set_sprite_x(Sprite::S0, 77);
    ram_write(0xD000, 0x42); // RAM under the VIC, not sprite 0's X
    assert_eq!(vic::SPRITE_X.get(Sprite::S0).read(), 77);
    assert_eq!(ram_read(0xD000), 0x42);
    let mut data = [0u8; 64];
    for (i, d) in data.iter_mut().enumerate() {
        *d = (i as u8).wrapping_mul(7);
    }
    ram_copy_in(0xD400, &data); // under the SID
    let mut back = [0u8; 64];
    ram_copy_out(0xD400, &mut back);
    assert_eq!(back, data);
    assert_eq!(current(), Config::IoKernal);
    assert_eq!((RAM_UNDER_IO.start, RAM_UNDER_IO.end()), (0xD000, 0xE000));
}

fn ram_under_kernal() {
    // Writes go to the RAM under the KERNAL; reads see the ROM.
    // SAFETY: RAM under the KERNAL, unused.
    unsafe { core::ptr::write_volatile(0xE000 as *mut u8, 0x5A) };
    assert_eq!(peek(0xE000), 0x85); // KERNAL ROM: STA $56
    assert_eq!(ram_read(0xE000), 0x5A);
    ram_write(0xE001, 0xA5);
    let mut b = [0u8; 2];
    ram_copy_out(0xE000, &mut b);
    assert_eq!(b, [0x5A, 0xA5]);
    // RAM under BASIC is plain RAM here.
    ram_write(0xA000, 0x11);
    assert_eq!((peek(0xA000), ram_read(0xA000)), (0x11, 0x11));
    assert_eq!((RAM_UNDER_BASIC.start, RAM_UNDER_BASIC.end()), (0xA000, 0xC000));
    assert_eq!((RAM_UNDER_KERNAL.start, RAM_UNDER_KERNAL.end()), (0xE000, 0xFFFA));
}

c64_test::tests!(table, with_char_rom, with_blocks_irqs_and_restores, ram_under_io, ram_under_kernal);
