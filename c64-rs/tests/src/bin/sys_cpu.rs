//! c64-sys: the CPU port (cpu.rs), colour RAM (color_ram.rs) and the memory
//! map (map.rs). Expected ROM bytes are from KERNAL 901227-03, BASIC
//! 901226-01 and character ROM 901225-01 (the ROMs VICE runs here).
#![no_std]
#![no_main]

use c64_sys::cia::{CIA1, CiaInterrupts};
use c64_sys::cpu::{self, CpuPort};
use c64_sys::vic::Color;
use c64_sys::{color_ram, map};

unsafe extern "C" {
    /// End of the program's code and data (llvm-mos link script).
    static __heap_start: u8;
}

fn peek(a: u16) -> u8 {
    // SAFETY: plain memory/ROM reads at addresses the tests choose.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn poke(a: u16, v: u8) {
    // SAFETY: RAM the program doesn't use (checked by the callers).
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

fn word(a: u16) -> u16 {
    peek(a) as u16 | (peek(a + 1) as u16) << 8
}

/// Banking tests switch ROM in over $A000-$BFFF: the program must end below.
fn program_ends_below_basic_rom() {
    // SAFETY: only the symbol's address is used.
    let end = unsafe { core::ptr::addr_of!(__heap_start) } as u16;
    assert!(end < map::BASIC_ROM, "program reaches ${:04x}", end);
}

fn start_up_configuration() {
    // The llvm-mos start-up banks BASIC out ($36): RAM at $A000-$BFFF,
    // I/O at $D000, KERNAL at $E000.
    let p = cpu::port();
    assert_eq!(p.bits() & 7, (CpuPort::HIRAM | CpuPort::CHAREN).bits());
    assert!(p.contains(CpuPort::CASSETTE_SENSE)); // no tape button pressed
    assert_eq!(cpu::ddr(), 0x2F);
}

fn basic_rom_in_and_out() {
    program_ends_below_basic_rom();
    let p = cpu::port();
    // RAM under BASIC: write a pattern while BASIC is out.
    poke(map::BASIC_ROM, 0x5A);
    poke(map::BASIC_ROM + 1, 0xA5);
    // SAFETY: the program, stack and handlers are below $A000 (checked).
    unsafe { cpu::set_port(p | CpuPort::LORAM) };
    let rom = (word(map::BASIC_ROM), word(map::BASIC_ROM + 2));
    // Writes go to the RAM below even while the ROM is visible.
    poke(map::BASIC_ROM + 2, 0x11);
    unsafe { cpu::set_port(p) };
    assert_eq!(rom, (0xE394, 0xE37B), "BASIC ROM cold/warm start vectors");
    assert_eq!((peek(map::BASIC_ROM), peek(map::BASIC_ROM + 1), peek(map::BASIC_ROM + 2)), (0x5A, 0xA5, 0x11));
}

fn char_rom_instead_of_io() {
    let p = cpu::port();
    // No interrupt while I/O is away (the KERNAL's handler reads the CIAs).
    CIA1.disable_interrupts(CiaInterrupts::all());
    // SAFETY: the program is below $D000; no interrupt handler can run.
    unsafe { cpu::set_port(p - CpuPort::CHAREN) };
    let mut at = [0u8; 8];
    for (i, b) in at.iter_mut().enumerate() {
        *b = peek(map::CHAR_ROM + i as u16);
    }
    unsafe { cpu::set_port(p) };
    let _ = CIA1.interrupts();
    CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    assert_eq!(at, [0x3C, 0x66, 0x6E, 0x6E, 0x60, 0x62, 0x3C, 0x00], "character '@'");
}

fn direction_register() {
    program_ends_below_basic_rom();
    let d = cpu::ddr();
    // Bit 0 (LORAM) as input reads 1 (pull-up): BASIC ROM appears.
    poke(map::BASIC_ROM, 0x00);
    // SAFETY: as in basic_rom_in_and_out.
    unsafe { cpu::set_ddr(d & !1) };
    let seen = peek(map::BASIC_ROM);
    unsafe { cpu::set_ddr(d) };
    assert_eq!(seen, 0x94, "LORAM as input should read as 1");
    assert_eq!(peek(map::BASIC_ROM), 0x00);
    assert_eq!(cpu::ddr(), d);
}

fn color_ram_cells() {
    assert_eq!((color_ram::BASE, color_ram::CELLS), (0xD800, 1000));
    for c in Color::ALL {
        for off in [0u16, 1, 500, 999, 1023] {
            color_ram::write(off, c);
            assert_eq!(color_ram::read(off), c);
        }
    }
    // Offsets wrap at 1024.
    color_ram::write(1024 + 5, Color::Yellow);
    assert_eq!(color_ram::read(5), Color::Yellow);
    color_ram::fill(Color::LightBlue);
    for off in 0..color_ram::CELLS {
        assert_eq!(color_ram::read(off), Color::LightBlue);
    }
}

fn memory_map() {
    // The modules' registers are where the map says.
    assert_eq!(map::VIC, c64_sys::vic::SPRITE_X.get(c64_sys::vic::Sprite::S0).addr());
    assert_eq!(map::SID, c64_sys::sid::VOICE_FREQ_LO.get(c64_sys::sid::Voice::V1).addr());
    assert_eq!(map::COLOR_RAM, color_ram::BASE);
    assert_eq!((map::CIA1, map::CIA2), (c64_sys::cia::CIA1.base(), c64_sys::cia::CIA2.base()));
    assert_eq!((map::IO, map::CHAR_ROM, map::IO1, map::IO2), (0xD000, 0xD000, 0xDE00, 0xDF00));
    // KERNAL ROM contents.
    assert_eq!((word(map::NMI_VECTOR), word(map::RESET_VECTOR), word(map::IRQ_VECTOR)), (0xFE43, 0xFCE2, 0xFF48));
    assert_eq!((peek(map::KERNAL_ROM), peek(map::KERNAL_ROM + 1)), (0x85, 0x56)); // STA $56
    // The KERNAL's IRQ vector at $0314 points to its handler $EA31.
    assert_eq!(word(map::VECTORS), 0xEA31);
    // The start-up screen and its sprite pointers.
    assert_eq!(c64_sys::vic::MEMORY.read().screen(), map::SCREEN);
    assert_eq!(map::SPRITE_POINTERS, map::SCREEN + 0x3F8);
    assert_eq!((map::ZERO_PAGE, map::STACK, map::CASSETTE_BUFFER, map::BASIC_START, map::UPPER_RAM), (0, 0x100, 0x33C, 0x801, 0xC000));
}

c64_test::tests!(start_up_configuration, basic_rom_in_and_out, char_rom_instead_of_io, direction_register, color_ram_cells, memory_map);
