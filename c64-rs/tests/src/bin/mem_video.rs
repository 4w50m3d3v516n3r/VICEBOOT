//! c64-mem: VIC memory layouts. That the VIC really reads screen, character
//! set and sprite data at the layout's addresses is checked through a
//! sprite-background collision: it only happens if all three are right.
#![no_std]
#![no_main]

use c64_mem::*;
use c64_sys::cia::{CIA2, ControlA};
use c64_sys::vic::{self, Bank, Sprite, Sprites};
use c64_test::{log, wait_frames};

/// Bank 3, everything in the RAM under the KERNAL.
const HIGH: VideoLayout = VideoLayout::text(0xE000, 0xE800);
const HIGH_SPRITE: u16 = 0xF000;
/// Bank 3 as well, but the screen in the RAM under the VIC's registers.
const UNDER_IO: VideoLayout = VideoLayout::text(0xD000, 0xE800);
const PICTURE: VideoLayout = VideoLayout::bitmap(0xCC00, 0xE000);
/// Computed at compile time.
const SPRITE_POINTER: u8 = HIGH.sprite_pointer(HIGH_SPRITE);

fn addresses_and_registers() {
    assert_eq!(VideoLayout::current(), VideoLayout::START);
    assert_eq!((HIGH.bank(), HIGH.screen(), HIGH.chars()), (Bank::B3, 0xE000, 0xE800));
    assert_eq!((HIGH.pointers().screen(), HIGH.pointers().chars()), (0x2000, 0x2800));
    assert_eq!((PICTURE.bank(), PICTURE.pointers().screen(), PICTURE.pointers().chars()), (Bank::B3, 0x0C00, 0x2000));
    assert_eq!(VideoLayout::text(0x8400, 0x9000).bank(), Bank::B2);
    assert_eq!(SPRITE_POINTER, 0xC0);
    assert_eq!([0x0FFF, 0x1000, 0x1FFF, 0x2000, 0x5000, 0x9000, 0x9FFF, 0xD000].map(vic_sees), {
        use Area::{CharRom as C, Ram as R};
        [R, C, C, R, R, C, C, R]
    });
    HIGH.apply();
    let now = VideoLayout::current();
    VideoLayout::START.apply();
    assert_eq!(now, HIGH);
    assert_eq!(VideoLayout::current(), VideoLayout::START);
}

fn glyph(at: u16) -> [u8; 8] {
    let mut g = [0; 8];
    ram_copy_out(at, &mut g);
    g
}

fn char_rom_copies() {
    // CIA 2 timer A counts the cycles (one-shot from $FFFF).
    CIA2.control_a().write(ControlA::empty());
    CIA2.set_timer_a(0xFFFF);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
    copy_char_rom(CharSet::UpperGraphics, 0xE800);
    let cycles = 0xFFFF - CIA2.timer_a();
    log!("copy_char_rom: {} cycles for 2048 bytes\n", cycles);
    // 16 per byte, plus the VIC's share (bad lines, up to 7 %) and the switch.
    assert!((32768..38000).contains(&cycles), "{}", cycles);
    // Code 1: 'A' in the first set, 'a' in the second.
    assert_eq!(glyph(0xE800 + 8), [0x18, 0x3C, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00]);
    // The last character: reversed, so the whole 2048 bytes arrived.
    let last = glyph(0xEFF8);
    assert_eq!(last, glyph(0xE800 + 127 * 8).map(|b| !b));
    // Under I/O too (the VIC's registers are not written).
    let border = vic::BORDER.read();
    copy_char_rom(CharSet::LowerUpper, 0xD000);
    assert_eq!(glyph(0xD000 + 8), [0x00, 0x00, 0x3C, 0x06, 0x3E, 0x66, 0x3E, 0x00]);
    assert_eq!(vic::BORDER.read(), border);
}

/// Shows `layout` with one solid character at row 10, column 10 (if `solid`)
/// and a solid sprite on it; returns the sprite-background collisions.
fn collides(layout: VideoLayout, solid: bool) -> bool {
    const ROW: [u8; 40] = [0; 40];
    for r in 0..25 {
        ram_copy_in(layout.screen() + r * 40, &ROW);
    }
    // Character 0 empty, character 1 solid.
    ram_copy_in(layout.chars(), &[0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255]);
    ram_copy_in(HIGH_SPRITE, &[0xFF; 63]);
    if solid {
        ram_write(layout.screen() + 10 * 40 + 10, 1);
    }
    layout.set_sprite_data(Sprite::S0, HIGH_SPRITE);
    // Column 10, row 10 in sprite coordinates.
    vic::set_sprite_pos(Sprite::S0, 24 + 80, 50 + 80);
    vic::SPRITE_ENABLE.write(Sprites::S0);
    layout.apply();
    wait_frames(2);
    let _ = vic::SPRITE_BACKGROUND_COLLISION.read();
    wait_frames(2);
    let hit = vic::SPRITE_BACKGROUND_COLLISION.read().contains(Sprites::S0);
    VideoLayout::START.apply();
    vic::SPRITE_ENABLE.write(Sprites::empty());
    hit
}

fn vic_reads_the_layout() {
    assert!(collides(HIGH, true), "no collision: the VIC doesn't see the layout's memory");
    // Controls: no solid character, no collision.
    assert!(!collides(HIGH, false));
}

fn vic_reads_ram_under_io() {
    let border = vic::BORDER.read();
    assert!(collides(UNDER_IO, true));
    assert!(!collides(UNDER_IO, false));
    assert_eq!(vic::BORDER.read(), border);
}

fn sprite_shapes() {
    let mut shape = [0u8; 63];
    for (i, b) in shape.iter_mut().enumerate() {
        *b = i as u8 + 100;
    }
    let l = VideoLayout::text(0xC000, 0xE800);
    ram_write(HIGH_SPRITE + 63, 0x77);
    l.load_sprite(vic::Sprite::S3, HIGH_SPRITE, &shape);
    let mut back = [0u8; 63];
    ram_copy_out(HIGH_SPRITE, &mut back);
    assert_eq!(back, shape);
    assert_eq!(ram_read(HIGH_SPRITE + 63), 0x77, "one byte too many");
    // The pointer: the data's number in the bank, in units of 64 bytes.
    assert_eq!(ram_read(l.screen() + 1016 + 3) as u16, (HIGH_SPRITE - 0xC000) / 64);
}

c64_test::tests!(addresses_and_registers, char_rom_copies, vic_reads_the_layout, vic_reads_ram_under_io, sprite_shapes);
