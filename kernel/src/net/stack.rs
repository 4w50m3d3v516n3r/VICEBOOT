//! The IP stack: smoltcp (0BSD) on one Ethernet device (Phase 7, ADR 0016).
//!
//! - Address: DHCP by default; `net=static:A.B.C.D/P,G.G.G.G[,D.D.D.D[,…]]`
//!   (address/prefix, gateway, DNS servers) on the kernel
//!   command line sets a static address (the settings UI writes it in Phase 10).
//! - Polled from the 1 kHz timer tick (`try_lock`, never waits) and by every
//!   socket call, so traffic moves even while a program busy-waits.
//! - Fast DHCP (ADR 0025): DISCOVER again every 2 s (smoltcp's default is
//!   10 s, and the first one usually goes out before the link is up); the
//!   link is watched, and when it comes up without a lease DHCP starts over
//!   at once. If the chosen device has no link but another one has, the
//!   stack moves to that one (several network chips, cable in the other).

use alloc::string::String;
use alloc::collections::{BTreeMap, VecDeque};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{self, Device, DeviceCapabilities, Medium};
use smoltcp::socket::dhcpv4;
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpCidr, Ipv4Address, Ipv4Cidr};
use spin::Mutex;

use super::{MTU_FRAME, NetDevice, NetError};
use crate::{kprintln, time};

struct Phy {
    dev: Arc<dyn NetDevice>,
    rx: Vec<u8>,
    rx_frames: u64,
    tx: TxSide,
}

/// Transmit side (review N1): frames the device refused with `Busy` wait in
/// `queue` and go out in order at the next poll; smoltcp gets no transmit
/// token while the queue is at `TXQ_SOFT`, so it keeps data in its sockets
/// instead of losing it.
struct TxSide {
    queue: VecDeque<Vec<u8>>,
    errors: u64,
    sent: u64,
    /// Frames that had to wait, and frames lost because the queue was full.
    queued: u64,
    dropped: u64,
    /// `test.net.txbusy=N`: every Nth send attempt is refused (tests).
    inject_every: u64,
    attempts: u64,
}

/// No new transmit token from this many waiting frames on; drop beyond
/// `TXQ_HARD` (replies smoltcp makes while receiving).
const TXQ_SOFT: usize = 64;
const TXQ_HARD: usize = 128;

impl TxSide {
    fn new() -> TxSide {
        let inject_every = crate::boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("test.net.txbusy=")).and_then(|n| n.parse().ok()).unwrap_or(0);
        TxSide { queue: VecDeque::new(), errors: 0, sent: 0, queued: 0, dropped: 0, inject_every, attempts: 0 }
    }

    fn try_send(&mut self, dev: &Arc<dyn NetDevice>, frame: &[u8]) -> Result<(), NetError> {
        self.attempts += 1;
        if self.inject_every > 0 && self.attempts % self.inject_every == 0 {
            return Err(NetError::Busy);
        }
        dev.send(frame)
    }

    /// Sends waiting frames in order until the device is busy.
    fn flush(&mut self, dev: &Arc<dyn NetDevice>) {
        while let Some(f) = self.queue.pop_front() {
            match self.try_send(dev, &f) {
                Ok(()) => {}
                Err(NetError::Busy) => {
                    self.queue.push_front(f);
                    return;
                }
                Err(_) => self.errors += 1,
            }
        }
    }

    /// A new frame from smoltcp: behind waiting ones, or straight out.
    fn push(&mut self, dev: &Arc<dyn NetDevice>, frame: &[u8]) {
        if self.queue.is_empty() {
            match self.try_send(dev, frame) {
                Ok(()) => return,
                Err(NetError::Busy) => {}
                Err(_) => {
                    self.errors += 1;
                    return;
                }
            }
        }
        if self.queue.len() >= TXQ_HARD {
            self.dropped += 1;
            return;
        }
        self.queued += 1;
        self.queue.push_back(frame.to_vec());
    }
}

struct Rx<'a>(&'a [u8]);
struct Tx<'a> {
    dev: &'a Arc<dyn NetDevice>,
    side: &'a mut TxSide,
}

/// Frames whose headers go into the log at start (ADR 0025: what arrives,
/// what leaves, e.g. whether the DHCP server answers at all).
const LOG_RX_FRAMES: u64 = 32;

/// Per TCP connection (peer address, peer port, local port): did the peer's
/// last segment carry RST, and when it came (ms). `tcp.rs` uses it to tell
/// a refused or reset connection from one that timed out (review N3).
static TCP_SEEN: Mutex<BTreeMap<(u32, u16, u16), (bool, u64)>> = Mutex::new(BTreeMap::new());

fn note_tcp_segment(f: &[u8]) {
    if f.len() < 34 || f[12..14] != [0x08, 0x00] || f[14] >> 4 != 4 || f[23] != 6 {
        return;
    }
    let t = 14 + (f[14] & 0x0F) as usize * 4;
    if f.len() < t + 14 {
        return;
    }
    let key = (u32::from_be_bytes([f[26], f[27], f[28], f[29]]), u16::from_be_bytes([f[t], f[t + 1]]), u16::from_be_bytes([f[t + 2], f[t + 3]]));
    let rst = f[t + 13] & 0x04 != 0;
    let now = now_ms();
    let mut m = TCP_SEEN.lock();
    if m.len() >= 512 {
        m.retain(|_, v| now.saturating_sub(v.1) < 600_000);
        if m.len() >= 512 {
            m.clear();
        }
    }
    m.insert(key, (rst, now));
}

/// The peer's last segment on this connection: (it was a reset, when it came
/// in ms of `time::now_ns`). `None`: nothing seen from it.
pub fn tcp_peer_last(peer: Ipv4Address, peer_port: u16, local_port: u16) -> Option<(bool, u64)> {
    // Interrupts off: the receive path in a tick on this CPU takes it too.
    crate::memory::critical(|| TCP_SEEN.lock().get(&(u32::from_be_bytes(peer.octets()), peer_port, local_port)).copied())
}

/// Tests only: drop every received frame while on (a peer that went silent
/// without FIN or RST). Counts what it dropped.
static BLACKHOLE: AtomicBool = AtomicBool::new(false);
static BLACKHOLED: AtomicU64 = AtomicU64::new(0);

pub fn test_blackhole(on: bool) -> u64 {
    BLACKHOLE.store(on, Ordering::SeqCst);
    BLACKHOLED.load(Ordering::SeqCst)
}
const LOG_TX_FRAMES: u64 = 16;

/// One line about an Ethernet frame: addresses, type, and for IPv4 the
/// protocol, addresses and UDP/TCP ports; for ARP the operation.
pub fn describe_frame(f: &[u8]) -> String {
    use core::fmt::Write;
    let mut s = String::new();
    if f.len() < 14 {
        let _ = write!(s, "short frame ({} bytes)", f.len());
        return s;
    }
    let mac = |m: &[u8]| alloc::format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]);
    let ty = u16::from_be_bytes([f[12], f[13]]);
    let _ = write!(s, "{} -> {} type {ty:#06x} len {}", mac(&f[6..12]), mac(&f[0..6]), f.len());
    let p = &f[14..];
    match ty {
        0x0800 if p.len() >= 20 => {
            let ihl = (p[0] & 0x0F) as usize * 4;
            let ip = |o: usize| alloc::format!("{}.{}.{}.{}", p[o], p[o + 1], p[o + 2], p[o + 3]);
            let _ = write!(s, ": IPv4 proto {} {} -> {}", p[9], ip(12), ip(16));
            if (p[9] == 17 || p[9] == 6) && p.len() >= ihl + 4 {
                let _ = write!(s, " ports {} -> {}", u16::from_be_bytes([p[ihl], p[ihl + 1]]), u16::from_be_bytes([p[ihl + 2], p[ihl + 3]]));
                // DHCP: message type (option 53) after the 240-byte header.
                if p[9] == 17 && p.len() >= ihl + 8 + 240 {
                    let mut o = ihl + 8 + 240;
                    while o + 2 <= p.len() && p[o] != 255 {
                        if p[o] == 0 {
                            o += 1;
                            continue;
                        }
                        if p[o] == 53 && o + 2 < p.len() {
                            let _ = write!(s, " DHCP type {}", p[o + 2]);
                            break;
                        }
                        o += 2 + p[o + 1] as usize;
                    }
                }
            }
        }
        0x0806 if p.len() >= 28 => {
            let _ = write!(s, ": ARP op {} {}.{}.{}.{} -> {}.{}.{}.{}", u16::from_be_bytes([p[6], p[7]]), p[14], p[15], p[16], p[17], p[24], p[25], p[26], p[27]);
        }
        _ => {}
    }
    s
}

impl phy::RxToken for Rx<'_> {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(self.0)
    }
}

impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut buf = [0u8; MTU_FRAME];
        let r = f(&mut buf[..len]);
        self.side.sent += 1;
        if self.side.sent <= LOG_TX_FRAMES {
            kprintln!("net.tx {}: {}", self.side.sent, describe_frame(&buf[..len]));
        }
        self.side.push(self.dev, &buf[..len]);
        r
    }
}

impl Device for Phy {
    type RxToken<'a> = Rx<'a>;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _t: Instant) -> Option<(Rx<'_>, Tx<'_>)> {
        // Frames of the receive test (`rxtest`) are counted and taken out.
        let n = loop {
            let n = self.dev.recv(&mut self.rx)?;
            self.rx_frames += 1;
            if BLACKHOLE.load(Ordering::Relaxed) {
                BLACKHOLED.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            if !super::rxtest::frame(&self.rx[..n], now_ms()) {
                break n;
            }
        };
        note_tcp_segment(&self.rx[..n]);
        if self.rx_frames <= LOG_RX_FRAMES {
            kprintln!("net.rx {} at {} ms: {}", self.rx_frames, now_ms(), describe_frame(&self.rx[..n]));
        }
        Some((Rx(&self.rx[..n]), Tx { dev: &self.dev, side: &mut self.tx }))
    }

    fn transmit(&mut self, _t: Instant) -> Option<Tx<'_>> {
        self.tx.flush(&self.dev);
        if self.tx.queue.len() >= TXQ_SOFT {
            return None;
        }
        Some(Tx { dev: &self.dev, side: &mut self.tx })
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = MTU_FRAME;
        c
    }
}

/// The current IP configuration.
#[derive(Clone, Debug, Default)]
pub struct NetConfig {
    pub device: String,
    pub address: Option<Ipv4Cidr>,
    pub gateway: Option<Ipv4Address>,
    pub dns: Vec<Ipv4Address>,
    /// "dhcp" or "static".
    pub source: &'static str,
    /// When the address arrived (ms since boot).
    pub configured_ms: Option<u64>,
}

pub struct Stack {
    pub(super) iface: Interface,
    pub(super) sockets: SocketSet<'static>,
    phy: Phy,
    dhcp: Option<SocketHandle>,
    config: NetConfig,
    /// Link state at the last check, and when to check again (ms since boot).
    link: bool,
    /// The device's restart count at the last check (`NetDevice::restarts`).
    restarts: u32,
    next_link_check: u64,
    /// Since when (ms) the device has had no link (or was stopped); review N4.
    down_since: Option<u64>,
}

/// How often the link is looked at (a register read per device).
const LINK_CHECK_MS: u64 = 100;

/// A link down this long (or a stopped device) loses its DHCP address, and
/// the stack moves to another device with link (review N4). Shorter outages
/// (a cable reseated, a driver restart) keep it.
const LINK_GRACE_MS: u64 = 5000;

/// The stack's clock (ms is all smoltcp needs): `fast_now_ns`, which is
/// the TSC when it is trusted and otherwise kept by CPU 0's tick, so a poll
/// does not read the PM timer (a VM exit each) several times (review M1).
fn now_ms() -> u64 {
    time::fast_now_ns() / 1_000_000
}

fn dhcp_socket() -> dhcpv4::Socket<'static> {
    let mut s = dhcpv4::Socket::new();
    let mut rc = dhcpv4::RetryConfig::default();
    // RFC 2131 suggests ~4 s, randomized; a home router answers in
    // milliseconds, and a DISCOVER lost while the link came up shouldn't
    // cost 10 s.
    rc.discover_timeout = smoltcp::time::Duration::from_secs(2);
    rc.initial_request_timeout = smoltcp::time::Duration::from_secs(2);
    s.set_retry_config(rc);
    s
}

static STACK: Mutex<Option<Stack>> = Mutex::new(None);

pub fn now() -> Instant {
    Instant::from_millis(now_ms() as i64)
}

/// `net=static:A.B.C.D/P,G.G.G.G[,D.D.D.D…]` from the kernel command line:
/// address/prefix, gateway, DNS servers (None if malformed).
fn static_from_cmdline() -> Option<(Ipv4Cidr, Option<Ipv4Address>, Vec<Ipv4Address>)> {
    parse_static(crate::boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("net=static:"))?)
}

pub fn parse_static(arg: &str) -> Option<(Ipv4Cidr, Option<Ipv4Address>, Vec<Ipv4Address>)> {
    let mut parts = arg.split(',');
    let (ip, prefix) = parts.next()?.split_once('/')?;
    let ip: Ipv4Address = ip.parse().ok()?;
    let prefix: u8 = prefix.parse().ok().filter(|&p| p <= 32)?;
    let gw = match parts.next() {
        Some(g) => Some(g.parse().ok()?),
        None => None,
    };
    let mut dns = Vec::new();
    for d in parts {
        dns.push(d.parse().ok()?);
    }
    Some((Ipv4Cidr::new(ip, prefix), gw, dns))
}

impl Stack {
    /// Link changes (every LINK_CHECK_MS): restart DHCP when the link comes
    /// up without a lease; move to another device that has a link if ours
    /// has none and no address.
    fn watch_link(&mut self) {
        let ms = now_ms();
        if ms < self.next_link_check {
            return;
        }
        self.next_link_check = ms + LINK_CHECK_MS;
        // The driver restarted the chip on its own (r8169, ADR 0025 addendum
        // 11): without an address, DHCP starts over at once.
        let restarts = self.phy.dev.restarts();
        if restarts != self.restarts {
            self.restarts = restarts;
            kprintln!("net: {} restarted by its driver ({restarts} so far) at {ms} ms{}", self.phy.dev.name(), if self.config.address.is_none() { ", DHCP starts over" } else { "" });
            if self.config.address.is_none()
                && let Some(h) = self.dhcp
            {
                self.sockets.get_mut::<dhcpv4::Socket>(h).reset();
            }
        }
        let up = self.phy.dev.link_up();
        // Review N4: a link that stays down (a stopped device reports no
        // link) loses its DHCP address: sockets and the WiC64 stop seeing
        // it, new connections fail at once, DHCP starts over.
        if up {
            self.down_since = None;
        } else if self.down_since.is_none() {
            self.down_since = Some(ms);
        }
        let down_long = self.down_since.is_some_and(|t| ms - t >= LINK_GRACE_MS);
        if down_long && self.config.source == "dhcp" && self.config.address.is_some() {
            self.forget_lease(&alloc::format!("{} has had no link for {} ms", self.phy.dev.name(), ms - self.down_since.unwrap_or(ms)));
        }
        if !up && (self.config.address.is_none() || down_long) {
            let other = super::devices().into_iter().find(|d| !Arc::ptr_eq(d, &self.phy.dev) && d.link_up());
            if let Some(d) = other {
                kprintln!("net: {} has no link, {} has: switching at {ms} ms", self.phy.dev.name(), d.name());
                self.iface.set_hardware_addr(HardwareAddress::Ethernet(EthernetAddress(d.mac())));
                // A static address moves with the stack to the new device.
                if self.config.source != "static" {
                    self.iface.update_ip_addrs(|a| a.clear());
                    self.iface.routes_mut().remove_default_ipv4_route();
                }
                self.down_since = None;
                self.config.device = d.name().into();
                self.restarts = d.restarts();
                self.phy.dev = d;
                // Frames for the old device (its MAC address) are dropped.
                self.phy.tx.dropped += self.phy.tx.queue.len() as u64;
                self.phy.tx.queue.clear();
                self.link = false;
                self.next_link_check = ms; // look at the new device's link now
                return;
            }
        }
        if up != self.link {
            self.link = up;
            kprintln!("net: {} link {} at {ms} ms", self.phy.dev.name(), if up { "up" } else { "down" });
            crate::logsave::request();
            if up
                && self.config.address.is_none()
                && let Some(h) = self.dhcp
            {
                self.sockets.get_mut::<dhcpv4::Socket>(h).reset();
            }
        }
    }

    /// Drops the DHCP address and default route and starts DHCP over.
    fn forget_lease(&mut self, why: &str) {
        let old = self.config.address;
        self.iface.update_ip_addrs(|a| a.clear());
        self.iface.routes_mut().remove_default_ipv4_route();
        self.config.address = None;
        self.config.gateway = None;
        self.config.dns.clear();
        self.config.configured_ms = None;
        if let Some(h) = self.dhcp {
            self.sockets.get_mut::<dhcpv4::Socket>(h).reset();
        }
        kprintln!("net: address {} dropped at {} ms: {why}", old.map_or("-".into(), |a| alloc::format!("{a}")), now_ms());
        crate::logsave::request();
    }

    fn poll(&mut self) {
        self.watch_link();
        let t = now();
        self.phy.tx.flush(&self.phy.dev);
        self.iface.poll(t, &mut self.phy, &mut self.sockets);
        let Some(h) = self.dhcp else { return };
        let event = self.sockets.get_mut::<dhcpv4::Socket>(h).poll();
        match event {
            Some(dhcpv4::Event::Configured(c)) => {
                let (addr, router, dns) = (c.address, c.router, c.dns_servers.iter().copied().collect::<Vec<_>>());
                self.iface.update_ip_addrs(|a| {
                    a.clear();
                    let _ = a.push(IpCidr::Ipv4(addr));
                });
                match router {
                    Some(r) => {
                        let _ = self.iface.routes_mut().add_default_ipv4_route(r);
                    }
                    None => {
                        self.iface.routes_mut().remove_default_ipv4_route();
                    }
                }
                self.config.address = Some(addr);
                self.config.gateway = router;
                self.config.dns = dns;
                self.config.configured_ms = Some(time::now_ns() / 1_000_000);
                kprintln!("net: dhcp lease {addr} gateway {router:?} dns {:?} at {} ms on {}", self.config.dns, now_ms(), self.config.device);
                crate::logsave::request();
            }
            Some(dhcpv4::Event::Deconfigured) => {
                // smoltcp also reports this once at start, before any lease.
                if self.config.address.is_none() {
                    return;
                }
                self.iface.update_ip_addrs(|a| a.clear());
                self.iface.routes_mut().remove_default_ipv4_route();
                self.config.address = None;
                self.config.gateway = None;
                self.config.configured_ms = None;
                kprintln!("net: dhcp lease lost at {} ms", now_ms());
                crate::logsave::request();
            }
            None => {}
        }
    }
}

pub fn init() {
    let devs = super::devices();
    let Some(dev) = devs.iter().find(|d| d.link_up()).or(devs.first()).cloned() else { return };
    let mac = dev.mac();
    let mut phy = Phy { dev: dev.clone(), rx: vec![0u8; 2048], rx_frames: 0, tx: TxSide::new() };
    let mut cfg = Config::new(HardwareAddress::Ethernet(EthernetAddress(mac)));
    // TCP initial sequence numbers and DHCP ids come from this (review N6).
    cfg.random_seed = crate::random::u64();
    let iface = Interface::new(cfg, &mut phy, now());
    let mut st = Stack {
        iface,
        sockets: SocketSet::new(Vec::new()),
        phy,
        dhcp: None,
        config: NetConfig { device: dev.name().into(), ..Default::default() },
        link: false,
        down_since: None,
        restarts: 0,
        next_link_check: 0,
    };
    // `net=static:` on the command line, else /config/network.conf (the
    // settings menu), else DHCP.
    let setting = match static_from_cmdline() {
        Some(s) => {
            if crate::fs::read(super::netconf::PATH).is_ok() {
                kprintln!("net.conf: net=static: on the command line wins over {}", super::netconf::PATH);
            }
            Some(s)
        }
        None => match super::netconf::load() {
            Some(super::netconf::Setting::Static { address, gateway, dns }) => {
                kprintln!("net.conf: static {address} gateway {gateway:?} dns {dns:?} from {}", super::netconf::PATH);
                Some((address, gateway, dns))
            }
            Some(super::netconf::Setting::Dhcp) => {
                kprintln!("net.conf: DHCP from {}", super::netconf::PATH);
                None
            }
            None => None,
        },
    };
    match setting {
        Some((addr, gw, dns)) => {
            st.iface.update_ip_addrs(|a| {
                let _ = a.push(IpCidr::Ipv4(addr));
            });
            if let Some(g) = gw {
                let _ = st.iface.routes_mut().add_default_ipv4_route(g);
            }
            st.config.address = Some(addr);
            st.config.gateway = gw;
            st.config.dns = dns;
            st.config.source = "static";
            st.config.configured_ms = Some(time::now_ns() / 1_000_000);
        }
        None => {
            st.dhcp = Some(st.sockets.add(dhcp_socket()));
            st.config.source = "dhcp";
        }
    }
    *STACK.lock() = Some(st);
}

pub fn poll_from_tick() {
    if let Some(mut g) = STACK.try_lock()
        && let Some(s) = g.as_mut()
    {
        s.poll();
    }
    // Outside the stack lock: the test report takes it (net::report).
    super::rxtest::poll(now_ms());
}

/// Runs `f` on the stack, polling before and after (so data moves at once).
pub fn with<R>(f: impl FnOnce(&mut Stack) -> R) -> Option<R> {
    let mut g = STACK.lock();
    let s = g.as_mut()?;
    s.poll();
    let r = f(s);
    s.poll();
    Some(r)
}

/// Runs `f` on the stack without polling: for questions about state
/// (readiness, addresses). The 1 kHz tick and every data call keep the
/// state current; two full polls per question made poll/select loops slow.
pub fn peek<R>(f: impl FnOnce(&mut Stack) -> R) -> Option<R> {
    let mut g = STACK.lock();
    let s = g.as_mut()?;
    Some(f(s))
}

/// The interface's IPv4 address, once configured (DHCP or static).
pub fn ipv4_addr() -> Option<Ipv4Address> {
    peek(|s| s.iface.ipv4_addr()).flatten()
}

pub fn config() -> Option<NetConfig> {
    with(|s| s.config.clone())
}

pub fn report() {
    match config() {
        None => kprintln!("net.ip: none (no network device)"),
        Some(c) => match c.address {
            Some(a) => kprintln!("net.ip: {} {a} via {:?} ({})", c.device, c.gateway, c.source),
            None => kprintln!("net.ip: {} waiting for DHCP", c.device),
        },
    }
    if let Some((rx, tx, err, q, link)) = peek(|s| (s.phy.rx_frames, s.phy.tx.sent, s.phy.tx.errors, (s.phy.tx.queued, s.phy.tx.dropped, s.phy.tx.queue.len()), s.link)) {
        kprintln!(
            "net.stack: frames in {rx} out {tx} (send errors {err}; waited for the device {}, dropped {}, waiting now {}), link {} at {} ms",
            q.0,
            q.1,
            q.2,
            if link { "up" } else { "down" },
            now_ms()
        );
    }
}

/// (frames sent, frames that waited for the device, frames dropped): review N1.
pub fn tx_counters() -> Option<(u64, u64, u64)> {
    peek(|s| (s.phy.tx.sent, s.phy.tx.queued, s.phy.tx.dropped))
}
