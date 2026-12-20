//! The RAM disk as a drive of the KERNAL (ADR 0083, addendum 2): `LOAD"NAME",12`, `SAVE"NAME",12` and
//! `OPEN 2,12,2,"NAME,S,W"` from BASIC, and from every program that loads, saves and opens files through the KERNAL.
//!
//! Two parts in 6502 (`asm/drive/`): 512 bytes that stay at `$CE00`–`$CFFF`, hooked into the KERNAL's vectors, and a
//! work area from `$8800` (up to `drv_work_top`, at most 6 KB) that the resident part swaps in for each OPEN, CLOSE,
//! LOAD and SAVE of our device, and for a byte at the start of a block, and out again afterwards. The program's own bytes
//! there wait in the expansion meanwhile. The resident part is built twice, for an REU and for a GeoRAM.

use super::RamDisk;
use crate::{Expansion, Kind};

#[allow(dead_code)]
mod symbols {
    include!(concat!(env!("OUT_DIR"), "/drive_syms.rs"));
}
use symbols::{C64_RD, DRV_HOOKS, DRV_SLOT, DRV_WORK_TOP, R_DEVICE, R_OLD, R_SWAP};

static WORK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-work.bin"));
static RESIDENT_REU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-resident-reu.bin"));
static RESIDENT_GEO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-resident-geo.bin"));

/// Where the work area is swapped in, and its size.
const WORK_AT: u16 = 0x8800;
const WORK_LEN: u32 = 0x1800;
/// The resident part.
const HERE: u16 = 0xCE00;
const HERE_LEN: u16 = 0x200;
/// The KERNAL's vectors from OPEN (`$031A`) to SAVE (`$0332`), 13 words.
const VECTORS: u16 = 0x031A;
const SIGNATURE: &[u8; 8] = b"C64RSDRV";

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
    /// uses the drive), and 6.5 KB of the expansion (a claim called `ramdrive`). Each LOAD, SAVE, OPEN and CLOSE, and
    /// every 256th byte of a file, swaps the drive's 4.8 KB of code at `$8800` with what is there and back; interrupts
    /// wait meanwhile. The other bytes go straight between the expansion and the program.
    ///
    /// The drive loads and saves what a 1541 does: `LOAD"NAME",12,1` at the file's own address, `,12` (or `,12,0`) at
    /// BASIC's, VERIFY, `@:` in front of a name to replace a file, `*` and `?` in names. A LOAD that would overwrite
    /// `$CE00`–`$CFFF` stops with ?OUT OF MEMORY. Its files open as a 1541's do: secondary address 0 reads a program,
    /// 1 writes one, 2 to 14 a file of the type and mode after the name (`,S,W` a new sequential file, `,A` writes
    /// on at its end, `,P,R` reads a program); four at a time. The status is 64 with a file's last byte. So far a file
    /// that isn't there, or a fifth one, can be told only by the status 66 at the first GET#; the error channel 15,
    /// the directory (`LOAD"$",12`) and the drive's commands still go to the serial bus, where there is no drive 12.
    /// CLALL (and BASIC's CLR and RUN) leaves the drive's files open: CLOSE them, or open their secondary address again.
    ///
    /// A LOAD of 8,000 bytes takes 57,400 cycles with an REU (a seventeenth of a second) and 455,300 with a GeoRAM,
    /// most of which is swapping the drive's code in and out; a SAVE 110,500 and 565,900. A byte through CHROUT and
    /// CHRIN takes 439 and 529 cycles with an REU, 1,518 and 1,595 with a GeoRAM, 213 of them the call itself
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
            Some(r) => r,
            None => expansion.claim("ramdrive", WORK_LEN + HERE_LEN as u32)?,
        };
        remove_drive();
        // The work image as it was built, and the disk in the core's control block.
        place.write(0, WORK);
        place.fill(WORK.len() as u32, WORK_LEN - WORK.len() as u32, 0);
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
                // The GeoRAM's registers for the work image's first page, and the page after the work area.
                poke(R_SWAP + 3, (page & 63) as u8);
                poke(R_SWAP + 4, (page >> 6) as u8);
                poke(R_SWAP + 7, (DRV_WORK_TOP >> 8) as u8);
            } else {
                // The REU's: the expansion's address and the length.
                poke(R_SWAP + 3, page as u8);
                poke(R_SWAP + 4, (page >> 8) as u8);
                poke16(R_SWAP + 5, DRV_WORK_TOP - WORK_AT);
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
