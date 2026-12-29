# ADR 0031: IEC bridge: real drives through a ZoomFloppy / xum1541 or an XU1541 (Phase 11.1)

Status: **accepted** (owner, 2026-12-28: "add ZoomFloppy and XUM1541 and XU1541", on the
VICEBOOT side, not in the SDK). Written as a draft on 2026-12-06; the text below the
addenda is that draft. Where they differ, **the addenda count**: addendum 1 holds the facts
checked against OpenCBM's sources and adds the XU1541, addendum 2 the VICE side as built.

## Addendum 1 (2026-12-28): facts checked, XU1541 added, a crate for both

### Three names, two protocols

| Name | What it is | USB | Driver |
|---|---|---|---|
| xum1541 | firmware by Nate Lawson for AT90USB/ATmega32U2 boards | full speed, `16d0:0504`, 2 bulk endpoints | `iecbridge::xum1541` |
| ZoomFloppy | the board sold with that firmware (product text "xum1541 floppy adapter (ZOOMFLOPPY)") | the same | the same |
| XU1541 | older adapter, ATmega8 with USB in software | low speed, `0403:c632`, control endpoint only | `iecbridge::xu1541` |

A ZoomFloppy needs nothing of its own: it is told from other xum1541 boards only by the
text in brackets, which the log shows.

### Checked against OpenCBM (https://github.com/zeldin/OpenCBM, cloned 2026-12-28, GPL-2.0-or-later)

Files read: `xum1541/xum1541_types.h`, `commands.c`, `iec.c`, `descriptor.c`;
`xu1541/include/xu1541_types.h`, `xu1541/firmware/main.c`, `xu1541.c`;
`opencbm/lib/plugin/xum1541/{xum1541,archlib}.c`, `opencbm/lib/plugin/xu1541/xu1541.c`.
OpenCBM's licence is the kernel's (ADR 0004), so reading its sources for the protocol is
fine; no code was copied, the constants are facts of the protocol.

**xum1541**
- IDs `16d0:0504`; the product text must contain "xum1541". Bulk IN is endpoint 3, bulk OUT
  endpoint 4 in the firmware; the driver takes them from the descriptors.
- Control requests, class type, to the device: `INIT` = 1 (IN, 8 bytes: version,
  capabilities, state), `RESET` = 2, `SHUTDOWN` = 3.
- Bulk: a 4-byte command; `WRITE` = 9 `[9, $10 | flags, len lo, len hi]` + data + a 3-byte
  status `[state, value lo, value hi]` (state 1 busy, 2 ready, 3 error; the value is the
  number of bytes that went onto the bus); `READ` = 8 + data, **no status**, a short packet
  ends it; `GET_EOI` = 23. Flags: 1 = the bytes are a TALK address, 2 = send under ATN.
  LISTEN, TALK, OPEN, CLOSE, UNLISTEN and UNTALK are all `WRITE` with ATN.
- Firmware version: this OpenCBM takes **7 and nothing else**. We take 7 and newer: the
  strict check protects OpenCBM's commands for copying protected disks, which we don't use.
  Version 8 exists as far as I remember; that is not checked against a source.
- **Not in the draft:** a write to a drive that acknowledged ATN and then never takes the
  byte makes the firmware wait without limit. Only `INIT` ends that: it resets the bus and
  stalls both endpoints, which the host clears. The driver's timeout path does this.
- `RESET` answers only when the drive is back, about 1.2 s. The kernel's control transfer
  has a fixed 1 s limit today; the driver needs one with a limit of its own.
- Without a drive on the bus the firmware answers a write within 2 ms with "0 bytes".
- A tape drive on the adapter (state bit `$20`) switches the firmware to tape mode. We
  refuse the adapter then, with a line in the log.

**XU1541**
- IDs `0403:c632` (a number range of FTDI's, so the product text must be "xu1541").
- Everything is a class control request to the device. It cannot answer USB while it moves
  a byte, so whatever touches the bus is asked for and then waited for with `GET_RESULT`
  (= 13); transfers that fail meanwhile are normal.
- `INFO` = 0 (version major, minor, capabilities 16 bit); firmware older than x.08 is
  refused, as OpenCBM does; capability `$4000` means the boot loader runs.
- `TALK` 3, `LISTEN` 4, `UNTALK` 5, `UNLISTEN` 6, `OPEN` 7, `CLOSE` 8 with value
  `(secondary << 8) | device`; result state 6, result 0 = fine.
- `WRITE` = 2 (OUT, at most 128 bytes), result = bytes taken. `REQUEST_READ` = 12, wait for
  state 2, then `READ` = 1. `GET_EOI` = 10, `RESET` = 9.
- The firmware gives up on a drive after 20 s by itself.
- **The owner has no XU1541** (SPEC: "ZoomFloppy / xum1541: yes"). This driver is tested
  against the simulated device only, and every user-facing text says so until someone
  tries a real one. It also needs low-speed control transfers that fail and are repeated,
  which no test of ours has forced on a real controller yet.

### One crate: `shared/iecbridge` (instead of the draft's `shared/xum1541`)

- `Usb`: control in/out, bulk in/out, clear halt, sleep. The kernel implements it on xHCI.
- `Bridge`: listen, talk, open, close, unlisten, untalk, write, read, eoi, reset, shutdown.
  `Xum1541<U>` and `Xu1541<U>` implement it; the kernel holds a `Box<dyn Bridge>` behind
  `/dev/iec0` and does not care which adapter is plugged in.
- `sim`: `Bus` and `Drive` (a 1541 at the level of its commands: files, directory, command
  channel, `M-R`/`M-W`; no disk format behind it, so no D64 as the draft said),
  `XumDevice` and `XuDevice` (the USB side of each adapter, written from the firmware
  sources), and a scripted `Usb` for the tests of the exact bytes.
- Two kinds of tests keep the host code and the simulated devices from being wrong in the
  same way: the bytes on the wire against lists taken from OpenCBM's host code, and whole
  LOAD/SAVE/command sequences through both adapters against one drive.

### Corrections to the draft

- `VirtualDevices` is no resource of this VICE. A unit goes to the real drive with
  `FileSystemDevice8..11` = 2 (`-devicebackend8 2`), true drive emulation off for it, and
  `TrapDevice8` or `BusDevice8` on.
- The kernel has no unplug detection (ADR 0021): a pulled adapter shows as `Gone` errors;
  the driver marks itself gone and `/dev/iec0` answers `ENODEV` until the next boot.
- A blocking ioctl stops VICE's picture and sound for its length. With one byte per call
  that is a few milliseconds; a drive that is busy (formatting: 80 s) freezes the screen,
  as it does with OpenCBM on a PC.

## Addendum 2 (2026-12-28): the VICE side as built and tested (11.1c)

- **OpenCBM in a static VICE**: `vice-port/arch/shared/dynlib.c` replaces VICE's `dynlib.c`. `vice_dynlib_open`
  answers only for OpenCBM's library name, with a table of the 13 functions of `opencbm_vb.c`; VICE's own
  `opencbmlib.c` stays unchanged. The library is therefore always "available": the menu always offers "Real drive".
- **`/dev/iec0` is opened by `cbm_driver_open`**, which VICE calls also for a real drive in the saved settings (the
  case without an adapter logs its failure). `opencbm_vb.c` opens it at a first call as well, as a safeguard: VICE's
  asserts against a missing handle are compiled out.
- **Without an adapter VICE falls back to its file-system device** ("Falling back to fs device"), from the command
  line, the saved settings and the menu alike. The draft expected a read timeout; the fallback is VICE's design and
  better for users (drive 8 still works, as a directory).
- **Two VICE bugs, two upstreamable patches**:
  - `0007-attach-real-device-type.patch`: attaching a disk image made the unit `SERIAL_DEVICE_VIRT` and never set it
    back, not after a failed attach either. Autostart tries every file as a disk image first, so autostarting a PRG
    cut the real drive off.
  - `0008-sdl-menu-real-drive-tde.patch`: the SDL menu's "Real drive" left true drive emulation on.
  - vbui compiles its own copies of the SDL menus; `xtask/src/vice.rs` now gives those copies the patched text.
- **The test** (`ktest-viceiec`, 7 tests; the draft called it `ktest-vice-iec`) is a BASIC program
  (`xtask/src/c64media.rs` `iec_prg`) put into memory by autostart (`-autostartprgmode 1`). It reads the directory
  (111 bytes), LOADs "TEST" to $C000 and adds its bytes up, writes and reads a SEQ file, scratches it, and reads the
  error channel. It ends with an exit code through the debug cartridge. That is simpler than key scripts and the
  monitor, and says which step failed. Cases: ZoomFloppy and XU1541 from the command line, the saved settings, the
  menu (by key script, true drive emulation must end up off), KERNAL traps on, and two without an adapter. Every case
  with an adapter also checks that the adapter was asked (TALK, LISTEN, reads), because VICE's own drive answers the
  same status "73".
- **Autostart in VICE's default PRG mode** (a disk image in unit 8) puts that image in front of the real drive
  until it is detached; with patch 0007 the detach gives the real drive back. Not tested yet; for the manual (11.1d).

## The draft of 2026-12-06

### Context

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
