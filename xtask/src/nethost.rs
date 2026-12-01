//! Phase 7: the host side of the network test (`kernel/tests/net.rs`).
//!
//! - A TCP server on 127.0.0.1:47007, which the guest reaches as
//!   10.0.2.2:47007 through user-mode NAT. It answers `VICEBOOT-HELLO` with
//!   `HOST <nonce>`; the guest logs the reply, so the nonce proves the round trip.
//! - A client that connects to the guest's echo server through a port forward
//!   (host port → guest port 7), sends 64 KiB of random bytes and must get the
//!   same bytes back. It retries until the guest listens (the forwarder accepts
//!   connections before that and then drops them).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const GUEST_TO_HOST_PORT: u16 = 47007;
const ECHO_BYTES: usize = 65536;

#[derive(Default, Debug)]
pub struct Results {
    pub hello_from: Option<String>,
    pub echo: Option<String>,
    pub echo_attempts: u32,
    pub last_echo_error: Option<String>,
}

pub struct HostSide {
    /// Host port forwarded to the guest's echo server.
    pub echo_port: u16,
    pub nonce: String,
    results: Arc<Mutex<Results>>,
    threads: Vec<JoinHandle<()>>,
}

fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

fn pseudo_random(n: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

pub fn start(timeout: Duration) -> std::io::Result<HostSide> {
    let deadline = Instant::now() + timeout;
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let nonce = format!("{:016x}", seed ^ 0x5649_4345_424f_4f54);
    let results = Arc::new(Mutex::new(Results::default()));
    let echo_port = free_port()?;
    let mut threads = Vec::new();

    // The server the guest connects out to.
    let listener = TcpListener::bind(("127.0.0.1", GUEST_TO_HOST_PORT))?;
    listener.set_nonblocking(true)?;
    {
        let (results, nonce) = (results.clone(), nonce.clone());
        threads.push(std::thread::spawn(move || {
            while Instant::now() < deadline {
                match listener.accept() {
                    Ok((s, peer)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut line = String::new();
                        let mut r = BufReader::new(&s);
                        if r.read_line(&mut line).is_ok() && line.trim_end() == "VICEBOOT-HELLO" {
                            let _ = (&s).write_all(format!("HOST {nonce}\n").as_bytes());
                            results.lock().unwrap().hello_from = Some(peer.to_string());
                            let _ = s.shutdown(Shutdown::Write);
                            return;
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        }));
    }

    // The client for the guest's echo server.
    {
        let results = results.clone();
        threads.push(std::thread::spawn(move || {
            let data = pseudo_random(ECHO_BYTES, seed);
            while Instant::now() < deadline {
                results.lock().unwrap().echo_attempts += 1;
                let attempt = || -> Result<String, String> {
                    let s = TcpStream::connect_timeout(&([127, 0, 0, 1], echo_port).into(), Duration::from_secs(2)).map_err(|e| format!("connect: {e}"))?;
                    s.set_read_timeout(Some(Duration::from_secs(5))).map_err(|e| e.to_string())?;
                    let t0 = Instant::now();
                    // Write in a second thread so a full window can't deadlock us.
                    let (w, d) = (s.try_clone().map_err(|e| e.to_string())?, data.clone());
                    let writer = std::thread::spawn(move || {
                        let mut w = w;
                        w.write_all(&d)
                    });
                    let mut back = vec![0u8; ECHO_BYTES];
                    let mut got = 0;
                    while got < ECHO_BYTES {
                        match (&s).read(&mut back[got..]) {
                            Ok(0) => return Err(format!("closed after {got} bytes")),
                            Ok(n) => got += n,
                            Err(e) => return Err(format!("read after {got} bytes: {e}")),
                        }
                    }
                    writer.join().map_err(|_| "writer panicked")?.map_err(|e| format!("write: {e}"))?;
                    let dt = t0.elapsed();
                    let _ = s.shutdown(Shutdown::Write);
                    if back != data {
                        let i = back.iter().zip(&data).position(|(a, b)| a != b).unwrap_or(0);
                        return Err(format!("echo differs at byte {i}"));
                    }
                    Ok(format!("{ECHO_BYTES} bytes echoed intact in {} ms", dt.as_millis()))
                };
                match attempt() {
                    Ok(s) => {
                        results.lock().unwrap().echo = Some(s);
                        return;
                    }
                    Err(e) => {
                        results.lock().unwrap().last_echo_error = Some(e);
                        std::thread::sleep(Duration::from_millis(300));
                    }
                }
            }
        }));
    }
    Ok(HostSide { echo_port, nonce, results, threads })
}

impl HostSide {
    /// Waits for the threads (they end by success or at the deadline).
    pub fn finish(self) -> Results {
        for t in self.threads {
            let _ = t.join();
        }
        Arc::try_unwrap(self.results).map(|m| m.into_inner().unwrap()).unwrap_or_default()
    }
}
