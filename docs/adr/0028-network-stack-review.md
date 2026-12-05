# ADR 0028: Network stack fixes from the network/WiC64 review

Status: accepted, 2026-12-05 (`docs/issues/network-wic64-review.md`, section 3 onward). One section
per item, added as each is done; the RTL8168H items (W1, C1, C2) are in ADR 0025 addendum 11.

## N1: frames the device refuses wait instead of being lost

Before: `Tx::consume` handed every frame to `NetDevice::send` and only counted an error. smoltcp
believed the frame had left. A full send ring, or a ring lock held elsewhere (more likely once
networking moves off CPU 0, M1), lost ACKs, DNS queries and segments; TCP then waited for its
retransmission timeout (smoltcp: at least 1 s).

Decision: the stack's `Phy` keeps a transmit queue.
- A frame refused with `Busy` waits there.
- Waiting frames go out first, in order, at every poll and before every transmit token.
- `Device::transmit` gives smoltcp no token while 64 frames wait, so it keeps data in its
  sockets.
- Frames smoltcp makes while receiving (ACKs, ARP replies) can push the queue up to 128;
  beyond that they are dropped and counted.
- On a device switch, the waiting frames carry the old device's MAC address, so they are dropped
  and counted.

`net.stack:` shows how many frames waited and how many were dropped.

Test: `ktest-usernet-txbusy-uefi`. Its image has `test.net.txbusy=4` on the command line, which
refuses every 4th send attempt in the stack before it reaches the driver. The ring-3 socket
programs must still print what they print on Linux (64 KiB TCP echo, UDP, server). The kernel
test asserts that frames waited (more than 0) and none were dropped. First run: 84 frames sent,
27 waited, 0 dropped.

## N2: FIONREAD and FIONBIO on sockets

Before: `ioctl` on a socket returned `ENOTTY`. VICE's WiC64 command 0x30 ("TCP available") asks
`archdep_socketpeek()`, which uses `ioctl(FIONREAD)`, and so always answered "NETWORK ERROR".

Decision, as Linux does:
- `FIONREAD` (0x541B) on TCP: the bytes in the receive queue (smoltcp `recv_queue`).
- `FIONREAD` on UDP: the size of the next datagram, 0 if there is none (smoltcp `peek`).
- `FIONBIO` (0x5421): sets or clears non-blocking mode, like `fcntl(O_NONBLOCK)`.

Other requests on sockets give `ENOTTY`.

Test: `userland/nettests/sockets.c` sections 2b and 3d (FIONREAD on a TCP echo before and after
reading, FIONREAD on a UDP echo, FIONBIO, then a receive on an empty socket). The output must
match the same binary run on Linux. Under the old kernel the `ioctl` fails and the program
stops.

## N3: TCP timeouts, keep-alive, and why a connection ended

Before: no smoltcp timeout and no keep-alive. A peer that vanished (power off, cable pulled
at the far end, NAT state lost) left a connection, such as a WiC64 TCP session, waiting
forever. Closed sockets in `LINGER` were never released either.

Decision:
- Every connection gets keep-alive every 60 s and a timeout of 120 s. smoltcp closes the
  connection when nothing came from the peer for that long, and a connect that gets no answer.
- A closed socket that still lingers gets 30 s.
- `test.net.tcptimeout=<ms>` shortens the timeout for tests; keep-alive is then half of it.

smoltcp does not say why a socket went to `Closed`, so the kernel finds out itself:
- the stack's receive path records, per connection (peer address and port, local port), when
  the peer's last TCP segment came and whether it was an RST;
- the socket records whether it was ever established and whether it closed through FIN.

Cause:
- an RST before the handshake finished = refused;
- an RST after it = reset;
- any other end without FIN = timeout (smoltcp has no other way to close).

As on Linux, the error is reported once: by `SO_ERROR`, or by the first `recv` (-1 with
`ETIMEDOUT` / `ECONNRESET` / `ECONNREFUSED`). After that `recv` gives end of stream. A blocking
`connect` reports the same cause.

Alternatives:
- Patch smoltcp to expose its close reason: works too, but is a fork for 30 lines.
- A timeout in the kernel's socket layer instead of smoltcp's: duplicates smoltcp's
  keep-alive bookkeeping.

Test (`ktest-usernet-txbusy-uefi`, `test.net.tcptimeout=3000`, kernel test
`tcp_dead_peer_times_out`):
1. Connect to the host's echo server and get an echo.
2. Stay idle for 4.5 s (1.5 timeouts). The connection must stay open, because slirp answers
   the keep-alives.
3. Drop every received frame (`stack::test_blackhole`: a peer gone without FIN or RST). The
   connection must close as timed out within the timeout, counted from the peer's last
   segment. Measured: 3000 ms. The error must be reported once, and `recv` gives `Closed`.
4. Connect to a closed host port. The result must be `Refused`.

Not covered by a test: a reset after the handshake (needs a host server that aborts with
RST; std cannot do that).
