# Review: network stack and WiC64 (2026-12-05)

Status: open. Written for Claude Code. Read it together with ADR 0016, 0020, 0025, 0026 and `PROGRESS.md`.
CLAUDE.md applies as always: one ADR (or addendum) per decision, nothing reported as done without a
test, failures stay visible in `PROGRESS.md`.

Scope: `kernel/src/net/*`, `kernel/src/user/sock.rs`, the socket part of `kernel/src/user/sys.rs`,
`vice/src/userport/userport_wic64.c` with `vice-port/patches/0001-wic64-local-ip.patch`,
`xtask/src/wic64test.rs`, and commit `8f29da8` (section 7). Line numbers are from `8f29da8`.

## 1. Summary, in the order to work

| # | What | Why it matters | Size |
|---|---|---|---|
| W1 | **The RTL8168H receive fault is why WiC64 fails on LAPTOP-VEGA** (section 2) | Nothing above the driver can work while ~94 % of received frames are empty | open → **worked around 2026-12-06**: the 8168H starts twice by default, clean in 6 of 6 owner boots incl. 312 ring laps; cause unknown (ADR 0025 addendum 12) |
| W2 | Check whether the WiC64's "IP" is real | Without a lease, VICE invents `192.168.x.y` | 1 photo → **done 2026-12-06**: the WiC64 shows the DHCP address with the cable, `0.0.0.0` without (owner photos) |
| N1 | Frames silently dropped when the NIC's send ring is busy | Lost ACKs, DNS queries and segments; gets worse with M1 | S |
| N2 | `ioctl(FIONREAD)` on sockets returns `ENOTTY` | WiC64 command 0x30 (TCP available) always answers "NETWORK ERROR" | S |
| N3 | TCP sockets have no timeout and no keep-alive | Dead connections hang forever; lingering sockets never end | S |
| N4 | A stopped NIC keeps its IP address; no fail-over | "Has an IP, nothing works"; a USB adapter is never used | S |
| N5 | `send`/`recv` flags ignored (`MSG_PEEK`, `MSG_DONTWAIT`) | A peek consumes data | S |
| N6 | `getrandom` is xorshift64 seeded from the TSC | TLS keys (Mbed TLS) are predictable | S |
| N7 | `POLLHUP` on a half-closed TCP connection | Linux reports `POLLIN` (+`POLLRDHUP`) there | S |
| M1 | Network polling off CPU 0 (VICE's CPU) | Audio clicked under network load (owner, round 8); 27 cores idle | S–M |
| M4 | VICE: one curl share handle for DNS, TLS sessions and connections | Fewer blocking lookups and handshakes per WiC64 request | S |
| V1 | VICE patch: report `0.0.0.0` instead of a random IP | The C64 side sees the truth | S |
| T1 | WiC64 tests with host names, `!` URLs, 0x30, big replies | The current test only uses IP literals | M |
| M5 | Threads (optional) | Only for hitch-free WiC64 requests; not needed for function | L |

## 2. Why WiC64 fails on LAPTOP-VEGA

**The driver, not WiC64.** ADR 0025 addendum 9 and the round 10 entry in `PROGRESS.md`: at the
boot start the RTL8168H completes descriptors whose buffers stay untouched (240 of 255) and puts
the data into other chip-owned buffers. DHCP is a handful of small frames and sometimes gets
through. TCP and DNS don't. `ktest-wic64` passes in QEMU because virtio is fine.

**The visible IP may be fake (W2).** With no lease, `getlocalip_route()` fails, the curl fallback
fails, and the patch keeps upstream's last resort: `snprintf(str, 16, "192.168.%u.%u", ...)`
(patch line ~129). The WiC64 then reports an address that looks valid. Owner check: System info
`net.ip:` must show a DHCP lease, and it must be the same address the WiC64 shows. Fix: V1.

**Even a little loss is fatal for WiC64.** smoltcp 0.14 has `RTTE_MIN_RTO = 1000` ms
(`socket/tcp.rs:155`) and doubles it on every retry. A segment lost twice costs 1 + 2 = 3 s,
lost three times 7 s. VICE gives an HTTP request `WIC64_DEFAULT_REMOTE_TIMEOUT` = 5 s, so a
lossy link turns into "Remote timeout" / "?load error" even with a real lease.

**Workaround to test WiC64 end to end today:** a USB-Ethernet adapter that offers CDC ECM (many
RTL8153 adapters do; AX88179 doesn't) works with `usb::cdc_net`. Plug the cable into the adapter
and leave the onboard port empty: the stack moves to the device that has a link when the r8169
has no address (`stack.rs` `watch_link`). Not with `nonet`, which skips all network drivers.

### RTL8168H: what the data says and what to try next

Measured (addendum 9): every **boot** start fails. Every **re-start** in the matrix (full reset,
new rings) passes 100 % with the same V0 settings, and after the matrix 35,507 of 35,509 frames
were intact. Round 10 moved ASPM/L1SS off before the first start: not the cause.

1. **Restart until healthy (do this first, it makes the network usable).** The signature is
   cheap to detect and already classified in `take()`: a completion with a good status whose
   buffer is still all 0xA5 (`Class::Untouched`). On the first such completion, or a zone hit,
   do a controlled restart: ChipCmd 0, full `bring_up` with new rings, DHCP restart. Allow up
   to 3 per boot, then `net: off` as now. Log each restart. This is the matrix's behaviour
   without the blaster.
2. **Never free memory a misbehaving chip has owned.** `reinit()` (`r8169.rs` ~1017) drops the old
   `Rings` (`*g = Some(rings)` frees the DMA buffers) right after the reset. The data shows the
   chip writes to addresses it had cached, so quarantine the old rings: leak them, a few hundred
   KiB per restart, capped by item 1. The same goes for `violation()`.
3. **Find out what the second start changes**, with two matrix variants (the matrix already does
   the plumbing):
   - V9: boot start, then at once a second `bring_up(V0)` with no traffic and no wait. If it
     passes, the second reset is what matters.
   - V10: no start until the PHY reports link up plus 1 s, then a single `bring_up(V0)`. If it
     passes, the start during link negotiation is what matters.
4. **Linux resets twice.** As far as I can tell, `rtl_init_one` calls `rtl_hw_initialize` and
   then `rtl_hw_reset` at probe, and `rtl8169_up` → `rtl_reset_work` → `rtl8169_cleanup` (receive
   gate closed, wait, `rtl_hw_reset`) → `rtl_hw_start` at open. So Linux's first real start is
   already a second reset, with the PHY set up in between. Check this against the pinned kernel
   source, including any TX/RX-FIFO-empty wait before `CmdReset` in the 8168G/H path. Also check
   the steps addendum 2 lists as not done: ePHY table (`e_info_8168h_1`), DLLPR / MISC_1 / L2L3,
   and `rtl_set_def_aspm_entry_latency`.

Don't treat items 3 and 4 as the fix until the owner log shows it. Item 1 is the fix for the user.

## 3. Network stack: correctness

**N1: transmit drops.** `stack.rs:101-112`: `Tx::consume` calls `dev.send()` and only counts the
error. smoltcp believes the frame left. `r8169::send` returns `Busy` when the next descriptor is
still owned (ring full), and also when `rings.try_lock()` fails. Today that's rare, because
everything runs on CPU 0. After M1 it happens whenever the other CPU holds `rings` (`take()`,
the sweep). Fix: give `Phy` a small software transmit queue (e.g. 64 frames). `Tx::consume`
queues the frame when `send` says `Busy`, every poll flushes the queue first, and
`Device::transmit()` returns `None` while the queue is full, so smoltcp keeps the data in the
socket and retries. A DNS datagram is then delayed instead of lost, which matters with
`timeout:2 attempts:2`.

**N2: FIONREAD.** `sys.rs:863-869`: ioctl on a socket falls through to `ENOTTY`. VICE's
`cmd_tcp_available()` (`userport_wic64.c:1956`) uses `archdep_socketpeek()` → `ioctl(fd,
FIONREAD)` and answers "NETWORK ERROR" on failure. Add `0x541B` for `Fd::Tcp` (smoltcp
`recv_queue()`), and for `Fd::Udp` (size of the next datagram, 0 if none). `FIONBIO` (`0x5421`)
can map to `set_nonblock` while you're there.

**N3: TCP timeouts.** `tcp.rs:31-33`: no `set_timeout`, no `set_keep_alive` (smoltcp defaults
are `None`). A server that vanishes leaves a WiC64 TCP session waiting forever. `LINGER` keeps
closed sockets until `is_active()` is false, which never happens for a dead peer. Suggestion:
keep-alive 60 s and timeout 120 s on every connection, plus a 30 s timeout while lingering. On
expiry smoltcp moves to `Closed`, so `recv` gives end of stream and `SO_ERROR` should then
report `ETIMEDOUT`, not `ECONNREFUSED` (`sock.rs:438-442`).

**N4: a stopped device keeps the address.** `violation()` → `set_off()` marks the network off,
and `link_up()` turns false, but `Stack::watch_link` (`stack.rs:221`) only acts on a link change
when there is **no** address. The interface keeps its lease, `getsockname` (and so the WiC64)
still reports it, and nothing moves. A USB adapter plugged in later is never used. When the
current device is stopped or its link stays down for, say, 5 s: clear the address and the
default route, reset DHCP, and move to another device with link. New connections then fail at
once (`ENETUNREACH`, as `connect` already does without an address); open ones end through N3.

**N5: flags.** `sys.rs:977/980`: `sendto`/`recvfrom` drop the flags argument (`a3`); `recvmsg`
ignores `msg_flags` on input. Implement `MSG_PEEK` (smoltcp `peek_slice` for TCP; for UDP keep
the datagram) and `MSG_DONTWAIT` (non-blocking for that call). `MSG_NOSIGNAL` can stay ignored.

**N6: getrandom.** `sys.rs:651`: xorshift64 seeded once from `rdtsc`. Mbed TLS takes its entropy
from `getrandom`, so a TLS session's keys follow from one TSC value. Use RDSEED/RDRAND (CPUID
check, retry loop) to seed a ChaCha20 generator, re-seed periodically, and fall back to TSC
jitter mixing only without RDRAND. Same source for `/dev/urandom` if it exists.

**N7: POLLHUP.** `tcp.rs:105-111`: `gone` is true as soon as the peer sent FIN (`!may_recv`),
so `poll` reports `POLLHUP` while we can still send. Linux reports `POLLIN` (+ `POLLRDHUP`
`0x2000` if asked) for a half-close and `POLLHUP` only when both directions are closed or the
connection is reset. Also report `POLLERR` (`8`) for a reset or failed connection.

**N8 (after W1): minimum RTO.** **Done 2026-12-06** (ADR 0029, `ktest-tcprto`): smoltcp vendored in `kernel/vendor/` with a 200 ms minimum. smoltcp's 1 s minimum retransmission timeout is a constant.
Linux uses 200 ms. A one-line patch of the pinned crate (`vendor/` or `[patch.crates-io]`, ADR
for the deviation) makes single losses cost 0.2 s instead of 1 s. Worth it only once the NIC is
healthy; it doesn't fix W1.

## 4. Performance and multitasking

**Where the time goes now.** VICE runs on CPU 0 (`kmain` → `vicerun::run_forever`). CPU 0's
1 kHz timer interrupt also runs USB, serial, audio, igpu and **the whole network**
(`apic.rs:252-277`): `r8169::poll` and `stack::poll_from_tick` → smoltcp `Interface::poll`,
which processes ingress **while packets are available** (smoltcp 0.14 `iface/interface/mod.rs`
`poll`). That is unbounded work inside VICE's CPU interrupt. Every received frame also gets
`classify()` and a refill of its 2 KiB buffer with 0xA5 (diagnostics, fine for now). The owner
noted "Audio clicked during the test" in the blaster run (round 8).

**M1: an I/O CPU for the network (recommended).** Move `net::poll()` from CPU 0's tick to CPU 2's
tick (CPU 1 now carries the boot watchdog; on 2-core machines use CPU 1, on 1-core stay on 0).
The locking already allows it: the tick uses `try_lock`, syscalls use `lock`, and `rings` is
always `try_lock`. Preconditions:
- N1 first. With true parallelism `rings.try_lock()` fails more often, and today each failure
  is a lost frame.
- Leave USB on CPU 0 for now. `logsave` relies on USB polling running on VICE's CPU ("a write to
  a USB stick from another CPU would race the USB polling"), so moving USB needs its own review.
  Audio can follow later if the clicks remain.
- Blocking socket calls on CPU 0 keep waking on CPU 0's tick (≤ 1 ms), unchanged.

Gains: no network work in VICE's interrupts, network progress independent of what VICE does,
and room to poll faster (e.g. a 4 kHz tick on the I/O CPU only) if WiC64 TCP latency ever
matters. Test: the blaster at 500 frames/s while VICE plays a SID; no clicks, `ktest-vice`
frame rate unchanged under `ktest-net` load.

**M3 (later): diagnostics out of the hot path.** **Done 2026-12-06** (ADR 0028 M3): full checks only with `r8169.diag`; a 16-byte head check and zone descriptor 0 stay on for the automatic restart. Once W1 is fixed, keep the 0xA5 fill, classify,
landing-zone check and per-second sweep behind a command-line word (`r8169.diag`). Keep the
cheap status checks always.

**M4: VICE, one curl share handle.** Each WiC64 HTTP GET creates a new multi handle, resolves the
name (blocking: curl has no threaded resolver here) and does a full TLS handshake, then
`curl_global_cleanup()`. A `CURLSH` with `CURL_LOCK_DATA_DNS`, `CURL_LOCK_DATA_SSL_SESSION` and
`CURL_LOCK_DATA_CONNECT`, set on every easy handle (GET, POST, TCP open), plus
`curl_global_init` once at enable, gives a DNS cache, TLS session resumption and connection reuse.
Fewer round trips happen on VICE's thread per request. Upstreamable as a patch in `vice-port/patches/`.

**M5: threads (optional, later).** Only if the short freezes during a request bother the owner.
VICE on Linux blocks the same way (`do_connect` and POST use `curl_easy_perform`). Two routes:
- **c-ares** for curl: asynchronous DNS in the multi interface, no kernel change. Covers lookups
  only (ADR 0025 rejected it as a new dependency; reconsider only if lookups still hitch).
- **User threads pinned 1:1 to idle cores:** `clone` with `CLONE_VM|CLONE_THREAD|CLONE_SETTLS`,
  `CLONE_CHILD_CLEARTID` + futex wake on exit, futex wait/wake across CPUs (IPI or the tick),
  no scheduler because one thread owns one core. This unlocks curl's threaded resolver and a
  VICE patch that runs WiC64's blocking calls on a worker. It is the "multitasking" step with
  the biggest payoff, and also the biggest change. Do it after W1, N1-N4 and M1, with its own
  ADR.

**Not recommended now:** MSI/MSI-X interrupts for the NICs (an I/O CPU that polls gives the same
latency with less code); replacing smoltcp; jumbo frames.

## 5. VICE patch changes

**V1:** in `getlocalip()`, when `getlocalip_route()` fails on VICEBOOT, return `0.0.0.0` (what a
real WiC64 reports without a connection) instead of the curl fallback and the random
`192.168.x.y`. Guard it so upstream Linux behaviour stays as it is if the patch is sent upstream
(e.g. only when the curl fallback also fails, and say so in the patch text).

## 6. Tests to add

- `ktest-wic64`: today every URL is an IP literal (`wic64test.rs:88-90`). Add:
  - a host name: an internet-gated variant like `ktest-usernet`, or a small DNS responder on
    the host side;
  - a `!` URL (default server expansion);
  - command 0x30 (TCP available) after the echo server has sent bytes (N2);
  - a reply larger than 16 KiB;
  - an HTTP redirect.
- N1: a virtio case with a tiny TX ring (or a fault-injecting `Busy`) and a 1 MiB TCP transfer
  that must complete without retransmission stalls.
- N3: connect to a host-side server that is then killed without FIN; `recv` must end within the
  timeout.
- N4: QEMU with two NICs, the first one's link set down (`set_link` in the monitor) after the
  lease; the stack must move to the second and get a new lease.
- M1: the audio/frame-rate check under network load described above.

## 7. Review of commit 8f29da8

Black screen on LAPTOP-VEGA: boot watchdog, nonet, NIC DMA containment, Intel PSR/FBC off.

**Verdict: good, nothing blocking.** The boot watchdog runs on CPU 1 without the heap and gives
up on locks after 50 ms. `nonet` touches no chip. `pci::quiesce_network` runs before
`iommu::init`. The r8169 switches bus mastering on only after the rings and descriptor
addresses are set, and logs the order. The guard areas are checked every second. Tests cover
the watchdog (`watchdog-stall-uefi`, screenshot) and `nonet` (`nonet-uefi`), and every boot
case fails if the watchdog fires. ADR 0027 states clearly that PSR/FBC is a hypothesis.

Changes requested, most important first:

- **C1: "stopped for good" is too strict.** `violation()` (`r8169.rs:866`) ends the network for
  the rest of the session after one zone hit or dirty guard. Combined with N4, the interface keeps
  its lease, so the WiC64 shows an address while nothing moves. The matrix data shows a fresh
  start works, so use the bounded restart from section 2 item 1 here too: up to 3 restarts per
  boot, then off.
- **C2: quarantine old rings.** `reinit()` (`r8169.rs:1017-1025`) frees the previous rings as
  soon as `bring_up` returns. Keep them allocated (never reused) for any chip that has written
  outside its memory, and use the same rule for C1's restarts.
- **C3: same order for the other drivers.** `e1000.rs:245`, `virtio.rs:254` and `rtl8139.rs:164`
  still set bus mastering (`| 0x6`) at the start of their init, before reset and rings. Now that
  `quiesce_network` switches it off first, give them r8169's order (reset, rings, descriptor
  addresses, then bus master). `e1000` drives real Intel chips (82574L, I210/I211) that a PXE ROM
  may have left running. While there: `read32(0x04) | 0x6` writes the status half back, and those
  bits are write-1-to-clear. Mask with `0xFFFF` as the new r8169 and quiesce code do.
- **C4: say when the watchdog can't work.** `tick()` returns early while `tsc_hz()` is 0, and
  `since_start_ms()` returns 0 below 1 kHz. If the frequency stays unknown, the watchdog never
  fires and says nothing. Log one line (`watchdog: inactive, no TSC frequency`). Steps entered
  before the clock is calibrated show 0 ms in the timeline. Fine, but say so on the screen.
- **C5 (info): CPU budget.** The watchdog now runs in CPU 1's tick. When M1 moves the network
  off CPU 0, use CPU 2 (CPU 1 on two-core machines) so the watchdog's CPU stays light.
- **igpu (no change requested):** the offsets agree with i915's display-version-12 definitions
  as far as I can check: PSR `0x60800`/`0x60840`, PSR2 `0x60900`/`0x60940` (+`0x1000` per
  transcoder), FBC `0x43208`/`0x43210`, plane 1 surface `0x7019C`, PP `0xC7200`/`0xC7204`, BLC
  `0xC8250`. The 2/10/60 s dumps with log saves are the right way to get evidence from a black
  screen.
