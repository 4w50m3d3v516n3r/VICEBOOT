//! The C64's memory map: what is at which address when the C64 starts.
//!
//! | Address | What is there |
//! |---|---|
//! | `$0000`–`$00FF` | zero page: memory with shorter, faster instructions |
//! | `$0100`–`$01FF` | the processor's stack |
//! | `$0200`–`$03FF` | variables of BASIC and the KERNAL |
//! | `$0400`–`$07FF` | the screen (1000 bytes) and the sprite pointers |
//! | `$0801`–`$CFFF` | your program, its variables and free memory |
//! | `$D000`–`$DFFF` | the chips: VIC, SID, colour RAM, CIAs |
//! | `$E000`–`$FFFF` | the KERNAL, the C64's built-in operating system |
//!
//! (BASIC is at `$A000`–`$BFFF` while the C64 waits for commands; a program made with
//! this SDK switches it off and has that memory for itself.)
//!
//! The constants are plain addresses (`u16`), for `mem::ram_read`, `mem::fill` and your own
//! pointers. Where ROM or the chips lie over RAM, `$01` decides what the processor sees
//! ([`cpu::CpuPort`](crate::cpu::CpuPort)).
//!
//! Sources: *Mapping the Commodore 64* (c64ref `c64mem`), the KERNAL and BASIC
//! listings in `c64-rom-src/`.

/// Zero page, `$0000`–`$00FF`: the 256 bytes the 6502 reaches with shorter, faster
/// instructions. `$00` and `$01` are the processor's port ([`crate::cpu`]); `$02`–`$8F` are
/// BASIC's, `$90`–`$FF` the KERNAL's.
///
/// ```ignore
/// use c64::sys::map;
/// // Address $C5 is the KERNAL's: the number of the key that is held down now, 64 for none.
/// let key = mem::ram_read(map::ZERO_PAGE + 0xC5);
/// ```
pub const ZERO_PAGE: u16 = 0x0000;
/// The 6502 stack, `$0100`–`$01FF`: return addresses of `jsr` and interrupts. It fills from
/// `$01FF` downwards. (Compiled Rust keeps its own variables on a second stack, see
/// [`UPPER_RAM`].)
///
/// ```ignore
/// use c64::sys::map;
/// // It fills from the top, $01FF, downwards.
/// let first = mem::ram_read(map::STACK + 0xFF);
/// ```
pub const STACK: u16 = 0x0100;
/// The KERNAL's RAM vectors, `$0314` (IRQ) to `$0332` (SAVE): addresses the KERNAL jumps
/// through, so a program can put its own routine in between. `c64-kernal` has them typed.
///
/// ```ignore
/// use c64::sys::map;
/// // The first one: where interrupts go.
/// let low = mem::ram_read(map::VECTORS);
/// let high = mem::ram_read(map::VECTORS + 1);
/// println!("${high:02X}{low:02X}");
/// ```
pub const VECTORS: u16 = 0x0314;
/// Cassette buffer, `$033C`–`$03FB`: 192 bytes, free while no tape is used.
///
/// ```ignore
/// use c64::sys::map;
/// // Room for three sprites: $0340, $0380, $03C0 (multiples of 64; the third ends at $03FE, in unused bytes).
/// static BALL: [u8; 63] = [0xFF; 63];
/// VideoLayout::START.load_sprite(Sprite::S0, map::CASSETTE_BUFFER + 4, &BALL);
/// ```
pub const CASSETTE_BUFFER: u16 = 0x033C;
/// The text screen at start-up, `$0400`–`$07E7`: 1,000 bytes, one screen code per character,
/// row by row (40 × 25). Its colours are in the colour RAM ([`COLOR_RAM`]). `VideoLayout` in
/// `c64-mem` can put the screen elsewhere ([`vic::MEMORY`](crate::vic::MEMORY)).
///
/// ```ignore
/// use c64::sys::map;
/// mem::fill(map::SCREEN, 1000, b'*'); // stars everywhere
/// ```
pub const SCREEN: u16 = 0x0400;
/// The sprite pointers of the start-up screen, `$07F8`–`$07FF`, one byte per sprite: where its
/// 63 bytes are, as a block number of 64 bytes in the VIC's bank (13 is `$0340`). They are
/// always the last 8 bytes of the screen's 1 KB, so a screen elsewhere has its own.
///
/// ```ignore
/// use c64::sys::map;
/// // Sprite 0 looks like what is at 13 * 64 = $0340 (VideoLayout::load_sprite does it for you).
/// mem::ram_write(map::SPRITE_POINTERS, 13);
/// ```
pub const SPRITE_POINTERS: u16 = 0x07F8;
/// Start of BASIC programs, `$0801` (and of a `.prg` built with c64-rs, after its
/// BASIC `SYS` line).
///
/// ```ignore
/// use c64::sys::map;
/// println!("This program has {} bytes", mem::program_end() - map::BASIC_START);
/// ```
pub const BASIC_START: u16 = 0x0801;
/// BASIC ROM, `$A000`–`$BFFF`, 8 KB (RAM below it). A program of this SDK starts with it
/// switched off: RAM there.
///
/// ```ignore
/// use c64::sys::map;
/// // BASIC is switched off: the memory below it belongs to your program.
/// if mem::program_end() <= map::BASIC_ROM {
///     println!("8 KB free from $A000 on");
/// }
/// ```
pub const BASIC_ROM: u16 = 0xA000;
/// RAM at `$C000`–`$CFFF`, 4 KB that BASIC doesn't use.
///
/// ```ignore
/// use c64::sys::map;
/// // With this SDK your program's stack is here: it begins at $CFFF and grows down.
/// assert!(mem::program_end() < map::UPPER_RAM);
/// ```
pub const UPPER_RAM: u16 = 0xC000;
/// The I/O area, `$D000`–`$DFFF`: the chips' registers and the colour RAM, when `$01`
/// shows them. Otherwise the character ROM or RAM is there ([`cpu::CpuPort`](crate::cpu::CpuPort)).
///
/// ```ignore
/// use c64::sys::map;
/// assert!(vic::BORDER.addr() >= map::IO); // all chips are from here on
/// ```
pub const IO: u16 = 0xD000;
/// The character ROM, `$D000`–`$DFFF`: the shapes of the two built-in character sets, 8 bytes
/// a character. The processor sees it here when `$01` bit 2 is clear; the VIC sees it at
/// `$1000` of banks 0 and 2.
///
/// ```ignore
/// use c64::sys::map;
/// // The shape of the character with screen code 1: 8 rows of dots.
/// let shape: [u8; 8] = mem::with(mem::Config::Char, || {
///     // SAFETY: the character ROM is visible now.
///     unsafe { core::ptr::read_volatile((map::CHAR_ROM + 8) as *const [u8; 8]) }
/// });
/// ```
pub const CHAR_ROM: u16 = 0xD000;
/// The VIC-II's registers, `$D000`–`$D02E` ([`crate::vic`]).
///
/// ```ignore
/// use c64::sys::map;
/// assert_eq!(vic::BORDER.addr(), map::VIC + 0x20); // register 32
/// ```
pub const VIC: u16 = 0xD000;
/// The SID's registers, `$D400`–`$D41C` ([`crate::sid`]).
///
/// ```ignore
/// use c64::sys::map;
/// assert_eq!(sid::MODE_VOLUME.addr(), map::SID + 24); // register 24
/// ```
pub const SID: u16 = 0xD400;
/// The colour RAM, `$D800`–`$DBFF`: a colour for each character of the screen
/// ([`crate::color_ram`]).
///
/// ```ignore
/// use c64::sys::map;
/// mem::fill(map::COLOR_RAM, 40, Color::Yellow as u8); // the first row of text turns yellow
/// ```
pub const COLOR_RAM: u16 = 0xD800;
/// CIA 1's registers, `$DC00`–`$DC0F`: keyboard, joysticks, the KERNAL's timer
/// ([`crate::cia::CIA1`]).
///
/// ```ignore
/// use c64::sys::map;
/// assert_eq!(cia::CIA1.base(), map::CIA1);
/// ```
pub const CIA1: u16 = 0xDC00;
/// CIA 2's registers, `$DD00`–`$DD0F`: serial bus, userport, the VIC's bank
/// ([`crate::cia::CIA2`]).
///
/// ```ignore
/// use c64::sys::map;
/// assert_eq!(cia::CIA2.base(), map::CIA2);
/// ```
pub const CIA2: u16 = 0xDD00;
/// Expansion port I/O 1 (cartridges), `$DE00`–`$DEFF`: registers of a cartridge, if one is
/// plugged in and has some.
///
/// ```ignore
/// use c64::sys::map;
/// use c64::sys::reg::RW;
/// // SAFETY: your cartridge has a register there.
/// const LIGHTS: RW<u8> = unsafe { RW::at(map::IO1) };
/// LIGHTS.write(0xFF);
/// ```
pub const IO1: u16 = 0xDE00;
/// Expansion port I/O 2 (cartridges), `$DF00`–`$DFFF`, as [`IO1`]. (VICE's debug cartridge
/// at $D7FF is separate.)
///
/// ```ignore
/// use c64::sys::map;
/// use c64::sys::reg::RO;
/// // SAFETY: your cartridge has a register there.
/// const SENSOR: RO<u8> = unsafe { RO::at(map::IO2) };
/// let value = SENSOR.read();
/// ```
pub const IO2: u16 = 0xDF00;
/// KERNAL ROM, `$E000`–`$FFFF`, 8 KB (RAM below it): the C64's operating system, with the
/// processor's vectors at its end.
///
/// ```ignore
/// use c64::sys::map;
/// // There is RAM behind the ROM. Writing always reaches it, and ram_read looks there, too.
/// mem::ram_write(map::KERNAL_ROM, 42);
/// assert_eq!(mem::ram_read(map::KERNAL_ROM), 42);
/// ```
pub const KERNAL_ROM: u16 = 0xE000;
/// The processor's NMI vector, `$FFFA`–`$FFFB`: where it goes on a non-maskable interrupt
/// (the RESTORE key, CIA 2). In the KERNAL ROM it is `$FE43`; with the KERNAL switched
/// off, the RAM below is read.
///
/// ```ignore
/// use c64::sys::map;
/// // Where the processor goes when somebody presses RESTORE.
/// // SAFETY: these two bytes can always be read.
/// let routine = unsafe { core::ptr::read_volatile(map::NMI_VECTOR as *const u16) };
/// println!("${routine:04X}");
/// ```
pub const NMI_VECTOR: u16 = 0xFFFA;
/// The processor's reset vector, `$FFFC`–`$FFFD`: where it starts after power-on or reset,
/// `$FCE2` in the KERNAL ROM.
///
/// ```ignore
/// use c64::sys::map;
/// // Where it starts when you switch the C64 on: $FCE2.
/// // SAFETY: these two bytes can always be read.
/// let routine = unsafe { core::ptr::read_volatile(map::RESET_VECTOR as *const u16) };
/// println!("${routine:04X}");
/// ```
pub const RESET_VECTOR: u16 = 0xFFFC;
/// The processor's IRQ/BRK vector, `$FFFE`–`$FFFF`: where it goes for each interrupt
/// request (VIC, CIA 1) and each `BRK`. `$FF48` in the KERNAL ROM, which goes on through
/// [`VECTORS`]; with the KERNAL switched off, the RAM below is read.
///
/// ```ignore
/// use c64::sys::map;
/// // Where it goes for each interrupt.
/// // SAFETY: these two bytes can always be read.
/// let routine = unsafe { core::ptr::read_volatile(map::IRQ_VECTOR as *const u16) };
/// println!("${routine:04X}");
/// ```
pub const IRQ_VECTOR: u16 = 0xFFFE;
