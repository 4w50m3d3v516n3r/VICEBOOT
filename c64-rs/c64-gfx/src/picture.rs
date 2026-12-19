use core::fmt;

use c64_irq::modify_control1;
use c64_kernal::file::{self, File};
use c64_mem::{self as mem, VideoLayout};
use c64_sys::color_ram;
use c64_sys::vic::{self, Color, Control1, Mode};

/// Where [`Picture::show`] and [`load`] put a picture: the dots at $E000, the colours at $C000.
///
/// The dots lie under the KERNAL: the processor sees the KERNAL there and the graphics chip the
/// memory below it, so nothing is lost. The colours need the 1,000 bytes from $C000 on. Very big programs
/// reach that far; then there is a message, and you choose another place with
/// [`show_at`](Picture::show_at).
///
/// Both lie in the VIC's bank 3, $C000 to $FFFF. The graphics chip sees only 16 KB at a time, so sprites for a
/// picture must lie there too: between the colours and the chips there is room, from $C400 on.
/// [`Shapes`](crate::Shapes) puts them under the chips by itself.
///
/// ```ignore
/// // Sprites for a picture: 64 bytes each, between the colours and the dots.
/// static STAR: [u8; 63] = [0xFF; 63];
/// gfx::PLACE.load_sprite(Sprite::S0, 0xC400, &STAR);
/// vic::show_sprite(Sprite::S0);
/// ```
pub const PLACE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);

/// The kinds of picture files. Each is named after the paint program of the 1980s that invented it.
///
/// You don't have to choose: [`Picture::new`] and [`load`] recognize them.
///
/// ```ignore
/// match gfx::load("town") {
///     Ok(gfx::Format::Koala) => println!("from Koala Painter"),
///     Ok(gfx::Format::AdvancedArtStudio) => println!("from Advanced Art Studio"),
///     Ok(gfx::Format::ArtStudio) => println!("from Art Studio"),
///     Ok(gfx::Format::Doodle) => println!("from Doodle"),
///     Err(e) => println!("{e}"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// Koala Painter, multicolor, 10,003 bytes. Most pictures are saved like this: `.koa`, `.kla`. After the load
    /// address: 8,000 bytes of dots, 1,000 of the screen (two colours per field), 1,000 of the colour memory (the
    /// third) and the background. Files of 10,006 bytes are read as well.
    Koala,
    /// Advanced Art Studio, multicolor, 10,018 bytes: `.ocp`. The same parts as Koala, in another order.
    AdvancedArtStudio,
    /// Art Studio, hires, 9,009 bytes: `.art`. After the load address: 8,000 bytes of dots and 1,000 of the
    /// screen, the two colours of each field. Files of 9,002 and 9,003 bytes are read as well.
    ArtStudio,
    /// Doodle, hires, 9,218 bytes: `.dd`. The screen comes first, then the dots. Files of 9,026, 9,217 and 9,346
    /// bytes are read as well.
    Doodle,
}

// Where the parts are in a file, counted with the two bytes of the load address at its beginning.
const SIZE_DOTS: u16 = 8000;
const SIZE_SCREEN: u16 = 1000;

impl Format {
    /// Multicolor or hires: the [`Mode`] in which the VIC shows such a picture.
    ///
    /// ```ignore
    /// assert_eq!(gfx::Format::Koala.mode(), vic::Mode::MulticolorBitmap);
    /// assert_eq!(gfx::Format::Doodle.mode(), vic::Mode::Bitmap);
    /// ```
    pub const fn mode(self) -> Mode {
        match self {
            Format::Koala | Format::AdvancedArtStudio => Mode::MulticolorBitmap,
            Format::ArtStudio | Format::Doodle => Mode::Bitmap,
        }
    }

    /// The format of a file with so many bytes. Some programs wrote a few bytes more or less.
    const fn from_len(len: usize) -> Option<Format> {
        match len {
            10003 | 10006 => Some(Format::Koala),
            10018 => Some(Format::AdvancedArtStudio),
            9002 | 9003 | 9009 => Some(Format::ArtStudio),
            9026 | 9217 | 9218 | 9346 => Some(Format::Doodle),
            _ => None,
        }
    }

    const fn dots(self) -> u16 {
        match self {
            Format::Doodle => 1026,
            _ => 2,
        }
    }

    const fn screen(self) -> u16 {
        match self {
            Format::Doodle => 2,
            _ => 8002,
        }
    }

    /// Multicolor only: the third colour of each field, and the background.
    const fn colors_and_background(self) -> Option<(u16, u16)> {
        match self {
            Format::Koala => Some((9002, 10002)),
            Format::AdvancedArtStudio => Some((9018, 9003)),
            _ => None,
        }
    }
}

/// A picture that is a part of your program: the bytes of its file, and which [`Format`] they have.
///
/// The file stays inside the program, about 10 KB; [`show`](Self::show) copies it to where the VIC shows it. For
/// many pictures, [`load`] brings them from the disk instead.
///
/// ```text
/// static TOWN: Picture = Picture::new(include_bytes!("town.koa"));
/// TOWN.show();
/// ```
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    file: &'a [u8],
    format: Format,
}

impl<'a> Picture<'a> {
    /// A picture from the bytes of its file, see [`Format`]. `include_bytes!` reads the file when your
    /// program is compiled; its name counts from the folder of the source file.
    ///
    /// In a `static` or a `const` the compiler checks it: a file that isn't a picture is an error
    /// message, not a colourful mess on the screen. The [`Format`] is recognized by the file's length.
    ///
    /// Panics (in a `static` or a `const`: doesn't compile) if the file has none of the lengths of the formats.
    ///
    /// ```ignore
    /// // An empty picture: 10003 bytes are a Koala. Yours come from `include_bytes!("town.koa")`.
    /// static EMPTY: gfx::Picture = gfx::Picture::new(&[0; 10003]);
    /// EMPTY.show();
    /// ```
    pub const fn new(file: &'a [u8]) -> Picture<'a> {
        match Format::from_len(file.len()) {
            Some(format) => Picture { file, format },
            None => panic!(
                "Picture::new: this file isn't a picture I know. They have 10003 bytes (Koala), 10018 (Advanced Art Studio), 9009 (Art Studio) or 9218 (Doodle), all with the two bytes of the load address at the beginning"
            ),
        }
    }

    /// What kind of picture it is, recognized by [`new`](Self::new).
    ///
    /// ```ignore
    /// static EMPTY: gfx::Picture = gfx::Picture::new(&[0; 10003]);
    /// assert_eq!(EMPTY.format(), gfx::Format::Koala);
    /// ```
    pub const fn format(&self) -> Format {
        self.format
    }

    /// Shows the picture. It stays until you show something else; [`show_text`] brings the text back.
    ///
    /// What was on the screen before stays there while the new picture is copied: 9,000 bytes of dots and
    /// screen at 16 cycles each (see [`mem::ram_copy_in`](c64_mem::ram_copy_in)), about a seventh of a second.
    /// Interrupts wait meanwhile, so music pauses for that time. Then the screen is empty for a moment, the colours go into
    /// the colour memory, and the picture is there. The colour of the border stays as it was.
    ///
    /// The dots go to $E000 and the screen to $C000 ([`PLACE`]); a multicolor picture also sets the background
    /// colour (`$D021`) and the colour memory at $D800.
    ///
    /// Panics if the program is so big that it is in the way (see [`PLACE`]), or if a `SidTune` lies there.
    ///
    /// ```ignore
    /// static TOWN: gfx::Picture = gfx::Picture::new(&[0x55; 10003]);
    /// vic::BORDER.write(Color::Black);
    /// TOWN.show();
    /// keyboard::wait_key();
    /// gfx::show_text();
    /// screen::clear();
    /// ```
    pub fn show(&self) {
        self.show_at(PLACE)
    }

    /// Shows the picture, with its dots and colours in another place of the memory. For a program that
    /// needs the memory at $C000 or $E000 itself, or that has two pictures ready and switches
    /// between them.
    ///
    /// If `place` is on the screen now, the screen goes dark while the picture is copied there.
    ///
    /// Panics if `place` is for text, or if the program or a `SidTune` is there.
    ///
    /// ```ignore
    /// static TOWN: gfx::Picture = gfx::Picture::new(&[0x55; 10003]);
    /// // The colours at $5C00, the dots at $6000: for a program that ends below $5C00.
    /// const PLACE: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
    /// TOWN.show_at(PLACE);
    /// ```
    pub fn show_at(&self, place: VideoLayout) {
        check(place);
        if overlaps(VideoLayout::current(), place) {
            dark();
        }
        // `new` has checked the length.
        let part = |start: u16, len: u16| self.file.get(start as usize..(start + len) as usize).unwrap_or(&[]);
        mem::ram_copy_in(place.chars(), part(self.format.dots(), SIZE_DOTS));
        mem::ram_copy_in(place.screen(), part(self.format.screen(), SIZE_SCREEN));
        dark();
        let background = self.format.colors_and_background().map(|(colors, background)| {
            mem::copy(part(colors, SIZE_SCREEN).as_ptr() as u16, color_ram::BASE, SIZE_SCREEN);
            part(background, 1).first().copied().unwrap_or(0)
        });
        light(self.format.mode(), place, background);
    }
}

/// Why a picture couldn't be loaded.
///
/// ```ignore
/// match gfx::load("town") {
///     Ok(_) => {}
///     Err(gfx::LoadError::Disk(file::Error::NotFound)) => println!("Please insert disk 2"),
///     Err(gfx::LoadError::NotAPicture) => println!("This is something else"),
///     Err(e) => println!("{e}"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoadError {
    /// Something is wrong with the drive, the disk or the name: the [`file::Error`] says what.
    Disk(file::Error),
    /// The file is there, but it is none of the [`Format`]s: no format has its length. The screen hasn't
    /// changed.
    NotAPicture,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            LoadError::Disk(e) => fmt::Display::fmt(e, f),
            LoadError::NotAPicture => f.write_str("this file isn't a picture I know (Koala, Advanced Art Studio, Art Studio, Doodle)"),
        }
    }
}

/// The same text, as for [`file::Error`].
impl fmt::Debug for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl core::error::Error for LoadError {}

impl From<file::Error> for LoadError {
    fn from(e: file::Error) -> LoadError {
        LoadError::Disk(e)
    }
}

/// Loads a picture from disk and shows it.
///
/// It reads with the KERNAL's routines: a 1541 gives about 410 bytes per second, so a Koala picture of 10,003
/// bytes takes about 25 seconds. What is on the screen stays there meanwhile, so print something nice before.
/// If there is an error, the screen doesn't change. The [`Format`] is recognized by the file's length.
///
/// Names and drives: see [`disk`](c64_kernal::disk). Besides the place for the picture ([`PLACE`]) it uses
/// 1,016 bytes of the memory under the chips, from $D800 on, while it loads. So [`Characters`](crate::Characters) of your
/// own are gone afterwards, and there can't be more than 32 [`Shapes`](crate::Shapes).
///
/// Panics as [`load_at`] does.
///
/// ```ignore
/// println!("Loading...");
/// if let Err(e) = gfx::load("town") {
///     println!("No picture: {e}");
/// }
/// ```
pub fn load(name: &str) -> Result<Format, LoadError> {
    load_at(name, PLACE)
}

/// Loads a picture from disk into another place of the memory and shows it, like
/// [`show_at`](Picture::show_at). If that place is on the screen already, you see the picture
/// come in. Otherwise as [`load`].
///
/// Panics if `place` is for text, if the program or a `SidTune` is there, if its screen is at $D800 (that memory
/// is needed while loading), or if there are more than 32 [`Shapes`](crate::Shapes).
///
/// ```ignore
/// // One picture is on the screen while the next one comes from the disk.
/// const OTHER: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
/// gfx::load("town")?;
/// gfx::load_at("village", OTHER)?;
/// # Ok::<(), gfx::LoadError>(())
/// ```
pub fn load_at(name: &str, place: VideoLayout) -> Result<Format, LoadError> {
    check(place);
    assert!(place.screen() != color_ram::BASE, "gfx::load_at: the memory under the chips from $D800 on is needed while loading; choose another place for the screen");
    assert!(crate::sprites::used() <= 32, "gfx::load: the memory under the chips from $D800 on is needed while loading, but there are more than 32 sprite shapes. Load the picture before them");
    let mut f = File::open(name)?;
    let mut buffer = [0u8; 64];
    // Koala or Advanced Art Studio? Only the length tells. So everything after dots and screen goes
    // under the chips first; the screen also stays as it is until the end.
    const REST: u16 = 9002;
    const REST_LEN: u16 = 1016;
    let mut doodle = false;
    let mut at = 0u16;
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        let bytes = buffer.get(..n).unwrap_or(&[]);
        if at == 0 {
            // Only Doodle begins with the colours. It loads to $5C00, so that its dots are at $6000.
            doodle = bytes.get(1) == Some(&0x5C);
        }
        let format = if doodle { Format::Doodle } else { Format::Koala };
        store(bytes, at, format.dots(), SIZE_DOTS, place.chars());
        store(bytes, at, format.screen(), SIZE_SCREEN, place.screen());
        if !doodle {
            store(bytes, at, REST, REST_LEN, color_ram::BASE);
        }
        at = at.saturating_add(n as u16);
        if at > 10018 {
            return Err(LoadError::NotAPicture);
        }
    }
    drop(f);
    let format = match Format::from_len(at as usize) {
        Some(format) if (format == Format::Doodle) == doodle => format,
        _ => return Err(LoadError::NotAPicture),
    };
    dark();
    let background = format.colors_and_background().map(|(colors, background)| {
        let under_chips = |offset: u16| color_ram::BASE + (offset - REST);
        for row in 0..25 {
            let line = buffer.get_mut(..40).unwrap_or(&mut []);
            mem::ram_copy_out(under_chips(colors) + 40 * row, line);
            mem::copy(line.as_ptr() as u16, color_ram::BASE + 40 * row, 40);
        }
        mem::ram_read(under_chips(background))
    });
    light(format.mode(), place, background);
    Ok(format)
}

/// `bytes` are the bytes of a file from number `at` on. Those that belong to the part from `start` on go
/// to their place in the memory.
fn store(bytes: &[u8], at: u16, start: u16, len: u16, to: u16) {
    let first = start.saturating_sub(at);
    let end = (start + len).saturating_sub(at).min(bytes.len() as u16);
    if first < end {
        let part = bytes.get(first as usize..end as usize).unwrap_or(&[]);
        mem::ram_copy_in(to + (at + first - start), part);
    }
}

/// Back to text: text mode, and screen and characters as a program finds them at its start (the screen at $0400,
/// [`VideoLayout::START`]). It waits until the raster beam is below the screen, so the change isn't seen halfway.
///
/// The colours of the picture are still in the colour memory, so call `screen::clear()` as well.
/// [`Characters`](crate::Characters) of your own aren't shown any more.
///
/// ```ignore
/// gfx::show_text();
/// screen::clear();
/// println!("The end");
/// ```
pub fn show_text() {
    vic::wait_line(vic::LAST_LINE + 1);
    c64_irq::set_mode(Mode::Text);
    VideoLayout::START.apply();
    mem::set_pictures([None; 2]);
}

pub(crate) fn check(place: VideoLayout) {
    let dots = place.chars();
    assert!(dots & 0x1FFF == 0 && dots & 0x7FFF != 0, "gfx: this place is for text. One for a picture is made with VideoLayout::bitmap");
    assert!(
        !mem::is_kept(dots, SIZE_DOTS) && !mem::is_kept(place.screen(), SIZE_SCREEN),
        "gfx: a SidTune lies where this picture belongs. Take another place for the picture, or let the music program write the tune for another address"
    );
}

/// Whether writing to `place` changes what is on the screen now.
pub(crate) fn overlaps(now: VideoLayout, place: VideoLayout) -> bool {
    let meet = |a: u16, a_len: u16, b: u16, b_len: u16| a <= b.saturating_add(b_len - 1) && b <= a.saturating_add(a_len - 1);
    // Characters have 2 KB, the dots of a picture 8: the larger number is right for both.
    [(place.chars(), 0x2000), (place.screen(), 0x400)].into_iter().any(|(a, len)| meet(a, len, now.screen(), 0x400) || meet(a, len, now.chars(), 0x2000))
}

/// Nothing but the border, from the next picture on.
pub(crate) fn dark() {
    vic::wait_line(vic::LAST_LINE + 1);
    modify_control1(|c| c - Control1::DISPLAY_ON);
}

pub(crate) fn light(mode: Mode, place: VideoLayout, background: Option<u8>) {
    vic::wait_line(vic::LAST_LINE + 1);
    c64_irq::set_mode(mode);
    place.apply();
    if let Some(b) = background {
        vic::BACKGROUND0.write(Color::from_nibble(b));
    }
    modify_control1(|c| c | Control1::DISPLAY_ON);
}
