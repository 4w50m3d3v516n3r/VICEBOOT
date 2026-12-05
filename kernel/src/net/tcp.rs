//! Kernel TCP sockets (Phase 7): listen / connect / send / recv / close,
//! non-blocking, on smoltcp sockets. Phase 8 maps the BSD socket calls onto
//! this. One `TcpSocket` is one connection (a listening socket turns into
//! the connection when a peer connects, as in smoltcp).

use alloc::vec;

use smoltcp::iface::SocketHandle;
use smoltcp::socket::tcp;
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
}

fn new_socket() -> tcp::Socket<'static> {
    tcp::Socket::new(tcp::SocketBuffer::new(vec![0u8; BUF]), tcp::SocketBuffer::new(vec![0u8; BUF]))
}

static NEXT_PORT: spin::Mutex<u16> = spin::Mutex::new(0);

fn ephemeral_port() -> u16 {
    let mut p = NEXT_PORT.lock();
    if *p == 0 {
        *p = 49152 + (crate::time::rdtsc() % 16000) as u16;
    }
    *p = if *p >= 65000 { 49152 } else { *p + 1 };
    *p
}

impl TcpSocket {
    /// A socket waiting for one connection on `port`.
    pub fn listen(port: u16) -> Result<TcpSocket, TcpError> {
        stack::with(|s| {
            let mut sock = new_socket();
            sock.listen(port).map_err(|_| TcpError::InvalidState)?;
            Ok(TcpSocket { h: s.sockets.add(sock) })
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
            Ok(TcpSocket { h: s.sockets.add(sock) })
        })
        .ok_or(TcpError::NoNetwork)?
    }

    fn with<R>(&self, f: impl FnOnce(&mut tcp::Socket<'static>) -> R) -> Result<R, TcpError> {
        stack::with(|s| f(s.sockets.get_mut::<tcp::Socket>(self.h))).ok_or(TcpError::NoNetwork)
    }

    /// State questions: no poll (the tick and the data calls keep it current).
    fn peek<R>(&self, f: impl FnOnce(&mut tcp::Socket<'static>) -> R) -> Result<R, TcpError> {
        stack::peek(|s| f(s.sockets.get_mut::<tcp::Socket>(self.h))).ok_or(TcpError::NoNetwork)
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

    /// (data can be read now, data can be queued now, the peer closed or the
    /// connection is gone): what poll/select report.
    pub fn readiness(&self) -> (bool, bool, bool) {
        self.peek(|s| {
            let gone = !s.is_open() || (!s.may_recv() && !s.is_listening() && !matches!(s.state(), tcp::State::SynSent | tcp::State::SynReceived));
            (s.can_recv() || gone, s.can_send(), gone)
        })
        .unwrap_or((true, false, true))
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
