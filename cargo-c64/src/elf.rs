//! Reads what the report needs from the linker's `.elf` file (32 bit, little endian): the
//! sections and the symbols, which are the names and places of functions and data.

use crate::R;

pub struct Section {
    pub name: String,
    pub addr: u32,
    pub size: u32,
    /// Has a place in the C64's memory.
    pub alloc: bool,
    /// Is in the file (not only reserved, as variables that start with 0 are).
    pub in_file: bool,
    /// Holds instructions.
    pub exec: bool,
    /// Where its bytes begin in the `.elf` file.
    pub offset: u32,
}

pub struct Symbol {
    pub name: String,
    pub addr: u32,
    pub size: u32,
    /// Index into `sections`; None for plain numbers (addresses in the ROM).
    pub section: Option<usize>,
}

pub struct Elf {
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
}

impl Elf {
    pub fn parse(f: &[u8]) -> R<Elf> {
        parse(f).ok_or_else(|| "the linker's .elf file is damaged or of another kind".into())
    }

    pub fn symbol(&self, name: &str) -> Option<u32> {
        self.symbols.iter().find(|s| s.name == name).map(|s| s.addr)
    }
}

fn parse(f: &[u8]) -> Option<Elf> {
    let u16_at = |o: usize| f.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| f.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    // 32 bit, little endian.
    if f.get(..6)? != b"\x7FELF\x01\x01" {
        return None;
    }
    let text = |at: usize| {
        let s = f.get(at..)?;
        Some(String::from_utf8_lossy(&s[..s.iter().position(|b| *b == 0)?]).into_owned())
    };
    let (headers, size, count, names) = (u32_at(0x20)? as usize, u16_at(0x2E)? as usize, u16_at(0x30)? as usize, u16_at(0x32)? as usize);
    let header = |i: usize| -> Option<[u32; 10]> {
        let mut h = [0; 10];
        for (k, v) in h.iter_mut().enumerate() {
            *v = u32_at(headers + i * size + 4 * k)?;
        }
        Some(h)
    };
    let name_table = header(names)?[4] as usize;
    let mut e = Elf { sections: Vec::new(), symbols: Vec::new() };
    for i in 0..count {
        // name, type, flags, address, offset, size, link, info, align, entry size
        let h = header(i)?;
        e.sections.push(Section { name: text(name_table + h[0] as usize)?, addr: h[3], size: h[5], alloc: h[2] & 2 != 0, in_file: h[1] != 8, exec: h[2] & 4 != 0, offset: h[4] });
        if h[1] == 2 {
            let strings = header(h[6] as usize)?[4] as usize;
            for s in 0..h[5] as usize / 16 {
                let o = h[4] as usize + 16 * s;
                let section = u16_at(o + 14)? as usize;
                e.symbols.push(Symbol {
                    name: text(strings + u32_at(o)? as usize)?,
                    addr: u32_at(o + 4)?,
                    size: u32_at(o + 8)?,
                    section: (section != 0 && section < count).then_some(section),
                });
            }
        }
    }
    Some(e)
}
