//! WiC64 end to end (docs/vice-features.md §2): a C64 program that drives the
//! emulated WiC64 on the user port with the WiC64 "revised" protocol, as WiC64
//! software does, and the host side it talks to (HTTP, HTTPS, TCP echo).
//!
//! Protocol (as VICE 3.10's userport_wic64.c implements it):
//! - send: CIA2 port B output, PA2 high; `'R'`, command, length (lo, hi),
//!   payload; each byte written to $DD01 (PC2 pulse), then wait for FLAG2
//!   (bit 4 of $DD0D);
//! - receive: port B input, PA2 low; wait for FLAG2, one dummy read of $DD01,
//!   then status, length (lo, hi) and data, each after FLAG2.
//!
//! The program exits VICE through the debug cartridge ($D7FF): 42 when every
//! step passed, otherwise `10 * step + kind` (kind 1: status not 0, 2: reply
//! too short, 3: reply differs, 4: no TCP data after 200 polls).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::asm6502::Asm;
use crate::util::{R, cache, mkdirs, run};

/// Host ports (the guest reaches the host as 10.0.2.2 through QEMU's NAT).
pub const HTTP_PORT: u16 = 47031;
pub const HTTPS_PORT: u16 = 47032;
pub const TCP_ECHO_PORT: u16 = 47033;
pub const HOST: &str = "10.0.2.2";
/// What the guest's address is on QEMU's NAT (DHCP).
pub const GUEST_IP: &str = "10.0.2.15";
pub const HTTP_BODY: &str = "HELLO WIC64 HTTP";
pub const HTTPS_BODY: &str = "HELLO WIC64 HTTPS";
pub const TCP_TEXT: &str = "PING WIC64 TCP";
pub const PASS: u8 = 42;

/// The steps, for reports: (step number, what it checks).
pub const STEPS: &[(u8, &str)] = &[
    (1, "get version string (0x00)"),
    (2, "get IP address (0x06) = 10.0.2.15 (offline: 0.0.0.0)"),
    (3, "HTTP GET (0x01) http://10.0.2.2:47031/hello"),
    (4, "HTTPS GET (0x01) https://10.0.2.2:47032/hello"),
    (5, "TCP open (0x21) 10.0.2.2:47033"),
    (6, "TCP write (0x23)"),
    (7, "TCP read (0x22): the echo"),
    (8, "TCP close (0x2e)"),
    (9, "get local time (0x15)"),
    (10, "HTTP GET (0x01) of the same URL again: same TCP connection (review M4)"),
];

/// Explains an exit status of the test program.
pub fn explain(status: i64) -> String {
    if status == PASS as i64 {
        return "all steps passed".into();
    }
    let (step, kind) = (status / 10, status % 10);
    let what = STEPS.iter().find(|s| s.0 as i64 == step).map_or("?", |s| s.1);
    let why = match kind {
        1 => "status not 0",
        2 => "reply too short",
        3 => "reply differs",
        4 => "no data after 200 polls",
        _ => "?",
    };
    format!("step {step} ({what}): {why}")
}

const ORG: u16 = 0x080D;
const BUF: u16 = 0xC000;
// Zero page: pointer, count, status, length, compare count, retries.
const PTR: u8 = 0xFB;
const CNT: u8 = 0xFD;
const STATUS: u8 = 0x02;
const LEN: u8 = 0x03;
const NCMP: u8 = 0x05;
const TRIES: u8 = 0x06;

fn request(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = vec![b'R', cmd, payload.len() as u8, (payload.len() >> 8) as u8];
    v.extend_from_slice(payload);
    v
}

/// The test program as a PRG (BASIC stub + code).
pub fn program() -> Vec<u8> {
    build(false)
}

/// The test program for a machine without a network (`wic64-offline.prg`).
pub fn offline_program() -> Vec<u8> {
    build(true)
}

fn build(offline: bool) -> Vec<u8> {
    let http = format!("http://{HOST}:{HTTP_PORT}/hello");
    let https = format!("https://{HOST}:{HTTPS_PORT}/hello");
    let tcp = format!("{HOST}:{TCP_ECHO_PORT}");
    // Offline (review V1, `nonet`): only version and IP, and the IP must be 0.0.0.0.
    let mut ip = if offline { b"0.0.0.0".to_vec() } else { GUEST_IP.as_bytes().to_vec() };
    ip.push(0);
    // (step, request, expected reply prefix or None for "not empty", allow empty)
    let mut data: Vec<(String, Vec<u8>)> = Vec::new();
    let mut a = Asm::new(ORG);

    a.sei();
    a.lda_imm(0x7F).sta_abs(0xDD0D); // no CIA2 interrupts (FLAG2 would be an NMI)
    a.lda_abs(0xDD02).ora_imm(0x04).sta_abs(0xDD02); // PA2 is an output
    a.lda_abs(0xDD0D); // clear pending flags

    // A request/reply exchange; status must be 0.
    let exchange = |a: &mut Asm, data: &mut Vec<(String, Vec<u8>)>, step: u8, req: Vec<u8>| {
        let l = format!("req{step}_{}", data.len());
        a.ptr(PTR, &l).lda_imm(req.len() as u8).sta_zp(CNT).lda_imm((req.len() >> 8) as u8).sta_zp(CNT + 1);
        a.jsr("send").jsr("recv");
        let ok = format!("st_ok{step}_{}", data.len());
        a.lda_zp(STATUS).beq(&ok).lda_imm(step * 10 + 1).jmp("fail").label(&ok);
        data.push((l, req));
    };
    // The reply must start with `want`.
    let expect = |a: &mut Asm, data: &mut Vec<(String, Vec<u8>)>, step: u8, want: &[u8]| {
        let (len_ok, short) = (format!("len_ok{step}"), format!("short{step}"));
        a.lda_zp(LEN + 1).bne(&len_ok).lda_zp(LEN).cmp_imm(want.len() as u8).bcs(&len_ok);
        a.label(&short).lda_imm(step * 10 + 2).jmp("fail");
        a.label(&len_ok);
        let l = format!("exp{step}");
        a.ptr(PTR, &l).lda_imm(want.len() as u8).sta_zp(NCMP).jsr("check");
        let same = format!("same{step}");
        a.beq(&same).lda_imm(step * 10 + 3).jmp("fail").label(&same);
        data.push((l, want.to_vec()));
    };
    let nonempty = |a: &mut Asm, step: u8| {
        let ok = format!("nonempty{step}");
        a.lda_zp(LEN).ora_zp(LEN + 1).bne(&ok).lda_imm(step * 10 + 2).jmp("fail").label(&ok);
    };

    exchange(&mut a, &mut data, 1, request(0x00, &[]));
    nonempty(&mut a, 1);
    exchange(&mut a, &mut data, 2, request(0x06, &[]));
    expect(&mut a, &mut data, 2, &ip);
    // Online only: HTTP, HTTPS, TCP and time need the host side.
    if !offline {
        exchange(&mut a, &mut data, 3, request(0x01, http.as_bytes()));
        expect(&mut a, &mut data, 3, HTTP_BODY.as_bytes());
        // Review M4: the same URL again; the host side checks it came over the
        // same connection (`same_connection`).
        exchange(&mut a, &mut data, 10, request(0x01, http.as_bytes()));
        expect(&mut a, &mut data, 10, HTTP_BODY.as_bytes());
        exchange(&mut a, &mut data, 4, request(0x01, https.as_bytes()));
        expect(&mut a, &mut data, 4, HTTPS_BODY.as_bytes());
        exchange(&mut a, &mut data, 5, request(0x21, tcp.as_bytes()));
        exchange(&mut a, &mut data, 6, request(0x23, TCP_TEXT.as_bytes()));
        // Step 7: poll TCP read until the echo is there.
        a.lda_imm(200).sta_zp(TRIES);
        a.label("poll7");
        exchange(&mut a, &mut data, 7, request(0x22, &[]));
        a.lda_zp(LEN).ora_zp(LEN + 1).bne("got7");
        a.dec_zp(TRIES).bne("poll7");
        a.lda_imm(74).jmp("fail");
        a.label("got7");
        expect(&mut a, &mut data, 7, TCP_TEXT.as_bytes());
        exchange(&mut a, &mut data, 8, request(0x2E, &[]));
        exchange(&mut a, &mut data, 9, request(0x15, &[]));
        nonempty(&mut a, 9);
    }
    a.lda_imm(PASS).jmp("fail");

    // fail: A = exit status.
    a.label("fail").sta_abs(0xD7FF).label("hang").jmp("hang");

    // send: (PTR) count CNT bytes to the WiC64.
    a.label("send");
    a.lda_imm(0xFF).sta_abs(0xDD03); // port B output
    a.lda_abs(0xDD00).ora_imm(0x04).sta_abs(0xDD00); // PA2 high: the C64 sends
    a.label("s_loop").lda_zp(CNT).ora_zp(CNT + 1).beq("s_done");
    a.ldy_imm(0).lda_ind_y(PTR).sta_abs(0xDD01).jsr("waitflag");
    a.jsr("incptr").jsr("deccnt").jmp("s_loop");
    a.label("s_done").rts();

    // recv: status to STATUS, length to LEN, data to BUF.
    a.label("recv");
    a.lda_imm(0x00).sta_abs(0xDD03); // port B input
    a.lda_abs(0xDD00).and_imm(0xFB).sta_abs(0xDD00); // PA2 low: the WiC64 sends
    a.jsr("waitflag").lda_abs(0xDD01); // dummy byte
    a.jsr("waitflag").lda_abs(0xDD01).sta_zp(STATUS);
    a.jsr("waitflag").lda_abs(0xDD01).sta_zp(LEN);
    a.jsr("waitflag").lda_abs(0xDD01).sta_zp(LEN + 1);
    a.lda_zp(LEN).sta_zp(CNT).lda_zp(LEN + 1).sta_zp(CNT + 1);
    a.lda_imm(BUF as u8).sta_zp(PTR).lda_imm((BUF >> 8) as u8).sta_zp(PTR + 1);
    a.label("r_loop").lda_zp(CNT).ora_zp(CNT + 1).beq("r_done");
    a.jsr("waitflag").lda_abs(0xDD01).ldy_imm(0).sta_ind_y(PTR);
    a.jsr("incptr").jsr("deccnt").jmp("r_loop");
    a.label("r_done").rts();

    // waitflag: until FLAG2 (ICR bit 4); reading the ICR clears it.
    a.label("waitflag").lda_abs(0xDD0D).and_imm(0x10).beq("waitflag").rts();
    // incptr / deccnt: 16-bit helpers.
    a.label("incptr").inc_zp(PTR).bne("ip_done").inc_zp(PTR + 1).label("ip_done").rts();
    a.label("deccnt").lda_zp(CNT).bne("dc_lo").dec_zp(CNT + 1).label("dc_lo").dec_zp(CNT).rts();
    // check: NCMP bytes at (PTR) against BUF; Z set when equal.
    a.label("check").ldy_imm(0);
    a.label("c_loop").cpy_zp(NCMP).beq("c_ok");
    a.lda_ind_y(PTR).cmp_abs_y(BUF).bne("c_bad").iny().jmp("c_loop");
    a.label("c_ok").lda_imm(0).rts();
    a.label("c_bad").lda_imm(1).rts();

    for (label, bytes) in data {
        a.label(&label).bytes(&bytes);
    }
    let code = a.fix();
    assert!(ORG as usize + code.len() < BUF as usize, "test program too long");
    crate::c64media::prg_with_basic_stub(&code)
}

/// The host side: HTTP and TCP echo in threads, HTTPS through `openssl s_server`.
pub struct Wic64Host {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    https: Child,
    pub log: Arc<std::sync::Mutex<Vec<String>>>,
}

/// HTTP/1.1 with keep-alive, one thread per connection. Each request is
/// logged as `http: <request line> (connection N)`, so a test can see
/// whether a client reused a connection (review M4).
fn http_server(l: TcpListener, stop: Arc<AtomicBool>, log: Arc<std::sync::Mutex<Vec<String>>>) {
    l.set_nonblocking(true).ok();
    let mut conns = 0u32;
    while !stop.load(Ordering::SeqCst) {
        match l.accept() {
            Ok((s, _)) => {
                conns += 1;
                let (n, stop, log) = (conns, stop.clone(), log.clone());
                std::thread::spawn(move || http_connection(s, n, stop, log));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn http_connection(mut s: TcpStream, conn: u32, stop: Arc<AtomicBool>, log: Arc<std::sync::Mutex<Vec<String>>>) {
    s.set_nonblocking(false).ok();
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut buf = Vec::new();
    let mut b = [0u8; 1024];
    while !stop.load(Ordering::SeqCst) {
        let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
            match s.read(&mut b) {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&b[..n]),
            }
            continue;
        };
        let head: Vec<u8> = buf.drain(..end + 4).collect();
        let line = String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string();
        log.lock().unwrap().push(format!("http: {line} (connection {conn})"));
        let body = if line.starts_with("GET /hello ") { HTTP_BODY } else { "" };
        if write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/plain\r\n\r\n{body}", body.len()).is_err() {
            return;
        }
    }
}

/// Review M4: the GETs of /hello in the host log came over one connection.
/// Ok(count), or what was seen.
pub fn same_connection(log: &str) -> Result<usize, String> {
    let conns: Vec<&str> = log.split("; ").filter(|e| e.starts_with("http: GET /hello ")).filter_map(|e| e.rsplit_once("(connection ").map(|(_, n)| n.trim_end_matches(')'))).collect();
    match conns.as_slice() {
        [] | [_] => Err(format!("{} GET /hello in the host log", conns.len())),
        [first, rest @ ..] if rest.iter().all(|c| c == first) => Ok(conns.len()),
        _ => Err(format!("GET /hello over connections {conns:?}: not reused")),
    }
}

fn echo_server(l: TcpListener, stop: Arc<AtomicBool>, log: Arc<std::sync::Mutex<Vec<String>>>) {
    l.set_nonblocking(true).ok();
    while !stop.load(Ordering::SeqCst) {
        match l.accept() {
            Ok((mut s, _)) => {
                s.set_nonblocking(false).ok();
                s.set_read_timeout(Some(Duration::from_millis(500))).ok();
                let mut b = [0u8; 256];
                let mut total = 0;
                while !stop.load(Ordering::SeqCst) {
                    match s.read(&mut b) {
                        Ok(0) => break,
                        Ok(n) => {
                            total += n;
                            let _ = s.write_all(&b[..n]);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(_) => break,
                    }
                }
                log.lock().unwrap().push(format!("tcp echo: {total} bytes"));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// A self-signed certificate and the file the HTTPS server serves. VICE turns
/// off only the peer check (CURLOPT_SSL_VERIFYPEER 0), so curl still checks
/// the name: the certificate is for the IP address the C64 program uses.
fn https_dir() -> R<PathBuf> {
    let dir = cache().join("wic64-https-ip");
    mkdirs(&dir)?;
    if !dir.join("cert.pem").exists() {
        run(Command::new("openssl")
            .current_dir(&dir)
            .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "key.pem", "-out", "cert.pem", "-days", "3650", "-subj", "/CN=viceboot-wic64-test"])
            .arg("-addext")
            .arg(format!("subjectAltName=IP:{HOST}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null()))?;
    }
    std::fs::write(dir.join("hello"), HTTPS_BODY).map_err(|e| e.to_string())?;
    Ok(dir)
}

impl Wic64Host {
    pub fn start() -> R<Wic64Host> {
        let stop = Arc::new(AtomicBool::new(false));
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let http = TcpListener::bind(("127.0.0.1", HTTP_PORT)).map_err(|e| format!("bind {HTTP_PORT}: {e}"))?;
        let echo = TcpListener::bind(("127.0.0.1", TCP_ECHO_PORT)).map_err(|e| format!("bind {TCP_ECHO_PORT}: {e}"))?;
        let mut threads = Vec::new();
        {
            let (stop, log) = (stop.clone(), log.clone());
            threads.push(std::thread::spawn(move || http_server(http, stop, log)));
        }
        {
            let (stop, log) = (stop.clone(), log.clone());
            threads.push(std::thread::spawn(move || echo_server(echo, stop, log)));
        }
        let dir = https_dir()?;
        // -WWW: serves files of the current directory for "GET /name".
        let https = Command::new("openssl")
            .current_dir(&dir)
            .args(["s_server", "-quiet", "-WWW", "-accept"])
            .arg(format!("127.0.0.1:{HTTPS_PORT}"))
            .args(["-cert", "cert.pem", "-key", "key.pem"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("openssl s_server: {e}"))?;
        // Ready when it accepts.
        for _ in 0..50 {
            if TcpStream::connect(("127.0.0.1", HTTPS_PORT)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(Wic64Host { stop, threads, https, log })
    }

    pub fn finish(mut self) -> String {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        let _ = self.https.kill();
        let _ = self.https.wait();
        self.log.lock().unwrap().join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_builds_and_fits() {
        let p = program();
        assert_eq!(&p[..2], &[0x01, 0x08]);
        assert!(p.len() < 0x0800);
        assert!(p.windows(HTTP_BODY.len()).any(|w| w == HTTP_BODY.as_bytes()));
        // Offline: version and IP only, and the IP it expects is 0.0.0.0.
        let o = offline_program();
        assert!(o.len() < p.len());
        assert!(o.windows(8).any(|w| w == b"0.0.0.0\0"));
        assert!(!o.windows(HTTP_BODY.len()).any(|w| w == HTTP_BODY.as_bytes()));
    }

    #[test]
    fn connection_reuse_is_read_from_the_host_log() {
        let one = "http: GET /hello HTTP/1.1 (connection 1); http: GET /hello HTTP/1.1 (connection 1); tcp echo: 14 bytes";
        assert_eq!(same_connection(one), Ok(2));
        let two = "http: GET /hello HTTP/1.1 (connection 1); http: GET /hello HTTP/1.1 (connection 2)";
        assert!(same_connection(two).is_err());
        assert!(same_connection("http: GET /hello HTTP/1.1 (connection 1)").is_err());
    }

    #[test]
    fn exit_codes_are_explained() {
        assert_eq!(explain(42), "all steps passed");
        assert!(explain(43).starts_with("step 4 (HTTPS"));
        assert!(explain(74).contains("no data"));
    }
}
