//! A minimal client for VICE's binary monitor protocol (API version 2, see
//! `vice/doc` and `vice/src/monitor/monitor_binary.c`): enough to read C64
//! memory and let the emulation continue. Phase 9c tests talk to VICE on
//! VICEBOOT through it (TCP 6502, forwarded by QEMU).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::util::R;

const STX: u8 = 0x02;
const API: u8 = 0x02;
const CMD_MEM_GET: u8 = 0x01;
const CMD_EXIT: u8 = 0xAA;

pub struct Monitor {
    s: TcpStream,
    next_id: u32,
}

impl Monitor {
    pub fn connect(addr: &str, timeout: Duration) -> R<Monitor> {
        let a = addr.parse().map_err(|e| format!("{addr}: {e}"))?;
        let s = TcpStream::connect_timeout(&a, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
        s.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        Ok(Monitor { s, next_id: 1 })
    }

    /// Sends a command; returns the body of the response to it (other
    /// messages VICE sends on its own, e.g. "stopped", are skipped).
    fn command(&mut self, cmd: u8, body: &[u8]) -> R<Vec<u8>> {
        let id = self.next_id;
        self.next_id += 1;
        let mut m = vec![STX, API];
        m.extend_from_slice(&(body.len() as u32).to_le_bytes());
        m.extend_from_slice(&id.to_le_bytes());
        m.push(cmd);
        m.extend_from_slice(body);
        self.s.write_all(&m).map_err(|e| format!("monitor send: {e}"))?;
        loop {
            let mut h = [0u8; 12];
            self.s.read_exact(&mut h).map_err(|e| format!("monitor receive: {e}"))?;
            if h[0] != STX {
                return Err(format!("monitor: bad response start {:#04x}", h[0]));
            }
            let len = u32::from_le_bytes(h[2..6].try_into().unwrap()) as usize;
            let (kind, err) = (h[6], h[7]);
            let rid = u32::from_le_bytes(h[8..12].try_into().unwrap());
            let mut b = vec![0u8; len];
            self.s.read_exact(&mut b).map_err(|e| format!("monitor receive body: {e}"))?;
            if rid == id {
                if err != 0 {
                    return Err(format!("monitor: command {cmd:#04x} failed with error {err:#04x}"));
                }
                if kind != cmd && !(cmd == CMD_EXIT && kind == 0) {
                    // Some commands answer with a different type; mem_get answers 0x01.
                    if cmd == CMD_MEM_GET {
                        return Err(format!("monitor: response type {kind:#04x} to mem_get"));
                    }
                }
                return Ok(b);
            }
        }
    }

    /// Reads `start..=end` as the CPU sees it (main memory space, default bank).
    pub fn read_memory(&mut self, start: u16, end: u16) -> R<Vec<u8>> {
        let mut body = vec![0u8]; // no side effects
        body.extend_from_slice(&start.to_le_bytes());
        body.extend_from_slice(&end.to_le_bytes());
        body.push(0); // main memory
        body.extend_from_slice(&0u16.to_le_bytes()); // bank 0
        let r = self.command(CMD_MEM_GET, &body)?;
        if r.len() < 2 {
            return Err("monitor: short mem_get response".into());
        }
        let n = u16::from_le_bytes([r[0], r[1]]) as usize;
        r.get(2..2 + n).map(|d| d.to_vec()).ok_or_else(|| "monitor: mem_get length mismatch".into())
    }

    /// Leaves the monitor: the emulation continues.
    pub fn exit(&mut self) -> R<()> {
        self.command(CMD_EXIT, &[]).map(|_| ())
    }
}

/// The 25 rows of 40 screen codes at $0400 as text (letters, digits, space,
/// punctuation; other codes as '.').
pub fn screen_text(mem: &[u8]) -> Vec<String> {
    mem.chunks(40)
        .take(25)
        .map(|row| {
            row.iter()
                .map(|&c| match c & 0x7F {
                    1..=26 => (b'A' + (c & 0x7F) - 1) as char,
                    0x20..=0x3F => (c & 0x7F) as char,
                    _ => '.',
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}
