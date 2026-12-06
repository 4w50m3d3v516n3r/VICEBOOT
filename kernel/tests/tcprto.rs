//! TCP retransmission timeout (review N8, ADR 0029). The kernel's smoltcp is
//! the published 0.14.0 with one constant changed (kernel/vendor/README.md):
//! a lost segment is sent again after 200 ms, Linux's minimum, instead of
//! smoltcp's 1 s, and the timer still doubles for the next loss.
//!
//! No NIC: a client and a server socket on one smoltcp interface, joined by
//! an in-memory Ethernet loopback that drops chosen frames, driven by a
//! simulated clock in 1 ms steps, so the times are exact and the test does
//! not depend on the machine. With smoltcp's own minimum the gaps are
//! [1000] and [1000, 2000].

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use kernel::kprintln;
use smoltcp::iface::{Config, Interface, SocketSet};
use smoltcp::phy::{self, ChecksumCapabilities, Device, DeviceCapabilities, Medium};
use smoltcp::socket::tcp;
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, EthernetFrame, EthernetProtocol, IpAddress, IpCidr, IpProtocol, Ipv4Packet, TcpPacket};

kernel::test_entry!(test_main);

const SERVER_PORT: u16 = 7000;
const CLIENT_PORT: u16 = 49_152;

/// Ethernet loopback. Once `armed`, it notes the time of every client
/// segment that carries data and drops the first `drop` of them.
struct Lossy {
    queue: VecDeque<Vec<u8>>,
    now_ms: i64,
    armed: bool,
    drop: u32,
    sent_ms: Vec<i64>,
}

/// A TCP segment from the client with payload (not a pure ACK).
fn client_data(frame: &[u8]) -> bool {
    let Ok(eth) = EthernetFrame::new_checked(frame) else { return false };
    if eth.ethertype() != EthernetProtocol::Ipv4 {
        return false;
    }
    let Ok(ip) = Ipv4Packet::new_checked(eth.payload()) else { return false };
    if ip.next_header() != IpProtocol::Tcp {
        return false;
    }
    let Ok(tcp) = TcpPacket::new_checked(ip.payload()) else { return false };
    tcp.src_port() == CLIENT_PORT && !tcp.payload().is_empty()
}

struct Rx(Vec<u8>);

impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

struct Tx<'a>(&'a mut Lossy);

impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = vec![0; len];
        let r = f(&mut frame);
        let d = self.0;
        if d.armed && client_data(&frame) {
            d.sent_ms.push(d.now_ms);
            if d.drop > 0 {
                d.drop -= 1;
                return r;
            }
        }
        d.queue.push_back(frame);
        r
    }
}

impl Device for Lossy {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        let frame = self.queue.pop_front()?;
        Some((Rx(frame), Tx(self)))
    }

    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(self))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1514;
        c.checksum = ChecksumCapabilities::ignored();
        c
    }
}

/// Connects, sends "first" (not dropped, gives the RTT estimate a sample),
/// then sends "second" with its first `drop` transmissions lost. Returns the
/// gaps in ms between the transmissions of "second".
fn retransmit_gaps(drop: u32) -> Vec<i64> {
    let mut dev = Lossy { queue: VecDeque::new(), now_ms: 0, armed: false, drop: 0, sent_ms: Vec::new() };
    let mut iface = Interface::new(Config::new(EthernetAddress([2, 0, 0, 0, 0, 1]).into()), &mut dev, Instant::from_millis(0));
    iface.update_ip_addrs(|a| a.push(IpCidr::new(IpAddress::v4(127, 0, 0, 1), 8)).unwrap());
    let buf = || tcp::SocketBuffer::new(vec![0u8; 4096]);
    let mut sockets = SocketSet::new(vec![]);
    let mut server = tcp::Socket::new(buf(), buf());
    server.listen(SERVER_PORT).unwrap();
    let server = sockets.add(server);
    let client = sockets.add(tcp::Socket::new(buf(), buf()));
    sockets.get_mut::<tcp::Socket>(client).connect(iface.context(), (IpAddress::v4(127, 0, 0, 1), SERVER_PORT), CLIENT_PORT).unwrap();

    let mut got = Vec::new();
    let (mut sent_first, mut sent_second) = (false, false);
    for ms in 0..10_000 {
        dev.now_ms = ms;
        iface.poll(Instant::from_millis(ms), &mut dev, &mut sockets);
        let s = sockets.get_mut::<tcp::Socket>(server);
        if s.can_recv() {
            s.recv(|b| {
                got.extend_from_slice(b);
                (b.len(), ())
            })
            .unwrap();
        }
        if got == b"firstsecond" {
            kprintln!("tcprto: {drop} lost: \"second\" sent at {:?} ms, delivered at {ms} ms", dev.sent_ms);
            return dev.sent_ms.windows(2).map(|w| w[1] - w[0]).collect();
        }
        let c = sockets.get_mut::<tcp::Socket>(client);
        if !sent_first && c.may_send() {
            c.send_slice(b"first").unwrap();
            sent_first = true;
        } else if sent_first && !sent_second && got == b"first" && c.send_queue() == 0 {
            // "first" is acknowledged: the estimate has its samples.
            dev.armed = true;
            dev.drop = drop;
            c.send_slice(b"second").unwrap();
            sent_second = true;
        }
    }
    panic!("\"second\" not delivered in 10 s (got {got:?}, sent at {:?} ms)", dev.sent_ms);
}

#[test_case]
fn one_lost_segment_is_resent_after_200_ms() {
    let gaps = retransmit_gaps(1);
    kprintln!("tcprto: gaps {gaps:?} ms (smoltcp's own minimum: [1000])");
    assert_eq!(gaps, [200]);
}

#[test_case]
fn the_timer_still_doubles_after_a_second_loss() {
    let gaps = retransmit_gaps(2);
    kprintln!("tcprto: gaps {gaps:?} ms (smoltcp's own minimum: [1000, 2000])");
    assert_eq!(gaps, [200, 400]);
}
