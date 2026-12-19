use core::fmt::{self, Write};

use c64_mem::{self as mem, Area, CharSet, Config, VideoLayout};
use c64_sys::color_ram;
use c64_sys::vic::{self, Color, Control1, Control2, Mode};

use crate::picture::{PLACE, check, dark, light, overlaps};

unsafe extern "C" {
    static mut c64_gfx_or: [u8; 9];
    static mut c64_gfx_xor: [u8; 9];
    static mut c64_gfx_left: [u8; 9];
    static mut c64_gfx_dots: u8;
    static mut c64_gfx_base: u8;
    static mut c64_gfx_test: u8;
    fn c64_gfx_dot(x: u16, y: u8);
    fn c64_gfx_get(x: u16, y: u8) -> u8;
    fn c64_gfx_letter(x: u16, y: u8, shape: *const u8);
    fn c64_gfx_row(x: u16, y: u8, n: u16);
    fn c64_gfx_line_flat(x: u16, y: u8, dx: u16, dy: u8, up: u8, e: u16, n: u16);
    fn c64_gfx_line_steep(x: u16, y: u8, dx: u16, dy: u8, up: u8, e: u16, n: u16);
    fn c64_gfx_clear(page: u8, value: u8);
}

/// A good place for a second picture, for [`Canvas::double`]: the dots at $A000, the colours at $8C00.
///
/// It is free as long as your program ends below $8C00, 33 KB, and you haven't claimed the memory there
/// ([`mem::claim`](c64_mem::claim) begins right behind the program). A `SidTune` at $A000 needs another place, or this
/// picture does.
///
/// The dots lie under BASIC's ROM, which the program doesn't need: the VIC sees the memory below it. Both lie in the
/// VIC's bank 2 ($8000 to $BFFF), the first picture ([`PLACE`]) in bank 3, so the VIC switches between the banks
/// at each [`flip`](Canvas::flip). [`Actor`](crate::Actor)s need the screen in bank 3 and can't be used with it.
///
/// ```ignore
/// let mut canvas = Canvas::hires(Color::White, Color::Black);
/// canvas.double(gfx::SECOND_PLACE);
/// ```
pub const SECOND_PLACE: VideoLayout = VideoLayout::bitmap(0x8C00, 0xA000);

/// What a [`Canvas`] draws with: [`set_pen`](Canvas::set_pen) chooses it, and a new canvas has [`Pen::Draw`].
///
/// Each dot is a bit in the picture's memory (in multicolor two bits). A pen says what happens to those bits:
/// set, cleared, or turned around. It works the same for every way of drawing, dots, lines, rectangles, circles
/// and text.
///
/// ```ignore,picture
/// let mut canvas = Canvas::hires(Color::White, Color::Blue);
/// canvas.fill_rect(100, 50, 120, 100);
/// canvas.set_pen(Pen::Erase);
/// canvas.disc(160, 100, 30); // a hole in it
/// ```
///
/// A multicolor canvas has three colours:
///
/// ```ignore,picture
/// let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Yellow, Color::Green]);
/// // A traffic light; Draw is the first colour, red.
/// for (i, pen) in [Pen::Draw, Pen::Draw2, Pen::Draw3].into_iter().enumerate() {
///     canvas.set_pen(pen);
///     canvas.disc(80, 50 + 45 * i as i16, 20);
/// }
/// canvas.set_pen(Pen::Invert);
/// canvas.fill_rect(60, 25, 40, 140); // all dots turned around
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pen {
    /// The drawing colour. In multicolor the first of the three. A new canvas has this pen.
    Draw,
    /// Multicolor only: the second colour.
    Draw2,
    /// Multicolor only: the third colour.
    Draw3,
    /// The colour of the paper, or the background: what you draw disappears.
    Erase,
    /// Turns each dot around: paper becomes drawing and drawing paper. Draw the same thing twice, and
    /// everything is as before. That is how you move a pointer or a frame over a picture.
    ///
    /// In multicolor the background and the third colour change places, and so do the first and the second.
    Invert,
}

/// A picture you draw yourself: dots, lines, rectangles, circles and text.
///
/// ```ignore
/// let mut canvas = Canvas::hires(Color::White, Color::Blue);
/// canvas.line(0, 0, 319, 199);
/// canvas.circle(160, 100, 80);
/// canvas.text(120, 96, "Hello!");
/// ```
///
/// `x` counts the dots from the left and `y` the lines from the top, both from 0. A hires canvas has
/// 320 x 200 dots, a multicolor one 160 x 200, each twice as wide. Whatever lies outside of the picture just
/// isn't drawn, so things can move in and out at the border.
///
/// How fast is it? These are the cycle counts of its assembly (`asm/draw.s`): a line takes 47 or 48 cycles for each
/// dot, and 68 or 69 where the KERNAL lies over the dots, as at [`PLACE`]; a step to the side or into the next field
/// of 8 x 8 dots costs a little more. Filled shapes are faster: their rows are drawn a byte at a time, 25 cycles
/// for 8 dots (4 in multicolor). [`clear`](Self::clear) takes 41,000 cycles, about two pictures.
///
/// For the main program, not for interrupt handlers. They go on while you draw: for a dot under the KERNAL
/// they wait for less than 40 cycles, for a letter up to three lines of the picture. (For experts: an NMI in just that moment is acknowledged, but
/// doesn't reach your [handler](c64_irq::set_nmi_handler).)
pub struct Canvas {
    /// Where you draw.
    place: VideoLayout,
    /// With `double`: the other one, which is on the screen.
    shown: Option<VideoLayout>,
    multicolor: bool,
    pen: Pen,
}

impl Canvas {
    /// An empty hires picture, 320 x 200 dots, and shows it. You draw with the colour `draw` on `paper`. For two
    /// colours in every field of 8 x 8 dots; [`multicolor`](Self::multicolor) has four, with dots twice as wide.
    ///
    /// It is at [`PLACE`], like the pictures: the dots under the KERNAL, where they cost you nothing, the colours at
    /// $C000. The screen is dark for a moment while it clears the 8,000 bytes of the dots and gives all 1,000 fields
    /// their colours; the border keeps its colour. Draw with the methods of [`Canvas`] from then on.
    ///
    /// Panics if your program, memory from [`mem::claim`](c64_mem::claim) or a `SidTune` is in the way (see
    /// [`PLACE`]).
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::Yellow, Color::Black);
    /// canvas.disc(160, 100, 50); // the sun
    /// ```
    pub fn hires(draw: Color, paper: Color) -> Canvas {
        Canvas::hires_at(PLACE, draw, paper)
    }

    /// Like [`hires`](Self::hires), in another place of the memory. Lines are faster where no ROM
    /// lies over the dots.
    ///
    /// Panics if the place is for text, if the program, memory from [`mem::claim`](c64_mem::claim) or a `SidTune` is
    /// there, or if the dots are at $C000 (then half of them would lie under the chips).
    ///
    /// ```ignore
    /// // For a program that ends below $5C00, 21 KB.
    /// const FAST: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
    /// let mut canvas = Canvas::hires_at(FAST, Color::White, Color::Black);
    /// canvas.line(0, 0, 319, 199);
    /// ```
    pub fn hires_at(place: VideoLayout, draw: Color, paper: Color) -> Canvas {
        Canvas::start(place, false, pair(draw, paper), Color::Black, paper)
    }

    /// An empty multicolor picture, 160 x 200 dots, and shows it. It has a background and three colours to
    /// draw with: [`Pen::Draw`], [`Pen::Draw2`] and [`Pen::Draw3`]. Its dots are twice as wide as high.
    ///
    /// The background is the same for the whole picture (`$D021`). The first two colours are stored for each field
    /// of 4 x 8 dots in the 1,000 bytes at $C000, the third in the colour memory at $D800:
    /// [`set_colors`](Self::set_colors) and [`set_third_color`](Self::set_third_color) change them for some fields.
    /// Otherwise as [`hires`](Self::hires), and it panics in the same cases.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::multicolor(Color::Blue, [Color::Green, Color::Brown, Color::White]);
    /// canvas.fill_rect(0, 150, 160, 50); // a meadow
    /// canvas.set_pen(Pen::Draw2);
    /// canvas.fill_rect(78, 120, 4, 30); // a tree
    /// ```
    pub fn multicolor(background: Color, colors: [Color; 3]) -> Canvas {
        Canvas::multicolor_at(PLACE, background, colors)
    }

    /// Like [`multicolor`](Self::multicolor), in another place, see [`hires_at`](Self::hires_at). It panics in the
    /// same cases as that.
    ///
    /// ```ignore
    /// const FAST: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
    /// let mut canvas = Canvas::multicolor_at(FAST, Color::Black, [Color::Red, Color::Yellow, Color::White]);
    /// canvas.disc(80, 100, 50);
    /// ```
    pub fn multicolor_at(place: VideoLayout, background: Color, colors: [Color; 3]) -> Canvas {
        let [first, second, third] = colors;
        Canvas::start(place, true, pair(first, second), third, background)
    }

    /// Draw into the picture that is on the screen now: a score over a background, for example.
    ///
    /// The dots you draw take the colours of the fields they are in. Hires or multicolor, and the place, are taken
    /// from what the VIC shows now; nothing is cleared.
    ///
    /// Panics if there is text on the screen instead of a picture, and in the cases of
    /// [`hires_at`](Self::hires_at), but not for claimed memory.
    ///
    /// ```ignore
    /// static TOWN: Picture = Picture::new(&[0; 9009]);
    /// TOWN.show();
    /// let mut canvas = Canvas::on_screen();
    /// canvas.text(8, 8, "Level 1");
    /// ```
    pub fn on_screen() -> Canvas {
        assert!(vic::CONTROL1.read().contains(Control1::BITMAP), "Canvas::on_screen: there is text on the screen, not a picture. Show one before, or begin with Canvas::hires");
        let place = VideoLayout::current();
        ready(place);
        Canvas { place, shown: None, multicolor: vic::CONTROL2.read().contains(Control2::MULTICOLOR), pen: Pen::Draw }
    }

    fn start(place: VideoLayout, multicolor: bool, colors: u8, third: Color, background: Color) -> Canvas {
        ready(place);
        not_claimed(place);
        let canvas = Canvas { place, shown: None, multicolor, pen: Pen::Draw };
        dark();
        canvas.clear();
        for at in (0..1000).step_by(40) {
            mem::ram_copy_in(place.screen() + at, &[colors; 40]);
        }
        if multicolor {
            color_ram::fill(third);
        }
        light(if multicolor { Mode::MulticolorBitmap } else { Mode::Bitmap }, place, multicolor.then_some(background as u8));
        canvas
    }

    /// How many dots a line has: 320, or 160 in multicolor.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.line(0, 0, canvas.width() - 1, 0); // up to the right border
    /// ```
    pub const fn width(&self) -> i16 {
        if self.multicolor { 160 } else { 320 }
    }

    /// How many lines the picture has: 200.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.rect(0, 0, canvas.width(), canvas.height()); // a frame around everything
    /// ```
    pub const fn height(&self) -> i16 {
        200
    }

    /// What you draw with from now on, see [`Pen`]. Panics for [`Pen::Draw2`] and [`Pen::Draw3`] on a hires canvas,
    /// which has only one colour to draw with.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.set_pen(Pen::Invert);
    /// canvas.rect(10, 10, 50, 50); // a frame ...
    /// canvas.rect(10, 10, 50, 50); // ... and gone
    /// ```
    pub fn set_pen(&mut self, pen: Pen) {
        assert!(
            self.multicolor || !matches!(pen, Pen::Draw2 | Pen::Draw3),
            "Canvas::set_pen: a hires picture has only one colour to draw with, Pen::Draw. Three are in Canvas::multicolor; or give some fields other colours with set_colors"
        );
        self.pen = pen;
    }

    /// Takes everything away that you have drawn: all 8,000 bytes of the dots become 0, paper or background. The
    /// colours of the fields stay. With [`double`](Self::double) it clears the picture you draw on, not the one that
    /// is on the screen.
    ///
    /// It takes 41,000 cycles, about two pictures (counted in `asm/draw.s`). To move something small, drawing it
    /// again with [`Pen::Erase`] is faster.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.disc(160, 100, 50);
    /// keyboard::wait_key();
    /// canvas.clear();
    /// ```
    pub fn clear(&self) {
        // SAFETY: `ready` has checked the place.
        unsafe { c64_gfx_clear((self.place.chars() >> 8) as u8, 0) }
    }

    /// Draws one dot, with the [`Pen`]. A dot outside of the picture isn't drawn.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// for x in 0..320 {
    ///     canvas.dot(x, 100 + x % 20); // a saw
    /// }
    /// ```
    pub fn dot(&mut self, x: i16, y: i16) {
        if self.inside(x, y) {
            self.select();
            // SAFETY: on the picture.
            unsafe { c64_gfx_dot(x as u16, y as u8) }
        }
    }

    /// What is at this dot? In hires 0 for paper and 1 for a drawn dot; in multicolor 0 for the background and
    /// 1, 2 or 3 for the colours of [`Pen::Draw`], [`Pen::Draw2`] and [`Pen::Draw3`]. 0 outside of the picture.
    ///
    /// For a game that asks whether a shot hits a wall, or a flood fill.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.disc(160, 100, 20);
    /// if canvas.dot_at(150, 95) != 0 {
    ///     canvas.text(0, 0, "Hit!");
    /// }
    /// ```
    pub fn dot_at(&self, x: i16, y: i16) -> u8 {
        if !self.inside(x, y) {
            return 0;
        }
        self.select();
        // SAFETY: on the picture.
        unsafe { c64_gfx_get(x as u16, y as u8) }
    }

    /// Draws a line from one dot to another, both included. Parts outside of the picture aren't drawn, and the
    /// dots that are drawn are the same as if the whole line were there.
    ///
    /// Panics if the line isn't completely on the picture and one of the four numbers is below -8,000 or above 8,000.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// // Rays from the middle of the lower border.
    /// for x in (0..320).step_by(20) {
    ///     canvas.line(160, 199, x, 0);
    /// }
    /// ```
    pub fn line(&mut self, x1: i16, y1: i16, x2: i16, y2: i16) {
        // Always from left to right: so the line has the same dots in both directions.
        let (x1, y1, x2, y2) = if x1 <= x2 { (x1, y1, x2, y2) } else { (x2, y2, x1, y1) };
        let whole = self.inside(x1, y1) && self.inside(x2, y2);
        let near = |v: i16| (-8000..=8000).contains(&v);
        assert!(whole || near(x1) && near(y1) && near(x2) && near(y2), "Canvas::line: this is too far away from the picture. Places are -8000 to 8000");
        let (dx, up) = (x2 - x1, y2 < y1);
        let dy = if up { y1 - y2 } else { y2 - y1 };
        let flat = dx >= dy;
        let (long, short) = if flat { (dx as u16, dy as u16) } else { (dy as u16, dx as u16) };
        let (mut x, mut y, mut e, mut n) = (x1, y1, long / 2, long + 1);
        if !whole {
            // Both directions as steps from the first dot: `across` to the right, `down` up or down.
            let across = steps(x1, false, self.width());
            let down = steps(y1, up, 200);
            let (Some(across), Some(down)) = (across, down) else { return };
            let Some((first, side, rest, dots)) = visible(long, short, if flat { (across, down) } else { (down, across) }) else { return };
            let (a, b) = if flat { (first, side) } else { (side, first) };
            (x, y, e, n) = (x1 + a as i16, if up { y1 - b as i16 } else { y1 + b as i16 }, rest, dots);
        }
        self.select();
        if short < 256 && (flat || long < 256) {
            // SAFETY: these dots are on the picture: both ends, or `visible` has chosen them.
            unsafe {
                if flat {
                    c64_gfx_line_flat(x as u16, y as u8, long, short as u8, up as u8, e, n)
                } else {
                    c64_gfx_line_steep(x as u16, y as u8, short, long as u8, up as u8, e, n)
                }
            }
            return;
        }
        // Much longer than the picture, too long for draw.s: the same steps.
        for _ in 0..n {
            // SAFETY: as above.
            unsafe { c64_gfx_dot(x as u16, y as u8) };
            let side = e < short;
            e = e.wrapping_sub(short);
            if side {
                e = e.wrapping_add(long);
            }
            if flat || side {
                x += 1;
            }
            if !flat || side {
                y += if up { -1 } else { 1 };
            }
        }
    }

    /// Draws the frame of a rectangle: its left upper corner, its width and its height in dots.
    ///
    /// Nothing happens if the width or the height is 0 or less.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.rect(50, 50, 100, 60);
    /// canvas.text(64, 76, "Game over");
    /// ```
    pub fn rect(&mut self, x: i16, y: i16, width: i16, height: i16) {
        if width <= 0 || height <= 0 {
            return;
        }
        let right = x.saturating_add(width - 1);
        let bottom = y.saturating_add(height - 1);
        self.select();
        // Each dot only once, for Pen::Invert.
        self.row(x, y, width);
        if height > 1 {
            self.row(x, bottom, width);
            self.column(x, y.saturating_add(1), bottom - 1);
            if width > 1 {
                self.column(right, y.saturating_add(1), bottom - 1);
            }
        }
    }

    /// Draws a filled rectangle: its left upper corner, its width and its height in dots. This is the fastest way to
    /// fill an area: whole bytes take 25 cycles, so a row of 320 dots takes about 1,000.
    ///
    /// Nothing happens if the width or the height is 0 or less.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// // Bars of a chart.
    /// for (i, height) in [30, 80, 55, 120].into_iter().enumerate() {
    ///     canvas.fill_rect(20 + 40 * i as i16, 180 - height, 30, height);
    /// }
    /// ```
    pub fn fill_rect(&mut self, x: i16, y: i16, width: i16, height: i16) {
        let (right, bottom) = (x.saturating_add(width.max(0)).min(self.width()), y.saturating_add(height.max(0)).min(200));
        let (x, y) = (x.max(0), y.max(0));
        if x < right && y < bottom {
            self.select();
            for y in y as u8..bottom as u8 {
                // SAFETY: on the picture.
                unsafe { c64_gfx_row(x as u16, y, (right - x) as u16) }
            }
        }
    }

    /// Draws a circle around the dot `x`, `y`. The `radius` is in lines; in multicolor, where the dots are
    /// twice as wide, it is half as many dots to the left and right, so that it looks round.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// for radius in (10..100).step_by(10) {
    ///     canvas.circle(160, 100, radius);
    /// }
    /// ```
    pub fn circle(&mut self, x: i16, y: i16, radius: u8) {
        self.round(x, y, radius, false)
    }

    /// Draws a filled circle, like [`circle`](Self::circle).
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::Yellow, Color::Black);
    /// canvas.disc(160, 100, 60);
    /// canvas.set_pen(Pen::Erase);
    /// canvas.disc(140, 85, 8); // the eyes
    /// canvas.disc(180, 85, 8);
    /// ```
    pub fn disc(&mut self, x: i16, y: i16, radius: u8) {
        self.round(x, y, radius, true)
    }

    fn round(&mut self, x: i16, y: i16, radius: u8, filled: bool) {
        let r = radius as i16;
        let multicolor = self.multicolor;
        let dots = |w: i16| if multicolor { w / 2 } else { w };
        self.select();
        let side = dots(r);
        if x >= side && x < self.width() - side && y >= r && y < 200 - r {
            round_inside(x as u16, y as u8, radius, filled, multicolor);
            return;
        }
        // `w`: how far the circle reaches to the side, `dy` lines from the middle: the largest one with
        // w * w + dy * dy <= r * r + r. `over` is the difference; it stays small, and no multiplying is needed.
        let (mut w, mut over) = (r, -r);
        let mut here = side;
        for dy in 0..=r {
            over += 2 * dy + 1;
            while w > 0 && over > 0 {
                over -= 2 * w - 1;
                w -= 1;
            }
            let next = dots(w);
            // The outline reaches to where the next line begins. The last line is a whole row.
            let from = if filled || dy == r { 0 } else { here.min(next + 1) };
            for y in [y.saturating_sub(dy), y.saturating_add(dy)] {
                if from == 0 {
                    self.row(x.saturating_sub(here), y, 2 * here + 1);
                } else {
                    self.row(x.saturating_sub(here), y, here - from + 1);
                    self.row(x.saturating_add(from), y, here - from + 1);
                }
                if dy == 0 {
                    break; // the middle line only once, for Pen::Invert
                }
            }
            here = next;
        }
    }

    /// Writes text, with its left upper corner at any dot. A character has 8 x 8 dots; in multicolor they are
    /// twice as wide, so only 20 fit next to each other.
    ///
    /// You can give it a text, a number, or `format_args!` with both. The letters and signs are those of
    /// `println!`. A new line (`\n`) goes back to `x`, 8 lines further down. Only the dots of the letters are
    /// drawn; what is between them stays.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// let score = 1250;
    /// canvas.text(8, 8, "Hello");
    /// canvas.text(8, 24, score);
    /// canvas.text(8, 40, format_args!("Score: {score}"));
    /// ```
    ///
    /// To write over an old text, take that away first, with [`Pen::Erase`] and
    /// [`fill_rect`](Self::fill_rect).
    pub fn text(&mut self, x: i16, y: i16, text: impl fmt::Display) {
        let mut out = Text { canvas: self, start: x, x, y };
        let _ = write!(out, "{text}");
    }

    fn glyph(&mut self, x: i16, y: i16, code: u8) {
        if x <= -8 || y <= -8 || x >= self.width() || y >= 200 {
            return;
        }
        let shape = CharSet::LowerUpper as u16 + 8 * code as u16;
        // SAFETY: the character ROM, visible in this configuration.
        let shape = mem::with(Config::Char, || unsafe { core::ptr::read_volatile(shape as *const [u8; 8]) });
        if x >= 0 && x <= self.width() - 8 && (0..=192).contains(&y) {
            self.select();
            // SAFETY: the whole letter is on the picture.
            unsafe { c64_gfx_letter(x as u16, y as u8, shape.as_ptr()) }
            return;
        }
        for (y, bits) in (y..).zip(shape) {
            for i in 0..8 {
                if bits & (0x80 >> i) != 0 {
                    self.dot(x + i, y);
                }
            }
        }
    }

    /// Gives some fields other colours. A field has 8 x 8 dots in hires and 4 x 8 in multicolor, so there are 40 in
    /// a row and 25 rows. The first two numbers are the field in the left upper corner, the next two how many
    /// there are to the right and down.
    ///
    /// The colours are: in hires the drawing and the paper, in multicolor [`Pen::Draw`] and [`Pen::Draw2`]. What is
    /// drawn there already changes its colour too, at once. With [`double`](Self::double), both pictures change.
    ///
    /// A field's two colours are one byte of the 1,000 that lie next to the dots (the "screen"): the first colour in
    /// its upper four bits, the second in the lower ones.
    ///
    /// Panics if the fields aren't all on the picture.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Blue);
    /// canvas.text(0, 0, "Score: 100");
    /// canvas.set_colors(0, 0, 40, 1, Color::Black, Color::Yellow); // the first row
    /// ```
    pub fn set_colors(&mut self, column: u8, row: u8, width: u8, height: u8, first: Color, second: Color) {
        let colors = [pair(first, second); 40];
        fields(column, row, width, height, |at, n| {
            for place in [Some(self.place), self.shown].into_iter().flatten() {
                mem::ram_copy_in(place.screen() + at, colors.get(..n).unwrap_or(&[]));
            }
        });
    }

    /// Multicolor only: gives some fields another third colour, the one of [`Pen::Draw3`]. The fields are counted
    /// as in [`set_colors`](Self::set_colors). What is drawn there already changes its colour at once.
    ///
    /// The third colour lies in the colour memory at $D800, of which there is only one: with
    /// [`double`](Self::double), both pictures change.
    ///
    /// Panics on a hires canvas, and if the fields aren't all on the picture.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Green, Color::White]);
    /// canvas.set_third_color(0, 0, 40, 5, Color::Yellow); // the upper 40 lines
    /// ```
    pub fn set_third_color(&mut self, column: u8, row: u8, width: u8, height: u8, color: Color) {
        assert!(self.multicolor, "Canvas::set_third_color: a hires picture has only two colours in a field. Change them with set_colors");
        fields(column, row, width, height, |at, n| {
            for at in at..at + n as u16 {
                color_ram::write(at, color);
            }
        });
    }

    /// For movement without flicker: a second picture, at `second`. From now on you always draw
    /// on the one nobody sees, and [`flip`](Self::flip) shows it.
    ///
    /// Without it, people see how you clear the picture and draw it again, and things flicker. It takes 9 KB more
    /// of the memory; [`SECOND_PLACE`] is the usual place. The new picture is empty and has the same colours.
    ///
    /// Panics if the canvas has two pictures already, if both places overlap, and in the cases of
    /// [`hires_at`](Self::hires_at) for `second`. [`Actor`](crate::Actor)s can't be used together with it.
    ///
    /// ```ignore
    /// let mut canvas = Canvas::hires(Color::White, Color::Black);
    /// canvas.double(gfx::SECOND_PLACE);
    /// for x in 0..270 {
    ///     canvas.clear();
    ///     canvas.rect(x, 80, 50, 40);
    ///     canvas.flip();
    /// }
    /// ```
    pub fn double(&mut self, second: VideoLayout) {
        assert!(self.shown.is_none(), "Canvas::double: this canvas has two pictures already");
        ready(second);
        assert!(!overlaps(self.place, second), "Canvas::double: the two pictures overlap. Take gfx::SECOND_PLACE for the second one");
        not_claimed(second);
        let mut line = [0; 40];
        for at in (0..1000).step_by(40) {
            mem::ram_copy_out(self.place.screen() + at, &mut line);
            mem::ram_copy_in(second.screen() + at, &line);
        }
        mem::set_pictures([Some(self.place), Some(second)]);
        self.shown = Some(core::mem::replace(&mut self.place, second));
        self.clear();
    }

    /// Shows what you have drawn, and goes on with the other picture. That one still has what you drew
    /// the last time but one: begin with [`clear`](Self::clear), or take away only what has moved.
    ///
    /// Waits until the raster beam is below the last line of the screen, then tells the VIC where the other picture
    /// is: so the change is never seen halfway. This waiting also keeps the pace: 50 times per second at most, 60 on
    /// an NTSC C64.
    ///
    /// Panics without [`double`](Self::double).
    ///
    /// ```ignore
    /// let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Yellow, Color::White]);
    /// canvas.double(gfx::SECOND_PLACE);
    /// for radius in 0..60 {
    ///     canvas.clear();
    ///     canvas.disc(80, 100, radius);
    ///     canvas.flip();
    /// }
    /// ```
    pub fn flip(&mut self) {
        let Some(shown) = self.shown else {
            panic!("Canvas::flip: there is only one picture. Call canvas.double(gfx::SECOND_PLACE) once before")
        };
        vic::wait_line(vic::LAST_LINE + 1);
        self.place.apply();
        self.shown = Some(core::mem::replace(&mut self.place, shown));
    }

    #[inline]
    fn inside(&self, x: i16, y: i16) -> bool {
        // As unsigned numbers, negative ones are large.
        (x as u16) < self.width() as u16 && (y as u16) < 200
    }

    /// `n` dots to the right, as far as they are on the picture. After `select`.
    #[inline(never)]
    fn row(&mut self, x: i16, y: i16, n: i16) {
        let end = x.saturating_add(n.max(0)).min(self.width());
        let x = x.max(0);
        if x < end && (0..200).contains(&y) {
            // SAFETY: on the picture.
            unsafe { c64_gfx_row(x as u16, y as u8, (end - x) as u16) }
        }
    }

    /// From line `y1` down to `y2`, as far as that is on the picture. After `select`.
    #[inline(never)]
    fn column(&mut self, x: i16, y1: i16, y2: i16) {
        let (y1, y2) = (y1.max(0), y2.min(199));
        if y1 <= y2 && self.inside(x, y1) {
            // SAFETY: on the picture.
            unsafe { c64_gfx_line_steep(x as u16, y1 as u8, 0, 255, 0, 255, (y2 - y1 + 1) as u16) }
        }
    }

    /// Gets draw.s ready for this canvas and its pen.
    fn select(&self) {
        /// What the tables are for: the pen, and 8 for multicolor. At first for nothing.
        static mut READY: u8 = 0xFF;
        let key = self.pen as u8 | (self.multicolor as u8) << 3;
        let chars = self.place.chars();
        // SAFETY: single-threaded, and not for interrupt handlers (see `Canvas`).
        unsafe {
            c64_gfx_base = (chars >> 8) as u8;
            // Which bit of $01 says that a ROM covers the dots.
            c64_gfx_test = match chars {
                0xE000 => 2,
                0xA000 if mem::current().a000() != Area::Ram => 1,
                _ => 0,
            };
            if READY != key {
                READY = key;
                tables(self.multicolor, self.pen);
            }
        }
    }
}

/// From `at` on, in one direction: the first and the last step that is on the picture, if there is one.
fn steps(at: i16, back: bool, size: i16) -> Option<(u16, u16)> {
    let (first, last) = if back { (at - (size - 1), at) } else { (-at, size - 1 - at) };
    (last >= 0).then_some((first.max(0) as u16, last as u16))
}

/// The part of a line that is on the picture. After `i` steps along the long side there were
///
/// ```text
/// side(i) = (i * short - long / 2) / long, rounded up, at least 0
/// ```
///
/// steps along the short one. `main` and `other` are the first and the last visible step of both. Gives the
/// first visible `i`, its `side`, what is left of the long side there (`e` in draw.s), and how many dots there are.
#[inline(never)]
fn visible(long: u16, short: u16, (main, other): ((u16, u16), (u16, u16))) -> Option<(u16, u16, u16, u16)> {
    let (mut first, mut last) = (main.0, main.1.min(long));
    if other.0 > short {
        return None;
    }
    let other_last = other.1.min(short);
    // In numbers of 16 bits, if they are enough: dividing is the slow part, and much faster with them.
    macro_rules! solve {
        ($t:ty) => {{
            let (l, s) = (long as $t, short as $t);
            let half = l / 2;
            // side(i) >= other.0 and side(i) <= other_last, solved for i.
            if other.0 > 0 {
                first = first.max((((other.0 as $t - 1) * l + half) / s) as u16 + 1);
            }
            if other_last < short {
                last = last.min(((other_last as $t * l + half) / s) as u16);
            }
            if first > last {
                return None;
            }
            let way = first as $t * s;
            let side = if way <= half { 0 } else { (way - half + (l - 1)) / l };
            (side as u16, (half + side * l - way) as u16)
        }};
    }
    // 319 * 199 and half of 319 more are less than 65536; with `other.0` or `other_last` at most 199 too.
    let (side, rest) = if long < 320 && short < 200 { solve!(u16) } else { solve!(u32) };
    Some((first, side, rest, last - first + 1))
}

/// [`Canvas::round`] for a circle that is completely on the picture, so its radius is at most 99: everything but
/// `x` and `over` fits into one byte, and that is several times as fast. After `select`.
#[inline(never)]
fn round_inside(x: u16, y: u8, r: u8, filled: bool, multicolor: bool) {
    let dots = |w: u8| if multicolor { w >> 1 } else { w };
    let (mut w, mut over) = (r, -(r as i16));
    let mut here = dots(r);
    let mut dy = 0;
    loop {
        over += (2 * dy + 1) as i16;
        while over > 0 && w > 0 {
            over -= (2 * w - 1) as i16;
            w -= 1;
        }
        let next = dots(w);
        let from = if filled || dy == r || here == 0 {
            0
        } else if next < here {
            next + 1
        } else {
            here
        };
        // SAFETY: on the picture, see above.
        unsafe {
            let (left, n) = (x - here as u16, if from == 0 { 2 * here + 1 } else { here - from + 1 });
            c64_gfx_row(left, y - dy, n as u16);
            if dy != 0 {
                c64_gfx_row(left, y + dy, n as u16);
            }
            if from != 0 {
                let right = x + from as u16;
                c64_gfx_row(right, y - dy, n as u16);
                if dy != 0 {
                    c64_gfx_row(right, y + dy, n as u16);
                }
            }
        }
        if dy == r {
            return;
        }
        dy += 1;
        here = next;
    }
}

/// Whether one can draw there. Also gets the NMI handler ready that is needed while a dot is read from under
/// the KERNAL.
fn ready(place: VideoLayout) {
    check(place);
    assert!(
        place.chars() != 0xC000,
        "Canvas: at $C000 half of the dots would lie under the chips, where the processor doesn't reach them quickly. Take $2000, $4000, $6000, $A000 or $E000"
    );
    mem::check_target(place.chars(), 8000);
    mem::check_target(place.screen(), 1000);
    mem::with(Config::Io, || {});
}

fn not_claimed(place: VideoLayout) {
    assert!(
        !mem::is_claimed(place.chars(), 8000) && !mem::is_claimed(place.screen(), 1000),
        "Canvas: mem::claim has given the memory for this picture away already. Claim less, or take another place"
    );
}

/// Calls `f` for each row of fields, with its first one and how many there are.
fn fields(column: u8, row: u8, width: u8, height: u8, f: impl Fn(u16, usize)) {
    assert!(column as u16 + width as u16 <= 40, "Canvas: these fields go over the right border. There are 40 in a row, counted from 0");
    assert!(row as u16 + height as u16 <= 25, "Canvas: these fields go over the lower border. There are 25 rows, counted from 0");
    for row in row..row + height {
        f(row as u16 * 40 + column as u16, width as usize);
    }
}

/// Fills the tables of draw.s: see there.
#[inline(never)]
fn tables(multicolor: bool, pen: Pen) {
    let (dots, first, step) = if multicolor { (4, 0xC0, 2) } else { (8, 0x80, 1) };
    // The bits the dots get, for a whole byte.
    let bits: u8 = match pen {
        Pen::Draw if multicolor => 0x55,
        Pen::Draw2 => 0xAA,
        Pen::Draw | Pen::Draw3 | Pen::Invert => 0xFF,
        Pen::Erase => 0,
    };
    let set = |p: usize, mask: u8| {
        let (or, xor) = if pen == Pen::Invert { (0, mask) } else { (mask, mask & !bits) };
        // SAFETY: p is 0 to 8; single-threaded.
        unsafe {
            (&raw mut c64_gfx_or).cast::<u8>().add(p).write(or);
            (&raw mut c64_gfx_xor).cast::<u8>().add(p).write(xor);
        }
    };
    let (mut mask, mut left) = (first, 0xFFu8);
    for p in 0..dots {
        set(p, mask);
        // SAFETY: as above.
        unsafe { (&raw mut c64_gfx_left).cast::<u8>().add(p).write(left) };
        left &= !mask;
        mask >>= step;
    }
    set(8, 0xFF);
    // SAFETY: as above.
    unsafe {
        (&raw mut c64_gfx_left).cast::<u8>().add(dots).write(0);
        c64_gfx_dots = dots as u8;
    }
}

const fn pair(first: Color, second: Color) -> u8 {
    (first as u8) << 4 | second as u8
}

/// Where the next character of [`Canvas::text`] goes.
struct Text<'a> {
    canvas: &'a mut Canvas,
    start: i16,
    x: i16,
    y: i16,
}

impl Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        use c64_sys::screen_codes::{ascii, special};
        for (i, &c) in s.as_bytes().iter().enumerate() {
            let code = match c {
                b'\n' => {
                    self.x = self.start;
                    self.y = self.y.saturating_add(8);
                    continue;
                }
                0..=0x7F => ascii(c, false),
                0x80..=0xBF => continue, // the rest of the character before
                _ => special(s.as_bytes().get(i..).unwrap_or(&[])),
            };
            self.canvas.glyph(self.x, self.y, code);
            self.x = self.x.saturating_add(8);
        }
        Ok(())
    }
}
