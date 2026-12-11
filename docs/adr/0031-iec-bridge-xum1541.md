# ADR 0031: IEC bridge via xum1541 / ZoomFloppy (Phase 11.1), draft

Status: **draft, planning only, no code** (2026-12-06). To be reviewed by the
owner before Phase 11 starts. Facts marked *(verify)* come from memory or the
SPEC and must be checked against the sources (rule 5) before code relies on
them.

## Context

SPEC §11.1: real 1541/1571/1581 drives on the original IEC DIN-6 cable, through
the xum1541 USB protocol (ZoomFloppy-compatible), integrated with VICE's
existing real-device (OpenCBM) support. The owner owns a ZoomFloppy/xum1541
(SPEC header: "Do I own a ZoomFloppy / xum1541 for testing? `yes`").

What VICE already has (read in `vice/`):

- `src/opencbmlib.c` loads the OpenCBM library with `vice_dynlib_open` and
  takes exactly 13 functions: `cbm_driver_open`, `cbm_driver_close`,
  `cbm_get_driver_name`, `cbm_listen`, `cbm_talk`, `cbm_open`, `cbm_close`,
  `cbm_raw_read`, `cbm_raw_write`, `cbm_unlisten`, `cbm_untalk`,
  `cbm_get_eoi`, `cbm_reset`.
- `src/serial/realdevice.c` calls them from the KERNAL serial traps, **one
  byte per `cbm_raw_read`/`cbm_raw_write`**. A unit is switched to the real
  drive with the resource `FileSystemDevice8..11` = real device *(verify the
  value and whether `VirtualDevices` must be on)*.
- VICEBOOT builds VICE with `--disable-realdevice` (`xtask/src/vice.rs`);
  VICE is linked statically, so there is no `dlopen`.

What VICEBOOT already has: an xHCI driver with control and bulk transfers,
bulk timeouts that abort the queued transfer (`xhci::bulk`, used by USB
mass storage), full- and low-speed devices behind hubs (HID), and user
programs reaching drivers through `/dev` files and ioctls (`user/dev.rs`).

## The limit (to repeat in every user-facing text)

This works at **KERNAL protocol level**: LISTEN/TALK/OPEN/CLOSE and byte
transfers with EOI. Anything that depends on cycle-exact timing between the
C64 and the drive does **not** work: fastloaders (game and demo loaders,
cartridge turbos, JiffyDOS and other speeder ROMs), custom drive code that talks
its own bus protocol, copy protections that check bus timing, and
nibbling. Drive memory commands (`M-R`, `M-W`, `M-E`, `U1/U2`, `B-P`) do work,
since they are ordinary command-channel traffic. The compatibility table
(`docs/protocols/iec-bridge.md`) gets one row per tested program class.

Speed: VICE moves one byte per call, and each call is at least one USB
command/response round trip on a full-speed device (about 1–3 ms *(measure)*).
That is roughly the speed of a stock 1541 (≈ 400 B/s), not faster. Read-ahead
in the shim would be faster but can lose bytes when the program sends
UNTALK and later continues the channel; not planned unless measurements show
a safe case.

## Decision (proposed)

### Kernel: an xum1541 driver behind `/dev/iec0`

- USB: match the xum1541 by VID/PID (`0x16d0:0x0504` *(verify)*), claim its
  vendor interface, find the bulk IN/OUT endpoints from the descriptors (not
  hard-coded numbers). Send the control requests for init/reset/shutdown
  and the bulk command header + payload as the protocol defines them
  *(verify against OpenCBM `xum1541` plugin and firmware headers, and the
  Rust `xum1541` crate)*.
- Long waits: a drive can take seconds (seek, directory, error recovery).
  Bulk IN uses a per-command timeout (protocol-defined or ≥ 10 s) and the
  existing abort path; a timeout returns an error to the caller and logs one
  line (as the mass-storage timeouts do since f5c14b2), never hangs the
  kernel. Locks taken from the timer path follow ADR 0030.
- Firmware check at attach: read the version/capabilities the device reports;
  refuse firmware older than the version OpenCBM requires *(verify)*, with a
  log line and a line in Hardware and drivers.
- `/dev/iec0` ioctls one-to-one with the 13 functions: listen, talk, open,
  close, unlisten, untalk, raw read, raw write, get EOI, reset, plus
  "driver name" and "status". The kernel owns the device; one opener at a
  time (`EBUSY` otherwise).
- The protocol code is a `shared/xum1541` crate (no_std, transport trait:
  `control`, `bulk_out`, `bulk_in`), so host tests and a simulator run the
  same code (see Tests).

### Userland: a 13-function OpenCBM shim, not a port of OpenCBM

- `vice-port/` gets `opencbm_vb.c`: the 13 functions, each one ioctl on
  `/dev/iec0`; `cbm_driver_open` opens the file, `cbm_get_driver_name`
  returns `"xum1541 (VICEBOOT)"`.
- The overlay makes `vice_dynlib_open(ARCHDEP_OPENCBM_SO_NAME)` and
  `vice_dynlib_symbol` resolve to these static functions (VICE is static).
  This is one small overlay file, no change to `opencbmlib.c`.
- Build VICE with `--enable-realdevice` instead of `--disable-realdevice`.
- Menu: under Drives, "Unit 8–11: real drive (USB)" when `/dev/iec0` exists,
  greyed out with the reason otherwise; the limit above in one line.

### Alternatives considered

1. **Port OpenCBM's client library + xum1541 plugin to userland** over a
   generic USB passthrough (a `usbfs`-like `/dev/bus/usb`). Most faithful,
   reuses tested code (OpenCBM is GPL-2.0 *(verify)*, compatible with
   VICE). Rejected for now: needs a general user-space USB interface in the
   kernel (much larger than one driver), plus OpenCBM's plugin loader,
   libusb shim and config files; VICE uses 13 functions of it.
2. **Implement the API in Rust behind a C ABI in userland**, on a raw bulk
   ioctl. Same amount of protocol code as the proposal, but needs the raw
   USB interface from (1) and puts timeout handling in user space.
3. **Proposal (kernel driver + thin shim).** Smallest new surface, the
   kernel keeps ownership of USB and its timeouts, and the protocol crate is
   testable on the host and reusable for the own bridge hardware (11.0 TCP
   transport).

If later tools need more of OpenCBM (nibtools, `cbmctrl`-like utilities),
alternative 1 can be added on top without changing VICE's path.

## How to test

### Without hardware (in `cargo xtask test qemu`)

- **Host unit tests** (`host-xum1541`): the protocol crate against a scripted
  transport: command encodings, EOI and status handling, timeouts, short
  reads, a device that disappears mid-transfer.
- **Simulated drive in the kernel test** (`ktest-iec`): the protocol crate
  over a fake transport that implements an xum1541 plus a KERNAL-level 1541
  model (LISTEN/TALK, command channel with `I0`, `$` directory, PRG read,
  SEQ write, error channel, `M-R`) backed by a D64 from the test fixtures.
  Exercises `/dev/iec0` and the ioctls from a user program.
- **VICE end to end** (`ktest-vice-iec`): VICE with unit 8 on the real
  device; BASIC `LOAD"$",8` and `LOAD"TEST",8` by key script; the C64 screen
  checked over VICE's monitor as `vice-keyboard-monitor` does. The fake
  drive serves the D64.
- **USB path in QEMU, optional**: QEMU has no xum1541 model. QEMU's
  `usb-redir` device over a socket chardev could connect a host-side
  simulator speaking usbredir; this would test descriptor parsing and the
  xHCI path too. Cost: a usbredir implementation in the simulator. Decide
  after the fake-transport tests exist.

### With hardware (owner, ZoomFloppy + real drive)

- **Host check first** (Windows/Linux PC with OpenCBM): `cbmctrl detect`,
  `cbmctrl dir 8` confirm firmware, cable and drive, so a VICEBOOT failure
  isn't a hardware problem. Record the firmware version.
- **QEMU with the real device** (developer PC): attach the ZoomFloppy to WSL
  with `usbipd-win`, pass it to QEMU with `usb-host` (VID/PID filter). A
  `cargo xtask test hw-iec` case runs `ktest-iec` against the real drive
  with a known test disk (directory, load, save to a scratch disk, error
  channel). Not part of `test qemu` (needs the device).
- **VirtualBox**: a USB filter on the VID/PID in a `viceboot-test-*` VM
  (Extension Pack installed) runs the same case on the EFI and BIOS images.
- **Real PC**: LAPTOP-VEGA boot, menu, `LOAD"$",8`, a few programs from the
  compatibility list, timings recorded (bytes/s) for the table.

## Open points for the owner

- Which drives are available for tests (1541, 1541-II, 1571, 1581)?
- The ZoomFloppy's firmware version (from `cbmctrl` or its label), so the
  minimum version is known before the driver is written.
- Is a test disk that may be written to acceptable for the hardware runs?

## Sources to verify before code (rule 5, `docs/resources.md`)

- OpenCBM: https://sourceforge.net/p/opencbm/ and the mirror
  https://github.com/zeldin/OpenCBM (license, xum1541 plugin, firmware
  protocol headers)
- Rust crate `xum1541`: https://docs.rs/crate/xum1541 (license, protocol
  constants)
- *IEC Disected* (`docs/commodore-iec-disected.pdf`, local, not committed)
  for the bus-level behaviour of the simulated drive.
