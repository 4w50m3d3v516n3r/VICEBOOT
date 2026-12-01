//! Host side for `userland/nettests/sockets.c` (Phase 8b): TCP and UDP echo
//! servers on fixed localhost ports, and a client for the program's server
//! part. Used twice with the same program: on Linux for the expected output
//! (client → 127.0.0.1:LISTEN), and for the QEMU run (client → a port forward
//! to the guest's LISTEN port; the guest reaches the echo servers at 10.0.2.2).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const TCP_ECHO: u16 = 47011;
pub const UDP_ECHO: u16 = 47012;
/// The program's listening port inside the guest.
pub const GUEST_LISTEN: u16 = 7070;

pub struct SockHost {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    /// The reply the client got from the program's server ("HELLO SERVER").
    pub served: Arc<Mutex<Option<String>>>,
    attempts: Arc<Mutex<Vec<String>>>,
}

pub fn start(client_port: u16, timeout: Duration) -> std::io::Result<SockHost> {
    let stop = Arc::new(AtomicBool::new(false));
    let served = Arc::new(Mutex::new(None));
    let deadline = Instant::now() + timeout;
    let mut threads = Vec::new();

    let tl = TcpListener::bind(("127.0.0.1", TCP_ECHO))?;
    tl.set_nonblocking(true)?;
    {
        let stop = stop.clone();
        threads.push(std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                match tl.accept() {
                    Ok((s, _)) => {
                        std::thread::spawn(move || {
                            let _ = s.set_nonblocking(false);
                            let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
                            let mut buf = [0u8; 16384];
                            let mut s = s;
                            while let Ok(n) = s.read(&mut buf) {
                                if n == 0 || s.write_all(&buf[..n]).is_err() {
                                    break;
                                }
                            }
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }));
    }
    let us = UdpSocket::bind(("127.0.0.1", UDP_ECHO))?;
    us.set_read_timeout(Some(Duration::from_millis(100)))?;
    {
        let stop = stop.clone();
        threads.push(std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                if let Ok((n, from)) = us.recv_from(&mut buf) {
                    let _ = us.send_to(&buf[..n], from);
                }
            }
        }));
    }
    let attempts = Arc::new(Mutex::new(Vec::new()));
    {
        let (stop, served, log) = (stop.clone(), served.clone(), attempts.clone());
        let t0 = Instant::now();
        threads.push(std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                let attempt = || -> Result<String, String> {
                    let s = TcpStream::connect_timeout(&([127, 0, 0, 1], client_port).into(), Duration::from_secs(1)).map_err(|e| format!("connect: {e}"))?;
                    s.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
                    (&s).write_all(b"hello server\n").map_err(|e| format!("write: {e}"))?;
                    let mut line = String::new();
                    BufReader::new(&s).read_line(&mut line).map_err(|e| format!("read: {e}"))?;
                    if line.is_empty() { Err("closed without a reply".into()) } else { Ok(line.trim_end().to_string()) }
                };
                let r = attempt();
                log.lock().unwrap().push(format!("{:.2}s {r:?}", t0.elapsed().as_secs_f64()));
                if let Ok(l) = r {
                    *served.lock().unwrap() = Some(l);
                    return;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }));
    }
    Ok(SockHost { stop, threads, served, attempts })
}

impl SockHost {
    pub fn finish(self) -> Option<String> {
        self.finish_with_log().0
    }

    /// The reply, and the last few client attempts (for failure reports).
    pub fn finish_with_log(self) -> (Option<String>, String) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads {
            let _ = t.join();
        }
        let log = self.attempts.lock().unwrap();
        let tail = log.iter().rev().take(4).rev().cloned().collect::<Vec<_>>().join(" | ");
        (self.served.lock().unwrap().clone(), tail)
    }
}
