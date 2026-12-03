# Hardware probe: LAPTOP-VEGA (owner's Lenovo laptop)

Pasted by the owner on 2026-11-30 (output of `tools/hwprobe.ps1`, header trimmed).

| Item | Value |
|---|---|
| CPU | Intel(R) Core(TM) i7-14700HX (20 cores / 28 threads) |
| Mainboard | LENOVO LNVNB161216 |
| BIOS | LENOVO R3CN37WW |
| RAM | 32 GB |
| Firmware | UEFI |
| Secure Boot | off |

## PCI devices relevant to VICEBOOT

| Class | Device | PCI ven:dev |
|---|---|---|
| Audio (HDA controller) | High Definition Audio Controller | 10de:22eb |
| Display | Intel(R) UHD Graphics | 8086:a788 |
| Display | NVIDIA GeForce RTX 5070 Laptop GPU | 10de:2d58 |
| Network | Realtek PCIe GbE Family Controller | 10ec:8168 |
| Network | Realtek RTL8852BE WiFi 6 802.11ax PCIe Adapter | 10ec:b852 |
| Storage | Standard NVM Express Controller | 15b7:5044 |
| Storage | Standard SATA AHCI Controller | 8086:7a63 |
| USB host | Intel(R) USB 3.20 eXtensible Host Controller - 1.20 (Microsoft) | 8086:7a60 |

## HD Audio codecs

- NVIDIA High Definition Audio (codec 10de:00ad)

## USB game controllers / HID

- HID-compliant game controller (-)
- HID-compliant system controller (1a2c:0e24)
- HID-compliant touch pad (-)

## Notes (from comparing with the VICEBOOT boot log, 2026-11-30)

- ~~The Intel audio controller `8086:7a50` (PCI class 04.01) does not appear in this list, and Windows
  sees **no Intel HDA codec**~~ **Wrong (corrected 2026-12-03, ADR 0024).** Windows' sound device
  list (owner, 2026-12-03) shows `Realtek High Definition Audio(SST)`,
  `INTELAUDIO\FUNC_01&VEN_10EC&DEV_0257&SUBSYS_17AA3DCC`: a **Realtek ALC257 HDA codec** on the
  HDA link of the Intel audio DSP `8086:7a50` (class 04.01). The probe missed it because it lists
  only `HDAUDIO\` codecs. VICEBOOT now drives that device as plain HDA. The other sound devices are
  the NVIDIA HDMI codec (`10de:00ad`) and software devices (Nahimic, NVIDIA virtual audio).
  Windows calls this machine POWERHORSE.
- The RTX 5070 was powered down at VICEBOOT's boot (bridge `00:01.0` had nothing behind it). Not
  needed: VICEBOOT uses the firmware framebuffer (GOP).
- `hwprobe.ps1` doesn't list the Intel DSP audio device because its Windows device class isn't one the
  script filters for. To be improved.

## VICEBOOT input test (2026-11-30, `viceboot-debug.img`, photo of the input echo)

Boot summary unchanged: UEFI, 28/28 CPUs, TSC trusted, 172 MiB reclaimed, 32302 MiB usable, 1920x1080.

| Device | Result |
|---|---|
| USB keyboard (slot 4) | **works**: `T` down/up, positional map → C64 `T` |
| USB mouse (slot 1) | **works**: left button, relative motion |
| USB gamepad: Logitech F310 (slot 2) | **works**: buttons (bits 2, 3), D-pad as hat (0 = up, 4 = down, 8 = centred), left stick Y full sweep −128 → −32767 → back, smooth. Rest values: sticks ±128 (0.4 % offset, inside any dead zone), triggers −32768 (released). Axis layout `[LX, LY, LT, RX, RY, RT]` = XInput order: the F310 in its default "X" mode uses the Xbox 360 decoder. Its "D" (DirectInput) mode would use the generic HID path: not tested. |
| Internal keyboard | **works** (owner confirmed; PS/2 via i8042) |
| Touchpad | **does not work** (owner confirmed). Windows lists a "HID-compliant touch pad": most likely I2C-HID behind Intel Serial IO, which VICEBOOT doesn't support. A USB mouse works. |

## VICEBOOT storage test (2026-12-01, Phase 4b debug image, photo of the boot log)

UEFI boot from a USB stick. Boot summary unchanged (28/28 CPUs, TSC trusted, 32300 MiB usable).

| Device | Result |
|---|---|
| NVMe `WD PC SN7100S SDFPMSL-1T00-1101`, 2000409264 x 512 B (953 GiB) | **works**: GPT read, all 5 partitions listed (ESP, MSR, two basic-data, one Linux-type) |
| USB stick `General USB Flash Disk` (slot 5, high speed), 243404800 x 512 B (116 GiB) | **driver works** (INQUIRY, capacity), but `block.gpt: no GPT`: the stick has an **MBR** partition table, so `fs.boot-volume: none (no VICEBOOT partition found)`. Fixed after this test: MBR partition tables + finding the boot partition by Limine's MBR disk ID. |
| Other USB devices | integrated camera (class ef), Bluetooth (e0), ITE 8258 (HID): listed, not used |

## Re-test after the MBR fix (2026-12-01, same stick, written by the owner with Rufus, DD mode, `viceboot-debug.img`)

- `block.part: usb0.s5.l0 #1 "VICEBOOT" ESP` + `#2 "LIMINE-BIOS"`: the stick's **GPT** is read now.
- `fs.boot-volume: usb0.s5.l0 #1 "VICEBOOT" found by partition GUID from Limine, 119 MiB free`;
  `/vol/boot`, `/config`, `/disks`, `/logs` mounted. **Persistent storage works on real hardware.**
- Open question: the first test the same day printed `block.gpt: usb0.s5.l0: no GPT` for this stick
  (owner: always written with Rufus, DD mode, `.img`). Not explained by the photos; that kernel
  printed no detail. The current kernel tells a protective MBR without a readable GPT (a read
  problem) apart from a real MBR stick, so a repeat would show which.

## VICEBOOT sound test (2026-12-03, HDA build with ADR 0024)

Owner: **audio works** (Realtek ALC257 on the Intel DSP's HDA link, driven as plain HDA). The
headphone jack has not been tried yet. No photo of the `audio.*` lines.
