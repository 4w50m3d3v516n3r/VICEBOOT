use core::cell::Cell;

use c64_data::Memory;
use c64_expansion::{Error, Expansion};
use c64_mem as mem;
use c64_sys::vic::{self, Color, Control1, Mode};

use crate::input;
use crate::keep;
use crate::line::Shared;
use crate::paint::{self, HEIGHT, PLACE};

/// The menu bar with the line below it.
const BAR: u8 = 15;
/// The window: its first column, line, its width in columns and its height.
pub(crate) const LEFT: u8 = 1;
pub(crate) const TOP: u8 = 22;
pub(crate) const WIDE: u8 = 37;
const HIGH: u8 = 170;
/// The title bar of a window or box, with the line below it.
pub(crate) const TITLE: u8 = 15;
/// The lines of a row of text in the window.
const ROW: u8 = 11;
/// The rows of text in the window.
pub(crate) const ROWS: u8 = 14;

/// The whole picture, for [`Desk::keep`]: its dots under the KERNAL, its colours under the I/O chips (both RAM).
pub(crate) const DESK_SCREEN: [(u16, u16, u8); 2] = [(0xE000, 8000, 0), (0xD000, 1000, 0)];

/// The text screen, and has it been given away (`Desk::text_memory`)?
const TEXT_SCREEN: u16 = 0x0400;
static GIVEN: Shared<Cell<bool>> = Shared(Cell::new(false));

/// The desk: the menu bar at the top, and one window on it.
///
/// ```ignore
/// let mut desk = ui::Desk::open("Inventory");
/// desk.window("Articles");
/// desk.text(0, 8, "Floppy disks, box of ten");
/// keyboard::wait_key();
/// ```
///
/// You get one from [`Desk::open`], and everything that draws on the screen is a method of it: so nothing can draw
/// before the desk is there. It has no data of its own, and nothing happens when it goes away: the picture stays.
///
/// The window is always at the same place: below the bar, 37 columns wide (a column is 8 dots), with a title bar and a
/// shadow. [`window`](Desk::window) draws it empty, and [`text`](Desk::text), [`form`](Desk::form) and
/// [`browse`](Desk::browse) fill it. Boxes ([`message`](Desk::message), [`confirm`](Desk::confirm)) and menus lie on
/// top of it for a while.
pub struct Desk(());

impl Desk {
    /// Switches from the text screen to the desk, with the program's name at the right of the bar at the top.
    ///
    /// The picture lies under the KERNAL and under the I/O chips, where it costs your program no memory. So there is no
    /// room for another picture at `gfx::PLACE` meanwhile.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("My first desk");
    /// keyboard::wait_key();
    /// ```
    ///
    /// **What it does:** it waits until the raster beam is below the screen and switches the screen off, so that nobody
    /// sees the picture being drawn. It sets the colours (black dots on white), draws a grey desk of dots and the bar
    /// with the name, makes the border light grey, and switches the VIC to bitmap mode with the picture at `$E000` and
    /// its colours at `$D000`. It prepares the two sprites of the pointer, hidden until somebody moves it, and switches
    /// the screen on again. There is no window yet: [`window`](Desk::window) draws it.
    ///
    /// Opening it again draws a new, empty desk.
    ///
    /// Panics if a SID tune of `c64-sound` plays from `$E000` or above (export the tune for another address). The desk's
    /// picture lies under the KERNAL: so it also panics if part of your program lies there
    /// ([`under_kernal!`](c64_mem::under_kernal)), or if your program has claimed that memory
    /// ([`mem::claim_under_kernal`](c64_mem::claim_under_kernal)).
    pub fn open(name: &str) -> Desk {
        assert!(!mem::is_kept(0xD000, 0x2000), "ui::Desk: a SidTune lies where the desk belongs. Let the music program write the tune for another address");
        assert!(!mem::is_kernal_ram_claimed(), "ui::Desk: the memory under the KERNAL is claimed (mem::claim_under_kernal), and the desk's picture lies there");
        // Nothing of the program itself there (`under_kernal!`)?
        mem::check_target(0xE000, 0x1FC0);
        vic::wait_line(vic::LAST_LINE + 1);
        c64_irq::modify_control1(|c| c - Control1::DISPLAY_ON);
        for row in 0..25 {
            mem::ram_copy_in(PLACE.screen() + row * 40, &[(Color::Black as u8) << 4 | Color::White as u8; 40]);
        }
        paint::forget_layers();
        paint::fill(0, BAR, 40, 200 - BAR, 0xAA, 0x55);
        paint::clear();
        // To the right: the menus are at the left.
        paint::text(312u16.saturating_sub(paint::width(name.as_bytes())), 320, name.as_bytes());
        paint::show(0, 0, 40, 3, 2, 0);
        paint::fill(0, BAR - 1, 40, 1, 0xFF, 0xFF);
        vic::BORDER.write(Color::LightGray);
        vic::wait_line(vic::LAST_LINE + 1);
        c64_irq::set_mode(Mode::Bitmap);
        PLACE.apply();
        input::start();
        c64_irq::modify_control1(|c| c | Control1::DISPLAY_ON);
        Desk(())
    }

    /// Room for the blocks of a [`Database`](c64_data::Database) that costs your program nothing: the 1 KB of the text
    /// screen, which nobody sees while the desk is open. A program with a desk needs nearly all of the memory for its code,
    /// and four blocks are enough for adding, changing and removing records.
    ///
    /// There is only one: `None` the second time. Don't print with `println!` meanwhile, that writes into the text screen.
    ///
    /// It is the memory from `$0400` to `$07FF`, emptied, as a [`Memory<4>`](c64_data::Memory). Four blocks make a
    /// database slower than the 12 that [`Memory`](c64_data::Memory) suggests, because more must be read from the disk
    /// again; changing several fields with an index at once can give [`Error::TooMuch`](c64_data::Error::TooMuch).
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// let memory = desk.text_memory().expect("the first time");
    /// let mut shop = Database::open("shop", memory)?;
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn text_memory(&mut self) -> Option<&'static mut Memory<4>> {
        if GIVEN.replace(true) {
            return None;
        }
        let memory = TEXT_SCREEN as *mut Memory<4>;
        // SAFETY: the desk shows its picture from now on until the program ends, so nothing else uses $0400 to $07FF (the
        // KERNAL only when somebody prints, see above). All zeros are an empty `Memory`: cells of bytes.
        unsafe {
            core::ptr::write_bytes(memory as *mut u8, 0, size_of::<Memory<4>>());
            Some(&mut *memory)
        }
    }

    /// From now on, what menus and boxes cover is kept in an REU or a GeoRAM instead of the 3 KB under the I/O chips: 52
    /// KB of it, so boxes may lie on each other many times deep. And `panels` whole pictures (at most 16) can be kept
    /// there with [`keep`](Desk::keep) and brought back with [`show`](Desk::show).
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// if let Some(mut found) = expansion::find() {
    ///     desk.use_expansion(&mut found, 2)?;
    /// }
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// It claims the part `"c64-ui"` of the expansion ([`Expansion::claim`](c64_expansion::Expansion::claim)), 52 KB and
    /// 9 KB for each panel; if another program claimed that name with another length, that claim is given back first.
    /// Errors are those of `claim`: [`Error::Full`] when the expansion has no room left, then the desk goes on as
    /// before. Call it while no box is open, best right after [`open`](Desk::open).
    ///
    /// **Why:** an REU puts back what a box covered at about one byte per cycle, with a start for each row of cells it
    /// touches. A GeoRAM copies no faster than the C64 itself, but it has room for many boxes on each other. And only a
    /// program that calls this has the code for it: the others stay as small as they were.
    pub fn use_expansion(&mut self, expansion: &mut Expansion, panels: u8) -> Result<(), Error> {
        keep::claim(expansion, panels)?;
        paint::forget_layers();
        Ok(())
    }

    /// Keeps the whole picture, dots and colours, as panel `panel` in the expansion, to show it again later with
    /// [`show`](Desk::show). `false` without [`use_expansion`](Desk::use_expansion), or if there is no such panel.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// let mut found = expansion::find().expect("an expansion");
    /// desk.use_expansion(&mut found, 2)?;
    /// desk.window("Articles");
    /// desk.keep(0);
    /// desk.window("Customers");
    /// desk.keep(1);
    /// desk.show(0); // the articles again, at once
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// 9,000 bytes. With an REU it took 13,900 cycles, less than one picture of the VIC (19,656 cycles on a PAL C64), and
    /// [`show`](Desk::show) 14,800; with a GeoRAM 166,000 each, a sixth of a second (tests `ui_reu_desk`,
    /// `ui_georam_desk`, the screen on).
    pub fn keep(&mut self, panel: u8) -> bool {
        keep::panel(panel, DESK_SCREEN, false)
    }

    /// Shows panel `panel` again, as [`keep`](Desk::keep) kept it. `false` if it wasn't kept.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// let mut found = expansion::find().expect("an expansion");
    /// desk.use_expansion(&mut found, 1)?;
    /// desk.window("Help");
    /// desk.text(0, 8, "F1 shows this page.");
    /// desk.keep(0);
    /// // ... later, as fast as the expansion copies:
    /// desk.show(0);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Only the picture comes back. What the desk knows of it does not: a [`browse`](Desk::browse) list on it is over,
    /// and the next [`choose`](Desk::choose) draws its menu bar as the menus are now.
    pub fn show(&mut self, panel: u8) -> bool {
        keep::panel(panel, DESK_SCREEN, true)
    }

    /// An empty window with this title, centred in the striped title bar. What was in the window before disappears.
    ///
    /// The window is always the same: from column 1, line 22, 37 columns wide and 170 lines high, with a shadow to the
    /// right and below. Inside it has room for 14 rows of text ([`text`](Desk::text)). A title too long for the bar is cut
    /// off.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// desk.window("Articles");
    /// ```
    ///
    /// [`form`](Desk::form) and [`browse`](Desk::browse) draw the window themselves, with their title.
    pub fn window(&mut self, title: &str) {
        paint::frame(LEFT, TOP, WIDE, HIGH);
        title_bar(LEFT, TOP, WIDE, title);
    }

    /// Text in the window: its row (0 to 13), and how many dots from the window's left border it begins. What else was
    /// in this row disappears, so `text(row, 0, "")` empties a row.
    ///
    /// A row is 11 lines high, and has room for 280 dots: a letter that would go beyond is left out, with all behind it.
    /// The letters have different widths, as in a book. The row is put together first and then written as whole
    /// bytes, so the new text replaces the old one in one step. A row with 24 letters took about 50,000 cycles in the test `ui_paint`, a twentieth of a second.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// desk.window("Articles");
    /// desk.text(0, 8, "Floppy disks");
    /// desk.text(1, 8, "Joysticks");
    /// ```
    pub fn text(&mut self, row: u8, x: u8, text: &str) {
        paint::clear();
        let width = WIDE - 2;
        paint::text(x as u16, width as u16 * 8, text.as_bytes());
        paint::show(LEFT + 1, (TOP + TITLE).saturating_add(row.saturating_mul(ROW)), width, 1, ROW - HEIGHT - 1, 0);
    }
}

/// The stripes with the title in the middle, for a frame with this place and width.
pub(crate) fn title_bar(column: u8, y: u8, width: u8, title: &str) {
    let mut line = y + 3;
    while line < y + 12 {
        paint::fill(column, line, 1, 1, 0x9F, 0x9F);
        paint::fill(column + 1, line, width - 2, 1, 0xFF, 0xFF);
        paint::fill(column + width - 1, line, 1, 1, 0xF9, 0xF9);
        line += 2;
    }
    paint::fill(column, y + TITLE - 1, width, 1, 0xFF, 0xFF);
    // Whole bytes for the title, with at least 4 dots to the left and right.
    let dots = paint::width(title.as_bytes()).min((width as u16 - 4) * 8);
    let bytes = dots.div_ceil(8) as u8 + 1;
    paint::clear();
    paint::text((bytes as u16 * 8 - dots) / 2, bytes as u16 * 8, title.as_bytes());
    paint::show(column + (width - bytes) / 2, y + 3, bytes, 0, 0, 0);
}
