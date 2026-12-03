# ADR 0025: Network start-up speed, WiC64 without blocking, RTL8168 receive gate

Status: accepted, 2026-12-03 (owner report: "Sometimes it gets the IP from DHCP, but most of the
time not. Also when a network cable is attached, the boot-up takes significantly longer"; logs
`vice.log` with `Sync is 4971 ms behind` after every autostart, `crash.txt` with a general
protection fault in VICE).

## Findings

1. **VICE's WiC64 blocks on every machine reset.** `userport_wic64_reset()` calls `getlocalip()`,
   which runs a complete blocking HTTP GET of `http://x.wic64.net/` only to learn the local IP. A
   reset happens when VICE starts and on every autostart. curl has no threaded resolver here
   (ADR 0020), so name lookup, connect and transfer all stop the emulation. Before DHCP has
   finished, `/etc/resolv.conf` has no server, musl asks 127.0.0.1 and waits its whole timeout:
   the 4971 ms in the log. With a cable the lookup goes on the network, so the start takes longer.
2. **The WiC64 IP is fixed at the last reset.** When DHCP finished after VICE started (the normal
   case on real hardware, see 4), the WiC64 reported a random `192.168.x.y` until the next reset:
   "sometimes it gets the IP from DHCP".
3. **Heap overflow in VICE (the crash).** `getlocalip()` wrote up to 16 bytes with
   `strcpy`/`snprintf` into `wic64_internal_ip`, which is the `WIC64IPAddress` resource string,
   allocated exactly as long as its saved value. A longer new address overran the block; musl's
   malloc aborted in `realloc` later (`a_crash` from `get_nominal_size`, found with `addr2line` on
   the unstripped `x64sc` at the reported address `0x6f18e9`).
4. **DHCP was slow to start.** smoltcp re-sends a DHCP DISCOVER only every 10 s. Our first one
   goes out right at boot, and the `r8169` driver restarted PHY auto-negotiation unconditionally,
   so the link was down for ~3 s and the first DISCOVER was lost: about 10 s to an address at best.
5. **RTL8168G and later could receive nothing.** These chips (and the RTL8125/8126) have a receive
   gate, `MISC` (0xF0) bit 19 `RXDV_GATED_EN`. Linux closes it at probe and before every reset,
   and opens it in `rtl_hw_start_8168g`, `_8168h_1`, `_8168ep`, `_8117` and `_8125_common`
   (`drivers/net/ethernet/realtek/r8169_main.c`, read 2026-12-03). Our driver never opened it, so
   whether anything was received depended on what the firmware or the previous OS left behind.

## Decisions

- **r8169:** open the receive gate on XID ≥ 0x4c0 (8168G+, 8125, 8126) before enabling receive,
  as Linux does; the boot report says when it was found closed. RxConfig per family as Linux's
  `rtl_init_rxcfg` (early-off only from the 8168G on). The PHY is powered up and auto-negotiation
  restarted only if it is powered down or has auto-negotiation off; a working link stays up.
- **DHCP:** DISCOVER every 2 s, first REQUEST timeout 2 s (smoltcp `RetryConfig`). The link is
  checked every 100 ms; when it comes up without a lease, DHCP starts over at once. If the chosen
  device has no link and no address but another device has a link, the stack moves to it. Link
  changes and the lease are logged with ms since boot.
- **Fast DNS failure without an address:** binding an ephemeral UDP port (port 0) fails with
  `EADDRNOTAVAIL` while the interface has no address, and UDP `connect` fails with `ENETUNREACH`
  (as Linux without a route). musl's resolver then fails at once instead of freezing the caller
  for 5 s. This deviates from Linux, where the bind succeeds and only the sends fail; a server
  binding a fixed port is not affected.
- **DNS timeouts:** `/etc/resolv.conf` gets `options timeout:2 attempts:2` (ask again after 1 s,
  give up after 2 s instead of 5 s): every lookup stops VICE while it runs.
- **Sockets:** `getsockname` on a bound UDP socket reports the interface address (the standard
  way to learn the source address of a route, used by the WiC64 fix); `setsockopt(TCP_NODELAY)`
  turns Nagle's algorithm off (curl sets it on every connection; before, it was ignored).
  Socket state questions (readiness for poll/select, connection state) no longer poll the
  stack twice each; the 1 kHz tick and every data call keep it current.
- **VICE patch** `vice-port/patches/0001-wic64-local-ip.patch` (first use of the new
  `vice-port/patches/` mechanism: unified diffs against `vice/`, applied by xtask to the build
  copy; the pristine tree stays untouched): `getlocalip()` first asks a connected UDP socket for
  its name (no traffic, no blocking), curl only as the fallback; the IP string is replaced with
  `util_string_set()` instead of written into; `WIC64_CMD_GET_IP` looks again when DHCP is on.
  Written to be sent upstream.
- **Crash reports** list the program addresses found on the user stack (`crash.txt`), so the
  next crash can be traced with `addr2line` without a reproduction.

## Alternatives

- Wait for DHCP before starting VICE: slower boots for everyone, and still no help when the
  cable is plugged in later.
- Threaded or asynchronous name resolution in curl: needs threads (VICEBOOT has one thread per
  process) or c-ares (a new dependency); the WiC64 lookups that remain are short now.
- Interrupt-driven NICs: not the bottleneck; the tick polls every 1 ms (ADR 0016).

## Not verified here

The RTL8168 changes need LAPTOP-VEGA (no emulator models these chips). QEMU covers DHCP, the socket
changes, the stack and the WiC64 patch.
