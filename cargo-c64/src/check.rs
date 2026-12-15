//! Known mistakes of the compiler, looked for in the finished program: `cargo c64 build` does it every time.
//!
//! **The stack pointer that gets a wrong value** (llvm-mos in rust-mos 1.87). Compiled code keeps its stack pointer in the
//! zero page, `$02`/`$03` (`__rc0`/`__rc1`). At the end of a function that gives back its answer in the carry flag, the
//! compiler sometimes releases the stack frame like this:
//!
//! ```text
//! LDA $03      ; the stack pointer's high byte
//! ADC #$00     ; + the carry of the low byte
//! LDA $13      ; A again, which it had put aside: but this belongs behind the next one
//! STA $03      ; so the high byte gets __rc17 instead of the sum
//! ```
//!
//! Nothing happens there. The program goes wrong later, somewhere else: its variables are overwritten, or a test's
//! message comes out as nonsense. Found in `c64::ui`'s list (docs/c64-notes.md); among 1,883 programs built until then it
//! was the only one. The pattern is easy to see in the machine code, so every program is checked.

use crate::dis::instruction;
use crate::elf::Elf;
use crate::names::readable;

/// A place where the compiler made the mistake.
#[derive(Debug, PartialEq)]
pub struct Mistake {
    /// The function, readable.
    pub function: String,
    /// The address of the `STA`.
    pub at: u32,
}

/// Looks through every function of the program (`file` is the `.elf` file, `elf` what was read from it) for an `ADC #`
/// or `SBC #`, then a load into A, then `STA $02` or `STA $03`: the stack pointer gets what was loaded, not what was
/// calculated.
pub fn stack_pointer(elf: &Elf, file: &[u8]) -> Vec<Mistake> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    for s in &elf.symbols {
        let Some(sec) = s.section.and_then(|i| elf.sections.get(i)) else { continue };
        // Two names for the same code (`memcmp` and `bcmp`): once is enough.
        if !sec.exec || s.size == 0 || s.addr < sec.addr || seen.contains(&s.addr) {
            continue;
        }
        seen.push(s.addr);
        let start = sec.offset as usize + (s.addr - sec.addr) as usize;
        let Some(code) = file.get(start..start + s.size as usize) else { continue };
        let mut before: [String; 2] = Default::default();
        let mut at = 0;
        while at < code.len() {
            let addr = s.addr + at as u32;
            let (text, len, _) = instruction(addr as u16, code.get(at..).unwrap_or(&[]));
            if matches!(text.as_str(), "STA $02" | "STA $03") && loads_a(&before[1]) && calculates(&before[0]) {
                found.push(Mistake { function: readable(&s.name), at: addr });
            }
            before = [std::mem::take(&mut before[1]), text];
            at += len;
        }
    }
    found
}

fn calculates(i: &str) -> bool {
    i.starts_with("ADC #") || i.starts_with("SBC #")
}

fn loads_a(i: &str) -> bool {
    i.starts_with("LDA ") || matches!(i, "PLA" | "TXA" | "TYA")
}

/// The sentence for `cargo c64 build`, or `None` if all is well.
pub fn problem(mistakes: &[Mistake]) -> Option<String> {
    let first = mistakes.first()?;
    Some(format!(
        "the compiler made a known mistake in {} (at ${:04X}{}): there it gives its stack pointer a wrong value, and the program \
         would go wrong somewhere else, later. Change that function a little and build again: give it one `return` less, or put \
         `#[inline(never)]` on a function it calls. If the function is one of the SDK's, please tell us",
        first.function,
        first.at,
        if mistakes.len() > 1 { format!(", and {} more places", mistakes.len() - 1) } else { String::new() }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::{Section, Symbol};

    /// A program with one function, `code` at $0900.
    fn program(code: &[u8]) -> (Elf, Vec<u8>) {
        let elf = Elf {
            sections: vec![Section { name: ".text".into(), addr: 0x900, size: code.len() as u32, alloc: true, in_file: true, exec: true, offset: 4 }],
            symbols: vec![Symbol { name: "_ZN4game4step17h0123456789abcdefE".into(), addr: 0x900, size: code.len() as u32, section: Some(0) }],
        };
        let mut file = vec![0; 4];
        file.extend_from_slice(code);
        (elf, file)
    }

    #[test]
    fn finds_the_load_between() {
        // CLC, LDA $02, ADC #$2A, STA $02, LDA $03, ADC #$00, LDA $13, STA $03, BCS: as found in c64::ui.
        let (elf, file) = program(&[0x18, 0xA5, 0x02, 0x69, 0x2A, 0x85, 0x02, 0xA5, 0x03, 0x69, 0x00, 0xA5, 0x13, 0x85, 0x03, 0xB0, 0x03]);
        assert_eq!(stack_pointer(&elf, &file), vec![Mistake { function: "game::step".into(), at: 0x90D }]);
        let text = problem(&stack_pointer(&elf, &file)).unwrap();
        assert!(text.contains("game::step (at $090D)"), "{text}");
    }

    #[test]
    fn leaves_right_code_alone() {
        // Releasing a frame as it should be; the interrupt entry's own stack; `try` taking the old one back.
        for code in [
            &[0x18, 0xA5, 0x02, 0x69, 0x2A, 0x85, 0x02, 0xA5, 0x03, 0x69, 0x00, 0x85, 0x03, 0xA5, 0x13][..],
            &[0xA9, 0x00, 0x85, 0x02, 0xA9, 0xC8, 0x85, 0x03],
            &[0x68, 0x8D, 0x00, 0xC0, 0x68, 0x85, 0x03, 0x68, 0x85, 0x02],
        ] {
            let (elf, file) = program(code);
            assert_eq!(stack_pointer(&elf, &file), vec![]);
        }
        assert_eq!(problem(&[]), None);
    }
}
