//! c64-mem: zero-page variables, claimed blocks and the arena, in a program
//! prepared without the KERNAL; NMIs while I/O is switched out.
#![no_std]
#![no_main]

use c64_mem::*;
use c64_sys::cia::{CIA2, CiaInterrupts, ControlA};
use c64_test::{log, wait_frames};

prepare!(Config::Io);

zero_page! {
    /// Set at start-up from the program file.
    static ANSWER: u8 = 42;
    static COUNTER: u16 = 0x00FF;
    static PAIR: [u8; 3] = [1, 2, 3];
}

/// The same type, but in ordinary RAM.
static NOT_ZP: ZeroPage<u8> = ZeroPage::new(7);

fn peek(a: u16) -> u8 {
    // SAFETY: plain reads at addresses the tests choose.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn zero_page_variables() {
    // Start values arrive, writes stick.
    assert_eq!(ANSWER.get(), 42);
    assert_eq!(COUNTER.get(), 0x00FF);
    assert_eq!(PAIR.get(), [1, 2, 3]);
    COUNTER.set(COUNTER.get() + 1);
    assert_eq!(COUNTER.get(), 0x0100);
    // In the linker's region, behind the compiler's registers, disjoint.
    let (a, c, p) = (ANSWER.addr(), COUNTER.addr(), PAIR.addr());
    for x in [a, c, p] {
        assert!((0x22..0x90).contains(&x), "${:02x}", x);
    }
    assert!(a != c && a != c + 1 && !(p..p + 3).contains(&a) && !(p..p + 3).contains(&c));
    // The address is the variable's: seen through plain memory.
    assert_eq!(peek(c as u16) as u16 | (peek(c as u16 + 1) as u16) << 8, 0x0100);
    NOT_ZP.set(NOT_ZP.get() + 1);
    assert_eq!(NOT_ZP.get(), 8);
}

fn claims_are_disjoint() {
    let free = free_low();
    assert_eq!(free, 0xD000 - STACK_RESERVE - program_end());
    let a = claim(100).unwrap();
    let b = claim(50).unwrap();
    assert_eq!(a.region().start, program_end());
    assert_eq!(b.region().start as u32, a.region().end());
    assert_eq!(free_low(), free - 150);
    // Too much, or nothing: refused, and nothing is lost.
    assert_eq!(claim(free_low() + 1), None);
    assert_eq!(claim(0), None);
    assert_eq!(free_low(), free - 150);
    let (sa, sb) = (a.into_slice(0xAA), b.into_slice(0x55));
    assert!(sa.iter().all(|&x| x == 0xAA) && sb.iter().all(|&x| x == 0x55));
    assert_eq!((sa.len(), sb.len()), (100, 50));
    // An address of our own choice: the cassette buffer.
    // SAFETY: unused RAM, no tape in use.
    let t = unsafe { Block::from_region(Region { start: 0x033C, len: 16 }) }.into_slice(9);
    assert_eq!(t.as_ptr() as usize, 0x033C);
    assert_eq!(peek(0x034B), 9);
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Enemy {
    x: u16,
    y: u8,
}

fn arena_under_the_kernal() {
    let block = claim_under_kernal().unwrap();
    assert_eq!(block.region(), RAM_UNDER_KERNAL);
    assert_eq!(claim_under_kernal(), None, "claimed twice");
    let mut arena = Arena::new(block);
    assert_eq!((arena.used(), arena.remaining()), (0, 8186));
    {
        let score = arena.alloc(1000u16).unwrap();
        let enemies = arena.alloc_slice(5, Enemy { x: 300, y: 7 }).unwrap();
        *score += 1;
        enemies[4].y = 9;
        // Really in the RAM under the KERNAL, one after the other.
        assert_eq!(score as *const u16 as usize, 0xE000);
        assert_eq!(enemies.as_ptr() as usize, 0xE002);
        assert_eq!(*score, 1001);
        assert_eq!((enemies[0], enemies[4]), (Enemy { x: 300, y: 7 }, Enemy { x: 300, y: 9 }));
        assert_eq!(arena.used(), 2 + 5 * 3);
    }
    {
        // Aligned for the VIC: a character set at the next multiple of $800.
        // SAFETY: free RAM of the arena's block, behind what it handed out.
        unsafe { core::ptr::write_volatile(0xE900 as *mut u8, 0xEE) };
        let set = arena.alloc_aligned(2048, 2048).unwrap();
        assert_eq!(set.as_ptr() as usize, 0xE800);
        assert!(set.iter().all(|&b| b == 0), "not zeroed");
        assert_eq!(arena.used(), 0x1000);
    }
    // Full: None, the pointer stays.
    assert!(arena.alloc_aligned(0x1000, 0x1000).is_none());
    assert!(arena.alloc_slice(0x7FFF, 0u16).is_none());
    assert!(arena.alloc_slice(8186 - 0x1000, 0u8).is_some());
    assert_eq!(arena.remaining(), 0);
    assert!(arena.alloc(1u8).is_none());
    arena.reset();
    assert_eq!((arena.used(), arena.remaining()), (0, 8186));
    assert_eq!(*arena.alloc(5u8).unwrap(), 5);
}

/// Runs CIA 2's timer A once as an NMI inside `with(AllRam)`: no I/O there.
fn nmi_in_all_ram() {
    CIA2.control_a().write(ControlA::empty());
    let _ = CIA2.interrupts();
    CIA2.set_timer_a(2000);
    CIA2.enable_interrupts(CiaInterrupts::TIMER_A);
    with(Config::AllRam, || {
        // Start it with I/O in for a moment, then wait without I/O.
        with(Config::Io, || CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT));
        for i in 0..200u8 {
            core::hint::black_box(peek(i as u16 + 0x0400));
        }
    });
    assert!(!CIA2.control_a().read().contains(ControlA::START), "timer still running: wait longer");
}

fn nmi_without_io_is_acknowledged() {
    // The handler switches I/O in, so CIA 2's flag is gone. If it read the
    // RAM under CIA 2 instead, the flag would still be set here.
    for _ in 0..2 {
        nmi_in_all_ram();
        assert_eq!(CIA2.interrupts(), CiaInterrupts::empty(), "NMI not acknowledged with I/O out");
    }
    CIA2.disable_interrupts(CiaInterrupts::all());
    assert_eq!(current(), Config::Io);
    // Control: masked, so no handler runs and the flag stays.
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
    wait_frames(1);
    assert!(CIA2.interrupts().contains(CiaInterrupts::TIMER_A));
}

fn with_keeps_own_vectors() {
    // A program without the KERNAL has its own vectors: with() leaves them.
    // SAFETY: the vectors are RAM now; interrupts are off (IRQ) or don't
    // come (NMI: CIA 2 masked), and both point to the same handler code.
    let (p, old) = (0xFFFE as *mut u8, peek(0xFFFE));
    unsafe { core::ptr::write_volatile(p, old.wrapping_add(1)) };
    with(Config::AllRam, || ());
    let after = peek(0xFFFE);
    unsafe { core::ptr::write_volatile(p, old) };
    assert_eq!(after, old.wrapping_add(1), "with() overwrote the program's IRQ vector");
    log!("irq vector kept\n");
}

c64_test::tests!(
    zero_page_variables,
    claims_are_disjoint,
    arena_under_the_kernal,
    nmi_without_io_is_acknowledged,
    with_keeps_own_vectors,
);
