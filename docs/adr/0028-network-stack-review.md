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

## N4: a link that stays down loses its address; fail-over to another device

Before: a stopped device (r8169 `stop_for_good`) or a pulled cable turned `link_up()` false.
But `watch_link` only acted on that when there was no address. The interface kept its lease,
`getsockname` and the WiC64 still reported it, and a second device with link was never used.

Decision:
- If the current device has had no link for 5 s (`LINK_GRACE_MS`): a DHCP address is dropped
  (address, default route and DNS cleared, DHCP reset), logged as
  `net: address A dropped at T ms: X has had no link for N ms`.
- If another device has link, the stack switches to it, as before when there was no address.
  A static address is kept and moves to the new device.
- New connections then fail at once (no address). Open ones end through N3's timeout.
- An outage shorter than 5 s keeps everything: a reseated cable, or an r8169 restart (W1),
  which takes milliseconds.
- The DHCP lease line now names the device (`... at T ms on virtio0`).

Alternative: drop the address at once on link down. Rejected: every cable reseat and driver
restart would cost a new lease and break open connections.

Test (`net-failover-uefi`): virtio-net and e1000, each on its own QEMU user-mode NAT. After the
first lease (on virtio0), QMP `set_link`:
1. Down for 2 s, then up: no address dropped, no switch.
2. Down for good: the address is dropped 5000 ms later. The stack switches to e1000-0 and
   gets a lease there 2 ms after the switch (5.2 s after the link went down).

## N5: MSG_PEEK, MSG_DONTWAIT, and UDP truncation

Before:
- `sendto`/`recvfrom`/`sendmsg`/`recvmsg` ignored their flags argument.
- `recv(MSG_PEEK)` consumed the data.
- `recv(MSG_DONTWAIT)` on a blocking socket blocked.

Decision, as Linux does:
- `MSG_PEEK` (0x2): TCP uses smoltcp `peek_slice`, and the bytes stay queued. UDP copies from
  smoltcp `peek()`, and the datagram stays queued.
- `MSG_DONTWAIT` (0x40): this one call is non-blocking (`EAGAIN`).
- `MSG_NOSIGNAL` needs nothing, because there are no signals. Other flags are ignored as
  before.

Found on the way: smoltcp's UDP `recv_slice` dequeues the datagram before it finds the
buffer too short, and the kernel then dropped it. A short-buffer `recv` lost the datagram and
went on waiting. Now the first bytes are returned and the rest is discarded, as on Linux.

Test: `userland/nettests/sockets.c`, output identical to Linux (`ktest-usernet-*`):
- 2c: TCP `MSG_PEEK`, then `recv`, give the same 6 bytes; `MSG_DONTWAIT` on an empty
  blocking socket gives `EAGAIN`.
- 3d: UDP `MSG_PEEK` gives the 11-byte datagram; a 5-byte `recv` then gives its first 5 bytes.

## N6: getrandom from RDSEED/RDRAND through ChaCha20

Before: `getrandom` was xorshift64 seeded once from `rdtsc`. Mbed TLS takes its entropy from
`getrandom`, so a TLS session's keys followed from one TSC value. TCP initial sequence numbers
(smoltcp's `random_seed`) and the first ephemeral port also came from the TSC.

Decision:
- `shared/chacha`: the ChaCha20 block function (RFC 8439), checked against the RFC's §2.3.2
  and A.1 #1 vectors in host tests. On top of it, a generator with fast key erasure
  (Bernstein 2017): block 0 of each request becomes the next key, so a later state compromise
  does not reveal earlier output.
- `kernel/src/random.rs` seeds it:
  1. from RDSEED (CPUID.7:EBX[18], up to 1000 tries per word);
  2. else from RDRAND (CPUID.1:ECX[30], 10 tries per word, as Intel recommends);
  3. else from TSC jitter (2048 timed samples around memory accesses, folded through ChaCha20),
     logged as weak.

  The TSC and the clock are XORed in on top. It re-seeds every 60 s and every 1 MiB; a
  re-seed XORs the new entropy into the key, so weak entropy never weakens the state.
- Every PC VICEBOOT targets has RDRAND, and RDSEED since Broadwell/Zen. The jitter path exists
  for QEMU's default CPU model and very old CPUs.
- The lock is held with interrupts off, so a network tick on the same CPU cannot deadlock on
  it. Large requests go 4 KiB at a time.
- Users: `getrandom`, smoltcp's `random_seed` (TCP initial sequence numbers, DHCP ids), and the
  first ephemeral port. There is no `/dev/urandom` device.

Alternatives:
- A crate (`rand_chacha`, `chacha20`): about 60 lines of our own instead of a dependency tree
  and a license entry. The RFC vectors check it.
- RDRAND output directly: no protection if the instruction is weak or broken, and slow.

Tests:
- `host-chacha`: the two RFC 8439 vectors; output differs per request and per seed; entropy
  given to `reseed` changes the stream; 3 chunks of output show no repeat and a fair bit count.
- `ktest-random-{bios,uefi}` (QEMU default CPU: jitter) and `ktest-random-rdrand-uefi`
  (`-cpu max`: RDSEED):
  - the source matches what CPUID reports;
  - 64 KiB of output has a bit count within 4 standard deviations and no repeated 16-byte
    block;
  - a re-seed happens after 1.25 MiB;
  - jitter entropy differs between calls.

## N7: poll bits as Linux sets them

Before:
- `POLLHUP` came as soon as the peer sent FIN, while we could still send.
- `POLLERR` and `POLLRDHUP` were never set.
- `poll` built `revents` from a (readable, writable, hang-up) tuple.

Decision: one Linux-style mask per descriptor (`sock::mask`), and for TCP
`TcpSocket::poll_mask`, which follows `tcp_poll`:
- receive side shut (peer FIN: CloseWait, LastAck, Closing, TimeWait, Closed): `POLLIN` and
  `POLLRDHUP`;
- send side shut (our FIN: FinWait1/2, Closing, LastAck, TimeWait, Closed): `POLLOUT`, so a
  write fails at once instead of blocking;
- both, or closed: `POLLHUP`;
- an error not yet reported (N3: refused, reset, timed out): `POLLERR`, until `SO_ERROR` or
  `recv` reports it;
- a socket that is not connected: `POLLOUT | POLLHUP`, as Linux reports for `TCP_CLOSE`.

`poll` returns `mask & (events | POLLERR | POLLHUP)`. `select` treats HUP/ERR as readable and
ERR as writable (Linux `POLLIN_SET`/`POLLOUT_SET`).

Test: `userland/nettests/sockets.c` 2d and 5b, output identical to Linux:
- refused non-blocking connect `0x1d`, after `SO_ERROR` `0x15`;
- peer half-close `0x2005`;
- after our `shutdown(SHUT_WR)` as well `0x2015`.

The test's first version polled with `POLLOUT` in the events, which is ready all along. It
printed a snapshot taken before the FIN arrived, so its "Linux" value (`0x4`) checked nothing.
Found by running the binary on Linux by hand. Now it waits for the change with only the
changing event (or `events = 0` for HUP/ERR), then takes one snapshot with the full set.

## N8: minimum retransmission timeout 200 ms

In its own ADR, because it changes a third-party crate: ADR 0029 (smoltcp vendored with
`RTTE_MIN_RTO` 200 ms instead of 1 s, test `ktest-tcprto`).

## M1 (with C5): the network is polled on an I/O CPU

Before: `net::poll()` ran in CPU 0's timer tick, the CPU that runs VICE. Its work (driver
receive, smoltcp, DHCP and TCP timers, r8169 restarts with their waits) came out of VICE's
time. In `ktest-smp-pmtimer` CPU 0 was the only CPU that lost timer ticks (68-100 per 100 ms
while the others got 98-102; PROGRESS, intermittent).

Decision:
- `net::tick(cpu)` runs in every CPU's tick, and polls only on `net::io_cpu()`: CPU 2; CPU 1
  on two-core machines (CPU 1 carries the boot watchdog, so CPU 2 when there is one, C5);
  CPU 0 on one core; a CPU that is not online yet does not count.
- USB, the serial pump, audio and the iGPU stay on CPU 0 (the review keeps USB there:
  `logsave` relies on it).
- The stack already allowed this: the tick uses `try_lock`, syscalls `lock`.
- Fallback: CPU 0 watches the I/O CPU's own poll count. If it has not changed for 50 of
  CPU 0's ticks (counted, not timed: a clock read can be a VM exit), CPU 0 polls on every
  tick, logged once (`net: CPU n stopped polling the network; CPU 0 takes over`), until the
  I/O CPU polls again.
- Found while checking the locks: `tcp_peer_last` (N3) took `TCP_SEEN` with interrupts on,
  and the receive path in a tick on the same CPU takes it too, so a tick in that window would
  deadlock. It now takes the lock with interrupts off.
- The network report gains `net.poll: CPU c (I/O CPU i), n polls`.

Tests:
- `ktest-net-*` (`polled_on_the_io_cpu`): CPU 2 polls, 201 polls in 200 ms.
- `ktest-net-iocpu-fallback-uefi` (`test.net.iocpu=99`, a CPU that never polls): CPU 0 takes
  over at the full rate (201 polls in 200 ms), and every network test passes. Its first run
  found a bug: CPU 0 counted its own takeover polls as the I/O CPU being alive, and so polled
  only every 51 ticks. Fixed by watching only the I/O CPU's polls.

### M1, measured: what took CPU 0's ticks

`ktest-smp-pmtimer` (4 CPUs, clock on QEMU's PM timer, every CPU busy-waiting on it). Ticks per
CPU in 100 ms, 6 isolated runs per row:

| State | CPU 0 | CPU 2 | Longest network poll | Failed |
|---|---|---|---|---|
| Before (525479c) | 84-105 | 98-101 | not measured | 2 of 6 |
| N1-N7, poll on CPU 0 | 68-100 | 98-101 | not measured | 1 of 6 |
| M1, poll on CPU 2 | 98-104 | 83-100 | not measured | 1 of 6 |
| M1, with the poll timed | 100-102 | 89-100 | 0.9-4.7 ms | 0 of 6 |
| M1 + stack on `fast_now_ns` | 91-103 | 97-101 | 15-29 µs | 0 of 6 |

The lost ticks moved with the network poll from CPU 0 to CPU 2, and they matched the longest
poll in the window (89 ticks with 4.7 ms, 100 with 0.9 ms). A poll with no traffic took
milliseconds because each of its clock reads was a PM-timer port read: a VM exit that is
serialised in QEMU, and the test has all four CPUs reading that port.

The stack's clock is now `time::fast_now_ns()`. That is the TSC when it is trusted. Otherwise it
is kept by CPU 0's tick and re-synced, with 1 ms resolution, which is all smoltcp's
millisecond `Instant` uses. The longest poll fell from milliseconds to 15-29 µs.

CPU 0 still dips sometimes (91-95; the limit is 85). Its own tick does PM-timer and port I/O
(clock resync, USB, serial pump) under the same contention. Not fixed; tracked in PROGRESS.

## M3: full receive diagnostics only with `r8169.diag`

Before: every RTL8168/8125 receive buffer was filled with 0xA5 (2 KiB) and every frame scanned
whole by `classify`, the landing zone (all descriptors) and the guard buffers were swept once a
second, and the stray scan ran after the 8th non-intact frame. That was the round 9 fault hunt
(ADR 0025 addendum 8); with W1 worked around (addendum 12) it is cost on every frame.

Decision:
- With the command-line word `r8169.diag` (also turned on by `r8169.matrix`): all of the above,
  as before.
- Without it:
  - every buffer gets a 16-byte 0xA5 head (`HEAD`), refilled after each completion;
  - `classify_head` looks only at those 16 bytes: still 0xA5 = untouched, all zero = zeroed,
    otherwise intact. A frame's first 16 bytes (two MAC addresses, the EtherType) are never all
    0xA5 or all zero.
  - Zone descriptor 0 is still checked before every completion: a single descriptor read.
  - No sweep, no guard check, no stray scan; `partial` is not counted.
- Always on: the descriptor status checks (`bad status`), interrupt status, `net.diag` counters,
  the automatic restart (ADR 0025 addendum 11) and the health line.
- `r8169.order:` says `receive checks full (r8169.diag)` or `receive checks 16-byte head, zone
  descriptor 0 (r8169.diag: full)`; `net.diag` says when only head checks run.

Deviation from the review's list: the review put the landing-zone check behind `r8169.diag`. Its
per-completion part, zone descriptor 0, stays on. It is the automatic restart's trigger for the
8168H's other fault, statuses written behind the ring at the end of a lap (addenda 6, 9), and
costs one descriptor read. The full zone sweep is behind `r8169.diag`.

Why the head and not nothing: the restart's other trigger is a completion with a good status whose
buffer was never written (the boot-start fault, addendum 11). Without some fill pattern that is
indistinguishable from a frame.

Test: `ktest-net` (all NIC cases) checks `classify_head` against `classify`:
- a frame, an untouched buffer and a zeroed one: both say the same;
- a buffer with only its head written: `classify` says partial, `classify_head` intact. That is
  the documented loss of precision without `r8169.diag`.

QEMU has no RTL8168, so the driver path itself is not run there; the QEMU network cases are
unchanged (12/12, same echo times). Not verified: a boot on LAPTOP-VEGA with and without
`r8169.diag`.

## M4: VICE, one curl share handle

Before: every WiC64 HTTP GET created a new multi handle, resolved the name, opened a new TCP
connection (and did a full TLS handshake for https), then called `curl_global_cleanup()`.
That tore down curl's global (TLS) state, which the next request set up again. POST and TCP
open did the same.

Decision: VICE patch `vice-port/patches/0002-wic64-curl-share.patch` (upstreamable,
GPL-2.0-or-later like the file):
- One `CURLSH` with `CURL_LOCK_DATA_DNS`, `CURL_LOCK_DATA_SSL_SESSION` and
  `CURL_LOCK_DATA_CONNECT`, set on every easy handle: GET, POST, TCP open, and the
  `getlocalip` fallback.
- The DNS cache, TLS sessions and open connections survive the per-request handles. VICE's
  WiC64 code is single-threaded, so the share needs no lock callbacks.
- curl is initialised once (at reset, the first time) instead of cleaned up after every
  request, and released in `userport_wic64_resources_shutdown()`.

Test: `ktest-wic64-*`.
- The host's HTTP server now supports keep-alive, runs one thread per connection, and logs
  `(connection N)` per request.
- The C64 program fetches `/hello` a second time (new step 10).
- xtask fails the case unless both GETs came over one connection (`wic64test::same_connection`,
  with a unit test in `host-xtask`).
- Result: `2 GETs over one connection`.
- Negative control: with the patch set aside the case fails (`GET /hello over connections
  ["1", "2"]: not reused`).

Not covered by a test yet: DNS cache hits (needs host names; T1) and TLS session resumption
(`openssl s_server -WWW` closes after each request).

## V1: the WiC64 reports 0.0.0.0 without a network

Before: when `getlocalip()` found no route (patch 0001) and curl's connection to the default
server failed too, VICE made up `192.168.x.y`. C64 software then showed an address that looked
like a working network, and it differed from the kernel's `net.ip:`.

Decision: VICE patch `vice-port/patches/0003-wic64-no-network-ip.patch`. The last resort
reports `0.0.0.0`, as a real WiC64 does without a connection.
- Only that branch changes. With a route or a working curl connection the address is as
  before, so upstream behaviour changes only where it was made up. This is the guard the
  review asked for, and it needs no VICEBOOT `#ifdef`.
- The curl fallback stays. On VICEBOOT without an address it fails at once: the offline run
  below took 933 ms for VICE start, both requests and exit.

Test: `ktest-wic64-offline-uefi`, an image with `cmdline: nonet`.
- `wic64-offline.prg` asks for the version and the IP and expects `0.0.0.0`.
- The online kernel test skips under `nonet`, and the offline one skips otherwise.
- Negative control: without the patch VICE logs `generated internal IP: 192.168.216.252`, the
  program exits 23 (step 2, reply differs), and the case fails.

## T1: WiC64 tests with a host name, `!`, a redirect, a big reply, 0x30

Before: every WiC64 test URL was an IP literal. Name lookups, default-server expansion,
redirects, replies over 16 KiB and command 0x30 (TCP available, which depends on N2's
FIONREAD) were never exercised.

The DNS problem: the host side needs to answer for a test name. QEMU's NAT forwards the guest's
DNS to the host's resolver, which cannot be given extra names. A responder on the host's
port 53 needs root (WSL: `ip_unprivileged_port_start` = 1024, no passwordless sudo).

Decision: kernel test hook `test.net.dns=A:P` (`kernel/src/net/udp.rs`, like `txbusy` and the
black hole).
- A UDP datagram to a nameserver from the configuration on port 53 goes to A:P instead.
- A:P's replies arrive as if from the first nameserver's port 53, which musl's resolver
  checks.
- The real path is unchanged: musl's resolver, the kernel's sockets, a DNS packet on the wire,
  and curl's lookup and cache.
- The hook logs `net: test hook: DNS queries go to ...`, which the case requires.

Rejected:
- An internet-gated variant: it depends on the network and a third-party name.
- An `/etc/hosts` entry: no DNS on the wire, and curl's DNS cache would not be tested the
  same way.

Test: `ktest-wic64-*` (image with `test.net.dns=10.0.2.2:47034`). The host side has a DNS
responder for `wic64-host.test` (unit-tested), and the HTTP server gains new paths. New C64
program steps:
- 11/12: GET `http://wic64-host.test:47031/named` twice. xtask requires exactly one A query:
  curl's DNS cache, M4.
- 13: GET `!bang`, expanded from `-wic64server`.
- 14: GET `/redirect`: a 302 to `/target`, followed.
- 15: GET `/big`: 20000 bytes. The C64 receives without storing (its buffer at $C000 holds
  16 KiB) and checks the length, an 8-bit sum and an XOR.
- 16: 0x30 after the echo arrived must report 14 bytes.

Result: all steps pass on BIOS and UEFI; host side: 1 A query and 3 HTTP connections.
- Negative control without patch 0002: 2 A queries and 7 connections, and the case fails.
  It also takes 14.6 s instead of 8–10 s.
- With the patch, `!bang` opens a new connection after the named ones because
  `MAX_PARALLEL` = 1 keeps one cached connection. Expected; not changed.

## C3: bus mastering after reset and rings in every NIC driver; command writes masked

Before:
- e1000, virtio and rtl8139 set memory space and bus master (`| 0x6`) as their first step,
  before the reset and the rings. A chip that a PXE ROM left running could DMA to its old
  addresses in that window.
- They wrote `read32(0x04) | 0x6` back, and so did AHCI, NVMe and xHCI. That write includes
  the status half, whose error bits are write-1-to-clear.

Decision:
- `pci::Device::command()` and `set_command(set, clear)` write only the command half.
- The NIC drivers get r8169's order: memory space only at first, bus master explicitly off;
  then reset and rings (e1000: both ring addresses; virtio: the queues, before DRIVER_OK;
  rtl8139: RBSTART); then bus master on. Each logs
  `…: reset, rings/queues/buffers …, then bus master on (PCI command 0x….)`.
- e1000 switches bus mastering off again on its two error paths, which free the rings.
- AHCI, NVMe and xHCI only get the masked write. Their init order is unchanged: they are not
  network devices, and `quiesce_network` does not touch them.

Test: every `ktest-net-*` case for these drivers requires its order line. All 12 net cases
pass, and the log shows PCI command `0x0007`. QEMU drops DMA while bus mastering is off, so
traffic proves it gets switched on. The order itself is the code's structure: no QEMU test
can see a DMA in the old window.

## C4: the watchdog says when it can't work

Before: the boot watchdog (ADR 0026) measures time with the TSC. `tick()` returned early while
`tsc_hz()` was 0, and `since_start_ms()` returned 0 below 1 kHz. A machine whose TSC frequency
stayed unknown never got a stall screen, and nothing in the log said so. Steps entered before
the clock is calibrated (`smp`, `fb+acpi`, `clock`) show 0 ms in the stall screen's timeline,
which looks like a measurement.

Decision:
- One rule, `watchdog::active(hz)`: the watchdog works at 1 kHz or more. `tick()` and
  `since_start_ms()` both use it.
- After `time::init()`, an armed boot logs one line: `watchdog: active, ...` with the limit,
  or `watchdog: inactive, no TSC frequency (N Hz)`.
- The timeline on the stall screen says that 0 means "before the clock was calibrated".

Not done: a fallback clock for the watchdog. `time::init()` panics when it finds no reference
clock, and a TSC below 1 kHz has not been seen. The log line is enough to tell the case apart.

Test:
- Every boot case requires `watchdog: active, ...`.
- `ktest-time-*` checks the threshold (0 and 999 Hz inactive, 1000 Hz active) and that the
  calibrated TSC passes it.
- When the watchdog fires, it also logs the timeline as the screen shows it. `watchdog-stall-uefi`
  requires `watchdog: Steps started at (ms, 0 = before the clock was calibrated): smp 0,
  fb+acpi 0, clock 0, apic ...`.
- The inactive branch has no QEMU test: QEMU always gives a calibrated TSC.
