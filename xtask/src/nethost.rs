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
pub const GUEST_TO_HOST_UDP_PORT: u16 = 47008;
const ECHO_BYTES: usize = 65536;

#[derive(Default, Debug)]
pub struct Results {
    pub hello_from: Option<String>,
    pub udp_from: Option<String>,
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

/// Where the echo client runs: in WSL (QEMU's forward is on WSL's localhost),
/// or on Windows (VirtualBox's forward is on Windows' localhost, which WSL2 in
/// NAT mode can't reach; the client is then a PowerShell script).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Local,
    Windows,
}

pub fn start(timeout: Duration) -> std::io::Result<HostSide> {
    start_with(timeout, Client::Local)
}

pub fn start_with(timeout: Duration, client: Client) -> std::io::Result<HostSide> {
    let deadline = Instant::now() + timeout;
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let nonce = format!("{:016x}", seed ^ 0x5649_4345_424f_4f54);
    let results = Arc::new(Mutex::new(Results::default()));
    let echo_port = match client {
        Client::Local => free_port()?,
        // A port that is free on Windows can't be checked from here: pick one at random.
        Client::Windows => 40000 + (seed % 20000) as u16,
    };
    let mut threads = Vec::new();

    if client == Client::Windows {
        let r2 = results.clone();
        let secs = timeout.as_secs().saturating_sub(5).max(10);
        let n2 = nonce.clone();
        threads.push(std::thread::spawn(move || windows_host(echo_port, secs, seed as u8, &n2, r2)));
        return Ok(HostSide { echo_port, nonce, results, threads });
    }

    // UDP: answer the guest's datagram with the nonce.
    let udp = std::net::UdpSocket::bind(("127.0.0.1", GUEST_TO_HOST_UDP_PORT))?;
    udp.set_read_timeout(Some(Duration::from_millis(200)))?;
    {
        let (results, nonce) = (results.clone(), nonce.clone());
        threads.push(std::thread::spawn(move || {
            let mut buf = [0u8; 256];
            while Instant::now() < deadline {
                if let Ok((n, peer)) = udp.recv_from(&mut buf)
                    && buf[..n].starts_with(b"VICEBOOT-UDP")
                {
                    let _ = udp.send_to(format!("HOST-UDP {nonce}
").as_bytes(), peer);
                    results.lock().unwrap().udp_from = Some(peer.to_string());
                    // The guest resends if this reply is lost: answer for a moment more.
                    let until = Instant::now() + Duration::from_secs(2);
                    while Instant::now() < until {
                        if let Ok((n, p)) = udp.recv_from(&mut buf)
                            && buf[..n].starts_with(b"VICEBOOT-UDP")
                        {
                            let _ = udp.send_to(format!("HOST-UDP {nonce}
").as_bytes(), p);
                        }
                    }
                    return;
                }
            }
        }));
    }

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

/// The whole host side on Windows (VirtualBox): PowerShell with
/// System.Net.Sockets. One loop serves the guest's hello on 127.0.0.1:47007
/// (VirtualBox NAT maps 10.0.2.2 to the host's loopback) and tries the echo
/// check (64 KiB, must come back identical) until both are done.
fn windows_host(port: u16, secs: u64, seed: u8, nonce: &str, results: Arc<Mutex<Results>>) {
    let script = format!(
        r#"$ErrorActionPreference='Stop'; $deadline=(Get-Date).AddSeconds({secs}); $n=65536
$data=New-Object byte[] $n; for($i=0;$i -lt $n;$i++){{$data[$i]=[byte](($i*7+{seed}) -band 255)}}
$l=New-Object System.Net.Sockets.TcpListener([Net.IPAddress]::Loopback, {hello}); $l.Start()
$u=New-Object System.Net.Sockets.UdpClient({udp}); $u.Client.ReceiveTimeout=50
$attempts=0; $last=''; $hello=$false; $echo=$false; $udpdone=$false
while(((Get-Date) -lt $deadline) -and -not ($hello -and $echo -and $udpdone)){{
 if(-not $hello -and $l.Pending()){{
   try {{ $h=$l.AcceptTcpClient(); $hs=$h.GetStream(); $hs.ReadTimeout=5000; $r=New-Object IO.StreamReader($hs)
     $line=$r.ReadLine(); if($line -eq 'VICEBOOT-HELLO'){{ $b=[Text.Encoding]::ASCII.GetBytes("HOST {nonce}`n"); $hs.Write($b,0,$b.Length); $hs.Flush(); "HELLO $($h.Client.RemoteEndPoint)"; $hello=$true }}
     $h.Client.Shutdown(1); Start-Sleep -Milliseconds 200; $h.Close() }} catch {{ $last="hello: $($_.Exception.Message)" }} }}
 if($u.Available -gt 0){{ try {{ $ep=New-Object Net.IPEndPoint([Net.IPAddress]::Any,0); $d=$u.Receive([ref]$ep)
   if([Text.Encoding]::ASCII.GetString($d).StartsWith('VICEBOOT-UDP')){{ $b=[Text.Encoding]::ASCII.GetBytes("HOST-UDP {nonce}`n"); [void]$u.Send($b,$b.Length,$ep); "UDP $ep"; $udpdone=$true }} }} catch {{}} }}
 if($echo -and $hello -and -not $udpdone){{ Start-Sleep -Milliseconds 50 }}
 if(-not $echo){{ $attempts++
 try {{ $c=New-Object System.Net.Sockets.TcpClient; $c.Connect('127.0.0.1',{port}); $s=$c.GetStream(); $s.ReadTimeout=5000
   $sw=[Diagnostics.Stopwatch]::StartNew(); $w=$s.BeginWrite($data,0,$n,$null,$null)
   $back=New-Object byte[] $n; $got=0
   while($got -lt $n){{ $k=$s.Read($back,$got,$n-$got); if($k -le 0){{throw "closed after $got bytes"}}; $got+=$k }}
   $s.EndWrite($w); $ms=$sw.ElapsedMilliseconds; $c.Client.Shutdown(1)
   for($i=0;$i -lt $n;$i++){{ if($back[$i] -ne $data[$i]){{ throw "echo differs at byte $i" }} }}
   $c.Close(); "ECHO $attempts $ms"; $echo=$true
 }} catch {{ $last=$_.Exception.Message; Start-Sleep -Milliseconds 300 }} }} }}
$l.Stop(); $u.Close(); if($echo){{ "DONE" }} else {{ "ERR $attempts $last" }}"#,
        hello = GUEST_TO_HOST_PORT,
        udp = GUEST_TO_HOST_UDP_PORT
    );
    let out = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output();
    let mut r = results.lock().unwrap();
    match out {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            for line in text.lines() {
                let w: Vec<&str> = line.trim().splitn(3, ' ').collect();
                match w.first() {
                    Some(&"HELLO") => r.hello_from = Some(w.get(1).unwrap_or(&"?").to_string()),
                    Some(&"UDP") => r.udp_from = Some(w.get(1).unwrap_or(&"?").to_string()),
                    Some(&"ECHO") => {
                        r.echo_attempts = w.get(1).and_then(|a| a.parse().ok()).unwrap_or(0);
                        r.echo = Some(format!("{ECHO_BYTES} bytes echoed intact in {} ms (host side on Windows)", w.get(2).unwrap_or(&"?")));
                    }
                    Some(&"ERR") => {
                        r.echo_attempts = w.get(1).and_then(|a| a.parse().ok()).unwrap_or(0);
                        r.last_echo_error = Some(w.get(2).unwrap_or(&"").to_string());
                    }
                    _ => {}
                }
            }
            if r.echo.is_none() && r.last_echo_error.is_none() {
                r.last_echo_error = Some(String::from_utf8_lossy(&o.stderr).lines().take(3).collect::<Vec<_>>().join(" / "));
            }
        }
        Err(e) => r.last_echo_error = Some(format!("powershell.exe: {e}")),
    }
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
