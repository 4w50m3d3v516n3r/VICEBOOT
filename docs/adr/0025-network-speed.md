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

## Addendum 2026-12-04: out-of-band mode, kernel log on the stick

Owner test of the first round on LAPTOP-VEGA: still no DHCP address (the WiC64 showed its own
fallback addresses; "?load error" in wic-launcher is the missing network).

- **r8169, firmware hand-over** (Linux `rtl_hw_initialize` → `rtl_hw_init_8168g` /
  `rtl_hw_init_8125`, read verbatim 2026-12-04): before the reset, close the receive gate, stop
  RX/TX, clear `NOW_IS_OOB` (`MCU` 0xD3 bit 7: the chip belongs to its own firmware, e.g. for
  Wake-on-LAN after Windows, and received frames go there), and let the shared FIFO come up (MAC
  OCP 0xE8DE bit 14 off / bit 15 on, wait for `LINK_LIST_RDY`, `MCU` bit 1; the 8125 writes
  0xC0AA/0xC0A6/0xC01E instead of bit 15). Chips: XIDs of Linux VER_40..52 (0x4c0, 0x509, 0x5c8,
  0x541, 0x6c0, 0x502, 0x54b, 0x54a; mask 0x7cf as Linux) and the 8125/8126. The packet filter is
  reset at start (`rtl_reset_packet_filter`, ERI 0xDC bit 0). Not done: `rtl8168ep_stop_cmac` for
  the 8168EP/FP (registers not read), the per-revision ePHY/PHY tables.
- **Diagnostics:** the boot report and every save show `net.diag:` (r8169: frames received, bad,
  sent, ring full, unsent descriptors; PHYstatus, ChipCmd, RxConfig, MCU, MISC) and
  `net.stack:` (frames in/out at the stack, send errors, link). The chip line says whether the
  chip was out-of-band and whether the receive gate was closed.
- **`/logs/kernel.log`** (`kernel/src/logsave.rs`): the kernel log is written to the boot
  partition when VICE starts and ends, 15/30/60/120 s after boot and every 10 minutes, and 2 s
  after network events (link, lease). Never from an interrupt: at the start of VICE's system
  calls on its CPU (a write to a USB stick from another CPU would race the USB polling). Test:
  `boot-kernel-log-uefi` boots the normal MBR image (writable copy, virtio NIC) for 35 s and reads
  the file back with mtools.

## Addendum 2026-12-04 (2): what LAPTOP-VEGA's kernel.log showed, round 3

`/logs/kernel.log` from LAPTOP-VEGA: RTL8168H (XID 0x541), **not** out-of-band (MCU 0x32), receive
gate open, link up at 1 Gbit/s. The chip sent 60 frames (all descriptors completed) and received
64 frames (none bad), but no DHCP lease; reception stopped at exactly 64 frames (= our receive
ring) and stayed there. So frames move both ways; the open questions are whether our frames are
correct on the wire and why the ring does not come round.

Changes, all from Linux r8169_main.c (read verbatim 2026-12-04):
- TxConfig gets `TXCFG_AUTO_FIFO` (bit 7) on the 8168G family and the 8125, as Linux
  `rtl_set_tx_config_registers` does for every 8168E-VL and later; without it (and without the
  FIFO sizes) the chip completes descriptors of frames that may not leave intact.
- The 8168G/H start sequence (`rtl_hw_start_8168` + `rtl_hw_start_8168g` / `_8168h_1`):
  MaxTxPacketSize = EarlySize, interrupt mitigation off, FIFO sizes (ERI 0xC8/0xE8), pause
  thresholds, packet filter reset, ERI 0x5F0/0x2F8/0xC0/0xB8/0x1B0/0x2FC, and on the 8168H the
  MAC OCP settings including the 1 ms timer from the PHY's counter. Not done: the ePHY table,
  ASPM and PCIe power states (DLLPR, MISC_1, L2/L3): they concern the PCIe link.
- The chip's interrupt status is acknowledged on every poll (interrupts stay masked), as Linux's
  handler does; a latched "receive descriptors unavailable" or FIFO overflow could hold the
  receiver. Receive descriptors get `opts2` cleared before going back (`rtl8169_mark_to_asic`).
- PCIe "Enable No Snoop" is switched off for the chip: our rings and buffers are in normal
  cached memory, so all its DMA must be snooped.
- Log: the first 32 received and 16 sent frames (addresses, type, IP, ports, DHCP message type)
  for any NIC; `net.diag` adds the receive ring state, the interrupt status bits seen, TxConfig,
  and what the start-up did.

## Addendum 2026-12-04 (3): received data is zeros, round 4

LAPTOP-VEGA's third `kernel.log` (frame log): the RTL8168H receives frames with plausible lengths
(60 for ARP, 590 for the router's DHCP OFFER), but the contents of most are **all zeros**. A few
are right (the router's first ARP, one OFFER, after which our REQUEST went out). One frame had
the IP header of a DHCP reply but the length of an ARP frame. After one pass through the
64-entry ring nothing more is received, without any overflow bit. Every one of these is what a
chip whose DMA is **not coherent with the CPU caches** produces: the CPU reads zeros from its
cache where the chip wrote to memory, and the chip reads stale descriptors from memory where the
CPU wrote to its cache (so after the wrap the chip never sees the buffers we gave back). PCIe
"Enable No Snoop" was already off, so the exact cause is open (the chip, the platform, or a
firmware DMA protection).

Changes (they are correct on coherent DMA too):
- **Descriptor rings mapped uncached** (`map_mmio` alias of the ring pages, as Linux's
  `dma_alloc_coherent` does on platforms that need it); the cached HHDM alias is flushed after
  init and not touched again. Flushing cached descriptors instead would write whole 64-byte
  lines back and could overwrite the chip's status in neighbouring descriptors.
- **Data buffers** are flushed (`clflush`) after we fill a transmit buffer and before we read a
  received one.
- **Relaxed Ordering** (PCIe DevCtl bit 4) is switched off as well as No Snoop; the found value
  is logged.
- **Checks in every received frame**, counted in `net.diag`: "stale in cache" (the cached first
  16 bytes differed from memory: DMA was not snooped), "late" (data still zero after the
  descriptor said done, arrived within 200 µs), "never" (stayed zero; the frame is dropped
  instead of handed to the stack). The ring and buffer physical addresses are logged.
- **VT-d** (`kernel/src/iommu.rs`): every DMAR remapping unit is logged (translation, interrupt
  remapping, protected memory regions, fault status). DMA translation and protected memory
  regions left on by the firmware are switched off before the drivers start, as Linux does when
  it does not use the IOMMU (`iommu_disable_translation`, `iommu_disable_protect_mem_regions`;
  VT-d specification chapter 11 for the registers). Interrupt remapping is left as found.
- Tests: qemu 129/129; `boot-kernel-log-uefi` now runs with QEMU's `intel-iommu` (DMAR parsed,
  unit logged, network unaffected). The switch-off paths only run where firmware leaves
  translation or protected memory on; QEMU starts with both off, so they are not exercised here.
  Non-coherent DMA cannot be produced in QEMU either: whether the RTL8168H now works is for
  LAPTOP-VEGA to show (the `net.diag` counters say which of the causes it was).

## Addendum 2026-12-04 (4): data goes elsewhere, round 5

LAPTOP-VEGA's fourth `kernel.log` (another network, 192.168.2.x): VT-d units present but
translation and protected memory off; PCIe DevCtl had Relaxed Ordering on (now off). Of 64
completed receive descriptors, 6 had data and 58 had **none: "stale in cache 0, late 0, never
58"**. So the CPU caches were not the cause (addendum 3 is kept: it is correct and costs
little); the chip reports frames whose data it does not write into the buffer the descriptor
names. Again one data/length mismatch (a DHCP reply header in a 60-byte completion), and again
nothing after one pass through the ring.

Next step, measurement plus one guarded change:
- The first 80 receive completions are logged raw: slot, opts1, opts2, the buffer address read
  back from the descriptor (marked WRONG if the chip changed it), the set of buffers whose first
  bytes changed since the previous completion, and the slot's first 8 bytes. This shows where
  the data goes and whether the chip writes into the address field.
- The buffer address is written again on every refill (Linux writes it once), so a chip that
  overwrote it gets it back.
- `net.diag` shows the receive ring address as the chip's register holds it.

## Addendum 2026-12-04 (5): fifth log, round 6

The raw trace of round 5 had a bug (it logged every look at the next descriptor, including the
ones still owned by the chip, and used up its 80 lines on those). What it still showed: the
buffer address in the descriptors is never changed by the chip (so rewriting it is harmless
but not the fix), and one completion carried an ARP header with the length of the DHCP OFFER
that followed: data and status of neighbouring frames get out of step. Of 64 completions, the
6 with data were broadcast or addressed to us; the rest were most likely multicast traffic
(mDNS, SSDP, IPv6) on that network.

Changes:
- **No multicast reception** on the r8169 (RxConfig without AcceptMulticast, MAR filter 0). The
  stack runs IPv4 DHCP, ARP, UDP and TCP, which need only broadcast and our own address. If the
  dataless completions were the multicast frames, they are gone, and with them the shift.
- The trace now logs only completed descriptors (first 80).
- `net.diag` reports any non-zero dwords in the rest of the receive ring's page (a chip that
  does not wrap at EOR would write its status there; the ring has stalled after exactly 64
  completions in every LAPTOP-VEGA log).

## Addendum 2026-12-04 (6): the chip runs past a 64-entry ring, round 7

LAPTOP-VEGA's sixth `kernel.log`, with the fixed trace, finally shows the fault:
- All 64 completions carry the same status, `0x3201c040`: 64-byte broadcast ARP frames (a host
  on that network scans the subnet, so they come in dozens). So every completion is a real frame.
- The data went into other buffers than the completed descriptor names (15 to 18 slots
  further on); when we reached those slots later, we found that old data there.
- **The chip does not wrap at the end-of-ring bit of a 64-entry ring.** It keeps writing
  statuses past the ring's end (11 dwords at 2.7 s, 196 at 15 s): into descriptors with no
  owner bit and buffer address 0, so its DMA writes frames to physical address 0, and beyond
  the page it would read frame bytes as buffer addresses. The log ends just after 15 s, and the
  owner saw VICE crash: memory corruption by the network chip is the likely cause. The same
  happened in all earlier rounds (the ring "stalled" after 64 frames).
- **Change:** 256 descriptors per ring, 16 bytes each, exactly one 4 KiB page: what Linux uses
  (`NUM_RX_DESC`/`NUM_TX_DESC` = 256), so the only geometry this chip is known to work with.
  If the chip wraps at 256 on its own instead of at the end-of-ring bit, it now stays within
  our ring.
- `net.diag` counts completed descriptors that are not next in line ("completed out of
  order"). The raw trace (first 80 completions) lists the buffers whose first bytes changed.
- Still unexplained: why the data went to other slots. The next log shows whether that was a
  consequence of the 64-entry ring.

## Addendum 2026-12-04 (7): review, round 8: other drivers' DMA, Linux order, receive test

LAPTOP-VEGA's seventh `kernel.log` (256-entry rings): the owner got an address once, lost it after
loading WiC64 programs, VICE crashed, and the log ends right after 15 s (as in round 7). A review
of the r8169, AHCI, xHCI and HDA code and of this ADR changed the reading of rounds 5–7:

- **Other drivers could write into the NIC's memory.** The AHCI driver allocated a command list /
  FIS page per port and freed it for every port without a disk while `PxCMD.FRE` stayed on and
  `PxFB` still pointed at page + 0x400. LAPTOP-VEGA has an AHCI controller with 4 empty ports, set
  up just before the network; the allocator reuses freed pages first, so the NIC's receive ring
  most likely sat on such a page. The first stray dword reported in round 6 was at **+0x400** of
  the ring page: exactly where the HBA writes received FISes. That reading replaces "the chip
  ignores the end-of-ring bit" (addendum 6), which is withdrawn. The same pattern existed for an
  xHCI control transfer that timed out (buffer freed, TD still queued), the HDA stream and
  CORB/RIRB on error paths, NVMe after a failed bring-up and e1000 when the transmit queue did
  not enable.
- **The trace distorted what it measured.** Scanning all buffers and logging a line per
  completion put the driver 15–18 frames behind the chip, which is what "data in buffers 15–18
  slots further on" showed: the chip was simply ahead. "The data went to other buffers" stays
  **unconfirmed**. What stands is the `never` count of rounds 4–6 (58 of 64 in log 6, measured
  without the trace): completions whose own buffer held no data when read.

Changes (one build, one owner test):
- **DMA stopped before memory is freed** everywhere: AHCI `PortState` has a `Drop` that stops
  the port (ST, FRE off) and zeroes PxCLB/PxFB, and ports are set up together, then get up to
  100 ms of debounce for `DET` before an empty one is released (all ports' DET are logged).
  xHCI stops the endpoint and moves its dequeue pointer after a control or bulk timeout (a
  control buffer that cannot be released this way is leaked, never freed), and halts the
  controller if it does not start. HDA `Stream` and the CORB/RIRB rings have a `Drop` that stops
  the engine and clears the base addresses. NVMe disables the controller on any failure after
  enable; e1000 turns receive off if transmit does not enable.
- **r8169 back to Linux, experiments removed:** rings are plain cached `DmaBuf`s again (x86 DMA
  is coherent, round 5 showed "stale 0", and one page mapped WB and UC at once is unsupported on
  Intel), no clflush, no trace, no address rewrite, multi-descriptor fetch and multicast
  acceptance as Linux (with an empty hash filter), no safety stop. Kept: 256-entry rings, the
  counters (good, bad, empty, descriptor unavailable, FIFO overflow) and the frame log.
  Start-up in Linux's `rtl_hw_start` order: unlock, ASPM/CLKREQ off (Config2 bit 7, Config5 bit
  0), CPlusCmd = read & 0x2063 (CPCMD_MASK, dropping bits another OS left), chip start sequence,
  RxMaxSize, descriptor addresses, lock, TE|RE, RxConfig, TxConfig.
- **Guard page:** the receive ring is page 0 of a two-page buffer; page 1 must stay zero.
  `net.diag` reports it clean or the dirty dwords with the first offset.
- **PCIe link power:** L1 PM substates (ext. capability 0x1E, Control 1 bits 3:0), then ASPM
  (Link Control bits 1:0) off on the NIC and then its upstream port; MaxPayload, MaxReadRequest,
  DevCtl, LnkCtl and L1SS of both (and of the root port, if different) logged before and after.
- **Receive acceptance test before DHCP:** `tools/rx_blaster.py` (Windows, standard library)
  sends UDP broadcasts to port 47099 with a sequence number and byte pattern, sizes
  18/300/1000/1472, 500/s for 20 s (10,000 frames, 39 laps of the ring), then a 1000-frame
  burst and an end marker. `kernel/src/net/rxtest.rs` takes them out before the IP stack (no
  address needed) and logs per phase ok / corrupt / duplicate / missing, plus empty frames,
  descriptor-unavailable, FIFO overflows and the guard page. **Pass:** 10,000/10,000 steady
  frames ok, guard page clean, nothing corrupt or empty, burst losses only together with
  descriptor-unavailable or FIFO overflow. Then DHCP. QEMU test `ktest-rxtest-uefi`: virtio on a
  UDP socket backend, the blaster in `--qemu` mode (raw Ethernet frames), 3000 steady + 100
  burst (fits virtio's 128 buffers), must log `rxtest: PASS`.

## Addendum 2026-12-05 (8): round 9, ground truth and a variant matrix

Addendum 7's withdrawal of "the chip ignores the end-of-ring bit" was premature. Owner log 9
(round 8 build): reception stopped at exactly 256 completions, every slot re-armed, no
"descriptor unavailable"; at that moment the zeroed guard page behind the ring held 511 non-zero
dwords from offset 0. The AHCI ports were stopped in that build, so the writes came from the NIC.
241 of 256 completions had no data, at a steady ~2.4/s; all 15 intact frames were the router's.
The blaster's frames did not appear in the saved log (it was last saved at 120 s, and only an
intact test frame triggered a save).

The same laptop under Linux (owner, `ethtool -d`, `lspci -vvv`, 2026-12-05) runs the chip with
RxConfig `0x0002cf0e` and TxConfig `0x57100f80` as here, ASPM and L1 substates off, MaxPayload
128, MaxReadReq 4096, Relaxed Ordering **on**, No Snoop off. Different from VICEBOOT: RxMaxSize
`0x4000` (16 KiB buffers), rings above 4 GiB (`0x1_1724_2000`), MISC `0x3f` (bit 22 clear; ours
`0x0040003f`), CPlusCmd `0x2061` (receive checksum on), Config2/Config5 `0xbc`/`0x03`, interrupts
on (MSI-X).

Round 9 measures; it does not explain:
- **Ground truth per completion.** Every receive buffer is filled with 0xA5 before the chip gets
  it; each completion is classified as intact (plausible Ethernet header, CRC not 0xA5),
  untouched (all 0xA5), zeroed or partial. The first 8 non-intact completions (and 2 per matrix
  variant) are logged with slot, opts1, opts2, the address read back from the descriptor and 64
  bytes of the buffer; after the 8th, every chip-owned buffer that is not all 0xA5 is logged
  (data no completion accounts for).
- **Landing zone** instead of the zero guard page: the ring is followed by 15 pages of armed
  descriptors (OWN | EOR | size), all pointing at one 0xA5 sink buffer. The first statuses
  written there are logged with the zone index, opts1/opts2, 64 bytes of the sink and the last
  ring descriptor as memory holds it. Index 0 only, and the chip then continues at the ring
  start, means it reads the flags and wraps one descriptor late; higher indices mean it runs on.
  Outside the matrix a zone hit switches receive off at once.
- **Registers 0x00..0xFF** are logged after start-up and after the matrix, in `ethtool -d` form.
- **Variant matrix**, started when 50 completions of a blaster frame size (346/1046/1518 bytes
  with CRC, data or not) were seen, or by the command-line word `r8169.matrix`: for each variant a
  full reset and start, 4 s (V5 6 s), one line `r8169.matrix: V<k> <name>: completions / intact /
  untouched / zeroed / zone hits / laps / RDU / FOVW (...)`. V0 current settings; V1 without
  RxConfig bit 14; V2 RxConfig `7<<13 | 7<<8`; V3 16 KiB buffers, size field 0x3FFF, RxMaxSize
  0x4000; V4 minimal start (reset, rings, receive gate, TE|RE, RxConfig; RxMaxSize and TxConfig
  kept); V5 1024-entry rings; V6 everything at or above 256 MiB; V7 the Linux register values
  (MISC bit 22 off, receive checksum on); V8 V3 + V6 + V7. The IP stack gets nothing meanwhile
  (the device reports its link down). Then the first variant with >= 99 % intact, >= 2 laps and
  no zone hit is started again (`r8169.matrix: using V<k>`) and DHCP restarts when the link comes
  "up"; if none passes, receive stays off and the log says so.
- **Test plumbing:** `rx_blaster.py --loop` sends phase-4 frames until Ctrl-C, started before the
  laptop boots. While blaster frames arrive (seen intact, or by size in the driver) a status line
  is logged and the log saved every 5 s, the matrix lines repeated every 60 s; the matrix lines
  also trigger saves. VICE: Network menu → Receive test (its last entry) shows these lines.

Not run on the RTL8168H yet: QEMU has no model of the chip. The QEMU case `ktest-rxtest-uefi`
covers the blaster phases and `--loop` on virtio.

## Addendum 2026-12-05 (9): what round 9 measured (owner log 10)

LAPTOP-VEGA, `rx_blaster.py --loop` at 500 frames/s started before boot, round 9 build:
- **Boot start (V0 settings):** completions with a correct status (`opts1` FS|LS, plausible
  length, `opts2 0x40000000`) left their own buffer **untouched** (all 0xA5); the descriptor
  still held its own buffer address. The data was in **other, chip-owned buffers** (19 and 20,
  while the chip completed slots 1–8): "data goes to other buffers" is now measured, not inferred.
- **Matrix (each variant a full reset and start, ASPM/L1SS already off):** V0, V3, V4, V5, V6,
  V7 and V8 all 100 % intact (2005–3010 completions, 2–7 laps, no zone hit, no stray data). V1
  (multi-descriptor fetch off): 1600 of 1791 intact, 190 partial (another frame's data in the
  buffer), 203 descriptor-unavailable. V2 (RxConfig `7<<13 | 7<<8`): the boot fault again,
  stronger: 241 of 256 untouched, data in every 4th chip-owned buffer, and then statuses written
  into the landing zone descriptors 0, 1, 2, 3, ... in turn (1751 hits): the chip did not wrap
  at EOR, and the last ring descriptor (255) stayed armed.
- **After the matrix (V0 again):** `using V0`, DHCP lease 192.168.178.122 at 39 s, then 35,507
  of 35,509 stream frames intact over 70 s with no new loss (the 2 corrupt and ~19,000 missing
  date from boot and the matrix, when the stack got nothing).
- Order at boot: the chip was started while ASPM L1 and L1 substates were on (LnkCtl `0x0142`,
  L1SS `0x...1f` on the NIC and the root port); they were switched off after the start. In the
  matrix every start happened with them off. V0's settings are otherwise identical.

## Addendum 2026-12-05 (10): link power off before the chip starts

Decision from addendum 9: the r8169 driver switches PCIe ASPM and L1 substates off (NIC, then
its upstream port) **before** the first chip start, as Linux does at probe; until round 9 it did
so after the start. Nothing else changes in the start: V0's settings passed in the matrix. The
diagnostics stay (0xA5 fill and classification, landing zone, register dump); the variant matrix
runs only with the command-line word `r8169.matrix` (in `limine.conf`) plus blaster frames.
Owner check: boot with only the cable (no blaster); a DHCP lease straight away confirms the
order. If not, the fallback is a second start after the first (it worked in the matrix, the
reason is not known); not built.

## Addendum 2026-12-05 (11): restart until healthy, quarantined rings, start modes (review W1, C1, C2)

Round 10 result (owner log, 2026-12-05): ASPM off before the start did **not** help. At boot, 240
of 255 completions had untouched buffers, and a landing-zone hit came at the end of the first lap
(`docs/issues/network-wic64-review.md` section 2).

Decisions:
1. **Restart until healthy (W1 item 1, C1).** Outside the variant matrix, the driver requests a
   restart when:
   - a completion has a good status but a buffer still all 0xA5 (`Untouched`, the boot-start
     signature);
   - a status lands in the landing zone;
   - a guard area is dirty.

   The chip stops at once (ChipCmd 0, bus master off). The next timer tick does a full
   `bring_up(V0)` with new rings, which resets the chip, sets the rings, then switches bus master
   on and TE|RE. Up to **3 restarts per boot**; the fourth violation stops the chip for good
   (`net: off`, ADR 0026). Each restart is logged (`r8169.restart:`). The device's restart count
   is part of `NetDevice`: the stack restarts DHCP when it changes and there is no address.
   After a (re)start, 64 intact completions without an untouched one give one
   `r8169.health: ... healthy` line, so the log says which start worked.
2. **Quarantine (W1 item 2, C2).** Rings replaced on an r8169 are never freed: `reinit` moves
   them to a per-device quarantine list. The chip has written to addresses it cached from old
   rings, so their memory must never be reused. That is a few hundred KiB per restart (bounded
   by the 3 restarts). In the matrix it is up to ~10 MiB (V3/V8 have 16 KiB buffers, V5 has
   1024 entries), and only with `r8169.matrix`. The total is logged with each restart.
3. **Start modes for the boot start (W1 items 3, 4)**, `cmdline: r8169.boot=<mode>`; default
   `plain`, the current start. They are not matrix variants: every matrix start is a re-start
   and passes, so what has to be compared is the first start at boot. The restart count and the
   `r8169.health` line give the result without a blaster.
   - `twice` (review V9): `bring_up(V0)` twice in a row at boot, the first rings quarantined.
   - `link` (review V10): no start until the PHY reports link, plus 1 s.
   - `linux` (review item 4): Linux's order, checked against `r8169_main.c` (2026-12-05; list in
     `docs/resources.md`):
     - before the reset, Linux `rtl8169_cleanup` (VER_40+): interrupts masked and acked, the
       RxConfig accept bits cleared, the receive gate closed, 2 ms, TX FIFO empty (TxConfig bit 11)
       and RX/TX empty (MCU bits 4|5), each waited ≤ 4.2 ms, 2 ms more, then `CmdReset`;
     - our start skips these steps of `rtl_hw_start_8168h_1` / `rtl_hw_start`, which this mode
       adds: the ePHY table `e_info_8168h_1`, ASPM entry latency 0x27 (PCI config byte 0x70F),
       DLLPR PFM_EN and TX_10M_PS_EN off, MISC_1 PFM_D3COLD_EN off, Config3 Rdy_to_L23 off, and
       the EEE TX idle timer (MAC OCP 0xE048 = MTU + 46).

     Not done: the PHY firmware patch (`rtl8168h-2.fw`, a binary blob) and Linux's PHY parameter
     writes, which depend on it.
   Probe facts not read verbatim (`rtl_init_one` order) are not relied on.

Owner test: boot normally and with each mode. Per boot, `r8169.restart` lines (or none) and
`r8169.health` say whether the boot start worked. The default stays `plain` with automatic
restarts until a mode proves itself.

## Addendum 2026-12-06 (12): the 8168H starts twice by default; healthy means a wrapped ring

Owner tests on LAPTOP-VEGA (RTL8168H, XID 0x541), build `3329567`, cable in (logs kept by the owner,
not in git):

| Start mode | Boots | Result |
|---|---|---|
| `plain` | 3 | The second received frame (ring slot 1, 594 bytes with CRC, the router's DHCP reply) completed with a good status and an untouched buffer, in 3 of 3 boots, with the same descriptor value (`opts1 0x34044252`). One automatic restart each; lease about 100 ms later, before VICE's READY. No further fault in 35-154 frames. These three logs were replaced in the folder by the owner and are not kept; the numbers are from the analysis on 2026-12-06. |
| `linux` | 1 | The same fault in slot 1, one restart, lease at 984 ms. |
| `link` | 1 | Started at 1890 ms after 1 s of link: the same fault, one restart, lease at 1993 ms (after READY). |
| `twice` | 6 | No fault, 0 restarts, lease at 882-888 ms. One boot with `rx_blaster.py --loop`: 79,884 frames, the stream's 79,575 frames (sequence 6757-86331) all intact, none missing, 312 ring laps, no landing-zone hit, no descriptor-unavailable or FIFO-overflow event. |

Conclusion: on this chip the first start after the firmware hands it over is bad at the second
frame, whatever the link state and with or without Linux's FIFO drain and 8168H steps; any
second start is clean, whether it is the automatic restart or `twice`. The cause is not known.
The fault at the end of the first lap (addenda 6, 9) did not occur after a second start (312
laps). Every boot reached the C64; the WiC64 got the address of the DHCP server (owner photos,
review W2).

Decisions:
1. **`twice` is the default on the 8168H family** (the driver's `h` chips, XID 0x541 and
   0x6c0). Other Realtek chips keep `plain` until one is tested; nothing shows that they need
   it. `r8169.boot=plain|twice|link|linux` overrides it, and `r8169.order:` says which mode ran
   and whether it came from the command line. The automatic restarts (addendum 11) stay as the
   safety net. `link` and `linux` stay for comparison but are not candidates: each showed the
   fault.
2. **`r8169.health` waits for a wrapped ring**: the first intact completion of the second lap
   (ring size + 1 intact completions since the start), not 64. 64 was below one lap, so the line
   could appear before the lap-end fault had had a chance to happen. `check_zone` runs before
   every completion, so a status written behind the ring stops the chip before the line can be
   logged. On a quiet network the line now comes after several minutes (about 120 frames in
   2 minutes on the owner's LAN).
3. **`blaster-size` is labelled with its sizes** (346/1046/1518 bytes with CRC). The blaster
   sends four sizes in turn; the fourth (18-byte payload) is a 64-byte minimum frame like ARP
   and is not counted, so the counter is 3/4 of the stream (59,682 of 79,575 in the blaster
   run). The counter was right, its label was misleading.

Verified on LAPTOP-VEGA (build `38ed44d`, one boot of about 4.5 minutes, no `cmdline:` word, quiet
LAN): start mode twice by default, no restart, 258 frames with 0 untouched/zeroed/partial and
0 landing-zone hits, the health line after the ring wrapped (257 intact completions, about
4 minutes). No QEMU test can cover it (no model of the chip). Not verified: any other Realtek
chip (DESKTOP-ORION's RTL8125 has not run VICEBOOT).
