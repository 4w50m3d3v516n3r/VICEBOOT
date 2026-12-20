//! Where a program lies in the C64's memory, and what takes the space.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::R;
use crate::elf::Elf;
use crate::stack::Stack;

/// Programs may use the memory up to here; behind it are the chips.
const TOP: u32 = 0xD000;
/// The KERNAL, and the RAM under it.
const HIGH: u32 = 0xE000;
/// The processor's own addresses at the end of the memory.
const VECTORS: u32 = 0xFFFA;
/// Kept free for the stack (`c64_mem::STACK_RESERVE`; a test compares them).
pub const STACK: u32 = 1024;
/// The zero page the SDK and the compiler share out (llvm-mos: behind its own 32 bytes, up
/// to BASIC's end).
const ZERO_PAGE: (u32, u32) = (0x22, 0x90);

/// Sizes in bytes.
#[derive(Debug, PartialEq)]
pub struct Report {
    /// First address and end (the one behind the last) of what is loaded.
    pub program: (u32, u32),
    /// End of the variables that aren't in the file.
    pub end: u32,
    /// Bytes from $E000 on (`mem::under_kernal!`).
    pub high: u32,
    pub zero_page: u32,
    /// Bytes per origin, largest first.
    pub parts: Vec<(String, u32)>,
    /// How deep the stack can get (`crate::stack`); None if the program has no frame sizes.
    pub stack: Option<Stack>,
    /// The program can claim memory (`mem::claim`), which leaves [`Report::kept`] bytes for the stack.
    pub claims: bool,
    /// Where the stack begins: $D000, or what `c64::main!(start, stack_top = ..)` chose (`crate::stack::top`).
    pub top: u32,
    /// What `c64::main!(start, stack_reserve = ..)` keeps for the stack, if the program says so (`crate::stack::reserve`).
    pub reserve: Option<u32>,
}

/// The crate a function comes from, by its name in the `.elf`: `_ZN`, then the parts of its
/// path, each with its length before it. For `<T as Trait>::f` the first crate in it that is
/// known counts.
fn origin<'a>(symbol: &str, crates: &'a [String]) -> Option<&'a str> {
    let path = symbol.strip_prefix("_ZN")?;
    let digits = path.find(|c: char| !c.is_ascii_digit())?;
    let first = path[digits..].get(..path[..digits].parse().ok()?)?;
    // Words of the first part: `_$LT$c64..Words$u20$as$u20$core..fmt..Write$GT$`.
    first.split(|c: char| !(c.is_alphanumeric() || c == '_')).map(|w| w.trim_start_matches('_')).find_map(|w| crates.iter().find(|c| c.as_str() == w)).map(String::as_str)
}

impl Report {
    /// `program`: the name of the program itself; `crates`: those of all crates in it, as
    /// Rust writes them (`c64_mem`).
    pub fn new(elf: &Elf, program: &str, crates: &[String]) -> R<Report> {
        let mut known: Vec<String> = crates.to_vec();
        known.extend(["core", "alloc", "compiler_builtins"].map(String::from));
        known.push(program.to_string());
        let in_memory = |zp: bool| elf.sections.iter().filter(move |s| s.alloc && s.size > 0 && s.addr < HIGH && (s.addr < 0x100) == zp);
        let high = elf.sections.iter().filter(|s| s.alloc && s.size > 0 && s.addr >= HIGH).map(|s| s.addr + s.size - HIGH).max().unwrap_or(0);
        let loaded = || in_memory(false).filter(|s| s.in_file);
        let start = loaded().map(|s| s.addr).min().ok_or("the program is empty")?;
        let file_end = loaded().map(|s| s.addr + s.size).max().unwrap_or(start);
        let end = in_memory(false).map(|s| s.addr + s.size).max().unwrap_or(file_end);

        // Each function and table once: two names can have the same place.
        let mut places: BTreeMap<u32, (u32, &str)> = BTreeMap::new();
        for s in &elf.symbols {
            let Some(sec) = s.section.map(|i| &elf.sections[i]) else { continue };
            if sec.alloc && sec.addr >= 0x100 && s.size > 0 {
                let e = places.entry(s.addr).or_insert((s.size, &s.name));
                if s.size > e.0 {
                    *e = (s.size, &s.name);
                }
            }
        }
        let mut parts: BTreeMap<String, u32> = BTreeMap::new();
        let (mut sum, mut behind) = (0, 0);
        for (addr, (size, name)) in places {
            // One inside another (a second entry of an assembly routine) counts only with
            // what sticks out.
            let from = addr.max(behind);
            let size = (addr + size).saturating_sub(from);
            behind = behind.max(from + size);
            sum += size;
            let who = if name == "main" {
                program.to_string()
            } else if let Some(c) = origin(name, &known) {
                c.to_string()
            } else if let Some(c) = crates.iter().filter(|c| name.strip_prefix(c.as_str()).is_some_and(|r| r.starts_with('_'))).max_by_key(|c| c.len()) {
                c.clone() // the SDK's assembly: c64_irq_entry
            } else if [".", "anon.", "switch.table"].iter().any(|p| name.starts_with(p)) {
                CONSTANTS.to_string()
            } else {
                RUNTIME.to_string()
            };
            *parts.entry(who).or_default() += size;
        }
        // Without a name of their own: texts, and parts the compiler took from a function.
        let rest = (end - start + high).saturating_sub(sum);
        if rest > 0 {
            *parts.entry(CONSTANTS.into()).or_default() += rest;
        }
        let mut parts: Vec<(String, u32)> = parts.into_iter().filter(|(_, n)| *n > 0).collect();
        parts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        // `mem::claim` keeps its place in `LOW_AT`: without it the program claims nothing.
        let claims = elf.symbols.iter().any(|s| s.name.contains("7c64_mem5arena6LOW_AT"));
        Ok(Report { program: (start, file_end), end, high, zero_page: in_memory(true).map(|s| s.size).sum(), parts, stack: None, claims, top: TOP, reserve: None })
    }

    /// When the stack can get so deep that it overwrites something, what to do about it. Not an error: it is the
    /// deepest the program *could* go (`crate::stack`).
    pub fn warning(&self) -> Option<String> {
        let s = self.stack.as_ref()?;
        let room = s.top.saturating_sub(self.end);
        let largest = largest(s);
        let pointer = if s.guessed {
            " (A call through a function pointer is on that way; it was counted with the deepest function it could reach.)"
        } else {
            ""
        };
        if s.deepest > room {
            return Some(format!(
                "the stack can grow to {} bytes, but between the end of the variables (${:04X}) and ${:04X} there are only {}: \
                 it would overwrite them, and the program would go wrong somewhere else, later. The largest local variables on \
                 that way: {largest}. Make them smaller, or put large arrays into a `static`: then the linker counts them, and \
                 says so if they don't fit{pointer}",
                thousands(s.deepest),
                self.end,
                s.top,
                thousands(room)
            ));
        }
        // With `stack_reserve` this is an error (`problem`).
        (self.claims && self.reserve.is_none() && s.deepest > self.kept()).then(|| {
            format!(
                "the stack can grow to {} bytes, but mem::claim() leaves only {} for it: memory that is claimed up to the end \
                 would be overwritten. Claim at most mem::free_low() - {} bytes, or make the largest local variables on that \
                 way smaller: {largest}{pointer}",
                thousands(s.deepest),
                thousands(self.kept()),
                thousands(s.deepest - self.kept())
            )
        })
    }

    /// What the program keeps for its stack: `c64_mem::STACK_RESERVE`, or its `stack_reserve`.
    pub fn kept(&self) -> u32 {
        self.reserve.unwrap_or(STACK)
    }

    /// What is too big, if something is. A `stack_reserve` the program chose must hold the deepest stack the analysis
    /// finds: it is the only thing that speaks for less than the 1 KB.
    pub fn problem(&self) -> Option<String> {
        let limit = self.top - self.kept();
        if self.end > limit {
            // The stack needs less than the 1 KB, and that would be enough: say so.
            let smaller = self.stack.as_ref().filter(|s| self.reserve.is_none() && s.recursive.is_none()).map(|s| s.deepest.max(256).next_multiple_of(64));
            let hint = match smaller {
                Some(r) if r < STACK && self.end <= self.top - r => format!(
                    " Or: its stack gets at most {} bytes deep, and c64::main!(start, stack_reserve = {r}) keeps only that much \
                     for it instead of 1 KB",
                    thousands(self.stack.as_ref().map_or(0, |s| s.deepest))
                ),
                _ => String::new(),
            };
            return Some(format!(
                "the program is too big: it ends at ${:04X} and must end at ${limit:04X}, {} bytes earlier. \
                 See \"What takes the space\" above. Printing numbers and large static arrays are good places to begin; \
                 pictures and music can be loaded from the disk into memory the program gets with mem::claim().{hint}",
                self.end,
                self.end - limit
            ));
        }
        let reserve = self.reserve?;
        let Some(s) = &self.stack else {
            return Some("c64::main!'s stack_reserve needs to know how deep the stack can get, but the program has no frame sizes \
                         (-Z emit-stack-sizes, which cargo c64 gives it). Leave stack_reserve out"
                .into());
        };
        if let Some(f) = &s.recursive {
            return Some(format!(
                "{f} calls itself (or through others), so nobody can say how deep the stack gets, and c64::main!'s \
                 stack_reserve can't be checked. Leave stack_reserve out: then the stack has 1 KB"
            ));
        }
        (s.deepest > reserve).then(|| {
            format!(
                "the stack can grow to {} bytes, but c64::main! keeps only {} for it (stack_reserve): it would overwrite the \
                 variables. Give it at least {}, or make the largest local variables on that way smaller: {}",
                thousands(s.deepest),
                thousands(reserve),
                thousands(s.deepest),
                largest(s)
            )
        })
    }

    /// The report as text. `program`: the name to call the program by.
    pub fn text(&self, program: &str) -> String {
        let mut t = String::new();
        let (top, limit) = (self.top, self.top - self.kept());
        let (start, file_end) = self.program;
        let mut line = |from: u32, to: u32, what: &str| {
            if to > from {
                let _ = writeln!(t, "  ${from:04X}-${:04X}  {:>6}  {what}", to - 1, thousands(to - from));
            }
        };
        line(start, file_end, "your program, with its texts and tables");
        line(file_end, self.end, "variables");
        // The stack as deep as it can get, at least what mem::claim leaves for it.
        let from = top.saturating_sub(self.stack.as_ref().map_or(0, |s| s.deepest)).min(limit);
        line(self.end, from, "free (mem::claim gives you some of it)");
        line(self.end.max(from), top, "stack: the local variables of your functions");
        line(top, TOP, "kept free: c64::main!(start, stack_top = ..)");
        line(TOP, HIGH, "the chips: picture, sound, keyboard");
        if self.high > 0 {
            line(HIGH, HIGH + self.high, "more of your program: mem::under_kernal!");
            line(HIGH + self.high, VECTORS, "free (mem::claim_under_kernal gives it to you)");
            line(VECTORS, 0x10000, "where the processor finds the interrupt handlers");
        } else {
            line(HIGH, 0x10000, "KERNAL: the C64's built-in routines");
        }
        if let Some(s) = &self.stack {
            let _ = writeln!(t, "  Stack: up to {} bytes deep; the largest local variables on that way: {}", thousands(s.deepest), largest(s));
            if let Some(f) = &s.recursive {
                let _ = writeln!(t, "  {f} calls itself (or through others): each time, the stack gets deeper by that much");
            }
        }
        let _ = writeln!(t, "  Zero page (the fastest memory): {} of {} bytes used", self.zero_page, ZERO_PAGE.1 - ZERO_PAGE.0);
        let _ = writeln!(t, "\nWhat takes the space (bytes):");
        let most = self.parts.first().map_or(1, |p| p.1.max(1));
        for (who, n) in &self.parts {
            let bar = "#".repeat((n * 24).div_ceil(most) as usize);
            let what = describe(who, program);
            let _ = writeln!(t, "  {:>6}  {bar:<24}  {what}", thousands(*n));
        }
        t
    }
}

/// The three largest frames on the deepest way, largest first: `main 3,388, c64_kernal::disk::numbers 57`.
fn largest(s: &Stack) -> String {
    let mut frames: Vec<&(String, u32)> = s.path.iter().filter(|p| p.1 > 0).collect();
    frames.sort_by_key(|a| std::cmp::Reverse(a.1));
    let text: Vec<String> = frames.iter().take(3).map(|(name, n)| format!("{name} {}", thousands(*n))).collect();
    if text.is_empty() { "none".into() } else { text.join(", ") }
}

const RUNTIME: &str = "C64 start-up and arithmetic";
const CONSTANTS: &str = "texts and tables without a name";

fn describe(who: &str, program: &str) -> String {
    let what = match who {
        "core" => "Rust's core: printing numbers, error messages",
        "alloc" => "Rust's alloc: Vec, String, Box",
        "compiler_builtins" => "arithmetic with large numbers",
        "c64" => "screen, start, error screen",
        "c64_sys" => "chips, arithmetic",
        "c64_mem" => "memory",
        "c64_irq" => "interrupts",
        "c64_kernal" => "keyboard, disk, decimals",
        "c64lib_common" => "shapes, unpacking",
        "c64_gfx" => "pictures",
        "c64_data" => "databases",
        "c64_expansion" => "REU and GeoRAM",
        "c64_ui" => "the desk",
        "c64_iec" => "disk drives",
        "c64_sound" => "tunes and sound effects",
        "c64lib_copper64" => "colours at chosen lines",
        "c64lib_text" => "scrolling maps",
        w if w == program => "your code, with the small functions it uses",
        _ => "",
    };
    if what.is_empty() { who.to_string() } else { format!("{who}: {what}") }
}

/// 12603 as `12,603`.
pub fn thousands(n: u32) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", thousands(n / 1000), n % 1000) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::{Section, Symbol};

    fn crates() -> Vec<String> {
        ["c64", "c64_irq", "my_game", "core"].map(String::from).to_vec()
    }

    #[test]
    fn functions_have_a_crate() {
        let c = crates();
        for (name, want) in [
            ("_ZN4core3fmt5write17h563d3d2ff36d9fc0E", Some("core")),
            ("_ZN3c646screen5clear17hb706f462966263b7E", Some("c64")),
            ("_ZN47_$LT$c64..Words$u20$as$u20$core..fmt..Write$GT$9write_str17h737cE", Some("c64")),
            ("_ZN44_$LT$$RF$T$u20$as$u20$core..fmt..Display$GT$3fmt17hE", Some("core")),
            ("_ZN7my_game4move17h0E", Some("my_game")),
            ("_ZN7unknown4move17h0E", None),
            ("main", None),
            ("_ZN99short", None),
        ] {
            assert_eq!(origin(name, &c), want, "{name}");
        }
    }

    fn elf() -> Elf {
        let sec = |name: &str, addr, size, in_file| Section { name: name.into(), addr, size, alloc: true, in_file, exec: false, offset: 0 };
        let sym = |name: &str, addr, size, section| Symbol { name: name.into(), addr, size, section: Some(section) };
        Elf {
            sections: vec![sec(".zp.bss", 0x22, 5, false), sec(".text", 0x801, 0x1000, true), sec(".bss", 0x1801, 0x100, false)],
            symbols: vec![
                sym("main", 0x801, 0x200, 1),
                sym("_ZN3c646screen5clear17hE", 0xA01, 0x100, 1),
                sym("same_place", 0xA01, 0x80, 1),
                sym("c64_irq_entry", 0xB01, 0x50, 1),
                sym("inside", 0xB11, 0x10, 1),
                sym("_ZN7my_game5SCORE17hE", 0x1801, 0x100, 2),
                sym("COUNTER", 0x22, 1, 0),
            ],
        }
    }

    #[test]
    fn sums_are_complete() {
        let r = Report::new(&elf(), "my_game", &crates()[..3]).unwrap();
        assert_eq!((r.program, r.end, r.zero_page), ((0x801, 0x1801), 0x1901, 5));
        // Everything counted, nothing twice.
        assert_eq!(r.parts.iter().map(|p| p.1).sum::<u32>(), 0x1100);
        let of = |n: &str| r.parts.iter().find(|p| p.0 == n).map(|p| p.1);
        assert_eq!((of("my_game"), of("c64"), of("c64_irq")), (Some(0x300), Some(0x100), Some(0x50)));
        assert_eq!(of(CONSTANTS), Some(0x1100 - 0x450));
        assert_eq!(r.problem(), None);
        let t = r.text("my_game");
        assert!(t.contains("  $0801-$1800   4,096  your program"), "{t}");
        assert!(t.contains("  $1801-$1900     256  variables"), "{t}");
        assert!(t.contains("  $1901-$CBFF  45,823  free"), "{t}");
    }

    #[test]
    fn under_the_kernal() {
        let mut e = elf();
        e.sections.push(Section { name: ".c64_high".into(), addr: 0xE000, size: 0x200, alloc: true, in_file: true, exec: false, offset: 0 });
        e.symbols.push(Symbol { name: "_ZN7my_game5TITLE17hE".into(), addr: 0xE000, size: 0x180, section: Some(3) });
        let r = Report::new(&e, "my_game", &crates()[..3]).unwrap();
        assert_eq!((r.program, r.end, r.high), ((0x801, 0x1801), 0x1901, 0x200));
        assert_eq!(r.parts.iter().map(|p| p.1).sum::<u32>(), 0x1300);
        let t = r.text("my_game");
        assert!(t.contains("  $E000-$E1FF     512  more of your program"), "{t}");
        assert!(t.contains("  $E200-$FFF9   7,674  free"), "{t}");
        assert!(!t.contains("KERNAL: the C64"), "{t}");
    }

    #[test]
    fn too_big() {
        let mut e = elf();
        e.sections[2].size = 0xCC00 - 0x1801;
        assert_eq!(Report::new(&e, "my_game", &[]).unwrap().problem(), None);
        e.sections[2].size += 1;
        let p = Report::new(&e, "my_game", &[]).unwrap().problem().unwrap();
        assert!(p.contains("ends at $CC01 and must end at $CC00, 1 bytes"), "{p}");
    }

    #[test]
    fn a_lower_stack() {
        let mut e = elf();
        e.sections[2].size = 0xBC00 - 0x1801;
        let mut r = Report::new(&e, "my_game", &[]).unwrap();
        r.top = 0xC000;
        assert_eq!(r.problem(), None);
        let t = r.text("my_game");
        assert!(t.contains("  $C000-$CFFF   4,096  kept free: c64::main!"), "{t}");
        e.sections[2].size += 1;
        let mut r = Report::new(&e, "my_game", &[]).unwrap();
        r.top = 0xC000;
        assert!(r.problem().unwrap().contains("ends at $BC01 and must end at $BC00"));
    }

    fn stack(deepest: u32) -> Stack {
        let path = vec![("_start".into(), 0), ("main".into(), deepest - 300), ("my_game::draw".into(), 200), ("my_game::dot".into(), 100)];
        Stack { top: 0xD000, deepest, path, guessed: false, recursive: None }
    }

    #[test]
    fn a_stack_that_reaches_the_variables() {
        // The variables end at $1901: 46,847 bytes to $D000.
        let mut r = Report::new(&elf(), "my_game", &crates()[..3]).unwrap();
        r.stack = Some(stack(46_847));
        assert_eq!(r.warning(), None);
        let t = r.text("my_game");
        assert!(t.contains("  Stack: up to 46,847 bytes deep; the largest local variables on that way: main 46,547, my_game::draw 200, my_game::dot 100\n"), "{t}");
        assert!(t.contains("  $1901-$CFFF  46,847  stack"), "{t}");
        assert!(!t.contains("free"), "{t}");
        r.stack = Some(stack(3_000));
        let t = r.text("my_game");
        assert!(t.contains("  $1901-$C447  43,847  free") && t.contains("  $C448-$CFFF   3,000  stack"), "{t}");
        r.stack = Some(stack(400));
        assert!(r.text("my_game").contains("  $CC00-$CFFF   1,024  stack"));
        r.stack = Some(stack(46_848));
        let w = r.warning().unwrap();
        assert!(w.contains("can grow to 46,848 bytes, but between the end of the variables ($1901) and $D000 there are only 46,847"), "{w}");
        assert!(w.contains("main 46,548, my_game::draw 200, my_game::dot 100. Make them smaller"), "{w}");
        assert!(!w.contains("function pointer"), "{w}");
        r.stack.as_mut().unwrap().guessed = true;
        assert!(r.warning().unwrap().contains("A call through a function pointer is on that way"));
    }

    #[test]
    fn a_stack_deeper_than_claim_leaves() {
        let mut r = Report::new(&elf(), "my_game", &crates()[..3]).unwrap();
        r.stack = Some(stack(1_500));
        assert_eq!(r.warning(), None, "a program that claims nothing");
        r.claims = true;
        let w = r.warning().unwrap();
        assert!(w.contains("can grow to 1,500 bytes, but mem::claim() leaves only 1,024 for it"), "{w}");
        assert!(w.contains("Claim at most mem::free_low() - 476 bytes"), "{w}");
        r.stack = Some(stack(STACK));
        assert_eq!(r.warning(), None);
    }

    #[test]
    fn claims_are_seen() {
        let mut e = elf();
        assert!(!Report::new(&e, "my_game", &[]).unwrap().claims);
        e.symbols.push(Symbol { name: "_ZN7c64_mem5arena6LOW_AT17h0123456789abcdefE".into(), addr: 0x1880, size: 2, section: Some(2) });
        assert!(Report::new(&e, "my_game", &[]).unwrap().claims);
    }

    #[test]
    fn recursion_is_told() {
        let mut r = Report::new(&elf(), "my_game", &crates()[..3]).unwrap();
        r.stack = Some(Stack { recursive: Some("my_game::fill".into()), ..stack(500) });
        assert!(r.text("my_game").contains("  my_game::fill calls itself"));
    }

    #[test]
    fn a_smaller_stack_reserve() {
        // The variables end at $CD00: 256 bytes too many for 1 KB of stack.
        let mut e = elf();
        e.sections[2].size = 0xCD00 - 0x1801;
        let mut r = Report::new(&e, "my_game", &crates()[..3]).unwrap();
        r.stack = Some(stack(466));
        let p = r.problem().unwrap();
        assert!(p.contains("must end at $CC00, 256 bytes earlier") && p.contains("at most 466 bytes deep, and c64::main!(start, stack_reserve = 512)"), "{p}");
        // Too deep for a smaller reserve to help: no hint.
        r.stack = Some(stack(900));
        assert!(!r.problem().unwrap().contains("stack_reserve"));
        r.stack = None;
        assert!(!r.problem().unwrap().contains("stack_reserve"));

        r.reserve = Some(768);
        r.stack = Some(stack(466));
        assert_eq!(r.problem(), None);
        let t = r.text("my_game");
        assert!(t.contains("  $CD00-$CFFF     768  stack"), "{t}");
        r.stack = Some(stack(800));
        let p = r.problem().unwrap();
        assert!(p.contains("can grow to 800 bytes, but c64::main! keeps only 768 for it") && p.contains("main 500, my_game::draw 200"), "{p}");
        r.stack = Some(Stack { recursive: Some("my_game::fill".into()), ..stack(500) });
        assert!(r.problem().unwrap().contains("my_game::fill calls itself"));
        r.stack = None;
        assert!(r.problem().unwrap().contains("no frame sizes"));
        // Claiming: an error already, no warning as well.
        r.stack = Some(stack(800));
        r.claims = true;
        assert!(!r.warning().is_some_and(|w| w.contains("mem::claim")));
        // One byte more than 768 is too big.
        r.stack = Some(stack(466));
        e.sections[2].size += 1;
        let mut r2 = Report::new(&e, "my_game", &crates()[..3]).unwrap();
        r2.reserve = Some(768);
        assert!(r2.problem().unwrap().contains("ends at $CD01 and must end at $CD00"));
    }

    /// The C64 side has the same number.
    #[test]
    fn stack_reserve_is_the_sdks() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../c64-rs/c64-mem/src/arena.rs")).unwrap();
        assert!(src.contains(&format!("pub const STACK_RESERVE: u16 = {STACK};")));
    }

    #[test]
    fn numbers() {
        assert_eq!([0, 999, 1000, 64738, 1_000_005].map(thousands), ["0", "999", "1,000", "64,738", "1,000,005"]);
    }
}
