//! c64::copper on PAL and both NTSC machines (the pictures in tests/examples show the rest): every
//! entry sets its registers, and entries can change while the list runs.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::{Control1, Control2, Mode};
use c64_test::wait_frames;

const OTHER: VideoLayout = VideoLayout::text(0x0400, 0x1000);
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);

/// CIA 2's port A: the VIC's bank, and in bits 2 to 5 the serial bus and the RS-232 line, which no entry
/// may change.
const PORT: *mut u8 = 0xDD00 as *mut u8;

/// What the registers are below the list, after they were set to something else above it.
fn after(entry: Raster) -> [u8; 10] {
    static ONE: Copper<1> = Copper::new([copper::nothing(100)]);
    ONE.set(0, entry);
    ONE.start();
    for _ in 0..2 {
        vic::wait_line(260); // not 251: scroll_y would move it
        for r in [vic::BORDER, vic::BACKGROUND0, vic::BACKGROUND1, vic::BACKGROUND2, vic::BACKGROUND3] {
            r.write(Color::Gray);
        }
        VideoLayout::START.apply();
        irq::set_mode(Mode::Text);
        vic::set_scroll_x(0);
        irq::modify_control1(|c| (c & !Control1::from_bits_retain(7)) | Control1::from_bits_retain(3));
    }
    vic::wait_line(200);
    // SAFETY: $D018 is the VIC's.
    let r = [
        vic::BORDER.read() as u8,
        vic::BACKGROUND0.read() as u8,
        vic::BACKGROUND1.read() as u8,
        vic::BACKGROUND2.read() as u8,
        vic::BACKGROUND3.read() as u8,
        vic::CONTROL1.read().bits() & 0x7F,
        vic::CONTROL2.read().bits() & 0x1F,
        unsafe { (0xD018 as *const u8).read_volatile() } & 0xFE,
        vic::bank() as u8,
        // SAFETY: only reads the port.
        unsafe { PORT.read_volatile() } & 0x3C,
    ];
    ONE.stop();
    r
}

fn registers() {
    const G: u8 = Color::Gray as u8;
    const RED: u8 = Color::Red as u8;
    // SAFETY: only the clock line of the serial bus, while nobody uses the bus.
    unsafe { PORT.write_volatile(PORT.read_volatile() & 3 | 0x14) };
    let same = after(copper::nothing(100));
    assert_eq!(same, [G, G, G, G, G, 0x1B, 0x08, 0x16, vic::Bank::B0 as u8, 0x14]);
    let with = |changes: &[(usize, u8)]| {
        let mut r = same;
        for &(i, v) in changes {
            r[i] = v;
        }
        r
    };
    assert_eq!(after(copper::border(100, Color::Red)), with(&[(0, RED)]));
    assert_eq!(after(copper::background(100, Color::Red)), with(&[(1, RED)]));
    assert_eq!(after(copper::background1(100, Color::Red)), with(&[(2, RED)]));
    assert_eq!(after(copper::background2(100, Color::Red)), with(&[(3, RED)]));
    assert_eq!(after(copper::background3(100, Color::Red)), with(&[(4, RED)]));
    assert_eq!(after(copper::border_and_background(100, Color::Red, Color::Cyan)), with(&[(0, RED), (1, Color::Cyan as u8)]));
    assert_eq!(after(copper::scroll_x(100, 5)), with(&[(6, 0x0D)]));
    assert_eq!(after(copper::scroll_y(100, 6)), with(&[(5, 0x1E)]));
    assert_eq!(after(copper::memory(100, OTHER)), with(&[(7, 0x14)]));
    assert_eq!(after(copper::memory_and_scroll_y(100, OTHER, 2)), with(&[(7, 0x14), (5, 0x1A)]));
    assert_eq!(after(copper::mode(100, Mode::MulticolorBitmap, PICTURE)), with(&[(5, 0x3B), (6, 0x18), (7, 0x08), (8, vic::Bank::B3 as u8)]));
    assert_eq!(after(copper::mode(100, Mode::ExtendedColorText, OTHER)), with(&[(5, 0x5B), (7, 0x14)]));
    // Lists: the old values are back.
    static COLORS: [Color; 7] = [Color::Red; 7];
    static DOTS: [u8; 7] = [4; 7];
    assert_eq!(after(copper::bar(100, &COLORS)), same);
    assert_eq!(after(copper::background_bar(100, &COLORS)), same);
    assert_eq!(after(copper::wave(100, &DOTS)), same);
    // An entry below line 255.
    static LOW: Copper<1> = Copper::new([copper::border(257, Color::Red)]);
    LOW.start();
    vic::wait_line(200);
    vic::BORDER.write(Color::Gray);
    vic::wait_line(245); // from 250 on the processor waits for the entry
    let before = vic::BORDER.read();
    vic::wait_line(20);
    assert_eq!((before as u8, vic::BORDER.read() as u8), (G, RED));
    LOW.stop();
    // SAFETY: as above, back again.
    unsafe { PORT.write_volatile(PORT.read_volatile() & 3 | 0x04) };
}

zero_page! {
    static FIRST: u8 = 0;
    static LAST: u8 = 0;
}
extern "C" fn first() {
    FIRST.set(FIRST.get().wrapping_add(1));
}
extern "C" fn last() {
    LAST.set(LAST.get().wrapping_add(1));
}

extern "C" fn note() {
    LAST.set(vic::raster_line() as u8);
}

/// The VIC already waits for an entry, and then it gets another line: it comes there, and in the same
/// picture.
fn change_the_next_one() {
    static LIST: Copper<2> = Copper::new([Raster::new(20, first), Raster::new(200, note)]);
    LIST.start();
    wait_frames(2);
    for (line, look) in [(150, 170), (220, 240), (130, 150), (200, 220)] {
        vic::wait_line(100);
        LIST.set(1, Raster::new(line, note));
        LAST.set(0);
        if line > 150 {
            // Not at the old line? 25 lines of room: the KERNAL's interrupt can hold us up.
            vic::wait_line(line - 25);
            assert_eq!(LAST.get(), 0, "too early for line {}", line);
        }
        vic::wait_line(look);
        let l = LAST.get() as u16;
        assert!((line..line + 10).contains(&l), "line {} came in {}", line, l);
    }
    LIST.stop();
}

/// `place + by`, and from `end` on again from 0.
fn step(place: u16, by: u16, end: u16) -> u16 {
    let next = place + by;
    if next >= end { next - end } else { next }
}

/// Entries jump around at any moment. Functions in the same list are still called once in every
/// picture.
fn change_while_it_runs() {
    static COLORS: [Color; 9] = [Color::Green; 9];
    static LIST: Copper<5> = Copper::new([
        Raster::new(20, first),
        copper::bar(60, &COLORS),
        copper::border(120, Color::Red),
        copper::background(180, Color::Blue),
        Raster::new(240, last),
    ]);
    LIST.start();
    wait_frames(2);
    vic::wait_line(251);
    let (mut f, mut l) = (FIRST.get(), LAST.get());
    let (mut a, mut b, mut c) = (0u16, 0, 0);
    for n in 0..100u16 {
        // Three changes in a picture, at other lines each time. Without `%`: the 6502 can't divide, and
        // three divisions here made the loop miss whole pictures.
        a = step(a, 7, 55);
        b = step(b, 5, 50);
        c = step(c, 3, 50);
        let bar = copper::bar(40 + a, &COLORS);
        let border = copper::border(112 + b, Color::Cyan);
        let background = if n & 3 == 0 { copper::nothing(180) } else { copper::background(172 + c, Color::Black) };
        let begin = vic::raster_line();
        assert!(begin < 45 || begin >= 251, "the test itself is too slow: line {} before the changes", begin);
        vic::wait_line(45 + n);
        LIST.set(1, bar);
        LIST.set(2, border);
        LIST.set(3, background);
        let done = vic::raster_line();
        assert!((45 + n..251).contains(&done), "the test itself is too slow: line {}", done);
        vic::wait_line(251);
        let calls = (FIRST.get().wrapping_sub(f), LAST.get().wrapping_sub(l));
        assert_eq!(calls, (1, 1), "calls in picture {}", n);
        (f, l) = (FIRST.get(), LAST.get());
    }
    LIST.stop();
    wait_frames(2);
    let was = FIRST.get();
    wait_frames(3);
    assert!(FIRST.get() == was, "stop doesn't stop it");
    assert_eq!(vic::CONTROL2.read() & Control2::COLS40, Control2::COLS40);
}

c64_test::tests!(registers, change_the_next_one, change_while_it_runs);
