//! A demo: parts that follow one another on the beat of the music, while the next one loads.
//!
//! A demo of the C64 scene is a show of effects, one after the other: a logo, a picture, a scroller,
//! a cube, the end. Each effect is a **part**, and the art is in the joins: the next part loads from
//! disk while the one before it still plays, the music never stops, and the picture changes exactly
//! when the drums come in. This module does that bookkeeping, so that you can think about the effects.
//!
//! # A part
//!
//! A [`Part`] goes through five steps. They are those of Spindle, the demo system by lft, one of the
//! best known on the C64:
//!
//! 1. [`prepare`](Part::prepare) loads and makes what the part needs: files, unpacked pictures,
//!    tables. Meanwhile the part before it still shows, so don't touch the VIC's registers yet.
//! 2. [`start`](Part::start) switches the picture over: the VIC's registers, the colours, the raster
//!    table. Interrupts are blocked meanwhile, so that nothing of the old part comes in between: keep it
//!    short.
//! 3. [`run`](Part::run) is called again and again while the part shows. Most parts do everything in
//!    their interrupts and don't need it; a part that draws in the main program, as `fx::Lines` does,
//!    draws here.
//! 4. [`fade`](Part::fade), when the part's time is up, is called again and again until it says that it
//!    has gone: colours that get darker, a picture that slides away.
//! 5. [`stop`](Part::stop) gives back what the part took: an NMI, a timer.
//!
//! Every step has a default that does nothing, except `start`.
//!
//! # When a part ends: [`Until`]
//!
//! While you write a part, [`Until::Space`] lets you look at it as long as you like. In the finished
//! demo, [`Until::Music`] changes it on the beat. A part that knows its own end (an animation that
//! has run through) returns `true` from `run`.
//!
//! # A whole demo
//!
//! ```ignore
//! # struct Show;
//! # impl demo::Part for Show {
//! #     fn start(&mut self) {}
//! # }
//! # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
//! # static MUSIC: SidTune = SidTune::from_prg(&FILE);
//! # let (mut logo, mut picture, mut cube) = (Show, Show, Show);
//! let mut loader = Loader::install().unwrap();
//! MUSIC.play();
//! demo::run(
//!     &mut [
//!         demo::Step::new(&mut logo, Until::Music(400)),     // 8 seconds of a 50 Hz tune
//!         demo::Step::new(&mut picture, Until::Music(1200)), // loads "pic" while the logo shows
//!         demo::Step::new(&mut cube, Until::Done),           // for ever
//!     ],
//!     Some(&mut loader),
//! );
//! ```
//!
//! # Loading while the show goes on
//!
//! The next part's `prepare` runs right after the part before it has started, while it shows: the
//! loader (`c64::loader`) works in the main program while the raster interrupts go on. Only for a
//! part that draws in `run` ([`Part::runs`]) it waits until that part has faded, because a picture
//! that stands still while the disk turns looks broken.
//!
//! # Music
//!
//! A [`SidTune`](crate::sound::SidTune) plays from CIA 1's timer, by itself: it goes on from part to
//! part and while the drive loads. [`Until::Music`] waits for its clock,
//! [`sound::music_time`](crate::sound::music_time), which counts the times the tune has played a
//! moment. That keeps the demo on the beat even when loading takes longer than planned: a part that
//! comes late gets less time, and the next one begins on its beat again.
//!
//! # Time in a part
//!
//! [`irq::frames`] counts the frames while a raster table runs, whatever the main
//! program does: for animations that keep their speed.
//!
//! The example `little_demo` is a whole demo of three parts: colour bars while a picture
//! loads, the picture, which fades to black, and the end, all on the beat of a tune.

use c64_irq::{self as irq, Raster};
use c64_loader::Loader;
use c64_sys::cia::CIA1;
use c64_sys::vic::{self, Color, Control1};

/// One part of a demo: an effect with its way in and out. See the [module](self) for the order of the
/// steps.
///
/// ```ignore
/// /// Stripes in the border, faded out at the end.
/// struct Stripes {
///     light: Color,
/// }
/// impl demo::Part for Stripes {
///     fn start(&mut self) {
///         vic::BORDER.write(self.light);
///     }
///     fn fade(&mut self) -> bool {
///         vic::wait_frames(4);
///         self.light = demo::darker(self.light);
///         vic::BORDER.write(self.light);
///         self.light == Color::Black
///     }
/// }
/// ```
pub trait Part {
    /// Loads and makes what the part needs, while the part before it still shows: files with the
    /// `loader` (if [`run`] got one; `None` otherwise), pictures to unpack, tables. Don't touch the
    /// VIC's registers: they belong to the part on the screen. Nor memory that part uses.
    ///
    /// The first part's `prepare` runs before anything shows. While a `prepare` runs, the part on
    /// the screen goes on only in its interrupts: its [`run`](Part::run) isn't called, and its end
    /// isn't looked at until `prepare` returns. The default does nothing.
    ///
    /// ```ignore
    /// # struct Picture {
    /// #     length: usize,
    /// # }
    /// # impl demo::Part for Picture {
    /// #     fn start(&mut self) {}
    /// fn prepare(&mut self, loader: Option<&mut Loader>) {
    ///     let room = mem::claim(10_000).into_slice(0);
    ///     self.length = loader.unwrap().load("pic", room).unwrap();
    /// }
    /// # }
    /// ```
    fn prepare(&mut self, loader: Option<&mut Loader>) {
        let _ = loader;
    }

    /// Switches the picture to this part: VIC registers, colours, raster table
    /// ([`irq::set_rasters`]). It runs with interrupts blocked, so that the
    /// old part's interrupts stop where the new one's begin: keep it short. The part before may have left
    /// anything in the VIC's registers: set all that matter.
    ///
    /// ```ignore
    /// # struct Bars;
    /// # extern "C" fn white() {}
    /// # static BARS: [Raster; 1] = [Raster::new(100, white)];
    /// # impl demo::Part for Bars {
    /// fn start(&mut self) {
    ///     vic::BORDER.write(Color::Black);
    ///     irq::set_rasters(&BARS);
    /// }
    /// # }
    /// ```
    fn start(&mut self);

    /// True if the part does its work in [`run`](Part::run), in the main program: then the next part
    /// loads only after this one has faded, not while it shows, and `run` goes on being called during
    /// the fade. The default is `false`.
    ///
    /// ```ignore
    /// # struct Cube;
    /// # impl demo::Part for Cube {
    /// #     fn start(&mut self) {}
    /// fn runs(&self) -> bool {
    ///     true // draws a cube in run
    /// }
    /// # }
    /// ```
    fn runs(&self) -> bool {
        false
    }

    /// Called again and again while the part shows, as fast as the main program goes: wait for the
    /// next picture in it if it should go at a steady speed. True: the part is over, whatever its
    /// [`Until`] says.
    ///
    /// During the fade it is called only if [`runs`](Part::runs) says `true`, and what it returns
    /// then doesn't count. The default does nothing and returns `false`.
    ///
    /// ```ignore
    /// # struct Cube {
    /// #     angle: u8,
    /// # }
    /// # impl Cube {
    /// #     fn draw(&self) {}
    /// # }
    /// # impl demo::Part for Cube {
    /// #     fn start(&mut self) {}
    /// fn run(&mut self) -> bool {
    ///     self.angle = self.angle.wrapping_add(1);
    ///     self.draw();
    ///     self.angle == 0 // over after 256 pictures
    /// }
    /// # }
    /// ```
    fn run(&mut self) -> bool {
        false
    }

    /// Called again and again when the part's time is up, until it returns true: the part has gone.
    /// Usually it sets something that its interrupts look at, and tells when they are done. The
    /// default returns `true` at once: no fade.
    ///
    /// ```ignore
    /// # struct Logo;
    /// zero_page! {
    ///     static FADING: u8 = 0; // 1: the interrupt makes the colours darker, 2: they are black
    /// }
    /// # impl demo::Part for Logo {
    /// #     fn start(&mut self) {}
    /// fn fade(&mut self) -> bool {
    ///     if FADING.get() == 0 {
    ///         FADING.set(1);
    ///     }
    ///     FADING.get() == 2
    /// }
    /// # }
    /// ```
    fn fade(&mut self) -> bool {
        true
    }

    /// The end of the part, after its fade and before the next part starts: gives back an NMI or a
    /// timer that it took. Its raster table goes on until the next part's [`start`](Part::start).
    /// The default does nothing.
    ///
    /// ```ignore
    /// # struct Logo;
    /// # impl demo::Part for Logo {
    /// #     fn start(&mut self) {}
    /// fn stop(&mut self) {
    ///     irq::set_nmi_handler(None);
    /// }
    /// # }
    /// ```
    fn stop(&mut self) {}
}

/// When a part ends.
///
/// ```ignore
/// # struct Show;
/// # impl demo::Part for Show {
/// #     fn start(&mut self) {}
/// # }
/// # let mut logo = Show;
/// let step = demo::Step::new(&mut logo, Until::Space); // while you work on it
/// let step = demo::Step::new(&mut logo, Until::Music(400)); // in the finished demo
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Until {
    /// When somebody presses space (or fire on joystick 1: it is the same wire). A key that was
    /// already down when the part started counts only after it was let go.
    ///
    /// It reads the keyboard's wires itself, through CIA 1, each time it looks: not the KERNAL's
    /// buffer, so it works with the KERNAL switched off, and a press doesn't wait there for later.
    Space,
    /// After so many frames from the part's start, as [`irq::frames`] counts
    /// them: 50 a second on PAL, 60 on NTSC. Only while a raster table runs: without one the count
    /// stands still, and the part waits for ever. The time of loading the next part counts too.
    ///
    /// ```ignore
    /// # struct Show;
    /// # impl demo::Part for Show {
    /// #     fn start(&mut self) {}
    /// # }
    /// # let mut logo = Show;
    /// let step = demo::Step::new(&mut logo, Until::Frames(150)); // 3 seconds on PAL
    /// ```
    Frames(u16),
    /// When the music's clock, [`sound::music_time`](crate::sound::music_time), has reached this
    /// moment. Most tunes have 50 moments a second, on PAL and NTSC alike.
    ///
    /// The moment counts from the tune's [`play`](crate::sound::SidTune::play), not from the part's
    /// start: a demo's script gives each part the moment of its end, as the beat of the music says.
    /// A part that starts after its moment ends at once. If no tune plays, the clock stands still,
    /// and the part waits for ever.
    ///
    /// ```ignore
    /// # struct Show;
    /// # impl demo::Part for Show {
    /// #     fn start(&mut self) {}
    /// # }
    /// # let (mut logo, mut picture) = (Show, Show);
    /// let script = [
    ///     demo::Step::new(&mut logo, Until::Music(400)),     // to 8 seconds of a 50 Hz tune
    ///     demo::Step::new(&mut picture, Until::Music(1200)), // to 24 seconds
    /// ];
    /// ```
    Music(u16),
    /// When the part's [`run`](Part::run) returns true. For a part without `run`: never. The last part
    /// of a demo that shows for ever.
    ///
    /// ```ignore
    /// # struct Show;
    /// # impl demo::Part for Show {
    /// #     fn start(&mut self) {}
    /// # }
    /// # let mut end = Show;
    /// let step = demo::Step::new(&mut end, Until::Done);
    /// ```
    Done,
}

/// A part and when it ends: one entry of the demo's script for [`run`].
///
/// ```ignore
/// # struct Show;
/// # impl demo::Part for Show {
/// #     fn start(&mut self) {}
/// # }
/// # let (mut logo, mut end) = (Show, Show);
/// let mut steps = [demo::Step::new(&mut logo, Until::Space), demo::Step::new(&mut end, Until::Done)];
/// demo::run(&mut steps, None);
/// ```
pub struct Step<'a> {
    part: &'a mut dyn Part,
    until: Until,
}

impl<'a> Step<'a> {
    /// The entry for `part`, which shows until `until`. Nothing happens yet: [`run`] plays the list.
    ///
    /// ```ignore
    /// # struct Show;
    /// # impl demo::Part for Show {
    /// #     fn start(&mut self) {}
    /// # }
    /// # let mut logo = Show;
    /// let step = demo::Step::new(&mut logo, Until::Frames(250));
    /// ```
    pub fn new(part: &'a mut dyn Part, until: Until) -> Step<'a> {
        Step { part, until }
    }
}

/// Plays the parts one after the other (see the [module](self) for the order of the steps) and returns
/// after the last one has stopped. `loader` goes to each part's [`prepare`](Part::prepare).
///
/// For each part, in this order: its [`start`](Part::start), with interrupts blocked; the next part's
/// `prepare` (at once, or after the fade for a part that [`runs`](Part::runs)); its [`run`](Part::run)
/// again and again until its [`Until`] has come or `run` says it is over; its [`fade`](Part::fade)
/// until it is done; its [`stop`](Part::stop). The first part's `prepare` comes before all that.
///
/// With [`Until::Done`] for a part without `run`, it never returns: the end of a demo that shows for
/// ever. An empty list returns at once.
///
/// ```ignore
/// # struct Show;
/// # impl demo::Part for Show {
/// #     fn start(&mut self) {}
/// # }
/// # let mut picture = Show;
/// let mut loader = Loader::install().unwrap();
/// demo::run(&mut [demo::Step::new(&mut picture, Until::Space)], Some(&mut loader));
/// ```
pub fn run(steps: &mut [Step], mut loader: Option<&mut Loader>) {
    let n = steps.len();
    if n == 0 {
        return;
    }
    steps[0].part.prepare(loader.as_deref_mut());
    for i in 0..n {
        let part = &mut *steps[i].part;
        c64_irq::critical(|| part.start());
        let began = irq::frames();
        let runs = part.runs();
        if !runs && i + 1 < n {
            steps[i + 1].part.prepare(loader.as_deref_mut());
        }
        let step = &mut steps[i];
        let mut space = Space::new();
        loop {
            let over = match step.until {
                Until::Space => space.pressed(),
                Until::Frames(f) => irq::frames().wrapping_sub(began) >= f,
                Until::Music(m) => crate::sound::music_time() >= m,
                Until::Done => false,
            };
            if over || step.part.run() {
                break;
            }
        }
        while !step.part.fade() {
            if runs {
                step.part.run();
            }
        }
        if runs && i + 1 < n {
            steps[i + 1].part.prepare(loader.as_deref_mut());
        }
        steps[i].part.stop();
    }
}

/// The space key, pressed after the part began: a key that was already down counts only after it was
/// let go.
struct Space {
    was_up: bool,
}

impl Space {
    fn new() -> Space {
        Space { was_up: !space_down() }
    }

    fn pressed(&mut self) -> bool {
        let down = space_down();
        let pressed = down && self.was_up;
        self.was_up |= !down;
        pressed
    }
}

/// Space is the keyboard's row 4 in column 7; joystick 1's fire button is the same wire. Without blocking
/// interrupts, as this is asked again and again: the KERNAL's look at the keyboard, which may come in
/// between, leaves column 7 selected, too.
fn space_down() -> bool {
    CIA1.pra().write(0x7F);
    CIA1.prb().read() & 0x10 == 0
}

/// The colour one step darker, for fading to black: at most 4 steps from any colour, by the brightness
/// that the VIC gives each colour, with a hue near the colour's own where there is one (white goes over
/// the greys, yellow over orange and brown, cyan over the blues). Black stays black.
///
/// The C64 has only 16 colours, so a fade goes in these few steps. Use it in a part's [`fade`](Part::fade).
/// A `const fn`: in a `const`, the compiler works it out.
///
/// ```ignore
/// let mut c = Color::White;
/// while c != Color::Black {
///     vic::BORDER.write(c);
///     vic::wait_frames(5);
///     c = demo::darker(c);
/// }
/// ```
pub const fn darker(color: Color) -> Color {
    use Color::*;
    match color {
        White => LightGray,
        LightGray => Gray,
        Gray => DarkGray,
        Yellow => Orange,
        LightGreen => Green,
        Cyan => LightBlue,
        LightBlue => Blue,
        LightRed => Red,
        Purple => Blue,
        Orange | Red => Brown,
        Green => DarkGray,
        Black | Blue | Brown | DarkGray => Black,
    }
}

/// A part that shows nothing: the screen switched off (no character rows, so all of the time is free for
/// `prepare`), the whole picture in the border's colour. Between two parts that need the same memory, or
/// to load a long time. It runs a raster table of its own, with one entry at line 251, so
/// [`Until::Frames`] counts. The next part switches the screen on again in its [`start`](Part::start).
///
/// Its `start` clears the `DISPLAY_ON` bit of `$D011` (with [`irq::modify_control1`]) and writes the
/// colour to `$D020`. Without the screen the VIC reads no characters, so it doesn't stop the processor
/// for about 40 cycles on every eighth line (the "bad lines").
///
/// ```ignore
/// let mut pause = demo::Blank::new(Color::Black);
/// let step = demo::Step::new(&mut pause, Until::Frames(50));
/// ```
pub struct Blank {
    border: Color,
}

impl Blank {
    /// A blank part whose whole picture has the colour `border`. With the screen switched off, the VIC shows
    /// the border's colour everywhere.
    ///
    /// ```ignore
    /// let mut blank = demo::Blank::new(Color::Black);
    /// ```
    pub const fn new(border: Color) -> Blank {
        Blank { border }
    }
}

extern "C" fn nothing() {}

/// One entry, below the screen: it counts the frames.
static BLANK: [Raster; 1] = [Raster::new(251, nothing)];

impl Part for Blank {
    fn start(&mut self) {
        irq::modify_control1(|c| c - Control1::DISPLAY_ON);
        vic::BORDER.write(self.border);
        irq::set_rasters(&BLANK);
    }
}
