//! The RAM disk as a drive of the KERNAL (ADR 0083, addendum 2): `LOAD"NAME",12` and `SAVE"NAME",12` from BASIC, and
//! from every program that loads and saves through the KERNAL.
//!
//! Two parts in 6502 (`asm/drive/`): 512 bytes that stay at `$CE00`–`$CFFF`, hooked into the KERNAL's vectors, and 6 KB
//! that the resident part swaps in at `$8800`–`$9FFF` for each LOAD or SAVE of our device and out again afterwards.
//! The program's own bytes there wait in the expansion meanwhile.

use super::RamDisk;
use crate::{Expansion, Kind};

#[allow(dead_code)]
mod symbols {
    include!(concat!(env!("OUT_DIR"), "/drive_syms.rs"));
}
use symbols::{C64_RD, DRV_HOOKS, DRV_SLOT, R_DEVICE, R_KIND, R_OLD, R_SWAP};

static WORK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-work.bin"));
static RESIDENT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drive-resident.bin"));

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
    /// BASIC load and save on it, and so does every program that loads through the KERNAL.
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
    /// replaces it. It needs `$CE00`–`$CFFF` for itself (a program that writes there crashes the C64 at its next
    /// LOAD or SAVE), and 6.5 KB of the expansion (a claim called `ramdrive`). Each LOAD or SAVE swaps `$8800`–`$9FFF`
    /// with the drive's code in the expansion and back; interrupts wait meanwhile.
    ///
    /// The drive loads and saves what a 1541 does: `LOAD"NAME",12,1` at the file's own address, `,12` (or `,12,0`) at
    /// BASIC's, VERIFY, `@:` in front of a name to replace a file, `*` and `?` in names. A LOAD that would overwrite
    /// `$CE00`–`$CFFF` stops with ?OUT OF MEMORY. So far only these: OPEN with this device number, the directory
    /// (`LOAD"$",12`) and the drive's commands still go to the serial bus, where there is no drive 12.
    ///
    /// A LOAD of 8,000 bytes takes 61,100 cycles with an REU (a sixteenth of a second) and 503,500 with a GeoRAM, two
    /// thirds of which is swapping the drive's 6 KB in and out; a SAVE 113,800 and 608,100 (measured in `ramdrive_reu`
    /// and `ramdrive_georam`).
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
        let kind = (self.region.kind == Kind::GeoRam) as u8;
        let mut disk = [0u8; 8];
        disk[..2].copy_from_slice(&((self.region.start >> 8) as u16).to_le_bytes());
        disk[2..4].copy_from_slice(&self.blocks.to_le_bytes());
        disk[4..6].copy_from_slice(&self.directory.to_le_bytes());
        disk[6] = kind;
        place.write((C64_RD - WORK_AT) as u32, &disk);
        let page = (place.start >> 8) as u16;
        place.write((DRV_SLOT - WORK_AT) as u32, &page.to_le_bytes());
        // SAFETY: $CE00-$CFFF belong to no part of this program (checked above), and nothing is hooked to them yet.
        unsafe {
            core::ptr::copy_nonoverlapping(RESIDENT.as_ptr(), HERE as *mut u8, RESIDENT.len());
            poke(R_DEVICE, device);
            poke(R_KIND, kind);
            poke(R_SWAP + 3, page as u8);
            poke(R_SWAP + 4, (page >> 8) as u8);
        }
        c64_mem::without_irqs(|| {
            for i in 0..26 {
                // SAFETY: the KERNAL's vectors, and the resident part's copy of them.
                unsafe { poke(R_OLD + i, peek(VECTORS + i)) };
            }
            for i in 0..13 {
                let hook = hook(i);
                if hook != 0 {
                    // SAFETY: the KERNAL's vector, pointed at the resident part, interrupts off.
                    unsafe { poke16(VECTORS + 2 * i, hook) };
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
        for i in 0..13 {
            let hook = hook(i);
            // SAFETY: the KERNAL's vectors; only those that still point at the drive go back.
            unsafe {
                if hook != 0 && peek16(VECTORS + 2 * i) == hook {
                    poke16(VECTORS + 2 * i, peek16(R_OLD + 2 * i));
                }
            }
        }
        // SAFETY: the drive's own signature: no longer a drive here.
        unsafe { poke(HERE, 0) };
    });
    true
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
