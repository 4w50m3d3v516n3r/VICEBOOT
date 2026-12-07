//! Network tests (Phase 7). Run with a NIC on user-mode NAT (QEMU slirp,
//! VirtualBox NAT: both 10.0.2.0/24, gateway 10.0.2.2 = the host). xtask
//! runs the host side:
//! - a TCP server on the host's port 47007 (reached as 10.0.2.2:47007): the
//!   guest connects out, says hello, gets a nonce back;
//! - a TCP client that connects through a port forward to the guest's echo
//!   server on port 7 and checks that 64 KiB of random bytes come back intact.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::vec;

use kernel::net::{self, tcp::TcpSocket};
use kernel::{kprintln, time};
use smoltcp::wire::Ipv4Address;

kernel::test_entry!(test_main);

pub const HOST_PORT: u16 = 47007;
pub const HOST_UDP_PORT: u16 = 47008;
const ECHO_PORT: u16 = 7;

fn wait_until(ms: u64, mut cond: impl FnMut() -> bool) -> bool {
    let end = time::now_ns() + ms * 1_000_000;
    while time::now_ns() < end {
        if cond() {
            return true;
        }
        kernel::cpu::idle();
    }
    cond()
}

/// The tests run in name order: every test that needs an address waits for it.
fn wait_for_address() {
    assert!(wait_until(10_000, || net::stack::config().is_some_and(|c| c.address.is_some())), "no DHCP lease within 10 s");
}

#[test_case]
fn device_found_with_link() {
    let d = net::devices();
    assert!(!d.is_empty(), "no network device");
    let dev = &d[0];
    assert!(wait_until(3000, || dev.link_up()), "{}: no link", dev.name());
    let m = dev.mac();
    assert!(m[0] & 1 == 0 && m != [0; 6], "MAC {m:02x?} is not unicast");
    kprintln!("net: {} \"{}\" mac {} link up", dev.name(), dev.model(), net::mac_text(m));
}

#[test_case]
fn network_conf_is_parsed_or_rejected() {
    use kernel::net::netconf::{Setting, parse};
    let ip = Ipv4Address::new;
    let p = parse("# menu
MODE=static
address = 192.168.1.50/24
gateway=192.168.1.1
dns=192.168.1.1, 1.1.1.1
hostname=c64
").unwrap();
    assert_eq!(
        p.setting,
        Setting::Static {
            address: smoltcp::wire::Ipv4Cidr::new(ip(192, 168, 1, 50), 24),
            gateway: Some(ip(192, 168, 1, 1)),
            dns: alloc::vec![ip(192, 168, 1, 1), ip(1, 1, 1, 1)]
        }
    );
    assert_eq!(p.unknown, alloc::vec![alloc::string::String::from("hostname")]);
    // DHCP keeps the static values in the file without using them.
    assert_eq!(parse("mode=dhcp
address=10.0.0.9/8
").unwrap().setting, Setting::Dhcp);
    assert_eq!(
        parse("mode=static
address=10.0.0.9/8
gateway=
").unwrap().setting,
        Setting::Static { address: smoltcp::wire::Ipv4Cidr::new(ip(10, 0, 0, 9), 8), gateway: None, dns: alloc::vec![] }
    );
    for bad in ["", "address=10.0.0.9/8", "mode=auto", "mode=static", "mode=static
address=10.0.0.9", "mode=static
address=10.0.0.300/8", "mode=static
address=10.0.0.9/33", "mode=static
address=10.0.0.9/8
gateway=x", "mode=static
address=10.0.0.9/8
dns=1.1.1", "just text"] {
        assert!(parse(bad).is_err(), "accepted {bad:?}");
    }
    kprintln!("net: network.conf parser: 3 good files, 10 bad ones rejected");
}

#[test_case]
fn dhcp_lease() {
    wait_for_address();
    let c = net::stack::config().unwrap();
    let a = c.address.unwrap();
    kprintln!("net: address {a} ({}) gateway {:?} dns {:?} after {} ms", c.source, c.gateway, c.dns, c.configured_ms.unwrap_or(0));
    // `net=static:` on the command line (the static-IP case) instead of DHCP;
    // `test.net.want=` when /config/network.conf decides (netconf cases).
    let cmdline = &kernel::boot::info().cmdline;
    let want = match cmdline.split_whitespace().find_map(|w| w.strip_prefix("test.net.want=")) {
        Some(w) => w,
        None if cmdline.contains("net=static:") => "static",
        None => "dhcp",
    };
    assert_eq!(c.source, want);
    // QEMU slirp and VirtualBox NAT both hand out 10.0.2.15/24 via 10.0.2.2.
    assert_eq!(a.prefix_len(), 24);
    assert_eq!(a.address().octets()[..3], [10, 0, 2]);
    assert_eq!(c.gateway, Some(Ipv4Address::new(10, 0, 2, 2)));
}

#[test_case]
fn connects_out_to_the_host() {
    wait_for_address();
    let s = TcpSocket::connect(Ipv4Address::new(10, 0, 2, 2), HOST_PORT).expect("connect");
    assert!(wait_until(5000, || s.is_connected()), "no connection to 10.0.2.2:{HOST_PORT} ({:?})", s.state());
    let hello = b"VICEBOOT-HELLO\n";
    let mut sent = 0;
    assert!(wait_until(2000, || {
        sent += s.send(&hello[sent..]).unwrap_or(0);
        sent == hello.len()
    }));
    let mut reply = [0u8; 64];
    let mut n = 0;
    assert!(
        wait_until(5000, || {
            n += s.recv(&mut reply[n..]).unwrap_or(0);
            reply[..n].contains(&b'\n')
        }),
        "no reply from the host"
    );
    let line = core::str::from_utf8(&reply[..n]).unwrap_or("?").trim_end();
    assert!(line.starts_with("HOST "), "{line}");
    kprintln!("net: host replied: {line}");
    s.close();
}

#[test_case]
fn udp_round_trip_with_the_host() {
    wait_for_address();
    let s = net::udp::UdpSocket::bind(0).expect("bind");
    let mut buf = [0u8; 128];
    let mut got = None;
    // UDP may be lost: send again every 500 ms.
    for _ in 0..10 {
        let _ = s.send_to(b"VICEBOOT-UDP
", Ipv4Address::new(10, 0, 2, 2), HOST_UDP_PORT);
        if wait_until(500, || {
            got = s.recv_from(&mut buf).ok().flatten();
            got.is_some()
        }) {
            break;
        }
    }
    let (n, from, port) = got.expect("no UDP reply from the host");
    let line = core::str::from_utf8(&buf[..n]).unwrap_or("?").trim_end();
    assert!(line.starts_with("HOST-UDP "), "{line}");
    assert_eq!((from, port), (Ipv4Address::new(10, 0, 2, 2), HOST_UDP_PORT));
    kprintln!("net: host replied over UDP: {line} (local port {})", s.port);
}

#[test_case]
fn echo_server_for_the_host() {
    wait_for_address();
    let a = net::stack::config().unwrap().address.unwrap().address();
    let mut total = 0usize;
    let mut buf = vec![0u8; 8192];
    // Serve connections until one has echoed at least 64 KiB (xtask may probe
    // first; QEMU's forwarder accepts before the guest listens).
    let deadline = time::now_ns() + 40_000_000_000;
    kprintln!("VICEBOOT-NET-READY: echo on {a}:{ECHO_PORT}");
    while time::now_ns() < deadline {
        let s = TcpSocket::listen(ECHO_PORT).expect("listen");
        if !wait_until(20_000, || s.is_connected() || !s.is_active()) {
            continue;
        }
        let peer = s.remote();
        let mut n_conn = 0usize;
        loop {
            match s.recv(&mut buf) {
                Ok(0) => kernel::cpu::idle(),
                Ok(n) => {
                    let mut off = 0;
                    while off < n {
                        match s.send(&buf[off..n]) {
                            Ok(0) => kernel::cpu::idle(),
                            Ok(k) => off += k,
                            Err(_) => break,
                        }
                    }
                    n_conn += n;
                }
                Err(_) => break, // peer closed
            }
            if time::now_ns() > deadline {
                break;
            }
        }
        wait_until(2000, || s.send_queue() == 0);
        s.close();
        wait_until(500, || !s.is_active());
        kprintln!("net: echo session of {n_conn} bytes with {peer:?}");
        total = total.max(n_conn);
        if total >= 65536 {
            break;
        }
    }
    assert!(total >= 65536, "no echo session of 64 KiB (best {total} bytes)");
    kprintln!("net: echo test done");
}

/// Review M1: the network is polled on the I/O CPU (CPU 2 with QEMU's four
/// CPUs), not on CPU 0, and polling goes on.
#[test_case]
fn polled_on_the_io_cpu() {
    // `test.net.iocpu=99` (ktest-net-iocpu-fallback): no such CPU, CPU 0
    // takes over.
    let want = if net::io_cpu() < kernel::percpu::count() { net::io_cpu() } else { 0 };
    if kernel::percpu::count() >= 3 && !kernel::boot::info().cmdline.contains("test.net.iocpu=") {
        assert_eq!(want, 2);
    }
    let (_, before) = net::poll_stats();
    let t = time::now_ns();
    while time::now_ns() - t < 200_000_000 {
        kernel::cpu::idle();
    }
    let (cpu, after) = net::poll_stats();
    assert_eq!(cpu, Some(want), "network polled on CPU {cpu:?}, want {want}");
    assert!(after - before >= 100, "only {} polls in 200 ms", after - before);
    kprintln!("net: polled on CPU {want}, {} polls in 200 ms", after - before);
}

/// Review M3: without `r8169.diag` the Realtek driver checks only a 16-byte
/// 0xA5 head per receive buffer. It must still see a buffer the chip never
/// wrote (the automatic restart's trigger) and a zeroed one, and agree with
/// the full `classify` on those. (Pure logic: QEMU has no RTL8168.)
#[test_case]
fn r8169_head_check_agrees_with_the_full_check() {
    use kernel::net::r8169::{Class, classify, classify_head};
    let mac = [0x40, 0xc2, 0xba, 0xce, 0xdf, 0x77];
    let mut frame = vec![0u8; 64];
    frame[..6].copy_from_slice(&[0xff; 6]);
    frame[6..12].copy_from_slice(&[0x02, 0, 0, 0, 0, 1]);
    frame[12..14].copy_from_slice(&[0x08, 0x06]);
    frame[60..].copy_from_slice(&[1, 2, 3, 4]);
    let untouched = vec![0xA5u8; 346];
    let zeroed = vec![0u8; 64];
    // A head written, the rest still 0xA5 (what a partly written buffer
    // looks like without r8169.diag): the head check calls it intact.
    let mut head_only = vec![0xA5u8; 64];
    head_only[..16].copy_from_slice(&frame[..16]);
    for (name, data, full, head) in [
        ("frame", &frame, Class::Intact, Class::Intact),
        ("untouched", &untouched, Class::Untouched, Class::Untouched),
        ("zeroed", &zeroed, Class::Zeroed, Class::Zeroed),
        ("head only", &head_only, Class::Partial, Class::Intact),
    ] {
        assert_eq!(classify(data, mac), full, "{name}: classify");
        assert_eq!(classify_head(data), head, "{name}: classify_head");
    }
    assert_eq!(classify_head(&[0xA5; 8]), Class::Untouched, "short buffer");
}
