//! How deep the stack of a program can get, found in the finished program before it runs.
//!
//! Compiled Rust keeps the local variables of a function in a *frame* on its own stack (the "soft stack", whose pointer
//! is `__rc0`/`__rc1` in the zero page). It begins at `$D000` and grows down, towards the end of the program's variables.
//! Nothing stops it there: a program whose stack gets too deep overwrites its own variables, and goes wrong somewhere
//! else, later (docs/c64-notes.md, "A program that is too big doesn't always say so").
//!
//! The compiler tells the size of each frame (`-Z emit-stack-sizes` puts them into the section `.stack_sizes`: a 2-byte
//! address and the size as ULEB128, for each function). This module follows the calls from the start of the program
//! (`JSR`, and `JMP` to another function) through the machine code and adds the frames up along the deepest way.
//!
//! What it can't know, and how it counts it:
//! - **Calls through a function pointer** (`JSR __call_indir` in compiled code; `JMP ($xx)` in assembly that is given
//!   an address in a register, as `c64_data_try`): the deepest function that could be called there counts. See
//!   [`targets_of_pointers`] for which those are. This can be more than really happens, never less, unless such a call
//!   leads back into a function that is still running (recursion through a pointer), which is not followed: that is
//!   how a value is formatted inside another (`core::fmt::write` → a `Display` → `write!` → `core::fmt::write`).
//! - **Recursion** (a function that calls itself, directly or through others): there is no limit to find. The result
//!   names it in [`Stack::recursive`] and counts each function once. A panic while a panic is reported isn't
//!   counted as one, nor are assembly pieces that jump into each other: neither uses more of this stack each time.
//! - **Interrupt handlers** have stacks of their own (c64-irq's `entry.s`), so they don't count here.
//! - The processor's own stack (page 1: return addresses, saved registers) is not counted.
//! - **Assembly** uses no frames here: SDK routines keep what they need in the zero page or on the processor's stack.
//!
//! A `JMP` into compiled code is a tail call (the frame is released before); into assembly, or into a piece that
//! `--small` took out of a function, it counts as a call. A `JMP` or `JSR` into the middle of a piece of code counts as
//! all of it, and code without a size of its own (much of the start-up code) ends where the next name begins.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::dis::instruction;
use crate::elf::Elf;
use crate::names::readable;

/// Where the stack begins when nothing in the program says otherwise (the llvm-mos C64 link script: `__stack`).
const TOP: u32 = 0xD000;

/// What was found.
#[derive(Debug, PartialEq)]
pub struct Stack {
    /// Where the stack begins (`__stack`); it grows down from there.
    pub top: u32,
    /// The most bytes the frames can take at one moment.
    pub deepest: u32,
    /// The functions along that way, readable, from the start of the program to the deepest one, each with its frame.
    pub path: Vec<(String, u32)>,
    /// A call through a function pointer is on that way, and was counted as the deepest function it could call.
    pub guessed: bool,
    /// A function that calls itself, directly or through others: then `deepest` counts each function on the way once.
    pub recursive: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    /// `JSR`: the caller's frame stays.
    Call(u32),
    /// `JMP` to another function. If the target is compiled code (it has a frame size), the caller has released its
    /// frame before (a tail call); else (assembly, or a piece that `--small` took out of a function) it counts on.
    Jump(u32),
    /// Through a function pointer. `given`: assembly that jumps to an address its caller has just put into a register
    /// (`c64_data_try`), rather than compiled code that may have it from anywhere.
    Pointer { given: bool },
}

struct Function {
    addr: u32,
    name: String,
    frame: Option<u32>,
    edges: Vec<Edge>,
}

/// The frame sizes from `.stack_sizes`: address → bytes. None if the section isn't there or can't be read.
fn frames(elf: &Elf, file: &[u8]) -> Option<HashMap<u32, u32>> {
    let s = elf.sections.iter().find(|s| s.name == ".stack_sizes")?;
    let bytes = file.get(s.offset as usize..(s.offset + s.size) as usize)?;
    let mut out = HashMap::new();
    let mut at = 0;
    while at < bytes.len() {
        let addr = u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]) as u32;
        at += 2;
        let (mut size, mut shift) = (0u32, 0);
        loop {
            let b = *bytes.get(at)?;
            at += 1;
            size |= ((b & 0x7F) as u32).checked_shl(shift)?;
            shift += 7;
            if b & 0x80 == 0 {
                break;
            }
        }
        out.insert(addr, size);
    }
    Some(out)
}

/// The deepest the stack can get, from `_start` (or `main`) on. None for a program built without `.stack_sizes`, or
/// one in which they don't fit to the functions.
pub fn deepest(elf: &Elf, file: &[u8]) -> Option<Stack> {
    let frames = frames(elf, file)?;
    // Each piece of code once, with its end: its size, or (assembly often has none) the next name behind it.
    let mut starts: BTreeMap<u32, (&str, u32, usize)> = BTreeMap::new();
    for s in &elf.symbols {
        let Some(i) = s.section.filter(|&i| elf.sections[i].exec) else { continue };
        let e = starts.entry(s.addr).or_insert((&s.name, s.size, i));
        // The name with the larger size: `memcmp` rather than a second entry of no size.
        if s.size > e.1 {
            *e = (&s.name, s.size, i);
        }
    }
    if frames.keys().any(|a| !starts.contains_key(a)) {
        return None;
    }
    let call_indir = elf.symbol("__call_indir");
    let addrs: Vec<u32> = starts.keys().copied().collect();
    let mut functions: Vec<Function> = Vec::new();
    // Per function: the addresses of functions it loads as two immediate bytes.
    let mut loads: Vec<BTreeSet<u32>> = Vec::new();
    for (k, (&addr, &(name, size, sec))) in starts.iter().enumerate() {
        let compiled = frames.contains_key(&addr);
        let mut taken = BTreeSet::new();
        let section = &elf.sections[sec];
        let section_end = section.addr + section.size;
        let next = addrs.get(k + 1).copied().unwrap_or(section_end).min(section_end);
        let end = if size > 0 { addr + size } else { next };
        let mut edges = Vec::new();
        let mut immediates: Vec<u8> = Vec::new();
        let mut at = addr;
        let mut last = 0x60;
        while at < end {
            let off = (section.offset + at - section.addr) as usize;
            let Some(code) = file.get(off..(off + 3).min(file.len())) else { break };
            last = code[0];
            let (_, len, target) = instruction(at as u16, code);
            let target = target.map(u32::from);
            match (code[0], target) {
                (0x20 | 0x4C, Some(t)) if Some(t) == call_indir => edges.push(Edge::Pointer { given: false }),
                // A subroutine inside the same function: its code is looked at anyway.
                (0x20, Some(t)) if (addr..end).contains(&t) => {}
                (0x20, Some(t)) => edges.push(Edge::Call(t)),
                // A jump inside the function is a loop or a branch.
                (0x4C, Some(t)) if !(addr..end).contains(&t) => edges.push(Edge::Jump(t)),
                // `JMP ($14)` in assembly: a pointer in one of the compiler's registers, as c64_data_try calls the
                // function it is given. Not followed: in compiled code it is the jump table of a `match` (calls through
                // pointers go to `__call_indir`, which is such a jump itself: its callers count it); routines that
                // jump into the ROM; and through an address above the zero page, a vector of the ROM or of an
                // interrupt, which has a stack of its own.
                (0x6C, Some(t)) if (0x04..0x22).contains(&t) && !compiled && Some(addr) != call_indir && !INTO_THE_ROM.contains(&name) => edges.push(Edge::Pointer { given: true }),
                _ => {}
            }
            // LDA #, LDX #, LDY #: the two halves of an address, in either order, one right after the other (other
            // instructions between them, as STX __rc2). Pairs further apart would find addresses that are none.
            if matches!(code[0], 0xA9 | 0xA2 | 0xA0) {
                let v = code.get(1).copied().unwrap_or(0);
                if let Some(&p) = immediates.last() {
                    for a in [u16::from_le_bytes([p, v]), u16::from_le_bytes([v, p])] {
                        if a as u32 != addr && starts.contains_key(&(a as u32)) {
                            taken.insert(a as u32);
                        }
                    }
                }
                immediates.push(v);
            }
            at += len as u32;
        }
        // Assembly can run on into the next piece: the start-up code is one piece per step (`_start`,
        // `__do_init_stack`, ..., `JSR main`). Compiled code always ends with RTS or JMP, or with a call that doesn't
        // come back (`abort`), behind which another function begins.
        if !compiled && !matches!(last, 0x60 | 0x40 | 0x4C | 0x6C) && end < section_end {
            edges.push(Edge::Jump(end));
        }
        functions.push(Function { addr, name: name.to_string(), frame: frames.get(&addr).copied(), edges });
        loads.push(taken);
    }
    let index: HashMap<u32, usize> = functions.iter().enumerate().map(|(i, f)| (f.addr, i)).collect();
    // A target in the middle of a function counts as all of that function; one outside of the program (the ROM) as
    // nothing: the ROM uses only the processor's stack.
    let of = |t: u32| index.get(&t).copied().or_else(|| starts.range(..=t).next_back().filter(|(_, v)| t < elf.sections[v.2].addr + elf.sections[v.2].size).and_then(|(a, _)| index.get(a).copied()));
    let pointers = targets_of_pointers(elf, file, &functions, &loads, &index, &of);
    let root = elf.symbol("_start").or_else(|| elf.symbol("main")).and_then(|a| index.get(&a).copied())?;
    let mut walk = Walk { functions: &functions, of: &of, targets: &pointers, state: vec![State::New; functions.len()], recursive: None, running: Vec::new() };
    let (deepest, _) = walk.depth(root, Via::Call);
    let mut path = Vec::new();
    let mut guessed = false;
    let mut at = Some(root);
    while let Some(i) = at {
        path.push((readable(&functions[i].name), functions[i].frame.unwrap_or(0)));
        let State::Done { next, pointer, .. } = walk.state[i] else { break };
        guessed |= pointer;
        at = next;
    }
    let top = top(elf, file);
    let recursive = walk.recursive.map(|i| readable(&functions[i].name));
    Some(Stack { top, deepest, path, guessed, recursive })
}

/// Where the stack begins: `c64::main!(start, stack_top = ..)` writes it into `c64_stack_top`, else the link script's
/// `__stack`, else $D000.
pub fn top(elf: &Elf, file: &[u8]) -> u32 {
    let chosen = word(elf, file, "c64_stack_top");
    chosen.unwrap_or_else(|| elf.symbols.iter().find(|s| s.name == "__stack" && s.section.is_none()).map_or(TOP, |s| s.addr))
}

/// What the program keeps for its stack, if it says so: `c64::main!(start, stack_reserve = ..)` writes it into
/// `c64_stack_reserve`.
pub fn reserve(elf: &Elf, file: &[u8]) -> Option<u32> {
    word(elf, file, "c64_stack_reserve")
}

/// The two bytes of a variable in the file.
fn word(elf: &Elf, file: &[u8], name: &str) -> Option<u32> {
    elf.symbols.iter().find(|s| s.name == name).and_then(|s| {
        let sec = &elf.sections[s.section?];
        let at = (sec.offset + s.addr.checked_sub(sec.addr)?) as usize;
        file.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32)
    })
}

/// Assembly routines of the SDK whose `JMP ($xx)` goes into the ROM (`c64-kernal/asm/call.s`).
const INTO_THE_ROM: [&str; 1] = ["c64_kernal_call"];

/// For each function that calls through a pointer, the functions it can reach there; empty for the others.
///
/// A function pointer comes from somewhere: from a table (the program's data: a `dyn` type's functions, the list of tests,
/// `.init_array`), or from the code that loads its address (`LDA #<f`, `LDX #>f`) and hands it on, in an argument or in
/// memory. So a call through a pointer can reach the functions of the tables, and those whose address is loaded in a
/// function that can lead to the call: itself, its callers, their callers, and so on, also through other pointers.
/// Assembly that is given the address in a register reaches what its callers load; a caller that loads none hands on
/// one it got from elsewhere, and counts as such a call itself.
fn targets_of_pointers<F: Fn(u32) -> Option<usize>>(elf: &Elf, file: &[u8], functions: &[Function], loads: &[BTreeSet<u32>], index: &HashMap<u32, usize>, of: &F) -> Vec<Vec<usize>> {
    let mut tables = BTreeSet::new();
    for s in elf.sections.iter().filter(|s| s.alloc && s.in_file && !s.exec && s.addr >= 0x100) {
        let Some(bytes) = file.get(s.offset as usize..(s.offset + s.size) as usize) else { continue };
        for w in bytes.windows(2) {
            if let Some(&i) = index.get(&(u16::from_le_bytes([w[0], w[1]]) as u32)) {
                tables.insert(i);
            }
        }
    }
    let loaded: Vec<BTreeSet<usize>> = loads.iter().map(|l| l.iter().filter_map(|a| index.get(a).copied()).collect()).collect();
    // Who calls whom, a pointer counted as a call of all functions whose address the program takes anywhere.
    let anywhere: BTreeSet<usize> = tables.iter().copied().chain(loaded.iter().flatten().copied()).collect();
    // All callers (for the wide answer), and the direct ones.
    let mut callers: Vec<Vec<usize>> = vec![Vec::new(); functions.len()];
    let mut direct: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); functions.len()];
    for (i, f) in functions.iter().enumerate() {
        for e in &f.edges {
            match *e {
                Edge::Call(t) | Edge::Jump(t) => of(t).into_iter().for_each(|t| {
                    callers[t].push(i);
                    direct[t].insert(i);
                }),
                Edge::Pointer { .. } => anywhere.iter().for_each(|&t| callers[t].push(i)),
            }
        }
    }
    let wide = |i: usize| {
        let mut seen = vec![false; functions.len()];
        let mut todo = vec![i];
        seen[i] = true;
        let mut can: BTreeSet<usize> = tables.clone();
        while let Some(c) = todo.pop() {
            can.extend(&loaded[c]);
            for &up in &callers[c] {
                if !std::mem::replace(&mut seen[up], true) {
                    todo.push(up);
                }
            }
        }
        can
    };
    functions
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let kinds = f.edges.iter().filter_map(|e| if let Edge::Pointer { given } = e { Some(*given) } else { None });
            let mut can = BTreeSet::new();
            for given in kinds.collect::<BTreeSet<bool>>() {
                if given {
                    can.extend(&loaded[i]);
                    for &c in &direct[i] {
                        if loaded[c].is_empty() { can.extend(wide(c)) } else { can.extend(&loaded[c]) }
                    }
                } else {
                    can.extend(wide(i));
                }
            }
            can.into_iter().collect()
        })
        .collect()
}

#[derive(Clone, Copy)]
enum State {
    New,
    Running,
    /// Its depth, the function along the deepest way from it, and whether that step goes through a pointer.
    Done { depth: u32, next: Option<usize>, pointer: bool },
}

struct Walk<'a, F: Fn(u32) -> Option<usize>> {
    functions: &'a [Function],
    of: &'a F,
    /// Per function: what its calls through pointers can reach.
    targets: &'a [Vec<usize>],
    state: Vec<State>,
    recursive: Option<usize>,
    /// The functions running now, each with how it was entered.
    running: Vec<(usize, Via)>,
}

/// How a function was entered.
#[derive(Clone, Copy, PartialEq)]
enum Via {
    Call,
    Jump,
    Pointer,
}

impl<F: Fn(u32) -> Option<usize>> Walk<'_, F> {
    /// The most bytes of stack from the moment `i` is entered on, with its own frame. Second: whether it is still running
    /// (then the answer is 0).
    fn depth(&mut self, i: usize, via: Via) -> (u32, bool) {
        match self.state[i] {
            State::Done { depth, .. } => return (depth, false),
            State::Running => return (0, true),
            State::New => {}
        }
        self.state[i] = State::Running;
        self.running.push((i, via));
        let functions = self.functions;
        let f = &functions[i];
        let frame = f.frame.unwrap_or(0);
        let mut best = (frame, None, false);
        for &e in &f.edges {
            let (targets, via): (Vec<usize>, Via) = match e {
                Edge::Call(t) => ((self.of)(t).into_iter().collect(), Via::Call),
                Edge::Jump(t) => ((self.of)(t).into_iter().collect(), Via::Jump),
                Edge::Pointer { .. } => (self.targets[i].clone(), Via::Pointer),
            };
            for t in targets {
                if t == i && via == Via::Jump {
                    continue; // a loop to its own beginning
                }
                let (d, running) = self.depth(t, via);
                if running {
                    // Round to a function that is still running. Only a way round with a JSR and compiled code on it makes
                    // the stack grow: assembly that jumps between its pieces is a loop. Through a pointer somewhere on it, it is
                    // assumed not to happen (see the top of this file): `core::fmt::write` → a `Display` → `write!` →
                    // `core::fmt::write` is the formatting of a value inside another. And a panic while a panic is
                    // reported (the error screen draws with the same functions) is no recursion of the program either.
                    let from = self.running.iter().rposition(|r| r.0 == t).unwrap_or(0);
                    let round: Vec<(usize, Via)> = self.running[from + 1..].iter().copied().chain([(t, via)]).collect();
                    let panic = self.running[from..].iter().any(|r| ["_ZN4core9panicking", "rust_begin_unwind"].iter().any(|p| functions[r.0].name.starts_with(p)));
                    let compiled = round.iter().any(|r| functions[r.0].frame.is_some());
                    if !panic && compiled && round.iter().all(|r| r.1 != Via::Pointer) && round.iter().any(|r| r.1 == Via::Call) {
                        self.recursive.get_or_insert(t);
                    }
                    continue;
                }
                // A tail call to compiled code: this frame is gone before.
                let tail = via == Via::Jump && self.functions[t].frame.is_some();
                let total = if tail { d } else { frame + d };
                if total > best.0 {
                    best = (total, Some(t), via == Via::Pointer);
                }
            }
        }
        self.state[i] = State::Done { depth: best.0, next: best.1, pointer: best.2 };
        self.running.pop();
        (best.0, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::{Section, Symbol};

    #[test]
    fn the_chosen_top() {
        let (mut elf, file) = program(&[("main", &[0x60], Some(0))], &[0x00, 0xC0]);
        assert_eq!(top(&elf, &file), TOP);
        let at = elf.sections[1].addr;
        elf.symbols.push(Symbol { name: "c64_stack_top".into(), addr: at, size: 2, section: Some(1) });
        assert_eq!(top(&elf, &file), 0xC000);
    }

    #[test]
    fn the_chosen_reserve() {
        let (mut elf, file) = program(&[("main", &[0x60], Some(0))], &[0x00, 0x03]);
        assert_eq!(reserve(&elf, &file), None);
        let at = elf.sections[1].addr;
        elf.symbols.push(Symbol { name: "c64_stack_reserve".into(), addr: at, size: 2, section: Some(1) });
        assert_eq!(reserve(&elf, &file), Some(768));
    }

    /// A program: functions as (name, code, frame size or None for assembly) one after the other from $0900, and data.
    fn program(functions: &[(&str, &[u8], Option<u32>)], data: &[u8]) -> (Elf, Vec<u8>) {
        let mut code = Vec::new();
        let mut symbols = Vec::new();
        let mut sizes = Vec::new();
        for (name, c, frame) in functions {
            let addr = 0x900 + code.len() as u32;
            symbols.push(Symbol { name: name.to_string(), addr, size: c.len() as u32, section: Some(0) });
            if let Some(f) = frame {
                sizes.extend_from_slice(&(addr as u16).to_le_bytes());
                let mut v = *f;
                loop {
                    let b = (v & 0x7F) as u8;
                    v >>= 7;
                    sizes.push(if v > 0 { b | 0x80 } else { b });
                    if v == 0 {
                        break;
                    }
                }
            }
            code.extend_from_slice(c);
        }
        let mut file = code.clone();
        let data_at = file.len() as u32;
        file.extend_from_slice(data);
        let sizes_at = file.len() as u32;
        file.extend_from_slice(&sizes);
        let elf = Elf {
            sections: vec![
                Section { name: ".text".into(), addr: 0x900, size: code.len() as u32, alloc: true, in_file: true, exec: true, offset: 0 },
                Section { name: ".rodata".into(), addr: 0x900 + data_at, size: data.len() as u32, alloc: true, in_file: true, exec: false, offset: data_at },
                Section { name: ".stack_sizes".into(), addr: 0, size: sizes.len() as u32, alloc: false, in_file: true, exec: false, offset: sizes_at },
            ],
            symbols,
        };
        (elf, file)
    }

    fn jsr(a: u16) -> [u8; 3] {
        let [l, h] = a.to_le_bytes();
        [0x20, l, h]
    }

    fn jmp(a: u16) -> [u8; 3] {
        let [l, h] = a.to_le_bytes();
        [0x4C, l, h]
    }

    #[test]
    fn frames_add_up_along_the_deepest_way() {
        // main ($0900, 4 bytes): JSR a, RTS. a ($0904): JSR b, JSR c, RTS. b ($090B): RTS. c ($090C): RTS.
        let main = [&jsr(0x904)[..], &[0x60]].concat();
        let a = [&jsr(0x90B)[..], &jsr(0x90C), &[0x60]].concat();
        let (elf, file) = program(&[("main", &main, Some(10)), ("a", &a, Some(20)), ("b", &[0x60], Some(300)), ("c", &[0x60], Some(5))], &[]);
        let s = deepest(&elf, &file).unwrap();
        assert_eq!(s, Stack { top: TOP, deepest: 330, path: vec![("main".into(), 10), ("a".into(), 20), ("b".into(), 300)], guessed: false, recursive: None });
    }

    #[test]
    fn a_tail_call_releases_the_frame_first() {
        // main: JSR a. a: JMP b (compiled: tail call). b: 30.
        let (elf, file) = program(&[("main", &[&jsr(0x904)[..], &[0x60]].concat(), Some(10)), ("a", &jmp(0x907), Some(100)), ("b", &[0x60], Some(30))], &[]);
        assert_eq!(deepest(&elf, &file).unwrap().deepest, 100 + 10);
        // To assembly (no frame size) the frame stays: it may be a piece of a's own code (--small).
        let (elf, file) = program(&[("main", &[&jsr(0x904)[..], &[0x60]].concat(), Some(10)), ("a", &jmp(0x907), Some(100)), ("piece", &jsr(0x90A), None), ("b", &[0x60], Some(30))], &[]);
        assert_eq!(deepest(&elf, &file).unwrap().deepest, 10 + 100 + 30);
    }

    #[test]
    fn pointers_can_reach_every_function_whose_address_is_taken() {
        // main: LDA #<b, LDX #>b, JSR __call_indir. b is called only through it; c's address is in the data; d nowhere.
        let main = [&[0xA9, 0x0B, 0xA2, 0x09][..], &jsr(0x908), &[0x60]].concat();
        let (elf, file) = program(
            &[("main", &main, Some(2)), ("__call_indir", &[0x6C, 0x14, 0x00], None), ("b", &[0x60], Some(40)), ("c", &[0x60], Some(70)), ("d", &[0x60], Some(900))],
            &[0x0C, 0x09],
        );
        assert_eq!(elf.symbols[2].addr, 0x90B);
        let s = deepest(&elf, &file).unwrap();
        assert_eq!((s.deepest, s.guessed, s.path.clone()), (72, true, vec![("main".to_string(), 2), ("c".to_string(), 70)]));
        assert_eq!(s.recursive, None);
    }

    #[test]
    fn recursion_is_named() {
        // main: JSR a. a: JSR b. b: JSR a.
        let (elf, file) = program(&[("main", &jsr(0x903), Some(1)), ("a", &jsr(0x906), Some(10)), ("b", &jsr(0x903), Some(20))], &[]);
        let s = deepest(&elf, &file).unwrap();
        assert_eq!((s.deepest, s.recursive.as_deref()), (31, Some("a")));
    }

    #[test]
    fn start_up_code_runs_on_into_the_next_piece() {
        // _start ($0900): LDA #0, no RTS. go ($0902): JSR main. main ($0905): RTS, a frame of 40.
        let (elf, file) = program(&[("_start", &[0xA9, 0x00], None), ("go", &jsr(0x905), None), ("main", &[0x60], Some(40)), ("other", &[0x60], Some(999))], &[]);
        let s = deepest(&elf, &file).unwrap();
        assert_eq!(s.deepest, 40);
        assert_eq!(s.path.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["_start", "go", "main"]);
        // Compiled code that ends with a call that doesn't come back doesn't run on into the next function.
        let (elf, file) = program(&[("main", &jsr(0x903), Some(5)), ("abort", &[0x60], None), ("other", &[0x60], Some(999))], &[]);
        assert_eq!(elf.symbols[1].addr, 0x903);
        assert_eq!(deepest(&elf, &file).unwrap().deepest, 5);
    }

    #[test]
    fn a_subroutine_inside_is_no_recursion() {
        // main: JSR $0904 (its own RTS further on), RTS, RTS.
        let (elf, file) = program(&[("main", &[&jsr(0x904)[..], &[0x60, 0x60]].concat(), Some(7))], &[]);
        let s = deepest(&elf, &file).unwrap();
        assert_eq!((s.deepest, s.recursive), (7, None));
    }

    #[test]
    fn assembly_that_is_given_a_pointer_reaches_what_its_callers_load() {
        // main: LDA #<f, LDX #>f, JSR try. try: JMP ($06) (assembly). f: 50. g (address in the data, but not given to try): 500.
        // main $0900 (8 bytes), try $0908 (3), f $090B, g $090C.
        let main = [&[0xA9, 0x0B, 0xA2, 0x09][..], &jsr(0x908), &[0x60]].concat();
        let (elf, file) = program(&[("main", &main, Some(1)), ("try", &[0x6C, 0x06, 0x00], None), ("f", &[0x60], Some(50)), ("g", &[0x60], Some(500))], &[0x0C, 0x09]);
        let s = deepest(&elf, &file).unwrap();
        assert_eq!((s.deepest, s.guessed), (51, true));
        // In compiled code such a jump is the jump table of a `match`, inside the function.
        let (elf, file) = program(&[("main", &main, Some(1)), ("try", &[0x6C, 0x06, 0x00], Some(0)), ("f", &[0x60], Some(50)), ("g", &[0x60], Some(500))], &[0x0C, 0x09]);
        assert_eq!(deepest(&elf, &file).unwrap().deepest, 1);
    }

    #[test]
    fn the_rom_and_loops_count_nothing() {
        // main: JSR $FFD2 (CHROUT), JMP main (a loop).
        let main = [&jsr(0xFFD2)[..], &jmp(0x900)].concat();
        let (elf, file) = program(&[("main", &main, Some(8))], &[]);
        assert_eq!(deepest(&elf, &file).unwrap().deepest, 8);
    }

    #[test]
    fn without_the_section_nothing_is_said() {
        let (mut elf, file) = program(&[("main", &[0x60], Some(8))], &[]);
        elf.sections.pop();
        assert_eq!(deepest(&elf, &file), None);
        // A frame size for a place where no function begins: the section is of another kind.
        let (elf, mut file) = program(&[("main", &[0x60], Some(8))], &[]);
        let at = elf.sections[2].offset as usize;
        file[at] = 0x01;
        assert_eq!(deepest(&elf, &file), None);
    }
}

