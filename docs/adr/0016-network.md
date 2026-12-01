# ADR 0016: Network: smoltcp, polled drivers behind one trait, tested end to end through NAT

Status: accepted, 2026-12-01 (Phase 7). Scope per ADR 0010.

## Decisions

1. **smoltcp 0.14 (0BSD)**, pinned, `no_std` + `alloc`. Features: IPv4, DHCPv4, DNS, TCP, UDP,
   ICMP (automatic echo reply). No IPv6 for now: home networks always have IPv4, and VICE's
   network features (binary monitor, ethernet emulation) are IPv4. It can be added by feature flag.
2. **One `NetDevice` trait** (MAC, link, `send`, `recv` of whole Ethernet frames), all drivers
   **polled**. The stack is polled by the 1 kHz timer tick (`try_lock`, never waits) and by every
   socket call. That gives ≤ 1 ms latency without per-NIC interrupt code (MSI-X etc.); interrupts can
   come later if throughput needs them.
3. **Address**: DHCP by default; `net=static:A.B.C.D/P,GW` on the kernel command line for a static
   address. The settings UI (Phase 10) writes it into `limine.conf` on the boot partition (writable
   since Phase 4).
4. **Kernel sockets** (`net::tcp`, `net::udp`): non-blocking listen / connect / send / recv / close,
   bind / send_to / recv_from. These are what the Phase 8 BSD socket syscalls wrap.
5. **Drivers in Phase 7**

   | Driver | Chips | Tested |
   |---|---|---|
   | `virtio` | virtio-net 1.0 (modern PCI) | QEMU BIOS+UEFI, VirtualBox |
   | `e1000` | 8254x, 82574L/82583, 82575/82576/I210/I211 | QEMU e1000 (BIOS+UEFI), e1000e, igb; VirtualBox 82540EM |
   | `rtl8139` | RTL8139 | QEMU BIOS+UEFI |
   | `r8169` | RTL8169/8110, RTL8111/8168, RTL810x, RTL8125, RTL8126 | **not tested**: no emulator; LAPTOP-VEGA (RTL8168) and DESKTOP-ORION (RTL8125) pending |
   | `usb::cdc_net` | USB CDC ECM adapters | QEMU usb-net BIOS+UEFI |

   Driver notes: QEMU's 82576 writes back only **advanced** receive descriptors, so the igb family
   uses those (real igb chips take both). The igb PHY may come out of reset powered down, so it is
   powered up and auto-negotiation restarted over MDIO. The r8169 driver is the documented register
   layout plus the general start-up of Linux's r8169, without per-revision tuning tables (those need
   the actual chip).
6. **Open in Step 1 (ADR 0010) and why:** CDC **NCM** (needs NTB framing; no emulator, an NCM
   adapter is needed to test), **RTL8152/8153** and **AX88179** USB vendor protocols (only real
   adapters can test them; many RTL8153 adapters also offer a CDC ECM configuration, which already
   works), Intel **igc** (I225/I226) and **I217–I219** (PCH, PHY/ULP handling). These are written
   when test hardware is available, not blind. Until then they show up as unsupported in the boot
   report, and USB CDC ECM adapters are the fallback.

## Testing

`ktest-net`, for each NIC: link, DHCP lease (10.0.2.15/24 via 10.0.2.2 on QEMU slirp and VirtualBox
NAT), then against a host side run by xtask:
- **guest → host TCP**: the guest connects to 10.0.2.2:47007 and must receive the host's random
  nonce;
- **UDP round trip**: datagram to 10.0.2.2:47008, reply with the nonce;
- **host → guest TCP**: the host connects through a port forward to the guest's echo server and
  must get 64 KiB of random bytes back unchanged.

QEMU: virtio-net (BIOS, UEFI, and static IP), e1000 (BIOS, UEFI), e1000e, igb, rtl8139 (BIOS,
UEFI), usb-net (BIOS, UEFI). VirtualBox NAT: 82540EM and virtio. There the host side is a
PowerShell script on Windows, because WSL2 in NAT mode can't reach Windows' localhost. VirtualBox
7 needs `--nat-localhostreachable1 on` for 10.0.2.2 to reach the host.

## Alternatives

- Own TCP/IP stack: no. smoltcp is maintained, small, `no_std`, and the SPEC names it.
- lwIP (C): would need the C toolchain in the kernel; smoltcp is Rust and fits the polled design.
- Interrupt-driven NICs now: more code per chip, no measurable need yet (64 KiB echo in 2–10 ms).
