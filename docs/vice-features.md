# VICE features on VICEBOOT: what works, what is missing, what it takes

Goal (owner, 2026-12-02): make as many of VICE's original x64sc features work on VICEBOOT as
possible, WiC64 on the user port first. This is the audit and the work list; status is kept up
to date as items land (PROGRESS.md has the test results).

How the list was made: VICE 3.10's `configure` options and the resulting `config.h` of our build
(`xtask/src/vice.rs`, `CONFIGURE_ARGS`), the SDL UI's menus (`vice/src/arch/sdl/menu_*.c`, 49
files; we compile 15 of them), VICE's device lists (`userport.h`, cartridges, joyport), and what
the VICEBOOT kernel offers a process (ADR 0017/0018).

Legend: **works** (in the build, reachable from the menu) · **menu** (in the build, menu missing)
· **build** (switched off at build time) · **kernel** (needs kernel work) · **hw** (needs
hardware we don't drive) · **owner** (needs an owner decision)

## 1. Shared foundations (several features depend on them)

| # | Item | Why | Work |
|---|---|---|---|
| F1 | **DNS** — **done 2026-12-02** | Every host name: WiC64 (`http://www.wic64.net/...`), RS232-over-TCP to `bbs.example.org:23`, the binary monitor isn't affected. musl's resolver reads `/etc/resolv.conf`, which VICEBOOT doesn't have, so it asks 127.0.0.1 and fails. | Done: the kernel mounts a generated `/etc` (`kernel/src/fs/etcfs.rs`: `resolv.conf` from the DHCP lease or `net=static:ADDR/P,GW,DNS…`, the gateway if a static config names no DNS; `hosts` with localhost). `sendmsg`/`recvmsg` implemented (musl's resolver reads answers with `recvmsg`; they were stubbed). Test: `userland/nettests/sockets.c` resolves `localhost` and `www.wic64.net` exactly as on Linux (through QEMU's DNS forwarder, so **the build host needs working DNS**); `ktest-usernet` checks the generated file and the static parsing. |
| F2 | **libcurl** (static, musl) — **done 2026-12-02** (ADR 0020) | WiC64 is compiled only `#ifdef HAVE_LIBCURL`; HTTP GET/POST and TCP all go through curl. | xtask builds curl (pinned, GPG-verified like zlib) with `--disable-threaded-resolver` (no threads on VICEBOOT), no other optional deps; VICE `--with-libcurl`. Licence: curl licence (MIT-style), fine with GPL. |
| F3 | **TLS** for HTTPS — **done 2026-12-02** (ADR 0020) | Many WiC64 programs and the portal use `https://`. VICE sets `CURLOPT_SSL_VERIFYPEER 0` (no certificate check), so no CA bundle is needed for WiC64 itself. | mbedTLS 3.6 LTS (dual Apache-2.0 / **GPL-2.0-or-later**, so no licence question with VICE) as curl's TLS backend. Needs `getrandom` (we have it). ADR. |
| F4 | **Local time** | WiC64 "get local time", user-port RTCs (DS1307, 58321a), VICE's cartridge RTCs. The kernel reads the CMOS RTC as UTC; Windows PCs keep the RTC in local time. | Menu setting "RTC holds UTC / local time" + time zone; check `localtime` on VICEBOOT. |
| F5 | **Host mouse in C64 mode** — **mice and paddles done 2026-12-03; light pen open** | 1351 mouse, NEOS, Amiga/Atari ST mice, Koala pad, light pen/gun, paddles via mouse. The kernel sends mouse events only while the menu is open. | Done: kernel ioctl `VB_IOC_MOUSE` (the translator also reports the mouse in C64 mode), overlay `mousedrv.c` switches it with VICE's `Mouse` resource and passes buttons/wheel; `vsyncarch.c` feeds `mouse_move`. Menu: Joysticks and gamepads → *PC mouse as C64 mouse* (+ the port device). Test `ktest-vicemedia`: a 1351 on port 1 moved and clicked from a second CPU while a C64 program waits for POTX and fire (exit 51; with `+mouse` it fails). Open: light pen/gun (needs absolute screen → C64 coordinates). |
| F6 | **Raw Ethernet frames** | Ethernet cartridges (RR-Net, TFE, ETFE, ETH64): C64 programs (Contiki, ip65, IRC/web clients, Singular Browser) speak to the LAN themselves. VICE needs `rawnet` (pcap/tun on Linux). | Kernel device `/dev/vbnet`: frames to/from the NIC under a second MAC address (NIC filter / promiscuous mode in e1000, r8169, rtl8139, virtio). The C64 gets its own DHCP lease like a real RR-Net. Overlay: a `rawnetarch` for VICEBOOT; VICE `--enable-ethernet`. ADR. |
| F7 | **Audio input** | User-port samplers, cartridge samplers (VICE `sampler` device). | Kernel: HDA capture to a device (the duplex path exists, `ktest-audio-ich9-duplex`); overlay: a sampler driver. |

## 2. User port (Settings > User port)

| Device | Status | What it needs |
|---|---|---|
| **WiC64** | **done 2026-12-02** (`ktest-wic64`; time zone see F4) | F1, F2, F3, F4; then `menu_wic64.c` into the menu (VICE's own, 1 file). Emulated: version, IP/MAC (VICEBOOT's NIC), "Wi-Fi" (VICE fakes the SSID/RSSI; VICEBOOT uses Ethernet), HTTP GET/POST, TCP open/read/write/close, time + time zone, server URL. Firmware update/reboot: no-ops as in VICE. Test: a WiC64 test program (hand-made, like `c64media.rs`) against an HTTP + TCP server on the host side in QEMU. |
| RS232 (user port, SwiftLink/Turbo232 carts too) | **done 2026-12-03**: menu *RS232 (over TCP/IP)* (`menu_rs232.c` + a note) | VICE has no Hayes modem emulation: the RS232 device is a TCP connection to `host:port` ("null modem" to a telnet BBS). Serial ports and `\|pipes` don't exist on VICEBOOT. `ktest-vicedevices`: a BASIC program sends over the user port at 1200 baud and gets a reply from a host TCP server. |
| Printer (user port), IEC printers 4–6 | **done 2026-12-03**: menu *Printers* (`menu_printer.c`) | Output goes to `/output` on the stick (VICE's working directory on VICEBOOT): text to `print.dump`, graphics as `prngfx000.bmp`…; PNG needs libpng (`--without-png` now). `ktest-vicedevices`: BASIC prints to device 4, `/output/print.dump` holds the text. |
| Joystick adapters (CGA, PET, Hummer, OEM, HIT, Kingsoft, Starbyte, Synergy, WOJ, SPT, SNES pad, SuperPad64) | **works** (device list) | More than 2 pads: the kernel maps pad 1→port 2, pad 2→port 1 only; extra pads to adapter ports is kernel + overlay work. |
| DAC, DigiMAX | **works** (audio out) | – |
| 4-bit sampler, 8BSS | in the build, no input | F7 |
| RTC 58321a, DS1307 | **works** | F4 for the right time |
| Parallel drive cable (SpeedDOS/Dolphin/Prologic) | **works** | needs parallel-cable drive ROMs, see §6 |
| Diagnostic harness, I/O simulation, diag pin | **works** | – |
| PS/2 mouse on user port | in the build | F5 |
| FunMP3 | **build** (`USE_MPG123` off) | mpg123 (LGPL-2.1) static; low priority |
| Spaceballs | **works** | – |

## 3. Cartridges (Settings > Cartridges)

All of VICE's cartridge types are in the build (CRT attach works, `ktest-vicemedia`). Gaps:

| Item | Status | What it needs |
|---|---|---|
| Ethernet carts (RR-Net, TFE, ETFE, ETH64) | **build** (`--disable-ethernet`) | F6 |
| SwiftLink / Turbo232 / ACIA | in the build, **menu** (`menu_rs232.c`) | F1 for host names |
| MIDI carts (Passport, Datel, Sequential, Namesoft, Maplin) | **build** (no MIDI driver) | USB-MIDI class driver in the kernel + VICE midi driver; **hw**; low priority |
| Samplers (cartridge) | in the build, no input | F7 |
| GMod2/3, EasyFlash, MMC64/MMC Replay/RR SD images | **works** (files in /disks) | – |
| IDE64 + its RTC | **works**; F4 | – |
| Real cartridges over USB | Phase 11 | – |

## 4. Control ports, keyboard, mouse

| Item | Status | What it needs |
|---|---|---|
| Joysticks (2 pads) | **works** | – |
| 1351 / NEOS / Amiga / Atari ST mouse, Koala pad, Micromys | **1351 works** (F5, tested); the others use the same path, untested | – |
| Light pen / light gun (`HAVE_LIGHTPEN`) | in the build | F5 + screen-to-C64 coordinates (overlay knows the scaling) |
| Paddles | **mouse works** (F5, untested) | gamepad analog axes: kernel HID axes → events |
| Keyboard: positional/symbolic, US/German | **works** | more layouts: `shared/c64keymap` |

## 5. Video, audio, media

| Item | Status | What it needs |
|---|---|---|
| Palettes, borders, CRT emulation, aspect, scanlines | **works** | – |
| Full VICE video menu (`menu_video.c`: colour, saturation, contrast, tint, CRT blur/scanline shade, render filter) | **done 2026-12-03**: *Video* > *Color controls*, *CRT emulation controls*, VSP bug, audio leak, sprite collisions (VICE's own entries, picked by label) | Checked on Linux with the frame dump: brightness, CRT blur and *Picture: CRT emulation* change the picture. *Scanline shade* does nothing: VICE draws scanlines only in its double-size mode, VICEBOOT has its own *Scanlines*. Not taken: host window settings, VICE's render filter and palette menus (VICEBOOT's own do that). Screens in `ktest-vice` (`video-color`, `video-crt`). |
| Screenshots (`menu_screenshot.c`): BMP, IFF, PCX, PPM, Koala/Artstudio/Godot/Minipaint (C64 formats) | **done 2026-12-03**: *Screenshots and recording > Save a screenshot* | PNG/GIF need libpng/giflib (both permissive licences): not yet. `ktest-vicedevices`: BMP through the menu, 384×272. |
| Sound recording (WAV/AIFF/VOC/IFF) | **done 2026-12-03**: *Screenshots and recording > Sound recording* (own menu: VICE's is static in `menu_media.c` next to the FFmpeg video recording) | Save dialog (new file name), *Stop recording*. `ktest-vicedevices`: a WAV of the 440 Hz tone program through the menu. Upstream VICE 3.10 bug found: with `-sounddev dummy` no samples are produced at all (`sound_open()` sets the channel count only for devices with an `init`), so nothing is recorded; VICEBOOT's own device is not affected. |
| Video recording (FFmpeg) | **build** | not planned (size, licences) |
| reSID 6581/8580, filters, stereo SIDs | **works** | FastSID: `HAVE_FASTSID` off by VICE default, not needed |
| Hardware SIDs (HardSID, ParSID, SidBlaster USB, SSI2001) | **build/hw** | SidBlaster/USBSID-Pico are USB devices: kernel driver + VICE `sid` engine; later, with Phase 11 USB work |

## 6. Drives and datasette

| Item | Status | What it needs |
|---|---|---|
| 1541, 1541-II with D64/G64/P64 | **works** | – |
| 1540, 1570, 1571, 1581, 2031, 2040/3040/4040, 1001/8x50, D9090/60 | **works** once tested: ROMs copied to `roms/` 2026-12-02 (owner approval; never committed) | test: attach a D71/D81 to a 1571/1581 in `ktest-vicemedia` |
| CMD FD-2000/4000, CMD HD | in the build; **ROMs missing** (VICE ships none) | **owner**: own copies into `roms/` |
| Parallel-cable / RAM expansions / drive ROM selection (`menu_drive_rom.c`) | **works** (compiled) | parallel DOS ROMs (SpeedDOS etc.) are **owner** ROMs |
| Virtual file-system drive (host directory as drive 8–11) | in the build | check it with `/disks` and make it a menu default option |
| Drive sound emulation | in the build | needs `vice/data/DRIVES/*.wav`-style samples? check; menu item |
| Datasette (TAP), tape port devices | **works** | – |
| Real drives over USB (ZoomFloppy / xum1541, XU1541) as the C64's drive 8: the drive's own DOS, every command | **works with simulated adapters** (Phase 11.1, ADR 0086, `ktest-viceiec`); menu *Real floppy drive (USB)* → *Use the real drive as drive 8* | a test with a real ZoomFloppy (11.1e); [docs/protocols/iec-bridge.md](protocols/iec-bridge.md) |
| A real floppy in VICE's emulated drive (for fast loaders), read track by track; F11 for a new floppy | **works with simulated adapters**, a game loaded on a real XU1541 (Phase 11.1f, `ktest-vicereal`); menu *Emulated 1541 on the floppy* | the fast transfer on a real drive; ADRs 0084 to 0086 |

## 7. Machine, memory, debugging

| Item | Status | What it needs |
|---|---|---|
| Model, CIA, VIC-II, glue logic, KERNAL revision, reset, warp, speed, JAM | **works** | – |
| RAM pattern, ROM sets (`menu_ram.c`, `menu_rom.c`: custom KERNAL/BASIC/CHARGEN, e.g. JiffyDOS) | **done 2026-12-03**: *Machine* > *RAM pattern at power-on*, *ROM files* (VICE's menus) | custom ROMs are **owner** files (e.g. in /disks); screens in `ktest-vice` (`machine-ram`, `machine-rom`) |
| Memory Expansion Hacks (C64 256K, +60K, +256K) | **done 2026-12-03**: *Machine* > *Memory expansion hacks* (`menu_c64_expansions.c`) | screen in `ktest-vice` (`machine-memhacks`) |
| Burst mode mod | in the build, **menu** missing | `burstmod_menu` from `menu_c64hw.c` |
| REU, GeoRAM, RamCart, and their image save | **works** | – |
| Monitor (text) | **done 2026-12-03**: *Network* > *Telnet monitor* (VICE's remote monitor, `ip4://0.0.0.0:6510` on VICEBOOT, off by default; `telnet <ip> 6510`) | `vice-text-monitor-bios`: switched on through the menu over QMP, then `m 0400 0427` from the host. No password, like the binary monitor (on by default, TCP 6502): use it on a trusted LAN only |
| Snapshots, event history (record/playback) | snapshots **work**; history **menu** missing | `menu_snapshot.c` has it; check it's reachable |
| Cheats / debug features (`menu_debug.c`) | **menu** missing | low priority |

## Suggested order

1. **F1 DNS** (small, kernel) – unblocks WiC64 and RS232 BBSs.
2. **F2 + F3 curl + mbedTLS, WiC64 in the menu**, with a WiC64 test in QEMU (HTTP, HTTPS, TCP, time). *(the owner's request)*
3. Menus that cost little because the features are already in the binary: RS232/modem, printer, screenshots, sound recording, full video menu, RAM/ROM/expansion hacks, text monitor.
4. **F5 host mouse** in C64 mode: 1351 & co., light pen, paddles.
5. Drive ROMs for 1571/1581/… (**owner** copies them) and the virtual file-system drive.
6. **F6 Ethernet carts** (RR-Net etc.): kernel raw-frame device – the biggest item here.
7. **F4 time zone / RTC mode**, F7 sampler input, FunMP3, MIDI, hardware SIDs: later.
