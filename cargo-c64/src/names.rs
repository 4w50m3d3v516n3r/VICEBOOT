//! The names of a program's functions and variables, for people and for VICE's monitor.

use std::fmt::Write;

use crate::R;
use crate::elf::Elf;

#[derive(Debug, PartialEq)]
pub struct Name {
    pub text: String,
    pub addr: u16,
    pub size: u16,
}

pub struct Names {
    /// Sorted by address.
    list: Vec<Name>,
}

/// `_ZN7my_game4play17h0123456789abcdefE` is how the compiler writes `my_game::play`.
pub(crate) fn readable(symbol: &str) -> String {
    let Some(mut rest) = symbol.strip_prefix("_ZN") else { return symbol.into() };
    let mut parts = Vec::new();
    while let Some(digits) = rest.find(|c: char| !c.is_ascii_digit()).filter(|n| *n > 0) {
        let Some(part) = rest[..digits].parse::<usize>().ok().and_then(|n| rest.get(digits..digits + n)) else { return symbol.into() };
        rest = &rest[digits + part.len()..];
        parts.push(part);
    }
    // The last part only makes the name unique.
    if parts.len() > 1 && parts.last().is_some_and(|p| p.len() == 17 && p.starts_with('h')) {
        parts.pop();
    }
    let mut t = parts.iter().map(|p| p.strip_prefix("_$").map_or(p.to_string(), |r| format!("${r}"))).collect::<Vec<_>>().join("::");
    for (code, sign) in [("$LT$", "<"), ("$GT$", ">"), ("$RF$", "&"), ("$BP$", "*"), ("$LP$", "("), ("$RP$", ")"), ("$C$", ","), ("$u20$", " "), ("$u7b$", "{"), ("$u7d$", "}"), ("$u5b$", "["), ("$u5d$", "]"), ("$u27$", "'"), ("..", "::")] {
        t = t.replace(code, sign);
    }
    t
}

impl Names {
    /// `program`: the name of the program's own crate; its functions go without it.
    pub fn new(elf: &Elf, program: &str) -> Names {
        let own = format!("{program}::");
        let mut list: Vec<Name> = elf
            .symbols
            .iter()
            .filter(|s| s.section.is_some_and(|i| elf.sections[i].alloc) && s.addr <= 0xFFFF)
            // Without a size: labels inside of assembly, and the linker's own.
            .filter(|s| s.size > 0 && !s.name.is_empty() && !s.name.starts_with('.') && !s.name.starts_with("anon."))
            .map(|s| {
                let text = readable(&s.name);
                Name { text: text.strip_prefix(&own).unwrap_or(&text).into(), addr: s.addr as u16, size: s.size.min(0xFFFF) as u16 }
            })
            .collect();
        list.sort_by(|a, b| a.addr.cmp(&b.addr).then(a.text.cmp(&b.text)));
        list.dedup();
        Names { list }
    }

    /// The function or variable with this name; its last part is enough if it is the only one.
    pub fn find(&self, text: &str) -> R<&Name> {
        let exact = |n: &&Name| n.text == text;
        let end = format!("::{text}");
        let mut found: Vec<&Name> = self.list.iter().filter(exact).collect();
        if found.is_empty() {
            found = self.list.iter().filter(|n| n.text.ends_with(&end)).collect();
        }
        match &found[..] {
            [one] => Ok(one),
            [] => Err(format!(
                "the program has no \"{text}\". The compiler builds small functions into those that call them; \
                 #[inline(never)] in the line above fn keeps one for itself"
            )),
            many => Err(format!("there are several: {}", many.iter().map(|n| format!("{} (${:04X})", n.text, n.addr)).collect::<Vec<_>>().join(", "))),
        }
    }

    /// `play+12`: where an address is.
    pub fn at(&self, addr: u16) -> Option<String> {
        let n = self.list.iter().rfind(|n| n.addr <= addr && addr - n.addr < n.size)?;
        Some(if n.addr == addr { n.text.clone() } else { format!("{}+{}", n.text, addr - n.addr) })
    }

    /// For VICE's monitor, one line for each: `al C:0810 .play`. It takes letters, digits and
    /// a few signs.
    pub fn labels(&self) -> String {
        let mut t = String::new();
        let mut seen = std::collections::HashSet::new();
        for n in &self.list {
            let label: String = n.text.chars().map(|c| if c.is_ascii_alphanumeric() || c == ':' { c } else { '_' }).collect();
            // Two with the same name: the address tells them apart.
            let label = if seen.insert(label.clone()) { label } else { format!("{label}_{:04x}", n.addr) };
            let _ = writeln!(t, "al C:{:04x} .{label}", n.addr);
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::{Section, Symbol};

    fn names() -> Names {
        let sections = vec![
            Section { name: ".text".into(), addr: 0x801, size: 0x1000, alloc: true, in_file: true, exec: false, offset: 0 },
            Section { name: ".comment".into(), addr: 0, size: 9, alloc: false, in_file: true, exec: false, offset: 0 },
        ];
        let s = |name: &str, addr, size, section| Symbol { name: name.into(), addr, size, section };
        let symbols = vec![
            s("main", 0x900, 20, Some(0)),
            s("_ZN7my_game4play17h0123456789abcdefE", 0x914, 100, Some(0)),
            s("_ZN3c646screen5clear17h0123456789abcdefE", 0x980, 10, Some(0)),
            s("_ZN3c643sid5clear17h0123456789abcdefE", 0x990, 10, Some(0)),
            s("__putchar", 0xFFD2, 0, None),
            s("x", 0, 4, Some(1)),
            s(".Lanon.1", 0xA00, 4, Some(0)),
        ];
        Names::new(&Elf { sections, symbols }, "my_game")
    }

    #[test]
    fn names_for_people() {
        assert_eq!(readable("_ZN7my_game4play17h0123456789abcdefE"), "my_game::play");
        assert_eq!(readable("_ZN55_$LT$c64..screen..Words$u20$as$u20$core..fmt..Write$GT$9write_str17h0123456789abcdefE"), "<c64::screen::Words as core::fmt::Write>::write_str");
        assert_eq!(readable("main"), "main");
        // Not what it looks like: left as it is, and no panic.
        assert_eq!(readable("_ZN99zzE"), "_ZN99zzE");
        assert_eq!(readable("_ZN"), "");
    }

    #[test]
    fn finding() {
        let n = names();
        assert_eq!(n.find("play").unwrap().addr, 0x914);
        assert_eq!(n.find("screen::clear").unwrap().addr, 0x980);
        assert!(n.find("clear").unwrap_err().contains("c64::screen::clear ($0980), c64::sid::clear ($0990)"));
        assert!(n.find("pla").unwrap_err().contains("#[inline(never)]"));
        assert_eq!(n.at(0x914).as_deref(), Some("play"));
        assert_eq!(n.at(0x914 + 99).as_deref(), Some("play+99"));
        assert_eq!(n.at(0x914 + 100), None);
        assert_eq!(n.at(0xFFD2), None);
    }

    #[test]
    fn labels_for_vice() {
        assert_eq!(names().labels(), "al C:0900 .main\nal C:0914 .play\nal C:0980 .c64::screen::clear\nal C:0990 .c64::sid::clear\n");
    }
}
