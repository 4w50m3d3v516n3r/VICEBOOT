//! c64-sys: the register types themselves (reg.rs), on plain RAM in the
//! cassette buffer ($033C-$03FB), where every access can be checked.
#![no_std]
#![no_main]

use c64_sys::reg::{Index, RO, RW, RWArray, Value, WO, WOArray};
use c64_sys::vic::{Color, Sprite};

const BUF: u16 = 0x0340;

fn ram(a: u16) -> u8 {
    // SAFETY: the cassette buffer.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn single_registers() {
    // SAFETY (all `at` below): cassette buffer RAM, unused by the program.
    let rw: RW<u8> = unsafe { RW::at(BUF) };
    let ro: RO<u8> = unsafe { RO::at(BUF) };
    let wo: WO<u8> = unsafe { WO::at(BUF + 1) };
    assert_eq!((rw.addr(), ro.addr(), wo.addr()), (BUF, BUF, BUF + 1));
    rw.write(0x42);
    assert_eq!(ram(BUF), 0x42);
    assert_eq!(rw.read(), 0x42);
    assert_eq!(ro.read(), 0x42);
    rw.modify(|v| v + 1);
    assert_eq!(ram(BUF), 0x43);
    wo.write(0x99);
    assert_eq!(ram(BUF + 1), 0x99);
}

fn typed_values() {
    // A colour register keeps 4 bits: reading ignores the upper nibble.
    let c: RW<Color> = unsafe { RW::at(BUF) };
    c.write(Color::Cyan);
    assert_eq!(ram(BUF), 3);
    // SAFETY: cassette buffer.
    unsafe { core::ptr::write_volatile(BUF as *mut u8, 0xF7) };
    assert_eq!(c.read(), Color::Yellow);
    assert_eq!(Color::Orange.to_byte(), 8);
    assert_eq!(<u8 as Value>::from_byte(7), 7);
}

fn register_groups() {
    let arr: RWArray<u8, Sprite> = unsafe { RWArray::at(BUF, 2) };
    let wo: WOArray<u8, Sprite> = unsafe { WOArray::at(BUF + 1, 2) };
    for s in Sprite::ALL {
        assert_eq!(s.index(), s as u8);
        assert_eq!(arr.get(s).addr(), BUF + 2 * s as u16);
        arr.get(s).write(s as u8 * 3);
        wo.get(s).write(0xF0 | s as u8);
    }
    for s in Sprite::ALL {
        assert_eq!(arr.get(s).read(), s as u8 * 3);
        assert_eq!(ram(BUF + 1 + 2 * s as u16), 0xF0 | s as u8);
    }
}

c64_test::tests!(single_registers, typed_values, register_groups);
