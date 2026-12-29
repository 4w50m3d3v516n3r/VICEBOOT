# Hardware compatibility

Results on real PCs. One row per machine and test; newest first. Probe reports per machine are in
`docs/hardware/`.

## Machines

| Name | What we know | Probe report |
|---|---|---|
| DESKTOP-ORION | Desktop: Gigabyte B760M GAMING X DDR4 (BIOS F19), i5-13400F, RTX 3060, RTL8125 2.5GbE, ALC897 | `docs/hardware/desktop-orion.md` |
| LAPTOP-VEGA | Lenovo laptop (board LNVNB161216, BIOS R3CN37WW), i7-14700HX (20C/28T), 32 GB, Intel UHD `8086:a788` + RTX 5070 Laptop `10de:2d58` (powered down at boot), Intel xHCI `8086:7a60`, Intel audio DSP `8086:7a50` (class 04.01, no HDA codec), NVIDIA HDMI audio `10de:22eb`, NVMe `15b7:5044`, AHCI `8086:7a63`, RTL8168 `10ec:8168`, RTL8852BE Wi-Fi `10ec:b852`, 1920×1080 panel | `docs/hardware/laptop-vega.md` |

## Boot results

| Date | Machine | Image | Firmware | Result | Notes |
|---|---|---|---|---|---|
| 2026-12-11 | not stated (owner's PC) | release `v0.1.0` (`viceboot-v0.1.0.img`, no ROMs; draft release) | not stated | **PASS** | Without ROMs: the instruction screen. With the `C64` and `DRIVES` folders of VICE for Windows copied into `roms` on the stick: works (owner: "Works"). |
| 2026-12-05 | LAPTOP-VEGA | `viceboot-mbr.img` (`8f29da8`), owner test 3 | UEFI | **PASS** (20/20) | 20 boots, 10 with and 10 without the network cable: all reached the C64, no black screen. Black-screen issue closed: not reproduced since `8f29da8`, cause unknown. Newest log: iGPU VT-d unit 0xfed90000 translation off at hand-over (as in the earlier black boot). |
| 2026-12-05 | LAPTOP-VEGA | `viceboot-mbr.img` (`8f29da8`), normal and with `cmdline: igpu.keep` | UEFI | **PASS** (2 boots) | Both reached the C64 (owner). Log (`igpu.keep`): READY 1423 ms; Intel display normal (PSR/FBC off, panel on, backlight 100%, plane on the GOP framebuffer); r8169 start order logged, link up. The earlier black screens are not explained; the 10 + 10 boots the issue asks for are still to do. |
| 2026-12-05 | LAPTOP-VEGA | `viceboot-mbr.img` (round 10 build, 303b81b) | UEFI | **FAIL** | Black screen with and without the network cable (owner; number of boots not stated). kernel.log of one black boot (cable in): VICE first frame 822 ms, READY 1347 ms, ran 3 min: the kernel runs, the panel shows nothing (ADR 0027). RTL8168H: 240 of 255 receive completions without data, landing-zone hit at 180 s (receive switched off, no crash). |
| 2026-12-02 | not stated (owner's PC; LAPTOP-VEGA likely, to confirm) | Phase 9, `viceboot.img` (and `viceboot-debug.img`) | not stated | **PASS** | Boots into VICE; BASIC program typed on the PC keyboard (`10 PRINT PEEK(56320)AND31 / 20 GOTO 10`); **gamepad moves the values on control port 2**. Owner: "It works in vice with the little program". First end-to-end test of keyboard + gamepad through VICE on real hardware. |
| 2026-12-01 | LAPTOP-VEGA | Phase 4b storage re-test, `viceboot-debug.img` (Rufus DD) | UEFI | **PASS** | Stick GPT read, boot partition found by Limine GUID on `usb0.s5.l0`, `/config` `/disks` `/logs` mounted, 119 MiB free. Owner photos. |
| 2026-12-01 | LAPTOP-VEGA | Phase 4b storage, `viceboot-debug` on a USB stick | UEFI | **PARTIAL** | NVMe (WD SN7100S, 953 GiB) and the USB stick (116 GiB, BOT/SCSI) detected, NVMe GPT read (5 partitions). The stick had an **MBR** table, which 4b did not handle yet → no boot volume. Fixed the same day (MBR support, `boot-*-usb-mbr` tests); to be re-tested. Owner photo. |
| 2026-11-30 | LAPTOP-VEGA | Phase 2 + SMP/reclaim, `viceboot-debug.img` | UEFI | **PASS** | 28/28 CPUs online (x2APIC, non-contiguous APIC IDs 0…94), TSC 2304 MHz trusted (matches CPUID 0x15), HPET 19.2 MHz, 32 GB, 171 MiB bootloader memory reclaimed, 21 PCI functions via ECAM (incl. behind bridges), 1920×1080×32. No panic. Owner photo. |
| 2026-11-30 | LAPTOP-VEGA (owner: the laptop is the machine used to remote into DESKTOP-ORION; earlier entry wrongly said DESKTOP-ORION) | Phase 1 test pattern | UEFI | **PASS**: test pattern shown | Owner: "boots and shows the screen". |

DESKTOP-ORION (desktop) has not booted VICEBOOT yet.

## Driver matrix (planned support vs. seen hardware)

| Device | Seen on | Planned phase | Status / risk |
|---|---|---|---|
| Intel xHCI `8086:7a60` | DESKTOP-ORION, LAPTOP-VEGA | 3 | planned |
| NVMe `1e4b:1202`, `15b7:5044` | DESKTOP-ORION, LAPTOP-VEGA | 4b | planned |
| AHCI `8086:7a62`, `8086:7a63` | DESKTOP-ORION, LAPTOP-VEGA | 4b | planned |
| Intel HDA `8086:7a50` + ALC897 | DESKTOP-ORION (class 04.03) | 6 | planned |
| Intel audio DSP `8086:7a50`, **class 04.01** | LAPTOP-VEGA | 6 | **not HDA:** Windows sees no Intel HDA codec; speakers via DSP/SoundWire (SOF). Plain HDA won't drive them |
| RTL8168 `10ec:8168` | LAPTOP-VEGA | 7 | planned (RTL8169/8111 family) |
| RTL8125 `10ec:8125` | DESKTOP-ORION | 7 | not in SPEC list (QUESTIONS.md Q3) |
| RTL8852BE Wi-Fi `10ec:b852` | LAPTOP-VEGA | — | out of scope (no Wi-Fi in SPEC); owner decision 2026-12-03: network stays Ethernet-only, no Wi-Fi or USB tethering |
| Framebuffer (GOP) | both | 1 | works (1920×1080×32 on LAPTOP-VEGA) |
| ZoomFloppy / xum1541 `16d0:0504` (USB) | — (not tried yet) | 11.1 | driver done, tested with a simulated adapter only ([iec-bridge.md](protocols/iec-bridge.md)) |
| XU1541 `0403:c632` (USB, low speed), firmware 1.18, with a 1541 | LAPTOP-VEGA | 11.1 | **works** (owner, 2026-12-29): the real drive as the C64's drive 8, directories and a LOAD of 87 blocks at 1.1 s a block with nothing lost; the emulated 1541 on the real floppy loaded a game. SAVE works too (owner's report, not in a log). Not confirmed on it yet: the fast transfer, F11 with the emulated 1541, a format (ADR 0086 addendum 1) |
