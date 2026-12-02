//! The IP stack: smoltcp (0BSD) on one Ethernet device (Phase 7, ADR 0016).
//!
//! - Address: DHCP by default; `net=static:A.B.C.D/P,G.G.G.G[,D.D.D.D[,…]]`
//!   (address/prefix, gateway, DNS servers) on the kernel
//!   command line sets a static address (the settings UI writes it in Phase 10).
//! - Polled from the 1 kHz timer tick (`try_lock`, never waits) and by every
//!   socket call, so traffic moves even while a program busy-waits.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{self, Device, DeviceCapabilities, Medium};
use smoltcp::socket::dhcpv4;
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpCidr, Ipv4Address, Ipv4Cidr};
use spin::Mutex;

use super::{MTU_FRAME, NetDevice};
use crate::{kprintln, time};

struct Phy {
    dev: Arc<dyn NetDevice>,
    rx: Vec<u8>,
    tx_errors: u64,
}

struct Rx<'a>(&'a [u8]);
struct Tx<'a> {
    dev: &'a Arc<dyn NetDevice>,
    errors: &'a mut u64,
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
        if self.dev.send(&buf[..len]).is_err() {
            *self.errors += 1;
        }
        r
    }
}

impl Device for Phy {
    type RxToken<'a> = Rx<'a>;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _t: Instant) -> Option<(Rx<'_>, Tx<'_>)> {
        let n = self.dev.recv(&mut self.rx)?;
        Some((Rx(&self.rx[..n]), Tx { dev: &self.dev, errors: &mut self.tx_errors }))
    }

    fn transmit(&mut self, _t: Instant) -> Option<Tx<'_>> {
        Some(Tx { dev: &self.dev, errors: &mut self.tx_errors })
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
}

static STACK: Mutex<Option<Stack>> = Mutex::new(None);

pub fn now() -> Instant {
    Instant::from_millis((time::now_ns() / 1_000_000) as i64)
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
    fn poll(&mut self) {
        let t = now();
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
                kprintln!("net: dhcp lease {addr} gateway {router:?} dns {:?}", self.config.dns);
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
                kprintln!("net: dhcp lease lost");
            }
            None => {}
        }
    }
}

pub fn init() {
    let devs = super::devices();
    let Some(dev) = devs.iter().find(|d| d.link_up()).or(devs.first()).cloned() else { return };
    let mac = dev.mac();
    let mut phy = Phy { dev: dev.clone(), rx: vec![0u8; 2048], tx_errors: 0 };
    let mut cfg = Config::new(HardwareAddress::Ethernet(EthernetAddress(mac)));
    cfg.random_seed = time::rdtsc() ^ u64::from_le_bytes([mac[0], mac[1], mac[2], mac[3], mac[4], mac[5], 0x56, 0x42]);
    let iface = Interface::new(cfg, &mut phy, now());
    let mut st = Stack {
        iface,
        sockets: SocketSet::new(Vec::new()),
        phy,
        dhcp: None,
        config: NetConfig { device: dev.name().into(), ..Default::default() },
    };
    match static_from_cmdline() {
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
            st.dhcp = Some(st.sockets.add(dhcpv4::Socket::new()));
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
}
