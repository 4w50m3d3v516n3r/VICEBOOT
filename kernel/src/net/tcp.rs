//! Kernel TCP sockets (Phase 7): listen / connect / send / recv / close,
//! non-blocking, on smoltcp sockets. Phase 8 maps the BSD socket calls onto
//! this. One `TcpSocket` is one connection (a listening socket turns into
//! the connection when a peer connects, as in smoltcp).

use alloc::vec;

use smoltcp::iface::SocketHandle;
use smoltcp::socket::tcp;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use smoltcp::time::Duration;
use smoltcp::wire::{IpAddress, IpEndpoint, Ipv4Address};

use super::stack;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TcpError {
    /// No network device / stack.
    NoNetwork,
    /// No IP address yet (DHCP still running).
    NoAddress,
    InvalidState,
    /// The connection is closed (by the peer or after an error).
    Closed,
}

const BUF: usize = 64 * 1024;

pub struct TcpSocket {
    h: SocketHandle,
    /// For `close_cause` (review N3): seen established at least once; seen in
    /// a FIN state; the connection's addresses (peer IPv4 << 32 | peer port
    /// << 16 | local port, 0 = not known yet; smoltcp forgets them on reset);
    /// the cause was already reported once.
    established: AtomicBool,
    graceful: AtomicBool,
    tuple: AtomicU64,
    reported: AtomicBool,
}

/// Linux `poll` event bits (asm-generic/poll.h).
pub const POLLIN: u16 = 0x1;
pub const POLLOUT: u16 = 0x4;
pub const POLLERR: u16 = 0x8;
pub const POLLHUP: u16 = 0x10;
pub const POLLNVAL: u16 = 0x20;
pub const POLLRDNORM: u16 = 0x40;
pub const POLLWRNORM: u16 = 0x100;
pub const POLLRDHUP: u16 = 0x2000;

/// Why a connection ended without a normal close (`SO_ERROR`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseCause {
    /// Refused (reset during the handshake).
    Refused,
    /// No answer within the timeout (connect, or a dead peer).
    TimedOut,
    /// Reset by the peer.
    Reset,
}

/// (keep-alive interval, timeout) for every connection (review N3): 60 s and
/// 120 s. smoltcp closes a connection when nothing came from the peer for
/// the timeout (a dead peer, with keep-alive also on an idle one) and when a
/// connect gets no answer. `test.net.tcptimeout=<ms>` sets the timeout
/// (keep-alive half of it).
pub fn timeouts() -> (Duration, Duration) {
    static MS: spin::Once<u64> = spin::Once::new();
    let ms = *MS.call_once(|| crate::boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("test.net.tcptimeout=")).and_then(|v| v.parse().ok()).unwrap_or(120_000));
    (Duration::from_millis((ms / 2).max(100)), Duration::from_millis(ms))
}

/// Timeout for a closed connection still delivering its last data and FIN:
/// 30 s (or the shorter test timeout).
fn linger_timeout() -> Duration {
    timeouts().1.min(Duration::from_secs(30))
}

fn new_socket() -> tcp::Socket<'static> {
    let mut s = tcp::Socket::new(tcp::SocketBuffer::new(vec![0u8; BUF]), tcp::SocketBuffer::new(vec![0u8; BUF]));
    let (keep_alive, timeout) = timeouts();
    s.set_keep_alive(Some(keep_alive));
    s.set_timeout(Some(timeout));
    s
}

static NEXT_PORT: spin::Mutex<u16> = spin::Mutex::new(0);

fn ephemeral_port() -> u16 {
    let mut p = NEXT_PORT.lock();
    if *p == 0 {
        *p = 49152 + (crate::random::u64() % 16000) as u16;
    }
    *p = if *p >= 65000 { 49152 } else { *p + 1 };
    *p
}

impl TcpSocket {
    fn wrap(h: SocketHandle) -> TcpSocket {
        TcpSocket { h, established: AtomicBool::new(false), graceful: AtomicBool::new(false), tuple: AtomicU64::new(0), reported: AtomicBool::new(false) }
    }

    /// Notes what `close_cause` needs, at every look at the socket.
    fn observe(&self, s: &tcp::Socket<'static>) {
        use tcp::State::*;
        match s.state() {
            Established => self.established.store(true, Ordering::Relaxed),
            FinWait1 | FinWait2 | CloseWait | Closing | LastAck | TimeWait => {
                self.established.store(true, Ordering::Relaxed);
                self.graceful.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
        if let (Some(r), Some(l)) = (s.remote_endpoint(), s.local_endpoint())
            && let IpAddress::Ipv4(a) = r.addr
        {
            self.tuple.store((u32::from_be_bytes(a.octets()) as u64) << 32 | (r.port as u64) << 16 | l.port as u64, Ordering::Relaxed);
        }
    }

    /// Why the connection ended, if it ended without a normal close (FIN):
    /// an RST from the peer before the handshake finished is a refusal, after
    /// it a reset; anything else is smoltcp's timeout. `None` while open.
    pub fn close_cause(&self) -> Option<CloseCause> {
        if self.peek(|s| s.state()).ok()? != tcp::State::Closed || self.graceful.load(Ordering::Relaxed) {
            return None;
        }
        let t = self.tuple.load(Ordering::Relaxed);
        let reset = t != 0 && stack::tcp_peer_last(Ipv4Address::from_bits((t >> 32) as u32), (t >> 16) as u16, t as u16).is_some_and(|l| l.0);
        Some(match (reset, self.established.load(Ordering::Relaxed)) {
            (true, false) => CloseCause::Refused,
            (true, true) => CloseCause::Reset,
            (false, _) => CloseCause::TimedOut,
        })
    }

    /// `close_cause` the first time it is known, then `None` (a socket
    /// reports its error once, as `sk_err` on Linux).
    pub fn take_error(&self) -> Option<CloseCause> {
        let c = self.close_cause()?;
        if self.reported.swap(true, Ordering::Relaxed) { None } else { Some(c) }
    }

    /// For a closed socket that lingers: a shorter timeout.
    pub fn set_linger_timeout(&self) {
        let _ = self.peek(|s| s.set_timeout(Some(linger_timeout())));
    }

    /// A socket waiting for one connection on `port`.
    pub fn listen(port: u16) -> Result<TcpSocket, TcpError> {
        stack::with(|s| {
            let mut sock = new_socket();
            sock.listen(port).map_err(|_| TcpError::InvalidState)?;
            Ok(TcpSocket::wrap(s.sockets.add(sock)))
        })
        .ok_or(TcpError::NoNetwork)?
    }

    /// Starts connecting to `addr:port` (check `is_connected`).
    pub fn connect(addr: Ipv4Address, port: u16) -> Result<TcpSocket, TcpError> {
        stack::with(|s| {
            if s.iface.ipv4_addr().is_none() {
                return Err(TcpError::NoAddress);
            }
            let mut sock = new_socket();
            let local = ephemeral_port();
            sock.connect(s.iface.context(), IpEndpoint::new(IpAddress::Ipv4(addr), port), local).map_err(|_| TcpError::InvalidState)?;
            let t = TcpSocket::wrap(s.sockets.add(sock));
            // Known now: a refusal can arrive before anyone looks.
            t.tuple.store((u32::from_be_bytes(addr.octets()) as u64) << 32 | (port as u64) << 16 | local as u64, Ordering::Relaxed);
            Ok(t)
        })
        .ok_or(TcpError::NoNetwork)?
    }

    fn with<R>(&self, f: impl FnOnce(&mut tcp::Socket<'static>) -> R) -> Result<R, TcpError> {
        stack::with(|s| {
            let sock = s.sockets.get_mut::<tcp::Socket>(self.h);
            self.observe(sock);
            f(sock)
        })
        .ok_or(TcpError::NoNetwork)
    }

    /// State questions: no poll (the tick and the data calls keep it current).
    fn peek<R>(&self, f: impl FnOnce(&mut tcp::Socket<'static>) -> R) -> Result<R, TcpError> {
        stack::peek(|s| {
            let sock = s.sockets.get_mut::<tcp::Socket>(self.h);
            self.observe(sock);
            f(sock)
        })
        .ok_or(TcpError::NoNetwork)
    }

    /// Nagle's algorithm off (TCP_NODELAY): small writes go out at once.
    pub fn set_nodelay(&self, on: bool) {
        let _ = self.peek(|s| s.set_nagle_enabled(!on));
    }

    pub fn state(&self) -> tcp::State {
        self.peek(|s| s.state()).unwrap_or(tcp::State::Closed)
    }

    /// A peer is connected (handshake done) and the connection is open.
    pub fn is_connected(&self) -> bool {
        self.peek(|s| s.may_send()).unwrap_or(false)
    }

    /// Still listening, connecting, connected, or closing with data left.
    pub fn is_active(&self) -> bool {
        self.peek(|s| s.is_active() || s.is_listening()).unwrap_or(false)
    }

    pub fn local(&self) -> Option<IpEndpoint> {
        self.peek(|s| s.local_endpoint()).ok().flatten()
    }

    /// Linux poll bits for this connection, as `tcp_poll` computes them
    /// (review N7):
    /// - peer sent FIN (receive side shut): IN + RDHUP, and OUT while we may send;
    /// - we sent FIN (send side shut): OUT, so a write fails at once (EPIPE);
    /// - both, or closed: HUP;
    /// - an error not yet reported (reset, refused, timed out): ERR.
    pub fn poll_mask(&self) -> u16 {
        use tcp::State::*;
        let err = self.close_cause().is_some() && !self.reported.load(Ordering::Relaxed);
        let m = self.peek(|s| {
            let st = s.state();
            let rcv_shut = matches!(st, CloseWait | LastAck | Closing | TimeWait | Closed);
            let snd_shut = matches!(st, FinWait1 | FinWait2 | Closing | LastAck | TimeWait | Closed);
            let mut m = 0;
            if rcv_shut && snd_shut {
                m |= POLLHUP;
            }
            if rcv_shut || s.can_recv() {
                m |= POLLIN | POLLRDNORM;
            }
            if rcv_shut {
                m |= POLLRDHUP;
            }
            if !matches!(st, Listen | SynSent | SynReceived) && (snd_shut || s.can_send()) {
                m |= POLLOUT | POLLWRNORM;
            }
            m
        });
        match m {
            Ok(m) if err => m | POLLERR,
            Ok(m) => m,
            Err(_) => POLLHUP | POLLERR,
        }
    }

    /// (readable, writable, hang-up) as select sees them: readable includes
    /// HUP and ERR, writable includes ERR (Linux `POLLIN_SET`/`POLLOUT_SET`).
    pub fn readiness(&self) -> (bool, bool, bool) {
        let m = self.poll_mask();
        (m & (POLLIN | POLLHUP | POLLERR) != 0, m & (POLLOUT | POLLERR) != 0, m & POLLHUP != 0)
    }

    /// The connection attempt failed (refused or reset before it was established).
    pub fn failed(&self) -> bool {
        self.peek(|s| s.state() == tcp::State::Closed).unwrap_or(true)
    }

    pub fn remote(&self) -> Option<IpEndpoint> {
        self.peek(|s| s.remote_endpoint()).ok().flatten()
    }

    /// Bytes received, 0 if nothing is waiting; `Closed` once the peer closed
    /// and everything was read.
    pub fn recv(&self, buf: &mut [u8]) -> Result<usize, TcpError> {
        self.with(|s| {
            if s.can_recv() {
                s.recv_slice(buf).map_err(|_| TcpError::Closed)
            } else if s.may_recv() || s.is_listening() || s.state() == tcp::State::SynReceived || s.state() == tcp::State::SynSent {
                Ok(0)
            } else {
                Err(TcpError::Closed)
            }
        })?
    }

    /// As `recv`, but the bytes stay queued (MSG_PEEK; review N5).
    pub fn peek_data(&self, buf: &mut [u8]) -> Result<usize, TcpError> {
        self.with(|s| {
            if s.can_recv() {
                s.peek_slice(buf).map_err(|_| TcpError::Closed)
            } else if s.may_recv() || s.is_listening() || s.state() == tcp::State::SynReceived || s.state() == tcp::State::SynSent {
                Ok(0)
            } else {
                Err(TcpError::Closed)
            }
        })?
    }

    /// Queues as much of `data` as fits; returns how much.
    pub fn send(&self, data: &[u8]) -> Result<usize, TcpError> {
        self.with(|s| {
            if !s.may_send() {
                return if s.is_listening() || matches!(s.state(), tcp::State::SynSent | tcp::State::SynReceived) { Ok(0) } else { Err(TcpError::Closed) };
            }
            s.send_slice(data).map_err(|_| TcpError::Closed)
        })?
    }

    /// Bytes received and not yet read (FIONREAD).
    pub fn recv_queue(&self) -> usize {
        self.peek(|s| s.recv_queue()).unwrap_or(0)
    }

    /// Bytes queued but not yet acknowledged by the peer.
    pub fn send_queue(&self) -> usize {
        self.peek(|s| s.send_queue()).unwrap_or(0)
    }

    /// Closes the sending side (FIN after the queued data).
    pub fn close(&self) {
        let _ = self.with(|s| s.close());
    }
}

impl Drop for TcpSocket {
    fn drop(&mut self) {
        let h = self.h;
        stack::with(|s| {
            s.sockets.get_mut::<tcp::Socket>(h).abort();
            s.sockets.remove(h);
        });
    }
}
