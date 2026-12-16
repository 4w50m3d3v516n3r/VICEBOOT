// A little demo in three parts, with c64::demo: colour bars while the sunset loads from the disk, the
// sunset, which fades to black, and the end. The music plays all the time, and the parts change on its
// beat: the bars at its moment 900 (18 seconds), the sunset at 1500.
//
// The bars are raster interrupts with the screen switched off: the border's colour, changed every 12
// lines. While they show, the sunset's `prepare` loads its 40 blocks with the fast loader and puts the
// picture where the VIC will find it, invisible. Its `start` only switches the VIC over. Its `fade` makes
// every colour of the picture one step darker, four times, with `demo::darker`.
//
// Memory is what a demo runs out of first: this program has 43 KB. So the sunset (that of c64-gfx's
// example `sunset`, a Koala file) is on the disk as two files: "sunset dots" with its 8000 bytes of dots,
// loaded straight to $E000 where the VIC shows them (the RAM under the KERNAL: writes go there, and the
// VIC always sees the RAM), and "sunset colors" with its colours, 2001 bytes. The tune lies at $BC00,
// above the program and the colours.
#![no_std]
#![no_main]

use c64::demo::{self, Part};
use c64::prelude::*;
use c64::vic::{Control1, Control2};

c64::main!(start);

// The tune of c64-sound's example `sid_player`, made for $BC00 (tools/make_sid.py, --address BC00).
static MUSIC: SidTune = SidTune::new(include_bytes!("little_demo.sid"));

mem::zero_page! {
    static BAR: u8 = 0;
    static PHASE: u8 = 0;
    static DIM: u8 = 0;
}

/// The bars' colours, from the dark blue of the night over the white of the day back again.
const GRADIENT: [Color; 16] = [
    Color::Blue, Color::Blue, Color::LightBlue, Color::Cyan, Color::White, Color::Cyan, Color::LightBlue, Color::Purple,
    Color::Red, Color::Orange, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Red, Color::Purple,
];

/// The colour of bar `n`, `DIM` steps darker.
fn bar_color(n: u8) -> Color {
    let mut c = GRADIENT[((n + (PHASE.get() >> 2)) & 15) as usize];
    for _ in 0..DIM.get() {
        c = demo::darker(c);
    }
    c
}

/// The first bar: the frame begins, the bars move on a little.
extern "C" fn first_bar() {
    PHASE.set(PHASE.get().wrapping_add(1));
    BAR.set(0);
    vic::BORDER.write(bar_color(0));
}

/// The next bar.
extern "C" fn next_bar() {
    BAR.set(BAR.get() + 1);
    vic::BORDER.write(bar_color(BAR.get()));
}

/// After the last bar: black down to the next picture.
extern "C" fn end_bars() {
    vic::BORDER.write(Color::Black);
}

/// 16 bars of 12 lines from line 56; the first one also counts the frame.
static BARS: [Raster; 17] = {
    let mut t = [Raster::new(56, first_bar); 17];
    let mut i = 1;
    while i < 16 {
        t[i] = Raster::new(56 + 12 * i as u16, next_bar);
        i += 1;
    }
    t[16] = Raster::new(56 + 12 * 16, end_bars);
    t
};

/// Part 1: the bars.
struct Bars;

impl Part for Bars {
    fn start(&mut self) {
        irq::modify_control1(|c| c - Control1::DISPLAY_ON);
        DIM.set(0);
        irq::set_rasters(&BARS);
    }

    /// Four steps darker, one every 8 frames.
    fn fade(&mut self) -> bool {
        vic::wait_frames(8);
        DIM.set(DIM.get() + 1);
        DIM.get() == 4
    }
}

/// Where the sunset shows: the colours at $C000, the dots at $E000 (under the KERNAL: the VIC sees the RAM).
const PLACE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);

/// One raster entry below the picture, so that frames count.
extern "C" fn nothing() {}
static QUIET: [Raster; 1] = [Raster::new(251, nothing)];

/// A byte of a Koala screen holds two colours: both one step darker. Made at compile time.
static DARKER: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let high = demo::darker(Color::from_nibble((i >> 4) as u8)) as u8;
        t[i] = high << 4 | demo::darker(Color::from_nibble(i as u8)) as u8;
        i += 1;
    }
    t
};

/// Part 2: the sunset. It keeps its colours (of the screen, of the colour RAM, the background), to make them
/// darker.
struct Sunset {
    colors: &'static mut [u8],
    steps: u8,
}

impl Sunset {
    /// The colours of the screen to their place, those of the colour RAM and the background to theirs.
    fn show_colors(&self) {
        mem::copy(self.colors.as_ptr() as u16, PLACE.screen(), 1000);
        mem::copy(self.colors[1000..].as_ptr() as u16, color_ram::BASE, 1000);
        vic::BACKGROUND0.write(Color::from_nibble(self.colors[2000]));
    }
}

impl Part for Sunset {
    /// Loads the dots into their place, the colours into memory of their own, and puts the colours in theirs. The
    /// bars have the screen switched off, so the colour RAM can change unseen.
    fn prepare(&mut self, loader: Option<&mut Loader>) {
        let loader = loader.unwrap();
        // SAFETY: $E000-$FF3F is RAM that this program uses for nothing else; the KERNAL's ROM there is only read.
        let dots = unsafe { core::slice::from_raw_parts_mut(PLACE.chars() as *mut u8, 8000) };
        let _ = loader.load("sunset dots", dots);
        self.colors = mem::claim(2001).into_slice(0);
        let _ = loader.load("sunset colors", self.colors);
        self.show_colors();
    }

    fn start(&mut self) {
        vic::BORDER.write(Color::Black);
        PLACE.apply();
        vic::CONTROL2.write(Control2::MULTICOLOR | Control2::COLS40);
        irq::modify_control1(|_| Control1::BITMAP | Control1::DISPLAY_ON | Control1::ROWS25 | Control1::from_bits_truncate(3));
        irq::set_rasters(&QUIET);
    }

    /// Every colour one step darker, then 6 frames: four times, and the picture is black.
    fn fade(&mut self) -> bool {
        for b in &mut self.colors[..1000] {
            *b = DARKER[*b as usize];
        }
        for b in &mut self.colors[1000..] {
            *b = demo::darker(Color::from_nibble(*b)) as u8;
        }
        vic::wait_line(251);
        self.show_colors();
        vic::wait_frames(6);
        self.steps += 1;
        self.steps == 4
    }
}

/// Part 3: the end. Its text goes to the screen at $0400 while the sunset shows: the VIC looks elsewhere.
struct End;

/// `text` from `column` of `row` on the screen at $0400, as screen codes of the set with small letters.
fn put(row: u16, column: u16, text: &str) {
    for (i, b) in text.bytes().enumerate() {
        let code = if b.is_ascii_lowercase() { b - 96 } else { b };
        mem::ram_write(0x0400 + 40 * row + column + i as u16, code);
    }
}

impl Part for End {
    fn prepare(&mut self, _: Option<&mut Loader>) {
        mem::fill(0x0400, 1000, b' ');
        put(10, 13, "A little demo");
        put(12, 8, "Parts, loading and music");
        put(13, 13, "with c64::demo");
    }

    fn start(&mut self) {
        // The picture's colours are still in the colour RAM: the text's rows get their own.
        mem::fill(color_ram::BASE + 400, 160, Color::Cyan as u8);
        vic::BORDER.write(Color::Black);
        vic::BACKGROUND0.write(Color::Black);
        VideoLayout::START.apply();
        vic::CONTROL2.write(Control2::COLS40);
        irq::modify_control1(|_| Control1::DISPLAY_ON | Control1::ROWS25 | Control1::from_bits_truncate(3));
    }
}

fn start() {
    vic::BORDER.write(Color::Black);
    let Ok(mut loader) = Loader::install() else {
        println!("This demo needs a 1541 as drive 8.");
        return;
    };
    MUSIC.play();
    let mut sunset = Sunset { colors: &mut [], steps: 0 };
    demo::run(
        &mut [
            demo::Step::new(&mut Bars, Until::Music(900)),
            demo::Step::new(&mut sunset, Until::Music(1500)),
            demo::Step::new(&mut End, Until::Done),
        ],
        Some(&mut loader),
    );
}
