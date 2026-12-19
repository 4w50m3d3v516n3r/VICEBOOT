//! Tunes from music programs: `.sid` files. They are machine code for the 6502, with a player of their own.

use core::fmt::{self, Write};

use c64_mem as mem;
use c64_sys::cia::{CIA1, CiaInterrupts, ControlA};
use c64_sys::sid;

use crate::player::{begin_music, start_player, wait_for_player};

unsafe extern "C" {
    static mut c64_sound_music: u8;
    static mut c64_sound_init: u16;
    static mut c64_sound_play: u16;
    static mut c64_sound_count: u8;
    static mut c64_sound_every: u8;
    static mut c64_sound_effects: bool;
    static mut c64_sound_period: u16;
    static mut c64_sound_clock: u16;
    static mut c64_sound_kernal: u16;
    static mut c64_sound_volume: u8;
    static mut c64_sound_ghost: [u8; 25];
    static mut c64_sound_moments: u16;
    fn c64_sound_end_music();
    fn c64_sound_kernal_timer();
    fn c64_sound_show();
    fn c64_sound_first(song: u8) -> u8;
    fn c64_sound_redirect(from: *mut u8, to: *mut u8) -> u8;
}

/// How often the music's play routine wants to be called.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Speed {
    /// In every frame of a PAL C64, 50 times per second.
    Pal,
    /// In every frame of an NTSC one, 60 times.
    Ntsc,
    /// In every frame, whatever the C64.
    Both,
}

/// The music's clock: how many moments of the [`SidTune`] that plays have passed since its
/// [`play`](SidTune::play), one each time its play routine is called: 50 a second for most tunes, on
/// PAL and NTSC alike. Wait for it to let something happen on the beat, as demos do (`c64::demo`): it
/// keeps counting while the program loads or is busy, so nothing comes late or never. After 65,535 (about
/// 22 minutes) it starts at 0 again.
///
/// Only a `SidTune` counts here, not a [`Tune`](crate::Tune). When the music stops, the clock stands still. It is two
/// bytes that the player counts up; reading them doesn't block interrupts, and costs only a few cycles.
///
/// ```ignore
/// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
/// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
/// MUSIC.play();
/// while sound::music_time() < 8 * 50 {} // the first 8 seconds
/// vic::BORDER.write(Color::White); // the drums come in
/// ```
pub fn music_time() -> u16 {
    let p = core::ptr::addr_of!(c64_sound_moments) as *const u8;
    // Without blocking interrupts: if the high byte changes meanwhile, once more.
    loop {
        // SAFETY: plain reads of the two bytes the player counts.
        let (h, l, h2) = unsafe { (p.add(1).read_volatile(), p.read_volatile(), p.add(1).read_volatile()) };
        if h == h2 {
            return u16::from_le_bytes([l, h]);
        }
    }
}

/// Music from a music program: a `.sid` file.
///
/// Tens of thousands of tunes for the C64 exist in this form, and music programs like **GoatTracker** (for the PC) and
/// **SID-Wizard** (for the C64) write it. Put the file next to your program, and:
///
/// ```text
/// static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
///
/// fn start() {
///     MUSIC.play();
///     // ... your program goes on, and the music plays.
/// }
/// ```
///
/// [`stop_tune`](crate::stop_tune), [`is_tune_playing`](crate::is_tune_playing) and [`stop`](crate::stop) work as with a
/// [`Tune`](crate::Tune). [`music_time`] counts its steps.
///
/// # How it plays
///
/// A `.sid` file has a header (where the code belongs, which routine starts a song, which one plays it, how
/// often), and the machine code of the tune with its own player. [`play`](Self::play) copies the code to its
/// address, calls the routine that starts the song, and from then on the player of this crate calls the tune's
/// play routine, usually 50 times per second, from CIA 1's timer A, as the tune expects it: a PAL tune plays at
/// its speed on NTSC, too. The tune writes into the SID's registers itself. Your program goes on meanwhile.
///
/// Each call takes the time that the tune's own play routine needs, plus 82 cycles of this crate's player.
///
/// # The address
///
/// Such a tune is machine code, made for one address in memory, and works only there. **Let your music program write
/// it for the address `$A000`**: that is free in nearly every program. (GoatTracker asks for it after F9, SID-Wizard in
/// its SID-Maker.) Most tunes that you find are made for `$1000`, where your program is. Then
/// [`play`](Self::play) stops with a message. The program `sidreloc` can move many of them to another address.
///
/// # With sound effects
///
/// The music has all three voices, and [`play`](crate::play) would do nothing meanwhile. With
/// [`with_effects`](Self::with_effects), effects borrow a voice from it.
///
/// # Whose tune is it?
///
/// Music belongs to those who made it. If you want to publish your program, ask them first.
#[derive(Clone, Copy)]
pub struct SidTune {
    /// The whole file, for the titles.
    file: &'static [u8],
    data: &'static [u8],
    address: u16,
    init: u16,
    play: u16,
    songs: u16,
    first: u16,
    /// Bit 0 is song 1: it sets timer A itself.
    timers: u32,
    speed: Speed,
    effects: bool,
}

impl SidTune {
    /// A tune from the bytes of its `.sid` file. `include_bytes!` reads the file when your program is compiled; its name
    /// counts from the folder of the source file.
    ///
    /// In a `static` or a `const` the compiler checks the file. Some tunes can't play beside a program, and then it says
    /// why: those that need the whole C64 for themselves (`RSID` files and those without a play routine), and
    /// those for two or three SIDs.
    ///
    /// The file stays where the compiler put it, inside your program; [`play`](Self::play) copies its code to the
    /// address it is made for. So a tune takes its size twice while it plays.
    ///
    /// Panics (in a `static` or a `const`: doesn't compile) if the file isn't a `.sid` file in the `PSID` form, versions
    /// 1 to 4, or if it is one of those tunes; the message says which. Elsewhere the panic comes when the program runs.
    ///
    /// ```text
    /// static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
    /// ```
    ///
    /// ```ignore
    /// # static FILE: [u8; 0x7C + 3] = { let mut f = [0; 0x7F]; let h = *b"PSID\0\x02\0\x7C\xA0\0\xA0\0\xA0\x02\0\x01\0\x01"; let mut i = 0; while i < 18 { f[i] = h[i]; i += 1; } f[0x7C] = 0x60; f };
    /// // FILE has the bytes of a file.
    /// static MUSIC: SidTune = SidTune::new(&FILE);
    /// println!("{} songs", MUSIC.songs());
    /// ```
    pub const fn new(file: &'static [u8]) -> SidTune {
        match SidTune::parse(file) {
            Ok(t) => t,
            Err(why) => panic!("{}", why),
        }
    }

    /// [`new`](Self::new), with the reason as a text.
    #[doc(hidden)]
    pub const fn parse(file: &'static [u8]) -> Result<SidTune, &'static str> {
        const NONE: &str = "SidTune::new: this isn't a .sid file. It begins with the letters PSID. For a .prg file there is SidTune::from_prg";
        if file.len() < 0x76 || file[1] != b'S' || file[2] != b'I' || file[3] != b'D' {
            return Err(NONE);
        }
        if file[0] == b'R' {
            return Err("SidTune::new: this tune (an RSID file) needs the C64 for itself: it has interrupts of its own, and can't play beside a program");
        }
        let version = word(file, 4);
        let at = word(file, 6) as usize;
        if file[0] != b'P' || version == 0 || version > 4 || at < 0x76 || at + 2 >= file.len() {
            return Err(NONE);
        }
        let mut speed = Speed::Pal;
        if version >= 2 {
            if at < 0x7C {
                return Err(NONE);
            }
            let flags = word(file, 0x76);
            if flags & 1 != 0 {
                return Err("SidTune::new: this tune is for Compute!'s Sidplayer: there are only notes in it, and no player");
            }
            if flags & 2 != 0 {
                return Err("SidTune::new: this tune was made for PlaySID on the Amiga. A C64 can't play it");
            }
            // For 3 and 4 only; before, these bytes are 0.
            if version >= 3 && (is_sid(file[0x7A]) || version == 4 && is_sid(file[0x7B])) {
                return Err("SidTune::new: this tune is for a C64 with two or three SIDs");
            }
            speed = match flags >> 2 & 3 {
                2 => Speed::Ntsc,
                3 => Speed::Both,
                _ => Speed::Pal,
            };
        }
        let mut data = file.split_at(at).1;
        let mut address = word(file, 8);
        if address == 0 {
            (address, data) = match split_address(data) {
                Some(x) => x,
                None => return Err(NONE),
            };
        }
        let init = word(file, 10);
        let play = word(file, 12);
        if play == 0 {
            return Err("SidTune::new: this tune brings an interrupt of its own instead of a play routine, so it can't play beside a program");
        }
        let (songs, first) = (word(file, 14), word(file, 16));
        Ok(SidTune {
            file,
            data,
            address,
            init: if init == 0 { address } else { init },
            play,
            songs: if songs == 0 { 1 } else { songs },
            first: if first == 0 || first > songs { 1 } else { first },
            timers: (word(file, 18) as u32) << 16 | word(file, 20) as u32,
            speed,
            effects: false,
        })
    }

    /// A tune that a music program has written as a `.prg` file: the two bytes of its address, and the machine code. It
    /// saves 124 bytes. GoatTracker and SID-Wizard put the routine that starts a song at the beginning, and the one that
    /// plays it 3 bytes later; that is what this function expects. The tune plays at 50 calls per second.
    ///
    /// It can't know how many songs there are, so [`play_song`](Self::play_song) believes you. It has no
    /// [`title`](Self::title), [`author`](Self::author) or [`released`](Self::released) either.
    ///
    /// Panics (in a `static` or a `const`: doesn't compile) if the file has fewer than 6 bytes, or if its address is
    /// above `$FFFC`.
    ///
    /// ```text
    /// static MUSIC: SidTune = SidTune::from_prg(include_bytes!("music.prg"));
    /// ```
    ///
    /// ```ignore
    /// // The shortest tune there is, at $A000: both routines go back at once.
    /// static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static SILENCE: SidTune = SidTune::from_prg(&FILE);
    /// SILENCE.play();
    /// ```
    pub const fn from_prg(file: &'static [u8]) -> SidTune {
        let Some((address, data)) = split_address(file) else { panic!("SidTune::from_prg: the file is too short") };
        SidTune {
            file: &[],
            data,
            address,
            init: address,
            play: address + 3,
            songs: 256,
            first: 1,
            timers: 0,
            speed: Speed::Pal,
            effects: false,
        }
    }

    /// The tune shares the SID with the sound effects of [`play`](crate::play) and the notes of
    /// [`start_note`](crate::start_note): while one sounds, it has a voice of the tune for itself.
    /// [`set_volume`](crate::set_volume) works for the tune then, too.
    ///
    /// The first effect takes voice 3, so put there what one misses least, the chords for example, and the melody into
    /// voice 1.
    ///
    /// ```ignore
    /// # static FILE: [u8; 9] = [0x00, 0xA0, 0x60, 0, 0, 0x8D, 0x18, 0xD4, 0x60];
    /// // FILE has the bytes of a file.
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE).with_effects();
    /// MUSIC.play();
    /// sound::play(Effect::LASER);
    /// ```
    ///
    /// For experts: in its machine code, all `sta`, `stx` and `sty` with an address from `$D400` to `$D418` are
    /// changed to write into a buffer, and the player copies that to the SID. This works for the usual players. It
    /// doesn't for those that write to a register twice in one call and need both, or that calculate the SID's address.
    /// Copying the buffer costs 280 cycles in each call (counted in `asm/player.s`).
    ///
    /// [`play`](Self::play) panics if it finds no such instruction in the tune.
    pub const fn with_effects(mut self) -> SidTune {
        self.effects = true;
        self
    }

    /// Plays the tune: the song that its author wants to be heard first. Another tune that plays stops; the program
    /// goes on at once, and the music plays beside it.
    ///
    /// It copies the tune's code to its address, calls the routine that starts the song (with interrupts blocked),
    /// and sets CIA 1's timer A to the tune's speed. From then on the memory there belongs to the tune until the
    /// program ends: [`mem::claim`] doesn't give it away, and pictures can't be put there.
    ///
    /// Not for interrupt handlers. Raster interrupts come late for a moment, while the tune prepares itself.
    ///
    /// # Panics
    ///
    /// If something else is at the tune's address (your program, memory from [`mem::claim`], a picture), if a part of
    /// the tune would lie at the chips' addresses (`$D000` to `$DFFF`) or past `$FFF9`, or if it uses the zero page
    /// below `$90`, which belongs to your program. A tune [`with_effects`](Self::with_effects) panics if no write to the
    /// SID is found in its code. The message says what to do.
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// MUSIC.play();
    /// keyboard::wait_key();
    /// sound::stop_tune();
    /// ```
    pub fn play(&self) {
        self.play_song(self.first);
    }

    /// Plays one of the tune's songs: 1 is the first, [`songs`](Self::songs) the last. Games often have several in
    /// one file: a title tune, the music of each level, a jingle for "game over". Otherwise as [`play`](Self::play).
    ///
    /// Panics if there is no such song (0, or more than [`songs`](Self::songs)), and as
    /// [`play`](Self::play) does.
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// MUSIC.play_song(1); // while somebody plays
    /// vic::wait_frames(100);
    /// MUSIC.play_song(2); // the game is over
    /// ```
    pub fn play_song(&self, song: u16) {
        assert!(song >= 1 && song <= self.songs, "SidTune::play_song: the first song is 1, the last one songs()");
        let end = self.address as u32 + self.data.len() as u32;
        assert!(end <= 0xD000 || self.address >= 0xE000 && end <= 0xFFFA, "SidTune: this tune is made for an address where the chips are ($D000-$DFFF). Export it for $A000");
        let free = mem::program_end();
        assert!(
            mem::keep(self.address, self.data.len() as u16),
            "SidTune: this tune is made for ${:04X} to ${:04X}, and something else is there. Your program ends at ${:04X}. Let the music program write the tune for ${:04X}",
            self.address,
            end - 1,
            free,
            if free > 0xA000 { (free | 0xFF) + 1 } else { 0xA000 }
        );
        start_player();
        wait_for_player();
        // SAFETY: the handlers don't run, and then the music doesn't.
        mem::without_irqs(|| unsafe { c64_sound_end_music() });
        // Each time, as many tunes change themselves. BASIC's and the KERNAL's ROM let writes through.
        mem::copy(self.data.as_ptr() as u16, self.address, self.data.len() as u16);
        if self.effects {
            let from = self.address as *mut u8;
            // SAFETY: the tune's own memory.
            let found = unsafe { c64_sound_redirect(from, from.add(self.data.len() - 2)) };
            assert!(found > 0, "SidTune::with_effects: I can't find where this tune writes to the SID. It can only play without effects");
        }
        // Songs 1 to 256 are 0 to 255 for the tune's start (in A).
        let changed = mem::without_irqs(|| self.begin((song - 1) as u8));
        assert!(
            changed == 0,
            "SidTune: this tune uses ${:02X} in the zero page, which belongs to your program. Let the music program write it with another zero page address, $FB for example",
            changed
        );
        begin_music();
    }

    /// Starts the song and the timer, with IRQs blocked. Returns what [`c64_sound_first`] does.
    #[inline(never)]
    fn begin(&self, song: u8) -> u8 {
        // SAFETY: IRQs are blocked, so nobody else uses any of this.
        unsafe {
            if c64_sound_kernal == 0 {
                c64_sound_kernal = timer_a().wrapping_add(1);
            }
            c64_sound_kernal_timer();
            sid::clear();
            c64_sound_ghost = [0; 25];
            c64_sound_ghost[24] = 15;
            sid::set_volume(c64_sound_volume);
            (c64_sound_init, c64_sound_play) = (self.init, self.play);
            let changed = c64_sound_first(song);

            let bit = if song > 31 { 31 } else { song };
            let pal = c64_kernal::is_pal();
            let mut period = if self.timers >> bit & 1 != 0 {
                timer_a().wrapping_add(1) // the song has set it, or wants the KERNAL's
            } else {
                // Clock cycles of a frame: where the tune comes from, in the time of this C64.
                match (self.speed, pal) {
                    (Speed::Pal | Speed::Both, true) => 19656,
                    (Speed::Pal, false) => 20404,
                    (Speed::Ntsc | Speed::Both, false) => 17095,
                    (Speed::Ntsc, true) => 16469,
                }
            };
            // The KERNAL needs its 60 per second, so timer A can't be slower.
            let mut every = 1;
            while period > c64_sound_kernal || period == 0 {
                period = if period == 0 { 0x8000 } else { period / 2 };
                every *= 2;
            }
            CIA1.set_timer_a(period - 1);
            CIA1.control_a().modify(|c| (c - ControlA::ONE_SHOT) | ControlA::LOAD | ControlA::START);
            CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
            if changed != 0 {
                c64_sound_kernal_timer();
                sid::clear();
                return changed;
            }
            (c64_sound_period, c64_sound_clock) = (period, 0);
            c64_sound_moments = 0;
            (c64_sound_every, c64_sound_count) = (every, every);
            c64_sound_effects = self.effects;
            if self.effects {
                c64_sound_show(); // the first moment
            }
            c64_sound_music = 1;
            0
        }
    }

    /// How many songs there are, at least 1, as the file's header says. (A tune [`from_prg`](Self::from_prg) says
    /// 256, as it can't know.) The numbers for [`play_song`](Self::play_song) go from 1 to this.
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// println!("{} songs", MUSIC.songs());
    /// ```
    pub const fn songs(&self) -> u16 {
        self.songs
    }

    /// The address it is made for: where [`play`](Self::play) copies its machine code. Your program must end
    /// below it, and no picture may be there (see "The address" on the page of [`SidTune`]).
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// println!("for ${:04X}", MUSIC.address()); // $A000
    /// ```
    pub const fn address(&self) -> u16 {
        self.address
    }

    /// What it is called, for [`println!`](https://doc.rust-lang.org/std/macro.println.html) and friends: the 32
    /// bytes of the file's header for the title, up to the first zero byte. Empty for a tune
    /// [`from_prg`](Self::from_prg).
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// println!("You hear {} by {}", MUSIC.title(), MUSIC.author());
    /// ```
    pub fn title(&self) -> SidText {
        self.text(0x16)
    }

    /// Who made it: the 32 bytes of the header for the author, as with [`title`](Self::title). Empty for a tune
    /// [`from_prg`](Self::from_prg).
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// println!("Music: {}", MUSIC.author());
    /// ```
    pub fn author(&self) -> SidText {
        self.text(0x36)
    }

    /// When and by whom it came out, usually a year and a name: the 32 bytes of the header for that, as with
    /// [`title`](Self::title). Empty for a tune [`from_prg`](Self::from_prg).
    ///
    /// ```ignore
    /// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    /// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
    /// println!("{}", MUSIC.released());
    /// ```
    pub fn released(&self) -> SidText {
        self.text(0x56)
    }

    fn text(&self, at: usize) -> SidText {
        SidText(self.file.get(at..at + 32).unwrap_or(&[]))
    }
}

/// A text from a `.sid` file: [`SidTune::title`], [`SidTune::author`] and [`SidTune::released`]. Print it with
/// `println!`, or give it to anything else that takes [`Display`](core::fmt::Display).
///
/// It borrows the bytes of the file, so it costs no memory. They are read as the characters of a PC
/// (Windows-1252), up to the first zero byte.
///
/// ```ignore
/// # static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
/// static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
/// let title: sound::SidText = MUSIC.title();
/// println!("{title}");
/// ```
#[derive(Clone, Copy)]
pub struct SidText(&'static [u8]);

impl fmt::Display for SidText {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for &b in self.0 {
            if b == 0 {
                break;
            }
            // Windows-1252; what it has from 0x80 to 0x9F is rare.
            f.write_char(char::from(b))?;
        }
        Ok(())
    }
}

/// What timer A counts down from. Its registers show only where it is, so it has to begin again.
fn timer_a() -> u16 {
    let c = CIA1.control_a().read();
    CIA1.control_a().write((c - ControlA::START) | ControlA::LOAD);
    let latch = CIA1.timer_a();
    CIA1.control_a().write(c - ControlA::LOAD);
    latch
}

/// Big endian, as everything in the header.
const fn word(file: &[u8], at: usize) -> u16 {
    (file[at] as u16) << 8 | file[at + 1] as u16
}

/// The header's byte for the address of another SID: `$42` to `$7F` and `$E0` to `$FE`, only even ones.
const fn is_sid(b: u8) -> bool {
    b & 1 == 0 && (b >= 0x42 && b <= 0x7F || b >= 0xE0)
}

/// The two bytes of the address, low byte first, and what follows.
const fn split_address(file: &'static [u8]) -> Option<(u16, &'static [u8])> {
    if file.len() < 6 {
        return None;
    }
    Some((file[1] as u16 * 256 + file[0] as u16, file.split_at(2).1))
}
