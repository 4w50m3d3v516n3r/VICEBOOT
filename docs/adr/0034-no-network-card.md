# ADR 0034: PCs without a network card

Status: accepted, 2026-12-11 (owner: "if a system has no network card, check beforehand and find
another solution instead of insisting on a network card; maybe a short message that no network
card was detected and that certain features will not work").

## Context

VICEBOOT runs on PCs whose network chip it has no driver for (ADR 0010's support matrix), with
`nonet` (ADR 0026), and in VirtualBox's default VM, which has no network card. On all of them VICE
logged two errors at every start:

```text
vice_network_server(): listen() failed: Network is down
monitor_binary_activate(): could not initialize listening socket
```

The binary monitor is on by default on VICEBOOT (ADR 0019), and the kernel's `listen` returned
`ENETDOWN` when there was no network stack. Linux lets a program listen on `0.0.0.0` with only
loopback. Consequences:
- a saved "telnet monitor on" could not be set on such a PC (VICE skips a resource whose set
  function fails; the rest of `vicerc` is still used);
- `ktest-vice-efi` failed on VirtualBox (VICE's error lines), PROGRESS "Known failures";
- the user was not told why WiC64 or RS232 over TCP did nothing.

## Decision

1. **The kernel's `listen` works without a network** (`kernel/src/user/sock.rs`), as on Linux
   with only loopback: the socket listens and nothing ever connects, so `accept` has nothing
   (`EAGAIN` when non-blocking) and `poll` reports nothing. Nothing in VICE has to know about it,
   and settings stay as saved, so they work again on a PC with a network card. A real error from
   the network stack (other than "no network") still fails `listen`.
2. **VICE asks the kernel**: `VB_IOC_NET_STATE` on `/dev/vbvideo` returns 0 (no network card
   found), 1 (switched off: `nonet`, or a driver stopped its chip) or 2 (a network card is in use).
3. **A short notice** when the answer is 0 or 1: two lines in the bottom border, for the first
   10 s after VICE's first frame, not while the menu is open:
   `No network card detected:` (yellow) / `WiC64, RS232/TCP, monitors won't work.` (white), in
   the C64 character set on black. It is drawn into the frame only for the present ioctl and taken
   out again right after (`video.c`), so VICE's own frame, the frame dumps and every comparison
   with Linux stay as they were. VICE's log gets `VICEBOOT: no network card detected: ...`
   (or `network switched off`).
4. **The settings menu** shows it as well: Network → IP address says `no network card` or
   `network off`; RETURN on it explains which features need the network.

## Alternatives

- **Switch the network monitors off by default when there is no network card**: less to listen
  on, but the setting would then differ between PCs, and a saved "on" would still fail (decision 1
  is needed anyway). Rejected.
- **A message box at start**: stops the C64 until a key is pressed, on every boot of such a PC.
  Rejected for a notice that goes away by itself.
- **Draw the notice into VICE's draw buffer**: VICE's raster cache could keep the pixels after the
  notice ends, and the frame dumps compared with Linux would change. Rejected.
- **Show it in the kernel before VICE starts**: VICE's first frame comes within about a second and
  covers it; the normal image shows no kernel output. Rejected.

## Tests

- `ktest-user-nonic-uefi` (QEMU without any network card, `-nic none`): every program in
  `/bin/tests` as on Linux, among them `listen.c` (listen, non-blocking accept, poll on a server
  socket). With the old `listen` it fails: `listen: Network is down`, want `listen: ok`.
- `nonic-uefi` (normal image, `-nic none`, a `vicerc` with the telnet monitor on and SID 6581): the
  screenshot shows the notice in the bottom border and is otherwise the same as VICE's start screen on
  Linux; after the notice the screen is exactly the Linux one; `vice.log` has the reason and
  `reSID: MOS6581` (the saved settings were used).
- `ktest-vice` `settings_menu_shows_the_network_card_state`: with a network card (QEMU) the IP
  address row is an address; without one (VirtualBox) it says so and RETURN explains it.
