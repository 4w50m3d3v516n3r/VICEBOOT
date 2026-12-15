//! FLI and AFLI pictures: colours for every line instead of every eighth (`asm/fli.s`, `docs/effects/fli.md`).

use c64_irq::{Raster, modify_control1};
use c64_mem::{self as mem, VideoLayout};
use c64_sys::color_ram;
use c64_sys::vic::{self, Color, Control1, Mode};

unsafe extern "C" {
    safe fn c64_fx_fli();
    fn c64_fx_fli_colors(backgrounds: *const u8);
    static mut c64_fx_fli_late: u8;
}

/// The first line of the picture: its entry's line.
const FLI_LINE: u16 = 51;
/// Its interrupt comes 8 lines before.
const FLI_LEAD: u8 = 8;
/// Where the picture lies: 8 screens from $C000 on, the dots at $E000 (the VIC's bank 3).
const SCREENS: u16 = 0xC000;
const DOTS: u16 = 0xE000;

/// What kind of FLI picture a file holds.
///
/// ```ignore
/// static EMPTY: fx::Fli = fx::Fli::new(&[0; 17474]);
/// assert_eq!(EMPTY.kind(), fx::FliKind::Fli);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FliKind {
    /// Multicolour, 4 colours in each 4 × 1 dots: FLI Graph 2.2 (`.bml`, 17,474 bytes), with a background
    /// colour for every line.
    Fli,
    /// Hires, 2 colours in each 8 × 1 dots: AFLI-editor 2.0 (`.afl`, 16,386 bytes).
    ///
    /// ```ignore
    /// assert_eq!(fx::Fli::new(&[0; 16386]).kind(), fx::FliKind::Afli);
    /// ```
    Afli,
}

/// A picture with colours for every line: FLI (multicolour) or AFLI (hires).
///
/// An ordinary picture has its colours for each square of 8 × 8 dots: two of them in hires, three and
/// the background in multicolour. FLI makes the VIC read new colours in every line, so each strip of
/// 8 × 1 (hires) or 4 × 1 dots (multicolour) has its own. The price: the interrupt takes lines 43 to 250,
/// about two thirds of the processor's time on PAL and four fifths on NTSC, and there are two marks of the
/// trick in the picture:
///
/// - the 24 dots at the left of lines 52 to 247 show light grey and some other colour, only the
///   background is right there (the "FLI bug": the VIC reads its first three colours before the
///   processor has let go of the bus);
/// - lines 248 to 250 keep the colours of line 247: the VIC can't be made to read new ones there.
///
/// No sprites in lines 50 to 250: they would take the cycles the trick needs.
///
/// ```ignore
/// // The program starts with c64::main!(start, stack_top = 0xC000).
/// static LAKE: [u8; 17474] = [0; 17474]; // an FLI Graph file, for example from the disk
/// static PICTURE: fx::Fli = fx::Fli::new(&LAKE);
/// static TABLE: [Raster; 1] = [fx::fli()];
/// PICTURE.show();
/// irq::start_stable_timer();
/// irq::set_rasters(&TABLE);
/// ```
#[derive(Clone, Copy)]
pub struct Fli<'a> {
    file: &'a [u8],
    kind: FliKind,
}

/// The 200 backgrounds of an AFLI picture: hires has none.
static NO_BACKGROUNDS: [u8; 200] = [0; 200];

impl<'a> Fli<'a> {
    /// The picture in this file, with its 2 bytes of address at the beginning. The length tells the kind:
    /// 17,474 bytes FLI Graph 2.2 (`.bml`), 16,386 AFLI-editor (`.afl`).
    ///
    /// Panics if the file has another length.
    ///
    /// ```ignore
    /// static PICTURE: fx::Fli = fx::Fli::new(&[0; 16386]);
    /// ```
    pub const fn new(file: &'a [u8]) -> Fli<'a> {
        let kind = match file.len() {
            17474 => FliKind::Fli,
            16386 => FliKind::Afli,
            _ => panic!("fx::Fli::new: an FLI picture has 17474 bytes (FLI Graph 2.2, .bml), an AFLI picture 16386 (AFLI-editor, .afl), both with their address"),
        };
        Fli { file, kind }
    }

    /// What kind of picture it is.
    ///
    /// ```ignore
    /// static PICTURE: fx::Fli = fx::Fli::new(&[0; 16386]);
    /// assert_eq!(PICTURE.kind(), fx::FliKind::Afli);
    /// ```
    pub const fn kind(&self) -> FliKind {
        self.kind
    }

    /// Puts the picture in its place and switches the VIC to it: the screens at $C000 to $DFFF, the dots at
    /// $E000. It shows from the next picture on in which [`fli`] runs; without it you see the colours of
    /// every eighth line. [`gfx::show_text`](c64_gfx::show_text) brings the text back.
    ///
    /// The screen is empty while the picture is copied (a third of a second). The program must begin the
    /// stack below the picture, with `c64::main!(start, stack_top = 0xC000)`; `show` panics if it doesn't,
    /// or if the program is so big that it reaches $C000.
    ///
    /// ```ignore
    /// static PICTURE: fx::Fli = fx::Fli::new(&[0; 17474]);
    /// PICTURE.show();
    /// ```
    pub fn show(&self) {
        assert!(mem::stack_top() <= SCREENS, "fx::Fli::show: the picture needs $C000-$DFFF, where the stack is: start the program with c64::main!(start, stack_top = 0xC000)");
        let part = |start: usize, len: usize| &self.file[start..start + len];
        vic::wait_line(vic::LAST_LINE + 1);
        modify_control1(|c| c - Control1::DISPLAY_ON);
        let (screens, dots, backgrounds) = match self.kind {
            // $3B00: backgrounds; $3C00: colour RAM; $4000: screens; $6000: dots.
            FliKind::Fli => {
                mem::copy(part(0x102, 1000).as_ptr() as u16, color_ram::BASE, 1000);
                (part(0x502, 0x2000), part(0x2502, 8000), part(2, 200))
            }
            // $4000: screens; $6000: dots.
            FliKind::Afli => (part(2, 0x2000), part(0x2002, 8000), &NO_BACKGROUNDS[..]),
        };
        mem::ram_copy_in(SCREENS, screens);
        mem::ram_copy_in(DOTS, dots);
        // SAFETY: 200 bytes; the interrupt doesn't read them while its picture is dark.
        c64_irq::critical(|| unsafe { c64_fx_fli_colors(backgrounds.as_ptr()) });
        vic::wait_line(vic::LAST_LINE + 1);
        c64_irq::set_mode(if self.kind == FliKind::Fli { Mode::MulticolorBitmap } else { Mode::Bitmap });
        VideoLayout::bitmap(SCREENS, DOTS).apply();
        vic::BACKGROUND0.write(Color::from_nibble(backgrounds[0]));
        // 25 rows, YSCROLL 3: line 51 is the first bad line.
        modify_control1(|c| Control1::from_bits_retain((c.bits() & !0x0F) | 0x0B) | Control1::DISPLAY_ON);
    }
}

/// The entry of the raster table that shows an [`Fli`] picture: from line 51 to 250, the whole picture. Its
/// interrupt comes at line 43; the table's next entry can come from line 252 on.
///
/// Pictures in which the interrupt came too late (another one held it up) show without FLI:
/// [`fli_late`] counts them.
///
/// ```ignore
/// extern "C" fn play_music() { /* sound::... */ }
/// static TABLE: [Raster; 2] = [fx::fli(), Raster::new(260, play_music)];
/// ```
pub const fn fli() -> Raster {
    // SAFETY: c64_fx_fli is a direct routine (asm/fli.s): it waits with c64_beam_wait and ends with
    // `jmp c64_irq_next`, at line 250.
    unsafe { Raster::direct_lines(FLI_LINE, FLI_LEAD, c64_fx_fli, [0, 0], 200) }
}

/// How many pictures showed without FLI since the program started: [`fli`]'s interrupt came too late. For
/// tests, and to see whether other interrupts are in its way.
///
/// ```ignore
/// assert_eq!(fx::fli_late(), 0);
/// ```
pub fn fli_late() -> u8 {
    // SAFETY: one byte, read once.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_fli_late) }
}
