//! BSD sockets and poll/select as Linux system calls (Phase 8b, ADR 0017),
//! on the kernel's TCP/UDP sockets (Phase 7). IPv4 only (AF_INET).
//!
//! Blocking calls wait with interrupts on (the timer tick moves the packets);
//! non-blocking sockets (SOCK_NONBLOCK, O_NONBLOCK) return EAGAIN /
//! EINPROGRESS as on Linux. A listening socket keeps a small pool of smoltcp
//! listeners on its port (smoltcp: one listener takes one connection);
//! `accept` hands a connected one over and refills the pool. A closed TCP
//! socket lingers until its FIN is through, so `close` after `send` doesn't
//! lose data.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use smoltcp::wire::{IpAddress, Ipv4Address};
use spin::Mutex;

use super::sys::{EAGAIN, EBADF, EINVAL, ENOTTY, Fd, FdRef, R, fd_get_pub as fd_get, get, put, ubuf, ubuf_mut, with_proc_pub as with_proc};
use crate::net::tcp::{CloseCause, POLLERR, POLLHUP, POLLIN, POLLNVAL, POLLOUT, POLLRDNORM, POLLWRNORM, TcpSocket};
use crate::net::udp::UdpSocket;
use crate::time;

pub const EPIPE: i64 = 32;
pub const ENOTSOCK: i64 = 88;
pub const EDESTADDRREQ: i64 = 89;
pub const EPROTONOSUPPORT: i64 = 93;
pub const EOPNOTSUPP: i64 = 95;
pub const EAFNOSUPPORT: i64 = 97;
pub const EADDRINUSE: i64 = 98;
pub const EADDRNOTAVAIL: i64 = 99;
pub const ENETDOWN: i64 = 100;
pub const ENETUNREACH: i64 = 101;
pub const EISCONN: i64 = 106;
pub const ENOTCONN: i64 = 107;
pub const ETIMEDOUT: i64 = 110;
pub const ECONNREFUSED: i64 = 111;
pub const ECONNRESET: i64 = 104;
pub const EINPROGRESS: i64 = 115;

/// recv/send flags (review N5); MSG_NOSIGNAL (0x4000) needs nothing: there
/// are no signals.
const MSG_PEEK: u64 = 0x2;
const MSG_DONTWAIT: u64 = 0x40;

/// The errno for why a connection ended (review N3).
fn cause_errno(c: CloseCause) -> i64 {
    match c {
        CloseCause::Refused => ECONNREFUSED,
        CloseCause::TimedOut => ETIMEDOUT,
        CloseCause::Reset => ECONNRESET,
    }
}

pub enum TcpState {
    /// Created, maybe bound to a port.
    Fresh(u16),
    Listening { port: u16, pool: Vec<TcpSocket>, backlog: usize },
    Conn(TcpSocket),
}

pub struct TcpFd {
    pub nonblock: bool,
    pub state: TcpState,
    /// TCP_NODELAY (curl sets it): Nagle off for the connection.
    pub nodelay: bool,
}

pub struct UdpFd {
    pub nonblock: bool,
    pub sock: Option<UdpSocket>,
    pub peer: Option<(Ipv4Address, u16)>,
}

/// Closed TCP connections still sending their last data and FIN.
static LINGER: Mutex<Vec<TcpSocket>> = Mutex::new(Vec::new());

/// Called when the last descriptor of a TCP socket goes away. A peer that
/// never acknowledges ends it after `tcp::linger_timeout` (review N3).
pub fn linger(s: TcpSocket) {
    s.close();
    s.set_linger_timeout();
    let mut l = LINGER.lock();
    l.retain(|x| x.is_active());
    l.push(s);
}

/// At process exit: closed connections get up to 2 s to deliver their last
/// data and FIN (Linux keeps sending after a process ends), then whatever is
/// left is dropped (reset).
pub fn drop_lingering() {
    let end = time::now_ns() + 2_000_000_000;
    loop {
        let busy = {
            let mut l = LINGER.lock();
            l.retain(|x| x.is_active());
            !l.is_empty()
        };
        if !busy || time::now_ns() > end {
            break;
        }
        crate::cpu::idle();
    }
    LINGER.lock().clear();
}

fn sockaddr(ptr: u64, len: u64) -> Result<(Ipv4Address, u16), i64> {
    if len < 16 {
        return Err(EINVAL);
    }
    let b = ubuf(ptr, 16)?;
    if u16::from_le_bytes([b[0], b[1]]) != 2 {
        return Err(EAFNOSUPPORT);
    }
    Ok((Ipv4Address::new(b[4], b[5], b[6], b[7]), u16::from_be_bytes([b[2], b[3]])))
}

/// Writes a sockaddr_in to (ptr, *lenptr) as accept/getsockname do.
fn put_sockaddr(ptr: u64, lenptr: u64, a: Ipv4Address, port: u16) -> Result<(), i64> {
    if ptr == 0 || lenptr == 0 {
        return Ok(());
    }
    let len: u32 = get(lenptr)?;
    let mut sa = [0u8; 16];
    sa[0..2].copy_from_slice(&2u16.to_le_bytes());
    sa[2..4].copy_from_slice(&port.to_be_bytes());
    sa[4..8].copy_from_slice(&a.octets());
    let n = (len as usize).min(16);
    ubuf_mut(ptr, n as u64)?.copy_from_slice(&sa[..n]);
    put(lenptr, 16u32)
}

fn ep(e: Option<smoltcp::wire::IpEndpoint>) -> (Ipv4Address, u16) {
    match e {
        Some(e) => match e.addr {
            IpAddress::Ipv4(a) => (a, e.port),
        },
        None => (Ipv4Address::UNSPECIFIED, 0),
    }
}

/// Waits (idling) until `ready` or `ms` milliseconds (u64::MAX: forever).
fn wait_until(ms: u64, mut ready: impl FnMut() -> bool) -> bool {
    let end = if ms == u64::MAX { u64::MAX } else { time::now_ns() + ms * 1_000_000 };
    loop {
        if ready() {
            return true;
        }
        if time::now_ns() >= end {
            return false;
        }
        crate::cpu::idle();
    }
}

fn new_fd(fd: Fd) -> R {
    let f: FdRef = Arc::new(Mutex::new(fd));
    with_proc(|p| super::sys::fd_alloc_pub(p, f, 0))
}

pub fn socket(domain: u64, ty: u64) -> R {
    if domain != 2 {
        return Err(EAFNOSUPPORT);
    }
    let nonblock = ty & 0x800 != 0;
    match ty & 0xF {
        1 => new_fd(Fd::Tcp(Box::new(TcpFd { nonblock, state: TcpState::Fresh(0), nodelay: false }))),
        2 => new_fd(Fd::Udp(Box::new(UdpFd { nonblock, sock: None, peer: None }))),
        _ => Err(EPROTONOSUPPORT),
    }
}

pub fn bind(fd: u64, addr: u64, len: u64) -> R {
    let (_, port) = sockaddr(addr, len)?;
    let f = fd_get(fd)?;
    let mut g = f.lock();
    match &mut *g {
        Fd::Tcp(t) => match t.state {
            TcpState::Fresh(_) => {
                t.state = TcpState::Fresh(port);
                Ok(0)
            }
            _ => Err(EINVAL),
        },
        Fd::Udp(u) => {
            if u.sock.is_some() {
                return Err(EINVAL);
            }
            // No address yet (DHCP running): a client port can reach no one.
            // Linux would bind and let the sends fail; musl's resolver then
            // waits its whole timeout (5 s, VICE frozen): fail at once (ADR 0025).
            if port == 0 && crate::net::stack::ipv4_addr().is_none() {
                return Err(EADDRNOTAVAIL);
            }
            u.sock = Some(UdpSocket::bind(port).map_err(|_| EADDRINUSE)?);
            Ok(0)
        }
        _ => Err(ENOTSOCK),
    }
}

pub fn listen(fd: u64, backlog: u64) -> R {
    let f = fd_get(fd)?;
    let mut g = f.lock();
    let Fd::Tcp(t) = &mut *g else { return Err(ENOTSOCK) };
    let TcpState::Fresh(port) = t.state else { return Err(EINVAL) };
    if port == 0 {
        return Err(EINVAL); // no ephemeral listening ports
    }
    let backlog = (backlog as usize).clamp(1, 4);
    let mut pool = Vec::new();
    for _ in 0..backlog {
        match TcpSocket::listen(port) {
            Ok(s) => pool.push(s),
            // No network card (or `nonet`): listen anyway, as Linux does with
            // only loopback. Nothing can connect, so `accept` never returns a
            // connection and poll never reports the socket readable. VICE's
            // monitors then start without errors on such a PC; failing here
            // left a saved "monitor on" unusable there, with an error at every
            // start (ADR 0034).
            Err(crate::net::tcp::TcpError::NoNetwork) => break,
            Err(_) => return Err(ENETDOWN),
        }
    }
    t.state = TcpState::Listening { port, pool, backlog };
    Ok(0)
}

pub fn accept(fd: u64, addr: u64, lenptr: u64, flags: u64) -> R {
    let f = fd_get(fd)?;
    let nonblock = matches!(&*f.lock(), Fd::Tcp(t) if t.nonblock);
    let mut got = None;
    let ready = wait_until(if nonblock { 0 } else { u64::MAX }, || {
        let mut g = f.lock();
        let Fd::Tcp(t) = &mut *g else { return true };
        let TcpState::Listening { port, pool, .. } = &mut t.state else { return true };
        if let Some(i) = pool.iter().position(|s| s.is_connected() || s.readiness().0) {
            let s = pool.remove(i);
            if let Ok(n) = TcpSocket::listen(*port) {
                pool.push(n);
            }
            got = Some(s);
            return true;
        }
        false
    });
    let Some(s) = got else {
        return Err(if ready { EINVAL } else { EAGAIN });
    };
    let (a, p) = ep(s.remote());
    put_sockaddr(addr, lenptr, a, p)?;
    new_fd(Fd::Tcp(Box::new(TcpFd { nonblock: flags & 0x800 != 0, state: TcpState::Conn(s), nodelay: false })))
}

pub fn connect(fd: u64, addr: u64, len: u64) -> R {
    let (a, port) = sockaddr(addr, len)?;
    let f = fd_get(fd)?;
    let nonblock = {
        let mut g = f.lock();
        match &mut *g {
            Fd::Udp(u) => {
                if crate::net::stack::ipv4_addr().is_none() {
                    return Err(ENETUNREACH); // as Linux without a route
                }
                u.peer = Some((a, port));
                if u.sock.is_none() {
                    u.sock = Some(UdpSocket::bind(0).map_err(|_| EADDRINUSE)?);
                }
                return Ok(0);
            }
            Fd::Tcp(t) => {
                if !matches!(t.state, TcpState::Fresh(_)) {
                    return Err(EISCONN);
                }
                let s = TcpSocket::connect(a, port).map_err(|e| if e == crate::net::tcp::TcpError::NoAddress { ENETUNREACH } else { ENETDOWN })?;
                s.set_nodelay(t.nodelay);
                t.state = TcpState::Conn(s);
                t.nonblock
            }
            _ => return Err(ENOTSOCK),
        }
    };
    if nonblock {
        return Err(EINPROGRESS);
    }
    let mut failed = None;
    let ok = wait_until(20_000, || {
        let g = f.lock();
        let Fd::Tcp(t) = &*g else { return true };
        let TcpState::Conn(s) = &t.state else { return true };
        if s.failed() {
            failed = Some(s.take_error().map_or(ECONNREFUSED, cause_errno));
        }
        s.is_connected() || failed.is_some()
    });
    if let Some(e) = failed {
        return Err(e);
    }
    if ok { Ok(0) } else { Err(ETIMEDOUT) }
}

/// send/sendto and write on sockets.
pub fn send(fd: &FdRef, buf: &[u8], to: Option<(Ipv4Address, u16)>, flags: u64) -> R {
    let nonblock = flags & MSG_DONTWAIT != 0;
    let nonblock = nonblock | match &*fd.lock() {
        Fd::Tcp(t) => t.nonblock,
        Fd::Udp(u) => u.nonblock,
        _ => return Err(ENOTSOCK),
    };
    if let Fd::Udp(u) = &mut *fd.lock() {
        let (a, p) = to.or(u.peer).ok_or(EDESTADDRREQ)?;
        if u.sock.is_none() {
            u.sock = Some(UdpSocket::bind(0).map_err(|_| EADDRINUSE)?);
        }
        let s = u.sock.as_ref().unwrap();
        return match s.send_to(buf, a, p) {
            Ok(()) => Ok(buf.len() as i64),
            Err(crate::net::udp::UdpError::WouldBlock) => Err(EAGAIN),
            Err(_) => Err(ENETDOWN),
        };
    }
    let mut done = 0usize;
    let mut err = None;
    wait_until(if nonblock { 0 } else { u64::MAX }, || {
        let g = fd.lock();
        let Fd::Tcp(t) = &*g else { return true };
        let TcpState::Conn(s) = &t.state else {
            err = Some(ENOTCONN);
            return true;
        };
        match s.send(&buf[done..]) {
            Ok(n) => done += n,
            Err(_) => {
                err = Some(EPIPE);
                return true;
            }
        }
        done == buf.len() || (nonblock && done > 0)
    });
    match (done, err) {
        (0, Some(e)) => Err(e),
        (0, None) if !buf.is_empty() => Err(EAGAIN),
        (n, _) => Ok(n as i64),
    }
}

type RecvResult = Result<(i64, Option<(Ipv4Address, u16)>), i64>;

/// recv/recvfrom and read on sockets. Returns (bytes, sender for UDP).
pub fn recv(fd: &FdRef, buf: &mut [u8], flags: u64) -> Result<(i64, Option<(Ipv4Address, u16)>), i64> {
    let peek = flags & MSG_PEEK != 0;
    let nonblock = flags & MSG_DONTWAIT != 0;
    let nonblock = nonblock | match &*fd.lock() {
        Fd::Tcp(t) => t.nonblock,
        Fd::Udp(u) => u.nonblock,
        _ => return Err(ENOTSOCK),
    };
    let mut res: Option<RecvResult> = None;
    wait_until(if nonblock { 0 } else { u64::MAX }, || {
        let g = fd.lock();
        match &*g {
            Fd::Udp(u) => {
                let Some(s) = &u.sock else {
                    res = Some(Err(EINVAL));
                    return true;
                };
                if let Ok(Some((n, a, p))) = if peek { s.peek_from(buf) } else { s.recv_from(buf) } {
                    res = Some(Ok((n as i64, Some((a, p)))));
                    return true;
                }
                false
            }
            Fd::Tcp(t) => {
                let TcpState::Conn(s) = &t.state else {
                    res = Some(Err(ENOTCONN));
                    return true;
                };
                match if peek { s.peek_data(buf) } else { s.recv(buf) } {
                    Ok(0) => false,
                    Ok(n) => {
                        res = Some(Ok((n as i64, None)));
                        true
                    }
                    Err(_) => {
                        // Closed: a timeout or reset is reported once (as
                        // on Linux), after that end of stream.
                        res = Some(s.take_error().map_or(Ok((0, None)), |c| Err(cause_errno(c))));
                        true
                    }
                }
            }
            _ => true,
        }
    });
    res.unwrap_or(Err(EAGAIN))
}

pub fn sendto(fd: u64, buf: u64, len: u64, flags: u64, addr: u64, alen: u64) -> R {
    let to = if addr != 0 { Some(sockaddr(addr, alen)?) } else { None };
    let f = fd_get(fd)?;
    send(&f, ubuf(buf, len)?, to, flags)
}

pub fn recvfrom(fd: u64, buf: u64, len: u64, flags: u64, addr: u64, lenptr: u64) -> R {
    let f = fd_get(fd)?;
    let (n, from) = recv(&f, ubuf_mut(buf, len)?, flags)?;
    if let Some((a, p)) = from {
        put_sockaddr(addr, lenptr, a, p)?;
    }
    Ok(n)
}

pub fn shutdown(fd: u64) -> R {
    let f = fd_get(fd)?;
    match &*f.lock() {
        Fd::Tcp(t) => match &t.state {
            TcpState::Conn(s) => {
                s.close();
                Ok(0)
            }
            _ => Err(ENOTCONN),
        },
        Fd::Udp(_) => Ok(0),
        _ => Err(ENOTSOCK),
    }
}

pub fn sockname(fd: u64, addr: u64, lenptr: u64, peer: bool) -> R {
    let f = fd_get(fd)?;
    let (a, p) = match &*f.lock() {
        Fd::Tcp(t) => match &t.state {
            TcpState::Conn(s) if peer => ep(s.remote()),
            TcpState::Conn(s) => ep(s.local()),
            TcpState::Listening { port, .. } if !peer => (Ipv4Address::UNSPECIFIED, *port),
            TcpState::Fresh(port) if !peer => (Ipv4Address::UNSPECIFIED, *port),
            _ => return Err(ENOTCONN),
        },
        Fd::Udp(u) if peer => u.peer.ok_or(ENOTCONN)?,
        // Bound: the interface address (VICE's WiC64 finds its IP this way).
        Fd::Udp(u) => match &u.sock {
            Some(s) => (crate::net::stack::ipv4_addr().unwrap_or(Ipv4Address::UNSPECIFIED), s.port),
            None => (Ipv4Address::UNSPECIFIED, 0),
        },
        _ => return Err(ENOTSOCK),
    };
    put_sockaddr(addr, lenptr, a, p)?;
    Ok(0)
}

/// setsockopt: TCP_NODELAY (IPPROTO_TCP 6, option 1) switches Nagle's
/// algorithm; everything else is accepted without effect, as before.
pub fn setsockopt(fd: u64, level: u64, opt: u64, val: u64, len: u64) -> R {
    let f = fd_get(fd)?;
    if level == 6 && opt == 1 {
        if len < 4 {
            return Err(EINVAL);
        }
        let on = get::<i32>(val)? != 0;
        if let Fd::Tcp(t) = &mut *f.lock() {
            t.nodelay = on;
            if let TcpState::Conn(s) = &t.state {
                s.set_nodelay(on);
            }
        }
    }
    Ok(0)
}

pub fn getsockopt(fd: u64, level: u64, opt: u64, val: u64, lenptr: u64) -> R {
    let f = fd_get(fd)?;
    let v: i32 = match (&*f.lock(), level, opt) {
        // SO_ERROR: why the connection failed or ended (refused, timed out,
        // reset; review N3), once.
        (Fd::Tcp(t), 1, 4) => match &t.state {
            TcpState::Conn(s) => s.take_error().map_or(0, cause_errno) as i32,
            _ => 0,
        },
        (Fd::Tcp(_) | Fd::Udp(_), _, _) => 0,
        _ => return Err(ENOTSOCK),
    };
    if val != 0 && lenptr != 0 {
        put(val, v)?;
        put(lenptr, 4u32)?;
    }
    Ok(0)
}

pub fn set_nonblock(f: &FdRef, on: bool) {
    match &mut *f.lock() {
        Fd::Tcp(t) => t.nonblock = on,
        Fd::Udp(u) => u.nonblock = on,
        Fd::Event { nonblock, .. } => *nonblock = on,
        _ => {}
    }
}

pub fn is_nonblock(f: &FdRef) -> bool {
    match &*f.lock() {
        Fd::Tcp(t) => t.nonblock,
        Fd::Udp(u) => u.nonblock,
        Fd::Event { nonblock, .. } => *nonblock,
        _ => false,
    }
}

/// Linux poll bits of a descriptor (review N7: TCP as `tcp_poll` does it).
pub fn mask(f: &FdRef) -> u16 {
    const IN: u16 = POLLIN | POLLRDNORM;
    const OUT: u16 = POLLOUT | POLLWRNORM;
    let rw = |r: bool, w: bool| if r { IN } else { 0 } | if w { OUT } else { 0 };
    match &*f.lock() {
        Fd::Console(0) => IN,
        Fd::Console(_) => OUT,
        Fd::File { .. } | Fd::Dir { .. } => IN | OUT,
        Fd::Tcp(t) => match &t.state {
            TcpState::Conn(s) => s.poll_mask(),
            TcpState::Listening { pool, .. } => rw(pool.iter().any(|s| s.is_connected() || s.readiness().0), false),
            // Not connected (Linux TCP_CLOSE): writable and hung up.
            TcpState::Fresh(_) => OUT | POLLHUP,
        },
        Fd::Udp(u) => rw(u.sock.as_ref().is_some_and(|s| s.can_recv()), true),
        Fd::Event { count, .. } => rw(*count > 0, *count < u64::MAX - 1),
        Fd::Dev(d) => {
            let (r, w) = super::dev::readiness(*d);
            rw(r, w)
        }
    }
}

/// (readable, writable, hang-up) for select: readable includes HUP and ERR,
/// writable includes ERR (Linux `POLLIN_SET` / `POLLOUT_SET`).
pub fn readiness(f: &FdRef) -> (bool, bool, bool) {
    let m = mask(f);
    (m & (POLLIN | POLLRDNORM | POLLHUP | POLLERR) != 0, m & (POLLOUT | POLLWRNORM | POLLERR) != 0, m & POLLHUP != 0)
}

/// poll/ppoll: `struct pollfd { int fd; short events; short revents; }`.
pub fn poll(fds: u64, n: u64, timeout_ms: Option<u64>) -> R {
    if n > 1024 {
        return Err(EINVAL);
    }
    let buf = ubuf_mut(fds, n * 8)?;
    let mut count = 0i64;
    wait_until(timeout_ms.unwrap_or(u64::MAX), || {
        count = 0;
        for i in 0..n as usize {
            let e = &mut buf[i * 8..i * 8 + 8];
            let fd = i32::from_le_bytes(e[0..4].try_into().unwrap());
            let events = u16::from_le_bytes([e[4], e[5]]);
            let mut rev: u16 = 0;
            if fd >= 0 {
                // Asked-for events, plus ERR and HUP always (as Linux).
                rev = match fd_get(fd as u64) {
                    Ok(f) => mask(&f) & (events | POLLERR | POLLHUP),
                    Err(_) => POLLNVAL,
                };
            }
            e[6..8].copy_from_slice(&rev.to_le_bytes());
            if rev != 0 {
                count += 1;
            }
        }
        count > 0
    });
    Ok(count)
}

/// select/pselect6 on fd_sets (bit per descriptor, up to 1024).
pub fn select(nfds: u64, rd: u64, wr: u64, ex: u64, timeout_ms: Option<u64>) -> R {
    if nfds > 1024 {
        return Err(EINVAL);
    }
    let words = nfds.div_ceil(64);
    let load = |p: u64| -> Result<Vec<u64>, i64> { if p == 0 { Ok(Vec::new()) } else { (0..words).map(|i| get::<u64>(p + i * 8)).collect() } };
    let (rin, win) = (load(rd)?, load(wr)?);
    let mut rout = alloc::vec![0u64; words as usize];
    let mut wout = alloc::vec![0u64; words as usize];
    let mut count = 0i64;
    let mut bad = false;
    wait_until(timeout_ms.unwrap_or(u64::MAX), || {
        count = 0;
        rout.fill(0);
        wout.fill(0);
        for fd in 0..nfds {
            let (w, b) = ((fd / 64) as usize, 1u64 << (fd % 64));
            let want_r = rin.get(w).is_some_and(|x| x & b != 0);
            let want_w = win.get(w).is_some_and(|x| x & b != 0);
            if !want_r && !want_w {
                continue;
            }
            let Ok(f) = fd_get(fd) else {
                bad = true;
                return true;
            };
            let (r, wr_ok, h) = readiness(&f);
            if want_r && (r || h) {
                rout[w] |= b;
                count += 1;
            }
            if want_w && wr_ok {
                wout[w] |= b;
                count += 1;
            }
        }
        count > 0
    });
    if bad {
        return Err(EBADF);
    }
    for (p, v) in [(rd, &rout), (wr, &wout)] {
        if p != 0 {
            for (i, x) in v.iter().enumerate() {
                put(p + i as u64 * 8, *x)?;
            }
        }
    }
    if ex != 0 {
        for i in 0..words {
            put(ex + i * 8, 0u64)?;
        }
    }
    Ok(count)
}

pub fn unsupported() -> R {
    Err(EOPNOTSUPP)
}

/// `struct msghdr` (56 bytes): name, namelen (u32), iov, iovlen, control,
/// controllen, flags (i32). musl's DNS resolver receives its answers with
/// recvmsg (docs/vice-features.md F1); no control messages are supported.
fn msghdr(msg: u64) -> Result<([u64; 7], Vec<[u64; 2]>), i64> {
    let m: [u64; 7] = get(msg)?;
    let iovs = (0..m[3].min(1024)).map(|i| get::<[u64; 2]>(m[2] + i * 16)).collect::<Result<Vec<_>, _>>()?;
    Ok((m, iovs))
}

pub fn sendmsg(fd: u64, msg: u64, flags: u64) -> R {
    let (m, iovs) = msghdr(msg)?;
    let to = if m[0] != 0 { Some(sockaddr(m[0], m[1] & 0xFFFF_FFFF)?) } else { None };
    let mut data = Vec::new();
    for v in &iovs {
        data.extend_from_slice(ubuf(v[0], v[1])?);
    }
    let f = fd_get(fd)?;
    send(&f, &data, to, flags)
}

pub fn recvmsg(fd: u64, msg: u64, flags: u64) -> R {
    let (m, iovs) = msghdr(msg)?;
    let total: u64 = iovs.iter().map(|v| v[1]).sum();
    let mut buf = alloc::vec![0u8; total.min(1 << 20) as usize];
    let f = fd_get(fd)?;
    let (n, from) = recv(&f, &mut buf, flags)?;
    let mut off = 0usize;
    for v in &iovs {
        if off >= n as usize {
            break;
        }
        let k = (v[1] as usize).min(n as usize - off);
        ubuf_mut(v[0], k as u64)?.copy_from_slice(&buf[off..off + k]);
        off += k;
    }
    if m[0] != 0 {
        match from {
            Some((a, p)) => put_sockaddr(m[0], msg + 8, a, p)?,
            None => put(msg + 8, 0u32)?,
        }
    }
    put(msg + 40, 0u64)?; // msg_controllen: no control messages
    put(msg + 48, 0u32)?; // msg_flags
    Ok(n)
}

/// ioctl on a socket (review N2): FIONREAD (bytes readable now: TCP the
/// receive queue, UDP the size of the next datagram) and FIONBIO.
pub fn ioctl(f: &FdRef, req: u64, arg: u64) -> R {
    match req {
        0x541B => {
            let n = match &*f.lock() {
                Fd::Tcp(t) => match &t.state {
                    TcpState::Conn(s) => s.recv_queue(),
                    _ => 0,
                },
                Fd::Udp(u) => u.sock.as_ref().map_or(0, |s| s.next_len()),
                _ => return Err(ENOTSOCK),
            };
            put(arg, n.min(i32::MAX as usize) as i32).map(|_| 0)
        }
        0x5421 => {
            let on: i32 = get(arg)?;
            set_nonblock(f, on != 0);
            Ok(0)
        }
        _ => Err(ENOTTY),
    }
}
