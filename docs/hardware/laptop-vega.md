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

- The Intel audio controller `8086:7a50` (PCI class 04.01) does not appear in this list, and Windows
  sees **no Intel HDA codec**: the internal speakers/headphone jack run through Intel's audio DSP
  (Smart Sound Technology / SoundWire), not classic HD Audio. Only the NVIDIA HDMI audio function is HDA.
- The RTX 5070 was powered down at VICEBOOT's boot (bridge `00:01.0` had nothing behind it). Not
  needed: VICEBOOT uses the firmware framebuffer (GOP).
- `hwprobe.ps1` doesn't list the Intel DSP audio device because its Windows device class isn't one the
  script filters for. To be improved.
