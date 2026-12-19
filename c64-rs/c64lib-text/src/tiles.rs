//! Maps made of tiles: worlds much bigger than the screen, through which you can scroll smoothly
//! in all directions.
//!
//! The screen of the C64 has 1,000 characters. A world of 10 × 10 screens would need 100,000 of
//! them, more than the whole memory. So games build it from **tiles**: small pictures of 2 × 2
//! characters (16 × 16 dots), like a piece of water, a wall or half a tree. The **map** only says
//! which tile is where, one byte for each.
//!
//! You need three things: the [`Tiles`] (what each tile looks like), a [`Map`] (which tile is
//! where), and a [`View`], which shows a part of the map on the screen and moves it.
//! [`map_from_text`] lets you draw the map as text, and `shape::tile` the characters of a tile.
//!
//! ```ignore
//! // A tile is four characters and a colour. These are from the built-in character set.
//! const GRASS: Tile = Tile::new([b'.', b' ', b' ', b'.'], Color::Green);
//! const WATER: Tile = Tile::new([b'-', b' ', b' ', b'-'], Color::LightBlue);
//! const WALL: Tile = Tile::new([b'#'; 4], Color::Brown);
//! static TILES: Tiles<3> = Tiles::new([GRASS, WATER, WALL]);
//!
//! // The map as text: one sign for each tile, in the order of TILES.
//! static WORLD: [[u8; 24]; 14] = tiles::map_from_text(".~#", [
//!     "########################",
//!     "#......................#",
//!     "#...####......~~~......#",
//!     "#...#..#.....~~~~~.....#",
//!     "#...#.......~~~~~~~....#",
//!     "#...#..#.....~~~~~.....#",
//!     "#...####......~~~......#",
//!     "#......................#",
//!     "#......................#",
//!     "#...~~.................#",
//!     "#..~~~~.......######...#",
//!     "#...~~........#........#",
//!     "#.............######...#",
//!     "########################",
//! ]);
//!
//! // Two screens: one is shown while the other is prepared.
//! const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
//! mem::copy_char_rom(mem::CharSet::LowerUpper, 0xE000);
//! let mut view = View::new(Map::new(&WORLD), &TILES, SCREENS);
//!
//! let (mut x, mut y) = (0, 0); // the top left corner of what we see, in dots
//! view.draw(x, y);
//! loop {
//!     let stick = joystick::port2();
//!     if stick.right() { x += 2 }
//!     if stick.left() { x = x.saturating_sub(2) }
//!     if stick.down() { y += 2 }
//!     if stick.up() { y = y.saturating_sub(2) }
//!     view.scroll_to(x, y); // waits for the next picture
//!     (x, y) = view.position(); // not further than the map goes
//! }
//! ```
//!
//! The example `world_map` is a complete program with tiles of its own, and `side_scroller` has
//! two rows with the score that stand still.
//!
//! # How it works
//!
//! The VIC can move its picture by up to 7 dots. For more, all characters have to move by one
//! place, and their colours with them. The characters move on a second screen, which nobody sees
//! yet. But there is only one memory for colours, so they must move between two pictures, and
//! 1,000 bytes are too many for that. The way out is c64lib's: both halves of a tile have the same
//! colour, so only every second place changes. [`View`] does that from the top to the bottom,
//! always ahead of the raster beam. The characters for the next step it prepares while it waits
//! for the beam, in the direction in which the map is moving. The whole story, with the cycles
//! measured and a comparison with AGSP (`c64::fx::agsp`): `docs/sdk/en/effects/scrolling.md`.
//!
//! What it takes: two screens of 1,000 bytes and the characters they use, in the 16 KB that the
//! VIC sees; the map, one byte per tile; 5 bytes for each kind of tile; and much of the
//! processor's time while the map moves ([`View::scroll_to`] has the numbers).

use c64_irq as irq;
use c64_mem::{Area, VideoLayout, ZeroPage};
use c64_sys::color_ram;
use c64_sys::vic::{self, Color, Control1, Control2};

unsafe extern "C" {
    fn c64lib_tiles_copy(to: *mut u8, from: *const u8, quarter: u8);
    fn c64lib_tiles_row(to: *mut u8, from: *const u8);
    fn c64lib_tiles_sides(to: *mut u8, from: *const u8, eights: u8);
    fn c64lib_tiles_column(to: *mut u8, from: *const u8, n: u8);
    fn c64lib_tiles_product(a: u8, b: u8) -> u16;
    fn c64lib_tiles_line(step: u8, tiles: u8, cells: *const u8, first: *const u8, second: *const u8, colors: *const Color, more: u8, at: u8);
    fn c64lib_tiles_colors(rows: u8, new_row: u8, offset: u16, full: u8, side: u8, dx: u8, edge: u8, row: *const u8, column: *const u8);
    /// What `c64lib_tiles_line` has fetched: characters and colours.
    static c64lib_tiles_chars: [u8; 80];
    static c64lib_tiles_hues: [u8; 80];
}

/// Where in these two a column and a row begin: up to 26 and 42 places.
const COLUMN_AT: u8 = 0;
const ROW_AT: u8 = 32;

/// The address of place `at` in the buffers.
fn chars(at: u8) -> *const u8 {
    (&raw const c64lib_tiles_chars).cast::<u8>().wrapping_add(at as usize)
}
fn hues(at: u8) -> *const u8 {
    (&raw const c64lib_tiles_hues).cast::<u8>().wrapping_add(at as usize)
}

const COLUMNS: u8 = 40;
const ROWS: u8 = 25;

/// A picture of 2 × 2 characters in one colour. A map is made of them.
///
/// The four characters come from the character set the [`View`]'s screens use: the built-in
/// ones, or characters of your own drawn with `shape::tile`. The colour is that of all four
/// places in the colour RAM. One colour per tile is the price of fast scrolling (see the
/// [module's documentation](crate::tiles)). Put the tiles of a map together in [`Tiles`].
///
/// ```ignore
/// // The four corners of a frame, from the built-in characters: a window.
/// const WINDOW: Tile = Tile::new([0x70, 0x6E, 0x6D, 0x7D], Color::Yellow);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tile {
    chars: [u8; 4],
    color: Color,
}

impl Tile {
    /// A tile of these four characters, in this colour. `chars` are the codes of the characters
    /// in the character set (screen codes, not PETSCII): top left, top right, bottom left, bottom
    /// right. [`Tile::four`] is shorter for four characters that follow each other.
    ///
    /// ```ignore
    /// const DOOR: Tile = Tile::new(screen::codes("()[]", 0), Color::Brown);
    /// ```
    pub const fn new(chars: [u8; 4], color: Color) -> Tile {
        Tile { chars, color }
    }

    /// A tile whose four characters follow each other: `first` is top left, then top right, bottom
    /// left and bottom right. `shape::tile` draws them in this order, so its 32 bytes copied to
    /// character `first` of your set are this tile.
    ///
    /// Panics if `first` is above 252: there would be no room for the other three. In a `const`
    /// or `static` the program then doesn't compile.
    ///
    /// ```ignore
    /// static TREE: [u8; 32] = shape::tile([
    ///     "......####......",
    ///     "....########....",
    ///     "...##########...",
    ///     "..############..",
    ///     "..############..",
    ///     ".##############.",
    ///     ".##############.",
    ///     ".##############.",
    ///     "..############..",
    ///     "...##########...",
    ///     ".....######.....",
    ///     ".......##.......",
    ///     ".......##.......",
    ///     ".......##.......",
    ///     "......####......",
    ///     "................",
    /// ]);
    /// const CHARS: u16 = 0xE000; // where our character set is
    /// mem::ram_copy_in(CHARS + 8 * 128, &TREE); // characters 128 to 131
    /// static TILES: Tiles<1> = Tiles::new([Tile::four(128, Color::Green)]);
    /// ```
    pub const fn four(first: u8, color: Color) -> Tile {
        assert!(first <= 252, "Tile::four: the tile needs four characters, so the first one can be 252 at most");
        Tile::new([first, first + 1, first + 2, first + 3], color)
    }
}

/// All the tiles of a map. The first one has the number 0; the map's bytes are these numbers.
///
/// It keeps the tiles sorted for the 6502: one table of 256 at most for each corner and one for
/// the colours, so that the assembly finds a tile's character with its number as it is. That is
/// 5 bytes for each tile. Make it in a `static` with [`Tiles::new`], and give it to
/// [`View::new`].
///
/// ```ignore
/// static TILES: Tiles<2> = Tiles::new([
///     Tile::new([b' '; 4], Color::Black), // 0: nothing
///     Tile::new([b'*'; 4], Color::White), // 1: stars
/// ]);
/// ```
pub struct Tiles<const N: usize> {
    // One table for each corner: the 6502 can look into it with the tile's number as it is.
    chars: [[u8; N]; 4],
    colors: [Color; N],
}

impl<const N: usize> Tiles<N> {
    /// The tiles of a map, 1 to 256 of them; tile 0 is the first. Write it into a `static`: then
    /// it is done when the program is compiled, and costs nothing on the C64.
    ///
    /// `N` of 0 or more than 256 doesn't compile, wherever you call it.
    ///
    /// ```ignore
    /// static TILES: Tiles<1> = Tiles::new([Tile::four(128, Color::Red)]);
    /// ```
    pub const fn new(tiles: [Tile; N]) -> Tiles<N> {
        const { assert!(N > 0 && N <= 256, "Tiles::new: a map can have 1 to 256 different tiles") };
        let mut t = Tiles { chars: [[0; N]; 4], colors: [Color::Black; N] };
        let mut n = 0;
        while n < N {
            let mut corner = 0;
            while corner < 4 {
                t.chars[corner][n] = tiles[n].chars[corner];
                corner += 1;
            }
            t.colors[n] = tiles[n].color;
            n += 1;
        }
        t
    }
}

/// Which tile is where: rows of numbers, one byte for each tile, as they are in your `static`.
/// The numbers count in the [`Tiles`] of the [`View`]; [`map_from_text`] makes them from text. A
/// `Map` only points at the rows and knows their size, so it is small and can be copied.
///
/// ```ignore
/// static CELLS: [[u8; 4]; 2] = [
///     [0, 0, 1, 0],
///     [2, 2, 2, 2],
/// ];
/// let map = Map::new(&CELLS);
/// assert_eq!(map.tile(2, 0), 1); // column 2 of row 0
/// ```
#[derive(Clone, Copy)]
pub struct Map {
    cells: &'static [u8],
    columns: u8,
    rows: u8,
}

impl Map {
    /// A map from its rows: up to 255 rows of up to 255 tiles. [`map_from_text`] makes the rows
    /// from text. The rows must stay as long as the program runs (`&'static`), so put them into a
    /// `static`: the map is read from there while the view scrolls.
    ///
    /// The screen shows 19 × 12 tiles. Where a map is smaller, the tiles at its right and lower
    /// edge are repeated.
    ///
    /// A map without columns or rows, or with more than 255 of them, doesn't compile, wherever you
    /// call it.
    ///
    /// ```ignore
    /// static CELLS: [[u8; 100]; 12] = [[0; 100]; 12]; // five screens wide, nothing in it yet
    /// let map = Map::new(&CELLS);
    /// ```
    pub const fn new<const W: usize, const H: usize>(cells: &'static [[u8; W]; H]) -> Map {
        const { assert!(W > 0 && W <= 255 && H > 0 && H <= 255, "Map::new: a map has 1 to 255 columns and 1 to 255 rows") };
        Map { cells: cells.as_flattened(), columns: W as u8, rows: H as u8 }
    }

    /// How many tiles the map is wide: `W` of [`Map::new`]. In dots that is 16 times as many.
    ///
    /// ```ignore
    /// static CELLS: [[u8; 100]; 12] = [[0; 100]; 12];
    /// assert_eq!(Map::new(&CELLS).columns(), 100);
    /// ```
    pub const fn columns(&self) -> u8 {
        self.columns
    }

    /// How many tiles the map is high: `H` of [`Map::new`]. In dots that is 16 times as many.
    ///
    /// ```ignore
    /// static CELLS: [[u8; 100]; 12] = [[0; 100]; 12];
    /// assert_eq!(Map::new(&CELLS).rows(), 12);
    /// ```
    pub const fn rows(&self) -> u8 {
        self.rows
    }

    /// The number of the tile in this column and row, both counted in tiles from 0. Outside of the
    /// map you get the nearest one at its edge, as the [`View`] shows it. For a place in dots,
    /// see [`tile_at`](Map::tile_at).
    ///
    /// ```ignore
    /// static CELLS: [[u8; 3]; 2] = [[0, 1, 2], [3, 4, 5]];
    /// let map = Map::new(&CELLS);
    /// assert_eq!(map.tile(1, 1), 4);
    /// assert_eq!(map.tile(99, 0), 2);
    /// ```
    pub fn tile(&self, column: u8, row: u8) -> u8 {
        self.at(self.nearest(column as u16, row as u16))
    }

    /// The tile at a place in dots, counted from the map's top left corner, in the same numbers as
    /// [`View::position`] and [`View::sprite_pos`]. This is how a figure finds out what it stands
    /// on, or whether a wall is in the way. Outside of the map you get the nearest tile at its edge.
    ///
    /// ```ignore
    /// const WALL: u8 = 2;
    /// static CELLS: [[u8; 3]; 1] = [[0, 0, WALL]];
    /// let map = Map::new(&CELLS);
    /// let (mut x, y) = (29, 8); // the figure
    /// if map.tile_at(x + 2, y) != WALL {
    ///     x += 2; // it can go on to the right
    /// }
    /// ```
    pub fn tile_at(&self, x: u16, y: u16) -> u8 {
        self.at(self.nearest(x / 16, y / 16))
    }

    /// The column and row, or the last ones of the map.
    fn nearest(&self, column: u16, row: u16) -> (u8, u8) {
        (column.min(self.columns as u16 - 1) as u8, row.min(self.rows as u16 - 1) as u8)
    }

    fn at(&self, (column, row): (u8, u8)) -> u8 {
        let at = row as u16 * self.columns as u16 + column as u16;
        self.cells.get(at as usize).copied().unwrap_or(0)
    }
}

/// Makes a map from text, so that you can see it in your program. Every sign stands for a tile:
/// the first one in `signs` for tile 0, the next one for tile 1, and so on.
///
/// Write it into a `static`: then it is done when the program is compiled, and a mistake in the
/// text is found there. Each sign is one byte, so use ASCII signs. `W` and `H`, the size of the
/// map, come from the type of the `static`.
///
/// Panics if `signs` has more than 256 signs, if a row doesn't have `W` signs, or if the text
/// has a sign that isn't in `signs`. In a `static` or `const` the program then doesn't compile.
///
/// ```ignore
/// // . is tile 0 (grass), ~ is 1 (water), T is 2 (a tree)
/// static ISLAND: [[u8; 7]; 4] = tiles::map_from_text(".~T", [
///     "~~~~~~~",
///     "~~.T.~~",
///     "~.TT..~",
///     "~~~~~~~",
/// ]);
/// assert_eq!(ISLAND[1], [1, 1, 0, 2, 0, 1, 1]);
/// ```
pub const fn map_from_text<const W: usize, const H: usize>(signs: &str, rows: [&str; H]) -> [[u8; W]; H] {
    let signs = signs.as_bytes();
    assert!(signs.len() <= 256, "tiles::map_from_text: 256 signs at most");
    let mut map = [[0; W]; H];
    let mut r = 0;
    while r < H {
        let row = rows[r].as_bytes();
        assert!(row.len() == W, "tiles::map_from_text: a row of the map has too many or too few signs");
        let mut c = 0;
        while c < W {
            let mut n = 0;
            while n < signs.len() && signs[n] != row[c] {
                n += 1;
            }
            assert!(n < signs.len(), "tiles::map_from_text: the map has a sign that is not in `signs`");
            map[r][c] = n as u8;
            c += 1;
        }
        r += 1;
    }
    map
}

/// The fine scrolling for [`show_map`].
static FINE_X: ZeroPage<u8> = ZeroPage::new(0);

/// For a [`View`] with a panel: the interrupt function that moves the map. It belongs to a raster
/// line above the screen, in a table for `irq::set_rasters`, together with [`show_panel`]. See
/// [`View::with_panel`].
///
/// It writes `$D016`: the fine scrolling to the side that the view wants now, and 38 columns,
/// so that the border hides the column where new characters appear.
///
/// ```ignore
/// static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(206, tiles::show_panel)];
/// irq::set_rasters(&TABLE);
/// ```
pub extern "C" fn show_map() {
    vic::CONTROL2.modify(|c| (c - Control2::XSCROLL - Control2::COLS40) | Control2::from_bits_retain(FINE_X.get()));
}

/// For a [`View`] with a panel: the interrupt function that lets the panel stand still. It belongs
/// to a raster line at the end of the map, a few lines before the panel's first one, in a table
/// for `irq::set_rasters` with [`show_map`]. See [`View::with_panel`].
///
/// It writes `$D016`: no fine scrolling and 40 columns, so the panel stands still and is whole.
///
/// ```ignore
/// const MAP_ROWS: u16 = 20;
/// const END: u16 = vic::FIRST_LINE + 8 * MAP_ROWS;
/// static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(END - 5, tiles::show_panel)];
/// irq::set_rasters(&TABLE);
/// ```
pub extern "C" fn show_panel() {
    vic::CONTROL2.modify(|c| (c - Control2::XSCROLL) | Control2::COLS40);
}

/// Shows a part of a [`Map`] and scrolls it.
///
/// Places are counted in dots from the map's top left corner. The screen shows 304 × 192 of them:
/// for smooth scrolling the VIC hides the column and the row where new characters appear (38
/// columns and 24 rows instead of 40 and 25).
///
/// The view owns two screens and the colour RAM while it runs: [`View::new`] makes it,
/// [`draw`](View::draw) shows the first picture, [`scroll_to`](View::scroll_to) moves it once per
/// picture, and [`leave`](View::leave) gives the usual screen back. [`with_panel`](View::with_panel)
/// keeps rows at the bottom for points and lives. How it works, and what it costs: the
/// [module's documentation](crate::tiles).
///
/// ```ignore
/// static TILES: Tiles<2> = Tiles::new([Tile::new([b' '; 4], Color::Black), Tile::new([b'*'; 4], Color::White)]);
/// static CELLS: [[u8; 40]; 25] = [[1; 40]; 25];
/// const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
/// mem::copy_char_rom(mem::CharSet::LowerUpper, 0xE000);
/// let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
/// view.draw(0, 0);
/// for x in 0..300 {
///     view.scroll_to(x, 0);
/// }
/// view.leave();
/// ```
pub struct View<const N: usize> {
    map: Map,
    tiles: &'static Tiles<N>,
    /// The first one is the one we see.
    screens: [VideoLayout; 2],
    /// Rows of characters; below them is the panel.
    rows: u8,
    /// The raster line where the beam has left the map.
    end: u8,
    /// The last place to which the map can scroll.
    last: (u16, u16),
    x: u16,
    y: u16,
    /// What the second screen is being prepared for (column and row of characters), and how many
    /// of the `PARTS` are done.
    next: (u16, u16),
    done: u8,
    /// The raster beam has been in the map since the last change.
    was_in_map: bool,
}

/// The work for the second screen: two halves, the new column, the new row.
const PARTS: u8 = 4;
/// Raster lines that one of them takes at most: up to 7,400 cycles, with the VIC and the
/// KERNAL's interrupt in between.
const PART_LINES: u16 = 120;
/// Up to this line there is time to move the colours: a diagonal step takes 235 lines on an NTSC
/// C64, and the beam draws the last row from line 243 on.
const TOP: u16 = 8;

impl<const N: usize> View<N> {
    /// A view of `map` on two screens: one is shown while the view prepares the other. Both must
    /// use the same characters; `$C000` and `$C400` are good places, see [`VideoLayout`]. It shows
    /// nothing before [`draw`](View::draw), and it looks at every byte of the map once, to check
    /// it.
    ///
    /// Panics if the map has a tile that is not in `tiles`, if the two screens use different
    /// characters, if both are the same screen, or if one of them is at `$E000` (moving the map
    /// reads up to 41 bytes before a screen, and before `$E000` are the chips; take `$E400`).
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
    /// const CHARS: u16 = 0xE000;
    /// const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, CHARS), VideoLayout::text(0xC400, CHARS)];
    /// let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
    /// ```
    pub fn new(map: Map, tiles: &'static Tiles<N>, screens: [VideoLayout; 2]) -> View<N> {
        let [a, b] = screens;
        assert!(a.chars() == b.chars(), "tiles::View: both screens must use the same characters");
        assert!(a.screen() != b.screen(), "tiles::View: it needs two different screens");
        // Moving the map reads up to 41 bytes before the screen; before $E000 are the chips.
        assert!(a.screen() != 0xE000 && b.screen() != 0xE000, "tiles::View: no screen at $E000, take $E400");
        assert!(map.cells.iter().all(|&t| (t as usize) < N), "tiles::View: the map has a tile that is not in `tiles`");
        // 248: the last line in which the VIC can fetch characters is behind us.
        let mut view = View { map, tiles, screens, rows: ROWS, end: 248, last: (0, 0), x: 0, y: 0, next: (0, 0), done: PARTS, was_in_map: false };
        view.set_last();
        view
    }

    /// Leaves the lowest `rows` rows of the screen (1–24) to you, for points and lives. They
    /// stand still while the map above scrolls, and `println!` works there. Call it right after
    /// [`View::new`], before [`draw`](View::draw).
    ///
    /// The map then scrolls smoothly to the left and right only; up and down it goes in steps of
    /// 8 dots, and [`position`](View::position) rounds `y` down to them. The screen keeps all 25
    /// rows. And it needs two raster interrupts, [`show_map`] and [`show_panel`]: the fine scrolling
    /// to the side must change where the map ends. The example `side_scroller` is a complete
    /// program.
    ///
    /// Panics if `rows` is 0 or more than 24.
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 12] = [[0; 40]; 12];
    /// # const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
    /// const PANEL: u8 = 3;
    /// const END: u16 = vic::FIRST_LINE + 8 * (25 - PANEL) as u16; // the line where the map ends
    /// static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(END - 5, tiles::show_panel)];
    ///
    /// SCREENS[0].apply();
    /// screen::clear();
    /// screen::move_to(0, 23);
    /// print!("Score: 0");
    /// let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS).with_panel(PANEL);
    /// view.draw(0, 0);
    /// irq::set_rasters(&TABLE);
    /// ```
    pub fn with_panel(mut self, rows: u8) -> View<N> {
        assert!(rows > 0 && rows < ROWS, "View::with_panel: the panel has 1 to 24 rows");
        self.rows = ROWS - rows;
        self.end = vic::FIRST_LINE as u8 + 8 * self.rows;
        self.set_last();
        self
    }

    /// The place in the top left corner of what we see, in dots from the map's corner: where
    /// [`draw`](View::draw) or [`scroll_to`](View::scroll_to) put it. That is the place you asked
    /// for, or the nearest one where the map still fills the screen; with a panel `y` is a
    /// multiple of 8.
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
    /// # const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
    /// let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
    /// view.draw(9999, 0);
    /// assert_eq!(view.position(), (40 * 16 - 304, 0)); // the map ends there
    /// ```
    pub fn position(&self) -> (u16, u16) {
        (self.x, self.y)
    }

    /// Where a sprite must be to stand at this place of the map, for `vic::set_sprite_pos`; `None`
    /// if nothing of it would be on the screen. `x` and `y` are the sprite's top left corner, in
    /// dots of the map, as for [`Map::tile_at`].
    ///
    /// Sprites don't scroll with the screen: call it again after every
    /// [`scroll_to`](View::scroll_to), and move the sprite. A sprite that is only partly on the
    /// screen is shown partly: the VIC's border covers the rest. It only calculates.
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
    /// # const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
    /// # let view = View::new(Map::new(&CELLS), &TILES, SCREENS);
    /// // A monster that lives at (400, 120) of the map.
    /// match view.sprite_pos(400, 120) {
    ///     Some((x, y)) => {
    ///         vic::set_sprite_pos(Sprite::S1, x, y);
    ///         vic::SPRITE_ENABLE.modify(|on| on | vic::Sprites::S1);
    ///     }
    ///     None => vic::SPRITE_ENABLE.modify(|on| on - vic::Sprites::S1),
    /// }
    /// ```
    pub fn sprite_pos(&self, x: u16, y: u16) -> Option<(u16, u8)> {
        let (w, h) = self.size();
        // Counted from 24 dots to the left and 21 above: no negative numbers.
        let x = (x + 24).checked_sub(self.x)?;
        let y = (y + 21).checked_sub(self.y)?;
        if x == 0 || y == 0 || x >= w + 24 || y >= h + 21 {
            return None;
        }
        // The first dot we see is at x = 31 and in line 55 (with a panel 51); a sprite appears
        // one line below its Y.
        let top = if self.rows == ROWS { 54 } else { 50 };
        Some((x + 31 - 24, (y + top - 21) as u8))
    }

    /// How many dots we see.
    fn size(&self) -> (u16, u16) {
        (304, if self.rows == ROWS { 192 } else { self.rows as u16 * 8 })
    }

    fn set_last(&mut self) {
        let (w, h) = self.size();
        self.last = ((self.map.columns as u16 * 16).saturating_sub(w), (self.map.rows as u16 * 16).saturating_sub(h));
    }

    /// The nearest place where the map fills the screen.
    fn inside(&self, x: u16, y: u16) -> (u16, u16) {
        let (x, y) = (x.min(self.last.0), y.min(self.last.1));
        (x, if self.rows == ROWS { y } else { y & !7 })
    }

    /// Draws everything, with `x` and `y` (in dots) in the top left corner; not further than the
    /// map goes. This is for the beginning and for jumps: the screen is dark while it draws (the
    /// VIC's display is switched off in `$D011`), then the view shows the screen it drew and sets
    /// the fine scrolling. It writes the characters and colours of every row of the map (all 1,000
    /// without a panel), and the view forgets what it had prepared. [`scroll_to`](View::scroll_to)
    /// calls it, too, for a jump of more than 8 dots.
    ///
    /// Panics if one of the screens would write over the program, its stack, what it keeps under
    /// the KERNAL or the first 512 bytes of memory, or if a screen is at `$D000` or above while the
    /// processor sees the KERNAL ROM at `$E000` instead of the RAM there
    /// (`mem::prepare!(mem::Config::Io)` takes the ROM away).
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
    /// # const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
    /// let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
    /// view.draw(5 * 16, 2 * 16); // column 5 and row 2 of the map
    /// ```
    #[inline(never)]
    pub fn draw(&mut self, x: u16, y: u16) {
        for s in self.screens {
            let s = s.screen();
            c64_mem::check_target(s, 1000);
            let visible = s < 0xD000 || c64_mem::current().e000() == Area::Ram;
            assert!(visible, "tiles::View: the processor can't see a screen at $E400-$FFFF without mem::prepare!(mem::Config::Io)");
        }
        (self.x, self.y) = self.inside(x, y);
        self.forget();
        irq::modify_control1(|c| c - Control1::DISPLAY_ON);
        let (column, row) = (self.x / 8, self.y / 8);
        let mut at = 0;
        for r in 0..self.rows {
            let from = self.fetch_row(column, row + r as u16);
            // SAFETY: a row of the screen, which was checked above, and of the colour RAM.
            unsafe {
                c64lib_tiles_row((self.screens[0].screen() + at) as *mut u8, chars(from));
                c64lib_tiles_row((color_ram::BASE + at) as *mut u8, hues(from));
            }
            at += COLUMNS as u16;
        }
        self.screens[0].apply();
        self.scroll_fine();
        irq::modify_control1(|c| c | Control1::DISPLAY_ON);
    }

    /// Moves the view to this place (in dots, not further than the map goes) in the next picture.
    /// Call it once per picture: it waits until the raster beam has left the map, so a loop with
    /// it runs 50 times per second (60 on an NTSC C64). Call [`draw`](View::draw) once before
    /// the first `scroll_to`.
    ///
    /// Up to 8 dots in each direction it scrolls. Further away it draws everything anew, like
    /// [`draw`](View::draw), and panics where that one does.
    ///
    /// Within the same 8 dots only the VIC's fine scrolling changes. At the 8th dot the view
    /// swaps the screens (`$D018`) and moves the colours, row by row from the top, ahead of the
    /// raster beam. While it waits for the beam, it moves the characters onto the hidden screen,
    /// in four parts, for the place where the movement leads. Measured in x64sc with the screen
    /// off (ADR 0047; a PAL picture has 19,656 cycles):
    ///
    /// | | cycles |
    /// |---|---|
    /// | 1,000 characters to the other screen, spread over the pictures before the step | 11,248 |
    /// | colours to the side, without the new column | 6,491 |
    /// | colours up or down | 8,970 |
    /// | colours diagonally | 13,704 |
    ///
    /// Moving 1,000 characters and their colours is hard work for a C64. This is how fast it can go
    /// with a new place in every picture (measured by the test `machine_tiles`):
    ///
    /// | | PAL | NTSC |
    /// |---|---|---|
    /// | left, right, up or down | 4 dots | 2 dots |
    /// | diagonally | 2 dots | about every eighth picture is shown twice |
    ///
    /// Faster movement works, too, with fewer pictures per second. Your own code needs time as
    /// well: at 2 dots to the side on a PAL C64 there is plenty of it, at the limits in this table
    /// almost none. On an NTSC C64 the lowest rows can get their colours one picture late when the
    /// map moves diagonally.
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
    /// # const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
    /// # let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
    /// view.draw(0, 0);
    /// for step in 0..100 {
    ///     view.scroll_to(step * 2, step); // down to the right
    /// }
    /// ```
    // Not inlined: in a big function the compiler keeps everything on the stack.
    #[inline(never)]
    pub fn scroll_to(&mut self, x: u16, y: u16) {
        self.was_in_map |= !self.beam_is_away();
        let (x, y) = self.inside(x, y);
        if x.abs_diff(self.x) > 8 || y.abs_diff(self.y) > 8 {
            return self.draw(x, y);
        }
        let (column, row) = (self.x / 8, self.y / 8);
        let (new_column, new_row) = (x / 8, y / 8);
        if (new_column, new_row) == (column, row) {
            let speed = (x.wrapping_sub(self.x) as i16, y.wrapping_sub(self.y) as i16);
            (self.x, self.y) = (x, y);
            // First what is due: thinking takes 30 raster lines.
            if !(self.was_in_map && self.beam_is_away()) {
                self.look_ahead(speed);
            }
            self.wait();
            return self.scroll_fine();
        }

        // What isn't ready yet.
        self.aim(new_column, new_row);
        while self.done < PARTS {
            self.prepare();
            self.was_in_map |= !self.beam_is_away();
        }
        if self.rows < ROWS {
            // The panel comes last: you may have printed something.
            let map_size = self.rows as u16 * COLUMNS as u16;
            let [from, to] = [0, 1].map(|n: usize| self.screens[n].screen() + map_size);
            // SAFETY: the rest of our two screens.
            unsafe { c64lib_tiles_copy(to as *mut u8, from as *const u8, (ROWS - self.rows) * 10) };
        }
        // -1, 0 or 1.
        let dx = (new_column as u8).wrapping_sub(column as u8) as i8;
        let dy = (new_row as u8).wrapping_sub(row as u8) as i8;
        let edge_column = if dx > 0 { COLUMNS - 1 } else { 0 };
        let new_colors = hues(COLUMN_AT + (new_row as u8 & 1));
        let row_colors = hues(ROW_AT + (new_column as u8 & 1));
        (self.x, self.y) = (x, y);

        self.wait();
        self.screens.swap(0, 1);
        vic::MEMORY.write(self.screens[0].pointers());
        self.scroll_fine();
        self.forget();

        // The colours. Where two tiles meet they change: in every second column, from `side` on,
        // and in every second row.
        let (odd_x, odd_y) = (column as u8 & 1, row as u8 & 1);
        let side = if dx > 0 { 1 - odd_x } else { odd_x };
        // SAFETY: the colour RAM. The reads go up to 40 bytes before it, to the SID, and one byte
        // behind it, to an unused one; there they change nothing.
        unsafe {
            if dy == 0 {
                // In two parts, so that the new column is there when the beam comes.
                let half = self.rows / 2;
                for (first, rows) in [(0, half), (half, self.rows - half)] {
                    if rows > 0 {
                        let to = color_ram::BASE + first as u16 * COLUMNS as u16;
                        let places = to + side as u16;
                        c64lib_tiles_sides(places as *mut u8, places.wrapping_add_signed(dx as i16) as *const u8, rows * 5);
                        c64lib_tiles_column((to + edge_column as u16) as *mut u8, new_colors.wrapping_add(first as usize), rows);
                    }
                }
            } else {
                // Up: the row below has the next tile; it hasn't moved yet. Down: the row above is
                // done already, also to the side.
                let (new_row, offset, full) =
                    if dy > 0 { (self.rows - 1, COLUMNS as i16 + dx as i16, odd_y) } else { (0, -(COLUMNS as i16), 1 - odd_y) };
                c64lib_tiles_colors(self.rows, new_row, offset as u16, full, side, dx as u8, edge_column, row_colors, new_colors);
            }
        }
        // A diagonal step takes so long that the beam can be below the map again.
        self.was_in_map |= !self.beam_is_away() || (dx != 0 && dy != 0 && self.rows > 16);
    }

    /// Back to the screen that every program starts with: 40 × 25 characters at `$0400` with the
    /// characters of [`VideoLayout::START`], nothing scrolled. The view is gone afterwards. The
    /// colour RAM keeps the map's colours, and the screen at `$0400` what was there before:
    /// clear it.
    ///
    /// The raster interrupts of a panel ([`show_map`], [`show_panel`]) keep running: switch them
    /// off first with `irq::set_rasters(&[])`, or the upper part keeps 38 columns.
    ///
    /// ```ignore
    /// # static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
    /// # static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
    /// # const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
    /// # let view = View::new(Map::new(&CELLS), &TILES, SCREENS);
    /// view.leave();
    /// screen::clear();
    /// println!("GAME OVER");
    /// ```
    pub fn leave(self) {
        VideoLayout::START.apply();
        FINE_X.set(0);
        show_panel();
        irq::modify_control1(|c| (c - Control1::YSCROLL) | Control1::ROWS25 | Control1::from_bits_retain(3));
    }

    /// The dots below eight.
    fn scroll_fine(&self) {
        FINE_X.set(7 - (self.x as u8 & 7));
        if self.rows == ROWS {
            let y = 7 - (self.y as u8 & 7);
            show_map();
            irq::modify_control1(|c| (c - Control1::YSCROLL - Control1::ROWS25) | Control1::from_bits_retain(y));
        }
    }

    /// Whether the raster beam is below the map, or above it with enough time to move the colours.
    fn beam_is_away(&self) -> bool {
        let line = vic::raster_line();
        line >= self.end as u16 || line < TOP
    }

    /// Waits until the beam is away, after it has been in the map: one picture for each call.
    /// Uses the time for the next step, as far as there is enough of it.
    fn wait(&mut self) {
        let end = self.end as u16;
        loop {
            let line = vic::raster_line();
            if line < end && line >= TOP {
                self.was_in_map = true;
            } else if self.was_in_map {
                self.was_in_map = false;
                return;
            }
            // 262: a picture has at least as many lines.
            let left = if line < end { end - line } else { (262 + end).saturating_sub(line) };
            if self.done < PARTS && left > PART_LINES {
                self.prepare();
            }
        }
    }

    /// Nothing is prepared.
    fn forget(&mut self) {
        self.next = (u16::MAX, 0);
        self.done = PARTS;
    }

    /// The second screen is to show this column and row of characters.
    fn aim(&mut self, column: u16, row: u16) {
        if self.next != (column, row) {
            self.next = (column, row);
            self.done = 0;
        }
    }

    /// Which characters come next if the map goes on like this?
    fn look_ahead(&mut self, speed: (i16, i16)) {
        if speed == (0, 0) {
            return;
        }
        let here = (self.x / 8, self.y / 8);
        let (mut x, mut y) = (self.x, self.y);
        for _ in 0..8 {
            (x, y) = self.inside(x.saturating_add_signed(speed.0), y.saturating_add_signed(speed.1));
            if (x / 8, y / 8) != here {
                return self.aim(x / 8, y / 8);
            }
        }
    }

    /// Does one part of the work for the second screen.
    #[inline(never)]
    fn prepare(&mut self) {
        let (column, row) = self.next;
        let dx = (column as u8).wrapping_sub((self.x / 8) as u8) as i8;
        let dy = (row as u8).wrapping_sub((self.y / 8) as u8) as i8;
        let to = self.screens[1].screen();
        // SAFETY: `to` is a screen of ours (checked in `draw`), and the other one, too. The reads
        // go up to 41 bytes beyond it, where reading changes nothing (see `new`).
        unsafe {
            match self.done {
                part @ (0 | 1) => {
                    let half = self.rows / 2;
                    let (first, rows) = if part == 0 { (0, half) } else { (half as u16 * COLUMNS as u16, self.rows - half) };
                    let mut from = (self.screens[0].screen() + first).wrapping_add_signed(dx as i16);
                    if dy > 0 {
                        from += COLUMNS as u16;
                    } else if dy < 0 {
                        from -= COLUMNS as u16;
                    }
                    if rows > 0 {
                        c64lib_tiles_copy((to + first) as *mut u8, from as *const u8, rows * 10);
                    }
                }
                2 if dx != 0 => {
                    let edge = if dx > 0 { COLUMNS as u16 - 1 } else { 0 };
                    let from = self.fetch_column(column + edge, row);
                    c64lib_tiles_column((to + edge) as *mut u8, chars(from), self.rows);
                }
                3 if dy != 0 => {
                    let edge = if dy > 0 { self.rows as u16 - 1 } else { 0 };
                    let from = self.fetch_row(column, row + edge);
                    c64lib_tiles_row((to + edge * COLUMNS as u16) as *mut u8, chars(from));
                }
                _ => {}
            }
        }
        self.done += 1;
    }

    /// Fetches one row of the screen from the map into the buffers: 40 characters and their
    /// colours. `column` and `row` count characters from the map's corner. Returns where the row
    /// begins there.
    fn fetch_row(&self, column: u16, row: u16) -> u8 {
        let lower = (row & 1) as usize * 2;
        let [first, second] = [lower, lower + 1];
        let (tile, line) = self.map.nearest(column / 2, row / 2);
        self.fetch(tile, line, 1, self.map.columns - 1 - tile, [first, second], column as u8 & 1, COLUMNS, ROW_AT)
    }

    /// The same for one column of the screen.
    fn fetch_column(&self, column: u16, row: u16) -> u8 {
        let side = (column & 1) as usize;
        let (tile, line) = self.map.nearest(column / 2, row / 2);
        self.fetch(tile, line, self.map.columns, self.map.rows - 1 - line, [side, side + 2], row as u8 & 1, self.rows, COLUMN_AT)
    }

    /// `odd`: the first character is the second one of its tile.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn fetch(&self, tile: u8, line: u8, step: u8, more: u8, corners: [usize; 2], odd: u8, n: u8, at: u8) -> u8 {
        let t = self.tiles;
        // SAFETY: assembly that only calculates.
        let line = unsafe { c64lib_tiles_product(line, self.map.columns) };
        let cells = self.map.cells.as_ptr().wrapping_add(line as usize).wrapping_add(tile as usize);
        let [first, second] = corners.map(|c| t.chars[c].as_ptr());
        // SAFETY: the assembly stays inside of the map (`more`), all its tiles are in `tiles`
        // (checked in `new`), and the buffers have room for 26 and 42 places.
        unsafe { c64lib_tiles_line(step, (n + odd + 1) / 2, cells, first, second, t.colors.as_ptr(), more, at) };
        at + odd
    }
}
