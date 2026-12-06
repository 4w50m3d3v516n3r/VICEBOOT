//! Kernel UDP sockets (Phase 7): bind / send_to / recv_from, non-blocking,
//! on smoltcp. Phase 8 maps the BSD datagram calls onto this.

use alloc::vec;

use smoltcp::iface::SocketHandle;
use smoltcp::socket::udp;
use smoltcp::wire::{IpAddress, IpEndpoint, Ipv4Address};

use super::stack;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UdpError {
    NoNetwork,
    NoAddress,
    /// Port in use, or 0 given where a port is needed.
    BadPort,
    /// The send buffer is full (try again after a poll), or the datagram is too big.
    WouldBlock,
}

pub struct UdpSocket {
    h: SocketHandle,
    pub port: u16,
}

static NEXT_PORT: spin::Mutex<u16> = spin::Mutex::new(0);

fn ephemeral() -> u16 {
    let mut p = NEXT_PORT.lock();
    if *p == 0 {
        *p = 49152 + (crate::time::rdtsc() % 15000) as u16;
    }
    *p = if *p >= 64999 { 49152 } else { *p + 1 };
    *p
}

/// Test hook `test.net.dns=A:P` (review T1): DNS queries to a nameserver of
/// the configuration (port 53) go to A:P instead, and A:P's replies arrive
/// as if from the first nameserver's port 53, which is what musl's resolver
/// checks. The test's DNS responder cannot listen on port 53 without root.
fn dns_redirect() -> Option<(Ipv4Address, u16)> {
    static R: spin::Once<Option<(Ipv4Address, u16)>> = spin::Once::new();
    *R.call_once(|| {
        let w = crate::boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("test.net.dns="))?;
        let (a, p) = w.split_once(':')?;
        let r = (a.parse().ok()?, p.parse().ok()?);
        crate::kprintln!("net: test hook: DNS queries go to {}:{} (test.net.dns)", r.0, r.1);
        Some(r)
    })
}

/// The nameservers `/etc/resolv.conf` lists (the gateway when none is configured).
fn nameservers() -> alloc::vec::Vec<Ipv4Address> {
    match stack::config() {
        Some(c) if !c.dns.is_empty() => c.dns,
        Some(c) => c.gateway.into_iter().collect(),
        None => alloc::vec::Vec::new(),
    }
}

impl UdpSocket {
    /// Binds to `port` (0 = any free one).
    pub fn bind(port: u16) -> Result<UdpSocket, UdpError> {
        let port = if port == 0 { ephemeral() } else { port };
        stack::with(|s| {
            let mut sock = udp::Socket::new(
                udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 32], vec![0u8; 32 * 1024]),
                udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 32], vec![0u8; 32 * 1024]),
            );
            sock.bind(port).map_err(|_| UdpError::BadPort)?;
            Ok(UdpSocket { h: s.sockets.add(sock), port })
        })
        .ok_or(UdpError::NoNetwork)?
    }

    pub fn send_to(&self, data: &[u8], addr: Ipv4Address, port: u16) -> Result<(), UdpError> {
        let (addr, port) = match dns_redirect() {
            Some(to) if port == 53 && nameservers().contains(&addr) => to,
            _ => (addr, port),
        };
        stack::with(|s| {
            if s.iface.ipv4_addr().is_none() {
                return Err(UdpError::NoAddress);
            }
            s.sockets
                .get_mut::<udp::Socket>(self.h)
                .send_slice(data, IpEndpoint::new(IpAddress::Ipv4(addr), port))
                .map_err(|_| UdpError::WouldBlock)
        })
        .ok_or(UdpError::NoNetwork)?
    }

    /// Size of the next waiting datagram, 0 if none (FIONREAD).
    pub fn next_len(&self) -> usize {
        stack::peek(|s| s.sockets.get_mut::<udp::Socket>(self.h).peek().map_or(0, |(d, _)| d.len())).unwrap_or(0)
    }

    /// A datagram is waiting.
    pub fn can_recv(&self) -> bool {
        stack::peek(|s| s.sockets.get_mut::<udp::Socket>(self.h).can_recv()).unwrap_or(false)
    }

    /// One datagram, if one is waiting: (bytes copied, sender address, sender
    /// port). A datagram longer than `buf` is cut to it and the rest is lost,
    /// as on Linux (smoltcp's `recv_slice` would drop it whole).
    pub fn recv_from(&self, buf: &mut [u8]) -> Result<Option<(usize, Ipv4Address, u16)>, UdpError> {
        self.take(buf, false)
    }

    /// As `recv_from`, but the datagram stays queued (MSG_PEEK; review N5).
    pub fn peek_from(&self, buf: &mut [u8]) -> Result<Option<(usize, Ipv4Address, u16)>, UdpError> {
        self.take(buf, true)
    }

    fn take(&self, buf: &mut [u8], peek: bool) -> Result<Option<(usize, Ipv4Address, u16)>, UdpError> {
        let got = self.take_raw(buf, peek)?;
        Ok(match (got, dns_redirect()) {
            (Some((n, a, p)), Some(to)) if (a, p) == to => match nameservers().first() {
                Some(&ns) => Some((n, ns, 53)),
                None => Some((n, a, p)),
            },
            (got, _) => got,
        })
    }

    fn take_raw(&self, buf: &mut [u8], peek: bool) -> Result<Option<(usize, Ipv4Address, u16)>, UdpError> {
        stack::with(|s| {
            let sock = s.sockets.get_mut::<udp::Socket>(self.h);
            let copy = |d: &[u8], ep: IpEndpoint, buf: &mut [u8]| {
                let n = d.len().min(buf.len());
                buf[..n].copy_from_slice(&d[..n]);
                match ep.addr {
                    IpAddress::Ipv4(a) => (n, a, ep.port),
                }
            };
            if peek {
                sock.peek().ok().map(|(d, meta)| copy(d, meta.endpoint, buf))
            } else {
                sock.recv().ok().map(|(d, meta)| copy(d, meta.endpoint, buf))
            }
        })
        .ok_or(UdpError::NoNetwork)
    }
}

impl Drop for UdpSocket {
    fn drop(&mut self) {
        let h = self.h;
        stack::with(|s| {
            s.sockets.get_mut::<udp::Socket>(h).close();
            s.sockets.remove(h);
        });
    }
}
