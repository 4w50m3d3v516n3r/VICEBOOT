//! Makes a program smaller: for `cargo c64 build --small`.
//!
//! The compiler's code for the 6502 repeats itself: saving registers at the beginning of a
//! function, putting them back at its end, moving pointers about in the zero page. LLVM can
//! make subroutines of such sequences for other processors, but not for this one. So it
//! happens here, between the compiler and the linker: on the assembly text of the whole
//! program, which `--emit=asm` leaves beside the result. [`between`] is started for both.
//!
//! What makes it safe:
//!
//! - `JSR` and `RTS` change no register and no flag, only the stack pointer. So a sequence that
//!   takes from the stack no more than it has put there doesn't notice.
//! - A sequence that ends with `RTS` or `JMP` isn't called but jumped to: there the stack
//!   doesn't matter at all.
//! - Nothing can jump into the middle: a sequence never goes beyond a label or a branch.
//! - Only sections `.text*` of the compiler's output. The hand-written assembly of the crates
//!   comes to the linker in other files, with its cycle counts. What is in
//!   `mem::under_kernal!` stays as it is, too.
//!
//! The price is time, 12 cycles for a `JSR` and `RTS`, and 2 bytes of the processor's stack. So
//! loops that consist of one block are left alone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::R;

/// Set for cargo, and so for this program when cargo or rustc start it.
pub const VARIABLE: &str = "CARGO_C64_SHRINK";

use crate::toolchain::LINKER;
const PREFIX: &str = "c64_shared_";
/// Longer ones are rare; what is left of them is found in the next round.
const LONGEST: usize = 64;

const BRANCHES: [&str; 8] = ["bne", "beq", "bcc", "bcs", "bmi", "bpl", "bvc", "bvs"];
/// The instructions without an operand.
const IMPLIED: [&str; 25] = [
    "clc", "sec", "tax", "tay", "txa", "tya", "pha", "pla", "php", "plp", "inx", "iny", "dex", "dey", "rts", "rti", "sei", "cli", "cld", "sed", "clv", "tsx", "txs", "nop", "brk",
];
/// With an operand. Anything else isn't known, and stays where it is.
const OTHERS: [&str; 23] = [
    "lda", "ldx", "ldy", "sta", "stx", "sty", "adc", "sbc", "and", "ora", "eor", "cmp", "cpx", "cpy", "bit", "asl", "lsr", "rol", "ror", "inc", "dec", "jsr", "jmp",
];

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Plain,
    Push,
    Pull,
    Call,
    /// `RTS` and `JMP`: nothing comes behind it.
    End,
    /// Never a part of a sequence.
    Apart,
}

struct Instruction {
    text: String,
    bytes: u32,
    sort: Sort,
}

/// A line of the text: an instruction, or something else that stays.
enum Line {
    /// With the notes for the debugger in front of it.
    Code(u32, Vec<String>),
    Other(String),
}

/// A line only for the debugger, from `debug = 1` or `2` in the profile: where a line of the source begins (`.loc`), and
/// the places DWARF names (`.Ltmp<n>:`, only in `.long` of the debug sections, never by an instruction). Such lines come
/// between nearly every two instructions; as ends of blocks they cost a sixth of what this tool saves (the shop: 9,704
/// bytes without them, 8,315 with them). So they go with the next instruction, and in front of the call when it becomes
/// part of a subroutine: in their order, so that DWARF's ranges stay ranges, only shorter.
fn is_note(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with(".loc\t") || t.starts_with(".loc ") || line.strip_prefix(".Ltmp").and_then(|r| r.strip_suffix(':')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Default)]
struct Program {
    /// Each different instruction once; lines have its number.
    known: Vec<Instruction>,
    numbers: HashMap<String, u32>,
    lines: Vec<Line>,
    /// The sequences that are subroutines now.
    shared: Vec<Vec<u32>>,
}

/// What the tool has done, in bytes of code.
#[derive(Debug, PartialEq)]
pub struct Done {
    pub before: u32,
    pub after: u32,
}

impl Program {
    fn number(&mut self, text: String, zero_page: &dyn Fn(&str) -> bool) -> u32 {
        if let Some(&n) = self.numbers.get(&text) {
            return n;
        }
        let (bytes, sort) = describe(&text, zero_page);
        self.known.push(Instruction { text: text.clone(), bytes, sort });
        let n = self.known.len() as u32 - 1;
        self.numbers.insert(text, n);
        n
    }

    fn read(text: &str) -> Program {
        let zero_page: std::collections::HashSet<&str> = text.lines().filter_map(|l| l.trim().strip_prefix(".zeropage")).map(str::trim).collect();
        let mut p = Program::default();
        let mut code = false;
        let mut notes = Vec::new();
        for l in text.lines() {
            let t = l.trim();
            if let Some(s) = t.strip_prefix(".section") {
                code = s.trim().starts_with(".text");
            } else if t == ".text" {
                code = true;
            } else if t == ".data" || t == ".bss" {
                code = false;
            }
            // Labels begin at the margin, and instructions don't.
            if code && l.starts_with(['\t', ' ']) && !t.is_empty() && !t.starts_with(['.', ';']) && !t.contains(':') {
                let plain = t.split(';').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
                let n = p.number(plain, &|s| zero_page.contains(s));
                p.lines.push(Line::Code(n, std::mem::take(&mut notes)));
            } else if code && is_note(l) {
                notes.push(l.into());
            } else {
                // Anything else ends a block anyway: the notes stay in front of it.
                p.lines.extend(notes.drain(..).map(Line::Other));
                p.lines.push(Line::Other(l.into()));
            }
        }
        p.lines.extend(notes.into_iter().map(Line::Other));
        p
    }

    fn bytes(&self) -> u32 {
        let of = |n: &u32| self.known[*n as usize].bytes;
        self.lines.iter().map(|l| if let Line::Code(n, _) = l { of(n) } else { 0 }).sum::<u32>() + self.shared.iter().flatten().map(of).sum::<u32>()
    }

    /// The pieces that sequences may come from: where they begin, and how long they are. They end
    /// at a label, at a branch, and behind `RTS` or `JMP`.
    fn blocks(&self) -> Vec<(Place, usize)> {
        let mut v = Vec::new();
        let mut begin = None;
        // The label right in front of this line, and the one right in front of the block.
        let (mut label, mut name) = ("", "");
        for (i, l) in self.lines.iter().enumerate() {
            let sort = if let Line::Code(n, _) = l { Some(self.known[*n as usize].sort) } else { None };
            if matches!(sort, Some(Sort::Plain | Sort::Push | Sort::Pull | Sort::Call | Sort::End)) && begin.is_none() {
                begin = Some(i);
                name = label;
            }
            let end = match sort {
                None | Some(Sort::Apart) => i,
                Some(Sort::End) => i + 1,
                _ => continue,
            };
            if let Some(b) = begin.take() {
                // Does the branch go back to the beginning of this very block? Then it is a loop.
                let target = if let Line::Code(n, _) = l { self.known[*n as usize].text.split(' ').nth(1) } else { None };
                if name.is_empty() || target != Some(name) {
                    v.push((Place { of: None, at: b as u32 }, end - b));
                }
            }
            match l {
                Line::Other(t) => {
                    if let Some((new, _)) = t.split_once(':').filter(|_| !t.starts_with(['\t', ' '])) {
                        label = new;
                    }
                }
                Line::Code(..) => label = "",
            }
        }
        if let Some(b) = begin {
            v.push((Place { of: None, at: b as u32 }, self.lines.len() - b));
        }
        v.extend(self.shared.iter().enumerate().map(|(n, s)| (Place { of: Some(n as u32), at: 0 }, s.len())));
        v
    }

    fn code(&self, p: Place, i: usize) -> u32 {
        match p.of {
            Some(n) => self.shared[n as usize][p.at as usize + i],
            None => match &self.lines[p.at as usize + i] {
                Line::Code(n, _) => *n,
                Line::Other(_) => unreachable!("a block has only instructions"),
            },
        }
    }

    /// One round: the best sequences become subroutines. `false`: there are none left.
    fn round(&mut self) -> bool {
        let mut found: HashMap<Vec<u32>, Vec<Place>> = HashMap::new();
        for (place, len) in self.blocks() {
            let block: Vec<u32> = (0..len).map(|i| self.code(place, i)).collect();
            for from in 0..len {
                let (mut depth, mut lowest) = (0i32, 0);
                for (n, &code) in block[from..].iter().take(LONGEST).enumerate() {
                    let sort = self.known[code as usize].sort;
                    match sort {
                        Sort::Push => depth += 1,
                        Sort::Pull => depth -= 1,
                        _ => {}
                    }
                    // Below 0, it takes something that others have put on the stack.
                    lowest = depth.min(lowest);
                    // With RTS or JMP at the end, the stack may be as it likes.
                    if n > 0 && (sort == Sort::End || depth == 0 && lowest == 0) {
                        found.entry(block[from..=from + n].to_vec()).or_default().push(Place { at: place.at + from as u32, ..place });
                    }
                }
            }
        }
        let mut best: Vec<(i32, Vec<u32>, Vec<Place>)> = found.into_iter().filter(|(_, p)| p.len() > 1).map(|(s, p)| (self.gain(&s, p.len()), s, p)).filter(|x| x.0 > 0).collect();
        // Always in the same order, so that the same program comes out.
        best.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.len().cmp(&a.1.len())).then(a.1.cmp(&b.1)));

        let mut taken: HashMap<Option<u32>, std::collections::BTreeMap<u32, u32>> = HashMap::new();
        let mut edits: Vec<(Place, usize, u32)> = Vec::new();
        for (hoped, sequence, places) in best {
            let len = sequence.len() as u32;
            let mut free: Vec<Place> = Vec::new();
            for p in places {
                // Not over another one, and not over itself.
                let t = taken.entry(p.of).or_default();
                if t.range(..p.at + len).next_back().is_none_or(|(_, &end)| end <= p.at) && free.last().is_none_or(|l| l.of != p.of || l.at + len <= p.at) {
                    free.push(p);
                }
            }
            // If others have taken much of it, it gets another chance in the next round.
            if free.len() < 2 || self.gain(&sequence, free.len()) < (hoped * 7 / 10).max(1) {
                continue;
            }
            let jump = self.known[sequence[sequence.len() - 1] as usize].sort == Sort::End;
            let name = format!("{PREFIX}{}", self.shared.len());
            let call = self.number(format!("{} {name}", if jump { "jmp" } else { "jsr" }), &|_| false);
            for p in free {
                taken.entry(p.of).or_default().insert(p.at, p.at + len);
                edits.push((p, len as usize, call));
            }
            let mut body = sequence;
            if !jump {
                let rts = self.number("rts".into(), &|_| false);
                body.push(rts);
            }
            self.shared.push(body);
        }
        // From the back, so that the places in front of it stay right.
        edits.sort_by_key(|e| std::cmp::Reverse((e.0.of, e.0.at)));
        for (p, len, call) in &edits {
            let range = p.at as usize..p.at as usize + len;
            match p.of {
                Some(n) => drop(self.shared[n as usize].splice(range, [*call])),
                None => {
                    // A block has only instructions; their notes go in front of the call.
                    let notes = self.lines[range.clone()].iter_mut().flat_map(|l| if let Line::Code(_, n) = l { std::mem::take(n) } else { Vec::new() }).collect();
                    drop(self.lines.splice(range, [Line::Code(*call, notes)]));
                }
            }
        }
        !edits.is_empty()
    }

    /// The bytes it saves at so many places.
    fn gain(&self, sequence: &[u32], places: usize) -> i32 {
        let bytes: u32 = sequence.iter().map(|&n| self.known[n as usize].bytes).sum();
        let rts = if self.known[sequence[sequence.len() - 1] as usize].sort == Sort::End { 0 } else { 1 };
        places as i32 * (bytes as i32 - 3) - bytes as i32 - rts
    }

    fn write(&self) -> String {
        let mut t = String::new();
        for l in &self.lines {
            match l {
                Line::Code(n, notes) => {
                    for o in notes {
                        t += o;
                        t.push('\n');
                    }
                    t += &format!("\t{}\n", self.known[*n as usize].text);
                }
                Line::Other(o) => {
                    t += o;
                    t.push('\n');
                }
            }
        }
        for (n, s) in self.shared.iter().enumerate() {
            let name = format!("{PREFIX}{n}");
            t += &format!("\n\t.section\t.text.{name},\"ax\",@progbits\n\t.type\t{name},@function\n{name}:\n");
            for i in s {
                t += &format!("\t{}\n", self.known[*i as usize].text);
            }
            t += &format!("\t.size\t{name}, .-{name}\n");
        }
        t
    }
}

/// A line, or an instruction in one of the sequences that were taken out before.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    of: Option<u32>,
    at: u32,
}

fn describe(text: &str, zero_page: &dyn Fn(&str) -> bool) -> (u32, Sort) {
    let (op, operand) = text.split_once(' ').unwrap_or((text, ""));
    if BRANCHES.contains(&op) {
        return (2, Sort::Apart);
    }
    if IMPLIED.contains(&op) && operand.is_empty() {
        let sort = match op {
            "pha" | "php" => Sort::Push,
            "pla" | "plp" => Sort::Pull,
            "rts" => Sort::End,
            // The stack pointer itself, and what ends an interrupt.
            "tsx" | "txs" | "rti" | "brk" => Sort::Apart,
            _ => Sort::Plain,
        };
        return (1, sort);
    }
    if !OTHERS.contains(&op) {
        // Not an instruction this file knows: it has no size either.
        return (0, Sort::Apart);
    }
    let sort = match op {
        "jmp" => Sort::End,
        // The place it comes from is shown on the screen (c64-sys/asm/abort.s).
        "jsr" if operand == "abort" => Sort::Apart,
        "jsr" => Sort::Call,
        _ => Sort::Plain,
    };
    let name = operand.split([',', '+', '-']).next().unwrap_or("").trim();
    let short = zero_page(name) || name.parse::<u32>().is_ok_and(|n| n < 256);
    let bytes = match operand {
        "" | "a" => 1,
        _ if op == "jmp" || op == "jsr" => 3,
        _ if operand.starts_with(['#', '(']) => 2,
        // Only LDX and STX can do this with the zero page.
        _ if operand.ends_with(",y") && op != "ldx" && op != "stx" => 3,
        _ if short => 2,
        _ => 3,
    };
    (bytes, sort)
}

/// The way back: every subroutine of this tool where it is called. That must give the program as it was.
fn restored(small: &Program) -> Vec<&str> {
    fn add<'a>(p: &'a Program, n: u32, to: &mut Vec<&'a str>) {
        let text = p.known[n as usize].text.as_str();
        match text.split_once(' ').and_then(|(op, name)| Some((op, name.strip_prefix(PREFIX)?.parse::<usize>().ok()?))) {
            Some((op, which)) => {
                p.shared[which].iter().for_each(|&n| add(p, n, to));
                // Called, it comes back to here: with its own RTS, or with that of the one it ends with a jump to.
                if op == "jsr" && to.pop() != Some("rts") {
                    to.push("a call that doesn't come back");
                }
            }
            None => to.push(text),
        }
    }
    let mut v = Vec::new();
    for l in &small.lines {
        match l {
            Line::Code(n, notes) => {
                v.extend(notes.iter().map(String::as_str));
                add(small, *n, &mut v);
            }
            Line::Other(t) => v.push(t),
        }
    }
    v
}

/// The assembly text of a program, with its repeated sequences as subroutines. `None`: the way back doesn't give the same
/// program, so there is a mistake in this file.
pub fn shrink(text: &str) -> Option<(String, Done)> {
    let mut p = Program::read(text);
    let before = p.bytes();
    while p.round() {}
    let after = p.bytes();
    let before_all = Program::read(text);
    // The same instructions and other lines, and the same notes in the same order (they may come earlier).
    fn apart(v: Vec<&str>) -> (Vec<&str>, Vec<&str>) {
        v.into_iter().partition(|l| !is_note(l))
    }
    if apart(restored(&p)) != apart(restored(&before_all)) {
        return None;
    }
    Some((p.write(), Done { before, after }))
}

/// The compiler's settings for `--small`.
///
/// Without the texts of error messages: every error is a call of `abort` (c64-sys/asm/abort.s).
/// Since Rust 1.100 a panic strategy of its own (before: `panic_immediate_abort`, a feature of
/// `core`); `core` is built with it as well.
///
/// And less inlining: a function is built into its callers only if that makes the program
/// smaller. Rust 1.100's LLVM inlines more than 1.87's did (5 % more code in the shop).
pub fn smallest(cargo: &mut Command) {
    cargo.env("CARGO_UNSTABLE_BUILD_STD_FEATURES", "optimize_for_size");
    cargo.env("CARGO_UNSTABLE_PANIC_IMMEDIATE_ABORT", "true").env("CARGO_PROFILE_RELEASE_PANIC", "immediate-abort");
    // Added to the flags of the settings file (cargo joins lists).
    cargo.args(["--config", &format!("target.mos-unknown-none.rustflags=[\"-C\", \"llvm-args=-inline-threshold={INLINE_THRESHOLD}\"]")]);
}

/// LLVM's limit for the cost of a function that is built into its caller.
pub const INLINE_THRESHOLD: u32 = 0;

/// Puts this tool before the compiler and the linker of this call of cargo. `tool`: the program `cargo-c64`.
pub fn use_for(cargo: &mut Command, tool: &Path) {
    cargo.env(VARIABLE, "1").env("RUSTC_WORKSPACE_WRAPPER", tool);
    cargo.args(["--config", &format!("target.mos-unknown-none.linker={:?}", tool.display().to_string())]);
}

/// Cargo starts this instead of rustc, with rustc's path in front (`RUSTC_WORKSPACE_WRAPPER`), and
/// rustc starts it instead of the linker.
pub fn between(args: &[String]) -> R<()> {
    match args.split_first() {
        Some((first, rest)) if Path::new(first).file_stem().is_some_and(|n| n == "rustc") => compile(first, rest),
        _ => link(args),
    }
}

/// The compiler. For a program, and not for a build script, it writes its assembly text, too.
/// (Not for everything: it can't write that of `core`.)
fn compile(rustc: &str, args: &[String]) -> R<()> {
    let has = |option: &str, value: &str| args.windows(2).any(|w| w[0] == option && w[1].contains(value)) || args.iter().any(|a| a.starts_with(&format!("{option}=")) && a.contains(value));
    let mut c = Command::new(rustc);
    c.args(args);
    if has("--crate-type", "bin") && has("--target", "mos") {
        c.arg("--emit=asm");
    }
    run(&mut c)
}

/// Makes the program smaller, and then starts the linker.
fn link(args: &[String]) -> R<()> {
    let mut args = args.to_vec();
    let out = args.iter().position(|a| a == "-o").and_then(|i| args.get(i + 1)).cloned().ok_or("cargo c64, as the linker: no -o")?;
    let objects: Vec<usize> = (0..args.len()).filter(|&i| args[i].ends_with(".rcgu.o")).collect();
    let asm = PathBuf::from(format!("{out}.s"));
    // The compiler makes one piece of the whole program (lto). Anything else is linked as it is.
    if let (&[i], Ok(text)) = (&objects[..], std::fs::read_to_string(&asm)) {
        let (s, o) = (format!("{out}.small.s"), format!("{out}.small.o"));
        let Some((small, _)) = shrink(&text) else {
            crate::write(Path::new(&s), &text)?;
            return Err(format!("cargo c64 has made a mistake while it made the program smaller. It works without --small.\nPlease report it, with this file: {s}"));
        };
        crate::write(Path::new(&s), small)?;
        run(Command::new(LINKER).args(["-c", &s, "-o", &o]))?;
        args[i] = o;
    } else {
        eprintln!("cargo c64: {} isn't in one piece ({} files): it isn't made smaller", asm.display(), objects.len());
    }
    run(Command::new(LINKER).args(&args))
}

/// Rust reads what the linker says, so it goes on to there.
fn run(c: &mut Command) -> R<()> {
    let name = c.get_program().to_string_lossy().into_owned();
    let s = c.status().map_err(|e| format!("cannot start {name}: {e}"))?;
    if s.success() { Ok(()) } else { Err(format!("{name} failed: {s}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A function with this body, `times` times, each with another instruction in front and behind.
    fn program(body: &str, end: &str, times: usize) -> String {
        let mut t = String::from("\t.zeropage\t__rc2\n\t.zeropage\t__rc3\n");
        for n in 0..times {
            t += &format!("\t.section\t.text.f{n},\"ax\",@progbits\nf{n}:\n\tldy\t#{n}\n");
            body.split('/').for_each(|i| t += &format!("\t{i}\n"));
            end.split('/').for_each(|i| t += &format!("\t{}\n", i.replace('#', &format!("#{n}"))));
        }
        t
    }

    const COPY: &str = "lda\t__rc2/sta\ttable/lda\t__rc3/sta\ttable+1";

    #[test]
    fn a_sequence_becomes_a_subroutine() {
        let (t, d) = shrink(&program(COPY, "ldx\t#/rts", 4)).expect("the same");
        // Four times 2 + 2 + 3 + 2 + 3 + 2 + 1; then four calls, and once 10 + RTS.
        assert_eq!(d, Done { before: 4 * 15, after: 4 * 8 + 11 });
        assert_eq!(t.matches("jsr c64_shared_0").count(), 4);
        assert!(t.contains("c64_shared_0:\n\tlda __rc2\n\tsta table\n\tlda __rc3\n\tsta table+1\n\trts\n"), "{t}");
    }

    #[test]
    fn an_end_is_jumped_to() {
        let (t, d) = shrink(&program(&format!("{COPY}/pla"), "rts", 3)).expect("the same");
        assert_eq!((t.matches("jmp c64_shared_0").count(), t.matches("jsr").count()), (3, 0), "{t}");
        assert_eq!(d, Done { before: 3 * 14, after: 3 * 5 + 12 });
    }

    #[test]
    fn what_must_stay() {
        // What others have put on the stack; a branch; the stack pointer; the place of an error.
        for (i, sort) in [("pla", Sort::Pull), ("bne\tf0", Sort::Apart), ("tsx", Sort::Apart), ("jsr\tabort", Sort::Apart), (".byte\t1", Sort::Apart)] {
            let (t, d) = shrink(&program(&format!("inx/{i}/iny/inx"), "ldx\t#/rts", 9)).expect("the same");
            assert_eq!(d.before, d.after, "{i}: {t}");
            if !i.starts_with('.') {
                assert!(describe(&i.replace('\t', " "), &|_| false).1 == sort, "{i}");
            }
        }
        // The same with both halves.
        let (t, d) = shrink(&program("pha/lda\ttable/sta\ttable+9/pla", "ldx\t#/rts", 9)).expect("the same");
        assert!(d.after < d.before && t.contains("\tpha\n\tlda table\n\tsta table+9\n\tpla\n\trts\n"), "{t}");
    }

    #[test]
    fn shared_code_shares_too() {
        // Two kinds that are the same at the end: that becomes a third one, and both jump to it.
        let mut t = program(&format!("iny/{COPY}/lda\t__rc2/sta\tlast"), "ldx\t#/rts", 6);
        t += &program(&format!("dey/{COPY}/lda\t__rc2/sta\tlast"), "ldx\t#/rts", 6);
        let (t, d) = shrink(&t).expect("the same");
        assert!(d.after < d.before && t.contains("\tjsr c64_shared_"), "{t}");
        // `shrink` itself looks whether the way back gives the same program, and notices when it doesn't.
        let mut p = Program::read(&program(COPY, "ldx\t#/rts", 4));
        let all = Program::read(&program(COPY, "ldx\t#/rts", 4));
        while p.round() {}
        assert!(restored(&p) == restored(&all));
        p.shared[0].swap(1, 2);
        assert!(restored(&p) != restored(&all));
    }

    #[test]
    fn loops_stay() {
        let body = |back: &str| {
            let mut t = program("", "rts", 0);
            for n in 0..5 {
                let target = if back == "own" { n } else { 9 };
                t += &format!("\t.text\n.LBB{n}:\n\tlda\ttable\n\tsta\ttable+9\n\tlda\ttable+2\n\tbne\t.LBB{target}\n\trts\n");
            }
            let (_, d) = shrink(&t).expect("the same");
            d.after < d.before
        };
        assert!(!body("own") && body("another"));
    }

    #[test]
    fn notes_for_the_debugger_pass() {
        // Between every two instructions, as with `debug = 2`.
        let plain = program(COPY, "ldx\t#/rts", 4);
        let mut n = 0;
        let with = plain.lines().map(|l| {
            n += 1;
            if l.starts_with('\t') && !l.starts_with("\t.") { format!(".Ltmp{n}:\n\t.loc\t1 {n} 5\n{l}\n") } else { format!("{l}\n") }
        }).collect::<String>();
        let (small, d) = shrink(&with).expect("the same");
        assert_eq!(d, shrink(&plain).expect("the same").1, "as much smaller as without the notes");
        let notes = |t: &str| t.lines().filter(|l| is_note(l)).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(notes(&small), notes(&with), "every note, in its order");
        assert!(notes(&with).len() > 30 && small.contains(".Ltmp6:\n\t.loc\t1 6 5\n"), "{small}");
        // Labels of the program aren't notes, nor are `.loc` lines outside the code.
        assert!(!is_note(".LBB0_3:") && !is_note(".Ltmp:") && !is_note(".Ltmpx:") && is_note("\t.loc\t1 2 3 is_stmt 0"));
    }

    #[test]
    fn other_sections_stay() {
        let t = program(COPY, "ldx\t#/rts", 4).replace(".text.f", ".c64_high.f");
        let (new, d) = shrink(&t).expect("the same");
        assert_eq!((new, d), (t, Done { before: 0, after: 0 }));
    }

    #[test]
    fn sizes() {
        for (i, bytes) in [("lda __rc2", 2), ("lda __rc2,y", 3), ("ldx __rc2,y", 2), ("lda __rc2+1", 2), ("lda 5", 2), ("lda 53280", 3), ("lda (__rc2),y", 2), ("jmp (__rc2)", 3), ("asl", 1), ("asl a", 1), ("lda #mos16lo(x)", 2), ("jsr x", 3)] {
            assert_eq!(describe(i, &|n| n == "__rc2").0, bytes, "{i}");
        }
    }

    /// Measures a whole program: `SHRINK_FILE=<the compiler's .s> cargo test -p cargo-c64 shrink_a_file -- --ignored
    /// --nocapture`. Writes what comes out beside it, as `<file>.small`.
    #[test]
    #[ignore]
    fn shrink_a_file() {
        let file = std::env::var("SHRINK_FILE").expect("SHRINK_FILE");
        let text = std::fs::read_to_string(&file).expect("the file");
        let (small, d) = shrink(&text).expect("the same program");
        std::fs::write(format!("{file}.small"), small).expect("written");
        println!("{file}: {} bytes of code, {} after, {} saved", d.before, d.after, d.before - d.after);
    }
}
