//! Socket programs in ring 3 (Phase 8b). `/bin/nettests/*` run with the
//! host side reachable at 10.0.2.2 (QEMU user NAT; xtask/src/sockhost.rs)
//! and must print exactly what they printed on Linux against the same host
//! side on localhost.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use kernel::{fs, kprintln, net, time, user};

kernel::test_entry!(test_main);

/// xtask/src/sockhost.rs
const TCP_ECHO: &str = "47011";
const UDP_ECHO: &str = "47012";
const LISTEN: &str = "7070";

#[test_case]
fn socket_programs_behave_as_on_linux() {
    let end = time::now_ns() + 10_000_000_000;
    while net::stack::config().is_none_or(|c| c.address.is_none()) {
        assert!(time::now_ns() < end, "no network address");
        kernel::cpu::idle();
    }
    let mut names: Vec<String> = fs::read_dir("/bin/nettests").unwrap().into_iter().map(|e| e.name).filter(|n| !n.ends_with(".expected")).collect();
    names.sort();
    assert!(!names.is_empty());
    for name in names {
        let path = format!("/bin/nettests/{name}");
        let expected = String::from_utf8(fs::read(&format!("{path}.expected")).unwrap()).unwrap();
        let t0 = time::now_ns();
        let e = user::run(&path, &[&path, "10.0.2.2", TCP_ECHO, UDP_ECHO, LISTEN], &["VICEBOOT_TEST=1"]).unwrap();
        let got = format!("exit {}\n--- stdout\n{}--- stderr\n{}", e.code, e.output, e.errout);
        if got != expected {
            let (g, x): (Vec<&str>, Vec<&str>) = (got.lines().collect(), expected.lines().collect());
            let i = g.iter().zip(&x).position(|(a, b)| a != b).unwrap_or(g.len().min(x.len()));
            panic!("{name}: differs from Linux at line {}: got {:?}, want {:?}", i + 1, g.get(i), x.get(i));
        }
        kprintln!("user: {name}: same as on Linux ({} ms)", (time::now_ns() - t0) / 1_000_000);
    }
}

/// /etc/resolv.conf comes from the network configuration (DHCP here: QEMU's
/// DNS forwarder 10.0.2.3); /etc/hosts has localhost. Static configurations
/// may name DNS servers (`net=static:ADDR/P,GW,DNS…`).
#[test_case]
fn etc_resolv_conf_follows_the_network_configuration() {
    let end = time::now_ns() + 10_000_000_000;
    while net::stack::config().is_none_or(|c| c.address.is_none()) {
        assert!(time::now_ns() < end, "no network address");
        kernel::cpu::idle();
    }
    let r = String::from_utf8(fs::read("/etc/resolv.conf").expect("/etc/resolv.conf")).unwrap();
    assert!(r.lines().any(|l| l == "nameserver 10.0.2.3"), "resolv.conf:\n{r}");
    let h = String::from_utf8(fs::read("/etc/hosts").expect("/etc/hosts")).unwrap();
    assert!(h.contains("127.0.0.1\tlocalhost"), "hosts:\n{h}");
    let (a, gw, dns) = net::stack::parse_static("192.168.1.20/24,192.168.1.1,1.1.1.1,9.9.9.9").expect("parse");
    assert_eq!((format!("{a}"), gw.map(|g| format!("{g}"))), ("192.168.1.20/24".into(), Some("192.168.1.1".into())));
    assert_eq!(dns.iter().map(|d| format!("{d}")).collect::<Vec<_>>(), ["1.1.1.1", "9.9.9.9"]);
    assert!(net::stack::parse_static("192.168.1.20/24,192.168.1.1,nonsense").is_none());
    kprintln!("user: /etc/resolv.conf from DHCP, static DNS servers parsed");
}

/// (Named to run after `socket_programs_...`: under an earlier name it ran
/// first, before any traffic.)
/// Review N1: frames the device refuses (`Busy`) wait in the stack's queue
/// instead of being lost. With `test.net.txbusy=N` every Nth send attempt is
/// refused; the socket programs above must still behave as on Linux, and
/// nothing may have been dropped.
#[test_case]
fn tx_queue_refused_frames_wait_instead_of_being_lost() {
    let (sent, queued, dropped) = net::stack::tx_counters().expect("network stack");
    net::report();
    let injected = kernel::boot::info().cmdline.split_whitespace().any(|w| w.starts_with("test.net.txbusy="));
    assert_eq!(dropped, 0, "frames dropped from the transmit queue");
    if injected {
        assert!(queued > 0, "test.net.txbusy set, but no frame waited ({sent} sent)");
    }
    kprintln!("user: transmit queue: {sent} frames sent, {queued} waited for the device, {dropped} dropped{}", if injected { " (refusals injected)" } else { "" });
}

/// Review N3: a peer that goes silent (no FIN, no RST; here every received
/// frame is dropped) ends the connection after the timeout, as `TimedOut`,
/// reported once; a connect to a closed port is `Refused`. Needs a short
/// `test.net.tcptimeout=<ms>` (the default 120 s is too long for a test).
#[test_case]
fn tcp_dead_peer_times_out() {
    use kernel::net::tcp::{CloseCause, TcpError, TcpSocket, timeouts};
    use smoltcp::wire::Ipv4Address;
    if !kernel::boot::info().cmdline.contains("test.net.tcptimeout=") {
        kprintln!("user: dead peer: skipped (no test.net.tcptimeout)");
        return;
    }
    let wait = |ms: u64, cond: &mut dyn FnMut() -> bool| {
        let end = time::now_ns() + ms * 1_000_000;
        while !cond() {
            if time::now_ns() > end {
                return false;
            }
            kernel::cpu::idle();
        }
        true
    };
    assert!(wait(10_000, &mut || net::stack::config().is_some_and(|c| c.address.is_some())), "no network address");
    let host = Ipv4Address::new(10, 0, 2, 2);
    let timeout = timeouts().1.total_millis();

    let s = TcpSocket::connect(host, TCP_ECHO.parse().unwrap()).expect("connect");
    assert!(wait(5000, &mut || s.is_connected()), "no connection to the echo server");
    let mut sent = 0;
    assert!(wait(2000, &mut || {
        sent += s.send(&b"ping\n"[sent..]).unwrap_or(0);
        sent == 5
    }));
    let mut back = [0u8; 16];
    let mut n = 0;
    assert!(wait(5000, &mut || {
        n += s.recv(&mut back[n..]).unwrap_or(0);
        n >= 5
    }), "no echo");
    assert_eq!(s.close_cause(), None, "open connection has a close cause");
    // Idle but alive: keep-alive is answered, so 1.5 timeouts without data
    // must not end the connection.
    let idle = timeout * 3 / 2;
    assert!(!wait(idle, &mut || s.close_cause().is_some()), "idle connection with a live peer ended after {idle} ms: {:?}", s.close_cause());
    assert!(s.is_connected(), "idle connection not open after {idle} ms ({:?})", s.state());

    // The timeout counts from the peer's last segment (after the idle phase:
    // the last keep-alive answer), not from when the black hole starts.
    let local = s.local().expect("local endpoint").port;
    let peer_port: u16 = TCP_ECHO.parse().unwrap();
    let t0 = time::now_ns();
    let before = net::stack::test_blackhole(true);
    let closed = wait(timeout + 5000, &mut || s.close_cause().is_some());
    let end_ms = time::now_ns() / 1_000_000;
    let ms = end_ms - t0 / 1_000_000;
    let dropped = net::stack::test_blackhole(false) - before;
    assert!(closed, "connection still open {ms} ms after the peer went silent (timeout {timeout} ms, {dropped} frames dropped)");
    assert_eq!(s.close_cause(), Some(CloseCause::TimedOut));
    let (_, last) = net::stack::tcp_peer_last(host, peer_port, local).expect("no segment from the peer recorded");
    let silent = end_ms - last;
    assert!(silent + 100 >= timeout && silent <= timeout + 2000, "closed {silent} ms after the peer's last segment, timeout {timeout} ms");
    assert_eq!(s.take_error(), Some(CloseCause::TimedOut));
    assert_eq!(s.take_error(), None, "error reported twice");
    assert_eq!(s.recv(&mut back), Err(TcpError::Closed));

    // Nothing listens on the host's port 47099: slirp answers with RST.
    let r = TcpSocket::connect(host, 47099).expect("connect");
    assert!(wait(5000, &mut || r.failed()), "connect to a closed port did not fail");
    assert_eq!(r.close_cause(), Some(CloseCause::Refused));
    kprintln!("user: dead peer: idle {idle} ms still open; closed {silent} ms after the peer's last segment, {ms} ms into the silence (timeout {timeout} ms, {dropped} frames dropped); closed port: refused");
}
