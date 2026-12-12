//! c64-sys: VIC-II registers and helpers (vic.rs).
#![no_std]
#![no_main]

use c64_sys::cia::{CIA1, CiaInterrupts};
use c64_sys::vic::*;
use c64_test::{log, wait_frames};

const SCREEN: *mut u8 = 0x0400 as *mut u8;
/// Sprite data block 13 = $0340 (cassette buffer).
const SPRITE_BLOCK: u8 = 13;

/// The KERNAL's 60 Hz IRQ (CIA 1 timer A) off, for tests that need exact
/// raster timing; returns it to the way the KERNAL had it.
fn without_kernal_irq(f: impl FnOnce()) {
    CIA1.disable_interrupts(CiaInterrupts::all());
    f();
    CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
}

fn clear_screen() {
    for i in 0..1000 {
        // SAFETY: the start-up screen $0400-$07E7.
        unsafe { core::ptr::write_volatile(SCREEN.add(i), 32) };
    }
}

fn colors_read_back() {
    assert_eq!(Color::ALL.len(), 16);
    for (n, c) in Color::ALL.iter().enumerate() {
        assert_eq!(*c as u8, n as u8);
        assert_eq!(Color::from_nibble(0xF0 | n as u8), *c);
    }
    let regs = [BORDER, BACKGROUND0, BACKGROUND1, BACKGROUND2, BACKGROUND3, SPRITE_MULTICOLOR0, SPRITE_MULTICOLOR1];
    let saved: [Color; 7] = core::array::from_fn(|i| regs[i].read());
    for c in Color::ALL {
        for r in regs {
            r.write(c);
            assert_eq!(r.read(), c);
        }
        for s in Sprite::ALL {
            SPRITE_COLOR.get(s).write(c);
            assert_eq!(SPRITE_COLOR.get(s).read(), c);
        }
    }
    for (r, c) in regs.iter().zip(saved) {
        r.write(c);
    }
    assert_eq!(BORDER.addr(), 0xD020);
    assert_eq!(SPRITE_COLOR.get(Sprite::S7).addr(), 0xD02E);
}

fn sprite_numbers() {
    assert_eq!(Sprite::ALL.len(), 8);
    for (n, s) in Sprite::ALL.iter().enumerate() {
        assert_eq!(Sprite::new(n as u8), *s);
        assert_eq!(Sprite::new(n as u8 + 8), *s);
        assert_eq!(s.bit().bits(), 1 << n);
    }
}

fn sprite_positions() {
    for (n, s) in Sprite::ALL.iter().enumerate() {
        let x = 30 + 40 * n as u16; // 30 ... 310: crosses 256
        set_sprite_pos(*s, x, 60 + n as u8);
        assert_eq!(sprite_x(*s), x);
        assert_eq!(SPRITE_X.get(*s).read(), x as u8);
        assert_eq!(SPRITE_Y.get(*s).read(), 60 + n as u8);
    }
    // Sprites 6 (270) and 7 (310) have bit 8 set.
    assert_eq!(SPRITE_X_MSB.read(), Sprites::S6 | Sprites::S7);
    set_sprite_x(Sprite::S7, 5);
    assert_eq!(sprite_x(Sprite::S7), 5);
    assert_eq!(SPRITE_X_MSB.read(), Sprites::S6);
    assert_eq!(SPRITE_X.get(Sprite::S1).addr(), 0xD002);
    assert_eq!(SPRITE_Y.get(Sprite::S1).addr(), 0xD003);
}

fn sprite_bit_registers() {
    let regs = [SPRITE_ENABLE, SPRITE_EXPAND_Y, SPRITE_PRIORITY, SPRITE_MULTICOLOR, SPRITE_EXPAND_X];
    for v in [0x00u8, 0x5A, 0xA5, 0xFF] {
        for r in regs {
            r.write(Sprites::from_bits_retain(v));
            assert_eq!(r.read().bits(), v);
        }
    }
    for r in regs {
        r.write(Sprites::empty());
    }
}

fn control_registers() {
    let c1 = CONTROL1.read();
    // Start-up: display on, 25 rows, Y scroll 3.
    assert!(c1.contains(Control1::DISPLAY_ON | Control1::ROWS25));
    assert_eq!(c1.bits() & 7, 3);
    for n in 0..8 {
        set_scroll_y(n);
        assert_eq!(CONTROL1.read().bits() & 0x7F, (c1.bits() & 0x78) | n);
        set_scroll_x(n);
        assert_eq!(CONTROL2.read().bits() & 0x3F, (Control2::COLS40.bits()) | n);
    }
    set_scroll_y(3);
    set_scroll_x(0);
    CONTROL2.modify(|c| c - Control2::COLS40);
    assert!(!CONTROL2.read().contains(Control2::COLS40));
    CONTROL2.modify(|c| c | Control2::COLS40);
    assert_eq!(CONTROL2.read().bits() & 0x3F, 0x08);
}

fn memory_pointers() {
    // The llvm-mos start-up selects the lower/upper-case set: $17.
    let start = MEMORY.read();
    assert_eq!(start.screen(), 0x0400);
    assert_eq!(start.chars(), 0x1800);
    assert_eq!(MemoryPointers::new(0x0400, 0x1800), start);
    assert_eq!(MemoryPointers::new(0x0400, 0x1000).chars(), 0x1000);
    for screen in [0x0000u16, 0x0C00, 0x3C00] {
        for chars in [0x0000u16, 0x0800, 0x3800] {
            MEMORY.write(MemoryPointers::new(screen, chars));
            let m = MEMORY.read();
            assert_eq!((m.screen(), m.chars()), (screen, chars));
        }
    }
    MEMORY.write(start);
    assert_eq!(MEMORY.read(), start);
}

fn raster() {
    without_kernal_irq(|| {
        for _ in 0..2000 {
            assert!(raster_line() < 312);
        }
        // Compiled Rust polls about every 100 cycles (1.6 lines): wait_line
        // sees the line itself or one of the next two. Line-exact timing
        // is c64-irq's job (6502 assembly).
        for line in [0u16, 100, 255, 256, 300, 311] {
            // Read first, calculate afterwards (a `%` is a software
            // division and would cost lines).
            let saw = wait_line(line);
            let l = raster_line();
            let late = (saw + 312 - line) % 312;
            assert!(late <= 2, "wait_line({}) saw line {}", line, saw);
            log!("wait_line({}): saw {}, next read {}\n", line, saw, l);
        }
        // The 9-bit line and the low byte in RASTER belong together: read
        // RASTER between two raster_line() calls on the same line.
        let mut checked = 0;
        while checked < 50 {
            let a = raster_line();
            let r = RASTER.read();
            let b = raster_line();
            if a == b {
                assert_eq!(r, a as u8);
                checked += 1;
            }
        }
        let mut max = 0;
        for _ in 0..3000 {
            max = max.max(raster_line());
        }
        assert!(max > 255, "never saw bit 8 of the raster line (max {})", max);
    });
}

fn raster_compare_latch() {
    without_kernal_irq(|| {
        for line in [80u16, 280] {
            set_raster_compare(line);
            wait_line(line + 20);
            acknowledge(Interrupts::all());
            assert!(!IRQ_STATUS.read().contains(Interrupts::RASTER));
            // The latch sets when the beam reaches the compare line, even
            // without IRQ_ENABLE (no interrupt runs).
            while !IRQ_STATUS.read().contains(Interrupts::RASTER) {}
            let l = raster_line();
            assert!(l >= line && l <= line + 2, "compare {} latched, then line {}", line, l);
            acknowledge(Interrupts::RASTER);
            assert!(!IRQ_STATUS.read().contains(Interrupts::RASTER));
        }
    });
}

fn irq_enable_reads_back() {
    acknowledge(Interrupts::all());
    // Sources that can't fire here (no sprites on, no light pen).
    IRQ_ENABLE.write(Interrupts::SPRITE_SPRITE);
    assert_eq!(IRQ_ENABLE.read().bits() & 0x0F, Interrupts::SPRITE_SPRITE.bits());
    IRQ_ENABLE.write(Interrupts::empty());
    assert_eq!(IRQ_ENABLE.read().bits() & 0x0F, 0);
}

fn lightpen() {
    // The light pen input is joystick port 1's fire line = CIA 1 port B
    // bit 4: driving it low latches the beam position once per frame.
    without_kernal_irq(|| {
        CIA1.prb().write(0xFF);
        CIA1.ddrb().write(0x10);
        acknowledge(Interrupts::all());
        wait_frames(1);
        for line in [120u16, 200] {
            wait_line(line);
            let before = RASTER.read();
            CIA1.prb().write(0xEF); // PB4 low: trigger
            let after = RASTER.read();
            let y = LIGHTPEN_Y.read();
            let x = LIGHTPEN_X.read();
            CIA1.prb().write(0xFF);
            assert!(IRQ_STATUS.read().contains(Interrupts::LIGHTPEN));
            acknowledge(Interrupts::LIGHTPEN);
            assert!(before <= y && y <= after, "light pen y {}, beam {} before and {} after the trigger", y, before, after);
            log!("light pen at line {}: x/2 = {}, y = {}\n", line, x, y);
            wait_frames(1); // one trigger per frame
        }
        CIA1.ddrb().write(0x00);
    });
}

fn collisions() {
    clear_screen();
    // A solid sprite at $0340, one solid character (reverse space) at row 10, column 10.
    for i in 0..64u16 {
        // SAFETY: cassette buffer, free.
        unsafe { core::ptr::write_volatile((0x0340 + i) as *mut u8, 0xFF) };
    }
    // SAFETY: start-up screen.
    unsafe { core::ptr::write_volatile(SCREEN.add(10 * 40 + 10), 160) };
    for s in Sprite::ALL {
        // SAFETY: sprite pointers of the start-up screen.
        unsafe { core::ptr::write_volatile((0x07F8 + s as u16) as *mut u8, SPRITE_BLOCK) };
    }
    set_sprite_pos(Sprite::S0, 200, 180); // S0 and S1 overlap, on empty screen
    set_sprite_pos(Sprite::S1, 210, 185);
    set_sprite_pos(Sprite::S2, 24 + 10 * 8, 50 + 10 * 8); // on the solid character
    // Only reading clears the collision registers (earlier tests had sprites on).
    let _ = (SPRITE_SPRITE_COLLISION.read(), SPRITE_BACKGROUND_COLLISION.read());
    SPRITE_ENABLE.write(Sprites::S0 | Sprites::S1 | Sprites::S2);
    acknowledge(Interrupts::all());
    wait_frames(2);
    wait_line(260);
    let ss = SPRITE_SPRITE_COLLISION.read();
    let sb = SPRITE_BACKGROUND_COLLISION.read();
    let irq = IRQ_STATUS.read();
    assert_eq!(ss, Sprites::S0 | Sprites::S1);
    assert_eq!(sb, Sprites::S2);
    assert!(irq.contains(Interrupts::SPRITE_SPRITE | Interrupts::SPRITE_BACKGROUND));
    // Reading cleared them (no sprite drawn since: below line 260).
    assert_eq!(SPRITE_SPRITE_COLLISION.read(), Sprites::empty());
    assert_eq!(SPRITE_BACKGROUND_COLLISION.read(), Sprites::empty());
    SPRITE_ENABLE.write(Sprites::empty());
    acknowledge(Interrupts::all());
    clear_screen();
}

fn banks() {
    assert_eq!(bank(), Bank::B0);
    for b in [Bank::B1, Bank::B2, Bank::B3, Bank::B0] {
        set_bank(b);
        assert_eq!(bank(), b);
        // CIA 2 port A bits 0-1 hold the inverted bank number.
        assert_eq!(CIA2.pra().read() & 3, 3 - b as u8);
    }
    assert_eq!([Bank::B0.base(), Bank::B1.base(), Bank::B2.base(), Bank::B3.base()], [0x0000, 0x4000, 0x8000, 0xC000]);
}

use c64_sys::cia::CIA2;

c64_test::tests!(
    colors_read_back,
    sprite_numbers,
    sprite_positions,
    sprite_bit_registers,
    control_registers,
    memory_pointers,
    raster,
    raster_compare_latch,
    irq_enable_reads_back,
    lightpen,
    collisions,
    banks,
    sprites_on_and_off,
    frames,
);

fn sprites_on_and_off() {
    SPRITE_ENABLE.write(Sprites::empty());
    show_sprite(Sprite::S0);
    show_sprite(Sprite::S7);
    assert_eq!(SPRITE_ENABLE.read().bits(), 0x81);
    show_sprite(Sprite::S7); // again: stays on
    hide_sprite(Sprite::S0);
    assert_eq!(SPRITE_ENABLE.read().bits(), 0x80);
    hide_sprite(Sprite::S7);
    assert!(SPRITE_ENABLE.read().is_empty());
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        set_sprite_color(s, Color::ALL[i + 3]);
    }
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        assert_eq!(SPRITE_COLOR.get(s).read(), Color::ALL[i + 3]);
    }
}

/// wait_frames: 10 frames are 10 times 63 * 312 cycles, and it returns at line 251.
fn frames() {
    use c64_sys::cia::{CIA2, ControlA, ControlB};
    use c64_sys::vic;
    c64_mem::without_irqs(|| {
        vic::wait_frames(1);
        let line = raster_line(); // reading it takes about a line, too
        assert!((251..=256).contains(&line), "{}", line);
        CIA2.set_timer_a(62); // one raster line
        CIA2.set_timer_b(0xFFFF);
        CIA2.control_a().write(ControlA::empty());
        CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
        CIA2.control_a().write(ControlA::LOAD | ControlA::START);
        vic::wait_frames(10);
        CIA2.control_a().write(ControlA::empty());
        let lines = 0xFFFF - CIA2.timer_b();
        assert!((3114..=3126).contains(&lines), "{}", lines);
        vic::wait_frames(0);
    });
}
