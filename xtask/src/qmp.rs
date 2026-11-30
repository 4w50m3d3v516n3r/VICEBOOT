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
}
