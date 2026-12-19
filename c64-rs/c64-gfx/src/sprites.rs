use c64_mem::{self as mem, VideoLayout};
use c64_sys::vic::{self, Bank, Color, Sprite};

use crate::characters::{TEXT_PLACE, place_text};

unsafe extern "C" {
    /// See asm/touch.s.
    fn c64_gfx_touch(a: *const u8, b: *const u8, rows: u8, dx: u8, multicolor: u8) -> u8;
}

/// Where the shapes lie: under the chips, 64 bytes for each.
const MEMORY: u16 = 0xD000;

/// How many shapes are there.
static mut USED: u8 = 0;

pub(crate) fn used() -> u8 {
    // SAFETY: single-threaded (shapes are for the main program, not handlers).
    unsafe { USED }
}

/// The shapes a sprite can have: one, or several for an animation.
///
/// A sprite is a small picture of 24 x 21 dots that the VIC draws over the text or the picture, wherever you put
/// it. Its shape is 63 bytes, 3 for each row. The VIC finds it by a number, its address divided by 64, in the
/// 16 KB it sees; [`Shapes`] copies the shapes there and remembers their numbers. An [`Actor`] shows them.
///
/// ```ignore
/// static BIRD: [[u8; 63]; 2] = [
///     shape::sprite([
///         "........................", "........................", "........................",
///         "........................", "..##................##..", "...####..........####...",
///         "....#####......#####....", ".....######..######.....", "......############......",
///         ".......##########.......", ".........######.........", "..........####..........",
///         "........................", "........................", "........................",
///         "........................", "........................", "........................",
///         "........................", "........................", "........................",
///     ]),
///     shape::sprite([
///         "........................", "........................", "........................",
///         "........................", "........................", "........................",
///         "........................", "........................", ".......##########.......",
///         ".....##############.....", "....#####.####.#####....", "...####...####...####...",
///         "..###......##......###..", ".##..................##.", "........................",
///         "........................", "........................", "........................",
///         "........................", "........................", "........................",
///     ]),
/// ];
/// let mut bird = Actor::new(Sprite::S0, Shapes::load(&BIRD), Color::White);
/// bird.show();
/// for x in -24..320 {
///     vic::wait_frames(1);
///     bird.move_to(x, 60);
///     if x % 8 == 0 {
///         bird.next_frame();
///     }
/// }
/// ```
///
/// You don't have to care where they lie in memory: they go under the chips, from $D000 on, where nothing else is.
/// There is room for 32 of them, and for 64 while a picture ([`Canvas`](crate::Canvas), [`Picture`](crate::Picture))
/// is on the screen. Several actors can share the same shapes. A `Shapes` is a small handle (a few bytes); copying
/// it copies no shapes.
#[derive(Clone, Copy)]
pub struct Shapes {
    /// All bytes, in the program itself: [`Actor::touches`] looks there.
    bytes: &'static [u8],
    /// From one shape to the next: 63 or 64.
    step: u8,
    /// The first one's number for the VIC.
    first: u8,
    count: u8,
}

impl Shapes {
    /// Puts shapes into the memory where the VIC sees them. `shape::sprite` makes them from a picture in
    /// your source code.
    ///
    /// If the text is at its usual place, it moves to [`TEXT_PLACE`]; you don't see anything of it.
    ///
    /// The shapes are copied, 64 bytes for each, behind those loaded before; [`free_all`](Self::free_all) makes room
    /// again. The 63 bytes of each stay in your program, too: [`Actor::touches`] reads them there.
    ///
    /// Panics if there is no room for so many, if `shapes` is empty, or if the screen is at a place that the VIC
    /// can't show together with $D000 (outside of $C000 to $FFFF). Moving the text panics as
    /// [`Characters::start`](crate::Characters::start) does.
    ///
    /// ```ignore
    /// static BALL: [[u8; 63]; 1] = [[0xFF; 63]]; // a simple one
    /// let shapes = Shapes::load(&BALL);
    /// let mut left = Actor::new(Sprite::S0, shapes, Color::Red);
    /// let mut right = Actor::new(Sprite::S1, shapes, Color::Green);
    /// left.show_at(50, 100);
    /// right.show_at(250, 100);
    /// ```
    pub fn load(shapes: &'static [[u8; 63]]) -> Shapes {
        Shapes::copy(shapes.as_flattened(), 63)
    }

    /// Shapes from a file, as sprite editors make it: 64 bytes for each, of which the last one isn't used. Two
    /// bytes more at the beginning, the load address, don't matter.
    ///
    /// Panics if the length isn't a multiple of 64 (after the two bytes), and like [`load`](Self::load).
    ///
    /// ```ignore
    /// // Yours comes from include_bytes!("ship.spr").
    /// static FILE: [u8; 2 * 64] = [0x18; 128];
    /// let shapes = Shapes::from_file(&FILE);
    /// assert_eq!(shapes.count(), 2);
    /// ```
    pub fn from_file(file: &'static [u8]) -> Shapes {
        let bytes = if file.len() % 64 == 2 { file.get(2..).unwrap_or(&[]) } else { file };
        assert!(bytes.len() % 64 == 0, "Shapes::from_file: this file isn't for sprites. It must have 64 bytes for each, and perhaps 2 more at the beginning");
        Shapes::copy(bytes, 64)
    }

    fn copy(bytes: &'static [u8], step: u8) -> Shapes {
        assert!(!bytes.is_empty(), "Shapes: there must be at least one shape");
        let now = VideoLayout::current();
        if now == VideoLayout::START {
            place_text();
        } else {
            in_bank(now);
        }
        // With the text there the characters begin behind 32 shapes.
        let room = if VideoLayout::current().chars() == TEXT_PLACE.chars() { 32 } else { 64 };
        let (first, count) = (used(), bytes.len() / step as usize);
        assert!(
            first as usize + count <= room,
            "Shapes: no room for so many. 32 shapes fit, and 64 while a picture is on the screen. Shapes::free_all() makes room for new ones, for the next level of a game"
        );
        for (i, shape) in bytes.chunks_exact(step as usize).enumerate() {
            mem::ram_copy_in(MEMORY + 64 * (first as u16 + i as u16), shape.get(..63).unwrap_or(&[]));
        }
        // SAFETY: single-threaded.
        unsafe { USED = first + count as u8 };
        Shapes { bytes, step, first: ((MEMORY & 0x3FFF) >> 6) as u8 + first, count: count as u8 }
    }

    /// How many there are: the frames that [`Actor::set_frame`] counts from 0.
    ///
    /// ```ignore
    /// static WALK: [[u8; 63]; 4] = [[0xFF; 63]; 4];
    /// assert_eq!(Shapes::load(&WALK).count(), 4);
    /// ```
    pub const fn count(&self) -> u8 {
        self.count
    }

    /// The number by which the VIC knows shape `frame`: its address in the VIC's 16 KB, divided by 64. For code
    /// that writes the sprite pointers itself, as the multiplexer of `c64::fx`.
    ///
    /// Panics if there is no such shape.
    ///
    /// ```ignore
    /// static WALK: [[u8; 63]; 4] = [[0xFF; 63]; 4];
    /// let walk = Shapes::load(&WALK);
    /// assert_eq!(walk.pointer(1), walk.pointer(0) + 1);
    /// ```
    pub const fn pointer(&self, frame: u8) -> u8 {
        assert!(frame < self.count, "Shapes::pointer: there is no shape with this number");
        self.first + frame
    }

    /// Forgets all shapes: the next ones you load take their place. For a game with levels. Make new
    /// actors then; the old ones would show the new shapes.
    ///
    /// It changes nothing in the memory, and nothing on the screen until new shapes are loaded.
    ///
    /// ```ignore
    /// static FOREST: [[u8; 63]; 20] = [[0xFF; 63]; 20];
    /// static CASTLE: [[u8; 63]; 25] = [[0x55; 63]; 25];
    /// let trees = Shapes::load(&FOREST);
    /// // ... the first level ...
    /// Shapes::free_all();
    /// let knights = Shapes::load(&CASTLE);
    /// ```
    pub fn free_all() {
        // SAFETY: single-threaded.
        unsafe { USED = 0 };
    }
}

fn in_bank(now: VideoLayout) {
    assert!(
        now.bank() == Bank::B3,
        "Actor, Shapes: the screen must be between $C000 and $FFFF, like the shapes. Text at its usual place moves there by itself; for text somewhere else call Characters::start() before. Picture::show and Canvas::hires are there, but not Canvas::double"
    );
}

/// A sprite that plays a role: the hero, a monster, a ball. It knows its place and its shapes.
///
/// The VIC has eight sprites, and their registers are at `$D000` to `$D02E` ([`c64_sys::vic`]). An actor writes
/// them for you: the position (with the border counted in, as the VIC wants it), switched on or off, its shape's
/// number and its colour. It also hides the sprite when it is completely outside of the screen.
///
/// ```ignore
/// static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
/// let mut ball = Actor::new(Sprite::S0, Shapes::load(&BALL), Color::Yellow);
/// ball.show_at(100, 50);
/// for _ in 0..100 {
///     vic::wait_frames(1);
///     ball.move_by(1, 1);
/// }
/// ```
///
/// Places count as on a [`Canvas`](crate::Canvas): `x` is how many dots the left edge of the actor is from the left edge of
/// the screen, 0 to 319, and `y` how many lines its upper edge is from the top, 0 to 199. A sprite has 24 x 21
/// dots. An actor can be partly or completely outside, so it flies in and out at the border.
///
/// There are eight, [`Sprite::S0`] to `S7`. Where two overlap, the one with the lower number is in front.
///
/// Everything you change is on the screen at once. Do it after `vic::wait_frames(1)`, then nobody sees half of a
/// movement.
pub struct Actor {
    sprite: Sprite,
    shapes: Shapes,
    frame: u8,
    x: i16,
    y: i16,
    shown: bool,
}

impl Actor {
    /// A new actor, in the left upper corner, with the first of its shapes. You don't see it before
    /// [`show`](Self::show).
    ///
    /// It sets the sprite to one colour, normal size, in front of the text or picture, and writes its colour and
    /// shape. Another actor with the same [`Sprite`] would take it over.
    ///
    /// Panics if the screen isn't between $C000 and $FFFF, for example after [`Canvas::double`](crate::Canvas::double):
    /// there the screen isn't always where the VIC sees the shapes.
    ///
    /// ```ignore
    /// static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// ship.show_at(150, 170);
    /// ```
    pub fn new(sprite: Sprite, shapes: Shapes, color: Color) -> Actor {
        let mut actor = Actor { sprite, shapes, frame: 0, x: 0, y: 0, shown: false };
        actor.place();
        let bit = sprite.bit();
        for register in [vic::SPRITE_MULTICOLOR, vic::SPRITE_PRIORITY, vic::SPRITE_EXPAND_X, vic::SPRITE_EXPAND_Y] {
            register.modify(|all| all - bit);
        }
        actor.set_color(color);
        actor.set_frame(0);
        actor
    }

    /// From now on you see it, if it is on the screen. It writes the VIC's registers at once; call it after
    /// `vic::wait_frames(1)`, then it doesn't appear halfway.
    ///
    /// Also after `gfx::show_text()` or a new picture, to bring an actor back: it writes its shape's number again,
    /// which lies next to the screen.
    ///
    /// Panics as [`new`](Self::new) does, if the screen isn't between $C000 and $FFFF.
    ///
    /// ```ignore
    /// # static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
    /// coin.move_to(200, 40);
    /// coin.show();
    /// ```
    pub fn show(&mut self) {
        self.shown = true;
        self.set_frame(self.frame);
        self.place();
    }

    /// [`move_to`](Self::move_to) and [`show`](Self::show) together. Panics as `show` does.
    ///
    /// ```ignore
    /// # static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
    /// coin.show_at(200, 40);
    /// ```
    pub fn show_at(&mut self, x: i16, y: i16) {
        (self.x, self.y) = (x, y);
        self.show();
    }

    /// Makes it invisible, at once: its bit in the VIC's register `$D015` is cleared. It keeps its place and its
    /// shape, and it doesn't [touch](Self::touches) anybody any more. [`show`](Self::show) brings it back.
    ///
    /// ```ignore
    /// # static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
    /// coin.show();
    /// keyboard::wait_key();
    /// coin.hide(); // somebody has taken it
    /// ```
    pub fn hide(&mut self) {
        self.shown = false;
        self.place();
    }

    /// Whether it plays at the moment: after [`show`](Self::show), and not after [`hide`](Self::hide).
    ///
    /// ```ignore
    /// # static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
    /// assert!(!coin.is_shown());
    /// coin.show();
    /// assert!(coin.is_shown());
    /// ```
    pub const fn is_shown(&self) -> bool {
        self.shown
    }

    /// Moves it to this place: `x` dots from the left edge of the screen, `y` lines from the top, for its left upper
    /// corner. It writes the VIC's registers at once; call it after `vic::wait_frames(1)`, then nobody sees half of
    /// a movement. Outside of the screen it is switched off, and on again when it comes back.
    ///
    /// ```ignore
    /// # static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// ship.show();
    /// // In from the left, out on the right.
    /// for x in -24..=320 {
    ///     vic::wait_frames(1);
    ///     ship.move_to(x, 100);
    /// }
    /// ```
    pub fn move_to(&mut self, x: i16, y: i16) {
        (self.x, self.y) = (x, y);
        self.place();
    }

    /// Moves it from where it is: `dx` dots to the right and `dy` lines down; with a minus to the left and up. As
    /// [`move_to`](Self::move_to); the numbers stop at -32,768 and 32,767 instead of running over.
    ///
    /// ```ignore
    /// # static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// ship.show_at(150, 170);
    /// ship.move_by(-2, 0); // a little to the left
    /// ```
    pub fn move_by(&mut self, dx: i16, dy: i16) {
        self.move_to(self.x.saturating_add(dx), self.y.saturating_add(dy));
    }

    /// Where its left edge is, in dots from the left edge of the screen: as given to [`move_to`](Self::move_to),
    /// also when it is outside.
    ///
    /// ```ignore
    /// # static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// ship.show_at(310, 100);
    /// if ship.x() > 320 - 24 {
    ///     println!("Too far to the right");
    /// }
    /// ```
    pub const fn x(&self) -> i16 {
        self.x
    }

    /// Where its upper edge is, in lines from the top of the screen: as given to [`move_to`](Self::move_to),
    /// also when it is outside.
    ///
    /// ```ignore
    /// # static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// ship.show_at(100, 190);
    /// if ship.y() > 200 - 21 {
    ///     println!("Below the lower border");
    /// }
    /// ```
    pub const fn y(&self) -> i16 {
        self.y
    }

    /// Shows another one of its shapes, counted from 0, at once: it writes the shape's number into the sprite
    /// pointer, the last bytes of the screen's kilobyte.
    ///
    /// Panics if there aren't so many, or as [`new`](Self::new) does if the screen isn't between $C000 and $FFFF.
    ///
    /// ```ignore
    /// // One shape for each direction.
    /// static CAR: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
    /// let mut car = Actor::new(Sprite::S0, Shapes::load(&CAR), Color::Red);
    /// car.show_at(100, 100);
    /// car.set_frame(1);
    /// ```
    pub fn set_frame(&mut self, frame: u8) {
        assert!(frame < self.shapes.count, "Actor::set_frame: it doesn't have so many shapes. They count from 0");
        self.frame = frame;
        let now = VideoLayout::current();
        in_bank(now);
        mem::ram_write(now.screen() + 0x3F8 + self.sprite as u16, self.shapes.first + frame);
    }

    /// Shows the next one of its shapes, and after the last one the first one again: so it walks, flaps its wings
    /// or turns. Panics as [`set_frame`](Self::set_frame) does.
    ///
    /// ```ignore
    /// static MAN: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
    /// let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Cyan);
    /// man.show_at(0, 100);
    /// for step in 0..100 {
    ///     vic::wait_frames(1);
    ///     man.move_by(1, 0);
    ///     if step % 6 == 0 {
    ///         man.next_frame(); // eight times per second
    ///     }
    /// }
    /// ```
    pub fn next_frame(&mut self) {
        let next = self.frame + 1;
        self.set_frame(if next < self.shapes.count { next } else { 0 });
    }

    /// Which of its shapes you see now, counted from 0.
    ///
    /// ```ignore
    /// # static MAN: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
    /// let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Cyan);
    /// man.next_frame();
    /// assert_eq!(man.frame(), 1);
    /// ```
    pub const fn frame(&self) -> u8 {
        self.frame
    }

    /// Gives it other shapes, beginning with the first of them: an explosion instead of the ship. Panics as
    /// [`set_frame`](Self::set_frame) does.
    ///
    /// ```ignore
    /// static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// static BANG: [[u8; 63]; 3] = [[0x18; 63], [0x3C; 63], [0xA5; 63]];
    /// let (ship, bang) = (Shapes::load(&SHIP), Shapes::load(&BANG));
    /// let mut player = Actor::new(Sprite::S0, ship, Color::White);
    /// player.show_at(100, 100);
    /// player.set_shapes(bang);
    /// ```
    pub fn set_shapes(&mut self, shapes: Shapes) {
        self.shapes = shapes;
        self.set_frame(0);
    }

    /// Gives it another colour, at once: the dots of its shape that are 1 (in multicolor: its own colour). The
    /// VIC has a colour register for each sprite, `$D027` to `$D02E`.
    ///
    /// ```ignore
    /// # static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// ship.show();
    /// ship.set_color(Color::Red); // hit!
    /// ```
    pub fn set_color(&mut self, color: Color) {
        vic::set_sprite_color(self.sprite, color);
    }

    /// Shows it with three colours and dots that are twice as wide, for shapes from `shape::multicolor_sprite`.
    ///
    /// One colour is its own, the two others are the same for all sprites: `vic::SPRITE_MULTICOLOR0` and
    /// `vic::SPRITE_MULTICOLOR1`. `false` goes back to one colour. It sets the sprite's bit in `$D01C`, at once;
    /// [`touches`](Self::touches) knows about it.
    ///
    /// ```ignore
    /// # static MAN: [[u8; 63]; 1] = [[0x1B; 63]];
    /// vic::SPRITE_MULTICOLOR0.write(Color::LightRed); // the dots `+`: skin
    /// vic::SPRITE_MULTICOLOR1.write(Color::Brown); // the dots `#`: hair and shoes
    /// let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Blue); // `o`: his clothes
    /// man.set_multicolor(true);
    /// man.show_at(100, 100);
    /// ```
    pub fn set_multicolor(&mut self, on: bool) {
        let bit = self.sprite.bit();
        vic::SPRITE_MULTICOLOR.modify(|all| if on { all | bit } else { all - bit });
    }

    /// Lets it walk behind the text or the picture instead of in front of it: behind a tree, for example. You
    /// see it only where the background is. `false` brings it to the front again. It sets the sprite's bit in
    /// `$D01B`, at once. (In multicolor text and pictures the VIC counts the dots with the bits `01` as background,
    /// too.)
    ///
    /// ```ignore
    /// # static MAN: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Cyan);
    /// man.set_behind(true);
    /// man.show_at(10, 0);
    /// ```
    pub fn set_behind(&mut self, behind: bool) {
        let bit = self.sprite.bit();
        vic::SPRITE_PRIORITY.modify(|all| if behind { all | bit } else { all - bit });
    }

    /// Whether the two touch each other: whether at least one dot of one lies on a dot of the other. Empty corners
    /// don't count, so nobody loses a game unfairly.
    ///
    /// Someone who is [hidden](Self::hide) touches nobody.
    ///
    /// It compares the shapes in your program, not what the VIC has drawn, so it gives the answer at once, also
    /// for actors outside of the screen. Two actors that are 24 dots or 21 lines apart cost almost nothing; for
    /// closer ones the assembly counts about 110 cycles for each row they share, up to 21, and more if they are
    /// not a multiple of 8 dots apart. It stops at the first dot they share.
    ///
    /// ```ignore
    /// static SHIP: [[u8; 63]; 1] = [[0x3C; 63]];
    /// static ROCK: [[u8; 63]; 1] = [[0xFF; 63]];
    /// let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
    /// let mut rock = Actor::new(Sprite::S1, Shapes::load(&ROCK), Color::Brown);
    /// ship.show_at(150, 170);
    /// rock.show_at(150, 0);
    /// while !ship.touches(&rock) {
    ///     vic::wait_frames(1);
    ///     rock.move_by(0, 2);
    /// }
    /// println!("Crash!");
    /// ```
    ///
    /// Whether an actor touches the text or the picture, the VIC knows: `vic::SPRITE_BACKGROUND_COLLISION`. For sprites
    /// that you made twice as large with `vic::SPRITE_EXPAND_X` or `_Y`, this function isn't right.
    pub fn touches(&self, other: &Actor) -> bool {
        if !self.shown || !other.shown {
            return false;
        }
        // The one on the left first.
        let (a, b) = if self.x <= other.x { (self, other) } else { (other, self) };
        let (dx, dy) = (b.x.saturating_sub(a.x), b.y.saturating_sub(a.y));
        if dx >= 24 || dy >= 21 || dy <= -21 {
            return false;
        }
        // The rows that both have: from which one on in each, and how many.
        let (row_a, row_b, rows) = if dy >= 0 { (dy as usize, 0, 21 - dy as u8) } else { (0, -dy as usize, (21 + dy) as u8) };
        let multicolor = vic::SPRITE_MULTICOLOR.read();
        let flags = (multicolor.contains(a.sprite.bit()) as u8) << 7 | (multicolor.contains(b.sprite.bit()) as u8) << 6;
        // SAFETY: both have `rows` rows of 3 bytes from there on.
        unsafe { c64_gfx_touch(a.row(row_a), b.row(row_b), rows, dx as u8, flags) != 0 }
    }

    /// A row of the shape it has now.
    fn row(&self, row: usize) -> *const u8 {
        let at = self.frame as usize * self.shapes.step as usize + 3 * row;
        self.shapes.bytes.get(at..).unwrap_or(&[]).as_ptr()
    }

    /// Tells the VIC where it is. Outside of the screen it is off: numbers that don't fit would show it
    /// somewhere else.
    fn place(&mut self) {
        let visible = self.shown && self.x > -24 && self.x < 320 && self.y > -21 && self.y < 200;
        if visible {
            // The screen begins at 24 and, because a sprite comes one line after its Y, at 50.
            vic::set_sprite_pos(self.sprite, (self.x + 24) as u16, (self.y + 50) as u8);
            vic::show_sprite(self.sprite);
        } else {
            vic::hide_sprite(self.sprite);
        }
    }
}
