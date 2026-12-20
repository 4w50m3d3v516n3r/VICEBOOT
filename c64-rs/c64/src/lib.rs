//! **Start here.** Write programs for the Commodore 64 in Rust.
//!
//! This is a whole program. It clears the screen, makes it black and says
//! hello:
//!
//! ```ignore
#![doc = include_str!("../examples/hello.rs")]
//! ```
//!
//! # What the lines mean
//!
//! - `#![no_std]`: the C64 has no operating system that Rust's standard library
//!   knows. You still have all of Rust's language, and `core`: numbers, slices,
//!   iterators, `Option`, formatting.
//! - `#![no_main]` and [`main!`]: the C64 starts your program, not Rust's usual
//!   start-up code. `c64::main!(start)` names the function to begin with.
//! - `use c64::prelude::*;` brings in what most programs need: see [`prelude`].
//!
//! When the function returns, the program ends and BASIC says `READY.` again.
//! If something goes wrong (an array index too high, a calculation that doesn't
//! fit its number), the program stops and the screen shows what and where, see
//! [`main!`].
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | print text | [`println!`], [`screen`] |
//! | change colours, show sprites, scroll | [`vic`] |
//! | make sounds | [`sid`] |
//! | know which key was pressed | [`keyboard`] |
//! | move something with the joystick | [`joystick`] |
//! | let somebody type a name | [`screen::read_line`] |
//! | save and load files | [`file`](mod@file), [`disk`] |
//! | show a disk's directory, use several drives | [`drive`] |
//! | keep customers, a stock, a collection: searched, sorted, safe | [`data`] |
//! | calculate with decimals, draw circles and waves | [`Float`] |
//! | measure time | [`clock`] |
//! | wait, so that things don't happen too fast | [`vic::wait_frames`] |
//! | get more memory, put a picture or a character set somewhere | [`mem`] |
//! | use an REU or a GeoRAM: much more memory, switched in when needed | [`expansion`] |
//! | draw characters of your own | [`shape`] |
//! | load quickly while music plays and the screen moves (demos, games) | [`loader`] |
//! | sprites in the border, and the other tricks of demos | [`fx`] |
//! | a demo: parts one after another, on the beat of the music, the next one loading meanwhile | [`demo`] |
//! | pack data, so that it needs less memory and disk | [`crunch`] |
//! | pack a picture of few colours in a simple way | [`rle`] |
//! | do something at an exact line of the screen, or many times per second | [`irq`] |
//! | call the C64's built-in routines | [`kernal`] |
//! | stop the program and look inside it | [`breakpoint`] |
//! | reach every last register | [`sys`] |
//!
//! Every crate has complete example programs in its `examples` folder. The
//! documentation's website shows each with its picture, and has the guide: the
//! machine, graphics, sound, interrupts, memory, disks and finding mistakes
//! (`docs/sdk/en/` in the repository).
//!
//! # Five things to know about the C64
//!
//! - **Addresses.** The C64 has 64 KB of memory: 65,536 places for one byte each,
//!   numbered 0 to 65,535. The numbers are usually written in hexadecimal, with a
//!   `$` in books about the C64 and with `0x` in Rust: `$D020` is `0xD020`.
//! - **Registers.** Some addresses aren't memory but switches of a chip. Writing
//!   a colour number to `$D020` changes the border's colour at once. In this SDK
//!   that is `vic::BORDER.write(Color::Red)`.
//! - **Three chips** do the special work: the VIC-II draws the picture, the SID
//!   makes the sound, and two CIAs have the keyboard, joysticks and timers.
//! - **Frames.** The VIC draws the picture 50 times per second (PAL, Europe) or
//!   60 times (NTSC, America), line by line from top to bottom. Changes between
//!   two pictures don't flicker: that's what [`vic::wait_frames`] is for.
//! - **It's slow, and that's the fun.** About one million clock cycles per second;
//!   the simplest instruction takes two. Numbers of 8 bits (`u8`) are fast, `u16`
//!   takes about twice as long, `u32` four times. There is no hardware for
//!   multiplying, dividing or decimals.

#![no_std]

pub mod demo;
pub mod joystick;
pub mod screen;

#[doc(inline)]
pub use c64_crunch as crunch;
#[doc(inline)]
pub use c64_data as data;
#[doc(inline)]
pub use c64_expansion as expansion;
#[doc(inline)]
pub use c64_fx as fx;
#[doc(inline)]
pub use c64_loader as loader;
#[doc(inline)]
pub use c64_gfx as gfx;
#[doc(inline)]
pub use c64_sound as sound;
#[doc(inline)]
pub use c64_iec as drive;
#[doc(inline)]
pub use c64_irq as irq;
#[doc(inline)]
pub use c64_kernal as kernal;
#[doc(inline)]
pub use c64_kernal::{Float, clock, disk, file, keyboard};
#[doc(inline)]
pub use c64_mem as mem;
#[doc(inline)]
pub use c64_sys as sys;
#[doc(inline)]
pub use c64_ui as ui;
#[doc(inline)]
pub use c64_sys::{cia, color_ram, sid, vic};
#[doc(inline)]
pub use c64lib_common::{rle, shape};
#[doc(inline)]
pub use c64lib_copper64::copper;
#[doc(inline)]
pub use c64lib_text::tiles;

/// What most programs need, with one line: `use c64::prelude::*;`
///
/// - the modules [`vic`] (picture), [`sid`] (the sound chip), [`cia`] (timers, joystick lines),
///   [`color_ram`], [`screen`], [`keyboard`], [`joystick`], [`file`](mod@file), [`disk`],
///   [`drive`] (directories and more from disk drives), [`data`] (databases), [`loader`] (fast loading while interrupts run), [`crunch`] (packed data), [`fx`] (demo effects), [`demo`] (parts of a demo, with [`Until`](demo::Until)), [`clock`], [`mem`], [`irq`], [`shape`] (draw characters as text), [`rle`] (packed
///   pictures), [`tiles`] (scrolling maps), [`copper`] (colours at chosen lines), [`gfx`] (pictures, drawing, sprites and characters),
///   [`sound`] (tunes and sound effects that play by themselves), [`ui`] (windows, menus and forms for business
///   programs), and [`kernal`] with its [`raw`](crate::kernal::raw) routines;
/// - the types you use all the time: [`Color`](vic::Color),
///   [`Sprite`](vic::Sprite), [`Voice`](sid::Voice),
///   [`VideoLayout`](mem::VideoLayout), [`Raster`](irq::Raster), [`Key`](keyboard::Key),
///   [`File`](file::File), [`Float`], and [`Tile`](tiles::Tile), [`Tiles`](tiles::Tiles),
///   [`Map`](tiles::Map), [`View`](tiles::View), [`Copper`](copper::Copper),
///   [`Loader`](loader::Loader), [`Packed`](crunch::Packed), [`Picture`](gfx::Picture), [`Canvas`](gfx::Canvas) with its [`Pen`](gfx::Pen), [`Actor`](gfx::Actor) with its
///   [`Shapes`](gfx::Shapes), [`Characters`](gfx::Characters), [`Effect`](sound::Effect),
///   [`Database`](data::Database) with [`Text`](data::Text), [`Date`](data::Date), [`Money`](data::Money) and [`Id`](data::Id) for its fields,
///   [`Note`](sound::Note), [`Instrument`](sound::Instrument) with its [`Wave`](sound::Wave), [`Tune`](sound::Tune) and [`Part`](sound::Part), [`SidTune`](sound::SidTune);
/// - the clock speeds [`PAL_HZ`](crate::sys::cpu::PAL_HZ) and
///   [`NTSC_HZ`](crate::sys::cpu::NTSC_HZ), for timers and tones;
/// - the macros [`print!`], [`println!`], [`notes!`](sound::notes) and [`zero_page!`](mem::zero_page), and the
///   function [`breakpoint`].
///
/// Everything else is one module name away: `vic::set_sprite_x`, `fx::Fli`. A name of your own that is the same as
/// one of these wins; the prelude's is then still there with its whole path, `c64::vic::Color`.
///
/// ```ignore
/// use c64::prelude::*; // at the top of the file
///
/// vic::BORDER.write(Color::Black);
/// println!("{} bytes free", mem::free_low());
/// ```
pub mod prelude {
    pub use crate::{cia, clock, color_ram, copper, crunch, data, demo, disk, drive, expansion, file, fx, gfx, irq, joystick, kernal, keyboard, loader, mem, rle, screen, shape, sid, sound, tiles, ui, vic};
    pub use crate::{breakpoint, print, println};
    pub use c64_crunch::Packed;
    pub use c64_data::{Database, Date, Id, Money, Text};
    pub use c64_gfx::{Actor, Canvas, Characters, Pen, Picture, Shapes};
    pub use c64_irq::Raster;
    pub use c64_loader::Loader;
    pub use crate::demo::Until;
    pub use c64_sound::{Effect, Instrument, Note, Part, SidTune, Tune, Wave, notes};
    pub use c64_kernal::file::File;
    pub use c64_kernal::keyboard::Key;
    pub use c64_kernal::{Float, raw};
    pub use c64_mem::{VideoLayout, zero_page};
    pub use c64_sys::cpu::{NTSC_HZ, PAL_HZ};
    pub use c64_sys::sid::Voice;
    pub use c64_sys::vic::{Color, Sprite};
    pub use c64lib_copper64::copper::Copper;
    pub use c64lib_text::tiles::{Map, Tile, Tiles, View};
}

/// Names the function your program starts with, and gives it an error screen.
///
/// ```ignore
/// #![no_std]
/// #![no_main]
/// use c64::prelude::*;
///
/// c64::main!(start);
///
/// fn start() {
///     println!("It works!");
/// }
/// ```
///
/// Write it once, in the program's main file, outside of any function. The C64 loads the program, BASIC starts it
/// with `RUN`, and the function you name here runs.
///
/// When the function returns, interrupts you set up with [`irq`] are switched
/// off, the sprites too, and the VIC shows normal text again (40 columns, 25 rows, the screen at `$0400`); then
/// BASIC comes back with `READY.` below your text. The colours stay as the program left them. A function that never
/// returns (`loop { ... }`) is fine too: most games do that. The example `back_to_basic` shows a program that ends.
///
/// Before your function starts, it checks that the program and its `static` variables end below the stack's room
/// ([`mem::stack_top`] minus [`mem::stack_reserve`]). If not, the program stops at once with the error screen ("the
/// program is too big"). `cargo c64 build` tells you before, and shows what takes the space.
///
/// # Memory for an FLI picture
///
/// The compiler keeps local variables on a stack of its own, which grows down from $D000. An FLI
/// picture ([`fx::Fli`](c64_fx::Fli)) needs all of $C000 to $DFFF, so its program starts the stack lower:
///
/// ```ignore
/// # #![no_std]
/// # #![no_main]
/// c64::main!(start, stack_top = 0xC000);
/// # fn start() {}
/// ```
///
/// The program then has 4 KB less ([`mem::stack_top`] says where the stack begins); `cargo c64 build`
/// counts with it. The top must be $C000 to $D000, at the start of a page of 256 bytes ($C000, $C100, ...): any
/// other number doesn't compile.
///
/// # A smaller stack, for a program that doesn't fit
///
/// Below the stack's top, 1 KB stays free for the stack ([`mem::STACK_RESERVE`]). A program whose
/// functions need less can say so, and has the rest for itself. `cargo c64 build` shows how deep the
/// stack can get (`Stack: up to N bytes deep`), and with this setting it refuses a program that
/// could go deeper. The number must be 256 to 4,096; any other doesn't compile:
///
/// ```ignore
/// # #![no_std]
/// # #![no_main]
/// c64::main!(start, stack_reserve = 768);
/// # fn start() {}
/// ```
///
/// Both together, the top first:
///
/// ```ignore
/// # #![no_std]
/// # #![no_main]
/// c64::main!(start, stack_top = 0xC000, stack_reserve = 768);
/// # fn start() {}
/// ```
///
/// # When something goes wrong
///
/// If the program panics, it stops: sound off, sprites off, red border, and the
/// message with the file and line on the screen. That happens for example when
/// you use an array index that is too high, when a calculation doesn't fit its
/// type (`255u8 + 1`), or when you call `panic!("...")` yourself. The example
/// `error_screen` shows it.
///
/// The error screen blocks the interrupts first, so that nothing changes the message any more, switches the I/O chips
/// in if the program had switched them out, and shows normal text at `$0400`. Then the C64 stays there, in an endless
/// loop, until it is reset.
#[macro_export]
macro_rules! main {
    // The stack's room, and a copy for `cargo c64 build` (its check and its report).
    (@reserve $bytes:expr) => {
        const RESERVE: u16 = $bytes;
        const _: () = assert!(RESERVE >= 256 && RESERVE <= 4096, "c64::main!: stack_reserve must be 256 to 4096 bytes");
        #[used]
        #[unsafe(export_name = "c64_stack_reserve")]
        static C64_STACK_RESERVE: u16 = RESERVE;
    };
    (@top $start:path, $top:expr, { $($items:tt)* }, $before:expr) => {
        const _: () = {
            $($items)*
            const TOP: u16 = $top;
            const _: () = assert!(TOP >= 0xC000 && TOP <= 0xD000 && TOP % 0x100 == 0, "c64::main!: the stack's top must be $C000 to $D000, at the start of a page");
            // For `cargo c64 build`: where the stack begins (its analysis and its report).
            #[used]
            #[unsafe(export_name = "c64_stack_top")]
            static C64_STACK_TOP: u16 = TOP;
            extern "C" fn c64_body() {
                $before;
                $crate::run($start);
            }
            #[unsafe(export_name = "main")]
            extern "C" fn c64_main() -> i16 {
                // SAFETY: nothing is on the stack below the new top yet, and main's own frame is above it. Read from
                // C64_STACK_TOP, so that the linker keeps it.
                unsafe { $crate::mem::run_on_stack(core::ptr::read_volatile(&raw const C64_STACK_TOP), c64_body) };
                0
            }
            #[panic_handler]
            fn c64_panic(info: &core::panic::PanicInfo) -> ! {
                $crate::stop_with(info)
            }
        };
    };
    ($start:path, stack_reserve = $bytes:expr) => {
        const _: () = {
            $crate::main!(@reserve $bytes);
            #[unsafe(export_name = "main")]
            extern "C" fn c64_main() -> i16 {
                $crate::mem::set_stack_reserve(RESERVE);
                $crate::run($start);
                0
            }
            #[panic_handler]
            fn c64_panic(info: &core::panic::PanicInfo) -> ! {
                $crate::stop_with(info)
            }
        };
    };
    ($start:path, stack_top = $top:expr, stack_reserve = $bytes:expr) => {
        $crate::main!(@top $start, $top, { $crate::main!(@reserve $bytes); }, $crate::mem::set_stack_reserve(RESERVE));
    };
    ($start:path, stack_top = $top:expr) => {
        $crate::main!(@top $start, $top, {}, ());
    };
    ($start:path) => {
        const _: () = {
            #[unsafe(export_name = "main")]
            extern "C" fn c64_main() -> i16 {
                $crate::run($start);
                0
            }
            #[panic_handler]
            fn c64_panic(info: &core::panic::PanicInfo) -> ! {
                $crate::stop_with(info)
            }
        };
    };
}

/// Stops here when the program was started with `cargo c64 debug`. You can then look at the
/// registers and the memory, and go on step by step.
///
/// ```ignore
/// let score = 41 + 1;
/// breakpoint(); // what is in the memory now?
/// println!("{score}");
/// ```
///
/// Started in any other way, the program goes on. That costs 12 clock cycles, and some
/// more where the compiler has to keep values safe from the call.
///
/// How it works: it calls a routine of one instruction, an `RTS` (`JSR` and `RTS`, 6 cycles each). `cargo c64 debug`
/// stops the C64 when it reaches that routine. The compiler can't look inside it, so it can't leave the call out,
/// and it writes every `static` into the memory before it.
///
/// The compiler keeps many variables only in registers, or works them out in advance. To find
/// one in the memory, make it a `static`, or print it.
#[inline(always)]
pub fn breakpoint() {
    unsafe extern "C" {
        fn c64_breakpoint();
    }
    // SAFETY: only an RTS (c64-sys/asm/breakpoint.s).
    unsafe { c64_breakpoint() }
}

/// The program between start-up and BASIC; called by [`main!`].
///
/// Panics before `start` if the program reaches into the stack's room: [`mem::program_end`] must be below
/// [`mem::stack_top`] minus [`mem::stack_reserve`].
#[doc(hidden)]
pub fn run(start: fn()) {
    assert!(mem::program_end() < mem::stack_top() - mem::stack_reserve(), "the program is too big: it reaches into the stack's room (1 KB below its top, or c64::main!'s stack_reserve)");
    // A vector into this program's memory is left over from a program before it (a RAM drive at $CE00 under a program
    // whose stack begins at $D000): the next KERNAL call would jump into this program's bytes.
    kernal::vectors::release(mem::stack_top());
    start();
    mem::run_exit_hook();
    let own_screen = mem::VideoLayout::current().screen() != mem::VideoLayout::START.screen();
    normal_picture();
    if !own_screen {
        screen::leave_to_basic();
    }
}

/// The picture as a program finds it: text mode, normal scrolling, no sprites, the
/// screen at $0400.
fn normal_picture() {
    vic::SPRITE_ENABLE.write(vic::Sprites::empty());
    vic::CONTROL1.write(vic::Control1::DISPLAY_ON | vic::Control1::ROWS25 | vic::Control1::from_bits_retain(3));
    vic::CONTROL2.write(vic::Control2::COLS40);
    mem::VideoLayout::START.apply();
}

/// Prints without breaking words at the end of a row (where the pieces of the
/// message allow it).
struct Words;

impl core::fmt::Write for Words {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let mut rest = s.as_bytes();
        while !rest.is_empty() {
            // One word with the space behind it.
            let word = rest.iter().position(|&c| c == b' ').unwrap_or(rest.len());
            let column = screen::cursor().0 as usize;
            if column > 0 && word <= 40 && column + word > 40 {
                screen::print_bytes(b"\n");
            }
            let Some((now, later)) = rest.split_at_checked(rest.len().min(word + 1)) else { break };
            if !(word == 0 && screen::cursor().0 == 0) {
                screen::print_bytes(now);
            }
            rest = later;
        }
        Ok(())
    }
}

/// The error screen; called by the panic handler in [`main!`].
#[doc(hidden)]
pub fn stop_with(info: &core::panic::PanicInfo) -> ! {
    use core::fmt::Write;
    // Nothing may disturb the message any more.
    mem::without_irqs(|| {
        if mem::current().d000() != mem::Area::Io {
            // SAFETY: the program is visible in every configuration, IRQs are blocked.
            unsafe { mem::switch(mem::Config::Io) };
        }
        cia::CIA2.disable_interrupts(cia::CiaInterrupts::all());
        sid::clear();
        normal_picture();
        vic::BORDER.write(vic::Color::Red);
        vic::BACKGROUND0.write(vic::Color::Black);
        screen::set_text_color(vic::Color::White);
        screen::clear();
        screen::print("The program stopped:\n\n");
        // Number formatting only if the message has numbers in it.
        let _ = match info.message().as_str() {
            Some(text) => Words.write_str(text),
            None => write!(Words, "{}", info.message()),
        };
        if let Some(l) = info.location() {
            screen::print("\n\nin ");
            let _ = Words.write_str(l.file());
            screen::print("\nline ");
            screen::print_number(l.line());
        }
        loop {}
    })
}
