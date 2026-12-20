//! The RAM disk as a drive of the KERNAL (ADR 0083, addendum 2): `LOAD"NAME",12`, `SAVE"NAME",12` and
//! `OPEN 2,12,2,"NAME,S,W"` from BASIC, and from every program that loads, saves and opens files through the KERNAL.
//!
//! Two parts in 6502 (`asm/drive/`): 512 bytes that stay at `$CE00`–`$CFFF`, hooked into the KERNAL's vectors, and a
//! work area from `$8800` to `$9FFF`. The resident part swaps the work area's common part (up to `drv_common_top`) in
//! for each OPEN, CLOSE, LOAD and SAVE of our device, and for a byte at the start of a block, and out again afterwards;
//! LOAD, SAVE, OPEN and the command channel bring in an overlay after it from its copy in the expansion. The program's
//! own bytes there wait in the expansion meanwhile. The resident part is built twice, for an REU and for a GeoRAM.
//!
//! The drive's claim in the expansion (`ramdrive`): the work image (6 KB), a copy of the resident part, the command
//! channel's page, the directory's, and the overlays, 2 KB each.

use super::RamDisk;
use crate::{Expansion, Kind};

#[allow(dead_code)]
mod symbols {
    include!(concat!(env!("OUT_DIR"), "/drive_syms.rs"));
}
use symbols::{C64_RD, DRV_COMMON_TOP, DRV_HOOKS, DRV_SLOT, R_DEVICE, R_OLD, R_SWAP_GEO, R_SWAP_REU};

static WORK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-work.bin"));
static RESIDENT_REU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-resident-reu.bin"));
static RESIDENT_GEO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-resident-geo.bin"));
/// The overlays, in the order of `OVL_*` in `asm/drive/drive.inc`.
static OVERLAYS: [&[u8]; 3] = [
    include_bytes!(concat!(env!("OUT_DIR"), "/drive-ovl-command.bin")),
    include_bytes!(concat!(env!("OUT_DIR"), "/drive-ovl-load.bin")),
    include_bytes!(concat!(env!("OUT_DIR"), "/drive-ovl-open.bin")),
];

/// Where the work area is swapped in, and its size.
const WORK_AT: u16 = 0x8800;
const WORK_LEN: u32 = 0x1800;
/// The resident part.
const HERE: u16 = 0xCE00;
const HERE_LEN: u16 = 0x200;
/// The KERNAL's vectors from OPEN (`$031A`) to SAVE (`$0332`), 13 words.
const VECTORS: u16 = 0x031A;
const SIGNATURE: &[u8; 8] = b"C64RSDRV";
/// The overlays' copies in the claim (`PAGE_OVL` and `OVL_PAGES` in `asm/drive/drive.inc`), and the claim's size.
const OVERLAY_AT: u32 = 0x1C00;
const OVERLAY_LEN: u32 = 0x800;
const CLAIM: u32 = OVERLAY_AT + OVERLAYS.len() as u32 * OVERLAY_LEN;

impl RamDisk {
    /// Makes the RAM disk a drive of the KERNAL with the number `device`: `LOAD"GAME",12` and `SAVE"GAME",12` from
    /// BASIC load and save on it, `OPEN`, `PRINT#` and `GET#` write and read its files, and so does every program that
    /// uses the KERNAL for its files.
    ///
    /// ```ignore
    /// # #![no_std]
    /// # #![no_main]
    /// # use c64::prelude::*;
    /// // The drive's 512 bytes at $CE00-$CFFF must stay free: the program's stack begins below them.
    /// c64::main!(start, stack_top = 0xCE00);
    ///
    /// fn start() {
    ///     let mut found = expansion::find().expect("an expansion");
    ///     let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    ///     ram.install_drive(&mut found, 12).expect("room for the drive");
    /// }
    /// ```
    ///
    /// It stays after the program has ended, until the C64 is reset or [`remove_drive`] is called; installing it again
    /// replaces it. It needs `$CE00`–`$CFFF` for itself (a program that writes there crashes the C64 the next time it
    /// uses the drive), and 13 KB of the expansion (a claim called `ramdrive`). Each LOAD, SAVE, OPEN and CLOSE, and
    /// every 256th byte of a file, swaps the drive's 3.9 KB of code at `$8800` with what is there and back; LOAD, SAVE,
    /// OPEN of a file and the error channel bring in 2 KB more after it, up to `$9FFF`. Interrupts wait meanwhile. The
    /// other bytes go straight between the expansion and the program.
    ///
    /// The drive loads and saves what a 1541 does: `LOAD"NAME",12,1` at the file's own address, `,12` (or `,12,0`) at
    /// BASIC's, VERIFY, `@:` in front of a name to replace a file, `*` and `?` in names. A LOAD that would overwrite
    /// `$CE00`–`$CFFF` stops with ?OUT OF MEMORY. Its files open as a 1541's do: secondary address 0 reads a program,
    /// 1 writes one, 2 to 14 a file of the type and mode after the name (`,S,W` a new sequential file, `,A` writes
    /// on at its end, `,P,R` reads a program); four at a time. The status is 64 with a file's last byte.
    ///
    /// The error channel 15 tells what went wrong, in a 1541's words: `73,C64-RS RAM DRIVE,00,00` first, then
    /// `00, OK,00,00`, `62, FILE NOT FOUND,00,00` and the others. Commands written to it (`PRINT#15,"S:OLD*"`, or as the
    /// name of `OPEN 15,12,15`) work as on a 1541: `S:` scratches files, `R:NEW=OLD` renames one, `C:NEW=A,B` copies
    /// files into a new one, `N:NAME` empties the disk, `I`, `V` and `UJ` are there. Closing channel 15 closes all of
    /// the drive's files. `LOAD"$",12` loads the directory as a 1541 lists it (`$:A*` only the files that fit), and
    /// `OPEN 1,12,0,"$"` reads it, one listing at a time (on every secondary address: a 1541 gives its raw directory
    /// blocks on the others). CLALL (and BASIC's CLR and RUN) leaves the drive's files open: CLOSE them, or open their
    /// secondary address again. The SDK's own [`file`](c64_kernal::file) and [`disk`](c64_kernal::disk) work with it
    /// too, after `disk::select(12)`.
    ///
    /// A program started afterwards that doesn't keep `$CE00`–`$CFFF` free (its stack begins at `$D000`, as without
    /// `stack_top`) takes the drive away at its start, as `c64::main!` gives the KERNAL's vectors back to the ROM:
    /// install it again then. The RAM disk and its files stay.
    ///
    /// RUN/STOP+RESTORE takes the drive away as well: the KERNAL gives itself its own routines back, as for every drive
    /// that lives in them. Install it again; the files are there. Pressed while the drive is at work (half a second
    /// for a LOAD with a GeoRAM), it also leaves the drive's code in `$8800`–`$9FFF` instead of the program's bytes.
    ///
    /// A LOAD of 8,000 bytes takes 64,700 cycles with an REU (a fifteenth of a second) and 512,400 with a GeoRAM,
    /// most of which is swapping the drive's code in and out; a SAVE 117,800 and 623,000. A byte through CHROUT and
    /// CHRIN takes 427 and 517 cycles with an REU, 1,337 and 1,398 with a GeoRAM, 211 of them the call itself
    /// (measured in `ramdrive_reu`, `ramdrive_georam`, `ramdrive_speed_reu` and `ramdrive_speed_georam`).
    ///
    /// Panics if `device` isn't 8 to 30, or if this program's stack or code reaches above `$CE00`. [`crate::Error::Full`]
    /// if the expansion has no room for the drive.
    pub fn install_drive(&self, expansion: &mut Expansion, device: u8) -> Result<(), crate::Error> {
        assert!((8..=30).contains(&device), "expansion::RamDisk::install_drive: a drive has a number from 8 to 30");
        assert!(
            c64_mem::stack_top() <= HERE && c64_mem::program_end() <= HERE,
            "expansion::RamDisk::install_drive: the drive needs $CE00-$CFFF: c64::main!(start, stack_top = 0xCE00)"
        );
        let place = match expansion.claimed("ramdrive") {
            Some(r) if r.len >= CLAIM => r,
            Some(_) => {
                // An older drive's, too small.
                expansion.release("ramdrive");
                expansion.claim("ramdrive", CLAIM)?
            }
            None => expansion.claim("ramdrive", CLAIM)?,
        };
        remove_drive();
        // The work image as it was built, and the disk in the core's control block.
        place.write(0, WORK);
        place.fill(WORK.len() as u32, WORK_LEN - WORK.len() as u32, 0);
        for (i, overlay) in OVERLAYS.iter().enumerate() {
            place.write(OVERLAY_AT + i as u32 * OVERLAY_LEN, overlay);
        }
        let geo = self.region.kind == Kind::GeoRam;
        let mut disk = [0u8; 8];
        disk[..2].copy_from_slice(&((self.region.start >> 8) as u16).to_le_bytes());
        disk[2..4].copy_from_slice(&self.blocks.to_le_bytes());
        disk[4..6].copy_from_slice(&self.directory.to_le_bytes());
        disk[6] = geo as u8;
        place.write((C64_RD - WORK_AT) as u32, &disk);
        let page = (place.start >> 8) as u16;
        place.write((DRV_SLOT - WORK_AT) as u32, &page.to_le_bytes());
        let resident = if geo { RESIDENT_GEO } else { RESIDENT_REU };
        // SAFETY: $CE00-$CFFF belong to no part of this program (checked above), and nothing is hooked to them yet.
        unsafe {
            core::ptr::copy_nonoverlapping(resident.as_ptr(), HERE as *mut u8, resident.len());
            poke(R_DEVICE, device);
            if geo {
                // The GeoRAM's registers for the work image's first page, and the page after the common part.
                poke(R_SWAP_GEO + 1, (page & 63) as u8);
                poke(R_SWAP_GEO + 2, (page >> 6) as u8);
                poke(R_SWAP_GEO + 3, (DRV_COMMON_TOP >> 8) as u8);
            } else {
                // The REU's: the expansion's address and the length.
                poke(R_SWAP_REU + 3, page as u8);
                poke(R_SWAP_REU + 4, (page >> 8) as u8);
                poke16(R_SWAP_REU + 5, DRV_COMMON_TOP - WORK_AT);
            }
        }
        c64_mem::without_irqs(|| {
            for (i, old) in hooked() {
                // SAFETY: the KERNAL's vector and the resident part's place for it; pointed at the resident part,
                // interrupts off.
                unsafe {
                    poke16(old, peek16(VECTORS + 2 * i));
                    poke16(VECTORS + 2 * i, hook(i));
                }
            }
        });
        // A copy of the resident part, for programs that overwrite it and want to bring it back.
        place.stash(WORK_LEN, HERE, HERE_LEN);
        Ok(())
    }
}

/// Takes the drive of [`RamDisk::install_drive`] out of the KERNAL's vectors: the KERNAL's own routines again, and
/// the device number belongs to a real drive, if there is one. `false` if no drive was installed.
///
/// ```ignore
/// if expansion::ramdisk::remove_drive() {
///     println!("drive 12 is a 1541 again");
/// }
/// ```
///
/// The RAM disk and its files stay.
pub fn remove_drive() -> bool {
    // SAFETY: reading memory.
    let here = (0..8).all(|i| unsafe { peek(HERE + i) } == SIGNATURE.get(i as usize).copied().unwrap_or(0));
    if !here {
        return false;
    }
    c64_mem::without_irqs(|| {
        for (i, old) in hooked() {
            // SAFETY: the KERNAL's vectors; only those that still point at the drive go back.
            unsafe {
                if peek16(VECTORS + 2 * i) == hook(i) {
                    poke16(VECTORS + 2 * i, peek16(old));
                }
            }
        }
        // SAFETY: the drive's own signature: no longer a drive here.
        unsafe { poke(HERE, 0) };
    });
    true
}

/// The vectors the drive hooks (0: OPEN, 12: SAVE), each with the resident part's place for the routine that was there
/// before: one after the other from `r_old`.
fn hooked() -> impl Iterator<Item = (u16, u16)> {
    (0..13).filter(|&i| hook(i) != 0).zip((R_OLD..).step_by(2))
}

/// The drive's hook for the KERNAL's vector `i` (0: OPEN, 12: SAVE), 0 where the KERNAL's own routine stays.
fn hook(i: u16) -> u16 {
    let at = (DRV_HOOKS - WORK_AT + 2 * i) as usize;
    match (WORK.get(at), WORK.get(at + 1)) {
        (Some(&low), Some(&high)) => u16::from_le_bytes([low, high]),
        _ => 0,
    }
}

unsafe fn peek(address: u16) -> u8 {
    // SAFETY: the caller's.
    unsafe { core::ptr::read_volatile(address as *const u8) }
}

unsafe fn poke(address: u16, value: u8) {
    // SAFETY: the caller's.
    unsafe { core::ptr::write_volatile(address as *mut u8, value) }
}

unsafe fn peek16(address: u16) -> u16 {
    // SAFETY: the caller's.
    unsafe { u16::from_le_bytes([peek(address), peek(address + 1)]) }
}

unsafe fn poke16(address: u16, value: u16) {
    // SAFETY: the caller's.
    unsafe {
        poke(address, value as u8);
        poke(address + 1, (value >> 8) as u8);
    }
}
