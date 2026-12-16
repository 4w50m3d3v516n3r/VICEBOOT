// The demo of c64-rs's acceptance (SPEC §6): stable raster, a sprite multiplexer, open borders, an FLI picture
// loaded with the IRQ loader, and music, in three parts with c64::demo.
//
// 1. No borders. A bar of 32 colours, one per line and exact to the cycle (copper::bar), runs through the
//    middle; eight balls fly through the lower border from the left edge of the picture to the right one and
//    show again in the upper one (fx::open_borders). Everything here happens in interrupts, so meanwhile the
//    main program loads the next part's picture with the fast loader: about 30 seconds of the disk turning
//    while the show goes on.
// 2. Northern lights: an FLI picture (fx::Fli), colours in every line. Its dots came straight to $E000, where
//    the VIC shows them; only the rest needed room (fx::Fli::without_dots).
// 3. The swarm: 32 balls on 8 sprites (fx::Multiplexer), through the open upper border, above a bar.
//    Space ends the demo.
//
// The music plays all the time, and the parts change on its beat (Until::Music).
//
// Memory: the picture needs $C000 to $FFFF, so the stack begins at $C000; the tune lies at $B800; the
// picture's first 9,474 bytes get memory of their own while they wait.
#![no_std]
#![no_main]

use c64::demo::{self, Part};
use c64::prelude::*;
use c64::vic::{Control1, Control2};

c64::main!(start, stack_top = 0xC000);

// The tune of c64-sound's example `sid_player`, made for $B800 (tools/make_sid.py, --address B800).
static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));

// A ball of 16 dots, in the middle of the sprite's 24 x 21.
static BALL: [[u8; 63]; 1] = [{
    let rows: [u16; 16] = [
        0x07E0, 0x1FF8, 0x3FFC, 0x7FFE, 0x7FFE, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0x7FFE, 0x7FFE, 0x3FFC, 0x1FF8, 0x07E0,
    ];
    let mut s = [0; 63];
    let mut i = 0;
    while i < 16 {
        s[3 * (i + 2)] = (rows[i] >> 12) as u8;
        s[3 * (i + 2) + 1] = (rows[i] >> 4) as u8;
        s[3 * (i + 2) + 2] = (rows[i] << 4) as u8;
        i += 1;
    }
    s
}];

const BALLS: [Color; 8] = [Color::Yellow, Color::Orange, Color::LightRed, Color::White, Color::Cyan, Color::LightGreen, Color::LightBlue, Color::Purple];

/// From the dark blue of the night over the white of the day, and back.
const RAINBOW: [Color; 16] = [
    Color::Blue, Color::LightBlue, Color::Cyan, Color::White, Color::Cyan, Color::LightBlue, Color::Blue, Color::Purple,
    Color::Red, Color::Orange, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Red, Color::Purple,
];

/// `text` from `column` of `row` on the screen at $0400, as screen codes of the set with small letters, in `color`.
fn put(row: u16, column: u16, text: &str, color: Color) {
    let at = 40 * row + column;
    for (i, b) in text.bytes().enumerate() {
        let code = if b.is_ascii_lowercase() { b - 96 } else { b };
        mem::ram_write(0x0400 + at + i as u16, code);
    }
    mem::fill(color_ram::BASE + at, text.len() as u16, color as u8);
}

/// The text screen at $0400 with the characters that have small letters.
fn text_mode() {
    VideoLayout::START.apply();
    vic::CONTROL2.write(Control2::COLS40);
    irq::modify_control1(|_| Control1::DISPLAY_ON | Control1::ROWS25 | Control1::from_bits_truncate(3));
}

// ---- Part 1: no borders ------------------------------------------------------------------------------------

mem::zero_page! {
    static PHASE: u8 = 0;
    static DIM: u8 = 0;
}

/// The bar's 32 colours in this picture: `glide` fills them, copper::bar's routine reads them.
static mut GLOW: [Color; 32] = [Color::Black; 32];
/// How dark GLOW is (255: not filled yet).
static mut SHOWN: u8 = 255;
/// Where the balls of part 1 are: X from 0 to 503 (a PAL line's sprite places), each at its own speed.
static mut XS: [u16; 8] = [0, 63, 126, 189, 252, 315, 378, 441];
const SPEEDS: [u16; 8] = [1, 2, 3, 4, 4, 3, 2, 1];
/// One more than the last X of a PAL C64.
const WIDTH: u16 = 504;

/// Below the bar, once a picture: its colours move on by a line every second picture, the balls on by their speed.
/// Kept short: it must end before the borders' entry at line 241 (24 lines, measured with the border's colour; the first version took 87; above the
/// bar, its 30 lines had made the bar come later: an entry of `copper` that is late starts on a later line).
extern "C" fn glide() {
    PHASE.set(PHASE.get().wrapping_add(1));
    // SAFETY: only this handler writes GLOW, SHOWN and XS; the bar's routine reads GLOW in the next picture.
    unsafe {
        let glow = &mut *(&raw mut GLOW);
        let dim = DIM.get();
        if dim != SHOWN {
            // Darker: all 32 again.
            SHOWN = dim;
            for i in 0..32u8 {
                glow[i as usize] = shade(RAINBOW[((i >> 1).wrapping_add(PHASE.get() >> 1) & 15) as usize], dim);
            }
        } else if PHASE.get() & 1 == 0 {
            // One line on: the colours move up, the next one comes in at the bottom.
            glow.copy_within(1.., 0);
            glow[31] = shade(RAINBOW[((31u8 >> 1).wrapping_add(PHASE.get() >> 1) & 15) as usize], dim);
        }
        let xs = &mut *(&raw mut XS);
        let mut high = 0u8;
        for i in 0..8u8 {
            let mut x = xs[i as usize] + SPEEDS[i as usize];
            if x >= WIDTH {
                x -= WIDTH;
            }
            xs[i as usize] = x;
            vic::SPRITE_X.get(Sprite::ALL[i as usize]).write(x as u8);
            if x > 255 {
                high |= 1 << i;
            }
        }
        vic::SPRITE_X_MSB.write(vic::Sprites::from_bits_retain(high));
    }
}

/// `color`, `dim` steps darker.
fn shade(mut color: Color, dim: u8) -> Color {
    for _ in 0..dim {
        color = demo::darker(color);
    }
    color
}

/// The bar from line 116 to 147; the borders open below the text and 36 lines wide at the sides, where the balls
/// fly.
static NO_BORDERS: [Raster; 3] = [
    // SAFETY: GLOW lives as long as the program; the routine only reads it.
    copper::bar(116, unsafe { &*(&raw const GLOW) }),
    Raster::new(156, glide),
    fx::open_borders(36),
];

struct NoBorders;

impl Part for NoBorders {
    fn prepare(&mut self, _: Option<&mut Loader>) {
        screen::clear();
        put(4, 10, "c64-rs  acceptance demo", Color::White);
        put(7, 8, "stable raster, open borders", Color::LightBlue);
        put(18, 6, "the next picture is loading now", Color::Gray);
        put(19, 7, "with the fast loader, while", Color::Gray);
        put(20, 9, "everything else goes on", Color::Gray);
    }

    fn start(&mut self) {
        vic::BORDER.write(Color::Black);
        vic::BACKGROUND0.write(Color::Black);
        text_mode();
        let ball = Shapes::load(&BALL);
        for (i, s) in Sprite::ALL.into_iter().enumerate() {
            let _ = Actor::new(s, ball, BALLS[i]);
            // Y 0 to 6: from line 257 on, in the lower border, and again at the top. `glide` moves them sideways.
            vic::SPRITE_Y.get(s).write((i as u8 & 3) * 2);
            vic::show_sprite(s);
        }
        DIM.set(0);
        irq::set_rasters(&NO_BORDERS);
    }

    /// The bar four steps darker, one every 6 pictures; then the balls go.
    fn fade(&mut self) -> bool {
        vic::wait_frames(6);
        DIM.set(DIM.get() + 1);
        DIM.get() == 4
    }

    fn stop(&mut self) {
        for s in Sprite::ALL {
            vic::hide_sprite(s);
        }
    }
}

// ---- Part 2: the northern lights ---------------------------------------------------------------------------

extern "C" fn nothing() {}
/// While the picture goes to its place: an entry below it, so that frames count.
static DARK: [Raster; 1] = [Raster::new(251, nothing)];
static FLI: [Raster; 1] = [fx::fli()];

struct Picture {
    /// The FLI Graph file up to its dots: "aurora" on the disk.
    head: &'static mut [u8],
    shown: bool,
}

impl Part for Picture {
    /// While part 1 shows: the dots straight to $E000, where the VIC will show them, the rest into memory of
    /// its own.
    fn prepare(&mut self, loader: Option<&mut Loader>) {
        let loader = loader.unwrap();
        // SAFETY: $E000-$FF3F is RAM that this program uses for nothing else; the KERNAL's ROM there is only read.
        let dots = unsafe { core::slice::from_raw_parts_mut(0xE000 as *mut u8, 8000) };
        let _ = loader.load("aurora dots", dots);
        self.head = mem::claim(9474).into_slice(0);
        let _ = loader.load("aurora", self.head);
    }

    fn start(&mut self) {
        vic::BORDER.write(Color::Black);
        irq::modify_control1(|c| c - Control1::DISPLAY_ON);
        irq::set_rasters(&DARK);
    }

    /// The picture's screens and colours to their places (a third of a second, the screen dark), once.
    fn runs(&self) -> bool {
        true
    }

    fn run(&mut self) -> bool {
        if !self.shown {
            fx::Fli::without_dots(self.head).show();
            irq::set_rasters(&FLI);
            self.shown = true;
        }
        false
    }

    fn fade(&mut self) -> bool {
        irq::set_rasters(&DARK);
        irq::modify_control1(|c| c - Control1::DISPLAY_ON);
        true
    }
}

// ---- Part 3: the swarm -------------------------------------------------------------------------------------

/// The bar below the swarm: a sunset.
static SUNSET: [Color; 32] = [
    Color::Blue, Color::Blue, Color::Purple, Color::Blue, Color::Purple, Color::Purple, Color::Red, Color::Purple,
    Color::Red, Color::Red, Color::LightRed, Color::Red, Color::LightRed, Color::Orange, Color::LightRed, Color::Orange,
    Color::Orange, Color::Yellow, Color::Orange, Color::Yellow, Color::Yellow, Color::White, Color::Yellow, Color::White,
    Color::White, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Yellow, Color::Orange, Color::Black,
];

/// The sprites from line 8 to 184, the bar from 200, the upper and lower border open.
static SWARM: [Raster; 3] = [fx::multiplexer(184), copper::bar(200, &SUNSET), fx::open_borders(0)];

/// A sine of sorts for 0 to 255: -64 to 64, from a parabola.
fn swing(a: u8) -> i16 {
    let x = (a & 127) as i16;
    let p = x * (128 - x) / 64;
    if a & 128 == 0 { p } else { -p }
}

struct Swarm {
    sprites: Option<fx::Multiplexer>,
    t: u8,
}

impl Part for Swarm {
    /// While the picture is dark: the text at $0400, which the VIC doesn't show now.
    fn prepare(&mut self, _: Option<&mut Loader>) {
        mem::fill(0x0400, 1000, b' ');
        put(11, 13, "32 balls on 8", Color::White);
        put(12, 11, "sprites, multiplexed", Color::LightBlue);
        put(15, 11, "space ends the demo", Color::Gray);
    }

    /// The sprites' shapes only now: they go into the VIC's bank of the moment, which was the picture's in
    /// `prepare` (the first version showed bits of the text as balls).
    fn start(&mut self) {
        vic::BORDER.write(Color::Black);
        vic::BACKGROUND0.write(Color::Black);
        text_mode();
        let ball = Shapes::load(&BALL);
        let mut sprites = fx::Multiplexer::new();
        for n in 0..32u8 {
            sprites.set_shape(n, ball, 0);
            sprites.set_color(n, BALLS[n as usize % 8]);
        }
        self.sprites = Some(sprites);
        irq::set_rasters(&SWARM);
    }

    fn runs(&self) -> bool {
        true
    }

    /// Each ball on a loop of its own, through the upper border (Y below 0, above the text) and down to the bar.
    fn run(&mut self) -> bool {
        let t = self.t;
        let sprites = self.sprites.as_mut().unwrap();
        for n in 0..32u8 {
            let a = t.wrapping_add(n * 8);
            let x = 148 + swing(a) * 2 + swing(a.wrapping_mul(3).wrapping_add(n)) / 2;
            // -34 to 110: from line 16, the first one a PAL picture shows, to the multiplexer's end at line 184.
            let y = 38 + swing(a.wrapping_mul(2).wrapping_add(64)) + swing(t.wrapping_add(n * 3)) / 8;
            sprites.move_to(n, x, y);
        }
        sprites.show();
        self.t = t.wrapping_add(1);
        vic::wait_frames(1);
        false
    }
}

fn start() {
    vic::BORDER.write(Color::Black);
    let Ok(mut loader) = Loader::install() else {
        println!("This demo needs a 1541 as drive 8.");
        return;
    };
    MUSIC.play();
    irq::start_stable_timer();
    let mut picture = Picture { head: &mut [], shown: false };
    let mut swarm = Swarm { sprites: None, t: 0 };
    demo::run(
        &mut [
            demo::Step::new(&mut NoBorders, Until::Music(1600)),
            demo::Step::new(&mut picture, Until::Music(2200)),
            demo::Step::new(&mut swarm, Until::Space),
        ],
        Some(&mut loader),
    );
    sound::stop_tune();
}
