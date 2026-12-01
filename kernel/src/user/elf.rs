//! Loads a static x86-64 ELF executable into user space (Phase 8).
//!
//! `ET_EXEC` at its own addresses, or a static PIE (`ET_DYN` without an
//! interpreter, musl's `rcrt1` relocates itself) at `PIE_BASE`. Dynamic
//! executables (`PT_INTERP`) are refused: there is no dynamic linker.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::memory::PAGE;
use crate::memory::paging::{self, USER_TOP};

pub const PIE_BASE: u64 = 0x40_0000;

pub struct Loaded {
    pub entry: u64,
    /// Where the program headers are in user memory (AT_PHDR), their count and size.
    pub phdr: u64,
    pub phnum: u64,
    pub phent: u64,
    /// First page after the highest segment (start of the brk heap).
    pub end: u64,
    /// Mapped pages (start, count), for unmapping.
    pub maps: Vec<(u64, u64)>,
}

fn u16_at(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}
fn u64_at(d: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(d[o..o + 8].try_into().unwrap())
}

const PT_LOAD: u32 = 1;
const PT_INTERP: u32 = 3;
const PT_PHDR: u32 = 6;

pub fn load(d: &[u8]) -> Result<Loaded, String> {
    if d.len() < 64 || d[0..4] != [0x7F, b'E', b'L', b'F'] || d[4] != 2 || d[5] != 1 {
        return Err("not a 64-bit little-endian ELF file".into());
    }
    let etype = u16_at(d, 16);
    if u16_at(d, 18) != 62 {
        return Err("not an x86-64 executable".into());
    }
    let bias = match etype {
        2 => 0,
        3 => PIE_BASE,
        t => return Err(format!("ELF type {t} is not an executable")),
    };
    let entry = u64_at(d, 24) + bias;
    let (phoff, phent, phnum) = (u64_at(d, 32) as usize, u16_at(d, 54) as usize, u16_at(d, 56) as usize);
    if phent < 56 || phoff.checked_add(phent * phnum).is_none_or(|e| e > d.len()) {
        return Err("program headers outside the file".into());
    }
    struct Seg {
        vaddr: u64,
        memsz: u64,
        filesz: u64,
        offset: u64,
        w: bool,
        x: bool,
    }
    let mut segs = Vec::new();
    let mut phdr = None;
    for i in 0..phnum {
        let h = &d[phoff + i * phent..phoff + (i + 1) * phent];
        let (ty, flags) = (u32_at(h, 0), u32_at(h, 4));
        match ty {
            PT_INTERP => return Err("dynamically linked (has an interpreter); only static programs run".into()),
            PT_PHDR => phdr = Some(u64_at(h, 16) + bias),
            PT_LOAD => {
                let s = Seg { offset: u64_at(h, 8), vaddr: u64_at(h, 16) + bias, filesz: u64_at(h, 32), memsz: u64_at(h, 40), w: flags & 2 != 0, x: flags & 1 != 0 };
                if s.filesz > s.memsz || s.offset.checked_add(s.filesz).is_none_or(|e| e > d.len() as u64) {
                    return Err("segment data outside the file".into());
                }
                if s.vaddr < PAGE || s.vaddr.checked_add(s.memsz).is_none_or(|e| e > USER_TOP / 2) {
                    return Err(format!("segment at {:#x} outside user space", s.vaddr));
                }
                segs.push(s);
            }
            _ => {}
        }
    }
    if segs.is_empty() {
        return Err("no loadable segments".into());
    }
    // Pages and their combined permissions (segments may share a page).
    let mut pages: BTreeMap<u64, (bool, bool)> = BTreeMap::new();
    for s in &segs {
        let mut p = s.vaddr & !(PAGE - 1);
        while p < s.vaddr + s.memsz {
            let e = pages.entry(p).or_insert((false, false));
            e.0 |= s.w;
            e.1 |= s.x;
            p += PAGE;
        }
    }
    let mut maps = Vec::new();
    for &p in pages.keys() {
        if let Err(e) = paging::map_user(p, 1, true, false) {
            for &(a, n) in &maps {
                paging::unmap_user(a, n);
            }
            return Err(format!("mapping {p:#x}: {e}"));
        }
        maps.push((p, 1));
    }
    for s in &segs {
        // SAFETY: every page of the segment was just mapped writable.
        unsafe { core::ptr::copy_nonoverlapping(d.as_ptr().add(s.offset as usize), s.vaddr as *mut u8, s.filesz as usize) };
    }
    for (&p, &(w, x)) in &pages {
        paging::protect_user(p, 1, w, x);
    }
    // AT_PHDR: from PT_PHDR, or the loaded segment that contains the headers.
    let phdr = phdr
        .or_else(|| segs.iter().find(|s| s.offset <= phoff as u64 && (phoff as u64) < s.offset + s.filesz).map(|s| s.vaddr + phoff as u64 - s.offset))
        .ok_or("program headers are not loaded")?;
    let end = segs.iter().map(|s| s.vaddr + s.memsz).max().unwrap().next_multiple_of(PAGE);
    Ok(Loaded { entry, phdr, phnum: phnum as u64, phent: phent as u64, end, maps })
}
