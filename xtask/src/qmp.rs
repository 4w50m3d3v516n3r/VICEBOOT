//! Minimal QMP client (QEMU Machine Protocol) over a unix socket:
//! capabilities handshake, `screendump` (PNG), `quit`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::util::R;

pub struct Qmp {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Qmp {
    pub fn connect(sock: &Path, timeout: Duration) -> R<Qmp> {
        let start = Instant::now();
        let stream = loop {
            match UnixStream::connect(sock) {
                Ok(s) => break s,
                Err(e) if start.elapsed() > timeout => return Err(format!("QMP connect {}: {e}", sock.display())),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        let writer = stream.try_clone().map_err(|e| e.to_string())?;
        let mut q = Qmp { reader: BufReader::new(stream), writer };
        let greeting = q.read()?;
        if greeting.get("QMP").is_none() {
            return Err(format!("unexpected QMP greeting: {greeting}"));
        }
        q.execute("qmp_capabilities", json!({}))?;
        Ok(q)
    }

    fn read(&mut self) -> R<Value> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).map_err(|e| format!("QMP read: {e}"))?;
        if n == 0 {
            return Err("QMP connection closed".into());
        }
        serde_json::from_str(&line).map_err(|e| format!("QMP: bad JSON {line:?}: {e}"))
    }

    /// Send a command, return its `return` value. Asynchronous events are skipped.
    pub fn execute(&mut self, cmd: &str, args: Value) -> R<Value> {
        let msg = json!({ "execute": cmd, "arguments": args });
        writeln!(self.writer, "{msg}").map_err(|e| format!("QMP write: {e}"))?;
        loop {
            let v = self.read()?;
            if let Some(r) = v.get("return") {
                return Ok(r.clone());
            }
            if let Some(e) = v.get("error") {
                return Err(format!("QMP {cmd} failed: {e}"));
            }
            // {"event": ...}: ignore
        }
    }

    pub fn screendump_png(&mut self, file: &Path) -> R<()> {
        let _ = std::fs::remove_file(file);
        self.execute("screendump", json!({ "filename": file.to_string_lossy(), "format": "png" }))?;
        if !file.exists() {
            return Err(format!("screendump reported success but {} is missing", file.display()));
        }
        Ok(())
    }

    /// Ask QEMU to quit and wait for its acknowledgement (closing the socket
    /// before QEMU has read the command can drop it).
    pub fn quit(&mut self) -> R<()> {
        self.execute("quit", json!({})).map(|_| ())
    }

    /// A human monitor command (HMP) through QMP, run with `cpu` as the
    /// monitor's current CPU; returns its text output.
    pub fn hmp(&mut self, cpu: usize, line: &str) -> R<String> {
        let v = self.execute("human-monitor-command", json!({ "command-line": line, "cpu-index": cpu }))?;
        Ok(v.as_str().unwrap_or_default().to_string())
    }

    /// Where every CPU is: the guest is stopped, then per CPU RIP, RSP, RBP,
    /// RFLAGS.IF and the return addresses along the frame-pointer chain (the
    /// kernel is built with frame pointers; an interrupt handler's frame
    /// leads on to the code it interrupted). For a guest that hangs: resolve
    /// the addresses with `addr2line -f -C -e <test executable>`.
    pub fn cpu_report(&mut self) -> String {
        let _ = self.execute("stop", json!({}));
        let cpus = self.execute("query-cpus-fast", json!({})).ok().and_then(|v| v.as_array().map(|a| a.len())).unwrap_or(1);
        let mut out = String::new();
        for cpu in 0..cpus {
            let regs = match self.hmp(cpu, "info registers") {
                Ok(r) => r,
                Err(e) => {
                    out += &format!("cpu {cpu}: {e}\n");
                    continue;
                }
            };
            let (Some(rip), Some(rsp), Some(mut rbp), Some(rfl)) = (reg(&regs, "RIP"), reg(&regs, "RSP"), reg(&regs, "RBP"), reg(&regs, "RFL")) else {
                // Not in 64-bit mode: still in the firmware (real mode or 32 bits), or an AP waiting for its start.
                out += &format!("cpu {cpu}: {}\n", short_mode(&regs));
                continue;
            };
            let mut frames = Vec::new();
            for _ in 0..24 {
                if rbp == 0 || rbp % 8 != 0 {
                    break;
                }
                let Some((next, ret)) = self.hmp(cpu, &format!("x/2gx {rbp:#x}")).ok().and_then(|t| two_words(&t)) else { break };
                if ret == 0 {
                    break;
                }
                frames.push(ret);
                if next <= rbp {
                    break;
                }
                rbp = next;
            }
            let frames: Vec<String> = frames.iter().map(|a| format!("{a:#x}")).collect();
            out += &format!("cpu {cpu}: rip {rip:#x} rsp {rsp:#x} interrupts {} return addresses [{}]\n", if rfl & 0x200 != 0 { "on" } else { "off" }, frames.join(" "));
        }
        out
    }
}

/// `NAME=<hex>` from HMP `info registers`.
fn reg(text: &str, name: &str) -> Option<u64> {
    let key = format!("{name}=");
    let at = text.match_indices(&key).find(|(i, _)| *i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric())?.0;
    let hex: String = text[at + key.len()..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    u64::from_str_radix(&hex, 16).ok()
}

/// A CPU outside 64-bit mode: EIP, ESP, CS (selector and base), CR0, halted. "registers not readable" if not even
/// those are there.
fn short_mode(text: &str) -> String {
    let (Some(eip), Some(esp)) = (reg(text, "EIP"), reg(text, "ESP")) else { return "registers not readable".into() };
    let cs = text.lines().find_map(|l| l.strip_prefix("CS =")).map(|r| r.split_whitespace().take(2).collect::<Vec<_>>().join(" base ")).unwrap_or_else(|| "?".into());
    let cr0 = reg(text, "CR0").map_or("?".into(), |c| format!("{c:#x}{}", if c & 1 == 0 { " (real mode)" } else { "" }));
    let halted = if reg(text, "HLT") == Some(1) { ", halted" } else { "" };
    format!("not in 64-bit mode: eip {eip:#x} esp {esp:#x} cs {cs} cr0 {cr0}{halted}")
}

/// The two 64-bit words of HMP `x/2gx`: `ffff8000001fe8a0: 0x... 0x...`.
fn two_words(text: &str) -> Option<(u64, u64)> {
    let (_, rest) = text.lines().next()?.split_once(": ")?;
    let mut w = rest.split_whitespace().map(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16));
    Some((w.next()?.ok()?, w.next()?.ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_and_memory_words_from_hmp_text() {
        let regs = "RAX=0000000000000001 RBX=0000000000000002 RCX=0000000000000003 RDX=0000000000000004\n\
                    RSI=0000000000000005 RDI=0000000000000006 RBP=ffff8000001fe8a0 RSP=ffff8000001fe880\n\
                    RIP=ffffffff80012345 RFL=00000246 [---Z-P-] CPL=0 II=0 A20=1 SMM=0 HLT=0\n";
        assert_eq!(reg(regs, "RIP"), Some(0xffffffff80012345));
        assert_eq!(reg(regs, "RBP"), Some(0xffff8000001fe8a0));
        assert_eq!(reg(regs, "RSP"), Some(0xffff8000001fe880));
        assert_eq!(reg(regs, "RFL"), Some(0x246));
        assert_eq!(reg(regs, "R8"), None);
        assert_eq!(two_words("ffff8000001fe8a0: 0xffff8000001fe8f0 0xffffffff80023456\r\n"), Some((0xffff8000001fe8f0, 0xffffffff80023456)));
        assert_eq!(two_words("garbage"), None);
    }

    #[test]
    fn a_cpu_outside_64_bit_mode() {
        // QEMU's `info registers` of an AP before its start (real mode, halted), shortened.
        let regs = "EAX=00000000 EBX=00000000 ECX=00000000 EDX=00050656\n\
                    ESI=00000000 EDI=00000000 EBP=00000000 ESP=00000000\n\
                    EIP=0000fff0 EFL=00000002 [-------] CPL=0 II=0 A20=1 SMM=0 HLT=1\n\
                    ES =0000 00000000 0000ffff 00009300\n\
                    CS =f000 ffff0000 0000ffff 00009b00\n\
                    CR0=60000010 CR2=00000000 CR3=00000000 CR4=00000000\n";
        assert_eq!(short_mode(regs), "not in 64-bit mode: eip 0xfff0 esp 0x0 cs f000 base ffff0000 cr0 0x60000010 (real mode), halted");
        assert_eq!(short_mode("nothing"), "registers not readable");
    }
}
