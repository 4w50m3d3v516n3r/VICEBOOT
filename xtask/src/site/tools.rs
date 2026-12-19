//! The data of the pages to try things out (ADR 0080, D6): `assets/c64data.js`, made from the SDK's sources so
//! that the pages can't drift from them. The pages themselves are `docs/sdk/assets/tools.js`; the Markdown
//! `![caption](tool:<name>)` puts one into a page.
//!
//! - The palette: `diagrams::PALETTE`, VICE's colours and the SDK's names.
//! - The registers whose value is a set of flags (`bitflags!` in `c64-sys`): every `pub const NAME: RW<Type>` (and
//!   `RO`, `WO`, the SID's arrays per voice, the CIAs' methods), with the flags' names, masks and first doc lines,
//!   and the line of Rust that writes it.

use std::path::Path;

use super::diagrams::{PALETTE, flags_from_source};

/// The tools `tool:<name>` can show.
pub const NAMES: &[&str] = &["colors", "sprite-editor", "character-editor", "registers", "raster-time", "sid-envelope"];

/// A register for the explorer.
#[derive(Debug, Clone, PartialEq)]
pub struct Register {
    /// As a program names it: `vic::CONTROL1`, `cia::CIA1.control_a()`.
    pub label: String,
    pub address: u16,
    /// The flags' type: `Control1`.
    pub ty: String,
    pub width: u32,
    /// (name, mask, first doc line)
    pub flags: Vec<(String, u32, String)>,
    /// The first line of the register's documentation.
    pub doc: String,
    /// The Rust that writes (or tests) a value: `{}` is the flags' expression.
    pub write: String,
}

/// Registers that have no constant of their own: the SID's filter (shared with another value), the CIAs' interrupt
/// register (two meanings), the processor's port.
const BY_HAND: &[(&str, u16, &str, &str, &str, &str)] = &[
    // (label, address, module file, type, write, doc)
    ("sid::set_resonance", 0xD417, "sid.rs", "FilterRoute", "sid::set_resonance(15, {});", "Which voices go through the filter (bits 0 to 3; bits 4 to 7 are the resonance)."),
    ("sid::set_mode_volume", 0xD418, "sid.rs", "FilterMode", "sid::set_mode_volume({}, 15);", "The filter's kind (bits 4 to 7; bits 0 to 3 are the volume)."),
    ("cia::CIA1.enable_interrupts", 0xDC0D, "cia.rs", "CiaInterrupts", "cia::CIA1.enable_interrupts({});", "Which of CIA 1's events interrupt the processor. Reading the register tells which happened, and clears them."),
    ("cia::CIA2.enable_interrupts", 0xDD0D, "cia.rs", "CiaInterrupts", "cia::CIA2.enable_interrupts({});", "Which of CIA 2's events cause an NMI. Reading the register tells which happened, and clears them."),
    ("cpu::set_port", 0x0001, "cpu.rs", "CpuPort", "unsafe { cpu::set_port({}) } // mem::prepare! and mem::with are the safe way", "The processor's own port: which of RAM, ROM and the chips it sees, and the cassette."),
];

/// The registers of `c64-sys/src/*.rs` whose value is a set of flags.
pub fn registers(sys_src: &Path) -> Result<Vec<Register>, String> {
    let mut files: Vec<_> = std::fs::read_dir(sys_src).map_err(|e| format!("{}: {e}", sys_src.display()))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).collect();
    files.sort();
    // The flags' types, from every file (a register may use a type of another module).
    let mut types: Vec<(String, u32, Vec<(String, u32, String)>)> = Vec::new();
    let mut sources = Vec::new();
    for f in &files {
        let s = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        for (i, l) in s.lines().enumerate() {
            if let Some(rest) = l.trim().strip_prefix("pub struct ") {
                let Some((name, _)) = rest.split_once(':') else { continue };
                if let Some((width, flags)) = flags_from_source(&s, i + 1, name.trim()) {
                    types.push((name.trim().to_string(), width, flags));
                }
            }
        }
        sources.push((f.file_stem().unwrap().to_string_lossy().into_owned(), s));
    }
    let flags_of = |ty: &str| types.iter().find(|t| t.0 == ty).cloned();
    let mut out = Vec::new();
    for (module, s) in &sources {
        let lines: Vec<&str> = s.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let t = l.trim();
            // pub const CONTROL1: RW<Control1> = unsafe { RW::at(0xD011) };
            // pub const VOICE_CONTROL: WOArray<VoiceControl, Voice> = unsafe { WOArray::at(0xD404, 7) };
            if let Some(rest) = t.strip_prefix("pub const ").filter(|r| !r.starts_with("fn ")) {
                let Some((name, rest)) = rest.split_once(':') else { continue };
                let rest = rest.trim();
                let Some((kind, rest)) = rest.split_once('<') else { continue };
                let Some((ty, rest)) = rest.split_once(['>', ',']) else { continue };
                let Some(f) = flags_of(ty.trim()) else { continue };
                let Some(addr) = rest.split("::at(0x").nth(1).and_then(|a| u16::from_str_radix(&a[..4], 16).ok()) else { continue };
                let label = format!("{module}::{}", name.trim());
                let array = kind.ends_with("Array");
                let access = kind.trim_end_matches("Array");
                let reg = if array { format!("{label}.get(Voice::V1)") } else { label.clone() };
                let write = if access == "RO" { format!("let happened = {reg}.read().intersects({{}});") } else { format!("{reg}.write({{}});") };
                let label = if array { format!("{label} (voice 1)") } else { label };
                out.push(Register { label, address: addr, ty: f.0, width: f.1, flags: f.2, doc: doc_above(&lines, i), write });
            }
            // pub const fn control_a(self) -> RW<ControlA> { self.reg(0x0E) }
            if let Some(rest) = t.strip_prefix("pub const fn ") {
                let Some((method, rest)) = rest.split_once("(self) -> ") else { continue };
                let Some((access, rest)) = rest.split_once('<') else { continue };
                let Some((ty, _)) = rest.split_once('>') else { continue };
                let Some(f) = flags_of(ty.trim()) else { continue };
                if module != "cia" || !matches!(access, "RW" | "RO" | "WO") {
                    continue;
                }
                let Some(off) = lines.get(i + 1).and_then(|n| n.trim().strip_prefix("self.reg(0x")).and_then(|n| u16::from_str_radix(n.get(..2)?, 16).ok()) else { continue };
                let doc = doc_above(&lines, i);
                for (cia, base) in [("CIA1", 0xDC00u16), ("CIA2", 0xDD00)] {
                    out.push(Register { label: format!("cia::{cia}.{method}()"), address: base + off, ty: f.0.clone(), width: f.1, flags: f.2.clone(), doc: doc.clone(), write: format!("cia::{cia}.{method}().write({{}});") });
                }
            }
        }
    }
    for (label, address, file, ty, write, doc) in BY_HAND {
        let f = flags_of(ty).ok_or_else(|| format!("tools: no flags type {ty} in c64-sys/src/{file}"))?;
        out.push(Register { label: label.to_string(), address: *address, ty: f.0, width: f.1, flags: f.2, doc: doc.to_string(), write: write.to_string() });
    }
    out.sort_by_key(|r| (r.address, r.label.clone()));
    Ok(out)
}

/// The first paragraph of the `///` lines above line `i`, without Markdown's backticks and links.
fn doc_above(lines: &[&str], i: usize) -> String {
    let mut k = i;
    while k > 0 && (lines[k - 1].trim().starts_with("///") || lines[k - 1].trim().starts_with("#[")) {
        k -= 1;
    }
    let mut d = Vec::new();
    for l in &lines[k..i] {
        let Some(t) = l.trim().strip_prefix("///") else { continue };
        let t = t.trim();
        if t.is_empty() {
            if d.is_empty() { continue } else { break }
        }
        d.push(t);
    }
    let s = d.join(" ").replace('`', "");
    // [text](link) and [`x`] → the text.
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(a) = rest.find('[') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        let Some(b) = after.find(']') else { out.push_str(&rest[a..]); rest = ""; break };
        out.push_str(&after[..b]);
        rest = &after[b + 1..];
        if rest.starts_with('(') {
            if let Some(c) = rest.find(')') {
                rest = &rest[c + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `c64data.js`: `window.C64 = { palette, registers }`.
pub fn data_js(registers: &[Register]) -> String {
    let palette: Vec<String> = PALETTE.iter().map(|(rgb, name, _, _)| format!("{{\"name\":{},\"rgb\":{}}}", json(name), json(rgb))).collect();
    let regs: Vec<String> = registers
        .iter()
        .map(|r| {
            let flags: Vec<String> = r.flags.iter().map(|(n, m, d)| format!("{{\"name\":{},\"mask\":{m},\"doc\":{}}}", json(n), json(d))).collect();
            format!(
                "{{\"label\":{},\"address\":{},\"type\":{},\"width\":{},\"doc\":{},\"write\":{},\"flags\":[{}]}}",
                json(&r.label),
                r.address,
                json(&r.ty),
                r.width,
                json(&r.doc),
                json(&r.write),
                flags.join(",")
            )
        })
        .collect();
    format!(
        "// Made by xtask (site/tools.rs) from the SDK's sources: the palette and the registers of c64-sys.\nwindow.C64 = {{\"palette\":[{}],\n\"registers\":[\n{}\n]}};\n",
        palette.join(","),
        regs.join(",\n")
    )
}

fn json(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '<' => o.push_str("\\u003c"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registers_of_c64_sys() {
        let regs = registers(&crate::util::root().join("c64-rs/c64-sys/src")).unwrap();
        let find = |l: &str| regs.iter().find(|r| r.label == l).unwrap_or_else(|| panic!("no {l}"));
        let c1 = find("vic::CONTROL1");
        assert_eq!((c1.address, c1.ty.as_str(), c1.width), (0xD011, "Control1", 8));
        assert!(c1.flags.iter().any(|f| f.0 == "DISPLAY_ON" && f.1 == 0x10));
        assert_eq!(c1.write, "vic::CONTROL1.write({});");
        assert_eq!(find("vic::SPRITE_SPRITE_COLLISION").write, "let happened = vic::SPRITE_SPRITE_COLLISION.read().intersects({});");
        let vc = find("sid::VOICE_CONTROL (voice 1)");
        assert_eq!((vc.address, vc.write.as_str()), (0xD404, "sid::VOICE_CONTROL.get(Voice::V1).write({});"));
        assert_eq!(find("cia::CIA2.control_a()").address, 0xDD0E);
        assert_eq!(find("cia::CIA1.control_b()").address, 0xDC0F);
        assert_eq!(find("cpu::set_port").ty, "CpuPort");
        // Every register's flags are known, and no label twice.
        assert!(regs.iter().all(|r| !r.flags.is_empty()));
        let mut labels: Vec<_> = regs.iter().map(|r| &r.label).collect();
        labels.dedup();
        assert_eq!(labels.len(), regs.len());
        assert!(regs.len() >= 20, "{}", regs.len());
    }

    #[test]
    fn docs_without_markdown() {
        let lines = ["/// The [`Sprites`] that are on: see [the guide](x.md).", "///", "/// More.", "#[inline]", "pub const X: u8 = 1;"];
        assert_eq!(doc_above(&lines, 4), "The Sprites that are on: see the guide.");
    }

    #[test]
    fn json_is_safe_in_a_script() {
        assert_eq!(json("a\"b</script>"), "\"a\\\"b\\u003c/script>\"");
    }
}
