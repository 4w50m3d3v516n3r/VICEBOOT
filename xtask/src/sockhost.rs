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
    {
        let (stop, served) = (stop.clone(), served.clone());
        threads.push(std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                let attempt = || -> Option<String> {
                    let s = TcpStream::connect_timeout(&([127, 0, 0, 1], client_port).into(), Duration::from_secs(1)).ok()?;
                    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
                    (&s).write_all(b"hello server\n").ok()?;
                    let mut line = String::new();
                    BufReader::new(&s).read_line(&mut line).ok()?;
                    (!line.is_empty()).then(|| line.trim_end().to_string())
                };
                if let Some(l) = attempt() {
                    *served.lock().unwrap() = Some(l);
                    return;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }));
    }
    Ok(SockHost { stop, threads, served })
}

impl SockHost {
    pub fn finish(self) -> Option<String> {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads {
            let _ = t.join();
        }
        self.served.lock().unwrap().clone()
    }
}
