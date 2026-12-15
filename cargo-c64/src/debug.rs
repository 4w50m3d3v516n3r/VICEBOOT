//! `cargo c64 debug --target`: stop a program, look around, go on. It reads commands from
//! the keyboard and talks to VICE's binary monitor.

use std::io::{BufRead, IsTerminal, Write};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::R;
use crate::dis;
use crate::monitor::{Bank, Monitor, When};
use crate::names::Names;

/// What `c64::breakpoint()` is called in the program (`c64-sys/asm/breakpoint.s`).
pub const BREAKPOINT: &str = "c64_breakpoint";

const HELP: &str = "\
  c               go on, until the next stop (the Return key stops at once)
  s [n]           one instruction, or n of them
  n               one instruction; a called function counts as one
  f               go on until this function returns
  b <where>       stop there: a function's name or an address ($C000)
  w <where>       stop when the program writes to this variable or address
  b               show the stops
  d <number>      delete a stop; d all: every one
  r               the processor's registers
  l [where]       show instructions
  m <where> [n]   show n bytes of the memory, or a variable
  set <where> <byte>...    write bytes
  screen          the text on the C64's screen
  q               leave; the program goes on
A place can have something added: play+12, buffer+$20";

/// Lines from the keyboard, read beside everything else.
fn keyboard() -> Receiver<String> {
    let (send, lines) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// `12`, `$0C` or `0x0C`.
fn number(t: &str) -> Option<u16> {
    match t.strip_prefix('$').or_else(|| t.strip_prefix("0x")) {
        Some(h) => u16::from_str_radix(h, 16).ok(),
        None => t.parse().ok(),
    }
}

/// Address and, for a name without something added, the size of what is there.
fn place(names: &Names, t: &str) -> R<(u16, Option<u16>)> {
    let (base, plus) = t.rsplit_once('+').map_or((t, None), |(b, p)| (b, Some(p)));
    let (addr, size) = match number(base) {
        Some(a) => (a, None),
        None if base.starts_with(|c: char| c == '$' || c.is_ascii_digit()) => return Err(format!("\"{base}\" is no address; they go from $0000 to $FFFF")),
        None => names.find(base).map(|n| (n.addr, Some(n.size)))?,
    };
    let Some(plus) = plus else { return Ok((addr, size)) };
    let plus = number(plus).ok_or_else(|| format!("\"{plus}\" is no number"))?;
    Ok((addr.checked_add(plus).ok_or("that is behind the end of the memory")?, None))
}

struct Session<'a> {
    m: &'a mut Monitor,
    names: &'a Names,
    lines: Receiver<String>,
    /// Somebody sits there. Otherwise the commands come from a file or a script.
    person: bool,
    /// Number, what it is.
    stops: Vec<(u32, String)>,
}

/// The C64 runs; the first stop is waited for. `stops`: those set already.
pub fn session(m: &mut Monitor, names: &Names, stops: Vec<(u32, String)>) -> R<()> {
    let person = std::io::stdin().is_terminal();
    let mut s = Session { m, names, lines: keyboard(), person, stops };
    println!("The Return key stops the program, h shows what you can do.");
    s.wait()?;
    let mut last = String::new();
    loop {
        if person {
            print!("> ");
            let _ = std::io::stdout().flush();
        }
        let Ok(line) = s.lines.recv() else { break };
        if !person {
            println!("> {line}");
        }
        // Return alone: the same once more, for single steps.
        let line = if line.trim().is_empty() { last.clone() } else { line.trim().to_string() };
        if matches!(line.as_str(), "q" | "quit" | "exit") {
            break;
        }
        match s.command(&line) {
            Ok(()) => {}
            // Without a connection there is nothing left to do.
            Err(e) if s.m.is_lost() => return Err(e),
            Err(e) => println!("{e}"),
        }
        last = if matches!(line.split_whitespace().next(), Some("s" | "n")) { line } else { String::new() };
    }
    s.m.clear_stops()?;
    s.m.resume()?;
    println!("The program goes on without stops.");
    Ok(())
}

impl Session<'_> {
    fn command(&mut self, line: &str) -> R<()> {
        let mut words = line.split_whitespace();
        let Some(command) = words.next() else { return Ok(()) };
        let rest: Vec<&str> = words.collect();
        match (command, &rest[..]) {
            ("h" | "help" | "?", _) => println!("{HELP}"),
            ("c", []) => {
                self.m.resume()?;
                self.wait()?;
            }
            ("s", []) => self.step(1)?,
            ("s", [n]) => self.step(number(n).filter(|n| *n > 0).ok_or("s needs a number, or nothing")?)?,
            ("n", []) => {
                self.m.step(1, true)?;
                self.wait()?;
            }
            ("f", []) => {
                self.m.run_to_return()?;
                self.wait()?;
            }
            ("b", []) if self.stops.is_empty() => println!("There are no stops."),
            ("b", []) => self.stops.iter().for_each(|(n, what)| println!("  {n}: {what}")),
            ("b", [at]) => self.stop(at, When::Executed)?,
            ("w", [at]) => self.stop(at, When::Written)?,
            ("d", ["all"]) => {
                self.m.clear_stops()?;
                self.stops.clear();
            }
            ("d", [n]) => {
                let i = self.stops.iter().position(|(k, _)| k.to_string() == *n).ok_or_else(|| format!("there is no stop {n}; b shows them"))?;
                self.m.clear_stop(self.stops[i].0)?;
                self.stops.remove(i);
            }
            ("r", []) => println!("{}", self.registers()?),
            ("l", []) => {
                let pc = self.m.register("PC")?;
                self.list(pc, 10)?;
            }
            ("l", [at]) => {
                let (a, _) = place(self.names, at)?;
                self.list(a, 10)?;
            }
            ("m", [at]) => {
                let (a, size) = place(self.names, at)?;
                self.memory(a, size.unwrap_or(16), size)?;
            }
            ("m", [at, n]) => {
                let n = number(n).filter(|n| *n > 0).ok_or("m needs a number of bytes after the place")?;
                self.memory(place(self.names, at)?.0, n, None)?;
            }
            ("set", [at, bytes @ ..]) if !bytes.is_empty() => {
                let (a, _) = place(self.names, at)?;
                let data = bytes.iter().map(|b| number(b).and_then(|n| u8::try_from(n).ok()).ok_or_else(|| format!("\"{b}\" is no byte: 0 to 255, or $00 to $FF"))).collect::<R<Vec<u8>>>()?;
                self.m.write(Bank::Cpu, a, &data)?;
            }
            ("screen", []) => self.screen()?,
            ("c" | "s" | "n" | "f" | "b" | "w" | "d" | "r" | "l" | "m" | "set" | "screen", _) => {
                let how = HELP.lines().find(|l| l.split_whitespace().next() == Some(command)).unwrap_or_default();
                return Err(format!("It goes like this:\n{how}"));
            }
            _ => return Err(format!("\"{command}\" is no command; h shows them")),
        }
        Ok(())
    }

    fn step(&mut self, n: u16) -> R<()> {
        self.m.step(n, false)?;
        self.wait()
    }

    fn stop(&mut self, at: &str, when: When) -> R<()> {
        let (a, size) = place(self.names, at)?;
        // A variable of several bytes: each of them. A function: its beginning.
        let last = match when {
            When::Written => a.saturating_add(size.unwrap_or(1).max(1) - 1),
            When::Executed => a,
        };
        let n = self.m.stop_at(a, last, when)?;
        let what = format!("{at} (${a:04X}){}", if when == When::Written { " when it is written to" } else { "" });
        println!("Stop {n}: {what}");
        self.stops.push((n, what));
        Ok(())
    }

    /// Waits until the C64 stops, or somebody presses Return, and shows where it is.
    fn wait(&mut self) -> R<()> {
        let mut hit = loop {
            if let Some(s) = self.m.stopped(Duration::from_millis(100))? {
                break s;
            }
            if self.person {
                match self.lines.try_recv() {
                    Ok(_) | Err(TryRecvError::Disconnected) => {
                        self.m.halt()?;
                        break None;
                    }
                    Err(TryRecvError::Empty) => {}
                }
            }
        };
        // `c64::breakpoint()` itself is of no interest, but who called it.
        let pc = self.m.register("PC")?;
        if self.names.at(pc).as_deref() == Some(BREAKPOINT) {
            self.m.run_to_return()?;
            let until = std::time::Instant::now() + Duration::from_secs(5);
            while self.m.stopped(Duration::from_millis(100))?.is_none() && std::time::Instant::now() < until {}
            println!("c64::breakpoint() was called");
            hit = None;
        }
        if let Some((_, what)) = hit.and_then(|n| self.stops.iter().find(|(k, _)| *k == n)) {
            println!("Stop: {what}");
        }
        let pc = self.m.register("PC")?;
        println!("{}", self.registers()?);
        self.list(pc, 1)
    }

    fn registers(&mut self) -> R<String> {
        let mut r = |n: &str| self.m.register(n);
        let (pc, a, x, y, sp, fl) = (r("PC")?, r("A")?, r("X")?, r("Y")?, r("SP")?, r("FL")?);
        let line = r("LIN").ok().map_or(String::new(), |l| format!("  raster line {l}"));
        let flags: String = "NV-BDIZC".chars().enumerate().map(|(i, c)| if fl & (0x80 >> i) != 0 { c } else { '.' }).collect();
        Ok(format!("PC ${pc:04X}  A ${a:02X}  X ${x:02X}  Y ${y:02X}  SP ${sp:02X}  {flags}{line}"))
    }

    fn list(&mut self, from: u16, count: usize) -> R<()> {
        let last = from.saturating_add(3 * count as u16 - 1);
        let mem = self.m.read(Bank::Cpu, from, last)?;
        let mut i = 0;
        for k in 0..count {
            if i >= mem.len() {
                break;
            }
            let addr = from + i as u16;
            let name = self.names.at(addr);
            // The function's name above its first instruction, and where the list begins.
            if let Some(n) = name.filter(|n| k == 0 || !n.contains('+')) {
                println!("{n}:");
            }
            let (text, len, target) = dis::instruction(addr, &mem[i..]);
            let bytes: String = mem[i..(i + len).min(mem.len())].iter().map(|b| format!("{b:02X} ")).collect();
            let to = target.and_then(|t| self.names.at(t)).map_or(String::new(), |n| format!("  ; {n}"));
            println!("{}", format!("  ${addr:04X}  {bytes:<9} {text:<14}{to}").trim_end());
            i += len;
        }
        Ok(())
    }

    /// `size`: of the variable, if it is one.
    fn memory(&mut self, from: u16, count: u16, size: Option<u16>) -> R<()> {
        let mem = self.m.read(Bank::Cpu, from, from.saturating_add(count - 1))?;
        for (i, row) in mem.chunks(16).enumerate() {
            let bytes: String = row.iter().map(|b| format!("{b:02X} ")).collect();
            println!("  ${:04X}  {bytes}", from as usize + 16 * i);
        }
        match (size, &mem[..]) {
            (Some(1), [b]) => println!("  = {b}"),
            (Some(2), [l, h]) => println!("  = {}", u16::from_le_bytes([*l, *h])),
            (Some(4), [a, b, c, d]) => println!("  = {}", u32::from_le_bytes([*a, *b, *c, *d])),
            _ => {}
        }
        Ok(())
    }

    fn screen(&mut self) -> R<()> {
        for row in screen_rows(self.m)? {
            println!("  |{row}|");
        }
        Ok(())
    }
}

/// The 25 lines of text on the C64's screen. It stands still then.
pub fn screen_rows(m: &mut Monitor) -> R<Vec<String>> {
    // Where the VIC takes its text from, and which of the two character sets.
    let d018 = m.read(Bank::Cpu, 0xD018, 0xD018)?[0];
    let dd00 = m.read(Bank::Cpu, 0xDD00, 0xDD00)?[0];
    let at = (3 - (dd00 as u16 & 3)) * 0x4000 + (d018 as u16 >> 4) * 0x400;
    let small = d018 & 2 != 0;
    let mem = m.read(Bank::Ram, at, at + 999)?;
    Ok(mem.chunks(40).map(|row| row.iter().map(|c| letter(*c, small)).collect()).collect())
}

/// A screen code as a character. `small`: the set with small letters.
pub fn letter(code: u8, small: bool) -> char {
    match code & 0x7F {
        0 => '@',
        c @ 1..=26 => (if small { b'a' } else { b'A' } + c - 1) as char,
        0x1B => '[',
        0x1D => ']',
        c @ 0x20..=0x3F => c as char,
        c @ 0x41..=0x5A if small => c as char,
        _ => '.',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::{Elf, Section, Symbol};

    #[test]
    fn numbers_and_places() {
        assert_eq!((number("$D020"), number("0xd020"), number("12"), number("d020"), number("$10000")), (Some(0xD020), Some(0xD020), Some(12), None, None));
        let elf = Elf {
            sections: vec![Section { name: ".bss".into(), addr: 0x2000, size: 9, alloc: true, in_file: false, exec: false, offset: 0 }],
            symbols: vec![Symbol { name: "_ZN4game5score17h0123456789abcdefE".into(), addr: 0x2000, size: 2, section: Some(0) }],
        };
        let n = Names::new(&elf, "game");
        assert_eq!(place(&n, "score"), Ok((0x2000, Some(2))));
        assert_eq!(place(&n, "score+$10"), Ok((0x2010, None)));
        assert_eq!(place(&n, "$FFFF"), Ok((0xFFFF, None)));
        assert!(place(&n, "$FFFF+1").unwrap_err().contains("behind the end"));
        assert!(place(&n, "$10000").unwrap_err().contains("is no address"));
        assert!(place(&n, "lives").unwrap_err().contains("has no \"lives\""));
    }

    #[test]
    fn letters() {
        assert_eq!([letter(1, true), letter(1, false), letter(0x41, true), letter(0x41, false), letter(0xB1, true)], ['a', 'A', 'A', '.', '1']);
    }
}
