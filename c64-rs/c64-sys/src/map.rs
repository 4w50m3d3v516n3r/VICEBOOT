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
//! Sources: *Mapping the Commodore 64* (c64ref `c64mem`), the KERNAL and BASIC
//! listings in `c64-rom-src/`.

/// Zero page; $02–$8F are BASIC's, $90–$FF the KERNAL's.
pub const ZERO_PAGE: u16 = 0x0000;
/// The 6502 stack, $0100–$01FF.
pub const STACK: u16 = 0x0100;
/// The KERNAL's RAM vectors ($0314 IRQ … $0332 SAVE); `c64-kernal` has them typed.
pub const VECTORS: u16 = 0x0314;
/// Cassette buffer, $033C–$03FB: free while no tape is used.
pub const CASSETTE_BUFFER: u16 = 0x033C;
/// The text screen at start-up ($0400–$07E7).
pub const SCREEN: u16 = 0x0400;
/// The sprite pointers of the start-up screen ($07F8–$07FF).
pub const SPRITE_POINTERS: u16 = 0x07F8;
/// Start of BASIC programs (and of a `.prg` built with c64-rs, after its
/// BASIC `SYS` line).
pub const BASIC_START: u16 = 0x0801;
/// BASIC ROM, $A000–$BFFF (RAM below it).
pub const BASIC_ROM: u16 = 0xA000;
/// Free RAM, $C000–$CFFF (BASIC doesn't use it).
pub const UPPER_RAM: u16 = 0xC000;
/// I/O area (or character ROM, or RAM), $D000–$DFFF.
pub const IO: u16 = 0xD000;
/// Character ROM (the CPU sees it when `$01` bit 2 is clear), $D000–$DFFF.
pub const CHAR_ROM: u16 = 0xD000;
/// VIC-II registers ([`crate::vic`]).
pub const VIC: u16 = 0xD000;
/// SID registers ([`crate::sid`]).
pub const SID: u16 = 0xD400;
/// Colour RAM ([`crate::color_ram`]).
pub const COLOR_RAM: u16 = 0xD800;
/// CIA 1 ([`crate::cia::CIA1`]).
pub const CIA1: u16 = 0xDC00;
/// CIA 2 ([`crate::cia::CIA2`]).
pub const CIA2: u16 = 0xDD00;
/// Expansion port I/O 1 (cartridges), $DE00–$DEFF.
pub const IO1: u16 = 0xDE00;
/// Expansion port I/O 2 (cartridges; VICE's debug cartridge at $D7FF is
/// separate), $DF00–$DFFF.
pub const IO2: u16 = 0xDF00;
/// KERNAL ROM, $E000–$FFFF (RAM below it).
pub const KERNAL_ROM: u16 = 0xE000;
/// The CPU's NMI vector.
pub const NMI_VECTOR: u16 = 0xFFFA;
/// The CPU's reset vector.
pub const RESET_VECTOR: u16 = 0xFFFC;
/// The CPU's IRQ/BRK vector.
pub const IRQ_VECTOR: u16 = 0xFFFE;
