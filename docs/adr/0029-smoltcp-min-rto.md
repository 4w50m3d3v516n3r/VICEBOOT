# ADR 0029: smoltcp vendored with a 200 ms minimum retransmission timeout

Status: accepted, 2026-12-06 (review item N8, `docs/issues/network-wic64-review.md`; waited for
W1, ADR 0025 addendum 12).

## Context

smoltcp 0.14.0 rounds every TCP retransmission timeout (RTO) up to at least 1 s
(`RTTE_MIN_RTO = 1000` in `src/socket/tcp.rs`, following RFC 6298 (2.4), a SHOULD). It is a
constant: smoltcp has no setting for it. On a LAN the round trip is well below 1 ms, so every
lost segment stalls the connection for a full second: a WiC64 download, a ring-3 socket
program, the TCP echo in the tests. The QEMU suite shows it now and then (slirp drops one
packet of a new flow; PROGRESS.md "1 s retransmit").

Linux uses 200 ms (`TCP_RTO_MIN`, `HZ / 5`) and has done so for decades; most of the servers
the WiC64 talks to run it.

This waited for W1: while the RTL8168H lost frames, a shorter timeout would have hidden that
fault and not fixed it. With W1 fixed (ADR 0025 addendum 12, verified on LAPTOP-VEGA), losses are
rare again, and the change only removes needless waiting.

## Decision

1. `kernel/vendor/smoltcp-0.14.0/` is the published crate (`smoltcp-0.14.0.crate`, sha256
   `b6f8b28a…980f`), unpacked unchanged, used through `[patch.crates-io]` in
   `kernel/Cargo.toml`. `kernel/vendor/README.md` says how to check it against crates.io.
2. One change: `RTTE_MIN_RTO` is `200` (ms), with a comment naming this ADR. Everything else
   in RFC 6298 stays as smoltcp has it:
   - 1 s before the first RTT sample (the SYN);
   - doubling after each timeout (backoff);
   - at most 60 s.
3. Test: `ktest-tcprto` (BIOS + UEFI). It runs a client and a server socket on one smoltcp
   interface over an in-memory Ethernet loopback that drops chosen frames, with a simulated
   clock in 1 ms steps. So the times are exact and do not depend on the machine or a NIC.
   - One lost data segment must be resent 200 ms later.
   - Two lost transmissions must be resent after 200 ms, then 400 ms (backoff intact).
   - With smoltcp's own constant the same test gets 1000 and 1000, 2000 and fails; this was
     run once to prove the test can fail.

## Alternatives

- **Keep 1 s.** It is what RFC 6298 recommends, but it is tuned for the Internet of 2000, not a
  LAN, and Linux, the most common peer, does not follow it either.
- **A git fork of smoltcp** (`[patch.crates-io]` with `git = ...`): the build would depend on
  a repository outside this one, which also has to be kept. A copy in the repo builds offline
  and shows the one-line difference with `diff -r`.
- **A patch file applied by xtask at build time** (as for VICE): cargo resolves
  `[patch]` paths before xtask could prepare them, and a fresh clone would first need the
  original crate in the cargo cache. More moving parts for one constant.
- **Ask upstream for a setting** (for example `Socket::set_min_rto`): worth doing, but it
  would arrive in a later smoltcp, not 0.14. When it exists, the copy can go.

## Consequences

- One lost segment costs about 0.2 s instead of 1 s on the LAN.
- A peer that delays its ACKs (up to 200 ms on some systems) can cause a needless resend of
  one segment before the RTT estimate has learned the delay. That costs one duplicate segment;
  Linux has the same trade-off.
- Updating smoltcp now means unpacking the new crate into `kernel/vendor/`, making the same
  change, and running `ktest-tcprto`; `kernel/vendor/README.md` says how.

## Not verified

- On real hardware (LAPTOP-VEGA): no measurement of a real loss there yet; the QEMU suite and
  the simulated test cover the timer.
